//! Mode helper: berjalan sebagai root lewat pkexec.
//! Baris pertama stdin = JSON request (profil + password). Baris "stop" atau EOF
//! berikutnya menghentikan openfortivpn dengan SIGTERM agar route/DNS dibersihkan.

use crate::profile::{valid_host, valid_user, Forti};
use serde::{Deserialize, Serialize};
use std::io::Write;
#[cfg(target_os = "linux")]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const STARTED_MARKER: &str = "vanta-helper: started";
/// Ditulis ke stderr setelah sshuttle berhasil di-spawn (sebelum koneksi ke server SSH).
pub const SSHUTTLE_STARTED_MARKER: &str = "vanta-helper: sshuttle started";
pub const OPENFORTIVPN: &str = "/usr/bin/openfortivpn";

#[derive(Serialize, Deserialize)]
pub struct Request {
    pub profile: Forti,
    pub password: String,
}

#[cfg(target_os = "linux")]
pub fn run() -> i32 {
    let req: Request = match read_request() {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    if let Err(e) = req.profile.validate() {
        return fail(&e);
    }
    if req.password.is_empty() || req.password.contains(['\n', '\r']) {
        return fail("password kosong atau tidak valid");
    }

    let p = &req.profile;
    let mut cmd = Command::new(OPENFORTIVPN);
    cmd.arg(format!("{}:{}", p.host, p.port))
        .arg(format!("--username={}", p.username))
        // Abaikan /etc/openfortivpn/config agar hanya profil ini yang dipakai.
        .args(["-c", "/dev/null"])
        .arg(format!("--set-routes={}", p.set_routes as u8))
        .arg(format!("--set-dns={}", p.set_dns as u8))
        .arg(format!("--pppd-use-peerdns={}", p.pppd_use_peerdns as u8))
        .arg(format!("--half-internet-routes={}", p.exit_node as u8));
    for c in &p.trusted_certs {
        cmd.arg(format!("--trusted-cert={c}"));
    }
    let mut child = match cmd.stdin(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return fail(&format!("gagal menjalankan {OPENFORTIVPN}: {e}")),
    };
    // openfortivpn membaca password dari stdin bila tidak diberikan lewat argumen.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{}", req.password);
    }
    drop(req);
    eprintln!("{STARTED_MARKER}");

    let stop = Arc::new(AtomicBool::new(false));
    let stop_reader = stop.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            match line {
                Ok(l) if l.trim() != "stop" => continue,
                _ => break,
            }
        }
        stop_reader.store(true, Ordering::SeqCst);
    });

    let mut term_sent: Option<Instant> = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().unwrap_or(1),
            Ok(None) => {}
            Err(e) => return fail(&e.to_string()),
        }
        if stop.load(Ordering::SeqCst) {
            match term_sent {
                None => {
                    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
                    term_sent = Some(Instant::now());
                }
                Some(t) if t.elapsed() > Duration::from_secs(10) => {
                    let _ = child.kill();
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Flag yang menyala saat aplikasi mengirim "stop" atau menutup pipe.
pub fn wait_stop() -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            match line {
                Ok(l) if l.trim() != "stop" => continue,
                _ => break,
            }
        }
        flag.store(true, Ordering::SeqCst);
    });
    stop
}

/// Baris pertama stdin: JSON request dari aplikasi.
pub fn read_request<T: serde::de::DeserializeOwned>() -> Result<T, String> {
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 {
        return Err("request kosong".into());
    }
    serde_json::from_str(&line).map_err(|e| format!("request tidak valid: {e}"))
}

pub fn fail(msg: &str) -> i32 {
    eprintln!("ERROR:  {msg}");
    let _ = std::io::stderr().flush();
    2
}

#[derive(Serialize, Deserialize)]
pub struct SshRequest {
    pub host: String,
    pub user: String,
    pub port: u16,
    /// Password login SSH. Kosong = pakai `key`.
    #[serde(default)]
    pub password: Option<String>,
    /// Isi private key, bukan path: helper (root) tidak boleh membuka file pilihan user.
    #[serde(default)]
    pub key: Option<String>,
    /// Passphrase `key`. Kosong = key tanpa passphrase.
    #[serde(default)]
    pub passphrase: Option<String>,
    /// Windows: host key server yang tepercaya ("tipe base64"), diisi jembatan dari known_hosts.
    #[serde(default)]
    pub host_keys: Vec<String>,
}

impl SshRequest {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_host(&self.host) || !valid_user(&self.user) || self.port == 0 {
            return Err("host, user, atau port SSH tidak valid".into());
        }
        if [&self.password, &self.passphrase].into_iter().flatten().any(|p| p.contains(['\n', '\r'])) {
            return Err("password atau passphrase SSH tidak valid".into());
        }
        Ok(())
    }
}

pub const SSHUTTLE: &str = "/usr/bin/sshuttle";

/// Home dan nama user asli pemanggil pkexec (bukan root).
#[cfg(target_os = "linux")]
fn invoking_user() -> Option<(String, String)> {
    let uid: u32 = std::env::var("PKEXEC_UID").ok()?.parse().ok()?;
    // SAFETY: getpwuid mengembalikan pointer statis; langsung disalin ke String.
    unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() {
            return None;
        }
        let home = std::ffi::CStr::from_ptr((*pw).pw_dir).to_string_lossy().into_owned();
        let name = std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned();
        Some((name, home))
    }
}

/// Mode `--sshuttle`: menjalankan sshuttle sebagai root.
#[cfg(target_os = "linux")]
pub fn run_sshuttle() -> i32 {
    let req: SshRequest = match read_request() {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    if let Err(e) = req.validate() {
        return fail(&e);
    }

    let Some((_name, home)) = invoking_user() else {
        return fail("tidak dapat menentukan home user pemanggil");
    };
    // Path dipakai dalam string --ssh-cmd yang diurai shlex, jadi tidak boleh berisi spasi atau kutip.
    if home.chars().any(|c| c.is_whitespace() || c == '\'' || c == '"') {
        return fail("path home mengandung spasi atau kutip, tidak didukung");
    }
    let ssh_dir = format!("{home}/.ssh");
    // Direktori sementara milik root untuk askpass dan key. Tidak di /run karena /run dipasang noexec.
    // Dihapus setelah sesi selesai.
    let askdir = PathBuf::from(format!("/var/lib/vanta/askpass-{}", std::process::id()));
    let code = sshuttle_session(&req, &ssh_dir, &askdir);
    let _ = std::fs::remove_dir_all(&askdir);
    code
}

/// Tulis rahasia ke file di `askdir` (0700) yang hanya bisa dibaca root.
#[cfg(target_os = "linux")]
fn write_secret(askdir: &Path, name: &str, content: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(askdir)?;
    std::fs::set_permissions(askdir, std::fs::Permissions::from_mode(0o700))?;
    let file = askdir.join(name);
    crate::platform::write_private(&file, content)?;
    Ok(file)
}

/// Askpass: ssh memanggil skrip ini dan skrip membaca file rahasia yang hanya bisa dibaca root.
#[cfg(target_os = "linux")]
fn write_askpass(askdir: &Path, secret: &str) -> Result<Vec<(String, String)>, String> {
    let err = |e: std::io::Error| format!("gagal menyiapkan askpass: {e}");
    let pass_file = write_secret(askdir, "pass", secret).map_err(err)?;
    let script = askdir.join("askpass.sh");
    std::fs::write(&script, format!("#!/bin/sh\nexec cat '{}'\n", pass_file.display())).map_err(err)?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).map_err(err)?;
    Ok(vec![
        ("SSH_ASKPASS".into(), script.display().to_string()),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
    ])
}

/// Opsi login untuk ssh dan env askpass-nya.
#[cfg(target_os = "linux")]
fn ssh_auth(req: &SshRequest, askdir: &Path) -> Result<(String, Vec<(String, String)>), String> {
    let filled = |v: &Option<String>| v.clone().filter(|s| !s.is_empty());
    if let Some(pw) = filled(&req.password) {
        let opts = "-o PreferredAuthentications=password,keyboard-interactive -o PubkeyAuthentication=no -o NumberOfPasswordPrompts=1";
        return Ok((opts.into(), write_askpass(askdir, &pw)?));
    }
    let key = filled(&req.key).ok_or("isi password SSH atau pilih key")?;
    let file = write_secret(askdir, "key", &key).map_err(|e| format!("gagal menyiapkan key: {e}"))?;
    let opts = format!("-i {} -o IdentitiesOnly=yes -o PreferredAuthentications=publickey", file.display());
    match filled(&req.passphrase) {
        Some(pp) => Ok((format!("{opts} -o NumberOfPasswordPrompts=1"), write_askpass(askdir, &pp)?)),
        None => Ok((format!("{opts} -o BatchMode=yes"), Vec::new())),
    }
}

#[cfg(target_os = "linux")]
fn sshuttle_session(req: &SshRequest, ssh_dir: &str, askdir: &Path) -> i32 {
    let (auth, envs) = match ssh_auth(req, askdir) {
        Ok(a) => a,
        Err(e) => return fail(&e),
    };
    let ssh_cmd = format!(
        "ssh {auth} -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile={ssh_dir}/known_hosts -o ServerAliveInterval=30"
    );
    let mut child = match Command::new(SSHUTTLE)
        .arg("-r")
        .arg(format!("{}@{}:{}", req.user, req.host, req.port))
        .arg("0.0.0.0/0")
        // Jangan tangkap trafik lokal: seluruh loopback (termasuk 127.0.1.1 yang biasa
        // di-mapping /etc/hosts ke hostname), link-local, multicast, dan jaringan privat.
        // Tanpa ini, koneksi ke layanan lokal (mis. PostgreSQL 127.0.0.1:5432), hostname
        // sendiri, dan LAN ikut diteruskan ke server SSH sehingga gagal.
        .args([
            "-x", "127.0.0.0/8",
            "-x", "169.254.0.0/16",
            "-x", "224.0.0.0/4",
            "-x", "10.0.0.0/8",
            "-x", "172.16.0.0/12",
            "-x", "192.168.0.0/16",
        ])
        .arg("--dns")
        // Verbose agar penyebab kegagalan SSH terlihat di log aplikasi.
        .arg("-v")
        .arg("-e")
        .arg(&ssh_cmd)
        .envs(envs)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(c) => {
            // Beri tahu aplikasi bahwa sshuttle sudah jalan; koneksi ke server SSH sedang berlangsung.
            eprintln!("{SSHUTTLE_STARTED_MARKER}");
            c
        }
        Err(e) => return fail(&format!("gagal menjalankan {SSHUTTLE}: {e}")),
    };

    // Baris "stop" (atau pipe ditutup) dari aplikasi menghentikan sshuttle dengan SIGTERM.
    let stop = Arc::new(AtomicBool::new(false));
    let stop_reader = stop.clone();
    std::thread::spawn(move || {
        for l in std::io::stdin().lines() {
            if !matches!(l, Ok(ref s) if s.trim() == "stop") {
                break;
            }
        }
        stop_reader.store(true, Ordering::SeqCst);
    });

    let mut term_sent: Option<Instant> = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code().unwrap_or(1),
            Ok(None) => {}
            Err(e) => return fail(&e.to_string()),
        }
        if stop.load(Ordering::SeqCst) {
            match term_sent {
                None => {
                    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
                    term_sent = Some(Instant::now());
                }
                Some(t) if t.elapsed() > Duration::from_secs(10) => {
                    let _ = child.kill();
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
