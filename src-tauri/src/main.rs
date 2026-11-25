mod daemon;
mod helper;
mod profile;
mod sshexit;
mod tailscale;
mod tray;
mod vpn;

fn main() {
    // Mode helper dijalankan sebagai root lewat daemon atau `pkexec openfortie --helper`.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--helper") => std::process::exit(helper::run()),
        Some("--sshuttle") => std::process::exit(helper::run_sshuttle()),
        Some("--daemon") => std::process::exit(daemon::run_daemon()),
        Some("--via-daemon") => std::process::exit(daemon::run_bridge(args.get(2).map_or("", String::as_str))),
        _ => {}
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(vpn::Vpn::default())
        .manage(sshexit::SshExit::default())
        .setup(|app| Ok(tray::init(app.handle())?))
        // Tutup jendela = sembunyikan ke tray; VPN tetap berjalan. Keluar lewat menu tray.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            profile::list_profiles,
            profile::save_profile,
            profile::delete_profile,
            profile::saved_passwords,
            profile::import_config,
            vpn::connect,
            vpn::disconnect,
            vpn::status,
            sshexit::ssh_status,
            sshexit::ssh_start,
            sshexit::ssh_stop,
            tailscale::ts_get_config,
            tailscale::ts_save_config,
            tailscale::ts_status,
            tailscale::ts_up,
            tailscale::ts_down,
            tailscale::ts_accounts,
            tailscale::ts_switch,
            tailscale::ts_add_account,
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi");
}
