//! Koneksi tersimpan (tabel `profiles` di vanta.db) dan rahasianya (tabel `secrets`).
//! `profiles.json` lama dimigrasi sekali ke tabel lalu diganti nama jadi `profiles.json.migrated`.
//!
//! Satu profil = satu koneksi dengan `kind`. Field khusus tipe disimpan rata di objek
//! yang sama: `{"id":..,"name":..,"kind":"fortigate","host":..}`.

use crate::db::SecretChange;
use crate::netbird::NbConfig;
use crate::openvpn::{self, Ovpn};
use crate::tailscale::TsConfig;
use crate::wireguard::{self, Wg};
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::{fs, io::ErrorKind, path::Path, path::PathBuf, process::Command};

fn keyring_service() -> String {
    format!("vanta{}", crate::platform::dev_suffix())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub auto_reconnect: bool,
    /// Grup buatan pengguna untuk mengelompokkan daftar; kosong = tanpa grup.
    #[serde(default)]
    pub group: String,
    #[serde(flatten)]
    pub config: Config,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Config {
    Fortigate(Forti),
    SshExit(Ssh),
    Ssh(Ssh),
    Tailscale(TsConfig),
    Wireguard(Wg),
    Netbird(NbConfig),
    Openvpn(Ovpn),
}

impl Config {
    pub fn kind(&self) -> &'static str {
        match self {
            Config::Fortigate(_) => "fortigate",
            Config::SshExit(_) => "ssh_exit",
            Config::Ssh(_) => "ssh",
            Config::Tailscale(_) => "tailscale",
            Config::Wireguard(_) => "wireguard",
            Config::Netbird(_) => "netbird",
            Config::Openvpn(_) => "openvpn",
        }
    }
}

/// FortiGate SSL VPN (openfortivpn). Juga isi request ke helper root.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Forti {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub trusted_certs: Vec<String>,
    pub set_routes: bool,
    pub set_dns: bool,
    pub pppd_use_peerdns: bool,
    /// Semua trafik lewat VPN (openfortivpn --half-internet-routes).
    pub exit_node: bool,
}

impl Default for Forti {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: 443,
            username: String::new(),
            trusted_certs: Vec::new(),
            set_routes: true,
            set_dns: true,
            pppd_use_peerdns: false,
            exit_node: false,
        }
    }
}

/// Cara login SSH. Rahasia tersimpan = password, atau passphrase bila memakai key.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
#[serde(rename_all = "snake_case")]
pub enum SshAuth {
    #[default]
    Password,
    Key,
}

/// Server SSH: dipakai exit lewat SSH (sshuttle) dan sesi terminal.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Ssh {
    pub host: String,
    pub user: String,
    pub port: u16,
    pub auth: SshAuth,
    /// Path private key (mode key). Kosong = key bawaan di ~/.ssh.
    pub key_path: String,
    /// ID profil VPN terkait (khusus SSH terminal). Kosong = tidak terkait VPN.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vpn_id: String,
}

impl Default for Ssh {
    fn default() -> Self {
        Self {
            host: String::new(),
            user: String::new(),
            port: 22,
            auth: SshAuth::Password,
            key_path: String::new(),
            vpn_id: String::new(),
        }
    }
}

pub fn valid_host(h: &str) -> bool {
    !h.is_empty() && !h.starts_with('-') && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

pub fn valid_user(u: &str) -> bool {
    !u.is_empty() && !u.starts_with('-') && u.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

impl Forti {
    /// Dipakai di aplikasi dan di helper root, jadi input ke openfortivpn selalu tervalidasi.
    pub fn validate(&self) -> Result<(), String> {
        if !valid_host(&self.host) {
            return Err(tr("Host tidak valid (hanya huruf, angka, titik, dan tanda minus)", "Invalid host (letters, digits, dots and hyphens only)").into());
        }
        if self.port == 0 {
            return Err(tr("Port harus di antara 1 dan 65535", "Port must be between 1 and 65535").into());
        }
        if self.username.is_empty() || self.username.chars().any(char::is_control) {
            return Err(tr("Username wajib diisi dan tidak boleh berisi karakter kontrol", "Username is required and must not contain control characters").into());
        }
        for c in &self.trusted_certs {
            if c.len() != 64 || !c.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("Trusted cert bukan SHA256 hex 64 karakter: {c}"));
            }
        }
        Ok(())
    }
}

impl Ssh {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_host(&self.host) {
            return Err(tr("Host SSH tidak valid", "Invalid SSH host").into());
        }
        if !valid_user(&self.user) {
            return Err(tr("User SSH tidak valid (huruf, angka, titik, garis bawah, atau minus)", "Invalid SSH user (letters, digits, dots, underscores or hyphens)").into());
        }
        if self.port == 0 {
            return Err(tr("Port SSH harus di antara 1 dan 65535", "SSH port must be between 1 and 65535").into());
        }
        let key = &self.key_path;
        // is_absolute: di Windows path-nya C:\...
        let absolute = key.starts_with('/') || key.starts_with("~/") || std::path::Path::new(key).is_absolute();
        if !key.is_empty() && (!absolute || key.chars().any(char::is_control)) {
            return Err(tr("Path key harus path lengkap atau diawali ~/", "Key path must be a full path or start with ~/").into());
        }
        Ok(())
    }
}

impl Profile {
    pub fn validate(&self) -> Result<(), String> {
        match &self.config {
            Config::Fortigate(f) => f.validate(),
            Config::SshExit(s) | Config::Ssh(s) => s.validate(),
            Config::Tailscale(t) => t.validate(),
            Config::Wireguard(w) => w.validate(),
            Config::Netbird(n) => n.validate(),
            Config::Openvpn(o) => o.validate(),
        }
    }

    /// Nama untuk ditampilkan: nama profil, atau host bila kosong.
    pub fn label(&self) -> String {
        if !self.name.trim().is_empty() {
            return self.name.clone();
        }
        match &self.config {
            Config::Fortigate(f) => f.host.clone(),
            Config::SshExit(s) | Config::Ssh(s) => s.host.clone(),
            Config::Tailscale(_) => "Tailscale".into(),
            Config::Netbird(_) => "NetBird".into(),
            Config::Openvpn(o) => Some(openvpn::remote_host(&o.config)).filter(|h| !h.is_empty()).unwrap_or_else(|| "OpenVPN".into()),
            Config::Wireguard(w) => wireguard::endpoint(&w.config).split(':').next().unwrap_or("WireGuard").to_string(),
        }
    }
}

// ---------------------------------------------------------------- penyimpanan

pub fn config_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join(format!("vanta{}", crate::platform::dev_suffix()));
    // Nama lama aplikasi: OpenFortie. Pindahkan datanya sekali (hanya app terinstall;
    // build dev tidak boleh mengambil data legacy milik instance lain).
    let old = base.join("openfortie");
    if !crate::platform::is_dev() && !dir.exists() && old.is_dir() {
        let _ = fs::rename(&old, &dir);
    }
    dir
}

fn store_path() -> PathBuf {
    config_dir().join("profiles.json")
}

#[derive(Deserialize)]
struct Store {
    profiles: Vec<Profile>,
}

pub fn load() -> Vec<Profile> {
    load_legacy().unwrap_or_else(|| {
        crate::db::profiles_load()
            .unwrap_or_default()
            .iter()
            .filter_map(|d| serde_json::from_str(d).ok())
            .collect()
    })
}

/// Jangan mengganti seluruh tabel dengan daftar kosong/parsial bila pembacaan gagal.
pub(crate) fn try_load() -> Result<Vec<Profile>, String> {
    if let Some(profiles) = load_legacy() {
        return Ok(profiles);
    }
    crate::db::profiles_load()?
        .iter()
        .map(|d| serde_json::from_str(d).map_err(|_| tr("Gagal membaca profil", "Failed to read profile").to_string()))
        .collect()
}

fn load_legacy() -> Option<Vec<Profile>> {
    let profiles = load_file()?;
    if store(&profiles, SecretChange::Keep).is_ok() {
        crate::tailscale::remove_legacy();
        let _ = fs::rename(store_path(), config_dir().join("profiles.json.migrated"));
    }
    Some(profiles)
}

/// Profil dari file lama (profiles.json v2, atau v1 + tailscale.json) yang belum masuk tabel.
fn load_file() -> Option<Vec<Profile>> {
    let text = fs::read_to_string(store_path()).ok();
    if let Some(store) = text.as_deref().and_then(|t| serde_json::from_str::<Store>(t).ok()) {
        return Some(store.profiles);
    }
    let v1: Vec<V1Profile> = text.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
    let ts = crate::tailscale::load_legacy();
    if v1.is_empty() && ts.is_none() {
        return None;
    }
    if let Some(t) = &text {
        let _ = fs::write(config_dir().join("profiles.v1.json"), t);
    }
    Some(migrate(v1, ts))
}

fn store(profiles: &[Profile], secret: SecretChange<'_>) -> Result<(), String> {
    let rows = profiles
        .iter()
        .map(|p| {
            let v = serde_json::to_value(p).map_err(|e| e.to_string())?;
            let kind = v["kind"].as_str().unwrap_or_default().to_string();
            Ok((p.id.clone(), kind, v.to_string()))
        })
        .collect::<Result<Vec<_>, String>>()?;
    crate::db::profiles_store(&rows, secret).map_err(|e| trf!("Gagal menyimpan profil: {e}", "Failed to save profiles: {e}"))
}

pub fn find(id: &str) -> Result<Profile, String> {
    load().into_iter().find(|p| p.id == id).ok_or_else(|| tr("Koneksi tidak ditemukan", "Connection not found").into())
}

// ---------------------------------------------------------------- migrasi v1

/// Profil versi 1: FortiGate dengan pengaturan exit SSH menempel.
#[derive(Deserialize)]
#[serde(default)]
struct V1Profile {
    id: String,
    name: String,
    auto_reconnect: bool,
    #[serde(flatten)]
    forti: Forti,
    ssh_exit: bool,
    ssh_host: String,
    ssh_user: String,
    ssh_port: u16,
}

impl Default for V1Profile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            auto_reconnect: true,
            forti: Forti::default(),
            ssh_exit: false,
            ssh_host: String::new(),
            ssh_user: String::new(),
            ssh_port: 22,
        }
    }
}

/// Setting SSH dipecah jadi koneksi sendiri; rahasianya dipindah ke id barunya.
fn migrate(v1: Vec<V1Profile>, ts: Option<TsConfig>) -> Vec<Profile> {
    let mut out = Vec::new();
    for p in v1 {
        let has_ssh = p.ssh_exit || !p.ssh_host.is_empty();
        out.push(Profile {
            id: p.id.clone(),
            name: p.name.clone(),
            auto_reconnect: p.auto_reconnect, group: String::new(),
            config: Config::Fortigate(p.forti),
        });
        if has_ssh && !p.ssh_host.is_empty() {
            let id = format!("{}-ssh", p.id);
            move_secret(&format!("{}:ssh", p.id), &id);
            out.push(Profile {
                id,
                name: format!("{} (SSH)", p.name),
                auto_reconnect: true, group: String::new(),
                config: Config::SshExit(Ssh { host: p.ssh_host, user: p.ssh_user, port: p.ssh_port, ..Default::default() }),
            });
        }
    }
    if let Some(t) = ts {
        // ID tetap agar migrasi yang terulang memindahkan rahasia ke tempat yang sama.
        let id = "tailscale".to_string();
        move_secret("tailscale:authkey", &id);
        out.push(Profile { id, name: "Tailscale".into(), auto_reconnect: true, group: String::new(), config: Config::Tailscale(t) });
    }
    out
}

fn move_secret(from: &str, to: &str) {
    if let Some(s) = get_secret(from) {
        if set_secret(to, &s).is_ok() {
            delete_secret(from);
        }
    }
}

fn new_id() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    format!("p{nanos}")
}

// ---------------------------------------------------------------- rahasia

/// Satu rahasia per koneksi (password VPN/SSH, passphrase, private key, auth key), di tabel
/// `secrets` vanta.db. Rahasia lama di keyring dipindah ke tabel saat pertama dibaca.
pub fn get_secret(id: &str) -> Option<String> {
    if let Some(s) = crate::db::secret_get(id) {
        return Some(s);
    }
    let service = keyring_service();
    for service in [service.as_str(), "openfortie"] {
        let Ok(old) = keyring::Entry::new(service, id) else { continue };
        if let Ok(s) = old.get_password() {
            if set_secret(id, &s).is_ok() {
                let _ = old.delete_credential();
            }
            return Some(s);
        }
    }
    None
}

pub fn set_secret(id: &str, secret: &str) -> Result<(), String> {
    crate::db::secret_set(id, secret).map_err(|e| trf!("Rahasia gagal disimpan: {e}", "Failed to store secret: {e}"))
}

pub fn delete_secret(id: &str) {
    crate::db::secret_delete(id);
    delete_legacy_secret(id);
}

fn delete_legacy_secret(id: &str) {
    let service = keyring_service();
    for service in [service.as_str(), "openfortie"] {
        if let Ok(e) = keyring::Entry::new(service, id) {
            let _ = e.delete_credential();
        }
    }
}

// ---------------------------------------------------------------- perintah UI

#[tauri::command]
pub fn list_profiles() -> Vec<Profile> {
    load()
}

/// Rahasia tersimpan, untuk ditampilkan (tersamar) di form.
#[tauri::command]
pub fn saved_secret(id: String) -> Option<String> {
    get_secret(&id)
}

// UI dan beberapa sesi MCP bisa menulis bersamaan. Lindungi siklus baca-ubah-simpan.
static PROFILE_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[tauri::command]
pub fn save_profile(app: tauri::AppHandle, profile: Profile, secret: Option<String>) -> Result<Profile, String> {
    save(&app, profile, secret, None)
}

/// Untuk edit parsial, pastikan profil belum berubah dan pertahankan rahasia yang tidak dikirim.
pub(crate) fn save(app: &tauri::AppHandle, mut profile: Profile, mut secret: Option<String>, previous: Option<&Profile>) -> Result<Profile, String> {
    match &mut profile.config {
        Config::Fortigate(f) => {
            f.host = f.host.trim().into();
            f.username = f.username.trim().into();
            f.trusted_certs = f.trusted_certs.iter().map(|c| c.trim().to_lowercase()).filter(|c| !c.is_empty()).collect();
        }
        Config::SshExit(s) => {
            for f in [&mut s.host, &mut s.user, &mut s.key_path] {
                *f = f.trim().into();
            }
            s.vpn_id.clear();
        }
        Config::Ssh(s) => {
            for f in [&mut s.host, &mut s.user, &mut s.key_path, &mut s.vpn_id] {
                *f = f.trim().into();
            }
        }
        Config::Tailscale(t) => {
            for f in [&mut t.login_server, &mut t.hostname, &mut t.exit_node] {
                *f = f.trim().into();
            }
        }
        Config::Netbird(n) => {
            for f in [&mut n.management_url, &mut n.nb_profile, &mut n.hostname] {
                *f = f.trim().into();
            }
        }
        Config::Openvpn(o) => o.username = o.username.trim().into(),
        Config::Wireguard(w) => {
            // Config lengkap yang ditempel: PrivateKey dipindah ke tabel rahasia.
            let (conf, key) = wireguard::take_private_key(&w.config);
            w.config = conf;
            if secret.as_deref().is_none_or(|s| s.trim().is_empty()) {
                secret = key;
            }
            if let Some(k) = secret.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
                if !wireguard::valid_private_key(k) {
                    return Err(tr("Private key WireGuard tidak valid", "Invalid WireGuard private key").into());
                }
            }
        }
    }
    profile.validate()?;
    profile.name = profile.label().trim().to_string();
    if profile.id.is_empty() {
        profile.id = new_id();
    }

    let _write = PROFILE_WRITE.lock().unwrap();
    let mut all = try_load()?;
    check_previous(&all, previous)?;
    if let Config::Ssh(s) = &profile.config {
        if !s.vpn_id.is_empty() && !all.iter().any(|p| p.id == s.vpn_id && !matches!(p.config, Config::Ssh(_))) {
            return Err(tr("VPN terkait tidak ditemukan", "Linked VPN not found").into());
        }
    }
    let change = match secret.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => SecretChange::Set(&profile.id, s),
        None if previous.is_some() => {
            if previous.is_some_and(|old| credential_target_changed(&old.config, &profile.config)) && get_secret(&profile.id).is_some() {
                return Err("Tujuan atau autentikasi berubah. Isi kredensial baru atau edit langsung di Vanta.".into());
            }
            SecretChange::Keep
        }
        // Form UI dapat menghapus rahasia opsional dengan mengosongkan field.
        None if matches!(profile.config, Config::Tailscale(_) | Config::Netbird(_) | Config::SshExit(_) | Config::Ssh(_)) => {
            SecretChange::Delete(&profile.id)
        }
        None => SecretChange::Keep,
    };
    match all.iter_mut().find(|p| p.id == profile.id) {
        Some(p) => *p = profile.clone(),
        None => all.push(profile.clone()),
    }
    store(&all, change)?;
    if let SecretChange::Delete(id) = change {
        delete_legacy_secret(id);
    }
    drop(_write);
    crate::tray::sync_profiles(app);
    Ok(profile)
}

// Jangan meneruskan kredensial tersimpan ke tujuan baru lewat edit lalu connect.
pub(crate) fn credential_target_changed(old: &Config, new: &Config) -> bool {
    match (old, new) {
        (Config::Fortigate(a), Config::Fortigate(b)) => a.host != b.host || a.port != b.port || a.trusted_certs != b.trusted_certs,
        (Config::SshExit(a), Config::SshExit(b)) | (Config::Ssh(a), Config::Ssh(b)) => {
            a.host != b.host || a.port != b.port || a.user != b.user || a.auth != b.auth || a.key_path != b.key_path
        }
        (Config::Netbird(a), Config::Netbird(b)) => a.management_url != b.management_url || a.nb_profile != b.nb_profile,
        (Config::Tailscale(a), Config::Tailscale(b)) => a.login_server != b.login_server || a.account_id != b.account_id,
        (Config::Openvpn(a), Config::Openvpn(b)) => a.config != b.config,
        _ => false,
    }
}

fn check_previous(all: &[Profile], previous: Option<&Profile>) -> Result<(), String> {
    if let Some(old) = previous {
        let latest = all.iter().find(|p| p.id == old.id);
        if serde_json::to_value(latest).map_err(|e| e.to_string())? != serde_json::to_value(old).map_err(|e| e.to_string())? {
            return Err("Profil sudah berubah atau dihapus. Baca ulang daftar koneksi.".into());
        }
    }
    Ok(())
}

#[tauri::command]
pub fn delete_profile(app: tauri::AppHandle, id: String) -> Result<(), String> {
    delete(&app, &id, None)
}

pub(crate) fn delete(app: &tauri::AppHandle, id: &str, previous: Option<&Profile>) -> Result<(), String> {
    let _write = PROFILE_WRITE.lock().unwrap();
    let mut all = try_load()?;
    check_previous(&all, previous)?;
    all.retain(|p| p.id != id);
    for p in &mut all {
        if let Config::Ssh(s) = &mut p.config {
            if s.vpn_id == id {
                s.vpn_id.clear();
            }
        }
    }
    store(&all, SecretChange::Delete(id))?;
    delete_legacy_secret(id);
    drop(_write);
    crate::tray::sync_profiles(app);
    Ok(())
}

// ---------------------------------------------------------------- impor config openfortivpn

/// Parser format config openfortivpn (`key = value`, `#` komentar).
pub fn parse_config(text: &str) -> (Forti, Option<String>, Vec<String>) {
    let mut p = Forti::default();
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
                Err(_) => warnings.push(trf!("Port tidak valid: {v}", "Invalid port: {v}")),
            },
            "username" => p.username = v.into(),
            "password" => password = Some(v.to_string()),
            "trusted-cert" => p.trusted_certs.push(v.to_lowercase()),
            "set-routes" => p.set_routes = v == "1",
            "set-dns" => p.set_dns = v == "1",
            "pppd-use-peerdns" => p.pppd_use_peerdns = v == "1",
            "half-internet-routes" => p.exit_node = v == "1",
            _ => warnings.push(trf!("Key tidak didukung dan diabaikan: {k}", "Unsupported key ignored: {k}")),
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
pub fn import_config(path: String, kind: String) -> Result<Imported, String> {
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            // File milik root (mis. mode 600): baca lewat polkit.
            let out = Command::new("pkexec")
                .args(["cat", "--", &path])
                .output()
                .map_err(|e| trf!("Gagal menjalankan pkexec: {e}", "Failed to run pkexec: {e}"))?;
            if !out.status.success() {
                return Err(tr("Gagal membaca file: autentikasi dibatalkan atau ditolak", "Could not read file: authentication cancelled or denied").into());
            }
            String::from_utf8(out.stdout).map_err(|_| "File bukan teks UTF-8".to_string())?
        }
        Err(e) => return Err(trf!("Gagal membaca {path}: {e}", "Failed to read {path}: {e}")),
    };

    let is_wg = text.lines().any(|l| l.trim().eq_ignore_ascii_case("[interface]"));
    if kind == "openvpn" {
        let dir = Path::new(&path).parent().unwrap_or(Path::new("."));
        let (config, username, password, mut warnings) = openvpn::import(&text, dir);
        let name = Path::new(&path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let o = Ovpn { config, username };
        if openvpn::remote_host(&o.config).is_empty() {
            return Err(tr("Bukan config OpenVPN: tidak ada baris remote", "Not an OpenVPN config: no remote line").into());
        }
        warnings.extend(o.validate().err());
        let profile = Profile { id: String::new(), name, auto_reconnect: true, group: String::new(), config: Config::Openvpn(o) };
        return Ok(Imported { profile, password, warnings });
    }
    if kind == "wireguard" && !is_wg {
        return Err(tr("Bukan config WireGuard: tidak ada bagian [Interface]", "Not a WireGuard config: no [Interface] section").into());
    }
    if kind == "fortigate" && is_wg {
        return Err(tr("File ini config WireGuard, bukan openfortivpn", "This file is a WireGuard config, not openfortivpn").into());
    }

    if is_wg {
        let (config, password) = wireguard::take_private_key(&text);
        let name = Path::new(&path).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let wg = Wg { config };
        let warnings = wg.validate().err().into_iter().collect();
        let profile = Profile { id: String::new(), name, auto_reconnect: true, group: String::new(), config: Config::Wireguard(wg) };
        return Ok(Imported { profile, password, warnings });
    }

    let (forti, password, mut warnings) = parse_config(&text);
    if forti.host.is_empty() {
        return Err(tr("Bukan config openfortivpn: tidak ada baris host", "Not an openfortivpn config: no host line").into());
    }
    let name = Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| forti.host.clone());

    if password.is_some() {
        warnings.push(
            tr(
                "File ini menyimpan password dalam teks biasa. Simpan password di form koneksi, lalu hapus baris password dari file tersebut.",
                "This file stores the password in plain text. Save the password in the connection form, then remove the password line from the file.",
            )
            .into(),
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).map(|m| m.permissions().mode() & 0o777).unwrap_or(0);
            if mode & 0o077 != 0 {
                warnings.push(trf!(
                    "Izin file {mode:o} membuat password bisa dibaca user lain. Perbaiki dengan: sudo chmod 600 {path}",
                    "File mode {mode:o} lets other users read the password. Fix with: sudo chmod 600 {path}"
                ));
            }
        }
    }
    let profile = Profile { id: String::new(), name, auto_reconnect: true, group: String::new(), config: Config::Fortigate(forti) };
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
        let p = Forti { host: "-x".into(), username: "u".into(), ..Default::default() };
        assert!(p.validate().is_err());
        let p = Forti { host: "h".into(), username: "a\nb".into(), ..Default::default() };
        assert!(p.validate().is_err());
        let p = Forti { host: "h".into(), username: "u".into(), trusted_certs: vec!["zz".into()], ..Default::default() };
        assert!(p.validate().is_err());
        let ssh = |user: &str, key: &str| Ssh { host: "h".into(), user: user.into(), key_path: key.into(), ..Default::default() };
        assert!(ssh("-oProxyCommand", "").validate().is_err());
        assert!(ssh("u", "id_rsa").validate().is_err());
        assert!(ssh("u", "~/.ssh/id rsa").validate().is_ok());
        assert_eq!(ssh("u", r"C:\Users\budi\.ssh\id_rsa").validate().is_ok(), cfg!(windows));
    }

    #[test]
    fn v2_roundtrip_keeps_kind_and_fields() {
        let p = Profile {
            id: "a".into(),
            name: "Kantor".into(),
            auto_reconnect: false, group: String::new(),
            config: Config::Fortigate(Forti { host: "vpn.x".into(), username: "u".into(), ..Default::default() }),
        };
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.contains("\"kind\":\"fortigate\"") && json.contains("\"host\":\"vpn.x\""));
        let back: Profile = serde_json::from_str(&json).unwrap();
        assert!(!back.auto_reconnect);
        assert!(matches!(back.config, Config::Fortigate(f) if f.host == "vpn.x" && f.port == 443));
    }

    #[test]
    fn stale_edits_and_deletes_do_not_overwrite_newer_profiles() {
        let old: Profile = serde_json::from_str(r#"{"id":"p1","kind":"fortigate","name":"Office"}"#).unwrap();
        let mut latest = old.clone();
        assert!(check_previous(std::slice::from_ref(&latest), Some(&old)).is_ok());
        latest.group = "Team".into();
        assert!(check_previous(&[latest], Some(&old)).is_err());
        assert!(check_previous(&[], Some(&old)).is_err());
    }

    #[test]
    fn ssh_profile_without_auth_defaults_to_password() {
        let old = r#"{"id":"a","name":"VPS","kind":"ssh_exit","host":"h","user":"u","port":22}"#;
        let p: Profile = serde_json::from_str(old).unwrap();
        assert!(matches!(&p.config, Config::SshExit(s) if s.auth == SshAuth::Password && s.key_path.is_empty() && s.vpn_id.is_empty()));
        assert!(!serde_json::to_string(&p).unwrap().contains("vpn_id"));
        let new = r#"{"id":"b","name":"VPS","kind":"ssh","host":"h","user":"u","port":22,"auth":"key","key_path":"~/.ssh/k","vpn_id":"vpn-1"}"#;
        let p: Profile = serde_json::from_str(new).unwrap();
        assert!(matches!(&p.config, Config::Ssh(s) if s.auth == SshAuth::Key && s.key_path == "~/.ssh/k" && s.vpn_id == "vpn-1"));
        assert!(serde_json::to_string(&p).unwrap().contains("\"vpn_id\":\"vpn-1\""));
    }

    #[test]
    fn migrates_v1_splitting_ssh() {
        let v1 = r#"[{"id":"p1","name":"Kantor","host":"vpn.x","port":26443,"username":"u","trusted_certs":[],
            "set_routes":true,"set_dns":false,"pppd_use_peerdns":false,"auto_reconnect":true,"exit_node":true,
            "ssh_exit":true,"ssh_host":"ssh.x","ssh_user":"root","ssh_port":2222},
            {"id":"p2","name":"Lain","host":"vpn.y","username":"v"}]"#;
        let old: Vec<V1Profile> = serde_json::from_str(v1).unwrap();
        let out = migrate(old, None);
        assert_eq!(out.len(), 3);
        assert!(matches!(&out[0].config, Config::Fortigate(f) if f.port == 26443 && f.exit_node && !f.set_dns));
        assert_eq!(out[1].id, "p1-ssh");
        assert!(matches!(&out[1].config, Config::SshExit(s) if s.host == "ssh.x" && s.user == "root" && s.port == 2222));
        assert!(matches!(&out[2].config, Config::Fortigate(f) if f.host == "vpn.y" && f.port == 443));
    }
}

#[cfg(test)]
mod real_data {
    /// Jalankan manual: XDG_CONFIG_HOME=<salinan> cargo test real_migration -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_migration() {
        let ps = super::load();
        println!("{}", serde_json::to_string_pretty(&ps).unwrap());
        assert_eq!(super::load().len(), ps.len(), "load kedua harus membaca tabel tanpa migrasi ulang");
    }
}
