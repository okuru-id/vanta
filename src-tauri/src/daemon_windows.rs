//! Pengganti `daemon.rs` di Windows: helper admin lewat UAC, dan jembatannya.
//!
//! ```text
//! app ──spawn──> vanta --via-uac <mode> ──named pipe──> vanta <mode> --pipe <nama> (admin)
//! ```
//!
//! Protokolnya sama dengan Linux: JSON request di baris pertama, lalu "stop" atau EOF. Jembatan
//! dibutuhkan karena proses yang naik lewat UAC tidak bisa mewarisi stdin dan stdout.

use crate::helper::{fail, read_request, wait_stop, Request, SshRequest, SSHUTTLE_STARTED_MARKER, STARTED_MARKER};
use crate::i18n::tr;
use crate::openvpn::{self, Ovpn, OvpnRequest};
use crate::platform::{self, self_exe, trusted_command};
use crate::singbox;
use crate::supervise::{supervise, Verdict};
use crate::win;
use crate::wireguard::{self, WgRequest};
use sha1::Digest;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{BufRead, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MODES: [&str; 4] = ["--helper", "--sshuttle", "--wireguard", "--openvpn"];
const PIPE_PREFIX: &str = r"\\.\pipe\vanta-";

/// Tidak ada daemon: setiap koneksi meminta izin admin.
pub fn available() -> bool {
    false
}

pub fn privileged_command(mode: &str) -> Result<Command, String> {
    let mut cmd = platform::command(&self_exe()?.display().to_string());
    cmd.args(["--via-uac", mode]);
    Ok(cmd)
}

/// Mode jembatan dan helper. None = jalankan aplikasi seperti biasa.
pub fn dispatch(args: &[String]) -> Option<i32> {
    match args.get(1..)? {
        [flag, mode] if flag == "--via-uac" => Some(run_bridge(mode).unwrap_or_else(|e| fail(&e))),
        [mode, flag, pipe] if flag == "--pipe" && MODES.contains(&mode.as_str()) => Some(run_helper(mode, pipe)),
        _ => None,
    }
}

// ---------------------------------------------------------------- program yang dipakai

/// sing-box ikut dalam installer, di folder yang sama dengan vanta.exe.
pub fn sing_box() -> PathBuf {
    self_exe().unwrap_or_default().with_file_name("sing-box.exe")
}

pub fn wireguard_exe() -> PathBuf {
    win::program_files().join(r"WireGuard\wireguard.exe")
}

pub fn openvpn_exe() -> PathBuf {
    win::program_files().join(r"OpenVPN\bin\openvpn.exe")
}

fn require(exe: PathBuf) -> Result<PathBuf, String> {
    if exe.is_file() {
        Ok(exe)
    } else {
        Err(trf!("{} tidak ditemukan", "{} not found", exe.display()))
    }
}

// ---------------------------------------------------------------- jembatan (user)

fn run_bridge(mode: &str) -> Result<i32, String> {
    if !MODES.contains(&mode) {
        return Err("mode tidak dikenal".into());
    }
    let mut request = String::new();
    std::io::stdin().lock().read_line(&mut request).map_err(|e| e.to_string())?;
    if mode == "--sshuttle" {
        request = with_host_keys(&request)?;
    }

    let name = format!("{PIPE_PREFIX}{}-{:016x}", std::process::id(), RandomState::new().build_hasher().finish());
    let pipe = |suffix: &str, outbound| {
        win::create_pipe(&format!("{name}-{suffix}"), outbound).map_err(|e| format!("gagal membuat pipe: {e}"))
    };
    let (mut input, mut output) = (pipe("in", true)?, pipe("out", false)?);

    // Kode 1 tanpa pesan = izin ditolak; aplikasi yang menjelaskannya.
    let Ok(process) = win::run_as_admin(&self_exe()?, &format!("{mode} --pipe {name}")) else {
        return Ok(1);
    };
    let process = Arc::new(process);
    let connected = Arc::new(AtomicBool::new(false));
    {
        // Helper yang mati sebelum membuka pipe akan membuat accept() menunggu selamanya.
        let (process, connected) = (process.clone(), connected.clone());
        std::thread::spawn(move || {
            let code = win::wait(&process);
            if !connected.load(Ordering::SeqCst) {
                std::process::exit(fail(&format!("helper admin berhenti sebelum tersambung (kode {code})")));
            }
        });
    }
    for p in [&input, &output] {
        win::accept(p).map_err(|e| format!("helper admin tidak tersambung: {e}"))?;
    }
    connected.store(true, Ordering::SeqCst);

    input.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    drop(request);
    std::thread::spawn(move || {
        // EOF (aplikasi keluar) menutup pipe, dan itu menghentikan helper.
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if writeln!(input, "{line}").is_err() {
                return;
            }
        }
    });
    let mut buf = [0; 8192];
    while let Ok(n @ 1..) = output.read(&mut buf) {
        let mut out = std::io::stdout();
        if out.write_all(&buf[..n]).and_then(|_| out.flush()).is_err() {
            break;
        }
    }
    Ok(win::wait(&process))
}

/// Lengkapi request dengan host key dari known_hosts. Dilakukan di jembatan karena file itu
/// milik user, dan sebelum UAC supaya server yang salah langsung ketahuan.
fn with_host_keys(request: &str) -> Result<String, String> {
    let mut req: SshRequest = serde_json::from_str(request).map_err(|e| format!("request tidak valid: {e}"))?;
    req.validate()?;
    let home = dirs::home_dir().ok_or("folder home tidak ditemukan")?;
    req.host_keys = crate::ssh::host_keys(&req.host, req.port, &home.join(".ssh").join("known_hosts"))?;
    serde_json::to_string(&req).map(|s| s + "\n").map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- helper (admin)

fn run_helper(mode: &str, pipe: &str) -> i32 {
    // Nama dari argumen: tanpa cek ini, helper bisa disuruh menulis ke file mana pun sebagai admin.
    let valid = pipe.strip_prefix(PIPE_PREFIX).is_some_and(|n| n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    if !valid || win::attach_stdio(&format!("{pipe}-in"), &format!("{pipe}-out")).is_err() {
        return 3;
    }
    if let Err(e) = win::kill_children_on_exit() {
        return fail(&format!("gagal menyiapkan helper: {e}"));
    }
    let result = match mode {
        "--helper" => forti(),
        "--sshuttle" => ssh_exit(),
        "--wireguard" => wireguard_session(),
        _ => openvpn_session(),
    };
    result.unwrap_or_else(|e| fail(&e))
}

fn forti() -> Result<i32, String> {
    let req: Request = read_request()?;
    let p = &req.profile;
    p.validate()?;
    if req.password.is_empty() || req.password.contains(['\n', '\r']) {
        return Err("password kosong atau tidak valid".into());
    }
    let exe = require(sing_box())?;
    let stop = wait_stop();
    let (mut digest, mut fingerprint) = (None, None);
    match server_cert(&p.host, p.port) {
        Ok(der) => {
            let sha256 = hex(&sha2::Sha256::digest(&der));
            if p.trusted_certs.iter().any(|c| c.eq_ignore_ascii_case(&sha256)) {
                // sing-box hanya mengenal SHA-1 untuk sertifikat utuh. Sertifikatnya sudah
                // dicocokkan dengan SHA-256 di atas.
                fingerprint = Some(hex(&sha1::Sha1::digest(&der)));
            }
            digest = Some(sha256);
        }
        Err(e) => eprintln!("WARN:   sertifikat server tidak bisa diperiksa: {e}"),
    }
    let config = singbox::forti_config(p, &req.password, fingerprint.as_deref());
    Ok(singbox::run_forti(&exe, &config, STARTED_MARKER, digest.as_deref(), &stop))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Sertifikat server (DER), tanpa dinilai. Tidak ada data yang dikirim ke server.
fn server_cert(host: &str, port: u16) -> Result<Vec<u8>, String> {
    let timeout = Duration::from_secs(5);
    let connect = || {
        let mut last = std::io::Error::other("alamat tidak ditemukan");
        for addr in (host, port).to_socket_addrs()? {
            match TcpStream::connect_timeout(&addr, timeout) {
                Ok(s) => {
                    s.set_read_timeout(Some(timeout))?;
                    s.set_write_timeout(Some(timeout))?;
                    return Ok(s);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    };
    let tcp = connect().map_err(|e: std::io::Error| e.to_string())?;
    let tls = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(true)
        .danger_accept_invalid_hostnames(true)
        .build()
        .map_err(|e| e.to_string())?
        .connect(host, tcp)
        .map_err(|e| e.to_string())?;
    let cert = tls.peer_certificate().map_err(|e| e.to_string())?.ok_or("server tidak mengirim sertifikat")?;
    cert.to_der().map_err(|e| e.to_string())
}

fn ssh_exit() -> Result<i32, String> {
    let req: SshRequest = read_request()?;
    req.validate()?;
    if !singbox::valid_host_keys(&req.host_keys) {
        return Err("host key SSH kosong atau tidak valid".into());
    }
    let exe = require(sing_box())?;
    Ok(singbox::run_ssh(&exe, &req, SSHUTTLE_STARTED_MARKER, &wait_stop()))
}

fn openvpn_session() -> Result<i32, String> {
    let req: OvpnRequest = read_request()?;
    let ovpn = Ovpn { config: req.config, username: req.username };
    ovpn.validate()?;
    let config = openvpn::inline_config(&ovpn, req.password.as_deref())?;
    let exe = require(openvpn_exe())?;
    let stop = wait_stop();
    let event_name = format!("vanta-openvpn-{}", std::process::id());
    let event = win::Event::new(&event_name).map_err(|e| e.to_string())?;

    let mut created = false;
    loop {
        let mut cmd = trusted_command(&exe);
        cmd.args(["--config", "stdin", "--service", &event_name, "0"]);
        let mut missing = None;
        let result = supervise(cmd, config.as_bytes(), STARTED_MARKER, "", &stop, |_| event.set(), None, |line| {
            eprintln!("{line}");
            missing = missing.or(openvpn::missing_adapter(line));
            Verdict::Continue
        });
        match missing {
            // Tanpa service OpenVPN, openvpn.exe tidak bisa membuat adapternya sendiri.
            Some(hwid) if !created && !stop.load(Ordering::SeqCst) => {
                created = true;
                quiet(trusted_command(&exe.with_file_name("tapctl.exe")).args(["create", "--hwid", hwid]));
            }
            Some(_) => return Err("adapter OpenVPN tidak tersedia dan tidak bisa dibuat".into()),
            None => return result,
        }
    }
}

/// Jalankan perintah; outputnya masuk log. Hasilnya berhasil atau tidak.
fn quiet(cmd: &mut Command) -> bool {
    cmd.stdin(Stdio::null()).stdout(Stdio::inherit()).stderr(Stdio::inherit()).status().is_ok_and(|s| s.success())
}

fn wireguard_session() -> Result<i32, String> {
    let req: WgRequest = read_request()?;
    req.validate()?;
    let exe = require(wireguard_exe())?;
    let stop = wait_stop();
    // Service WireGuard (SYSTEM) membaca file ini, jadi config tidak bisa lewat stdin.
    let dir = win::program_files().join(r"Vanta\run");
    win::create_private_dir(&dir).map_err(|e| format!("gagal membuat {}: {e}", dir.display()))?;
    let conf = dir.join(format!("{}.conf", req.iface));
    let service = format!("WireGuardTunnel${}", req.iface);
    let remove = || remove_tunnel(&exe, &req.iface, &service, &conf);

    // Sisa sesi sebelumnya (mis. komputer dimatikan saat terhubung).
    remove();
    std::fs::write(&conf, req.full_config()).map_err(|e| format!("gagal menulis {}: {e}", conf.display()))?;
    eprintln!("{STARTED_MARKER}");
    if !quiet(trusted_command(&exe).arg("/installtunnelservice").arg(&conf)) {
        remove();
        return Err("WireGuard gagal memasang tunnel (lihat log di atas)".into());
    }
    // Bawaannya otomatis: tunnel akan naik sendiri setiap Windows menyala.
    quiet(trusted_command(&win::windows_dir().join(r"System32\sc.exe")).args(["config", &service, "start=", "demand"]));

    let mut up = false;
    while !stop.load(Ordering::SeqCst) {
        match win::service_state(&service) {
            Some(win::SERVICE_RUNNING) if !up => {
                up = true;
                eprintln!("{}", wireguard::UP_MARKER);
            }
            Some(win::SERVICE_RUNNING | win::SERVICE_START_PENDING | win::SERVICE_STOP_PENDING) => {}
            _ => {
                wireguard_log(&exe, &req.iface);
                remove();
                return Err("tunnel WireGuard berhenti (lihat log di atas)".into());
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    remove();
    Ok(0)
}

/// Lepas tunnel bila terpasang, lalu hapus config yang berisi private key.
fn remove_tunnel(exe: &Path, iface: &str, service: &str, conf: &Path) {
    if win::service_state(service).is_some() {
        quiet(trusted_command(exe).args(["/uninstalltunnelservice", iface]));
        let begin = Instant::now();
        while win::service_state(service).is_some() && begin.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    let _ = std::fs::remove_file(conf);
}

/// Tampilkan log terakhir tunnel ini: penyebab gagalnya hanya ada di sana.
fn wireguard_log(exe: &Path, iface: &str) {
    let Ok(out) = trusted_command(exe).arg("/dumplog").stdin(Stdio::null()).output() else { return };
    let text = String::from_utf8_lossy(&out.stdout);
    let tag = format!("[{iface}]");
    let lines: Vec<&str> = text.lines().filter(|l| l.contains(&tag)).collect();
    for line in &lines[lines.len().saturating_sub(10)..] {
        eprintln!("{line}");
    }
}
