//! sing-box: menjalankan FortiGate dan exit lewat SSH di Windows, pengganti openfortivpn dan
//! sshuttle yang tidak ada di sana. Versinya dikunci (scripts/fetch-sing-box.mjs) karena
//! format config-nya sering berubah. Config dikirim lewat stdin, jadi rahasia tidak masuk file.
//!
//! Trafik ditangkap adapter TUN: yang cocok masuk ke tunnel, sisanya keluar langsung.

use crate::helper::{fail, SshRequest};
use crate::platform;
use crate::profile::Forti;
use crate::supervise::{supervise, Verdict};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub const FORTI_UP: &str = "Tunnel is up and running";
pub const SSH_UP: &str = "Connected to server";

/// Alamat adapter TUN. 198.18.0.0/15 tidak dipakai di jaringan mana pun (RFC 2544).
const TUN_ADDRESS: &str = "198.18.0.1/30";
/// Resolver yang dihubungi dari server SSH lewat TCP, karena SSH tidak bisa meneruskan UDP.
const SSH_DNS: &str = "1.1.1.1";
/// Sama dengan pengecualian sshuttle di Linux.
const LOCAL_NETS: [&str; 6] =
    ["127.0.0.0/8", "169.254.0.0/16", "224.0.0.0/4", "10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"];

/// `fingerprint`: SHA-1 sertifikat server bila cocok dengan `trusted_certs`; None = cek CA biasa.
pub fn forti_config(p: &Forti, password: &str, fingerprint: Option<&str>) -> Value {
    let mut dns = json!({ "servers": [{ "type": "local", "tag": "local" }] });
    if p.set_dns {
        dns["servers"].as_array_mut().unwrap().push(json!({
            "type": "openconnect", "tag": "vpn-dns", "endpoint": "vpn",
            "accept_default_resolvers": true, "accept_search_domain": true,
        }));
        if p.exit_node {
            dns["final"] = json!("vpn-dns");
        } else {
            // Nama yang tidak dikenal DNS kantor (atau tunnel belum naik) ditanyakan ke DNS biasa.
            dns["rules"] = json!([
                { "action": "evaluate", "server": "vpn-dns", "timeout": "3s" },
                { "match_response": true, "response_rcode": "NOERROR", "action": "respond" },
            ]);
            dns["final"] = json!("local");
        }
    }
    let mut tls = json!({});
    if let Some(f) = fingerprint {
        tls["peer_fingerprint"] = json!([f]);
    }
    json!({
        // Percobaan ulang hanya dicatat di level debug; `interesting` yang menyaring sisanya.
        "log": { "level": "debug", "timestamp": false },
        "dns": dns,
        "endpoints": [{
            "type": "openconnect", "tag": "vpn", "flavor": "fortinet",
            "server": format!("https://{}:{}", p.host, p.port),
            "username": p.username, "password": password,
            "external_auth_disabled": true,
            "tls": tls,
        }],
        "inbounds": [{
            "type": "tun", "tag": "tun", "address": [TUN_ADDRESS], "stack": "gvisor", "auto_route": true,
            // Memblokir IPv6 dan DNS di luar tunnel, jadi hanya bila semua trafik memang lewat VPN.
            "strict_route": p.exit_node && p.set_dns,
            "dns_mode": if p.set_dns { "hijack" } else { "disabled" },
        }],
        "outbounds": [{ "type": "direct", "tag": "direct" }],
        "route": {
            // preferred_by = route yang dikirim FortiGate.
            "rules": [{ "preferred_by": ["vpn"], "outbound": "vpn" }],
            "final": if p.exit_node { "vpn" } else { "direct" },
            "auto_detect_interface": true,
            "default_domain_resolver": "local",
        },
    })
}

/// Algoritma host key yang diminta ke server, sesuai key yang sudah tepercaya.
fn host_key_algorithms(keys: &[String]) -> Vec<&str> {
    let mut algorithms = Vec::new();
    for kind in keys.iter().filter_map(|k| k.split(' ').next()) {
        match kind {
            "ssh-rsa" => algorithms.extend(["rsa-sha2-512", "rsa-sha2-256"]),
            k => algorithms.push(k),
        }
    }
    algorithms
}

/// Host key "tipe base64". Daftarnya tidak boleh kosong: sing-box lalu menerima server mana pun,
/// padahal password dikirim ke server itu.
pub fn valid_host_keys(keys: &[String]) -> bool {
    !keys.is_empty()
        && keys.iter().all(|k| {
            k.split_once(' ').is_some_and(|(kind, data)| {
                (kind == "ssh-ed25519" || kind == "ssh-rsa" || kind.starts_with("ecdsa-sha2-nistp"))
                    && kind.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !data.is_empty()
                    && data.chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
            })
        })
}

/// `probe_port`: port lokal yang diteruskan ke resolver lewat SSH, untuk memastikan tunnel jalan.
pub fn ssh_config(req: &SshRequest, probe_port: u16) -> Value {
    let filled = |v: &Option<String>| v.clone().filter(|s| !s.is_empty());
    let mut ssh = json!({
        "type": "ssh", "tag": "ssh",
        "server": req.host, "server_port": req.port, "user": req.user,
        "host_key": req.host_keys,
        "host_key_algorithms": host_key_algorithms(&req.host_keys),
    });
    match filled(&req.password) {
        Some(pw) => ssh["password"] = json!(pw),
        None => {
            ssh["private_key"] = json!(filled(&req.key).unwrap_or_default());
            if let Some(pp) = filled(&req.passphrase) {
                ssh["private_key_passphrase"] = json!(pp);
            }
        }
    }
    json!({
        "log": { "level": "info", "timestamp": false },
        "dns": {
            "servers": [
                { "type": "tcp", "tag": "remote", "server": SSH_DNS, "detour": "ssh" },
                { "type": "local", "tag": "local" },
            ],
            "final": "remote",
            "strategy": "ipv4_only",
        },
        "inbounds": [
            {
                "type": "tun", "tag": "tun", "address": [TUN_ADDRESS], "stack": "gvisor",
                "auto_route": true, "strict_route": true, "route_exclude_address": LOCAL_NETS,
            },
            {
                "type": "direct", "tag": "probe", "listen": "127.0.0.1", "listen_port": probe_port,
                "network": "tcp", "override_address": SSH_DNS, "override_port": 53,
            },
        ],
        "outbounds": [ssh, { "type": "direct", "tag": "direct" }],
        "route": {
            "rules": [
                // Juga DNS yang dikirim aplikasi langsung ke server lain, mis. 8.8.8.8.
                { "inbound": ["tun"], "port": 53, "action": "hijack-dns" },
                // QUIC ditolak supaya browser pindah ke TCP dan tidak keluar dengan IP asli.
                // UDP lain keluar langsung, sama seperti sshuttle.
                { "network": "udp", "port": 443, "action": "reject" },
                { "network": ["udp", "icmp"], "outbound": "direct" },
            ],
            "final": "ssh",
            "auto_detect_interface": true,
            "default_domain_resolver": "local",
        },
    })
}

/// Kirim satu pertanyaan DNS (TCP) lewat port probe; dijawab berarti login SSH dan
/// penerusan TCP di server berhasil.
fn probe_tunnel(port: u16) -> Verdict {
    // Panjang (2), id, flag RD, 1 pertanyaan, nama root ".", tipe NS, kelas IN.
    const QUERY: [u8; 19] = [0, 17, 0x56, 0x41, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1];
    let ask = || -> std::io::Result<()> {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
        s.set_read_timeout(Some(Duration::from_secs(8)))?;
        s.write_all(&QUERY)?;
        s.read_exact(&mut [0; 4])
    };
    // sing-box butuh waktu untuk membuka port, dan adapter baru bisa memutus percobaan pertama.
    for _ in 0..20 {
        if ask().is_ok() {
            return Verdict::Up;
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
    Verdict::Fatal("server SSH tersambung, tetapi tidak meneruskan koneksi (cek AllowTcpForwarding)".into())
}

fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port())
}

/// Teks setelah `marker` di satu baris log.
fn after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    line.split_once(marker).map(|(_, rest)| rest.trim())
}

/// `digest`: SHA-256 sertifikat server, ditampilkan bila sertifikatnya tidak tepercaya.
pub fn judge_forti(line: &str, digest: Option<&str>) -> Verdict {
    if line.contains("tunnel established using") || line.contains("tunnel re-established using") {
        return Verdict::Up;
    }
    if line.contains("waiting for authentication") {
        return Verdict::Fatal("username atau password ditolak, atau server meminta kode OTP (belum didukung)".into());
    }
    if let Some(e) = after(line, "client terminated:") {
        let certificate = ["x509", "certificate", "fingerprint"].iter().any(|w| e.contains(w));
        return Verdict::Fatal(match digest {
            Some(d) if certificate => format!(
                "sertifikat server tidak tepercaya ({e}). Bila yakin servernya benar, tambahkan ini ke sertifikat tepercaya: {d}"
            ),
            _ => e.to_string(),
        });
    }
    fatal_line(line)
}

pub fn judge_ssh(line: &str) -> Verdict {
    // Langsung berhenti: setiap koneksi dari komputer ini akan mencoba login lagi, dan server
    // bisa memblokir IP-nya.
    if let Some(e) = after(line, "connect to ssh server:") {
        if ["unable to authenticate", "host key mismatch", "no common algorithm"].iter().any(|w| e.contains(w)) {
            return Verdict::Fatal(format!("login SSH gagal: {e}"));
        }
    }
    fatal_line(line)
}

/// sing-box mencatat penyebabnya dengan FATAL sebelum keluar. Dua awalan lain berarti crash.
fn fatal_line(line: &str) -> Verdict {
    if line.starts_with("panic: ") || line.starts_with("fatal error: ") {
        return Verdict::Fatal(format!("sing-box crash: {line}"));
    }
    match line.strip_prefix("FATAL") {
        Some(e) => Verdict::Fatal(e.trim_start_matches(|c: char| "[]0123456789 ".contains(c)).to_string()),
        None => Verdict::Continue,
    }
}

/// Baris yang layak masuk panel log. Baris per koneksi dibuang karena berisi alamat yang dibuka.
fn interesting(line: &str) -> bool {
    let connection = ["connection to ", "connection from ", "packet to ", "packet from "];
    fatal_line(line) != Verdict::Continue
        || line.contains("connect to ssh server:")
        || (line.contains("endpoint/openconnect") && !connection.iter().any(|w| line.contains(w)))
}

fn run(
    exe: &Path,
    config: &Value,
    marks: (&str, &str),
    stop: &AtomicBool,
    probe: Option<u16>,
    judge: impl Fn(&str) -> Verdict,
) -> i32 {
    let mut cmd = platform::trusted_command(exe);
    cmd.args(["run", "--disable-color", "-c", "stdin"]);
    let input = config.to_string();
    let probe = probe.map(|port| Box::new(move || probe_tunnel(port)) as Box<dyn FnOnce() -> Verdict + Send>);
    let result = supervise(cmd, input.as_bytes(), marks.0, marks.1, stop, platform::interrupt, probe, |line| {
        if interesting(line) {
            eprintln!("{line}");
        }
        judge(line)
    });
    result.unwrap_or_else(|e| fail(&e))
}

pub fn run_forti(exe: &Path, config: &Value, started: &str, digest: Option<&str>, stop: &AtomicBool) -> i32 {
    run(exe, config, (started, FORTI_UP), stop, None, |line| judge_forti(line, digest))
}

pub fn run_ssh(exe: &Path, req: &SshRequest, started: &str, stop: &AtomicBool) -> i32 {
    match free_port() {
        Ok(port) => run(exe, &ssh_config(req, port), (started, SSH_UP), stop, Some(port), judge_ssh),
        Err(e) => fail(&format!("gagal membuka port lokal: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn forti(exit_node: bool, set_dns: bool) -> Forti {
        Forti { host: "vpn.example.com".into(), username: "budi".into(), exit_node, set_dns, ..Default::default() }
    }

    fn ssh_request() -> SshRequest {
        SshRequest {
            host: "srv.example.com".into(),
            user: "budi".into(),
            port: 22,
            password: Some("rahasia".into()),
            key: None,
            passphrase: None,
            host_keys: vec!["ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl".into()],
        }
    }

    #[test]
    fn forti_options_map_to_config() {
        let split = forti_config(&forti(false, true), "pw", None);
        assert_eq!(split["route"]["final"], "direct");
        assert_eq!(split["inbounds"][0]["strict_route"], false);
        assert_eq!(split["dns"]["final"], "local");
        assert_eq!(split["endpoints"][0]["tls"], json!({}));
        let exit = forti_config(&forti(true, true), "pw", Some("ab12"));
        assert_eq!(exit["route"]["final"], "vpn");
        assert_eq!(exit["inbounds"][0]["strict_route"], true);
        assert_eq!(exit["dns"]["final"], "vpn-dns");
        assert_eq!(exit["endpoints"][0]["tls"]["peer_fingerprint"][0], "ab12");
        // Tanpa DNS kantor, DNS sistem tidak disentuh (strict_route akan memblokirnya).
        let no_dns = forti_config(&forti(true, false), "pw", None);
        assert_eq!(no_dns["inbounds"][0]["strict_route"], false);
        assert_eq!(no_dns["inbounds"][0]["dns_mode"], "disabled");
    }

    #[test]
    fn host_keys_are_required_and_checked() {
        let key = |k: &str| vec![k.to_string()];
        assert!(!valid_host_keys(&[]));
        assert!(valid_host_keys(&ssh_request().host_keys));
        for bad in ["", "ssh-ed25519", "ssh-ed25519 ", "ssh-dss AAAA", "ssh-ed25519 AA\nAA", "* ssh-ed25519 AAAA"] {
            assert!(!valid_host_keys(&key(bad)), "{bad:?}");
        }
        assert_eq!(host_key_algorithms(&key("ssh-rsa AAAA")), ["rsa-sha2-512", "rsa-sha2-256"]);
    }

    #[test]
    fn judges_output() {
        let up = "INFO endpoint/openconnect[vpn]: fortinet tunnel established using TLS";
        assert_eq!(judge_forti(up, None), Verdict::Up);
        let cert = "ERROR endpoint/openconnect[vpn]: client terminated: x509: certificate signed by unknown authority";
        assert!(matches!(judge_forti(cert, Some("abc")), Verdict::Fatal(e) if e.ends_with("abc")));
        assert!(matches!(judge_forti("INFO endpoint/openconnect[vpn]: waiting for authentication", None), Verdict::Fatal(_)));
        let auth = "ERROR [1 2ms] connection: open connection to 1.1.1.1:53 using outbound/ssh[ssh]: connect to ssh server: ssh: handshake failed: ssh: unable to authenticate";
        assert!(matches!(judge_ssh(auth), Verdict::Fatal(_)));
        assert_eq!(judge_ssh("ERROR x: connect to ssh server: EOF"), Verdict::Continue);
        assert_eq!(fatal_line("FATAL[0000] start service: akses ditolak"), Verdict::Fatal("start service: akses ditolak".into()));
        assert_eq!(fatal_line("panic: aduh"), Verdict::Fatal("sing-box crash: panic: aduh".into()));
        assert!(interesting("panic: aduh") && interesting("FATAL[0000] gagal"));
        assert!(!interesting("INFO [1 0ms] endpoint/openconnect[vpn]: outbound connection to 10.0.0.5:443"));
        assert!(!interesting("INFO [1 0ms] inbound/tun[tun]: inbound connection to 93.184.216.34:443"));
    }

    /// Config diperiksa sing-box asli: SING_BOX=/path/sing-box cargo test -- --ignored sing_box
    #[test]
    #[ignore = "butuh program sing-box"]
    fn sing_box_accepts_configs() {
        let exe = std::env::var("SING_BOX").unwrap();
        let mut configs = vec![ssh_config(&ssh_request(), 5353)];
        for (exit, dns) in [(false, false), (false, true), (true, false), (true, true)] {
            configs.push(forti_config(&forti(exit, dns), "pw", Some("0123456789abcdef0123456789abcdef01234567")));
        }
        for config in configs {
            let mut child =
                Command::new(&exe).args(["check", "-c", "stdin"]).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all(config.to_string().as_bytes()).unwrap();
            let out = child.wait_with_output().unwrap();
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success() && stderr.is_empty(), "{stderr}\n{config:#}");
        }
    }
}
