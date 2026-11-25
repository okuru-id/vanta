use crate::session::{self, Phase, Snapshot};
use crate::i18n::tr;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

const ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");
const ICON_BUSY: &[u8] = include_bytes!("../icons/tray-busy.png");
const ICON_ON: &[u8] = include_bytes!("../icons/tray-on.png");

struct Items {
    status: MenuItem<Wry>,
    disconnect: MenuItem<Wry>,
    show: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", tr("Terputus", "Disconnected"), false, None::<&str>)?;
    let connect = MenuItem::with_id(app, "connect", "Connect", true, None::<&str>)?;
    let disconnect = MenuItem::with_id(app, "disconnect", tr("Disconnect semua", "Disconnect all"), false, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", tr("Tampilkan jendela", "Show window"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", tr("Keluar", "Quit"), true, None::<&str>)?;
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
        .tooltip(format!("OpenFortie: {}", tr("Terputus", "Disconnected")))
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "connect" => session::connect_last(app),
            "disconnect" => session::disconnect_all(app),
            "show" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    app.manage(Items { status, disconnect, show, quit });
    Ok(())
}

pub fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Dipanggil setiap status sesi berubah. Dijalankan di main thread agar tidak
/// memblokir thread yang sedang memegang lock sesi.
pub fn update(app: &AppHandle, snaps: Vec<Snapshot>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(items) = handle.try_state::<Items>() else { return };
        let has = |ps: &[Phase]| snaps.iter().any(|s| ps.contains(&s.phase));
        let busy = [Phase::Connecting, Phase::Reconnecting, Phase::Disconnecting];
        let connected = snaps.iter().filter(|s| s.phase == Phase::Connected).count();
        let (text, icon) = if has(&busy) {
            (tr("Memproses…", "Working…").to_string(), ICON_BUSY)
        } else if connected > 0 {
            (trf!("Terhubung ({connected} koneksi)", "Connected ({connected})"), ICON_ON)
        } else if has(&[Phase::Error]) {
            (tr("Gagal", "Failed").to_string(), ICON_OFF)
        } else {
            (tr("Terputus", "Disconnected").to_string(), ICON_OFF)
        };
        let _ = items.status.set_text(&text);
        let _ = items.disconnect.set_text(tr("Disconnect semua", "Disconnect all"));
        let _ = items.show.set_text(tr("Tampilkan jendela", "Show window"));
        let _ = items.quit.set_text(tr("Keluar", "Quit"));
        let _ = items.disconnect.set_enabled(connected > 0 || has(&busy));
        if let Some(tray) = handle.tray_by_id("main") {
            let _ = tray.set_tooltip(Some(format!("OpenFortie: {text}")));
            if let Ok(img) = Image::from_bytes(icon) {
                let _ = tray.set_icon(Some(img));
            }
        }
    });
}
