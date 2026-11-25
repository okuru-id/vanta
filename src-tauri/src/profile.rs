use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, os::unix::fs::PermissionsExt, path::Path, path::PathBuf, process::Command};

const KEYRING_SERVICE: &str = "openfortie";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub trusted_certs: Vec<String>,
    pub set_routes: bool,
    pub set_dns: bool,
    pub pppd_use_peerdns: bool,
    pub auto_reconnect: bool,
    /// Semua trafik lewat VPN (openfortivpn --half-internet-routes).
    pub exit_node: bool,
    /// Exit node lewat SSH: sshuttle ke server di bawah.
    pub ssh_exit: bool,
    pub ssh_host: String,
    pub ssh_user: String,
    pub ssh_port: u16,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            host: String::new(),
            port: 443,
            username: String::new(),
            trusted_certs: Vec::new(),
            set_routes: true,
            set_dns: true,
            pppd_use_peerdns: false,
            auto_reconnect: true,
            exit_node: false,
            ssh_exit: false,
            ssh_host: String::new(),
            ssh_user: String::new(),
            ssh_port: 22,
        }
    }
}

fn valid_host(h: &str) -> bool {
    !h.is_empty() && !h.starts_with('-') && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

impl Profile {
    /// Validasi bagian SSH, hanya jika exit lewat SSH diaktifkan.
    pub fn validate_ssh(&self) -> Result<(), String> {
        if !self.ssh_exit {
            return Ok(());
        }
        if !valid_host(&self.ssh_host) {
            return Err("Host SSH tidak valid".into());
        }
        let user_ok = !self.ssh_user.is_empty()
            && !self.ssh_user.starts_with('-')
            && self.ssh_user.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        if !user_ok {
            return Err("User SSH tidak valid (huruf, angka, titik, garis bawah, atau minus)".into());
        }
        if self.ssh_port == 0 {
            return Err("Port SSH harus di antara 1 dan 65535".into());
        }
        Ok(())
    }

    /// Dipakai di aplikasi dan di helper root, jadi input ke openfortivpn selalu tervalidasi.
    pub fn validate(&self) -> Result<(), String> {
        if !valid_host(&self.host) {
            return Err("Host tidak valid (hanya huruf, angka, titik, dan tanda minus)".into());
        }
        if self.port == 0 {
            return Err("Port harus di antara 1 dan 65535".into());
        }
        if self.username.is_empty() || self.username.chars().any(char::is_control) {
            return Err("Username wajib diisi dan tidak boleh berisi karakter kontrol".into());
        }
        for c in &self.trusted_certs {
            if c.len() != 64 || !c.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("Trusted cert bukan SHA256 hex 64 karakter: {c}"));
            }
        }
        Ok(())
    }
}

fn store_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("openfortie").join("profiles.json")
}

pub fn load() -> Vec<Profile> {
    fs::read_to_string(store_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn store(profiles: &[Profile]) -> Result<(), String> {
    let path = store_path();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(profiles).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("Gagal menyimpan profil: {e}"))?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())
}

fn entry(id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, id).map_err(|e| e.to_string())
}

pub fn get_password(id: &str) -> Option<String> {
    entry(id).ok()?.get_password().ok()
}

pub fn set_password(id: &str, password: &str) -> Result<(), String> {
    entry(id)?
        .set_password(password)
        .map_err(|e| format!("Password gagal disimpan ke keyring: {e}"))
}

#[tauri::command]
pub fn list_profiles() -> Vec<Profile> {
    load()
}

#[derive(Serialize)]
pub struct SavedPasswords {
    vpn: Option<String>,
    ssh: Option<String>,
}

/// Password VPN dan SSH yang tersimpan di keyring, untuk ditampilkan (tersamar) di form.
#[tauri::command]
pub fn saved_passwords(id: String) -> SavedPasswords {
    SavedPasswords { vpn: get_password(&id), ssh: get_password(&ssh_key(&id)) }
}

/// Entri keyring untuk password SSH, terpisah dari password VPN.
pub fn ssh_key(id: &str) -> String {
    format!("{id}:ssh")
}

#[tauri::command]
pub fn save_profile(
    mut profile: Profile,
    password: Option<String>,
    ssh_password: Option<String>,
) -> Result<Profile, String> {
    profile.host = profile.host.trim().to_string();
    profile.username = profile.username.trim().to_string();
    profile.trusted_certs = profile.trusted_certs.iter().map(|c| c.trim().to_lowercase()).filter(|c| !c.is_empty()).collect();
    profile.ssh_host = profile.ssh_host.trim().to_string();
    profile.ssh_user = profile.ssh_user.trim().to_string();
    profile.validate()?;
    profile.validate_ssh()?;
    if profile.name.trim().is_empty() {
        profile.name = profile.host.clone();
    }
    if profile.id.is_empty() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        profile.id = format!("p{nanos}");
    }

    let mut all = load();
    match all.iter_mut().find(|p| p.id == profile.id) {
        Some(p) => *p = profile.clone(),
        None => all.push(profile.clone()),
    }
    store(&all)?;

    let ssh_key = ssh_key(&profile.id);
    if let Some(pw) = password.filter(|p| !p.is_empty()) {
        set_password(&profile.id, &pw).map_err(|e| format!("Profil tersimpan, tetapi {e}"))?;
    }
    if let Some(pw) = ssh_password.filter(|p| !p.is_empty()) {
        set_password(&ssh_key, &pw).map_err(|e| format!("Profil tersimpan, tetapi {e}"))?;
    }
    Ok(profile)
}

#[tauri::command]
pub fn delete_profile(id: String) -> Result<(), String> {
    let mut all = load();
    all.retain(|p| p.id != id);
    store(&all)?;
    for key in [id.clone(), ssh_key(&id)] {
        if let Ok(e) = entry(&key) {
            let _ = e.delete_credential();
        }
    }
    Ok(())
}

/// Parser format config openfortivpn (`key = value`, `#` komentar).
pub fn parse_config(text: &str) -> (Profile, Option<String>, Vec<String>) {
    let mut p = Profile::default();
    let mut password = None;
    let mut warnings = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            warnings.push(format!("Baris {} diabaikan: bukan format key = value", n + 1));
            continue;
        };
        let (k, v) = (k.trim(), v.trim());
        match k {
            "host" => p.host = v.into(),
            "port" => match v.parse() {
                Ok(port) => p.port = port,
                Err(_) => warnings.push(format!("Port tidak valid: {v}")),
            },
            "username" => p.username = v.into(),
            "password" => password = Some(v.to_string()),
            "trusted-cert" => p.trusted_certs.push(v.to_lowercase()),
            "set-routes" => p.set_routes = v == "1",
            "set-dns" => p.set_dns = v == "1",
            "pppd-use-peerdns" => p.pppd_use_peerdns = v == "1",
            "half-internet-routes" => p.exit_node = v == "1",
            _ => warnings.push(format!("Key tidak didukung dan diabaikan: {k}")),
        }
    }
    (p, password, warnings)
}

#[derive(Serialize)]
pub struct Imported {
    profile: Profile,
    password: Option<String>,
    warnings: Vec<String>,
}

#[tauri::command]
pub fn import_config(path: String) -> Result<Imported, String> {
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            // File milik root (mis. mode 600): baca lewat polkit.
            let out = Command::new("pkexec")
                .args(["cat", "--", &path])
                .output()
                .map_err(|e| format!("Gagal menjalankan pkexec: {e}"))?;
            if !out.status.success() {
                return Err("Gagal membaca file: autentikasi dibatalkan atau ditolak".into());
            }
            String::from_utf8(out.stdout).map_err(|_| "File bukan teks UTF-8".to_string())?
        }
        Err(e) => return Err(format!("Gagal membaca {path}: {e}")),
    };

    let (mut profile, password, mut warnings) = parse_config(&text);
    profile.name = Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| profile.host.clone());

    if password.is_some() {
        warnings.push(
            "File ini menyimpan password dalam teks biasa. Simpan password ke keyring, lalu hapus baris password dari file tersebut."
                .into(),
        );
        let mode = fs::metadata(&path).map(|m| m.permissions().mode() & 0o777).unwrap_or(0);
        if mode & 0o077 != 0 {
            warnings.push(format!(
                "Izin file {mode:o} membuat password bisa dibaca user lain. Perbaiki dengan: sudo chmod 600 {path}"
            ));
        }
    }
    Ok(Imported { profile, password, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openfortivpn_config() {
        let cfg = "host = vpn.example.com\nport = 26443\nusername = user\npassword = a=b\nset-routes = 1\nset-dns = 0\npppd-use-peerdns = 0\n# komentar\ntrusted-cert = 1F4844E3D9F49963AE1D4BE808133D688DBBB9A8E9AC677C89EFDAAD463BDEC6\nfoo = bar\n";
        let (p, pw, warn) = parse_config(cfg);
        assert_eq!(p.host, "vpn.example.com");
        assert_eq!(p.port, 26443);
        assert_eq!(p.username, "user");
        assert_eq!(pw.as_deref(), Some("a=b"));
        assert!(p.set_routes && !p.set_dns && !p.pppd_use_peerdns && !p.exit_node);
        assert_eq!(p.trusted_certs, vec!["1f4844e3d9f49963ae1d4be808133d688dbbb9a8e9ac677c89efdaad463bdec6"]);
        assert_eq!(warn.len(), 1);
        assert!(p.validate().is_ok());
    }

    #[test]
    fn rejects_option_injection() {
        let p = Profile { host: "-x".into(), username: "u".into(), ..Default::default() };
        assert!(p.validate().is_err());
        let p = Profile { host: "h".into(), username: "a\nb".into(), ..Default::default() };
        assert!(p.validate().is_err());
        let p = Profile { host: "h".into(), username: "u".into(), trusted_certs: vec!["zz".into()], ..Default::default() };
        assert!(p.validate().is_err());
    }
}
