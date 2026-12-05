//! Terminal dalam aplikasi (ssh, scp, atau shell lokal di PTY), dan pembacaan private key.
//!
//! Password/passphrase tidak pernah masuk argumen, env, atau file: ssh memanggil vanta
//! sebagai SSH_ASKPASS, lalu vanta membacanya dari tabel rahasia.

use crate::i18n::tr;
use crate::platform;
use crate::profile::{self, Config, Ssh, SshAuth};
use crate::pty::{Reader, Terminal, Writer};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use tauri::async_runtime::spawn_blocking;
use tauri::ipc::Response;
use tauri::State;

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

/// Host key server yang tepercaya ("tipe base64") untuk exit lewat SSH di Windows. Sama dengan
/// `StrictHostKeyChecking=accept-new`: server baru dicatat, server yang dikenal harus cocok.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn host_keys(host: &str, port: u16, known_hosts: &Path) -> Result<Vec<String>, String> {
    let host = host.to_ascii_lowercase();
    let run = |program: &str, args: &[&str]| {
        let path = platform::find_program(program, &[&format!(r"C:\Windows\System32\OpenSSH\{program}.exe")])
            .ok_or_else(|| trf!("{program} tidak ditemukan. Pasang fitur Windows OpenSSH Client", "{program} not found. Install the Windows OpenSSH Client feature"))?;
        platform::command(&path).args(args).output().map_err(|e| format!("{program}: {e}"))
    };
    // Baris known_hosts: "host tipe base64 [komentar]".
    let keys = |out: &[u8]| -> Vec<String> {
        let text = String::from_utf8_lossy(out);
        let key = |l: &str| l.split_whitespace().skip(1).take(2).collect::<Vec<_>>().join(" ");
        text.lines().map(key).filter(|k| crate::singbox::valid_host_keys(std::slice::from_ref(k))).collect()
    };

    let file = known_hosts.display().to_string();
    if known_hosts.exists() {
        let name = if port == 22 { host.clone() } else { format!("[{host}]:{port}") };
        let out = run("ssh-keygen", &["-F", &name, "-f", &file])?;
        // Gagal membaca bukan berarti servernya baru, jadi jangan lanjut menerima key apa pun.
        if !out.stderr.is_empty() || !matches!(out.status.code(), Some(0 | 1)) {
            return Err(trf!("Gagal membaca {file}: {}", "Failed to read {file}: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut entries = text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).peekable();
        if entries.peek().is_some() {
            let known = keys(&out.stdout);
            if known.is_empty() || entries.any(|l| l.starts_with('@')) {
                return Err(trf!("Entri {name} di {file} tidak didukung (@cert-authority, @revoked, atau tipe key lama)", "The entry for {name} in {file} is not supported (@cert-authority, @revoked or an old key type)"));
            }
            return Ok(known);
        }
    }

    let out = run("ssh-keyscan", &["-T", "10", "-p", &port.to_string(), &host])?;
    let found = keys(&out.stdout);
    if found.is_empty() {
        return Err(trf!("Server SSH {host}:{port} tidak bisa dihubungi", "Could not reach SSH server {host}:{port}"));
    }
    let save = || {
        std::fs::create_dir_all(known_hosts.parent().unwrap_or(Path::new(".")))?;
        let old = if known_hosts.exists() { std::fs::read(known_hosts)? } else { Vec::new() };
        // Baris terakhir tanpa newline akan menyatu dengan entri baru.
        let mut new = if old.last().is_some_and(|c| *c != b'\n') { vec![b'\n'] } else { Vec::new() };
        new.extend(out.stdout.split_inclusive(|c| *c == b'\n').filter(|l| !l.starts_with(b"#")).flatten());
        std::fs::OpenOptions::new().create(true).append(true).open(known_hosts)?.write_all(&new)
    };
    save().map_err(|e: std::io::Error| trf!("Gagal menulis {file}: {e}", "Failed to write {file}: {e}"))?;
    Ok(found)
}

/// Terminal yang terbuka, per nomor sesi. Menghapus entri mengakhiri prosesnya.
#[derive(Default)]
pub struct Terminals(Mutex<HashMap<u32, Terminal>>);

impl Terminals {
    fn reader(&self, session: u32) -> Option<Reader> {
        self.0.lock().unwrap().get(&session).map(Terminal::reader)
    }

    fn writer(&self, session: u32) -> Option<Writer> {
        self.0.lock().unwrap().get(&session).map(Terminal::writer)
    }

    /// Jalankan `cmd` sebagai sesi baru; hasilnya nomor sesi untuk perintah `ssh_*` lain.
    fn open(&self, mut cmd: Command, cols: u16, rows: u16) -> Result<u32, String> {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let program = cmd.get_program().to_string_lossy().into_owned();
        cmd.env("TERM", "xterm-256color").env("COLORTERM", "truecolor");
        let terminal = Terminal::spawn(cmd, cols, rows).map_err(|e| trf!("Gagal menjalankan {program}: {e}", "Failed to run {program}: {e}"))?;
        let session = NEXT.fetch_add(1, Ordering::Relaxed);
        self.0.lock().unwrap().insert(session, terminal);
        Ok(session)
    }

    /// Tunggu proses yang outputnya sudah habis; hasilnya kode keluar, None bila dihentikan paksa.
    fn wait(&self, session: u32) -> Option<i32> {
        let mut terminal = self.0.lock().unwrap().remove(&session)?;
        // Prosesnya tinggal keluar. Bila tetap tertahan, Drop yang menghentikannya.
        terminal.wait()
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

/// Transfer file dengan scp.
#[derive(Deserialize)]
pub struct Transfer {
    #[serde(default)]
    literal: bool,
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

/// Shell user di komputer ini, mulai dari `cwd` (mis. folder panel asal saat split), atau home.
#[tauri::command(async)]
pub fn shell_open(terminals: State<'_, Terminals>, cols: u16, rows: u16, cwd: Option<String>) -> Result<u32, String> {
    let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty() && cfg!(unix));
    let mut cmd = Command::new(shell.unwrap_or_else(|| if cfg!(windows) { "powershell.exe" } else { "/bin/sh" }.into()));
    if cfg!(target_os = "macos") {
        // Seperti Terminal.app: tanpa login shell, PATH dari ~/.zprofile (mis. Homebrew) tidak ada.
        cmd.arg("-l");
    }
    if let Some(dir) = cwd.map(std::path::PathBuf::from).filter(|d| d.is_dir()).or_else(dirs::home_dir) {
        cmd.current_dir(dir);
    }
    terminals.open(cmd, cols, rows)
}

/// Folder kerja shell lokal di sesi ini, supaya panel hasil split mulai di folder yang sama.
/// None bila tidak diketahui (sesi sudah selesai, atau Windows).
#[tauri::command(async)]
pub fn shell_cwd(terminals: State<'_, Terminals>, session: u32) -> Option<String> {
    let pid = terminals.0.lock().unwrap().get(&session)?.pid()?;
    process_cwd(pid)
}

#[cfg(target_os = "linux")]
fn process_cwd(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok().map(|p| p.to_string_lossy().into_owned())
}

#[cfg(target_os = "macos")]
fn process_cwd(pid: u32) -> Option<String> {
    let out = Command::new("lsof").args(["-a", "-p", &pid.to_string(), "-d", "cwd", "-Fn"]).output().ok()?;
    String::from_utf8(out.stdout).ok()?.lines().find_map(|l| l.strip_prefix('n')).map(str::to_owned)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn process_cwd(_pid: u32) -> Option<String> {
    None
}

/// Tunggu output berikutnya; kosong = sesi berakhir, lanjutkan dengan `ssh_wait`.
///
/// UI meminta potongan berikutnya setelah yang sebelumnya tampil. Jadi output besar
/// ditahan PTY, bukan menumpuk di webview.
#[tauri::command]
pub async fn ssh_read(terminals: State<'_, Terminals>, session: u32) -> Result<Response, String> {
    let Some(reader) = terminals.reader(session) else { return Ok(Response::new(Vec::new())) };
    spawn_blocking(move || reader.read())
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
    let Some(writer) = terminals.writer(session) else { return Ok(()) };
    // Bisa tertahan saat ssh belum membaca (mis. paste besar), jadi jangan di thread utama.
    spawn_blocking(move || writer.write(data.as_bytes()))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn ssh_resize(terminals: State<'_, Terminals>, session: u32, cols: u16, rows: u16) -> Result<(), String> {
    let all = terminals.0.lock().unwrap();
    all.get(&session).map_or(Ok(()), |t| t.resize(cols, rows)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn ssh_close(terminals: State<'_, Terminals>, session: u32) {
    terminals.close(session);
}

/// Tempel clipboard ke elemen yang sedang fokus. Lewat WebKit karena halaman tidak
/// diizinkan membaca clipboard. Di OS lain, teksnya dikembalikan untuk ditempel UI.
#[tauri::command]
#[cfg(target_os = "linux")]
pub fn paste(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    use webkit2gtk::WebViewExt;
    window.with_webview(|w| w.inner().execute_editing_command("Paste")).map_err(|e| e.to_string())?;
    Ok(None)
}

#[tauri::command]
#[cfg(not(target_os = "linux"))]
pub fn paste() -> Result<Option<String>, String> {
    arboard::Clipboard::new().and_then(|mut c| c.get_text()).map(Some).map_err(|e| e.to_string())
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
    let mut path = String::new();
    for c in t.remote.chars() {
        if t.literal && !t.upload && matches!(c, '*' | '?' | '[' | ']' | '\\') {
            path.push('\\');
        }
        path.push(c);
    }
    let mut remote = format!("{}@{}:{}", s.user, s.host, path);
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
    #[cfg(unix)] // path contohnya path Unix
    fn scp_args_order_and_checks() {
        let s = ssh(SshAuth::Key, "/k");
        let args = |upload, local: &[&str], remote: &str| {
            let local = local.iter().map(|p| p.to_string()).collect();
            scp_args(&s, false, &Transfer { upload, local, remote: remote.into(), literal:false })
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

    #[cfg(unix)]
    fn sh(script: &str, cols: u16, rows: u16) -> Terminal {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script]);
        Terminal::spawn(cmd, cols, rows).unwrap()
    }

    /// Semua output sampai sesinya berakhir.
    fn read_all(t: &Terminal) -> String {
        let reader = t.reader();
        let mut out = Vec::new();
        loop {
            let data = reader.read().unwrap();
            if data.is_empty() {
                return String::from_utf8_lossy(&out).into_owned();
            }
            out.extend(data);
        }
    }

    /// Terminal pengendali, ukuran, input, dan akhir sesi.
    #[test]
    #[cfg(unix)]
    fn pty_runs_command() {
        let t = sh("stty size </dev/tty; read x; echo \"dapat:$x\"", 101, 33);
        t.writer().write(b"halo\n").unwrap();
        let out = read_all(&t);
        assert!(out.contains("33 101") && out.contains("dapat:halo"), "{out}");
    }

    /// Output, kode keluar, dan akhir sesi di ConPTY.
    #[test]
    #[cfg(windows)]
    fn conpty_runs_command() {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/c", "echo halo& exit 3"]);
        let mut t = Terminal::spawn(cmd, 80, 24).unwrap();
        // ConPTY menanyakan posisi kursor dulu; di aplikasi, xterm.js yang menjawab.
        t.writer().write(b"\x1b[1;1R").unwrap();
        let out = read_all(&t);
        assert!(out.contains("halo"), "{out:?}");
        assert_eq!(t.wait(), Some(3));
    }

    /// Kode keluar tetap terbaca walau PTY lebih dulu tertutup daripada prosesnya.
    #[test]
    #[cfg(unix)]
    fn wait_returns_exit_code() {
        let terminals = Terminals::default();
        for (script, code) in [("exit 3", Some(3)), ("exec <&- >&- 2>&-; sleep 0.2; exit 255", Some(255)), ("kill -9 $$", None)] {
            let t = sh(script, 80, 24);
            read_all(&t);
            terminals.0.lock().unwrap().insert(1, t);
            assert_eq!(terminals.wait(1), code, "{script}");
            assert!(terminals.reader(1).is_none());
        }
    }

    /// Sesi berakhir saat shell keluar, walau proses latarnya masih memegang PTY. Output
    /// terakhirnya tetap terbaca.
    #[test]
    #[cfg(unix)]
    fn session_ends_with_background_job() {
        let start = std::time::Instant::now();
        let out = read_all(&sh("trap '' HUP; sleep 5 & echo selesai", 80, 24));
        assert!(out.contains("selesai"), "{out}");
        assert!(start.elapsed() < std::time::Duration::from_secs(3));
    }

    /// Menutup terminal mengirim SIGHUP, dan tetap menghentikan proses yang mengabaikannya.
    #[test]
    #[cfg(unix)]
    fn close_hangs_up_then_kills() {
        let run = |script: &str| {
            let t = sh(script, 80, 24);
            t.reader().read().unwrap(); // "siap": trap sudah terpasang
            t
        };
        let file = std::env::temp_dir().join(format!("vanta-hup-{}", std::process::id()));
        drop(run(&format!("trap 'echo hup > {}; exit' HUP; echo siap; while :; do sleep 0.05; done", file.display())));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hup\n");
        std::fs::remove_file(&file).unwrap();
        // Tidak boleh macet, dan prosesnya harus benar-benar berhenti.
        drop(run(&format!("trap '' HUP; echo siap; while :; do echo hidup > {}; sleep 0.05; done", file.display())));
        std::thread::sleep(std::time::Duration::from_millis(200));
        std::fs::remove_file(&file).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!file.exists());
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

    /// Server yang sudah dikenal tidak boleh dihubungi lagi untuk mengambil key barunya.
    #[test]
    #[cfg(unix)]
    fn host_keys_come_from_known_hosts() {
        let dir = std::env::temp_dir().join(format!("vanta-known-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("known_hosts");
        let key = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
        let write = |text: String| std::fs::write(&file, text).unwrap();
        // Port 1 tertutup: ssh-keyscan pasti gagal, jadi hasil Ok hanya bisa dari file.
        write(format!("[127.0.0.1]:1 {key} komentar\n127.0.0.1 ssh-rsa AAAA\n"));
        assert_eq!(host_keys("127.0.0.1", 1, &file).unwrap(), [key]);
        // Nama host yang di-hash (HashKnownHosts).
        assert!(Command::new("ssh-keygen").args(["-q", "-H", "-f"]).arg(&file).output().unwrap().status.success());
        assert_eq!(host_keys("127.0.0.1", 1, &file).unwrap(), [key]);
        write(format!("@revoked [127.0.0.1]:1 {key}\n"));
        assert!(host_keys("127.0.0.1", 1, &file).unwrap_err().contains("@revoked"));
        write("[127.0.0.1]:1 ssh-dss AAAA\n".into());
        assert!(host_keys("127.0.0.1", 1, &file).is_err());
        // Server baru yang tidak terjangkau: gagal dan tidak ada yang dicatat.
        write("lain ssh-ed25519 AAAA".into());
        assert!(host_keys("127.0.0.1", 1, &file).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "lain ssh-ed25519 AAAA");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// Noninteractive OpenSSH client for a saved server. Authentication uses the same saved secret as the terminal.
/// Upload/download scp tanpa terminal, untuk halaman File. Login sama seperti SFTP-nya:
/// rahasia tersimpan, key, atau ssh-agent; tidak pernah bertanya.
#[tauri::command(async)]
pub fn scp_run(id: String, transfer: Transfer) -> Result<(), String> {
    let profile = profile::find(&id)?;
    profile.validate()?;
    let server = ssh_config(&profile.config)?;
    let saved = profile::get_secret(&id).is_some();
    let mut cmd = Command::new("scp");
    cmd.args(["-q", "-o", "ConnectTimeout=10", "-o", if saved { "BatchMode=no" } else { "BatchMode=yes" }])
        .args(scp_args(server, saved, &transfer)?)
        .stdin(std::process::Stdio::null());
    if saved {
        cmd.env("SSH_ASKPASS", platform::self_exe()?).env("SSH_ASKPASS_REQUIRE", "force").env(ASKPASS_ENV, &id);
    }
    let out = cmd.output().map_err(|e| trf!("Gagal menjalankan scp: {e}", "Failed to run scp: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if msg.is_empty() { tr("Transfer gagal", "Transfer failed").into() } else { msg })
}

pub(crate) fn profile_client(id: &str, subsystem: bool) -> Result<Command, String> {
    let profile = profile::find(id)?;
    profile.validate()?;
    let server = ssh_config(&profile.config)?;
    let saved = profile::get_secret(id).is_some();
    let mut cmd = Command::new("ssh");
    cmd.args(ssh_options(server, saved)).args(["-o", "ConnectTimeout=10", "-o",
        if saved { "BatchMode=no" } else { "BatchMode=yes" }]);
    if saved {
        cmd.env("SSH_ASKPASS", platform::self_exe()?).env("SSH_ASKPASS_REQUIRE", "force").env(ASKPASS_ENV, id);
    }
    let port = server.port.to_string();
    cmd.args(["-T", "-p", &port]);
    if subsystem { cmd.arg("-s"); }
    cmd.arg("--").arg(format!("{}@{}",server.user,server.host));
    Ok(cmd)
}
