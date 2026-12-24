//! The Rust tray owns the main window. Only idle Linux windows can be discarded.
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "linux")]
static INJECTED_WEBVIEW_ENV: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();

/// Setel batas memori dan transport frame sebelum Tauri membuat WebView pertama.
/// Variabel yang disuntikkan Vanta dilepas kembali saat menjalankan terminal atau agent CLI.
#[cfg(target_os = "linux")]
pub(crate) fn configure_webview_env() {
    const DEFAULTS: [(&str, &str); 10] = [
        // JSC menskalakan ambang GC dari total RAM fisik; batasi ketat agar WebKitWebProcess
        // bertahan di kisaran ~100 MB+ tanpa mematikan proses webview.
        ("JSC_forceRAMSize", "134217728"),
        ("JSC_aggressiveHeapThresholdInMB", "48"),
        ("JSC_criticalGCMemoryThreshold", "0.75"),
        // JIT memakan ±70 MiB saat agent aktif; JavaScript berjalan di interpreter.
        // Jalankan dengan JSC_useJIT=1 untuk mengaktifkannya kembali (tetap tanpa FTL).
        ("JSC_useJIT", "0"),
        ("JSC_useFTLJIT", "0"),
        // Batasi thread painting Skia agar arena driver/command-buffer tetap kecil
        // tanpa mematikan akselerasi GPU (menghindari bug resize WebKitGTK 2.52+).
        ("WEBKIT_SKIA_GPU_PAINTING_THREADS", "1"),
        ("WEBKIT_SKIA_CPU_PAINTING_THREADS", "1"),
        // Batasi arena dan ambang mmap/trim glibc pada WebKitWebProcess & WebKitNetworkProcess.
        ("MALLOC_ARENA_MAX", "2"),
        ("MALLOC_MMAP_THRESHOLD_", "131072"),
        ("MALLOC_TRIM_THRESHOLD_", "65536"),
    ];
    let _ = INJECTED_WEBVIEW_ENV.get_or_init(|| {
        let mut injected = Vec::new();
        for (key, value) in DEFAULTS {
            if std::env::var_os(key).is_none() {
                std::env::set_var(key, value);
                injected.push(key);
            }
        }
        const SHM: &str = "WEBKIT_DMABUF_RENDERER_FORCE_SHM";
        if std::env::var_os(SHM).is_none() && crate::webkit_refresh::use_shared_memory() {
            std::env::set_var(SHM, "1");
            injected.push(SHM);
        }
        const EGL: &str = "__EGL_VENDOR_LIBRARY_FILENAMES";
        const MESA: &str = "/usr/share/glvnd/egl_vendor.d/50_mesa.json";
        if std::env::var_os(EGL).is_none()
            && std::path::Path::new(MESA).exists()
            && displays_avoid_nvidia(std::path::Path::new("/sys/class/drm"))
        {
            std::env::set_var(EGL, MESA);
            injected.push(EGL);
        }
        injected
    });
}

/// Di laptop hybrid, EGL memilih NVIDIA walau layar tersambung ke GPU lain. Driver-nya
/// menambah puluhan MiB, jadi pakai Mesa bila tidak ada layar aktif di NVIDIA.
#[cfg(target_os = "linux")]
fn displays_avoid_nvidia(drm: &std::path::Path) -> bool {
    let mut vendors = std::fs::read_dir(drm)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            std::fs::read_to_string(path.join("status")).is_ok_and(|s| s.trim() == "connected")
        })
        .map(|path| std::fs::read_to_string(path.join("device/device/vendor")).unwrap_or_default())
        .peekable();
    // Vendor yang tidak terbaca dianggap tidak aman: biarkan pilihan bawaan sistem.
    vendors.peek().is_some() && vendors.all(|v| !v.trim().is_empty() && v.trim() != "0x10de")
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn trim_host_heap() {
    // SAFETY: malloc_trim(0) aman dipanggil kapan saja untuk mengembalikan halaman heap bebas ke OS.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn trim_host_heap() {}

/// Hapus variabel env WebView yang disuntikkan Vanta agar tidak diwariskan ke shell/agent user.
#[cfg(target_os = "linux")]
pub(crate) fn strip_webview_env(cmd: &mut std::process::Command) {
    if let Some(keys) = INJECTED_WEBVIEW_ENV.get() {
        for key in keys {
            cmd.env_remove(key);
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn strip_webview_env(_cmd: &mut std::process::Command) {}

#[cfg(target_os = "linux")]
fn configure_memory_pressure() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        use webkit2gtk::{MemoryPressureSettings, WebsiteDataManager};
        let mut settings = MemoryPressureSettings::new();
        // Batasi anggaran memori WebKitWebProcess agar total Vanta tetap di kisaran ~100 MB+ PSS.
        // kill_threshold = 0.0 wajib dipertahankan supaya WebKit melepas cache/GC, bukan membunuh proses.
        // Setel strict_threshold lebih dulu karena default WebKitGTK adalah 0.5 (conservative = 0.33);
        // menyetel conservative >= 0.5 sebelum strict memicu assertion CRITICAL di WebKitGTK.
        settings.set_memory_limit(128);
        settings.set_strict_threshold(0.80);
        settings.set_conservative_threshold(0.60);
        settings.set_kill_threshold(0.0);
        settings.set_poll_interval(10.0);
        WebsiteDataManager::set_memory_pressure_settings(&mut settings);
    });
}

#[derive(Default)]
pub(crate) struct Desktop(Mutex<Lifecycle>);

#[derive(Default)]
struct Lifecycle {
    ready: bool,
    hidden: bool,
    destroying: bool,
    reopen: bool,
    resume: Resume,
    size: Option<tauri::PhysicalSize<u32>>,
    maximized: bool,
}

#[derive(Default, serde::Serialize)]
pub(crate) struct Resume {
    view: Option<String>,
    thread: Option<String>,
}

impl Lifecycle {
    fn request_show(&mut self) -> bool {
        self.hidden = false;
        self.reopen = self.destroying;
        !self.destroying
    }

    fn begin_sleep(&mut self, view: String) -> bool {
        if !self.ready || !self.hidden || self.destroying || self.resume.thread.is_some() {
            return false;
        }
        self.destroying = true;
        self.ready = false;
        self.resume.view = Some(view);
        true
    }

    fn destroyed(&mut self) -> bool {
        self.destroying = false;
        self.ready = false;
        self.hidden = false;
        std::mem::take(&mut self.reopen)
    }
}

pub(crate) fn hidden(app: &AppHandle) {
    app.state::<Desktop>().0.lock().unwrap().hidden = true;
    #[cfg(target_os = "linux")]
    if let Some(window) = app.get_webview_window("main") {
        use webkit2gtk::{WebContextExt, WebViewExt};
        let _ = window.with_webview(|v| {
            if let Some(ctx) = v.inner().context() {
                ctx.clear_cache();
            }
        });
    }
    trim_host_heap();
}

pub(crate) fn loading(app: &AppHandle) {
    app.state::<Desktop>().0.lock().unwrap().ready = false;
}

// Window creation and destruction are serialized on the native event loop.
pub(crate) fn show(app: &AppHandle) -> tauri::Result<()> {
    let desktop = app.state::<Desktop>();
    if !desktop.0.lock().unwrap().request_show() {
        return Ok(());
    }
    let window = match app.get_webview_window("main") {
        Some(window) => window,
        #[cfg(target_os = "linux")]
        None => {
            configure_memory_pressure();
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .expect("missing main window configuration");
            let window = tauri::WebviewWindowBuilder::from_config(app, config)?.build()?;
            configure(app, &window);
            let (size, maximized) = {
                let state = desktop.0.lock().unwrap();
                (state.size, state.maximized)
            };
            if let Some(size) = size {
                let _ = window.set_size(size);
            }
            if maximized {
                let _ = window.maximize();
            }
            window
        }
        #[cfg(not(target_os = "linux"))]
        None => return Ok(()),
    };
    window.show()?;
    let _ = window.emit("main-in-tray", false);
    let _ = window.unminimize();
    let _ = window.set_focus();
    Ok(())
}

pub(crate) fn open_notification(app: &AppHandle, thread: Option<String>) {
    if let Some(id) = thread {
        let desktop = app.state::<Desktop>();
        let mut state = desktop.0.lock().unwrap();
        if state.ready {
            drop(state);
            let _ = app.emit_to("main", "notification-open-thread", id);
        } else {
            state.resume.thread = Some(id);
        }
    }
    crate::tray::show_window(app);
}

#[tauri::command]
pub(crate) fn main_ready(window: tauri::WebviewWindow, desktop: tauri::State<Desktop>) -> Resume {
    if window.label() != "main" {
        return Resume::default();
    }
    let mut state = desktop.0.lock().unwrap();
    state.ready = true;
    std::mem::take(&mut state.resume)
}

#[tauri::command]
pub(crate) fn sleep_main(window: tauri::WebviewWindow, view: String) {
    if !cfg!(target_os = "linux") || window.label() != "main" {
        return;
    }
    let app = window.app_handle().clone();
    let _ = window.run_on_main_thread(move || {
        let Some(main) = app.get_webview_window("main") else {
            return;
        };
        if main.is_visible().unwrap_or(true)
            || app.state::<crate::acp::Acp>().needs_ui()
            || app.state::<crate::ssh::Terminals>().needs_ui()
            || app.state::<crate::os_password::ActivePrompt>().needs_ui()
            || app
                .state::<crate::remote_access::RemoteAccess>()
                .status()
                .enabled
            || app
                .state::<crate::telegram_remote::TelegramRemote>()
                .needs_ui()
        {
            return;
        }
        let maximized = main.is_maximized().unwrap_or(false);
        let size = main
            .inner_size()
            .ok()
            .filter(|s| s.width > 0 && s.height > 0);
        let desktop = app.state::<Desktop>();
        {
            let mut state = desktop.0.lock().unwrap();
            if !state.begin_sleep(view) {
                return;
            }
            state.maximized = maximized;
            if !maximized {
                state.size = size;
            }
        }
        if let Err(error) = main.destroy() {
            let mut state = desktop.0.lock().unwrap();
            state.destroying = false;
            state.ready = true;
            state.resume.view = None;
            eprintln!("Vanta: gagal melepas WebView: {error}");
        }
    });
}

#[cfg(target_os = "linux")]
pub(crate) fn destroyed(app: &AppHandle) {
    let reopen = app.state::<Desktop>().0.lock().unwrap().destroyed();
    trim_host_heap();
    if reopen {
        // Wait until Tauri has finished removing the old window's listeners.
        let handle = app.clone();
        gtk::glib::idle_add_once(move || crate::tray::show_window(&handle));
    }
}

#[cfg(target_os = "linux")]
fn configure(app: &tauri::AppHandle, w: &tauri::WebviewWindow) {
    use crate::{activity_log, platform, window_resize, WebProcessRecovery};
    // Cache model bawaan WebKitGTK menyimpan banyak halaman dan resource di memori.
    // Vanta hanya memuat satu halaman lokal, jadi pakai model paling hemat.
    // Jangan ubah HardwareAccelerationPolicy ke Never setelah halaman dimuat: di
    // WebKitGTK 2.52+, itu memutus ThreadedCompositor sementara LayerTreeHost tetap
    // aktif sehingga resize jendela memicu segfault WebKitWebProcess dan membuat
    // jendela transparan tanpa bingkai menghilang.
    {
        use gtk::prelude::ObjectExt;
        use webkit2gtk::{CacheModel, SettingsExt, WebContextExt, WebProcessTerminationReason, WebViewExt};
        let app_handle = app.clone();
        if let Err(err) = w.with_webview(move |v| {
            let webview = v.inner();
            if let Some(ctx) = webview.context() {
                ctx.set_cache_model(CacheModel::DocumentViewer);
            }
            if let Some(settings) = webview.settings() {
                crate::webkit_refresh::follow_display(&settings);
                settings.set_enable_page_cache(false);
                settings.set_enable_offline_web_application_cache(false);
                settings.set_enable_dns_prefetching(false);
                // Dipakai gaya Three.js di menu Video; konteksnya hanya dibuat saat gaya itu dipilih.
                settings.set_enable_webgl(true);
                settings.set_enable_media(false);
                settings.set_enable_mediasource(false);
            }
            let recovery = std::cell::RefCell::new(WebProcessRecovery::new());
            webview.connect_web_process_terminated(move |view, reason| {
                let detail = match reason {
                    WebProcessTerminationReason::Crashed => "crashed",
                    WebProcessTerminationReason::ExceededMemoryLimit => "exceeded_memory_limit",
                    WebProcessTerminationReason::TerminatedByApi => "terminated_by_api",
                    _ => "unknown",
                };
                activity_log::record(
                    &app_handle,
                    activity_log::Level::Error,
                    "ui",
                    "web_process_terminated",
                    detail,
                    "",
                );
                eprintln!("Vanta: WebKitWebProcess berhenti ({detail})");
                if matches!(
                    reason,
                    WebProcessTerminationReason::Crashed
                        | WebProcessTerminationReason::ExceededMemoryLimit
                ) && recovery.borrow_mut().allow(std::time::Instant::now())
                {
                    let weak = view.downgrade();
                    gtk::glib::idle_add_local_once(move || {
                        if let Some(view) = weak.upgrade() {
                            view.reload();
                        }
                    });
                }
            });
            window_resize::attach(&webview);
        }) {
            activity_log::record(
                app,
                activity_log::Level::Error,
                "ui",
                "webview_setup_failed",
                "",
                "",
            );
            eprintln!("Vanta: gagal menyiapkan webview utama: {err}");
        }
    }
    if platform::is_dev() {
        let _ = w.set_title(platform::app_name());
        #[cfg(all(target_os = "linux", debug_assertions))]
        if app.config().identifier.ends_with(".dev") {
            use gtk::prelude::GtkWindowExt;
            if let Ok(window) = w.gtk_window() {
                let _ = window.set_icon_from_file(platform::DEV_ICON);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn mesa_only_when_no_display_uses_nvidia() {
        let root = std::env::temp_dir().join(format!("vanta-drm-{}", std::process::id()));
        let add = |name: &str, status: &str, vendor: &str| {
            let dir = root.join(name).join("device/device");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(root.join(name).join("status"), status).unwrap();
            std::fs::write(dir.join("vendor"), vendor).unwrap();
        };
        assert!(!super::displays_avoid_nvidia(&root));
        add("card1-HDMI-A-1", "disconnected\n", "0x10de\n");
        add("card2-eDP-1", "connected\n", "0x8086\n");
        let internal_only = super::displays_avoid_nvidia(&root);
        add("card1-HDMI-A-1", "connected\n", "0x10de\n");
        let external = super::displays_avoid_nvidia(&root);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(internal_only && !external);
    }

    use super::*;

    #[test]
    fn sleep_requires_a_ready_hidden_window_without_pending_navigation() {
        let mut state = Lifecycle::default();
        state.hidden = true;
        assert!(!state.begin_sleep("agent".into()));
        state.ready = true;
        state.resume.thread = Some("pending".into());
        assert!(!state.begin_sleep("agent".into()));
        state.resume.thread = None;
        assert!(state.request_show());
        assert!(!state.begin_sleep("agent".into()));
        state.hidden = true;
        assert!(state.begin_sleep("agent".into()));
        assert!(!state.begin_sleep("overview".into()));
        assert!(!state.destroyed());
        assert_eq!(state.resume.view.as_deref(), Some("agent"));
    }

    #[test]
    fn show_during_teardown_is_replayed_once_after_cleanup() {
        let mut state = Lifecycle {
            ready: true,
            hidden: true,
            ..Default::default()
        };
        assert!(state.begin_sleep("vpn".into()));
        state.resume.thread = Some("thread-id".into());
        assert!(!state.request_show());
        assert!(!state.request_show());
        assert!(state.destroyed());
        assert!(!state.reopen);
        assert!(state.request_show());
        assert_eq!(state.resume.thread.as_deref(), Some("thread-id"));
        assert!(!state.ready);
    }
}
