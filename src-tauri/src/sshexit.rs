//! Exit node lewat SSH: menjalankan sshuttle sebagai root lewat pkexec.
//! Terpisah dari VPN, jadi bisa dijalankan sendiri; saat VPN diputus pengguna,
//! exit SSH ikut dihentikan (lihat vpn::stop_vpn).

use crate::helper::SshRequest;
use crate::profile::{self, ssh_key};
use serde::Serialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SshPhase {
    #[default]
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

#[derive(Serialize, Clone, Default)]
pub struct SshSnapshot {
    pub phase: SshPhase,
    pub message: String,
    pub profile: String,
}

#[derive(Default)]
struct Inner {
    snap: SshSnapshot,
    stdin: Option<ChildStdin>,
    /// Proses pkexec; disimpan agar bisa dipaksa mati saat macet menunggu autentikasi.
    child: Option<Arc<Mutex<Child>>>,
    generation: u64,
    /// Penanda dari helper bahwa sshuttle sudah jalan (auth admin selesai).
    sshuttle_seen: bool,
    sshuttle_at: Option<Instant>,
}

/// Batas tunggu autentikasi admin (dialog pkexec) sebelum dinyatakan gagal.
const AUTH_TIMEOUT: Duration = Duration::from_secs(60);
/// Batas tunggu sshuttle tersambung ke server SSH setelah helper jalan.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Default, Clone)]
pub struct SshExit(Arc<Mutex<Inner>>);

fn set(app: &AppHandle, g: &mut Inner, phase: SshPhase, message: impl Into<String>) {
    g.snap.phase = phase;
    g.snap.message = message.into();
    let _ = app.emit("ssh-status", g.snap.clone());
}

#[tauri::command]
pub fn ssh_status(state: State<SshExit>) -> SshSnapshot {
    state.0.lock().unwrap().snap.clone()
}

#[tauri::command]
pub fn ssh_start(
    app: AppHandle,
    state: State<SshExit>,
    id: String,
    password: Option<String>,
    remember: bool,
) -> Result<(), String> {
    let exit = state.inner().clone();
    let profile = profile::load().into_iter().find(|p| p.id == id).ok_or("Profil tidak ditemukan")?;
    if !profile.ssh_exit {
        return Err("Aktifkan \"Exit lewat SSH\" di profil ini lalu simpan".into());
    }
    profile.validate_ssh()?;
    let key = ssh_key(&id);
    let password = match password.filter(|p| !p.is_empty()) {
        Some(pw) => {
            if remember {
                profile::set_password(&key, &pw)?;
            }
            Some(pw)
        }
        None => profile::get_password(&key),
    };

    let mut g = exit.0.lock().unwrap();
    if !matches!(g.snap.phase, SshPhase::Stopped | SshPhase::Error) {
        return Err("Exit SSH sudah berjalan".into());
    }

    let mut child = crate::daemon::privileged_command("--sshuttle")?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Gagal menjalankan helper: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    let req = SshRequest {
        host: profile.ssh_host.clone(),
        user: profile.ssh_user.clone(),
        port: profile.ssh_port,
        password,
    };
    let line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    writeln!(stdin, "{line}").map_err(|e| e.to_string())?;

    g.generation += 1;
    let gen = g.generation;
    g.stdin = Some(stdin);
    let child = Arc::new(Mutex::new(child));
    g.child = Some(child.clone());
    g.snap.profile = id;
    let msg = if crate::daemon::available() {
        "Menyiapkan sshuttle…"
    } else {
        "Menunggu autentikasi admin (isi dialog pkexec yang muncul)…"
    };
    set(&app, &mut g, SshPhase::Starting, msg);
    drop(g);

    let stdout = child.lock().unwrap().stdout.take().unwrap();
    let stderr = child.lock().unwrap().stderr.take().unwrap();
    let out_thread = {
        let (app, exit) = (app.clone(), exit.clone());
        std::thread::spawn(move || read_lines(Box::new(stdout) as Box<dyn Read + Send>, app, exit, gen))
    };
    let err_thread = {
        let (app, exit) = (app.clone(), exit.clone());
        std::thread::spawn(move || read_lines(Box::new(stderr) as Box<dyn Read + Send>, app, exit, gen))
    };

    // Watchdog: pkexec bisa tergantung selamanya saat menunggu dialog polkit, dan ssh
    // bisa mencoba tersambung berkali-kali ke server yang tidak terjangkau. Nyatakan
    // gagal sesuai tahap yang macet.
    {
        let (app, exit, child) = (app.clone(), exit.clone(), child.clone());
        std::thread::spawn(move || {
            let start = Instant::now();
            loop {
                std::thread::sleep(Duration::from_millis(300));
                let mut g = exit.0.lock().unwrap();
                if g.generation != gen || g.snap.phase != SshPhase::Starting {
                    return;
                }
                let timeout = match g.sshuttle_at {
                    // sshuttle sudah jalan: batasi waktu menuju "Connected to server".
                    Some(t) if t.elapsed() > CONNECT_TIMEOUT => format!(
                        "Gagal menghubungkan ke server SSH (timeout {} detik). Periksa host, port, dan konektivitas.",
                        CONNECT_TIMEOUT.as_secs()
                    ),
                    // Belum ada penanda sshuttle: dialog pkexec tidak kunjung selesai.
                    None if start.elapsed() > AUTH_TIMEOUT => format!(
                        "Autentikasi admin tidak selesai dalam {} detik. Coba lagi dan isi dialog pkexec yang muncul.",
                        AUTH_TIMEOUT.as_secs()
                    ),
                    _ => continue,
                };
                let _ = child.lock().unwrap().kill();
                set(&app, &mut g, SshPhase::Error, timeout);
                return;
            }
        });
    }

    std::thread::spawn(move || {
        // Polling, bukan wait() yang memegang lock child terus-menerus.
        let code = loop {
            if let Some(status) = child.lock().unwrap().try_wait().ok().flatten() {
                break status.code();
            }
            std::thread::sleep(Duration::from_millis(150));
        };
        let _ = out_thread.join();
        let last_err = err_thread.join().ok().flatten();
        let mut g = exit.0.lock().unwrap();
        if g.generation != gen {
            return;
        }
        g.stdin = None;
        g.child = None;
        if g.snap.phase == SshPhase::Stopping {
            set(&app, &mut g, SshPhase::Stopped, "");
        } else if matches!(g.snap.phase, SshPhase::Starting | SshPhase::Running) {
            // Fase Error dari timeout autentikasi dibiarkan: pesannya lebih spesifik.
            let code = code.unwrap_or(-1);
            let msg = match last_err {
                Some(e) => format!("sshuttle berhenti (kode {code}): {e}"),
                None => format!("sshuttle berhenti (kode {code})"),
            };
            set(&app, &mut g, SshPhase::Error, msg);
        }
    });
    Ok(())
}

/// Membaca baris dari stream sshuttle/helper. Mengembalikan baris error terakhir (untuk stderr).
fn read_lines(stream: Box<dyn Read + Send>, app: AppHandle, exit: SshExit, gen: u64) -> Option<String> {
    let mut last_error = None;
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        let mut g = exit.0.lock().unwrap();
        if g.generation != gen {
            break;
        }
        if line.contains(crate::helper::SSHUTTLE_STARTED_MARKER) {
            g.sshuttle_seen = true;
            g.sshuttle_at = Some(Instant::now());
            set(&app, &mut g, SshPhase::Starting, "Menghubungkan ke server SSH…");
            drop(g);
            continue;
        }
        if line.contains("Connected to server") && g.snap.phase == SshPhase::Starting {
            set(&app, &mut g, SshPhase::Running, "Trafik dialihkan lewat server SSH");
        }
        // Pesan penyebab dari helper ("ERROR:") atau dari sshuttle/ssh ("fatal:", "Permission denied", dll).
        let lower = line.to_lowercase();
        if let Some(rest) = line.strip_prefix("ERROR:") {
            last_error = Some(rest.trim().to_string());
        } else if line.contains("must be setuid root") {
            last_error = Some(
                "pkexec tidak dapat naik ke root: setuid dimatikan lingkungan ini (no-new-privs). Jalankan aplikasi ter-install (.deb) dari desktop atau terminal biasa.".into(),
            );
        } else if lower.contains("fatal") || lower.contains("permission denied") || lower.contains("host key verification failed") || lower.contains("connection refused") || lower.contains("could not resolve") || lower.contains("timed out") {
            last_error = Some(line.clone());
        }
        let _ = app.emit("ssh-log", line);
    }
    last_error
}

#[tauri::command]
pub fn ssh_stop(app: AppHandle, state: State<SshExit>) {
    stop_ssh(&app, &state);
}

/// Hentikan exit SSH. Dipanggil juga dari vpn::stop_vpn agar tunnel ikut tertutup
/// saat pengguna memutus VPN.
pub fn stop_ssh(app: &AppHandle, exit: &SshExit) {
    let mut g = exit.0.lock().unwrap();
    if matches!(g.snap.phase, SshPhase::Starting | SshPhase::Running) {
        let menunggu_auth = g.snap.phase == SshPhase::Starting;
        set(app, &mut g, SshPhase::Stopping, "Menghentikan exit SSH…");
        if let Some(mut s) = g.stdin.take() {
            let _ = writeln!(s, "stop");
        }
        // pkexec yang masih menunggu autentikasi tidak membaca stdin; paksa matikan
        // agar status tidak tergantung selamanya.
        if menunggu_auth {
            if let Some(c) = &g.child {
                let _ = c.lock().unwrap().kill();
            }
        }
    }
}
