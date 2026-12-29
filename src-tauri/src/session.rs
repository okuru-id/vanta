//! Session manager untuk koneksi yang dijalankan helper root (FortiGate, Exit SSH).
//!
//! Satu sesi per koneksi; beberapa koneksi boleh aktif bersamaan. Sesi memegang
//! state machine, timeout, dan reconnect otomatis. Yang khusus per tipe hanya `Spec`.
//! Tailscale tidak lewat sini: statusnya dikelola tailscaled (lihat tailscale.rs).

use crate::helper::{Request, SshRequest, SSHUTTLE_STARTED_MARKER, STARTED_MARKER};
use crate::i18n::tr;
use crate::profile::{self, Config, SshAuth};
use crate::wireguard::{self, WgRequest};
use crate::openvpn::{self, OvpnRequest};
use serde::Serialize;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

/// Batas tunggu helper mulai (dialog pkexec bila tanpa daemon).
const AUTH_TIMEOUT: Duration = Duration::from_secs(60);
/// Batas tunggu tunnel terbentuk setelah helper mulai.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RECONNECT: u32 = 5;
/// Jeda sebelum percobaan ke-1, 2, 3, ... (percobaan >5 memakai jeda terakhir).
const RECONNECT_DELAYS: [u64; 5] = [2, 5, 10, 20, 30];

#[derive(Serialize, Clone, Copy, PartialEq, Default, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    Disconnecting,
    Error,
}

#[derive(Serialize, Clone, Default)]
pub struct Snapshot {
    pub id: String,
    pub phase: Phase,
    pub message: String,
    pub connected_at: Option<i64>,
}

/// Yang berbeda per tipe koneksi.
struct Spec {
    mode: &'static str,
    request: String,
    started: &'static str,
    connected: &'static str,
    connected_msg: String,
    host: String,
    /// Kenali penyebab gagal dari output ssh (fatal, permission denied, ...).
    ssh_hints: bool,
}

fn json<T: Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

fn spec(p: &profile::Profile, secret: Option<String>) -> Result<Spec, String> {
    match &p.config {
        Config::Fortigate(f) => {
            let password = secret.ok_or_else(|| {
                tr(
                    "Password kosong. Isi password, atau isi password di form koneksi lalu klik Simpan",
                    "Password is empty. Enter a password, or enter it in the connection form and click Save",
                )
            })?;
            Ok(Spec {
                mode: "--helper",
                request: json(&Request { profile: f.clone(), password })?,
                started: STARTED_MARKER,
                connected: "Tunnel is up and running",
                connected_msg: trf!("Terhubung ke {}", "Connected to {}", f.host),
                host: f.host.clone(),
                ssh_hints: false,
            })
        }
        Config::SshExit(s) => {
            let (password, key, passphrase) = match (s.auth, secret) {
                (SshAuth::Password, Some(pw)) => (Some(pw), None, None),
                // Password dikosongkan: pakai key bawaan di ~/.ssh.
                (SshAuth::Password, None) => (None, Some(crate::ssh::read_key("")?), None),
                (SshAuth::Key, passphrase) => (None, Some(crate::ssh::read_key(&s.key_path)?), passphrase),
            };
            let req = SshRequest { host: s.host.clone(), user: s.user.clone(), port: s.port, password, key, passphrase, host_keys: Vec::new() };
            Ok(Spec {
                mode: "--sshuttle",
                request: json(&req)?,
                started: SSHUTTLE_STARTED_MARKER,
                connected: "Connected to server",
                connected_msg: trf!("Trafik dialihkan lewat {}", "Traffic routed through {}", s.host),
                host: s.host.clone(),
                ssh_hints: true,
            })
        }
        Config::Ssh(_) => Err(tr("Koneksi SSH dibuka di terminal", "SSH connections open in a terminal").into()),
        Config::Wireguard(w) => {
            let private_key = secret.ok_or_else(|| {
                tr("Private key kosong. Isi private key lalu klik Simpan", "Private key is empty. Enter it and click Save")
            })?;
            let host = wireguard::endpoint(&w.config);
            Ok(Spec {
                mode: "--wireguard",
                request: json(&WgRequest { iface: wireguard::iface(&p.id), config: w.config.clone(), private_key })?,
                started: STARTED_MARKER,
                connected: wireguard::UP_MARKER,
                connected_msg: trf!("Terhubung ke {}", "Connected to {}", host),
                host,
                ssh_hints: false,
            })
        }
        Config::Openvpn(o) => {
            if o.needs_auth() && secret.is_none() {
                return Err(tr(
                    "Password kosong. Isi password, atau isi password di form koneksi lalu klik Simpan",
                    "Password is empty. Enter a password, or enter it in the connection form and click Save",
                )
                .into());
            }
            let host = openvpn::remote_host(&o.config);
            Ok(Spec {
                mode: "--openvpn",
                request: json(&OvpnRequest { config: o.config.clone(), username: o.username.clone(), password: secret })?,
                started: STARTED_MARKER,
                connected: openvpn::UP_MARKER,
                connected_msg: trf!("Terhubung ke {}", "Connected to {}", host),
                host,
                ssh_hints: false,
            })
        }
        Config::Tailscale(_) | Config::Netbird(_) => {
            Err(tr("Koneksi mesh tidak dijalankan lewat helper", "Mesh connections do not run through the helper").into())
        }
    }
}

#[derive(Default)]
struct Sess {
    snap: Snapshot,
    stdin: Option<ChildStdin>,
    child: Option<Arc<Mutex<Child>>>,
    generation: u64,
    started: Option<Instant>,
    last_error: String,
    /// Tunnel pernah naik di sesi ini. Hanya sesi seperti ini yang di-reconnect otomatis.
    session_up: bool,
    attempt: u32,
    /// Token untuk membatalkan timer reconnect yang tertunda.
    reconnect_token: u64,
}

#[derive(Default)]
struct Inner {
    sessions: HashMap<String, Sess>,
    /// Koneksi terakhir yang di-Connect pengguna, untuk menu tray.
    last: String,
}

#[derive(Default, Clone)]
pub struct Sessions(Arc<Mutex<Inner>>);

#[derive(Serialize, Clone)]
struct LogLine<'a> {
    id: &'a str,
    kind: &'a str,
    line: &'a str,
}

/// Log untuk panel log UI. `id` kosong = bukan milik satu koneksi.
pub fn log(app: &AppHandle, id: &str, kind: &str, line: &str) {
    if let Some((level, detail)) = crate::activity_log::provider_issue(line) {
        let source = if kind == "update" { "update" } else { "vpn" };
        crate::activity_log::record(app, level, source, "provider_message", detail, id);
    }
    let _ = app.emit("conn-log", LogLine { id, kind, line });
}

/// Ubah fase sesi `id` dan kabari UI + tray.
fn update(app: &AppHandle, g: &mut Inner, id: &str, phase: Phase, message: impl Into<String>) {
    use crate::activity_log::Level;
    if g.sessions.get(id).map(|session| session.snap.phase) != Some(phase) {
        let (level, detail) = match phase {
            Phase::Disconnected => (Level::Info, "disconnected"),
            Phase::Connecting => (Level::Info, "connecting"),
            Phase::Connected => (Level::Info, "connected"),
            Phase::Reconnecting => (Level::Anomaly, "reconnecting"),
            Phase::Disconnecting => (Level::Info, "disconnecting"),
            Phase::Error => (Level::Error, "connection_failed"),
        };
        crate::activity_log::record(app, level, "vpn", "connection_state", detail, id);
        crate::tray::notify_background(app, id, phase);
    }
    let connected_at = (phase == Phase::Connected).then(|| {
        g.sessions.get(id).and_then(|session| session.snap.connected_at)
            .unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64)
    });
    let snap = Snapshot { id: id.to_string(), phase, message: message.into(), connected_at };
    let _ = app.emit("conn-status", snap.clone());
    g.sessions.entry(id.to_string()).or_default().snap = snap;
    let all: Vec<Snapshot> = g.sessions.values().map(|s| s.snap.clone()).collect();
    crate::tray::update(app, all);
}

fn stop(s: &mut Sess) {
    if let Some(mut stdin) = s.stdin.take() {
        let _ = writeln!(stdin, "stop");
    }
}

/// Gambar ulang tray, mis. setelah bahasa diganti.
pub fn refresh_tray(app: &AppHandle) {
    let all = app.state::<Sessions>().0.lock().unwrap().sessions.values().map(|s| s.snap.clone()).collect();
    crate::tray::update(app, all);
}

#[tauri::command]
pub fn statuses(state: State<Sessions>) -> Vec<Snapshot> {
    state.0.lock().unwrap().sessions.values().map(|s| s.snap.clone()).collect()
}

#[tauri::command]
pub fn connect(app: AppHandle, state: State<Sessions>, id: String, secret: Option<String>, remember: bool) -> Result<(), String> {
    start(&app, state.inner(), &id, secret, remember, 0)
}

#[tauri::command]
pub fn disconnect(app: AppHandle, state: State<Sessions>, id: String) {
    stop_session(&app, state.inner(), &id);
}

/// Tray dan MCP memakai jalur yang sama, termasuk daemon mesh.
pub fn set_connected(app: &AppHandle, p: &profile::Profile, connected: bool) -> Result<(), String> {
    match (&p.config, connected) {
        (Config::Tailscale(_), true) => crate::tailscale::up(app, &p.id),
        (Config::Tailscale(_), false) => crate::tailscale::down(app),
        (Config::Netbird(_), true) => crate::netbird::up(app, &p.id),
        (Config::Netbird(_), false) => crate::netbird::down(app),
        (_, true) => connect(app.clone(), app.state(), p.id.clone(), None, false),
        (_, false) => {
            disconnect(app.clone(), app.state(), p.id.clone());
            Ok(())
        }
    }
}

/// Pastikan VPN terkait sudah aktif sebelum menjalankan koneksi SSH.
/// Jika VPN belum berjalan, aktifkan dulu dan tunggu sampai terhubung.
pub fn ensure_connected(app: &AppHandle, vpn_id: &str) -> Result<(), String> {
    let vpn_id = vpn_id.trim();
    if vpn_id.is_empty() {
        return Ok(());
    }
    let vpn = profile::find(vpn_id)
        .map_err(|_| tr("VPN terkait tidak ditemukan", "Linked VPN not found").to_string())?;
    if matches!(vpn.config, Config::Ssh(_)) {
        return Err(tr("Profil terkait bukan VPN", "Linked profile is not a VPN").into());
    }
    let label = vpn.label();

    if matches!(vpn.config, Config::Tailscale(_) | Config::Netbird(_)) {
        let mesh = crate::tray::MeshState::for_profiles(std::slice::from_ref(&vpn));
        if mesh.phase(&vpn, &[]) == Phase::Connected {
            return Ok(());
        }
        return set_connected(app, &vpn, true)
            .map_err(|e| trf!("Gagal mengaktifkan VPN {label}: {e}", "Failed to activate VPN {label}: {e}"));
    }

    let sessions = app.state::<Sessions>();
    let current_state = || {
        sessions
            .0
            .lock()
            .unwrap()
            .sessions
            .get(&vpn.id)
            .map(|s| (s.snap.phase, s.snap.message.clone()))
            .unwrap_or_else(|| (Phase::Disconnected, String::new()))
    };

    let (mut phase, _) = current_state();
    if phase == Phase::Connected {
        return Ok(());
    }

    if phase == Phase::Disconnecting {
        let stop_deadline = Instant::now() + Duration::from_secs(10);
        while phase == Phase::Disconnecting && Instant::now() < stop_deadline {
            std::thread::sleep(Duration::from_millis(150));
            phase = current_state().0;
        }
    }

    if matches!(phase, Phase::Disconnected | Phase::Error) {
        if let Err(e) = start(app, sessions.inner(), &vpn.id, None, false, 0) {
            // Sesi lain mungkin baru saja mulai menghubungkan VPN yang sama.
            let (now, _) = current_state();
            if now == Phase::Connected {
                return Ok(());
            }
            if !matches!(now, Phase::Connecting | Phase::Reconnecting) {
                return Err(trf!("Gagal mengaktifkan VPN {label}: {e}", "Failed to activate VPN {label}: {e}"));
            }
        }
    }

    let deadline = Instant::now() + AUTH_TIMEOUT + CONNECT_TIMEOUT;
    loop {
        let (phase, message) = current_state();
        match phase {
            Phase::Connected => return Ok(()),
            Phase::Connecting | Phase::Reconnecting => {
                if Instant::now() >= deadline {
                    return Err(trf!(
                        "Waktu tunggu aktivasi VPN {label} habis",
                        "Timed out waiting for VPN {label} to connect"
                    ));
                }
                std::thread::sleep(Duration::from_millis(150));
            }
            Phase::Error => {
                let detail = if message.trim().is_empty() {
                    tr("Koneksi gagal", "Connection failed").to_string()
                } else {
                    message
                };
                return Err(trf!(
                    "Gagal mengaktifkan VPN {label}: {detail}",
                    "Failed to activate VPN {label}: {detail}"
                ));
            }
            Phase::Disconnected | Phase::Disconnecting => {
                return Err(trf!(
                    "VPN {label} gagal terhubung",
                    "VPN {label} failed to connect"
                ));
            }
        }
    }
}

/// Putus semua sesi (menu tray).
pub fn disconnect_all(app: &AppHandle) {
    let sessions = app.state::<Sessions>().inner().clone();
    let ids: Vec<String> = sessions.0.lock().unwrap().sessions.keys().cloned().collect();
    for id in ids {
        stop_session(app, &sessions, &id);
    }
}

/// Tidak ada sesi yang aktif atau masih diputus.
pub fn all_stopped(app: &AppHandle) -> bool {
    let g = app.state::<Sessions>().inner().0.lock().unwrap();
    g.sessions.values().all(|s| matches!(s.snap.phase, Phase::Disconnected | Phase::Error))
}

/// Windows: batasan FortiGate dan exit lewat SSH, yang dijalankan sing-box. Diperiksa sebelum
/// dialog UAC muncul.
fn check_sing_box(p: &profile::Profile, g: &Inner) -> Result<(), String> {
    let uses = |c: &Config| matches!(c, Config::Fortigate(_) | Config::SshExit(_));
    if !uses(&p.config) {
        return Ok(());
    }
    if matches!(&p.config, Config::Fortigate(f) if !f.set_routes && !f.exit_node) {
        return Err(tr(
            "Di Windows, nyalakan \"Pasang route dari server\" atau \"Semua trafik lewat VPN\"",
            "On Windows, turn on \"Install routes from server\" or \"Route all traffic through VPN\"",
        )
        .into());
    }
    // Dua sing-box sama-sama mengambil default route, dan trafiknya bisa berputar di antara keduanya.
    let other = g.sessions.iter().find_map(|(id, s)| {
        let active = *id != p.id && !matches!(s.snap.phase, Phase::Disconnected | Phase::Error);
        active.then(|| profile::find(id).ok()).flatten().filter(|o| uses(&o.config))
    });
    match other {
        Some(o) => Err(trf!(
            "Di Windows, hanya satu koneksi FortiGate atau Exit SSH yang bisa aktif. Putuskan {} dulu",
            "On Windows, only one FortiGate or SSH Exit connection can be active. Disconnect {} first",
            o.name
        )),
        None => Ok(()),
    }
}

/// `attempt` = 0 untuk koneksi yang dimulai pengguna; >0 untuk percobaan reconnect.
fn start(app: &AppHandle, sessions: &Sessions, id: &str, secret: Option<String>, remember: bool, attempt: u32) -> Result<(), String> {
    let p = profile::find(id)?;
    p.validate()?;
    let secret = match secret.filter(|s| !s.is_empty()) {
        Some(s) => {
            if remember {
                if let Err(e) = profile::set_secret(id, &s) {
                    log(app, id, p.config.kind(), &format!("WARN:   {e}"));
                }
            }
            Some(s)
        }
        None => profile::get_secret(id),
    };
    let spec = spec(&p, secret)?;

    let mut g = sessions.0.lock().unwrap();
    if cfg!(windows) {
        check_sing_box(&p, &g)?;
    }
    let s = g.sessions.entry(id.to_string()).or_default();
    if attempt == 0 {
        if !matches!(s.snap.phase, Phase::Disconnected | Phase::Error) {
            return Err("Koneksi ini masih berjalan".into());
        }
        s.session_up = false;
        s.reconnect_token += 1;
    } else if s.snap.phase != Phase::Reconnecting {
        return Err("Reconnect dibatalkan".into());
    }

    let mut child = crate::daemon::privileged_command(spec.mode)?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| trf!("Gagal menjalankan helper: {e}", "Failed to run helper: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{}", spec.request).map_err(|e| e.to_string())?;
    let streams: [Box<dyn Read + Send>; 2] =
        [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    let child = Arc::new(Mutex::new(child));

    s.stdin = Some(stdin);
    s.child = Some(child.clone());
    s.generation += 1;
    s.started = None;
    s.last_error.clear();
    s.attempt = attempt;
    let gen = s.generation;
    if attempt == 0 {
        g.last = id.to_string();
    }
    let msg = match attempt {
        0 if !crate::daemon::available() => tr("Menunggu autentikasi admin…", "Waiting for admin authentication…").to_string(),
        0 => trf!("Menghubungkan ke {}…", "Connecting to {}…", spec.host),
        n => trf!("Menghubungkan ulang (percobaan {n}/{MAX_RECONNECT})…", "Reconnecting (attempt {n}/{MAX_RECONNECT})…"),
    };
    update(app, &mut g, id, Phase::Connecting, msg);
    drop(g);

    let spec = Arc::new(spec);
    let readers: Vec<_> = streams
        .into_iter()
        .map(|st| {
            let (app, sessions, spec, id) = (app.clone(), sessions.clone(), spec.clone(), id.to_string());
            let kind = p.config.kind();
            std::thread::spawn(move || read_output(st, &app, &sessions, &id, kind, &spec, gen))
        })
        .collect();
    spawn_watchdog(sessions, id, gen, child.clone());
    spawn_waiter(app, sessions, id, gen, child, readers, p.auto_reconnect);
    Ok(())
}

/// Timeout: helper tidak mulai (dialog pkexec dibiarkan) atau tunnel tidak naik.
fn spawn_watchdog(sessions: &Sessions, id: &str, gen: u64, child: Arc<Mutex<Child>>) {
    let (sessions, id) = (sessions.clone(), id.to_string());
    std::thread::spawn(move || {
        let begin = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(300));
            let mut g = sessions.0.lock().unwrap();
            let Some(s) = g.sessions.get_mut(&id) else { return };
            if s.generation != gen || s.snap.phase != Phase::Connecting {
                return;
            }
            match s.started {
                Some(t) if t.elapsed() > CONNECT_TIMEOUT => {
                    s.last_error = trf!("Timeout: tunnel tidak terbentuk dalam {} detik", "Timeout: tunnel not up within {} seconds", CONNECT_TIMEOUT.as_secs());
                    stop(s);
                    return;
                }
                None if begin.elapsed() > AUTH_TIMEOUT => {
                    s.last_error = trf!("Helper tidak mulai dalam {} detik (autentikasi admin tidak selesai?)", "Helper did not start within {} seconds (admin authentication not finished?)", AUTH_TIMEOUT.as_secs());
                    // pkexec yang menunggu dialog tidak membaca stdin; matikan paksa.
                    let _ = child.lock().unwrap().kill();
                    return;
                }
                _ => {}
            }
            drop(g);
        }
    });
}

fn spawn_waiter(
    app: &AppHandle,
    sessions: &Sessions,
    id: &str,
    gen: u64,
    child: Arc<Mutex<Child>>,
    readers: Vec<std::thread::JoinHandle<()>>,
    auto: bool,
) {
    let (app, sessions, id) = (app.clone(), sessions.clone(), id.to_string());
    std::thread::spawn(move || {
        // Polling, bukan wait() yang memegang lock child terus-menerus.
        let code = loop {
            if let Some(st) = child.lock().unwrap().try_wait().ok().flatten() {
                break st.code();
            }
            std::thread::sleep(Duration::from_millis(150));
        };
        for r in readers {
            let _ = r.join();
        }
        let mut g = sessions.0.lock().unwrap();
        let Some(s) = g.sessions.get_mut(&id) else { return };
        if s.generation != gen {
            return;
        }
        s.stdin = None;
        s.child = None;
        if s.snap.phase == Phase::Disconnecting {
            s.session_up = false;
            update(&app, &mut g, &id, Phase::Disconnected, "");
            return;
        }
        let reason = if !s.last_error.is_empty() {
            s.last_error.clone()
        } else if s.started.is_none() {
            tr("Autentikasi admin dibatalkan atau ditolak", "Admin authentication cancelled or denied").into()
        } else if s.session_up {
            tr("Koneksi terputus", "Connection lost").into()
        } else {
            trf!("Helper berhenti (kode {})", "Helper stopped (code {})", code.unwrap_or(-1))
        };
        // Reconnect hanya untuk sesi yang sudah pernah terhubung.
        if s.session_up && auto && s.started.is_some() {
            if s.attempt < MAX_RECONNECT {
                let next = s.attempt + 1;
                schedule_reconnect(&app, &sessions, &mut g, &id, reason, next);
                return;
            }
            s.session_up = false;
            let msg = trf!("{reason}. Gagal terhubung kembali setelah {MAX_RECONNECT} percobaan", "{reason}. Could not reconnect after {MAX_RECONNECT} attempts");
            update(&app, &mut g, &id, Phase::Error, msg);
            return;
        }
        s.session_up = false;
        update(&app, &mut g, &id, Phase::Error, reason);
    });
}

/// Menjadwalkan percobaan reconnect ke-`attempt` setelah jeda. Dipanggil dengan lock tertahan.
fn schedule_reconnect(app: &AppHandle, sessions: &Sessions, g: &mut Inner, id: &str, reason: String, attempt: u32) {
    let s = g.sessions.get_mut(id).unwrap();
    s.reconnect_token += 1;
    let token = s.reconnect_token;
    let delay = RECONNECT_DELAYS[(attempt as usize - 1).min(RECONNECT_DELAYS.len() - 1)];
    update(app, g, id, Phase::Reconnecting, trf!("{reason}. Percobaan {attempt}/{MAX_RECONNECT} dalam {delay} detik", "{reason}. Attempt {attempt}/{MAX_RECONNECT} in {delay} seconds"));

    let (app, sessions, id) = (app.clone(), sessions.clone(), id.to_string());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(delay));
        {
            let g = sessions.0.lock().unwrap();
            match g.sessions.get(&id) {
                Some(s) if s.reconnect_token == token && s.snap.phase == Phase::Reconnecting => {}
                _ => return,
            }
        }
        if let Err(e) = start(&app, &sessions, &id, None, false, attempt) {
            let mut g = sessions.0.lock().unwrap();
            if g.sessions.get(&id).is_some_and(|s| s.snap.phase == Phase::Reconnecting) {
                g.sessions.get_mut(&id).unwrap().session_up = false;
                update(&app, &mut g, &id, Phase::Error, e);
            }
        }
    });
}

fn read_output(stream: Box<dyn Read + Send>, app: &AppHandle, sessions: &Sessions, id: &str, kind: &str, spec: &Spec, gen: u64) {
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        // Prompt password openfortivpn tidak diakhiri newline, jadi tergabung dengan baris berikutnya.
        let line = line.replace("VPN account password: ", "");
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut g = sessions.0.lock().unwrap();
        let Some(s) = g.sessions.get_mut(id) else { return };
        if s.generation != gen {
            return;
        }
        if line == spec.started {
            s.started = Some(Instant::now());
            update(app, &mut g, id, Phase::Connecting, trf!("Membuka tunnel ke {}…", "Opening tunnel to {}…", spec.host));
            continue;
        }
        let lower = line.to_lowercase();
        if line.contains("AUTH_FAILED") {
            s.last_error = tr("Username atau password ditolak server", "Username or password rejected by the server").into();
        } else if let Some(rest) = line.strip_prefix("ERROR:") {
            s.last_error = rest.trim().to_string();
        } else if line.contains("must be setuid root") {
            s.last_error = tr("pkexec tidak dapat naik ke root: setuid dimatikan lingkungan ini (no-new-privs). Jalankan aplikasi ter-install (.deb) dari desktop atau terminal biasa.", "pkexec cannot become root: setuid is disabled in this environment (no-new-privs). Run the installed app (.deb) from the desktop or a normal terminal.").into();
        } else if spec.ssh_hints
            && ["fatal", "permission denied", "host key verification failed", "connection refused", "could not resolve", "timed out"]
                .iter()
                .any(|h| lower.contains(h))
        {
            s.last_error = line.to_string();
        }
        if line.contains(spec.connected) && s.snap.phase == Phase::Connecting {
            s.session_up = true;
            s.attempt = 0;
            update(app, &mut g, id, Phase::Connected, spec.connected_msg.clone());
        }
        drop(g);
        log(app, id, kind, line);
    }
}

pub fn stop_session(app: &AppHandle, sessions: &Sessions, id: &str) {
    let mut g = sessions.0.lock().unwrap();
    let Some(s) = g.sessions.get_mut(id) else { return };
    match s.snap.phase {
        // Sedang menunggu percobaan ulang: batalkan timer-nya saja.
        Phase::Reconnecting => {
            s.reconnect_token += 1;
            s.session_up = false;
            update(app, &mut g, id, Phase::Disconnected, "");
        }
        Phase::Connecting | Phase::Connected => {
            s.session_up = false;
            let waiting = s.started.is_none();
            stop(s);
            // pkexec yang masih menunggu autentikasi tidak membaca stdin; matikan paksa.
            if waiting {
                if let Some(c) = &s.child {
                    let _ = c.lock().unwrap().kill();
                }
            }
            update(app, &mut g, id, Phase::Disconnecting, "Memutuskan koneksi…");
        }
        _ => {}
    }
}
