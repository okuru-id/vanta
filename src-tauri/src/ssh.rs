//! Terminal dalam aplikasi (ssh, scp, atau shell lokal di PTY), dan pembacaan private key.
//!
//! Password/passphrase tidak pernah masuk argumen, env, atau file: ssh memanggil vanta
//! sebagai SSH_ASKPASS, lalu proses askpass itu memintanya dari aplikasi lewat socket lokal
//! (lihat `askpass_env`), karena hanya aplikasi yang memegang kunci master password.

use crate::i18n::tr;
use crate::os_password;
use crate::platform;
use crate::profile::{self, Config, Ssh, SshAuth};
use crate::pty::{Reader, Terminal, Writer};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;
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
const UBUNTU_UPGRADE: &str = r#"/bin/sh -c '
. /etc/os-release || exit 1
if [ "$ID" != ubuntu ]; then
    printf "%s\n" "Ubuntu is required." >&2
    exit 1
fi
printf "%s\n" "$PRETTY_NAME"
sudo -- /usr/bin/apt-get -o APT::Update::Error-Mode=any update &&
    sudo -- /usr/bin/apt-get --assume-yes --no-remove --with-new-pkgs \
        -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold upgrade || exit 1
if [ -f /run/reboot-required ]; then
    printf "%s\n" "Reboot required."
    exit 42
fi
'"#;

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
    pub(crate) fn needs_ui(&self) -> bool {
        self.0.try_lock().map_or(true, |state| !state.is_empty())
    }

    fn reader(&self, session: u32) -> Option<Reader> {
        self.0.lock().unwrap().get(&session).map(Terminal::reader)
    }

    fn writer(&self, session: u32) -> Option<Writer> {
        self.0.lock().unwrap().get(&session).map(Terminal::writer)
    }

    /// Jalankan `cmd` sebagai sesi baru; hasilnya nomor sesi untuk perintah `ssh_*` lain.
    pub(crate) fn open(&self, mut cmd: Command, cols: u16, rows: u16) -> Result<u32, String> {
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
    app: tauri::AppHandle,
    terminals: State<'_, Terminals>,
    id: String,
    cols: u16,
    rows: u16,
    transfer: Option<Transfer>,
    ubuntu_upgrade: Option<bool>,
) -> Result<u32, String> {
    let p = profile::find(&id)?;
    p.validate()?;
    let s = ssh_config(&p.config)?;
    // Pesan read_key lebih jelas daripada pesan ssh. Kosong = key bawaan atau ssh-agent.
    if s.auth == SshAuth::Key && !s.key_path.is_empty() {
        read_key(&s.key_path)?;
    }
    crate::session::ensure_connected(&app, &s.vpn_id)?;
    // Tanpa rahasia tersimpan, ssh bertanya langsung di terminal.
    let askpass = profile::get_secret(&id).is_some();
    let upgrade = ubuntu_upgrade.unwrap_or(false);
    if upgrade && transfer.is_some() {
        return Err("Pembaruan Ubuntu tidak dapat dijalankan di tab transfer.".into());
    }
    let (program, args) = match &transfer {
        Some(t) => ("scp", scp_args(s, askpass, t)?),
        None if upgrade => {
            let mut args = vec!["-tt".into(), "-o".into(), "StrictHostKeyChecking=yes".into()];
            args.extend(ssh_args(s, askpass));
            args.push(UBUNTU_UPGRADE.into());
            ("ssh", args)
        }
        None => ("ssh", ssh_args(s, askpass)),
    };
    let mut cmd = Command::new(program);
    cmd.args(args);
    if askpass {
        askpass_env(&mut cmd, &id)?;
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

#[tauri::command(async)]
pub fn shell_ssh_target(terminals: State<'_, Terminals>, session: u32) -> Option<String> {
    let pid = terminals.0.lock().unwrap().get(&session)?.pid()?;
    #[cfg(target_os = "linux")]
    { crate::terminal_ssh::target(pid) }
    #[cfg(not(target_os = "linux"))]
    { let _ = pid; None }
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

fn window_needs_os_prompt(window: &tauri::WebviewWindow) -> bool {
    !window.is_visible().unwrap_or(false)
        || window.is_minimized().unwrap_or(false)
        || !window.is_focused().unwrap_or(false)
}

/// Bring the main window back only when a prompt would otherwise be hidden.
#[tauri::command]
pub fn terminal_prompt_attention(window: tauri::WebviewWindow) -> Result<(), String> {
    if window_needs_os_prompt(&window) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum OsPasswordPromptResult {
    UseApp,
    Submitted,
    Cancelled,
    Unavailable,
}

fn password_writer(terminals: &Terminals, session: u32) -> Result<Writer, String> {
    let sessions = terminals.0.lock().unwrap();
    let terminal = sessions.get(&session).ok_or_else(|| tr("Sesi terminal berakhir.", "Terminal session ended."))?;
    #[cfg(unix)]
    if terminal.echoes_input().map_err(|e| e.to_string())? {
        return Err(tr("Terminal sedang menampilkan input. Periksa prompt di terminal.", "Terminal input is visible. Check the prompt in the terminal.").into());
    }
    Ok(terminal.writer())
}

fn write_password(terminals: &Terminals, session: u32, mut password: String) -> Result<(), String> {
    let res = (|| {
        if password.chars().any(char::is_control) {
            return Err(tr("Password mengandung karakter kontrol.", "The password contains a control character.").into());
        }
        let writer = password_writer(terminals, session)?;
        password.push('\r');
        writer.write(password.as_bytes()).map_err(|e| e.to_string())
    })();
    password.zeroize();
    res
}

/// Saat jendela Vanta diminimalkan/di tray/tidak fokus, tampilkan dialog password native OS
/// dan kirim jawabannya langsung ke PTY tanpa melewati WebView.
#[tauri::command]
pub async fn terminal_prompt_os_password(
    window: tauri::WebviewWindow,
    terminals: State<'_, Terminals>,
    active_prompt: State<'_, os_password::ActivePrompt>,
    session: u32,
    terminal: String,
    prompt: String,
) -> Result<OsPasswordPromptResult, String> {
    if !window_needs_os_prompt(&window) {
        return Ok(OsPasswordPromptResult::UseApp);
    }
    let _ = password_writer(&terminals, session)?;

    let request = os_password::PromptRequest {
        title: format!("{} — {}", platform::app_name(), tr("Password terminal", "Terminal password")),
        description: format!("{terminal}\n{prompt}"),
        prompt: tr("Password:", "Password:").into(),
        ok_label: tr("Kirim", "Send").into(),
        cancel_label: tr("Batal", "Cancel").into(),
    };
    let active = active_prompt.inner().clone();
    let outcome = spawn_blocking(move || os_password::prompt(&request, session, active))
        .await
        .map_err(|e| e.to_string())?;

    match outcome {
        os_password::PromptOutcome::Submitted(mut password) => {
            write_password(&terminals, session, std::mem::take(&mut *password))?;
            Ok(OsPasswordPromptResult::Submitted)
        }
        os_password::PromptOutcome::Cancelled => Ok(OsPasswordPromptResult::Cancelled),
        os_password::PromptOutcome::Unavailable => {
            let _ = terminal_prompt_attention(window);
            Ok(OsPasswordPromptResult::Unavailable)
        }
    }
}

#[tauri::command]
pub fn terminal_cancel_os_password(active_prompt: State<'_, os_password::ActivePrompt>, session: Option<u32>) {
    active_prompt.cancel(session);
}

#[tauri::command(async)]
pub fn terminal_write_password(terminals: State<'_, Terminals>, session: u32, password: String) -> Result<(), String> {
    write_password(&terminals, session, password)
}

/// Profil SSH ini memakai password yang tersimpan, jadi prompt sudo bisa diisi otomatis.
#[tauri::command(async)]
pub fn ssh_has_password(id: String) -> bool {
    profile::find(&id).is_ok_and(|p| ssh_config(&p.config).is_ok_and(|s| s.auth == SshAuth::Password)) && profile::get_secret(&id).is_some()
}

/// Isi prompt sudo di sesi SSH dengan password profil, setelah master password dicek.
/// Password tidak pernah dikirim ke UI.
#[tauri::command(async)]
pub fn ssh_sudo_password(terminals: State<'_, Terminals>, session: u32, id: String, master: String) -> Result<(), String> {
    crate::db::master_verify(&master)?;
    let p = profile::find(&id)?;
    if ssh_config(&p.config)?.auth != SshAuth::Password {
        return Err(tr("Profil ini tidak memakai password", "This profile does not use a password").into());
    }
    let secret = profile::get_secret(&id).ok_or_else(|| tr("Password belum disimpan di profil ini", "No password is saved in this profile"))?;
    write_password(&terminals, session, secret)
}

/// `user@host's password:` dari OpenSSH → (user, host).
fn ssh_prompt_target(prompt: &str) -> Option<(&str, &str)> {
    let rest = prompt.trim().strip_suffix(':')?.trim_end().strip_suffix("password")?.trim_end();
    let rest = rest.strip_suffix("'s").or_else(|| rest.strip_suffix("’s"))?;
    let (user, host) = rest.rsplit_once('@')?;
    (!user.is_empty() && !host.is_empty() && !rest.contains(char::is_whitespace)).then_some((user, host))
}

/// Profil SSH ber-password tersimpan yang cocok dengan prompt ssh di shell lokal.
///
/// Prompt harus berasal dari proses `ssh` di job depan PTY yang menuju host yang sama: teks
/// prompt saja bisa dipalsukan server lain (mis. dicetak dari dalam sesi SSH), dan password
/// tersimpan tidak boleh terkirim ke host yang bukan pemiliknya.
fn shell_ssh_profile(terminals: &Terminals, session: u32, prompt: &str) -> Option<String> {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (terminals, session, prompt);
        None
    }
    #[cfg(target_os = "linux")]
    {
    let (user, host) = ssh_prompt_target(prompt)?;
    let pid = terminals.0.lock().unwrap().get(&session)?.pid()?;
    let endpoint = crate::terminal_ssh::endpoint(pid)?;
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    if !same(&endpoint.host, host) && !endpoint.alias.as_deref().is_some_and(|a| same(a, host)) {
        return None;
    }
    let candidates: Vec<(String, u16)> = profile::list_profiles()
        .into_iter()
        .filter_map(|p| match &p.config {
            Config::Ssh(s) if s.auth == SshAuth::Password && same(&s.host, host) && s.user == user => Some((p.id, s.port)),
            _ => None,
        })
        .filter(|(id, port)| endpoint.port.is_none_or(|want| want == *port) && profile::get_secret(id).is_some())
        .collect();
    // Tanpa -p, port bisa datang dari ~/.ssh/config: utamakan 22, dan jangan menebak bila ambigu.
    match candidates.as_slice() {
        [(id, _)] => Some(id.clone()),
        _ => candidates.iter().find(|(_, port)| *port == 22).map(|(id, _)| id.clone()),
    }
    }
}

/// Prompt password cocok dengan profil SSH ini: bila berbentuk `user@host's password:`,
/// user dan host harus sama agar password profil tidak terkirim ke server lain.
fn prompt_matches_ssh(s: &Ssh, prompt: &str) -> bool {
    s.auth == SshAuth::Password
        && match ssh_prompt_target(prompt) {
            Some((user, host)) => s.host.eq_ignore_ascii_case(host) && s.user == user,
            None => true,
        }
}

fn profile_saved_ssh_password(id: &str, prompt: &str) -> bool {
    profile::find(id).is_ok_and(|p| ssh_config(&p.config).is_ok_and(|s| prompt_matches_ssh(s, prompt)))
        && profile::get_secret(id).is_some()
}

/// Prompt password ini bisa diisi dengan password profil SSH tersimpan (wajib master password aktif).
#[tauri::command(async)]
pub fn terminal_saved_ssh_password(
    terminals: State<'_, Terminals>,
    session: u32,
    prompt: String,
    id: Option<String>,
) -> bool {
    if !crate::db::master_enabled() {
        return false;
    }
    match id.filter(|id| !id.is_empty()) {
        Some(id) => profile_saved_ssh_password(&id, &prompt),
        None => shell_ssh_profile(&terminals, session, &prompt).is_some(),
    }
}

/// Isi prompt password ssh di shell lokal dengan password profil yang cocok, setelah master
/// password dicek. Password tidak pernah dikirim ke UI.
#[tauri::command(async)]
pub fn terminal_ssh_password(terminals: State<'_, Terminals>, session: u32, prompt: String, master: String) -> Result<(), String> {
    crate::db::master_verify(&master)?;
    let id = shell_ssh_profile(&terminals, session, &prompt)
        .ok_or_else(|| tr("Tidak ada profil SSH tersimpan untuk host ini", "No saved SSH profile for this host"))?;
    let secret = profile::get_secret(&id).ok_or_else(|| tr("Password belum disimpan di profil ini", "No password is saved in this profile"))?;
    write_password(&terminals, session, secret)
}

#[tauri::command]
pub fn ssh_resize(terminals: State<'_, Terminals>, session: u32, cols: u16, rows: u16) -> Result<(), String> {
    let all = terminals.0.lock().unwrap();
    all.get(&session).map_or(Ok(()), |t| t.resize(cols, rows)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn ssh_close(
    terminals: State<'_, Terminals>,
    active_prompt: State<'_, os_password::ActivePrompt>,
    session: u32,
) {
    active_prompt.cancel(Some(session));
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
/// Berisi "port:token" perantara askpass di aplikasi.
const BROKER_ENV: &str = "VANTA_ASKPASS_BROKER";

/// Perantara askpass: socket 127.0.0.1 di aplikasi yang menjawab rahasia profil untuk token
/// yang dibuat saat ssh dijalankan. Token acak 256-bit hanya ada di env proses ssh itu (yang
/// hanya bisa dibaca user yang sama), jadi user lain di komputer ini tidak bisa memakainya.
enum AskpassTarget {
    Profile(String),
    Inline { auth: SshAuth, secret: String },
}

impl Drop for AskpassTarget {
    fn drop(&mut self) {
        if let AskpassTarget::Inline { secret, .. } = self {
            secret.zeroize();
        }
    }
}

struct AskpassTokenGuard(Option<String>);

impl Drop for AskpassTokenGuard {
    fn drop(&mut self) {
        if let Some(token) = self.0.take() {
            if let Some(b) = broker() {
                b.tokens.lock().unwrap().remove(&token);
            }
        }
    }
}

struct Broker {
    port: u16,
    tokens: Mutex<HashMap<String, AskpassTarget>>,
}

fn broker() -> Option<&'static Broker> {
    static BROKER: std::sync::OnceLock<Option<Broker>> = std::sync::OnceLock::new();
    BROKER
        .get_or_init(|| {
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
            let port = listener.local_addr().ok()?.port();
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    std::thread::spawn(move || serve_askpass(stream));
                }
            });
            Some(Broker { port, tokens: Mutex::new(HashMap::new()) })
        })
        .as_ref()
}

fn serve_askpass(mut stream: std::net::TcpStream) {
    use std::io::{BufRead, BufReader, Read};
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let Ok(clone) = stream.try_clone() else { return };
    let mut lines = BufReader::new(clone.take(8192)).lines();
    let (Some(Ok(token)), Some(Ok(prompt))) = (lines.next(), lines.next()) else { return };
    let Some(b) = broker() else { return };
    let secret = {
        let tokens = b.tokens.lock().unwrap();
        tokens.get(&token).and_then(|target| askpass_answer_target(target, &prompt))
    };
    if let Some(mut secret) = secret {
        let _ = writeln!(stream, "{secret}");
        secret.zeroize();
    }
}

/// Env agar ssh/scp memakai vanta sebagai askpass untuk profil `id`.
fn askpass_env(cmd: &mut Command, id: &str) -> Result<(), String> {
    cmd.env("SSH_ASKPASS", platform::self_exe()?).env("SSH_ASKPASS_REQUIRE", "force").env(ASKPASS_ENV, id);
    if let Some(b) = broker() {
        // Token berlaku selama aplikasi berjalan: ssh bisa bertanya lagi kapan saja.
        let token = crate::db::random_token();
        b.tokens.lock().unwrap().insert(token.clone(), AskpassTarget::Profile(id.into()));
        cmd.env(BROKER_ENV, format!("{}:{token}", b.port));
    }
    Ok(())
}

/// Env askpass sementara untuk menguji koneksi dengan rahasia dari form (belum tentu disimpan).
fn askpass_env_inline(cmd: &mut Command, auth: SshAuth, secret: String) -> Result<AskpassTokenGuard, String> {
    let b = broker().ok_or_else(|| tr("Gagal menyiapkan perantara password SSH", "Failed to prepare SSH password broker"))?;
    let token = crate::db::random_token();
    b.tokens.lock().unwrap().insert(token.clone(), AskpassTarget::Inline { auth, secret });
    cmd.env("SSH_ASKPASS", platform::self_exe()?)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .env(ASKPASS_ENV, "__inline__")
        .env(BROKER_ENV, format!("{}:{token}", b.port));
    Ok(AskpassTokenGuard(Some(token)))
}

fn askpass_answer_target(target: &AskpassTarget, prompt: &str) -> Option<String> {
    match target {
        AskpassTarget::Profile(id) => askpass_answer(id, prompt),
        AskpassTarget::Inline { auth, secret } => {
            if *auth == SshAuth::Key && !prompt.contains("passphrase") {
                return None;
            }
            Some(secret.clone())
        }
    }
}

/// Rahasia untuk menjawab prompt ssh; None = jangan dijawab.
fn askpass_answer(id: &str, prompt: &str) -> Option<String> {
    let p = profile::find(id).ok()?;
    let s = ssh_config(&p.config).ok()?;
    // Mode key: rahasianya passphrase, jangan dipakai menjawab prompt lain (mis. PIN FIDO).
    if s.auth == SshAuth::Key && !prompt.contains("passphrase") {
        return None;
    }
    profile::get_secret(id)
}

pub fn run_askpass(id: &str) -> i32 {
    let prompt = std::env::args().nth(1).unwrap_or_default().replace(['\r', '\n'], " ");
    let answer = match std::env::var(BROKER_ENV).ok().and_then(|v| v.split_once(':').map(|(p, t)| (p.to_string(), t.to_string()))) {
        Some((port, token)) => ask_broker(&port, &token, &prompt),
        // Tanpa perantara (tidak bisa dibuat): baca langsung, hanya bisa bila data tidak terkunci.
        None => askpass_answer(id, &prompt),
    };
    match answer {
        Some(secret) => {
            println!("{secret}");
            0
        }
        None => 1,
    }
}

fn ask_broker(port: &str, token: &str, prompt: &str) -> Option<String> {
    use std::io::Read;
    let port: u16 = port.parse().ok()?;
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).ok()?;
    write!(stream, "{token}\n{prompt}\n").ok()?;
    let mut out = String::new();
    stream.read_to_string(&mut out).ok()?;
    let secret = out.strip_suffix('\n')?;
    Some(secret.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_prompt_parse() {
        assert_eq!(ssh_prompt_target("root@10.0.0.1's password:"), Some(("root", "10.0.0.1")));
        assert_eq!(ssh_prompt_target("a@b@host’s password: "), Some(("a@b", "host")));
        assert_eq!(ssh_prompt_target("[sudo] password for root:"), None);
        assert_eq!(ssh_prompt_target("Enter root@x's password:"), None);
    }

    #[test]
    fn ssh_prompt_profile_match() {
        let pw = ssh(SshAuth::Password, "");
        assert!(prompt_matches_ssh(&pw, "budi@srv.x's password:"));
        assert!(prompt_matches_ssh(&pw, "budi@SRV.X's password:"));
        assert!(prompt_matches_ssh(&pw, "[sudo] password for budi:"));
        assert!(prompt_matches_ssh(&pw, "Password:"));
        assert!(!prompt_matches_ssh(&pw, "root@srv.x's password:"));
        assert!(!prompt_matches_ssh(&pw, "budi@other.x's password:"));
        assert!(!prompt_matches_ssh(&ssh(SshAuth::Key, "/k"), "budi@srv.x's password:"));
    }

    fn ssh(auth: SshAuth, key_path: &str) -> Ssh {
        Ssh { host: "srv.x".into(), user: "budi".into(), port: 2222, auth, key_path: key_path.into(), vpn_id: String::new() }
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

    #[test]
    #[cfg(unix)]
    fn password_goes_only_to_the_requested_no_echo_pty() {
        let sessions = Terminals::default();
        let waiting = sh("stty -echo; printf 'Password: '; read -r answer; test \"$answer\" = fixture && printf ok", 80, 24);
        assert_eq!(waiting.reader().read().unwrap(), b"Password: ");
        let echoing = sh("read -r answer", 80, 24);
        sessions.0.lock().unwrap().extend([(1, waiting), (2, echoing)]);
        assert!(write_password(&sessions, 2, "fixture".into()).is_err());
        assert!(write_password(&sessions, 1, "bad\ninput".into()).is_err());
        write_password(&sessions, 1, "fixture".into()).unwrap();
        let finished = sessions.0.lock().unwrap().remove(&1).unwrap();
        assert_eq!(read_all(&finished), "ok");
        assert!(write_password(&sessions, 1, "fixture".into()).is_err());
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
    fn askpass_broker_needs_a_known_token() {
        let mut cmd = Command::new("ssh");
        askpass_env(&mut cmd, "tidak-ada").unwrap();
        let env: HashMap<_, _> = cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()))).collect();
        let (port, token) = env[BROKER_ENV].as_deref().unwrap().split_once(':').unwrap();
        assert_eq!(token.len(), 64);
        // Token benar tapi profilnya tidak ada, atau token salah: tidak ada jawaban.
        assert_eq!(ask_broker(port, token, "Password:"), None);
        assert_eq!(ask_broker(port, &"0".repeat(64), "Password:"), None);
    }

    #[test]
    fn test_ssh_test_args_uses_batch_mode_and_timeout() {
        let pw = ssh_test_args(&ssh(SshAuth::Password, ""), true);
        assert!(pw.contains(&"ConnectTimeout=10".into()));
        assert!(pw.contains(&"BatchMode=no".into()));
        assert!(pw.contains(&"NumberOfPasswordPrompts=1".into()));
        assert!(pw.ends_with(&["-T".into(), "-p".into(), "2222".into(), "--".into(), "budi@srv.x".into(), "exit 0".into()]));

        let key = ssh_test_args(&ssh(SshAuth::Key, "/my/key"), false);
        assert!(key.contains(&"BatchMode=yes".into()));
        assert!(key.windows(2).any(|w| w[0] == "-i" && w[1] == "/my/key"));
    }

    #[test]
    fn test_clean_ssh_error_strips_known_hosts_warning() {
        let raw = "Warning: Permanently added 'srv.x' (ED25519) to the list of known hosts.\r\nbudi@srv.x: Permission denied (password).\r\n";
        assert_eq!(clean_ssh_error(raw), "budi@srv.x: Permission denied (password).");
        assert!(!clean_ssh_error("   \n").is_empty());
    }

    #[test]
    fn test_askpass_inline_secret_serves_and_cleans_up() {
        let mut cmd = Command::new("ssh");
        let guard = askpass_env_inline(&mut cmd, SshAuth::Key, "rahasia-key".into()).unwrap();
        let env: HashMap<_, _> = cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()))).collect();
        let (port, token) = env[BROKER_ENV].as_deref().unwrap().split_once(':').unwrap();
        assert_eq!(ask_broker(port, token, "Enter passphrase for key '/k':"), Some("rahasia-key".into()));
        assert_eq!(ask_broker(port, token, "budi@srv.x's password:"), None);
        drop(guard);
        assert_eq!(ask_broker(port, token, "Enter passphrase for key '/k':"), None);
    }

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
pub fn scp_run(app: tauri::AppHandle, id: String, transfer: Transfer) -> Result<(), String> {
    let profile = profile::find(&id)?;
    profile.validate()?;
    let server = ssh_config(&profile.config)?;
    crate::session::ensure_connected(&app, &server.vpn_id)?;
    let saved = profile::get_secret(&id).is_some();
    let mut cmd = Command::new("scp");
    cmd.args(["-q", "-o", "ConnectTimeout=10", "-o", if saved { "BatchMode=no" } else { "BatchMode=yes" }])
        .args(scp_args(server, saved, &transfer)?)
        .stdin(std::process::Stdio::null());
    if saved {
        askpass_env(&mut cmd, &id)?;
    }
    let out = cmd.output().map_err(|e| trf!("Gagal menjalankan scp: {e}", "Failed to run scp: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if msg.is_empty() { tr("Transfer gagal", "Transfer failed").into() } else { msg })
}

fn ssh_test_args(s: &Ssh, has_secret: bool) -> Vec<String> {
    let mut args = ssh_options(s, has_secret);
    args.extend([
        "-o".into(),
        "ConnectTimeout=10".into(),
        "-o".into(),
        if has_secret { "BatchMode=no" } else { "BatchMode=yes" }.into(),
        "-T".into(),
        "-p".into(),
        s.port.to_string(),
        "--".into(),
        format!("{}@{}", s.user, s.host),
        "exit 0".into(),
    ]);
    args
}

fn clean_ssh_error(stderr: &str) -> String {
    let filtered = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("Warning: Permanently added "))
        .collect::<Vec<_>>()
        .join("\n");
    if !filtered.is_empty() {
        return filtered;
    }
    let raw = stderr.trim();
    if !raw.is_empty() {
        raw.to_string()
    } else {
        tr("Koneksi SSH gagal", "SSH connection failed").into()
    }
}

/// Uji koneksi SSH langsung dari form konfigurasi (baik profil baru maupun hasil edit).
#[tauri::command(async)]
pub fn ssh_test_connection(app: tauri::AppHandle, ssh: Ssh, mut secret: Option<String>) -> Result<(), String> {
    ssh.validate()?;
    if ssh.auth == SshAuth::Key && !ssh.key_path.is_empty() {
        read_key(&ssh.key_path)?;
    }
    crate::session::ensure_connected(&app, &ssh.vpn_id)?;
    let inline_secret = secret.take().filter(|s| !s.is_empty());
    let has_secret = inline_secret.is_some();
    let mut cmd = Command::new("ssh");
    cmd.args(ssh_test_args(&ssh, has_secret))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    let _guard = match inline_secret {
        Some(sec) => Some(askpass_env_inline(&mut cmd, ssh.auth, sec)?),
        None => None,
    };
    let mut child = cmd.spawn().map_err(|e| trf!("Gagal menjalankan ssh: {e}", "Failed to run ssh: {e}"))?;
    let stderr_handle = child.stderr.take().map(|mut err| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = String::new();
            let _ = err.read_to_string(&mut buf);
            buf
        })
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(tr("Koneksi SSH habis waktu", "SSH connection timed out").into());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(trf!("Gagal memeriksa proses ssh: {e}", "Failed to check ssh process: {e}"));
            }
        }
    };
    let stderr = stderr_handle.and_then(|h| h.join().ok()).unwrap_or_default();
    if status.success() {
        return Ok(());
    }
    Err(clean_ssh_error(&stderr))
}

pub(crate) fn profile_client(app: &tauri::AppHandle, id: &str, subsystem: bool) -> Result<Command, String> {
    profile_command(app, id, subsystem, &[])
}

pub(crate) fn profile_command(app: &tauri::AppHandle, id: &str, subsystem: bool, options: &[&str]) -> Result<Command, String> {
    let profile = profile::find(id)?;
    profile.validate()?;
    let server = ssh_config(&profile.config)?;
    crate::session::ensure_connected(app, &server.vpn_id)?;
    let saved = profile::get_secret(id).is_some();
    let mut cmd = Command::new("ssh");
    cmd.args(options);
    cmd.args(ssh_options(server, saved)).args(["-o", "ConnectTimeout=10", "-o",
        if saved { "BatchMode=no" } else { "BatchMode=yes" }]);
    if saved {
        askpass_env(&mut cmd, id)?;
    }
    let port = server.port.to_string();
    cmd.args(["-T", "-p", &port]);
    if subsystem { cmd.arg("-s"); }
    cmd.arg("--").arg(format!("{}@{}",server.user,server.host));
    Ok(cmd)
}
