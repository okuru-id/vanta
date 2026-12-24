// Windows: tanpa jendela konsol.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Sebagian helper hanya untuk Linux; macOS belum punya helper sama sekali.
#![cfg_attr(not(target_os = "linux"), allow(dead_code, unused_imports))]

#[macro_use]
mod i18n;
mod acp;
mod agent_providers;
mod jcode;
mod opencode;
mod pi_mcp;
mod activity_log;
mod agent_versions;
mod browser;
mod browser_webview;
#[cfg_attr(windows, path = "daemon_windows.rs")]
#[cfg_attr(not(any(target_os = "linux", windows)), path = "daemon_stub.rs")]
mod daemon;
mod db;
mod docker;
mod file_editor;
mod thread_line_blame;
mod thread_git;
mod thread_search;
mod helper;
mod install;
mod mcp_vpn;
mod mcp_workspace;
mod mcp_operations;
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
#[cfg(target_os = "linux")]
mod terminal_ssh;
#[cfg_attr(not(windows), allow(dead_code))]
mod supervise;
mod tailscale;
mod tray;
mod desktop;
mod update;
#[cfg(target_os = "linux")]
mod webkit_refresh;
#[cfg(windows)]
mod win;
#[cfg(target_os = "linux")]
mod window_resize;
mod wireguard;
mod musik;
mod video;
mod workspace;

use tauri::Manager;

// glibc raises its mmap threshold after large frees. Repeated history loads
// can then leave multi-MiB buffers resident in each worker's heap.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn configure_desktop_allocator() {
    // SAFETY: glibc accepts these positive byte thresholds. Set them before
    // starting GTK and Tauri workers, only in the desktop process.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 64 * 1024);
    }
}

fn main() {
    // ssh memanggil vanta sebagai askpass dengan teks prompt sebagai argumen, jadi cek ini dulu.
    if let Ok(id) = std::env::var(ssh::ASKPASS_ENV) {
        std::process::exit(ssh::run_askpass(&id));
    }
    // Bridge stdio MCP untuk agent ACP (lihat browser.rs).
    {
        let args: Vec<String> = std::env::args().collect();
        match args.get(1).map(String::as_str) {
            Some("agent") => std::process::exit(acp::cli::run(&args[2..])),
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

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    configure_desktop_allocator();
    #[cfg(target_os = "linux")]
    desktop::configure_webview_env();

    let context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    let context = {
        let mut context = context;
        // Retain the configured dimensions, capabilities and URL for on-demand creation.
        for window in &mut context.config_mut().app.windows {
            if window.label == "main" { window.create = false; }
        }
        context
    };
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
        .manage(desktop::Desktop::default())
        .manage(session::Sessions::default())
        .manage(ssh::Terminals::default())
        .manage(os_password::ActivePrompt::default())
        .manage(acp::Acp::default())
        .manage(resource_usage::ResourceMonitor::default())
        .manage(proxy_exit::ProxyExit::default())
        .manage(proxy_browser::BrowserWindows::default())
        .manage(browser_webview::AgentBrowsers::default())
        .manage(remote_access::RemoteAccess::default())
        .manage(telegram_remote::TelegramRemote::default())
        .manage(video::Video::default())
        // Halaman dimuat ulang = tab terminalnya hilang, jadi sesinya ikut ditutup.
        .on_page_load(|webview, payload| {
            if webview.label() == "main" && payload.event() == tauri::webview::PageLoadEvent::Started {
                desktop::loading(webview.app_handle());
                remote_access::disable(&webview.state::<remote_access::RemoteAccess>());
                webview.state::<telegram_remote::TelegramRemote>().disable();
                webview.state::<os_password::ActivePrompt>().cancel(None);
                webview.state::<ssh::Terminals>().close_all();
                browser_webview::close_all(webview.app_handle());
                acp::stop_all(webview.app_handle());
            }
        })
        .setup(|app| {
            // Tanpa master password basis data langsung terbuka: jalankan retensi riwayat
            // agent di latar belakang. Dengan master password, dijalankan setelah unlock.
            if db::master_status().map(|status| status.unlocked).unwrap_or(false) {
                db::schedule_history_trim();
            }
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
            #[cfg(not(target_os = "linux"))]
            // Judul jendela membedakan instance dev dari app terinstall yang berjalan bersamaan.
            if platform::is_dev() {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.set_title(platform::app_name());
                }
            }
            // Linux memulai --hidden tanpa WebView. Setelah pembaruan, tetap tampilkan UI.
            let updated = update::just_updated();
            if updated || !std::env::args().any(|a| a == "--hidden") {
                desktop::show(app.handle())?;
            }
            Ok(())
        })
        // Tutup jendela = sembunyikan ke tray; VPN tetap berjalan. Keluar lewat menu tray.
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if window.hide().is_ok() {
                        desktop::hidden(window.app_handle());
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
            telegram_access::telegram_start, telegram_access::telegram_resume, telegram_access::telegram_stop,
            telegram_access::telegram_clear_token, telegram_access::telegram_status,
            telegram_access::telegram_claim, telegram_access::telegram_complete,
            telegram_access::telegram_progress, telegram_access::telegram_finish,
            desktop::main_ready, desktop::sleep_main,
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
            db::chat_history_trim,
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
            db::db_backup,
            db::db_restore,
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
            docker::docker_run,
            ssh::ssh_open,
            ssh::shell_open,
            ssh::shell_cwd,
            ssh::shell_ssh_target,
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
            file_editor::read_local_text, file_editor::write_local_text, file_editor::read_thread_preview, file_editor::save_studio_code, file_editor::save_studio_image, file_editor::save_studio_document,
            file_editor::read_thread_workbook, file_editor::save_context_stats,
            thread_line_blame::agent_line_blame,
            thread_git::thread_git_status, thread_git::thread_git_diff,
            thread_search::thread_search_files, thread_search::thread_search_text, thread_search::global_file_index,
            workspace::vault_value, workspace::browse_folder, workspace::browse_thread_folder, workspace::search_files, workspace::inspect_key, workspace::generate_key, workspace::deploy_key, workspace::key_text, workspace::export_key, workspace::tunnel_stats, workspace::resolve_host,
            video::video_status, video::video_models, video::video_ask, video::video_voices, video::video_speak, video::video_convert, video::video_music,
            video::video_recording_import, video::video_recording, video::video_recording_delete, video::video_render_start, video::video_render_frames, video::video_render_finish, video::video_render_cancel,
            video::video_results, video::video_open,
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
            acp::claude_usage,
            acp::prepare_agent_account,
            agent_versions::agent_version,
            agent_versions::command_available,
            agent_versions::agent_install_update,
            agent_versions::agent_auth_status,
            agent_versions::pi_test_connection,
            agent_versions::pi_provider_config,
            agent_versions::pi_add_provider,
            agent_versions::pi_update_provider,
            agent_versions::pi_remove_provider,
            agent_versions::pi_fetch_provider_models,
            opencode::opencode_provider_config,
            opencode::opencode_add_provider,
            opencode::opencode_update_provider,
            opencode::opencode_remove_provider,
            opencode::opencode_fetch_provider_models,
            agent_providers::agent_provider_test_connection,
            acp::agent_files, acp::agent_project_icon,
            acp::agent_skills,
            acp::agent_ssh_dir,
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
            proxy_browser::detach_browser,
            proxy_browser::browser_window_tabs,
            browser::browser_proxy,
            browser::browser_tool_result,
            browser_webview::agent_browser_available,
            browser_webview::agent_browser_open,
            browser_webview::agent_browser_navigate,
            browser_webview::agent_browser_set_bounds,
            browser_webview::agent_browser_reload,
            browser_webview::agent_browser_close,
            browser_webview::agent_browser_close_all,
            browser_webview::agent_browser_devtools,
            browser_webview::agent_browser_set_zoom,
            browser_webview::agent_browser_set_pick,
            browser_webview::agent_browser_drain_events,
            browser_webview::agent_browser_exec,
            browser_webview::agent_browser_screenshot,
            browser_webview::agent_browser_crop_screenshot,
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
            if let tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } = &event {
                proxy_browser::destroyed(app, label);
            }
            #[cfg(target_os = "linux")]
            match &event {
                // Closing the last WebView must not end the VPN/tray process. Explicit
                // quit and updater restart requests carry an exit code.
                tauri::RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
                tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. }
                    if label == "main" => desktop::destroyed(app),
                _ => {}
            }
            if let tauri::RunEvent::Exit = event {
                remote_access::disable(&app.state::<remote_access::RemoteAccess>());
                app.state::<telegram_remote::TelegramRemote>().disable();
                app.state::<os_password::ActivePrompt>().cancel(None);
                mcp_operations::stop_all();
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
