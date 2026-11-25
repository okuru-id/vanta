use crate::helper::{Request, STARTED_MARKER};
use crate::profile;
use crate::sshexit;
use serde::Serialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{ChildStdin, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RECONNECT: u32 = 5;
/// Jeda sebelum percobaan ke-1, 2, 3, ... (percobaan >5 memakai jeda terakhir).
const RECONNECT_DELAYS: [u64; 5] = [2, 5, 10, 20, 30];

#[derive(Serialize, Clone, Copy, PartialEq, Default)]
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
    pub phase: Phase,
    pub message: String,
    pub profile: String,
}

#[derive(Default)]
struct Inner {
    snap: Snapshot,
    host: String,
    stdin: Option<ChildStdin>,
    generation: u64,
    started: bool,
    last_error: String,
    /// Tunnel pernah naik di sesi ini. Hanya sesi seperti ini yang di-reconnect otomatis.
    session_up: bool,
    /// Nomor percobaan reconnect yang sedang berjalan (0 = koneksi awal).
    attempt: u32,
    /// Token untuk membatalkan timer reconnect yang tertunda.
    reconnect_token: u64,
}

#[derive(Default, Clone)]
pub struct Vpn(Arc<Mutex<Inner>>);

fn set(app: &AppHandle, g: &mut Inner, phase: Phase, message: impl Into<String>) {
    g.snap.phase = phase;
    g.snap.message = message.into();
    let _ = app.emit("vpn-status", g.snap.clone());
    crate::tray::update(app, g.snap.clone());
}

fn log(app: &AppHandle, line: &str) {
    let _ = app.emit("vpn-log", line);
}

/// Minta helper menghentikan openfortivpn; menutup pipe juga dianggap stop.
fn stop(g: &mut Inner) {
    if let Some(mut s) = g.stdin.take() {
        let _ = writeln!(s, "stop");
    }
}

#[tauri::command]
pub fn status(vpn: State<Vpn>) -> Snapshot {
    vpn.0.lock().unwrap().snap.clone()
}

#[tauri::command]
pub fn connect(app: AppHandle, vpn: State<Vpn>, id: String, password: Option<String>, remember: bool) -> Result<(), String> {
    start(&app, vpn.inner(), &id, password, remember)
}

/// Connect dari menu tray: pakai profil terakhir, atau profil pertama.
pub fn connect_last(app: &AppHandle) {
    let vpn = app.state::<Vpn>().inner().clone();
    let last = vpn.0.lock().unwrap().snap.profile.clone();
    let profiles = profile::load();
    let id = profiles.iter().find(|p| p.id == last).or(profiles.first()).map(|p| p.id.clone());
    let result = match id {
        Some(id) => start(app, &vpn, &id, None, false),
        None => Err("Belum ada profil. Buat profil di jendela aplikasi.".into()),
    };
    if let Err(e) = result {
        let mut g = vpn.0.lock().unwrap();
        if matches!(g.snap.phase, Phase::Disconnected | Phase::Error) {
            set(app, &mut g, Phase::Error, e);
        }
        drop(g);
        crate::tray::show_window(app);
    }
}

fn start(app: &AppHandle, vpn: &Vpn, id: &str, password: Option<String>, remember: bool) -> Result<(), String> {
    start_attempt(app, vpn, id, password, remember, 0)
}

/// `attempt` = 0 untuk koneksi yang dimulai pengguna; >0 untuk percobaan reconnect.
fn start_attempt(app: &AppHandle, vpn: &Vpn, id: &str, password: Option<String>, remember: bool, attempt: u32) -> Result<(), String> {
    let app = app.clone();
    let id = id.to_string();
    let profile = profile::load().into_iter().find(|p| p.id == id).ok_or("Profil tidak ditemukan")?;
    profile.validate()?;
    let password = match password.filter(|p| !p.is_empty()) {
        Some(pw) => {
            if remember {
                if let Err(e) = profile::set_password(&id, &pw) {
                    log(&app, &format!("WARN:   {e}"));
                }
            }
            pw
        }
        None => profile::get_password(&id).ok_or(
            "Password kosong. Isi password di form, atau aktifkan \"Simpan password di keyring\" lalu klik Simpan",
        )?,
    };

    let vpn = vpn.clone();
    let mut g = vpn.0.lock().unwrap();
    if attempt == 0 {
        if !matches!(g.snap.phase, Phase::Disconnected | Phase::Error) {
            return Err("Masih ada koneksi yang berjalan".into());
        }
        g.session_up = false;
        g.attempt = 0;
        g.reconnect_token += 1;
    } else if g.snap.phase != Phase::Reconnecting {
        return Err("Reconnect dibatalkan".into());
    }

    let mut child = crate::daemon::privileged_command("--helper")?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Gagal menjalankan helper: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    let req = serde_json::to_string(&Request { profile: profile.clone(), password }).map_err(|e| e.to_string())?;
    writeln!(stdin, "{req}").map_err(|e| e.to_string())?;

    g.stdin = Some(stdin);
    g.generation += 1;
    g.started = false;
    g.last_error.clear();
    g.attempt = attempt;
    g.host = profile.host.clone();
    g.snap.profile = id.clone();
    let gen = g.generation;
    let msg = if attempt == 0 && !crate::daemon::available() {
        "Menunggu autentikasi admin…".to_string()
    } else if attempt == 0 {
        format!("Menghubungkan ke {}…", profile.host)
    } else {
        format!("Menghubungkan ulang (percobaan {attempt}/{MAX_RECONNECT})…")
    };
    set(&app, &mut g, Phase::Connecting, msg);
    drop(g);

    let streams: [Box<dyn Read + Send>; 2] =
        [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    let readers: Vec<_> = streams
        .into_iter()
        .map(|s| {
            let (app, vpn) = (app.clone(), vpn.clone());
            std::thread::spawn(move || read_output(s, app, vpn, gen))
        })
        .collect();

    let auto = profile.auto_reconnect;
    std::thread::spawn(move || {
        let code = child.wait().ok().and_then(|s| s.code());
        for r in readers {
            let _ = r.join();
        }
        let mut g = vpn.0.lock().unwrap();
        if g.generation != gen {
            return;
        }
        g.stdin = None;
        if g.snap.phase == Phase::Disconnecting {
            g.session_up = false;
            set(&app, &mut g, Phase::Disconnected, String::new());
            return;
        }

        let reason = if !g.last_error.is_empty() {
            g.last_error.clone()
        } else if !g.started {
            "Autentikasi admin dibatalkan atau ditolak".into()
        } else if g.session_up {
            "Koneksi terputus".into()
        } else {
            format!("openfortivpn berhenti (kode {})", code.unwrap_or(-1))
        };

        // Reconnect hanya untuk sesi yang sudah pernah terhubung, bukan saat autentikasi ditolak.
        if g.session_up && auto && g.started {
            if g.attempt < MAX_RECONNECT {
                let next = g.attempt + 1;
                schedule_reconnect(&app, &vpn, &mut g, id, reason, next);
                return;
            }
            g.session_up = false;
            let msg = format!("{reason}. Gagal terhubung kembali setelah {MAX_RECONNECT} percobaan");
            set(&app, &mut g, Phase::Error, msg);
            return;
        }
        g.session_up = false;
        set(&app, &mut g, Phase::Error, reason);
    });
    Ok(())
}

/// Menjadwalkan percobaan reconnect ke-`attempt` setelah jeda. Dipanggil dengan lock tertahan.
fn schedule_reconnect(app: &AppHandle, vpn: &Vpn, g: &mut Inner, id: String, reason: String, attempt: u32) {
    g.reconnect_token += 1;
    let token = g.reconnect_token;
    let delay = RECONNECT_DELAYS[(attempt as usize - 1).min(RECONNECT_DELAYS.len() - 1)];
    let msg = format!("{reason}. Percobaan {attempt}/{MAX_RECONNECT} dalam {delay} detik");
    set(app, g, Phase::Reconnecting, msg);

    let (app, vpn) = (app.clone(), vpn.clone());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(delay));
        {
            let g = vpn.0.lock().unwrap();
            if g.reconnect_token != token || g.snap.phase != Phase::Reconnecting {
                return;
            }
        }
        if let Err(e) = start_attempt(&app, &vpn, &id, None, false, attempt) {
            let mut g = vpn.0.lock().unwrap();
            if g.snap.phase == Phase::Reconnecting {
                g.session_up = false;
                set(&app, &mut g, Phase::Error, e);
            }
        }
    });
}

fn read_output(stream: Box<dyn Read + Send>, app: AppHandle, vpn: Vpn, gen: u64) {
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        // Prompt password tidak diakhiri newline, jadi tergabung dengan baris berikutnya.
        let line = line.replace("VPN account password: ", "");
        if line.trim().is_empty() {
            continue;
        }
        let mut g = vpn.0.lock().unwrap();
        if g.generation != gen {
            return;
        }
        if line == STARTED_MARKER {
            g.started = true;
            let msg = format!("Membuka tunnel ke {}…", g.host);
            set(&app, &mut g, Phase::Connecting, msg);
            let vpn = vpn.clone();
            std::thread::spawn(move || {
                std::thread::sleep(CONNECT_TIMEOUT);
                let mut g = vpn.0.lock().unwrap();
                if g.generation == gen && g.snap.phase == Phase::Connecting {
                    g.last_error = format!("Timeout: tunnel tidak terbentuk dalam {} detik", CONNECT_TIMEOUT.as_secs());
                    stop(&mut g);
                }
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("ERROR:") {
            g.last_error = rest.trim().to_string();
        } else if line.contains("must be setuid root") {
            g.last_error = "pkexec tidak dapat naik ke root: setuid dimatikan lingkungan ini (no-new-privs). Jalankan aplikasi ter-install (.deb) dari desktop atau terminal biasa.".into();
        }
        if line.contains("Tunnel is up and running") && g.snap.phase == Phase::Connecting {
            g.session_up = true;
            g.attempt = 0;
            let msg = format!("Terhubung ke {}", g.host);
            set(&app, &mut g, Phase::Connected, msg);
        }
        drop(g);
        log(&app, &line);
    }
}

#[tauri::command]
pub fn disconnect(app: AppHandle, vpn: State<Vpn>) {
    stop_vpn(&app, vpn.inner());
}

pub fn stop_vpn(app: &AppHandle, vpn: &Vpn) {
    let mut g = vpn.0.lock().unwrap();
    if !matches!(
        g.snap.phase,
        Phase::Reconnecting | Phase::Connecting | Phase::Connected
    ) {
        return;
    }
    match g.snap.phase {
        // Sedang menunggu percobaan ulang: batalkan timer-nya saja.
        Phase::Reconnecting => {
            g.reconnect_token += 1;
            g.session_up = false;
            set(app, &mut g, Phase::Disconnected, String::new());
        }
        Phase::Connecting | Phase::Connected => {
            g.session_up = false;
            set(app, &mut g, Phase::Disconnecting, "Memutuskan koneksi…");
            stop(&mut g);
        }
        _ => {}
    }
    // Tunnel SSH terpisah dari VPN, jadi tanpa ini ia tetap berjalan setelah putus.
    // Hanya dipicu pemutusan yang disengaja pengguna; kegagalan/ reconnect otomatis
    // tidak menghentikan exit SSH.
    sshexit::stop_ssh(app, &app.state::<sshexit::SshExit>());
}
