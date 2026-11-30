//! Terminal dalam aplikasi (ssh, scp, atau shell lokal di PTY), dan pembacaan private key.
//!
//! Password/passphrase tidak pernah masuk argumen, env, atau file: ssh memanggil vanta
//! sebagai SSH_ASKPASS, lalu vanta membacanya dari keyring.

use crate::i18n::tr;
use crate::platform;
use crate::profile::{self, Config, Ssh, SshAuth};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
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
    /// pidfd `child`: siap dibaca setelah prosesnya keluar.
    exit: Arc<OwnedFd>,
    child: Child,
}

impl Terminal {
    /// Tunggu prosesnya keluar, paling lama sekitar `ms`.
    fn wait(&mut self, ms: u64) -> Option<ExitStatus> {
        for _ in 0..ms / 20 {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // SIGHUP dulu, seperti terminal lain: shell sempat menyimpan riwayat perintahnya.
        if let Ok(None) = self.child.try_wait() {
            unsafe { libc::kill(self.child.id() as libc::pid_t, libc::SIGHUP) };
            self.wait(1000);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Terminal yang terbuka, per nomor sesi. Menghapus entri mengakhiri prosesnya.
#[derive(Default)]
pub struct Terminals(Mutex<HashMap<u32, Terminal>>);

impl Terminals {
    fn pty(&self, session: u32) -> Option<Arc<File>> {
        self.0.lock().unwrap().get(&session).map(|t| t.pty.clone())
    }

    /// Jalankan `cmd` sebagai sesi baru; hasilnya nomor sesi untuk perintah `ssh_*` lain.
    fn open(&self, mut cmd: Command, cols: u16, rows: u16) -> Result<u32, String> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let program = cmd.get_program().to_string_lossy().into_owned();
        cmd.env("TERM", "xterm-256color").env("COLORTERM", "truecolor");
        let terminal = spawn_in_pty(cmd, cols, rows).map_err(|e| trf!("Gagal menjalankan {program}: {e}", "Failed to run {program}: {e}"))?;
        let session = NEXT.fetch_add(1, Ordering::Relaxed);
        self.0.lock().unwrap().insert(session, terminal);
        Ok(session)
    }

    /// Tunggu proses yang outputnya sudah habis; hasilnya kode keluar, None bila dihentikan paksa.
    fn wait(&self, session: u32) -> Option<i32> {
        let mut terminal = self.0.lock().unwrap().remove(&session)?;
        // Prosesnya tinggal keluar. Bila tetap tertahan, Drop yang menghentikannya.
        terminal.wait(2000)?.code()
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
    // berhenti (SIGHUP) bila aplikasi mati. Sinyal yang diabaikan aplikasi tidak diwariskan;
    // kalau SIGINT ikut diabaikan, Ctrl+C tidak berfungsi.
    unsafe {
        cmd.pre_exec(|| {
            for signal in 1..32 {
                libc::signal(signal, libc::SIG_DFL);
            }
            // WebKit membuka beberapa fd tanpa CLOEXEC; jangan ikut terbawa. Kernel lama yang
            // belum mendukungnya cukup melewati langkah ini.
            libc::syscall(libc::SYS_close_range, 3, libc::c_uint::MAX, libc::CLOSE_RANGE_CLOEXEC);
            cvt(libc::setsid())?;
            cvt(libc::ioctl(0, libc::TIOCSCTTY, 0))
        });
    }
    let mut child = cmd.spawn()?;
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, child.id() as libc::pid_t, 0) } as libc::c_int;
    if let Err(e) = cvt(fd) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    let exit = Arc::new(unsafe { OwnedFd::from_raw_fd(fd) });
    Ok(Terminal { pty: Arc::new(pty), exit, child })
}

/// Tunggu salah satu fd siap. Hasilnya false bila waktunya habis.
fn poll(fds: &mut [libc::pollfd], timeout_ms: libc::c_int) -> std::io::Result<bool> {
    loop {
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        match cvt(n) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            r => return r.map(|()| n > 0),
        }
    }
}

/// Tunggu output berikutnya; kosong = sesi berakhir.
///
/// PTY saja tidak cukup untuk tahu sesinya berakhir: proses latar yang dijalankan dari shell
/// masih memegangnya setelah shell keluar.
fn read_output(mut pty: &File, exit: &OwnedFd) -> std::io::Result<Vec<u8>> {
    let watch = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let mut fds = [watch(pty.as_raw_fd()), watch(exit.as_raw_fd())];
    poll(&mut fds, -1)?;
    // Sudah keluar, tetapi output terakhirnya bisa baru sampai sesaat kemudian.
    if fds[0].revents == 0 && !poll(&mut fds[..1], 100)? {
        return Ok(Vec::new());
    }
    let mut buf = vec![0; 64 * 1024];
    let n = loop {
        match pty.read(&mut buf) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            // Linux memberi EIO setelah semua proses menutup PTY.
            r => break r.unwrap_or(0),
        }
    };
    buf.truncate(n);
    Ok(buf)
}

/// Transfer file dengan scp.
#[derive(Deserialize)]
pub struct Transfer {
    upload: bool,
    /// Upload: yang dikirim. Download: satu folder tujuan.
    local: Vec<String>,
    /// Upload: folder tujuan (kosong = home). Download: yang diambil.
    remote: String,
}

/// Jalankan ssh, atau scp bila ada `transfer`, untuk profil ini; hasilnya nomor sesi untuk
/// perintah `ssh_*` lain.
#[tauri::command(async)]
pub fn ssh_open(
    terminals: State<'_, Terminals>,
    id: String,
    cols: u16,
    rows: u16,
    transfer: Option<Transfer>,
) -> Result<u32, String> {
    let p = profile::find(&id)?;
    p.validate()?;
    let s = ssh_config(&p.config)?;
    // Pesan read_key lebih jelas daripada pesan ssh. Kosong = key bawaan atau ssh-agent.
    if s.auth == SshAuth::Key && !s.key_path.is_empty() {
        read_key(&s.key_path)?;
    }
    // Tanpa rahasia tersimpan, ssh bertanya langsung di terminal.
    let askpass = profile::get_secret(&id).is_some();
    let (program, args) = match &transfer {
        Some(t) => ("scp", scp_args(s, askpass, t)?),
        None => ("ssh", ssh_args(s, askpass)),
    };
    let mut cmd = Command::new(program);
    cmd.args(args);
    if askpass {
        cmd.env("SSH_ASKPASS", platform::self_exe()?).env("SSH_ASKPASS_REQUIRE", "force").env(ASKPASS_ENV, &id);
    }
    terminals.open(cmd, cols, rows)
}

/// Shell user di komputer ini, mulai dari folder home.
#[tauri::command(async)]
pub fn shell_open(terminals: State<'_, Terminals>, cols: u16, rows: u16) -> Result<u32, String> {
    let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = Command::new(shell);
    if let Some(home) = dirs::home_dir() {
        cmd.current_dir(home);
    }
    terminals.open(cmd, cols, rows)
}

/// Tunggu output berikutnya; kosong = sesi berakhir, lanjutkan dengan `ssh_wait`.
///
/// UI meminta potongan berikutnya setelah yang sebelumnya tampil. Jadi output besar
/// ditahan PTY, bukan menumpuk di webview.
#[tauri::command]
pub async fn ssh_read(terminals: State<'_, Terminals>, session: u32) -> Result<Response, String> {
    let fds = terminals.0.lock().unwrap().get(&session).map(|t| (t.pty.clone(), t.exit.clone()));
    let Some((pty, exit)) = fds else { return Ok(Response::new(Vec::new())) };
    spawn_blocking(move || read_output(&pty, &exit))
        .await
        .map_err(|e| e.to_string())?
        .map(Response::new)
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

/// Opsi yang sama untuk ssh dan scp. `-F none`: hanya isi profil yang dipakai, jadi rahasia profil tidak bisa
/// terkirim ke jump host dari ~/.ssh/config.
fn ssh_options(s: &Ssh, askpass: bool) -> Vec<String> {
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
    args
}

fn ssh_args(s: &Ssh, askpass: bool) -> Vec<String> {
    let mut args = ssh_options(s, askpass);
    args.extend(["-p".to_string(), s.port.to_string(), "--".to_string(), format!("{}@{}", s.user, s.host)]);
    args
}

fn scp_args(s: &Ssh, askpass: bool, t: &Transfer) -> Result<Vec<String>, String> {
    // Path absolut: tanpa itu, scp menganggap "a:b" sebagai server.
    if t.local.is_empty() || !t.local.iter().all(|p| Path::new(p).is_absolute()) {
        return Err(tr("Pilih file atau folder di komputer ini", "Choose a file or folder on this computer").into());
    }
    if t.remote.chars().any(char::is_control) {
        return Err(tr("Path di server tidak boleh berisi karakter kontrol", "The server path must not contain control characters").into());
    }
    let mut remote = format!("{}@{}:{}", s.user, s.host, t.remote);
    let mut args = ssh_options(s, askpass);
    // -r juga bisa untuk file biasa, jadi UI tidak perlu tahu jenisnya.
    args.extend(["-r".to_string(), "-P".to_string(), s.port.to_string(), "--".to_string()]);
    if t.upload {
        // Dengan "/", salah ketik nama folder jadi gagal, bukan membuat file bernama itu.
        if !t.remote.is_empty() && !t.remote.ends_with('/') {
            remote.push('/');
        }
        args.extend(t.local.iter().cloned());
        args.push(remote);
    } else {
        if t.remote.is_empty() {
            return Err(tr("Isi file atau folder di server", "Enter a file or folder on the server").into());
        }
        if t.local.len() != 1 || !Path::new(&t.local[0]).is_dir() {
            return Err(tr("Folder tujuan tidak ditemukan", "Destination folder not found").into());
        }
        args.extend([remote, t.local[0].clone()]);
    }
    Ok(args)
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
    fn scp_args_order_and_checks() {
        let s = ssh(SshAuth::Key, "/k");
        let args = |upload, local: &[&str], remote: &str| {
            let local = local.iter().map(|p| p.to_string()).collect();
            scp_args(&s, false, &Transfer { upload, local, remote: remote.into() })
        };
        let up = args(true, &["/a:b", "/-c"], "/var/my www").unwrap();
        assert!(up.ends_with(&["-r", "-P", "2222", "--", "/a:b", "/-c", "budi@srv.x:/var/my www/"].map(String::from)));
        assert!(up.windows(2).any(|w| w[0] == "-i" && w[1] == "/k"));
        assert!(args(true, &["/a"], "").unwrap().ends_with(&["budi@srv.x:".into()]));
        assert!(args(false, &["/"], "log/*.gz").unwrap().ends_with(&["--".into(), "budi@srv.x:log/*.gz".into(), "/".into()]));
        assert!(args(true, &[], "x").is_err());
        assert!(args(true, &["/a", "evil:x"], "x").is_err());
        assert!(args(true, &["/a"], "x\ny").is_err());
        assert!(args(false, &["/"], "").is_err());
        assert!(args(false, &["/tidak/ada"], "x").is_err());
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

    /// Sesi berakhir saat shell keluar, walau proses latarnya masih memegang PTY. Output
    /// terakhirnya tetap terbaca.
    #[test]
    fn session_ends_with_background_job() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "trap '' HUP; sleep 5 & echo selesai"]);
        let t = spawn_in_pty(cmd, 80, 24).unwrap();
        let start = std::time::Instant::now();
        let mut out = Vec::new();
        loop {
            let data = read_output(&t.pty, &t.exit).unwrap();
            if data.is_empty() {
                break;
            }
            out.extend(data);
        }
        assert!(String::from_utf8_lossy(&out).contains("selesai"));
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    /// Menutup terminal mengirim SIGHUP, dan tetap menghentikan proses yang mengabaikannya.
    #[test]
    fn close_hangs_up_then_kills() {
        let run = |script: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            let t = spawn_in_pty(cmd, 80, 24).unwrap();
            read_output(&t.pty, &t.exit).unwrap(); // "siap": trap sudah terpasang
            t
        };
        let file = std::env::temp_dir().join(format!("vanta-hup-{}", std::process::id()));
        drop(run(&format!("trap 'echo hup > {}; exit' HUP; echo siap; while :; do sleep 0.05; done", file.display())));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hup\n");
        std::fs::remove_file(&file).unwrap();
        drop(run("trap '' HUP; echo siap; while :; do sleep 0.05; done")); // tidak boleh macet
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
