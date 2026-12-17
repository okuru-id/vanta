use crate::i18n::tr;
use crate::profile::{self, Config, Profile};
use crate::session::{self, Phase, Snapshot};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

const ICON_OFF: &[u8] = include_bytes!("../icons/64x64.png");
const ICON_ON: &[u8] = include_bytes!("../icons/tray-on.png");

/// Interval poller status untuk tray (mesh berubah di luar sesi helper).
const POLL: Duration = Duration::from_secs(5);

struct Items {
    status: MenuItem<Wry>,
    disconnect: MenuItem<Wry>,
    show: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// Handle item menu dasar; diganti tiap menu dibangun ulang.
struct ItemsHandle(Mutex<Items>);

/// Snapshot terakhir sesi helper (FortiGate, WireGuard, sshuttle, SSH exit).
struct SessionSnaps(Mutex<Vec<Snapshot>>);

/// Kondisi mesh (Tailscale/NetBird) yang berubah di luar sesi helper.
#[derive(Default, Clone)]
pub(crate) struct MeshState {
    /// tailscaled Running (tersambung ke suatu tailnet).
    ts_running: bool,
    /// ID akun Tailscale yang dipilih, untuk mencocokkan profil.
    ts_selected: String,
    /// Daemon NetBird Connected.
    nb_connected: bool,
    /// Nama profil NetBird yang aktif.
    nb_profile: String,
}
struct MeshHandle(Mutex<MeshState>);

/// Item checkbox per profil (id profil + handle).
struct ConnItems(Mutex<Vec<(String, CheckMenuItem<Wry>)>>);

/// Cache daftar profil dari poller, agar refresh tidak membaca file di main thread.
struct ProfilesCache(Mutex<Vec<Profile>>);

/// Sidik jari daftar profil saat menu terakhir dibangun.
struct MenuFingerprint(Mutex<String>);

/// Kunci sinkronisasi agar cache profil dan sidik jari selalu sejalan.
struct SyncLock(Mutex<()>);

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let profiles = profile::load();
    app.manage(SessionSnaps(Mutex::new(Vec::new())));
    app.manage(MeshHandle(Mutex::new(MeshState::default())));
    app.manage(ProfilesCache(Mutex::new(profiles.clone())));
    app.manage(MenuFingerprint(Mutex::new(fingerprint(&profiles))));
    app.manage(SyncLock(Mutex::new(())));

    let (menu, items, conns) = build_menu(app, &profiles, &[], &MeshState::default())?;
    app.manage(ItemsHandle(Mutex::new(items)));
    app.manage(ConnItems(Mutex::new(conns)));

    TrayIconBuilder::with_id("vanta")
        .icon(Image::from_bytes(ICON_OFF)?)
        .tooltip(format!("Vanta: {}", tr("Terputus", "Disconnected")))
        .menu(&menu)
        .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
        .build(app)?;

    let app = app.clone();
    std::thread::spawn(move || {
        let mut initialized = false;
        loop {
            std::thread::sleep(POLL);
            poll_once(&app, initialized);
            initialized = true;
        }
    });
    Ok(())
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "disconnect" => {
            session::disconnect_all(app);
            // Mesh tidak termasuk sesi helper; putuskan juga bila sedang aktif.
            let mesh = app
                .try_state::<MeshHandle>()
                .map(|m| m.0.lock().unwrap().clone())
                .unwrap_or_default();
            let app = app.clone();
            std::thread::spawn(move || {
                if mesh.ts_running {
                    let _ = crate::tailscale::down(&app);
                }
                if mesh.nb_connected {
                    let _ = crate::netbird::down(&app);
                }
            });
        }
        "show" => show_window(app),
        "quit" => app.exit(0),
        // "status" hanya item teks; "conn:<id>" toggle profil terkait.
        other => {
            if let Some(id) = other.strip_prefix("conn:") {
                toggle_profile(app, id);
            }
        }
    }
}

impl MeshState {
    /// Baca tiap daemon yang diperlukan sekali untuk seluruh daftar.
    pub(crate) fn for_profiles(profiles: &[Profile]) -> Self {
        Self::read(
            profiles.iter().any(|p| matches!(p.config, Config::Tailscale(_))),
            profiles.iter().any(|p| matches!(p.config, Config::Netbird(_))),
        )
    }

    fn read(tailscale: bool, netbird: bool) -> Self {
        let mut mesh = Self::default();
        if tailscale {
            mesh.ts_running = crate::tailscale::ts_status().running();
            if mesh.ts_running {
                mesh.ts_selected = crate::tailscale::selected_account();
            }
        }
        if netbird {
            (mesh.nb_connected, mesh.nb_profile) = crate::netbird::mesh_state();
        }
        mesh
    }

    pub(crate) fn phase(&self, p: &Profile, snaps: &[Snapshot]) -> Phase {
        let connected = match &p.config {
            Config::Tailscale(c) => self.ts_running && (c.account_id.is_empty() || self.ts_selected == c.account_id),
            Config::Netbird(c) => self.nb_connected && self.nb_profile == c.nb_profile,
            _ => return snaps.iter().find(|s| s.id == p.id).map(|s| s.phase).unwrap_or_default(),
        };
        if connected { Phase::Connected } else { Phase::Disconnected }
    }
}

fn profile_connected(p: &Profile, snaps: &[Snapshot], mesh: &MeshState) -> bool {
    mesh.phase(p, snaps) == Phase::Connected
}

/// Klik item profil: connect bila terputus, disconnect bila terhubung.
fn toggle_profile(app: &AppHandle, id: &str) {
    let Ok(profile) = profile::find(id) else { return };
    let snaps = app
        .try_state::<SessionSnaps>()
        .map(|s| s.0.lock().unwrap().clone())
        .unwrap_or_default();
    let mesh = app
        .try_state::<MeshHandle>()
        .map(|m| m.0.lock().unwrap().clone())
        .unwrap_or_default();
    let connected = profile_connected(&profile, &snaps, &mesh);
    let app = app.clone();
    let id = id.to_string();
    // Connect bisa menunggu autentikasi/timeout lama; jangan blok menu.
    std::thread::spawn(move || {
        let r = session::set_connected(&app, &profile, !connected);
        if let Err(e) = r {
            session::log(&app, &id, profile.config.kind(), &format!("ERROR: {e}"));
        }
    });
}

/// Pisahkan profil tray (selain SSH terminal) menjadi grup terurut dan item tanpa grup.
fn group_profiles(profiles: &[Profile]) -> (Vec<(String, Vec<&Profile>)>, Vec<&Profile>) {
    let mut grouped: BTreeMap<(String, String), Vec<&Profile>> = BTreeMap::new();
    let mut ungrouped = Vec::new();
    // SSH terminal tidak punya status terhubung, jadi tidak ikut menu centang.
    for p in profiles.iter().filter(|p| !matches!(p.config, Config::Ssh(_))) {
        let g = p.group.trim();
        if g.is_empty() {
            ungrouped.push(p);
        } else {
            grouped.entry((g.to_lowercase(), g.to_string())).or_default().push(p);
        }
    }
    let groups = grouped.into_iter().map(|((_, name), list)| (name, list)).collect();
    (groups, ungrouped)
}

fn build_menu(
    app: &AppHandle,
    profiles: &[Profile],
    snaps: &[Snapshot],
    mesh: &MeshState,
) -> tauri::Result<(Menu<Wry>, Items, Vec<(String, CheckMenuItem<Wry>)>)> {
    let status = MenuItem::with_id(app, "status", tr("Terputus", "Disconnected"), false, None::<&str>)?;
    let mut conns: Vec<(String, CheckMenuItem<Wry>)> = Vec::new();
    let (groups, ungrouped) = group_profiles(profiles);

    let mut submenus: Vec<Submenu<Wry>> = Vec::with_capacity(groups.len());
    for (group_name, members) in groups {
        let mut items: Vec<CheckMenuItem<Wry>> = Vec::with_capacity(members.len());
        for p in members {
            let checked = profile_connected(p, snaps, mesh);
            let item = CheckMenuItem::with_id(app, format!("conn:{}", p.id), p.name.clone(), checked, true, None::<&str>)?;
            conns.push((p.id.clone(), item.clone()));
            items.push(item);
        }
        let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect();
        submenus.push(Submenu::with_items(app, group_name, true, &refs)?);
    }

    let mut flat: Vec<CheckMenuItem<Wry>> = Vec::with_capacity(ungrouped.len());
    for p in ungrouped {
        let checked = profile_connected(p, snaps, mesh);
        let item = CheckMenuItem::with_id(app, format!("conn:{}", p.id), p.name.clone(), checked, true, None::<&str>)?;
        conns.push((p.id.clone(), item.clone()));
        flat.push(item);
    }

    let disconnect = MenuItem::with_id(app, "disconnect", tr("Disconnect semua", "Disconnect all"), true, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", tr("Tampilkan jendela", "Show window"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", tr("Keluar", "Quit"), true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let mut list: Vec<&dyn IsMenuItem<Wry>> = vec![&status];
    if !submenus.is_empty() || !flat.is_empty() {
        list.push(&sep1);
        for sub in &submenus {
            list.push(sub);
        }
        for item in &flat {
            list.push(item);
        }
    }
    list.push(&sep2);
    list.push(&disconnect);
    list.push(&sep3);
    list.push(&show);
    list.push(&quit);
    let menu = Menu::with_items(app, &list)?;
    Ok((menu, Items { status, disconnect, show, quit }, conns))
}

fn fingerprint(profiles: &[Profile]) -> String {
    profiles
        .iter()
        .filter(|p| !matches!(p.config, Config::Ssh(_)))
        .map(|p| format!("{}\x1f{}\x1f{}\x1e", p.id, p.name, p.group.trim()))
        .collect()
}

fn rebuild_if_changed(app: &AppHandle, profiles: Vec<Profile>) {
    let fp = fingerprint(&profiles);
    let changed = {
        let sync_lock = app.try_state::<SyncLock>();
        let _lock = sync_lock.as_ref().map(|l| l.0.lock().unwrap());
        if let Some(c) = app.try_state::<ProfilesCache>() {
            *c.0.lock().unwrap() = profiles;
        }
        app.try_state::<MenuFingerprint>()
            .map(|f| {
                let mut g = f.0.lock().unwrap();
                let changed = *g != fp;
                if changed {
                    *g = fp;
                }
                changed
            })
            .unwrap_or(false)
    };
    if changed {
        let handle = app.clone();
        // Menu adalah objek toolkit; bangun di main thread dengan cache terbaru.
        let _ = app.run_on_main_thread(move || {
            let profiles = handle
                .try_state::<ProfilesCache>()
                .map(|c| c.0.lock().unwrap().clone())
                .unwrap_or_default();
            let snaps = handle
                .try_state::<SessionSnaps>()
                .map(|s| s.0.lock().unwrap().clone())
                .unwrap_or_default();
            let mesh = handle
                .try_state::<MeshHandle>()
                .map(|m| m.0.lock().unwrap().clone())
                .unwrap_or_default();
            match build_menu(&handle, &profiles, &snaps, &mesh) {
                Ok((menu, items, conns)) => {
                    if let Some(tray) = handle.tray_by_id("vanta") {
                        if tray.set_menu(Some(menu)).is_ok() {
                            if let Some(h) = handle.try_state::<ItemsHandle>() {
                                *h.0.lock().unwrap() = items;
                            }
                            if let Some(c) = handle.try_state::<ConnItems>() {
                                *c.0.lock().unwrap() = conns;
                            }
                        }
                    }
                }
                Err(e) => eprintln!("menu tray: {e}"),
            }
        });
    }
}

/// Segarkan daftar menu tray setelah profil disimpan, dihapus, atau kunci dibuka.
pub fn sync_profiles(app: &AppHandle) {
    let profiles = profile::load();
    rebuild_if_changed(app, profiles);
    refresh(app);
}

/// Ambil status terkini (sesi helper + mesh), perbarui menu bila daftar profil berubah.
fn poll_once(app: &AppHandle, initialized: bool) {
    let profiles = profile::load();
    let mesh = MeshState::read(true, true);
    if let Some(m) = app.try_state::<MeshHandle>() {
        let previous = std::mem::replace(&mut *m.0.lock().unwrap(), mesh.clone());
        for profile in &profiles {
            if matches!(profile.config, Config::Tailscale(_) | Config::Netbird(_)) {
                let phase = mesh.phase(profile, &[]);
                if initialized && phase != previous.phase(profile, &[]) {
                    notify_background(app, &profile.id, phase);
                }
            }
        }
    }
    rebuild_if_changed(app, profiles);
    refresh(app);
}

/// Vue handles notifications while mounted. A headless tray has no phase watcher.
pub(crate) fn notify_background(app: &AppHandle, id: &str, phase: Phase) {
    if app.get_webview_window("main").is_some() { return; }
    let status = match phase {
        Phase::Connected => tr("Terhubung", "Connected"),
        Phase::Disconnected => tr("Terputus", "Disconnected"),
        Phase::Error => tr("Koneksi gagal", "Connection failed"),
        _ => return,
    };
    // Do not wait for the database or OS notifications while holding the session lock.
    let app = app.clone();
    let id = id.to_owned();
    std::thread::spawn(move || {
        if let Ok(profile) = profile::find(&id) {
            crate::task::notify(app, format!("{status} · {}", profile.name), None, None);
        }
    });
}

/// Terapkan teks/ikon tray dari snapshot sesi + status mesh. Dipanggil dari thread mana pun.
pub fn update(app: &AppHandle, snaps: Vec<Snapshot>) {
    if let Some(s) = app.try_state::<SessionSnaps>() {
        *s.0.lock().unwrap() = snaps;
    }
    refresh(app);
}

fn tray_status(connected: usize, busy: bool, failed: bool) -> (String, &'static [u8]) {
    let icon = if connected > 0 { ICON_ON } else { ICON_OFF };
    let text = if busy {
        tr("Memproses…", "Working…").to_string()
    } else if connected > 0 {
        trf!("Terhubung ({connected} koneksi)", "Connected ({connected})")
    } else if failed {
        tr("Gagal", "Failed").to_string()
    } else {
        tr("Terputus", "Disconnected").to_string()
    };
    (text, icon)
}

fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(items) = handle.try_state::<ItemsHandle>() else { return };
        let items = items.0.lock().unwrap();
        let snaps = handle
            .try_state::<SessionSnaps>()
            .map(|s| s.0.lock().unwrap().clone())
            .unwrap_or_default();
        let mesh = handle
            .try_state::<MeshHandle>()
            .map(|m| m.0.lock().unwrap().clone())
            .unwrap_or_default();
        let has = |ps: &[Phase]| snaps.iter().any(|s| ps.contains(&s.phase));
        let busy = has(&[Phase::Connecting, Phase::Reconnecting, Phase::Disconnecting]);
        let mesh_count = [mesh.ts_running, mesh.nb_connected].iter().filter(|c| **c).count();
        let connected = snaps.iter().filter(|s| s.phase == Phase::Connected).count() + mesh_count;
        let (text, icon) = tray_status(connected, busy, has(&[Phase::Error]));
        let _ = items.status.set_text(&text);
        let _ = items.disconnect.set_text(tr("Disconnect semua", "Disconnect all"));
        let _ = items.show.set_text(tr("Tampilkan jendela", "Show window"));
        let _ = items.quit.set_text(tr("Keluar", "Quit"));
        let _ = items.disconnect.set_enabled(connected > 0 || busy);
        if let Some(conns) = handle.try_state::<ConnItems>() {
            let profiles = handle
                .try_state::<ProfilesCache>()
                .map(|c| c.0.lock().unwrap().clone())
                .unwrap_or_default();
            let conns = conns.0.lock().unwrap();
            for (id, item) in conns.iter() {
                if let Some(p) = profiles.iter().find(|p| p.id == *id) {
                    let _ = item.set_checked(profile_connected(p, &snaps, &mesh));
                }
            }
        }
        if let Some(tray) = handle.tray_by_id("vanta") {
            let _ = tray.set_tooltip(Some(format!("{}: {text}", crate::platform::app_name())));
            if let Ok(img) = Image::from_bytes(icon) {
                let _ = tray.set_icon(Some(img));
            }
        }
    });
}

pub fn show_window(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Err(error) = crate::desktop::show(&handle) {
            eprintln!("Vanta: gagal membuka jendela: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::{Forti, Ssh};

    #[test]
    fn tray_stays_green_while_a_connection_is_active() {
        assert_eq!(tray_status(0, false, false).1, ICON_OFF);
        assert_eq!(tray_status(0, true, false).1, ICON_OFF);
        assert_eq!(tray_status(0, false, true).1, ICON_OFF);
        assert_eq!(tray_status(1, false, false).1, ICON_ON);
        assert_eq!(tray_status(1, true, false).1, ICON_ON);
    }

    fn vpn(id: &str, name: &str, group: &str) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            auto_reconnect: true,
            group: group.into(),
            config: Config::Fortigate(Forti::default()),
        }
    }

    fn ssh(id: &str, name: &str, group: &str) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            auto_reconnect: true,
            group: group.into(),
            config: Config::Ssh(Ssh::default()),
        }
    }

    #[test]
    fn mesh_phase_matches_the_active_account_or_profile() {
        let mesh = MeshState {
            ts_running: true, ts_selected: "office".into(),
            nb_connected: true, nb_profile: "work".into(),
        };
        let mut p = vpn("1", "Office", "");
        for (account, phase) in [("", Phase::Connected), ("office", Phase::Connected), ("other", Phase::Disconnected)] {
            p.config = Config::Tailscale(crate::tailscale::TsConfig { account_id: account.into(), ..Default::default() });
            assert_eq!(mesh.phase(&p, &[]), phase);
        }
        for (name, phase) in [("work", Phase::Connected), ("other", Phase::Disconnected)] {
            p.config = Config::Netbird(crate::netbird::NbConfig { nb_profile: name.into(), ..Default::default() });
            assert_eq!(mesh.phase(&p, &[]), phase);
        }
    }

    #[test]
    fn groups_are_sorted_case_insensitively_and_ungrouped_stay_below() {
        let profiles = vec![
            ssh("s1", "Prod SSH", "OnlySsh"),
            vpn("1", "Office", "Work"),
            vpn("2", "Home", ""),
            vpn("3", "Lab", "alpha"),
            vpn("4", "Staging", "Work "),
            vpn("5", "Backup", "  "),
        ];
        let (groups, ungrouped) = group_profiles(&profiles);
        let group_names: Vec<&str> = groups.iter().map(|(g, _)| g.as_str()).collect();
        assert_eq!(group_names, vec!["alpha", "Work"]);
        assert_eq!(groups[0].1.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["3"]);
        assert_eq!(groups[1].1.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["1", "4"]);
        assert_eq!(ungrouped.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), vec!["2", "5"]);
    }

    #[test]
    fn fingerprint_tracks_group_name_and_excludes_ssh() {
        let base = vec![vpn("1", "Office", "Work"), ssh("s1", "Server", "Infra")];
        let renamed = vec![vpn("1", "Office 2", "Work"), ssh("s1", "Server", "Infra")];
        let regrouped = vec![vpn("1", "Office", "Personal"), ssh("s1", "Server", "Infra")];
        let ssh_changed = vec![vpn("1", "Office", "Work"), ssh("s1", "Server 2", "Other")];
        assert_eq!(fingerprint(&base), fingerprint(&ssh_changed));
        assert_ne!(fingerprint(&base), fingerprint(&renamed));
        assert_ne!(fingerprint(&base), fingerprint(&regrouped));
    }
}
