#[macro_use]
mod i18n;
mod daemon;
mod helper;
mod netbird;

mod profile;
mod platform;
mod session;
mod tailscale;
mod tray;
mod wireguard;

fn main() {
    // Mode helper dijalankan sebagai root lewat daemon atau `pkexec openfortie --helper`.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--helper") => std::process::exit(helper::run()),
        Some("--sshuttle") => std::process::exit(helper::run_sshuttle()),
        Some("--wireguard") => std::process::exit(wireguard::run_helper()),
        Some("--daemon") => std::process::exit(daemon::run_daemon()),
        Some("--via-daemon") => std::process::exit(daemon::run_bridge(args.get(2).map_or("", String::as_str))),
        _ => {}
    }

    i18n::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(session::Sessions::default())
        .setup(|app| Ok(tray::init(app.handle())?))
        // Tutup jendela = sembunyikan ke tray; VPN tetap berjalan. Keluar lewat menu tray.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            i18n::set_locale,
            profile::list_profiles,
            profile::save_profile,
            profile::delete_profile,
            profile::saved_secret,
            profile::import_config,
            session::connect,
            session::disconnect,
            session::statuses,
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
        ])
        .run(tauri::generate_context!())
        .expect("gagal menjalankan aplikasi");
}
