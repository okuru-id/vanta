//! NetBird: koneksi bertipe `netbird` lewat CLI `netbird` (berjalan sebagai user).
//! Satu koneksi = satu profil NetBird (`netbird profile`), jadi beberapa akun bisa disimpan.

use crate::i18n::tr;
use crate::tailscale::{run, valid_hostname, valid_url, LONG, SHORT, TIMEOUT_ERR};
use crate::{platform, profile};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::process::Command;
use tauri::AppHandle;

pub const DEFAULT_MANAGEMENT_URL: &str = "https://api.netbird.io:443";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct NbConfig {
    pub management_url: String,
    /// Nama profil NetBird untuk koneksi ini.
    pub nb_profile: String,
    pub hostname: String,
}

impl Default for NbConfig {
    fn default() -> Self {
        Self { management_url: DEFAULT_MANAGEMENT_URL.into(), nb_profile: "default".into(), hostname: String::new() }
    }
}

fn valid_profile(p: &str) -> bool {
    (1..=32).contains(&p.len()) && !p.starts_with('-') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

impl NbConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_url(&self.management_url) {
            return Err(tr("Management URL harus URL http(s) tanpa spasi", "Management URL must be an http(s) URL without spaces").into());
        }
        if !valid_profile(&self.nb_profile) {
            return Err(tr(
                "Nama profil NetBird hanya huruf, angka, minus, dan garis bawah",
                "NetBird profile name may only contain letters, digits, hyphens and underscores",
            )
            .into());
        }
        if !valid_hostname(&self.hostname) {
            return Err(tr("Hostname hanya huruf, angka, dan tanda minus", "Hostname may only contain letters, digits and hyphens").into());
        }
        Ok(())
    }
}

pub fn cli() -> Result<String, String> {
    platform::find_program(
        "netbird",
        &["/usr/bin/netbird", "/Applications/NetBird.app/Contents/MacOS/netbird", r"C:\Program Files\Netbird\netbird.exe"],
    )
    .ok_or_else(|| tr("netbird belum terpasang (lihat docs.netbird.io)", "netbird is not installed (see docs.netbird.io)").into())
}

#[derive(Serialize, Default)]
pub struct NbStatus {
    installed: bool,
    /// Status daemon: Connected, Idle, Connecting, NeedsLogin, ...
    state: String,
    profile: String,
    ip: String,
    fqdn: String,
    peers_connected: u64,
    peers_total: u64,
    error: String,
}

#[tauri::command]
pub async fn nb_status() -> NbStatus {
    status()
}

fn status() -> NbStatus {
    let Ok(nb) = cli() else { return NbStatus::default() };
    let mut st = NbStatus { installed: true, ..Default::default() };
    let out = match Command::new(nb).args(["status", "--json"]).output() {
        Ok(o) => o,
        Err(e) => {
            st.error = e.to_string();
            return st;
        }
    };
    let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) else {
        st.error = String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or_default().to_string();
        return st;
    };
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    st.state = s(&v["daemonStatus"]);
    st.profile = s(&v["profileName"]);
    st.ip = s(&v["netbirdIp"]).split('/').next().unwrap_or_default().to_string();
    st.fqdn = s(&v["fqdn"]);
    st.peers_connected = v["peers"]["connected"].as_u64().unwrap_or(0);
    st.peers_total = v["peers"]["total"].as_u64().unwrap_or(0);
    st.error = s(&v["management"]["error"]);
    st
}

fn profiles() -> Vec<String> {
    let Ok(nb) = cli() else { return Vec::new() };
    let Ok(out) = Command::new(nb).args(["profile", "list"]).output() else { return Vec::new() };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect()
}

#[tauri::command]
pub async fn nb_profiles() -> Vec<String> {
    profiles()
}

fn nb(app: &AppHandle, args: &[&str], limit: std::time::Duration) -> Result<(), String> {
    let mut cmd = Command::new(cli()?);
    cmd.args(args);
    run(app, "netbird", cmd, limit).map(|_| ()).map_err(|e| {
        if e == TIMEOUT_ERR {
            tr("NetBird tidak merespons (login belum selesai?)", "NetBird is not responding (login not finished?)").into()
        } else {
            e
        }
    })
}

/// Connect koneksi NetBird `id`: pindah ke profilnya (buat bila belum ada), lalu `netbird up`.
/// Dipakai command UI dan menu tray.
pub fn up(app: &AppHandle, id: &str) -> Result<(), String> {
    let p = profile::find(id)?;
    let profile::Config::Netbird(c) = &p.config else {
        return Err("Bukan koneksi NetBird".into());
    };
    c.validate()?;
    let st = status();
    if st.profile != c.nb_profile {
        // Ganti profil hanya bisa saat terputus.
        if st.state != "Idle" && !st.state.is_empty() {
            nb(app, &["down"], SHORT)?;
        }
        if !profiles().contains(&c.nb_profile) {
            nb(&app, &["profile", "add", &c.nb_profile], SHORT)?;
        }
        nb(&app, &["profile", "select", &c.nb_profile], SHORT)?;
    }

    let mut args = vec!["up", "--no-browser", "--management-url", &c.management_url];
    if !c.hostname.is_empty() {
        args.extend(["--hostname", &c.hostname]);
    }
    // Setup key lewat file agar tidak terlihat di daftar proses.
    let key_file = profile::get_secret(&id).map(|key| {
        let path = std::env::temp_dir().join(format!("vanta-nb-{}", std::process::id()));
        let _ = platform::write_private(&path, &key);
        path.display().to_string()
    });
    if let Some(f) = &key_file {
        args.extend(["--setup-key-file", f]);
    }
    let r = nb(app, &args, LONG);
    if let Some(f) = key_file {
        let _ = std::fs::remove_file(f);
    }
    r
}

#[tauri::command]
pub async fn nb_up(app: AppHandle, id: String) -> Result<(), String> {
    up(&app, &id)
}

/// Disconnect NetBird (command UI dan menu tray).
pub fn down(app: &AppHandle) -> Result<(), String> {
    nb(app, &["down"], SHORT)
}

#[tauri::command]
pub async fn nb_down(app: AppHandle) -> Result<(), String> {
    down(&app)
}

/// Daemon NetBird sedang terhubung? Kembalikan (terhubung, nama profil aktif).
pub fn mesh_state() -> (bool, String) {
    let st = status();
    (st.state == "Connected", st.profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates() {
        assert!(NbConfig::default().validate().is_ok());
        let bad = NbConfig { nb_profile: "--evil".into(), ..Default::default() };
        assert!(bad.validate().is_err());
        let bad = NbConfig { management_url: "ftp://x".into(), ..Default::default() };
        assert!(bad.validate().is_err());
    }
}
