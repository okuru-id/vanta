//! SSH: sesi interaktif di terminal dalam aplikasi (ssh di PTY) dan pembacaan private key.
//!
//! Password/passphrase tidak pernah masuk argumen, env, atau file: ssh memanggil vanta
//! sebagai SSH_ASKPASS, lalu vanta membacanya dari keyring.

use crate::i18n::tr;
use crate::platform;
use crate::profile::{self, Config, Ssh, SshAuth};
use std::collections::{BTreeSet, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::async_runtime::spawn_blocking;
use tauri::ipc::Response;
use tauri::State;
use webkit2gtk::WebViewExt;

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

struct Terminal {
    /// Sisi master PTY.
    pty: Arc<File>,
    child: Child,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Terminal yang terbuka, per nomor sesi. Menghapus entri mengakhiri ssh-nya.
#[derive(Default)]
pub struct Terminals(Mutex<HashMap<u32, Terminal>>);

impl Terminals {
    fn pty(&self, session: u32) -> Option<Arc<File>> {
        self.0.lock().unwrap().get(&session).map(|t| t.pty.clone())
    }

    /// Tunggu ssh yang PTY-nya sudah tertutup; hasilnya kode keluar, None bila dihentikan paksa.
    fn wait(&self, session: u32) -> Option<i32> {
        let mut terminal = self.0.lock().unwrap().remove(&session)?;
        // ssh tinggal keluar. Bila tetap tertahan, Drop yang menghentikannya.
        for _ in 0..100 {
            if let Ok(Some(status)) = terminal.child.try_wait() {
                return status.code();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }

    fn close(&self, session: u32) {
        let terminal = self.0.lock().unwrap().remove(&session);
        drop(terminal); // di luar lock
    }

    pub fn close_all(&self) {
        let all = std::mem::take(&mut *self.0.lock().unwrap());
        drop(all);
    }
}

fn cvt(r: libc::c_int) -> std::io::Result<()> {
    if r == -1 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Pasangan PTY (master, slave). Keduanya O_CLOEXEC, supaya tidak terbawa ke proses lain
/// yang dijalankan aplikasi pada saat yang sama.
fn open_pty() -> std::io::Result<(File, File)> {
    let mut name = [0 as libc::c_char; 64];
    let (master, name) = unsafe {
        let fd = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
        cvt(fd)?;
        let master = File::from_raw_fd(fd);
        cvt(libc::grantpt(fd))?;
        cvt(libc::unlockpt(fd))?;
        match libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) {
            0 => (master, std::ffi::CStr::from_ptr(name.as_ptr()).to_string_lossy().into_owned()),
            e => return Err(std::io::Error::from_raw_os_error(e)),
        }
    };
    let slave = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY).open(name)?;
    Ok((master, slave))
}

fn set_size(pty: &File, cols: u16, rows: u16) -> std::io::Result<()> {
    let size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
    cvt(unsafe { libc::ioctl(pty.as_raw_fd(), libc::TIOCSWINSZ, &size) })
}

/// Jalankan `cmd` dengan PTY baru sebagai terminal pengendalinya.
fn spawn_in_pty(mut cmd: Command, cols: u16, rows: u16) -> std::io::Result<Terminal> {
    let (pty, slave) = open_pty()?;
    set_size(&pty, cols, rows)?;
    cmd.stdin(slave.try_clone()?).stdout(slave.try_clone()?).stderr(slave);
    // Sesi sendiri + terminal pengendali: ssh membaca password dari /dev/tty, dan ikut
    // berhenti (SIGHUP) bila aplikasi mati.
    unsafe {
        cmd.pre_exec(|| {
            cvt(libc::setsid())?;
            cvt(libc::ioctl(0, libc::TIOCSCTTY, 0))
        });
    }
    let child = cmd.spawn()?;
    Ok(Terminal { pty: Arc::new(pty), child })
}

/// Jalankan ssh untuk profil ini; hasilnya nomor sesi untuk perintah `ssh_*` lain.
#[tauri::command(async)]
pub fn ssh_open(terminals: State<'_, Terminals>, id: String, cols: u16, rows: u16) -> Result<u32, String> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let p = profile::find(&id)?;
    p.validate()?;
    let s = ssh_config(&p.config)?;
    // Pesan read_key lebih jelas daripada pesan ssh. Kosong = key bawaan atau ssh-agent.
    if s.auth == SshAuth::Key && !s.key_path.is_empty() {
        read_key(&s.key_path)?;
    }
    // Tanpa rahasia tersimpan, ssh bertanya langsung di terminal.
    let askpass = profile::get_secret(&id).is_some();
    let mut cmd = Command::new("ssh");
    cmd.args(ssh_args(s, askpass)).env("TERM", "xterm-256color");
    if askpass {
        cmd.env("SSH_ASKPASS", platform::self_exe()?).env("SSH_ASKPASS_REQUIRE", "force").env(ASKPASS_ENV, &id);
    }
    let terminal = spawn_in_pty(cmd, cols, rows).map_err(|e| trf!("Gagal menjalankan ssh: {e}", "Failed to run ssh: {e}"))?;
    let session = NEXT.fetch_add(1, Ordering::Relaxed);
    terminals.0.lock().unwrap().insert(session, terminal);
    Ok(session)
}

/// Tunggu output berikutnya; kosong = sesi berakhir, lanjutkan dengan `ssh_wait`.
///
/// UI meminta potongan berikutnya setelah yang sebelumnya tampil. Jadi output besar
/// ditahan PTY, bukan menumpuk di webview.
#[tauri::command]
pub async fn ssh_read(terminals: State<'_, Terminals>, session: u32) -> Result<Response, String> {
    let Some(pty) = terminals.pty(session) else { return Ok(Response::new(Vec::new())) };
    spawn_blocking(move || {
        let mut buf = vec![0; 64 * 1024];
        let n = loop {
            match (&*pty).read(&mut buf) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                // Linux memberi EIO setelah ssh selesai.
                r => break r.unwrap_or(0),
            }
        };
        buf.truncate(n);
        Response::new(buf)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Akhiri sesi yang outputnya sudah habis. Hasilnya kode keluar shell di server, atau 255
/// bila ssh sendiri gagal (login ditolak, koneksi putus).
#[tauri::command(async)]
pub fn ssh_wait(terminals: State<'_, Terminals>, session: u32) -> Option<i32> {
    terminals.wait(session)
}

/// Kirim input. UI menunggu tiap panggilan selesai supaya urutannya terjaga.
#[tauri::command]
pub async fn ssh_write(terminals: State<'_, Terminals>, session: u32, data: String) -> Result<(), String> {
    let Some(pty) = terminals.pty(session) else { return Ok(()) };
    // Bisa tertahan saat ssh belum membaca (mis. paste besar), jadi jangan di thread utama.
    spawn_blocking(move || (&*pty).write_all(data.as_bytes()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ssh_resize(terminals: State<'_, Terminals>, session: u32, cols: u16, rows: u16) -> Result<(), String> {
    terminals.pty(session).map_or(Ok(()), |pty| set_size(&pty, cols, rows)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn ssh_close(terminals: State<'_, Terminals>, session: u32) {
    terminals.close(session);
}

/// Tempel clipboard ke elemen yang sedang fokus. Lewat WebKit karena halaman tidak
/// diizinkan membaca clipboard.
#[tauri::command]
pub fn paste(window: tauri::WebviewWindow) -> Result<(), String> {
    window.with_webview(|w| w.inner().execute_editing_command("Paste")).map_err(|e| e.to_string())
}

/// Font monospace yang terpasang (tanpa font ikon dan emoji), untuk pengaturan terminal.
#[tauri::command(async)]
pub fn mono_fonts() -> Vec<String> {
    let out = Command::new("fc-list").args([":spacing=100:color=False:lang=en", "--format", "%{family[0]}\n"]).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    text.lines().map(String::from).collect::<BTreeSet<_>>().into_iter().collect()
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

    /// Terminal pengendali, ukuran, input, dan akhir sesi.
    #[test]
    fn pty_runs_command() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "stty size </dev/tty; read x; echo \"dapat:$x\""]);
        let t = spawn_in_pty(cmd, 101, 33).unwrap();
        (&*t.pty).write_all(b"halo\n").unwrap();
        let mut out = Vec::new();
        let _ = (&*t.pty).read_to_end(&mut out); // EIO di akhir
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("33 101") && out.contains("dapat:halo"), "{out}");
    }

    /// Kode keluar tetap terbaca walau PTY lebih dulu tertutup daripada prosesnya.
    #[test]
    fn wait_returns_exit_code() {
        let terminals = Terminals::default();
        for (script, code) in [("exit 3", Some(3)), ("exec <&- >&- 2>&-; sleep 0.2; exit 255", Some(255)), ("kill -9 $$", None)] {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            let t = spawn_in_pty(cmd, 80, 24).unwrap();
            let _ = (&*t.pty).read_to_end(&mut Vec::new());
            terminals.0.lock().unwrap().insert(1, t);
            assert_eq!(terminals.wait(1), code, "{script}");
            assert!(terminals.pty(1).is_none());
        }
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
