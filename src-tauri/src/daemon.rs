//! Daemon root (`vanta --daemon`, dijalankan systemd) dan jembatannya.
//!
//! ```text
//! app ──spawn──> vanta --via-daemon <mode> ──unix socket──> daemon ──spawn──> vanta <mode> (root)
//! ```
//!
//! Protokol helper (`--helper`, `--sshuttle`) tidak berubah: stdin/stdout/stderr helper
//! langsung memakai socket. Jembatan hanya proses user biasa yang meneruskan stdin dan
//! output, lalu keluar dengan kode keluar helper, jadi `vpn.rs` dan `sshexit.rs` tetap
//! memperlakukannya seperti proses pkexec. Tanpa daemon, app memakai pkexec.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::io::AsRawFd;
use std::process::{Command, Stdio};

const SOCKET: &str = "/run/vanta.sock";
const POLKIT_ACTION: &str = "id.okuru.vanta.daemon";
const MODES: [&str; 4] = ["--helper", "--sshuttle", "--wireguard", "--openvpn"];
/// Baris terakhir dari daemon ke jembatan: `vanta-daemon: exit <kode>`.
const EXIT_PREFIX: &str = "vanta-daemon: exit ";

fn socket_path() -> String {
    std::env::var("VANTA_SOCKET").unwrap_or_else(|_| SOCKET.into())
}

/// Daemon dipakai bila socket-nya ada, kecuali dimatikan dengan VANTA_NO_DAEMON=1.
pub fn available() -> bool {
    std::env::var_os("VANTA_NO_DAEMON").is_none() && std::path::Path::new(&socket_path()).exists()
}

/// Perintah untuk menjalankan helper sebagai root: lewat daemon bila ada, jika tidak lewat pkexec.
pub fn privileged_command(mode: &str) -> Result<Command, String> {
    // App yang diinstall ulang saat masih berjalan memegang file lama yang sudah dihapus:
    // current_exe() berakhir " (deleted)" dan spawn-nya ENOENT. Pakai path tanpa akhiran
    // itu — file di path yang sama adalah versi barunya.
    let mut exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(s) = exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        exe = std::path::PathBuf::from(s);
    }
    let mut cmd = if available() {
        let mut c = Command::new(exe);
        c.arg("--via-daemon");
        c
    } else {
        let mut c = Command::new("pkexec");
        c.arg(exe);
        c
    };
    cmd.arg(mode);
    Ok(cmd)
}

// ---------------------------------------------------------------- jembatan (user)

/// `vanta --via-daemon <mode>`.
pub fn run_bridge(mode: &str) -> i32 {
    let fail = |m: String| {
        eprintln!("ERROR:  {m}");
        2
    };
    let mut sock = match UnixStream::connect(socket_path()) {
        Ok(s) => s,
        Err(e) => return fail(format!("daemon vanta tidak merespons ({e}). Periksa: systemctl status vanta")),
    };
    if writeln!(sock, "{mode}").is_err() {
        return fail("gagal mengirim ke daemon".into());
    }
    // stdin app -> daemon. EOF (app menutup pipe) diteruskan sebagai shutdown agar helper berhenti.
    let mut to_daemon = sock.try_clone().expect("clone socket");
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_daemon);
        let _ = to_daemon.shutdown(std::net::Shutdown::Write);
    });
    let mut code = 1;
    let mut err = std::io::stderr();
    for line in BufReader::new(sock).lines().map_while(Result::ok) {
        match line.strip_prefix(EXIT_PREFIX) {
            Some(c) => code = c.trim().parse().unwrap_or(1),
            None => {
                let _ = writeln!(err, "{line}");
            }
        }
    }
    code
}

// ---------------------------------------------------------------- daemon (root)

/// `vanta --daemon`.
pub fn run_daemon() -> i32 {
    let path = socket_path();
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("gagal membuka {path}: {e}");
            return 1;
        }
    };
    // Semua user boleh tersambung; izin diputuskan polkit per koneksi.
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666));
    eprintln!("vanta daemon mendengarkan di {path}");
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            if let Err(e) = serve(stream) {
                eprintln!("koneksi ditolak: {e}");
            }
        });
    }
    0
}

fn serve(mut stream: UnixStream) -> Result<(), String> {
    let (pid, uid) = peer(&stream)?;
    // Baca baris mode per byte agar tidak ada data request yang ikut terbaca;
    // sisanya dibaca langsung oleh helper dari socket.
    let mut mode = Vec::new();
    let mut b = [0u8; 1];
    while mode.len() < 32 {
        if stream.read(&mut b).map_err(|e| e.to_string())? == 0 || b[0] == b'\n' {
            break;
        }
        mode.push(b[0]);
    }
    let mode = String::from_utf8_lossy(&mode).to_string();
    let reply = |s: &mut UnixStream, msg: &str| {
        let _ = writeln!(s, "ERROR:  {msg}");
        let _ = writeln!(s, "{EXIT_PREFIX}2");
    };
    if !MODES.contains(&mode.as_str()) {
        reply(&mut stream, "mode tidak dikenal");
        return Err(format!("mode {mode:?}"));
    }
    if !authorized(pid, uid) {
        reply(&mut stream, "tidak diizinkan oleh polkit (id.okuru.vanta.daemon)");
        return Err(format!("polkit menolak uid {uid}"));
    }

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let io = || stream.try_clone().map(|s| Stdio::from(std::os::fd::OwnedFd::from(s)));
    let status = Command::new(exe)
        .arg(&mode)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        // Dipakai helper sshuttle untuk mencari home user pemanggil, sama seperti lewat pkexec.
        .env("PKEXEC_UID", uid.to_string())
        .stdin(io().map_err(|e| e.to_string())?)
        .stdout(io().map_err(|e| e.to_string())?)
        .stderr(io().map_err(|e| e.to_string())?)
        .status()
        .map_err(|e| e.to_string())?;
    let _ = writeln!(stream, "{EXIT_PREFIX}{}", status.code().unwrap_or(1));
    Ok(())
}

/// PID dan UID proses di ujung socket (SO_PEERCRED).
fn peer(stream: &UnixStream) -> Result<(i32, u32), String> {
    let mut cred: libc::ucred = unsafe { std::mem::zeroed() };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: buffer berukuran ucred, len diisi kernel.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    if rc != 0 {
        return Err("SO_PEERCRED gagal".into());
    }
    Ok((cred.pid, cred.uid))
}

fn authorized(pid: i32, uid: u32) -> bool {
    // Build debug: lewati polkit agar bisa diuji tanpa memasang policy.
    if cfg!(debug_assertions) && std::env::var_os("VANTA_SKIP_POLKIT").is_some() {
        return true;
    }
    // Start time mencegah PID dipakai ulang proses lain di antara cek dan aksi.
    let Some(start) = std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|s| s.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(19).map(String::from)))
    else {
        return false;
    };
    Command::new("pkcheck")
        .args(["--action-id", POLKIT_ACTION, "--allow-user-interaction", "--process"])
        .arg(format!("{pid},{start},{uid}"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
