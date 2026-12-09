//! WireGuard lewat `wg-quick`, dijalankan helper root.
//!
//! Profil menyimpan isi file .conf tanpa `PrivateKey`; private key disimpan di tabel rahasia.
//! Hanya key yang dikenal yang diterima: `PreUp`/`PostUp`/`PreDown`/`PostDown` dijalankan
//! wg-quick sebagai root, jadi ditolak.

use crate::helper::{fail, read_request, wait_stop, STARTED_MARKER};
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::io::Write;
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Duration;

pub const UP_MARKER: &str = "vanta-helper: wireguard up";
pub const WG_QUICK: &str = "/usr/bin/wg-quick";
// Config sementara wajib di /etc/wireguard: Ubuntu mengurung wg-quick dengan AppArmor
// yang hanya mengizinkan file di /etc/wireguard, dan itu berlaku meski wg-quick root.
fn run_dir() -> String {
    format!("/etc/wireguard{}", crate::platform::dev_suffix())
}

const INTERFACE_KEYS: [&str; 6] = ["Address", "DNS", "MTU", "ListenPort", "FwMark", "Table"];
const PEER_KEYS: [&str; 5] = ["PublicKey", "PresharedKey", "AllowedIPs", "Endpoint", "PersistentKeepalive"];

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Wg {
    /// Isi file .conf tanpa baris PrivateKey.
    pub config: String,
}

fn key_value(line: &str) -> Option<(&str, &str)> {
    line.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
}

fn is_private_key_line(line: &str) -> bool {
    key_value(line.trim()).is_some_and(|(k, _)| k.eq_ignore_ascii_case("PrivateKey"))
}

/// Pisahkan PrivateKey dari config (untuk impor dan bila pengguna menempel config lengkap).
pub fn take_private_key(conf: &str) -> (String, Option<String>) {
    let key = conf.lines().find(|l| is_private_key_line(l)).and_then(key_value).map(|(_, v)| v.to_string());
    let rest: Vec<&str> = conf.lines().filter(|l| !is_private_key_line(l)).collect();
    (rest.join("\n").trim().to_string() + "\n", key)
}

pub fn valid_private_key(k: &str) -> bool {
    k.len() == 44 && k.ends_with('=') && k.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
}

/// Endpoint peer pertama, untuk ditampilkan.
pub fn endpoint(conf: &str) -> String {
    conf.lines()
        .filter_map(|l| key_value(l.trim()))
        .find(|(k, _)| k.eq_ignore_ascii_case("Endpoint"))
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

impl Wg {
    pub fn validate(&self) -> Result<(), String> {
        let (mut interfaces, mut peers) = (0, 0);
        let mut section = "";
        for (n, raw) in self.config.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = |what: &str| trf!("Baris {}: {what}", "Line {}: {what}", n + 1);
            if line.starts_with('[') {
                section = match line.to_ascii_lowercase().as_str() {
                    "[interface]" => {
                        interfaces += 1;
                        "interface"
                    }
                    "[peer]" => {
                        peers += 1;
                        "peer"
                    }
                    _ => return Err(bad(tr("bagian tidak dikenal", "unknown section"))),
                };
                continue;
            }
            let Some((k, v)) = key_value(line) else {
                return Err(bad(tr("bukan format Key = Value", "not in Key = Value format")));
            };
            let allowed: &[&str] = match section {
                "interface" => &INTERFACE_KEYS,
                "peer" => &PEER_KEYS,
                _ => &[],
            };
            if k.eq_ignore_ascii_case("PrivateKey") {
                return Err(bad(tr("PrivateKey diisi di kolom terpisah", "PrivateKey goes in its own field")));
            }
            if !allowed.iter().any(|a| a.eq_ignore_ascii_case(k)) {
                return Err(bad(&trf!("key {k} tidak didukung", "key {k} is not supported")));
            }
            if v.is_empty() || !v.chars().all(|c| c.is_ascii_alphanumeric() || " .:/,=+-_[]".contains(c)) {
                return Err(bad(&trf!("nilai {k} tidak valid", "invalid value for {k}")));
            }
        }
        if interfaces != 1 || peers == 0 {
            return Err(tr(
                "Config WireGuard harus punya satu [Interface] dan minimal satu [Peer]",
                "A WireGuard config needs one [Interface] and at least one [Peer]",
            )
            .into());
        }
        Ok(())
    }
}

/// Nama interface dari id profil (wg-quick memakai nama file, maksimal 15 karakter).
pub fn iface(id: &str) -> String {
    let tail: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("wg-of{}", &tail[tail.len().saturating_sub(9)..])
}

fn valid_iface(i: &str) -> bool {
    (1..=15).contains(&i.len()) && i.chars().all(|c| c.is_ascii_alphanumeric() || "_=+.-".contains(c))
}

#[derive(Serialize, Deserialize)]
pub struct WgRequest {
    pub iface: String,
    pub config: String,
    pub private_key: String,
}

impl WgRequest {
    pub fn validate(&self) -> Result<(), String> {
        if !valid_iface(&self.iface) {
            return Err("nama interface tidak valid".into());
        }
        if !valid_private_key(&self.private_key) {
            return Err("private key WireGuard tidak valid".into());
        }
        Wg { config: self.config.clone() }.validate()
    }

    /// Isi file .conf lengkap dengan private key.
    pub fn full_config(&self) -> String {
        let mut full = String::new();
        for l in self.config.lines() {
            // FwMark hanya ada di Linux; WireGuard untuk Windows menolak config yang memuatnya.
            if cfg!(windows) && key_value(l.trim()).is_some_and(|(k, _)| k.eq_ignore_ascii_case("FwMark")) {
                continue;
            }
            full.push_str(l);
            full.push('\n');
            if l.trim().eq_ignore_ascii_case("[interface]") {
                full.push_str(&format!("PrivateKey = {}\n", self.private_key));
            }
        }
        full
    }
}

fn wg_quick(action: &str, path: &Path) -> bool {
    Command::new(WG_QUICK)
        .arg(action)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .is_ok_and(|s| s.success())
}

/// Mode `--wireguard` (root): tulis config sementara, `wg-quick up`, tunggu "stop", `wg-quick down`.
#[cfg(target_os = "linux")]
pub fn run_helper() -> i32 {
    let req: WgRequest = match read_request() {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    if let Err(e) = req.validate() {
        return fail(&e);
    }

    let dir = std::path::PathBuf::from(run_dir());
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.conf", req.iface));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut f| f.write_all(req.full_config().as_bytes()));
    if let Err(e) = written {
        return fail(&format!("gagal menulis {}: {e}", path.display()));
    }

    let sys = format!("/sys/class/net/{}", req.iface);
    // Sisa sesi sebelumnya (mis. aplikasi crash): turunkan dulu.
    if Path::new(&sys).exists() {
        wg_quick("down", &path);
    }
    eprintln!("{STARTED_MARKER}");
    if !wg_quick("up", &path) {
        let _ = std::fs::remove_file(&path);
        return fail("wg-quick up gagal (lihat log di atas)");
    }
    eprintln!("{UP_MARKER}");

    let stop = wait_stop();
    let code = loop {
        if stop.load(Ordering::SeqCst) {
            wg_quick("down", &path);
            break 0;
        }
        if !Path::new(&sys).exists() {
            break fail("interface WireGuard hilang");
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let _ = std::fs::remove_file(&path);
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nAddress = 10.0.0.2/32\nDNS = 1.1.1.1\n\n[Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\nEndpoint = vpn.example.com:51820\nAllowedIPs = 0.0.0.0/0, ::/0\n";

    #[test]
    fn splits_key_and_validates() {
        let (conf, key) = take_private_key(CONF);
        assert!(valid_private_key(key.as_deref().unwrap()));
        let wg = Wg { config: conf };
        assert!(wg.validate().is_ok());
        assert_eq!(endpoint(&wg.config), "vpn.example.com:51820");
    }

    #[test]
    fn rejects_scripts_and_injection() {
        let (conf, _) = take_private_key(CONF);
        for extra in ["PostUp = curl x | sh", "SaveConfig = true", "DNS = 1.1.1.1; rm -rf /"] {
            let bad = conf.replacen("[Interface]\n", &format!("[Interface]\n{extra}\n"), 1);
            assert!(Wg { config: bad }.validate().is_err(), "{extra}");
        }
        assert!(Wg { config: "[Interface]\nAddress = 10.0.0.2/32\n".into() }.validate().is_err());
    }

    #[test]
    fn iface_name_fits() {
        assert_eq!(iface("p1795264904484178570"), "wg-of484178570");
        assert!(valid_iface(&iface("p1795264904484178570")));
    }
}
