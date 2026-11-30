//! SSH: sesi interaktif di terminal (`vanta --ssh <id>`) dan pembacaan private key.
//!
//! Password/passphrase tidak pernah masuk argumen, env, atau file: ssh memanggil vanta
//! sebagai SSH_ASKPASS, lalu vanta membacanya dari keyring.

use crate::i18n::{self, tr};
use crate::platform;
use crate::profile::{self, Config, Ssh, SshAuth};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Berisi id profil. Bila ada, proses ini dipanggil ssh sebagai askpass.
pub const ASKPASS_ENV: &str = "VANTA_ASKPASS";
const DEFAULT_KEYS: [&str; 3] = ["~/.ssh/id_ed25519", "~/.ssh/id_ecdsa", "~/.ssh/id_rsa"];

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

/// Isi private key; `path` kosong = key bawaan di ~/.ssh.
///
/// Dibaca di aplikasi (sebagai user), bukan di helper: helper berjalan sebagai root, jadi
/// path dari user bisa disalahgunakan untuk memakai key milik root atau user lain.
pub fn read_key(path: &str) -> Result<String, String> {
    let file = if path.is_empty() {
        DEFAULT_KEYS.iter().map(|k| expand_home(k)).find(|p| p.exists()).ok_or_else(|| {
            tr(
                "Isi password SSH, pilih file key, atau siapkan key di ~/.ssh (id_ed25519, id_ecdsa, atau id_rsa)",
                "Enter an SSH password, choose a key file, or set up a key in ~/.ssh (id_ed25519, id_ecdsa or id_rsa)",
            )
        })?
    } else {
        expand_home(path)
    };
    let name = file.display();
    let key = std::fs::read_to_string(&file).map_err(|e| trf!("Gagal membaca key {name}: {e}", "Failed to read key {name}: {e}"))?;
    if !key.contains("PRIVATE KEY-----") {
        return Err(trf!(
            "{name} bukan private key OpenSSH (jangan pilih file .pub atau .ppk)",
            "{name} is not an OpenSSH private key (do not choose a .pub or .ppk file)"
        ));
    }
    Ok(key)
}

/// Buka sesi SSH di terminal default.
#[tauri::command]
pub fn ssh_open(id: String) -> Result<(), String> {
    let p = profile::find(&id)?;
    p.validate()?;
    let s = ssh_config(&p.config)?;
    // Path key yang salah lebih jelas dilaporkan di aplikasi. Kosong = key bawaan atau ssh-agent.
    if s.auth == SshAuth::Key && !s.key_path.is_empty() {
        read_key(&s.key_path)?;
    }
    let mut cmd = platform::terminal().ok_or_else(|| {
        tr(
            "Terminal tidak ditemukan (xdg-terminal-exec atau x-terminal-emulator)",
            "No terminal found (xdg-terminal-exec or x-terminal-emulator)",
        )
    })?;
    let mut child = cmd
        .arg(platform::self_exe()?)
        .args(["--ssh", &id])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| trf!("Gagal membuka terminal: {e}", "Failed to open terminal: {e}"))?;
    // Supaya proses terminal yang ditutup tidak menjadi zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn ssh_config(c: &Config) -> Result<&Ssh, String> {
    match c {
        Config::Ssh(s) => Ok(s),
        _ => Err(tr("Bukan koneksi SSH", "Not an SSH connection").into()),
    }
}

/// Argumen ssh. `-F none`: hanya isi profil yang dipakai, jadi rahasia profil tidak bisa
/// terkirim ke jump host dari ~/.ssh/config.
fn ssh_args(s: &Ssh, askpass: bool) -> Vec<String> {
    let mut args: Vec<String> = ["-F", "none", "-o", "StrictHostKeyChecking=accept-new", "-o", "ServerAliveInterval=30"]
        .map(String::from)
        .to_vec();
    let mut opt = |o: &str| args.extend(["-o".to_string(), o.to_string()]);
    match s.auth {
        SshAuth::Password => {
            opt("PreferredAuthentications=password,keyboard-interactive");
            opt("PubkeyAuthentication=no");
        }
        SshAuth::Key => opt("PreferredAuthentications=publickey"),
    }
    if askpass {
        // Rahasia tersimpan yang salah tidak perlu dicoba berulang.
        opt("NumberOfPasswordPrompts=1");
    }
    if s.auth == SshAuth::Key && !s.key_path.is_empty() {
        opt("IdentitiesOnly=yes");
        args.extend(["-i".to_string(), expand_home(&s.key_path).display().to_string()]);
    }
    args.extend(["-p".to_string(), s.port.to_string(), "--".to_string(), format!("{}@{}", s.user, s.host)]);
    args
}

/// `vanta --ssh <id>`: dijalankan di dalam terminal.
pub fn run_session(id: &str) -> i32 {
    i18n::init();
    let code = session(id).unwrap_or_else(|e| {
        eprintln!("{e}");
        255
    });
    // 255 = ssh sendiri yang gagal. Tahan terminal supaya pesannya sempat dibaca.
    if code == 255 {
        eprintln!("\n{}", tr("Tekan Enter untuk menutup.", "Press Enter to close."));
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    code
}

fn session(id: &str) -> Result<i32, String> {
    let p = profile::find(id)?;
    p.validate()?;
    let s = ssh_config(&p.config)?;
    // Tanpa rahasia tersimpan, ssh bertanya langsung di terminal.
    let askpass = profile::get_secret(id).is_some();
    let mut cmd = Command::new("ssh");
    // TERM khusus (mis. xterm-ghostty) sering tidak dikenal server.
    cmd.args(ssh_args(s, askpass)).env("TERM", "xterm-256color");
    if askpass {
        cmd.env("SSH_ASKPASS", platform::self_exe()?).env("SSH_ASKPASS_REQUIRE", "force").env(ASKPASS_ENV, id);
    }
    let status = cmd.status().map_err(|e| trf!("Gagal menjalankan ssh: {e}", "Failed to run ssh: {e}"))?;
    Ok(status.code().unwrap_or(255))
}

/// Dipanggil ssh dengan teks prompt sebagai argumen; jawabannya ditulis ke stdout.
pub fn run_askpass(id: &str) -> i32 {
    let prompt = std::env::args().nth(1).unwrap_or_default();
    let Ok(p) = profile::find(id) else { return 1 };
    let Ok(s) = ssh_config(&p.config) else { return 1 };
    // Mode key: rahasianya passphrase, jangan dipakai menjawab prompt lain (mis. PIN FIDO).
    if s.auth == SshAuth::Key && !prompt.contains("passphrase") {
        return 1;
    }
    match profile::get_secret(id) {
        Some(secret) => {
            println!("{secret}");
            0
        }
        None => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ssh(auth: SshAuth, key_path: &str) -> Ssh {
        Ssh { host: "srv.x".into(), user: "budi".into(), port: 2222, auth, key_path: key_path.into() }
    }

    #[test]
    fn args_follow_auth_mode() {
        let pw = ssh_args(&ssh(SshAuth::Password, "/k"), true);
        assert!(pw.contains(&"PubkeyAuthentication=no".into()) && !pw.contains(&"-i".into()));
        assert!(pw.ends_with(&["-p".into(), "2222".into(), "--".into(), "budi@srv.x".into()]));
        let key = ssh_args(&ssh(SshAuth::Key, "/my keys/k"), false);
        assert!(key.windows(2).any(|w| w[0] == "-i" && w[1] == "/my keys/k"));
        assert!(key.contains(&"PreferredAuthentications=publickey".into()));
        assert!(!ssh_args(&ssh(SshAuth::Key, ""), false).contains(&"-i".into()));
    }

    #[test]
    fn read_key_rejects_public_key() {
        let f = std::env::temp_dir().join(format!("vanta-key-{}", std::process::id()));
        std::fs::write(&f, "ssh-ed25519 AAAA budi@x\n").unwrap();
        assert!(read_key(f.to_str().unwrap()).is_err());
        std::fs::write(&f, "-----BEGIN OPENSSH PRIVATE KEY-----\nx\n").unwrap();
        assert!(read_key(f.to_str().unwrap()).is_ok());
        std::fs::remove_file(&f).unwrap();
        assert!(read_key(f.to_str().unwrap()).is_err());
    }
}
