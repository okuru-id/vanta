//! OpenVPN lewat `openvpn`, dijalankan helper root.
//!
//! Profil menyimpan isi file .ovpn dengan sertifikat/key inline (`<ca>…</ca>`), username,
//! dan password di tabel rahasia. openvpn berjalan sebagai root, jadi hanya direktif yang dikenal
//! aman yang diterima: semua yang menjalankan program (`up`, `script-security`, `plugin`, …)
//! atau membaca file di luar config ditolak.

use crate::helper::{fail, read_request, wait_stop, STARTED_MARKER};
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use std::io::Write;
#[cfg(target_os = "linux")]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub const UP_MARKER: &str = "Initialization Sequence Completed";
pub const OPENVPN: &str = "/usr/sbin/openvpn";

const ALLOWED: &[&str] = &[
    "client", "tls-client", "pull", "dev", "dev-type", "proto", "remote", "remote-random", "remote-random-hostname",
    "resolv-retry", "nobind", "persist-key", "persist-tun", "persist-remote-ip", "persist-local-ip", "float",
    "port", "lport", "rport", "remote-cert-tls", "ns-cert-type", "remote-cert-ku", "remote-cert-eku",
    "verify-x509-name", "cipher", "data-ciphers", "data-ciphers-fallback", "ncp-ciphers", "ncp-disable", "auth",
    "comp-lzo", "compress", "allow-compression", "verb", "mute", "key-direction", "tls-version-min",
    "tls-version-max", "tls-cipher", "tls-ciphersuites", "tls-groups", "tls-cert-profile", "reneg-sec",
    "reneg-bytes", "reneg-pkts", "auth-nocache", "auth-retry", "auth-user-pass", "redirect-gateway", "route",
    "route-ipv6", "route-nopull", "route-delay", "route-metric", "route-gateway", "pull-filter", "dhcp-option",
    "dns", "block-outside-dns", "keepalive", "ping", "ping-restart", "ping-exit", "ping-timer-rem",
    "connect-retry", "connect-retry-max", "connect-timeout", "server-poll-timeout", "explicit-exit-notify",
    "mssfix", "fragment", "tun-mtu", "tun-mtu-extra", "link-mtu", "mtu-disc", "sndbuf", "rcvbuf", "txqueuelen",
    "push-peer-info", "tun-ipv6", "topology", "mute-replay-warnings", "replay-window", "tls-timeout",
    "hand-window", "tran-window", "inactive", "key-method", "ifconfig-nowarn", "allow-pull-fqdn",
    "ignore-unknown-option", "disable-dco", "http-proxy", "socks-proxy", "setenv", "peer-fingerprint",
];
/// Direktif berisi file: hanya boleh dalam bentuk blok inline.
const FILE_DIRECTIVES: &[&str] =
    &["ca", "cert", "key", "tls-auth", "tls-crypt", "tls-crypt-v2", "pkcs12", "crl-verify", "secret", "dh", "extra-certs"];
/// `setenv` memengaruhi environment skrip DNS bawaan openvpn (root), jadi namanya dibatasi.
const SETENV_NAMES: &[&str] = &["CLIENT_CERT", "FORWARD_COMPATIBLE"];

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Ovpn {
    /// Isi file .ovpn; sertifikat dan key inline.
    pub config: String,
    /// Username untuk `auth-user-pass`. Password di tabel rahasia.
    pub username: String,
}

fn tokens(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}

fn is_comment(line: &str) -> bool {
    line.is_empty() || line.starts_with('#') || line.starts_with(';')
}

/// Blok inline `<nama>` → Some(nama, pembuka?).
fn block_tag(line: &str) -> Option<(&str, bool)> {
    let inner = line.strip_prefix('<')?.strip_suffix('>')?;
    match inner.strip_prefix('/') {
        Some(n) => Some((n, false)),
        None => Some((inner, true)),
    }
}

fn check_directive(t: &[&str]) -> Result<(), String> {
    let name = t[0];
    if FILE_DIRECTIVES.contains(&name) {
        return if t.get(1) == Some(&"[inline]") {
            Ok(())
        } else {
            Err(trf!("{name} harus inline (<{name}>…</{name}>), bukan path file", "{name} must be inline (<{name}>…</{name}>), not a file path"))
        };
    }
    if !ALLOWED.contains(&name) {
        return Err(trf!("direktif {name} tidak didukung", "directive {name} is not supported"));
    }
    match name {
        "auth-user-pass" if t.len() > 1 => Err(tr("auth-user-pass tanpa file; isi username dan password di form", "auth-user-pass without a file; enter username and password in the form").into()),
        "http-proxy" if t.len() > 3 => Err(tr("http-proxy dengan file autentikasi tidak didukung", "http-proxy with an auth file is not supported").into()),
        "setenv" => match t.get(1) {
            // `setenv opt X` = terapkan direktif X bila dikenal: periksa X juga.
            Some(&"opt") if t.len() > 2 => check_directive(&t[2..]),
            Some(n) if SETENV_NAMES.contains(n) || n.starts_with("UV_") => Ok(()),
            _ => Err(tr("setenv hanya untuk CLIENT_CERT, FORWARD_COMPATIBLE, UV_*, atau opt", "setenv is only allowed for CLIENT_CERT, FORWARD_COMPATIBLE, UV_* or opt").into()),
        },
        _ => Ok(()),
    }
}

impl Ovpn {
    pub fn validate(&self) -> Result<(), String> {
        let mut block: Option<&str> = None;
        let mut remotes = 0;
        for (n, raw) in self.config.lines().enumerate() {
            let line = raw.trim();
            let bad = |what: &str| trf!("Baris {}: {what}", "Line {}: {what}", n + 1);
            if line.chars().any(|c| c.is_control() && c != '\t') {
                return Err(bad(tr("berisi karakter kontrol", "contains control characters")));
            }
            if let Some((tag, open)) = block_tag(line) {
                match (block, open) {
                    (None, true) if ["connection", "peer-fingerprint"].contains(&tag) || FILE_DIRECTIVES.contains(&tag) => block = Some(tag),
                    (Some(b), false) if b == tag => block = None,
                    _ => return Err(bad(&trf!("blok <{tag}> tidak valid", "invalid <{tag}> block"))),
                }
                continue;
            }
            // openvpn menutup blok pada baris yang hanya *berawalan* tag penutup, dan memotong baris
            // panjang. Tanpa cek ini, baris setelahnya lolos sebagai isi blok padahal direktif.
            if block.is_some_and(|b| b != "connection") && line.contains('<') {
                return Err(bad(tr("isi blok tidak boleh berisi <", "block contents must not contain <")));
            }
            // Isi sertifikat/key tidak diperiksa; baris di <connection> diperiksa seperti biasa.
            if block.is_some_and(|b| b != "connection") || is_comment(line) {
                continue;
            }
            let t = tokens(line);
            if t[0] == "remote" {
                remotes += 1;
            }
            check_directive(&t).map_err(|e| bad(&e))?;
        }
        if block.is_some() {
            return Err(tr("Ada blok inline yang tidak ditutup", "An inline block is not closed").into());
        }
        if remotes == 0 {
            return Err(tr("Config OpenVPN harus punya minimal satu baris remote", "An OpenVPN config needs at least one remote line").into());
        }
        if self.needs_auth() && (self.username.is_empty() || self.username.chars().any(char::is_control)) {
            return Err(tr("Config ini butuh username (auth-user-pass)", "This config needs a username (auth-user-pass)").into());
        }
        Ok(())
    }

    pub fn needs_auth(&self) -> bool {
        directives(&self.config).any(|t| t[0] == "auth-user-pass")
    }
}

/// Direktif di luar blok sertifikat.
fn directives(conf: &str) -> impl Iterator<Item = Vec<&str>> {
    let mut block: Option<&str> = None;
    conf.lines().filter_map(move |raw| {
        let line = raw.trim();
        if let Some((tag, open)) = block_tag(line) {
            block = open.then_some(tag);
            return None;
        }
        if block.is_some_and(|b| b != "connection") || is_comment(line) {
            return None;
        }
        Some(tokens(line))
    })
}

/// Windows: config lengkap untuk dikirim lewat stdin. Password ikut di dalamnya (inline, butuh
/// OpenVPN 2.6+), jadi tidak ada file rahasia.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn inline_config(ovpn: &Ovpn, password: Option<&str>) -> Result<String, String> {
    let mut conf = String::new();
    for raw in ovpn.config.lines() {
        if tokens(raw.trim()) != ["auth-user-pass"] {
            conf.push_str(raw);
            conf.push('\n');
            continue;
        }
        let pw = password.unwrap_or_default();
        // Tag penutup di username atau password membuat baris berikutnya dibaca sebagai direktif.
        let safe = |s: &str| !s.contains(['\n', '\r']) && !s.contains("</auth-user-pass");
        if pw.is_empty() || !safe(pw) || !safe(&ovpn.username) {
            return Err("username atau password OpenVPN kosong atau tidak valid".into());
        }
        conf.push_str(&format!("<auth-user-pass>\n{}\n{pw}\n</auth-user-pass>\n", ovpn.username));
    }
    Ok(conf)
}

/// Windows: jenis adapter (hwid untuk tapctl) yang harus dibuat, dari pesan gagal openvpn:
/// belum ada adapter, atau semuanya sedang dipakai koneksi lain.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn missing_adapter(line: &str) -> Option<&'static str> {
    if line.contains("All tap-windows6 adapters on this system") {
        return Some("root\\tap0901");
    }
    let missing = ["All ovpn-dco adapters on this system", "There are no TAP-Windows"];
    missing.iter().any(|m| line.contains(m)).then_some("ovpn-dco")
}

/// Host remote pertama, untuk ditampilkan.
pub fn remote_host(conf: &str) -> String {
    directives(conf).find(|t| t[0] == "remote").and_then(|t| t.get(1).map(|s| s.to_string())).unwrap_or_default()
}

/// Impor: ubah referensi file (ca, cert, auth-user-pass, …) jadi inline, dibaca relatif ke folder config.
/// Hasil: (config, username, password, peringatan).
pub fn import(text: &str, dir: &Path) -> (String, String, Option<String>, Vec<String>) {
    let (mut user, mut pass, mut warnings) = (String::new(), None, Vec::new());
    let mut out = String::new();
    let mut block: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some((tag, open)) = block_tag(line) {
            block = open.then(|| tag.to_string());
        }
        let t = tokens(line);
        let outside = block.is_none() || block.as_deref() == Some("connection");
        if outside && !is_comment(line) && t.len() > 1 && t[1] != "[inline]" {
            let read = |f: &str| std::fs::read_to_string(dir.join(f.trim_matches('"')));
            if FILE_DIRECTIVES.contains(&t[0]) {
                match read(t[1]) {
                    Ok(body) => {
                        out.push_str(&format!("<{0}>\n{1}\n</{0}>\n", t[0], body.trim()));
                        // tls-auth/tls-crypt file + arah kunci: pindah ke key-direction.
                        if let Some(d) = t.get(2) {
                            out.push_str(&format!("key-direction {d}\n"));
                        }
                    }
                    Err(e) => {
                        warnings.push(trf!("Gagal membaca {} ({e}); tempel isinya sebagai blok <{}>", "Could not read {} ({e}); paste it as a <{}> block", t[1], t[0]));
                        out.push_str(raw);
                        out.push('\n');
                    }
                }
                continue;
            }
            if t[0] == "auth-user-pass" {
                if let Ok(body) = read(t[1]) {
                    let mut l = body.lines();
                    user = l.next().unwrap_or_default().trim().to_string();
                    pass = l.next().map(|p| p.to_string()).filter(|p| !p.is_empty());
                }
                out.push_str("auth-user-pass\n");
                continue;
            }
        }
        out.push_str(raw);
        out.push('\n');
    }
    (out, user, pass, warnings)
}

#[derive(Serialize, Deserialize)]
pub struct OvpnRequest {
    pub config: String,
    pub username: String,
    pub password: Option<String>,
}

#[cfg(target_os = "linux")]
fn write_private(path: &Path, content: &str) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?
        .write_all(content.as_bytes())
}

/// Mode `--openvpn` (root).
#[cfg(target_os = "linux")]
pub fn run_helper() -> i32 {
    let req: OvpnRequest = match read_request() {
        Ok(r) => r,
        Err(e) => return fail(&e),
    };
    let ovpn = Ovpn { config: req.config, username: req.username };
    if let Err(e) = ovpn.validate() {
        return fail(&e);
    }
    let dir = std::path::PathBuf::from(format!("/run/vanta{}/ovpn-{}", crate::platform::dev_suffix(), std::process::id()));
    let code = session(&ovpn, req.password.as_deref(), &dir);
    let _ = std::fs::remove_dir_all(&dir);
    code
}

#[cfg(target_os = "linux")]
fn session(ovpn: &Ovpn, password: Option<&str>, dir: &Path) -> i32 {
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))) {
        return fail(&format!("gagal membuat {}: {e}", dir.display()));
    }
    let auth = dir.join("auth");
    let mut conf = String::from("ignore-unknown-option block-outside-dns\n");
    for raw in ovpn.config.lines() {
        if tokens(raw.trim()) == ["auth-user-pass"] {
            let pw = password.unwrap_or_default();
            if pw.is_empty() || pw.contains(['\n', '\r']) {
                return fail("password OpenVPN kosong atau tidak valid");
            }
            if let Err(e) = write_private(&auth, &format!("{}\n{pw}\n", ovpn.username)) {
                return fail(&format!("gagal menulis file auth: {e}"));
            }
            conf.push_str(&format!("auth-user-pass {}\nauth-nocache\n", auth.display()));
        } else {
            conf.push_str(raw);
            conf.push('\n');
        }
    }
    let path = dir.join("client.ovpn");
    if let Err(e) = write_private(&path, &conf) {
        return fail(&format!("gagal menulis config: {e}"));
    }

    let mut child = match Command::new(OPENVPN)
        .arg("--config")
        .arg(&path)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return fail(&format!("gagal menjalankan {OPENVPN}: {e}")),
    };
    eprintln!("{STARTED_MARKER}");

    let stop = wait_stop();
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

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "client\ndev tun\nproto udp\nremote vpn.example.com 1194\nauth-user-pass\nredirect-gateway def1\n<ca>\n-----BEGIN CERTIFICATE-----\nAAA\n-----END CERTIFICATE-----\n</ca>\n";

    #[test]
    fn validates_inline_config() {
        let o = Ovpn { config: CONF.into(), username: "u".into() };
        assert!(o.validate().is_ok());
        assert!(o.needs_auth());
        assert_eq!(remote_host(CONF), "vpn.example.com");
        assert!(Ovpn { config: CONF.into(), username: String::new() }.validate().is_err());
    }

    #[test]
    fn rejects_scripts_and_files() {
        for extra in [
            "up /tmp/x.sh",
            "script-security 2",
            "plugin /tmp/x.so",
            "ca /etc/shadow",
            "auth-user-pass /root/creds",
            "setenv PATH /tmp",
            "setenv opt up /tmp/x",
            "dns-updown /tmp/x",
            "config /tmp/other.ovpn",
            "<up>",
        ] {
            let o = Ovpn { config: format!("{CONF}{extra}\n"), username: "u".into() };
            assert!(o.validate().is_err(), "{extra}");
        }
    }

    #[test]
    fn inline_config_keeps_credentials_in_their_block() {
        let o = |u: &str| Ovpn { config: CONF.into(), username: u.into() };
        let conf = inline_config(&o("budi"), Some("rahasia")).unwrap();
        assert!(conf.contains("<auth-user-pass>\nbudi\nrahasia\n</auth-user-pass>\n"), "{conf}");
        assert!(inline_config(&o("budi"), None).is_err());
        assert!(inline_config(&o("budi"), Some("a\nplugin x")).is_err());
        assert!(inline_config(&o("</auth-user-pass>"), Some("plugin C:/evil.dll")).is_err());
    }

    #[test]
    fn detects_missing_adapter() {
        let all = |d: &str| format!("All {d} adapters on this system are currently in use or disabled.");
        assert_eq!(missing_adapter(&all("ovpn-dco")), Some("ovpn-dco"));
        assert_eq!(missing_adapter(&all("tap-windows6")), Some("root\\tap0901"));
        assert_eq!(missing_adapter("Initialization Sequence Completed"), None);
    }

    #[test]
    fn import_inlines_files() {
        let dir = std::env::temp_dir().join(format!("vanta-ovpn-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ca.crt"), "CERT\n").unwrap();
        std::fs::write(dir.join("ta.key"), "TA\n").unwrap();
        std::fs::write(dir.join("pass.txt"), "alice\nsecret\n").unwrap();
        let text = "client\nremote h 1194\nca ca.crt\ntls-auth ta.key 1\nauth-user-pass pass.txt\n";
        let (conf, user, pass, warn) = import(text, &dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(warn.is_empty());
        assert_eq!((user.as_str(), pass.as_deref()), ("alice", Some("secret")));
        assert!(conf.contains("<ca>\nCERT\n</ca>") && conf.contains("<tls-auth>\nTA\n</tls-auth>\nkey-direction 1"));
        assert!(Ovpn { config: conf, username: user }.validate().is_ok());
    }

    /// openvpn menutup blok pada baris yang hanya *berawalan* tag penutup, dan memotong baris
    /// panjang. Baris setelahnya menjadi direktif, jadi tidak boleh lolos sebagai isi blok.
    #[test]
    fn rejects_directives_smuggled_out_of_blocks() {
        let conf = |end: &str| format!("client\nremote vpn.example.com\n<ca>\nx\n{end}\nplugin /tmp/evil.so\n</ca>\n");
        for end in ["</ca>x".to_string(), "  </ca> x".into(), format!("{}</ca>", "a".repeat(255))] {
            assert!(Ovpn { config: conf(&end), username: String::new() }.validate().is_err(), "{end}");
        }
    }
}
