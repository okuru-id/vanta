use crate::vpn::{self, Phase, Snapshot};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

const ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");
const ICON_BUSY: &[u8] = include_bytes!("../icons/tray-busy.png");
const ICON_ON: &[u8] = include_bytes!("../icons/tray-on.png");

struct Items {
    status: MenuItem<Wry>,
    connect: MenuItem<Wry>,
    disconnect: MenuItem<Wry>,
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Terputus", false, None::<&str>)?;
    let connect = MenuItem::with_id(app, "connect", "Connect", true, None::<&str>)?;
    let disconnect = MenuItem::with_id(app, "disconnect", "Disconnect", false, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", "Tampilkan jendela", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Keluar", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &PredefinedMenuItem::separator(app)?,
            &connect,
            &disconnect,
            &PredefinedMenuItem::separator(app)?,
            &show,
            &quit,
        ],
    )?;

    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_OFF)?)
        .tooltip("OpenFortie: Terputus")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "connect" => vpn::connect_last(app),
            "disconnect" => vpn::stop_vpn(app, &app.state::<vpn::Vpn>()),
            "show" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    app.manage(Items { status, connect, disconnect });
    Ok(())
}

pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Dipanggil setiap status VPN berubah. Dijalankan di main thread agar tidak
/// memblokir thread yang sedang memegang lock VPN.
pub fn update(app: &AppHandle, snap: Snapshot) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(items) = handle.try_state::<Items>() else { return };
        let (label, icon) = match snap.phase {
            Phase::Disconnected => ("Terputus", ICON_OFF),
            Phase::Connecting => ("Menghubungkan…", ICON_BUSY),
            Phase::Connected => ("Terhubung", ICON_ON),
            Phase::Reconnecting => ("Menghubungkan ulang…", ICON_BUSY),
            Phase::Disconnecting => ("Memutuskan…", ICON_BUSY),
            Phase::Error => ("Gagal", ICON_OFF),
        };
        let text = if snap.message.is_empty() { label.to_string() } else { format!("{label}: {}", snap.message) };
        let busy = matches!(snap.phase, Phase::Connecting | Phase::Connected | Phase::Reconnecting);
        let _ = items.status.set_text(&text);
        let _ = items.connect.set_enabled(matches!(snap.phase, Phase::Disconnected | Phase::Error));
        let _ = items.disconnect.set_enabled(busy);
        if let Some(tray) = handle.tray_by_id("main") {
            let _ = tray.set_tooltip(Some(format!("OpenFortie: {text}")));
            if let Ok(img) = Image::from_bytes(icon) {
                let _ = tray.set_icon(Some(img));
            }
        }
    });
}
