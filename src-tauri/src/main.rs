// Windows: tanpa jendela konsol.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Sebagian helper hanya untuk Linux; macOS belum punya helper sama sekali.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

#[macro_use]
mod i18n;
mod acp;
mod activity_log;
mod agent_versions;
mod browser;
#[cfg_attr(windows, path = "daemon_windows.rs")]
#[cfg_attr(not(any(target_os = "linux", windows)), path = "daemon_stub.rs")]
mod daemon;
mod db;
mod file_editor;
mod thread_line_blame;
mod thread_git;
mod thread_search;
mod helper;
mod install;
mod mcp_vpn;
mod mcp_workspace;
mod netbird;
mod openvpn;
mod orchestrator;
mod os_password;

mod profile;
mod proxy_apps;
mod proxy_browser;
// The device route prototype is exercised offline before exposing activation.
#[cfg(test)]
mod proxy_device;
mod proxy_exit;
mod proxy_finder;
mod pets;
mod platform;
#[cfg_attr(not(target_os = "linux"), path = "pty_portable.rs")]
mod pty;
mod resource_usage;
mod remote_access;
mod remote_http;
mod telegram_remote;
mod telegram_access;
mod session;
mod sftp;
mod task;
// Dipakai di Windows; di Linux hanya untuk test.
#[cfg_attr(not(windows), allow(dead_code))]
mod singbox;
mod ssh;
#[cfg_attr(not(windows), allow(dead_code))]
mod supervise;
mod tailscale;
mod tray;
mod update;
#[cfg(windows)]
mod win;
#[cfg(target_os = "linux")]
mod window_resize;
mod wireguard;
mod workspace;

use tauri::Manager;

fn main() {
    // ssh memanggil vanta sebagai askpass dengan teks prompt sebagai argumen, jadi cek ini dulu.
    if let Ok(id) = std::env::var(ssh::ASKPASS_ENV) {
        std::process::exit(ssh::run_askpass(&id));
    }
    // Bridge stdio MCP untuk agent ACP (lihat browser.rs).
    {
        let args: Vec<String> = std::env::args().collect();
        match args.get(1).map(String::as_str) {
            Some("--mcp-stdio") => std::process::exit(browser::run_mcp_bridge(args.get(2), args.get(3), args.get(4))),
            Some("--mcp-browser") => std::process::exit(browser::run_browser_bridge(args.get(2), args.get(3), args.get(4))),
            Some("--mcp-tasks") => std::process::exit(browser::run_task_bridge(args.get(2), args.get(3), args.get(4))),
            Some("--mcp-orchestrator") => std::process::exit(browser::run_orchestrator_bridge(args.get(2), args.get(3))),
            Some("--mcp-resources") => std::process::exit(browser::run_resources_bridge(args.get(2), args.get(3))),
            Some("--mcp-vpn") => std::process::exit(browser::run_vpn_bridge(args.get(2), args.get(3))),
            Some(flag) if mcp_workspace::Service::from_flag(flag).is_some() => {
                std::process::exit(browser::run_workspace_bridge(flag, args.get(2), args.get(3)))
            }
            // Bridge dari sesi lama tidak boleh membuka jendela lewat single-instance.
            Some(flag) if flag.starts_with("--mcp-") => std::process::exit(1),
            _ => {}
        }
    }
    // Mode helper dijalankan sebagai root lewat daemon atau `pkexec vanta --helper`.
    #[cfg(target_os = "linux")]
    {
        let args: Vec<String> = std::env::args().collect();
        match args.get(1).map(String::as_str) {
            Some("--helper") => std::process::exit(helper::run()),
            Some("--sshuttle") => std::process::exit(helper::run_sshuttle()),
            Some("--wireguard") => std::process::exit(wireguard::run_helper()),
            Some("--openvpn") => std::process::exit(openvpn::run_helper()),
            Some("--daemon") => std::process::exit(daemon::run_daemon()),
            Some("--via-daemon") => std::process::exit(daemon::run_bridge(args.get(2).map_or("", String::as_str))),
            _ => {}
        }
    }
    // Di Windows helper dijalankan sebagai admin lewat UAC.
    #[cfg(windows)]
    if let Some(code) = daemon::dispatch(&std::env::args().collect::<Vec<_>>()) {
        std::process::exit(code);
    }

    let context = tauri::generate_context!();
    #[cfg(all(target_os = "linux", debug_assertions))]
    {
        let id = &context.config().identifier;
        if id.ends_with(".dev") {
            // GTK 3 memakai nama program untuk identitas jendela di desktop.
            gtk::glib::set_prgname(Some(id.as_str()));
            if let Err(err) = platform::register_dev_desktop(id) {
                eprintln!("Vanta Dev desktop entry: {err}");
            }
        }
    }

    i18n::init();
    tauri::Builder::default()
        // Wajib didaftarkan paling awal: instance kedua langsung keluar dan
        // menampilkan jendela instance yang sudah berjalan (VPN tetap hidup di tray).
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if !argv.iter().any(|a| a == "--hidden") {
                tray::show_window(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Dijalankan saat login dengan `--hidden`: langsung ke tray tanpa jendela.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .manage(session::Sessions::default())
        .manage(ssh::Terminals::default())
        .manage(os_password::ActivePrompt::default())
        .manage(acp::Acp::default())
        .manage(resource_usage::ResourceMonitor::default())
        .manage(proxy_exit::ProxyExit::default())
        .manage(remote_access::RemoteAccess::default())
        .manage(telegram_remote::TelegramRemote::default())
        // Halaman dimuat ulang = tab terminalnya hilang, jadi sesinya ikut ditutup.
        .on_page_load(|webview, payload| {
            if webview.label() == "main" && payload.event() == tauri::webview::PageLoadEvent::Started {
                remote_access::disable(&webview.state::<remote_access::RemoteAccess>());
                webview.state::<telegram_remote::TelegramRemote>().disable();
                webview.state::<os_password::ActivePrompt>().cancel(None);
                webview.state::<ssh::Terminals>().close_all();
                acp::stop_all(webview.app_handle());
            }
        })
        .setup(|app| {
            activity_log::ActivityLog::start(app.handle());
            browser::start_mcp(app.handle().clone());
            task::init_notifications(app.handle());
            // Pinch touchpad men-zoom halaman WebKitGTK dan tidak bisa dicegah dari halaman, jadi
            // event-nya dibuang sebelum sampai ke GTK. Windows dan macOS sudah mematikannya.
            #[cfg(target_os = "linux")]
            gtk::gdk::Event::set_handler(Some(|e: &mut gtk::gdk::Event| {
                if e.event_type() != gtk::gdk::EventType::TouchpadPinch {
                    gtk::main_do_event(e);
                }
            }));
            // Cache model bawaan WebKitGTK menyimpan banyak halaman dan resource di memori.
            // Vanta hanya memuat satu halaman lokal, jadi pakai model paling hemat.
            // Jangan ubah HardwareAccelerationPolicy ke Never setelah halaman dimuat: di
            // WebKitGTK 2.52+, itu memutus ThreadedCompositor sementara LayerTreeHost tetap
            // aktif sehingga resize jendela memicu segfault WebKitWebProcess dan membuat
            // jendela transparan tanpa bingkai menghilang.
            #[cfg(target_os = "linux")]
            if let Some(w) = app.get_webview_window("main") {
                use gtk::prelude::ObjectExt;
                use webkit2gtk::{CacheModel, WebContextExt, WebProcessTerminationReason, WebViewExt};
                let app_handle = app.handle().clone();
                if let Err(err) = w.with_webview(move |v| {
                    let webview = v.inner();
                    if let Some(ctx) = webview.context() {
                        ctx.set_cache_model(CacheModel::DocumentViewer);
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
                    activity_log::record(app.handle(), activity_log::Level::Error, "ui", "webview_setup_failed", "", "");
                    eprintln!("Vanta: gagal menyiapkan webview utama: {err}");
                }
            }
            #[cfg(target_os = "windows")]
            if let Some(w) = app.get_webview_window("main") {
                // Shadow undecorated bawaan Tauri di Windows mempertahankan border 1px kotak
                // dan bayangan persegi di luar sudut membulat transparan CSS.
                let _ = w.set_shadow(false);
                if let Ok(hwnd) = w.hwnd() {
                    win::disable_native_window_frame(hwnd.0);
                }
            }
            tray::init(app.handle())?;
            // Judul jendela membedakan instance dev dari app terinstall yang berjalan bersamaan.
            if platform::is_dev() {
                if let Some(w) = app.get_webview_window("main") {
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
            // Jendela dibuat tersembunyi (lihat tauri.conf.json) supaya tidak berkedip saat autostart.
            let updated = update::just_updated();
            if updated || !std::env::args().any(|a| a == "--hidden") {
                tray::show_window(app.handle());
            }
            Ok(())
        })
        // Tutup jendela = sembunyikan ke tray; VPN tetap berjalan. Keluar lewat menu tray.
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if window.hide().is_ok() {
                        let _ = tauri::Emitter::emit(window, "main-in-tray", true);
                    }
                    activity_log::record(window.app_handle(), activity_log::Level::Info, "app", "hidden_to_tray", "", "");
                }
            }
        })
        .invoke_handler({
            let handle: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
            remote_access::remote_start, remote_access::remote_stop, remote_access::remote_status,
            remote_access::remote_pairing, remote_access::remote_claim, remote_access::remote_complete,
            telegram_access::telegram_start, telegram_access::telegram_stop, telegram_access::telegram_status,
            telegram_access::telegram_claim, telegram_access::telegram_complete,
            i18n::set_locale,
            activity_log::activity_log_list,
            activity_log::activity_log_clear,
            activity_log::activity_log_report,
            resource_usage::resource_usage,
            db::kv_load_settings,
            db::kv_get,
            db::chat_history_load,
            db::chat_history_page,
            db::chat_history_detail,
            db::remote_chat_tail,
            db::chat_history_save,
            pets::pets_list,
            pets::pet_sheet,
            pets::pet_import,
            pets::pet_install,
            pets::pet_remove,
            db::kv_set,
            db::master_status,
            db::master_unlock,
            db::master_lock,
            db::master_enable,
            db::master_change,
            db::master_disable,
            db::master_reset,
            autostart_enabled,
            set_autostart,
            profile::list_profiles,
            profile::save_profile,
            profile::delete_profile,
            profile::saved_secret,
            profile::import_config,
            install::required_apps,
            install::install_app,
            session::connect,
            session::disconnect,
            session::statuses,
            ssh::ssh_open,
            ssh::shell_open,
            ssh::shell_cwd,
            ssh::scp_run,
            ssh::ssh_read,
            ssh::ssh_write,
            ssh::terminal_prompt_attention,
            ssh::terminal_prompt_os_password,
            ssh::terminal_cancel_os_password,
            ssh::terminal_write_password,
            ssh::ssh_sudo_password,
            ssh::ssh_has_password,
            ssh::ssh_resize,
            ssh::ssh_wait,
            ssh::ssh_close,
            ssh::paste,
            ssh::mono_fonts,
            file_editor::read_local_text, file_editor::write_local_text, file_editor::read_thread_preview,
            file_editor::read_thread_workbook,
            thread_line_blame::agent_line_blame,
            thread_git::thread_git_status, thread_git::thread_git_diff,
            thread_search::thread_search_files, thread_search::thread_search_text, thread_search::global_file_index,
            workspace::vault_value, workspace::browse_folder, workspace::browse_thread_folder, workspace::search_files, workspace::inspect_key, workspace::generate_key, workspace::deploy_key, workspace::key_text, workspace::export_key, workspace::tunnel_stats, workspace::resolve_host,
            netbird::nb_status,
            netbird::nb_profiles,
            netbird::nb_up,
            netbird::nb_down,
            tailscale::ts_status,
            tailscale::ts_up,
            tailscale::ts_down,
            tailscale::ts_accounts,
            tailscale::ts_switch,
            tailscale::ts_add_account,
            acp::acp_start,
            acp::acp_prompt,
            acp::acp_cancel,
            acp::acp_permission,
            acp::acp_set_option,
            acp::acp_stop,
            acp::agent_quota,
            acp::prepare_agent_account,
            agent_versions::agent_version,
            agent_versions::command_available,
            agent_versions::agent_install_update,
            agent_versions::agent_auth_status,
            acp::agent_files, acp::agent_project_icon,
            acp::agent_skills,
            acp::agent_git,
            acp::agent_worktree,
            acp::agent_worktree_remove,
            acp::agent_upload,
            acp::agent_read_file,
            proxy_finder::proxy_import,
            proxy_finder::proxy_check,
            proxy_finder::proxy_fetch_source,
            proxy_exit::proxy_exit_status,
            proxy_exit::proxy_exit_connect,
            proxy_exit::proxy_exit_disconnect,
            proxy_apps::proxy_browsers,
            proxy_apps::proxy_open_browser,
            proxy_apps::proxy_open_agent,
            proxy_browser::proxy_browser_available,
            proxy_browser::proxy_open_vanta_browser,
            proxy_browser::proxy_browser_control,
            browser::browser_proxy,
            browser::browser_tool_result,
            task::task_list, task::task_list_all, task::task_footer, task::task_add, task::task_update, task::task_delete,
            task::task_sync_plan, task::task_finish, task::notify,
            orchestrator::orchestrator_list,
            orchestrator::orchestrator_save,
            orchestrator::orchestrator_delete,
            update::check_update,
            update::install_update,
            open_link,
            ];
            move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
                if !proxy_browser::allows_app_command(invoke.message.webview().label(), invoke.message.command()) {
                    invoke.resolver.reject("Command unavailable in this browser view.");
                    return true;
                }
                handle(invoke)
            }
        })
        .build(context)
        .expect("gagal menjalankan aplikasi")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                remote_access::disable(&app.state::<remote_access::RemoteAccess>());
                app.state::<telegram_remote::TelegramRemote>().disable();
                app.state::<os_password::ActivePrompt>().cancel(None);
                acp::stop_all(app);
                activity_log::ActivityLog::stop(app);
            }
        });
}

/// Buka tautan dari jawaban agent di browser. Hanya web: teksnya bukan dari sumber tepercaya.
#[tauri::command]
fn open_link(app: tauri::AppHandle, url: String) {
    if url.starts_with("https://") || url.starts_with("http://") {
        platform::open_url(&app, &url);
    }
}

#[tauri::command]
fn autostart_enabled(app: tauri::AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    if enabled { al.enable() } else { al.disable() }.map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
struct WebProcessRecovery {
    recent: Vec<std::time::Instant>,
}

#[cfg(target_os = "linux")]
impl WebProcessRecovery {
    const WINDOW: std::time::Duration = std::time::Duration::from_secs(30);
    const MAX_RELOADS: usize = 3;

    fn new() -> Self {
        Self { recent: Vec::new() }
    }

    fn allow(&mut self, now: std::time::Instant) -> bool {
        self.recent.retain(|at| now.saturating_duration_since(*at) < Self::WINDOW);
        if self.recent.len() >= Self::MAX_RELOADS {
            return false;
        }
        self.recent.push(now);
        true
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::WebProcessRecovery;
    use std::time::{Duration, Instant};

    #[test]
    fn web_process_recovery_caps_reloads_within_window() {
        let mut recovery = WebProcessRecovery::new();
        let start = Instant::now();
        assert!(recovery.allow(start));
        assert!(recovery.allow(start + Duration::from_secs(5)));
        assert!(recovery.allow(start + Duration::from_secs(10)));
        assert!(!recovery.allow(start + Duration::from_secs(15)));
        assert!(recovery.allow(start + Duration::from_secs(31)));
    }
}
