//! Tailscale: koneksi bertipe `tailscale` dan perintah lewat CLI `tailscale`.
//! Perintah dijalankan sebagai user (di Linux butuh operator); bila ditolak, diulang
//! lewat pkexec. `up` di Linux menyertakan `--operator=<user>` agar berikutnya tanpa dialog.

use crate::{platform, profile, session};
use crate::i18n::tr;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

/// `up`/`login` sudah punya --timeout=180s sendiri; ini hanya jaring pengaman.
pub const LONG: Duration = Duration::from_secs(200);
/// Batas untuk `down`.
pub const SHORT: Duration = Duration::from_secs(20);
/// `switch` menunggu backend siap; macet selamanya bila server kontrol tak terjangkau.
const SWITCH: Duration = Duration::from_secs(5);
pub const TIMEOUT_ERR: &str = "timeout";
pub const DEFAULT_LOGIN_SERVER: &str = "https://controlplane.tailscale.com";

pub fn cli() -> Option<String> {
    platform::find_program(
        "tailscale",
        &["/usr/bin/tailscale", "/Applications/Tailscale.app/Contents/MacOS/Tailscale", r"C:\Program Files\Tailscale\tailscale.exe"],
    )
}

fn tailscale() -> Result<String, String> {
    cli().ok_or_else(|| tr("tailscale belum terpasang (lihat tailscale.com/download)", "tailscale is not installed (see tailscale.com/download)").into())
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct TsConfig {
    /// ID akun dari `tailscale switch --list`. Kosong = akun yang sedang aktif.
    pub account_id: String,
    /// Server untuk login akun baru. Ganti untuk Headscale.
    pub login_server: String,
    pub hostname: String,
    /// IP atau nama node exit. Kosong = tanpa exit node.
    pub exit_node: String,
    pub exit_node_allow_lan: bool,
    pub accept_routes: bool,
    pub accept_dns: bool,
}

impl Default for TsConfig {
    fn default() -> Self {
        Self {
            account_id: String::new(),
            login_server: DEFAULT_LOGIN_SERVER.into(),
            hostname: String::new(),
            exit_node: String::new(),
            exit_node_allow_lan: false,
            accept_routes: true,
            accept_dns: true,
        }
    }
}

fn valid_account(id: &str) -> bool {
    id.chars().all(|c| c.is_ascii_alphanumeric())
}

pub fn valid_url(s: &str) -> bool {
    (s.starts_with("https://") || s.starts_with("http://")) && !s.contains(char::is_whitespace)
}

impl TsConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.login_server.is_empty() && !valid_url(&self.login_server) {
            return Err(tr("Login server harus URL http(s) tanpa spasi", "Login server must be an http(s) URL without spaces").into());
        }
        if !valid_account(&self.account_id) {
            return Err(tr("ID akun tidak valid", "Invalid account ID").into());
        }
        let ok = |v: &str, extra: &str| v.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
        if !valid_hostname(&self.hostname) {
            return Err(tr("Hostname hanya huruf, angka, dan tanda minus", "Hostname may only contain letters, digits and hyphens").into());
        }
        if !ok(&self.exit_node, ".-:") || self.exit_node.starts_with('-') {
            return Err(tr("Exit node tidak valid", "Invalid exit node").into());
        }
        Ok(())
    }
}

fn legacy_path() -> std::path::PathBuf {
    profile::config_dir().join("tailscale.json")
}

/// Config versi 1 (`tailscale.json`), dipakai sekali saat migrasi ke profiles.json v2.
pub fn load_legacy() -> Option<TsConfig> {
    let mut c: TsConfig = serde_json::from_str(&std::fs::read_to_string(legacy_path()).ok()?).ok()?;
    if c.login_server.is_empty() {
        c.login_server = DEFAULT_LOGIN_SERVER.into();
    }
    Some(c)
}

pub fn remove_legacy() {
    let _ = std::fs::rename(legacy_path(), profile::config_dir().join("tailscale.v1.json"));
}

#[derive(Serialize)]
pub struct ExitNode {
    name: String,
    ip: String,
    online: bool,
}

#[derive(Serialize, Default)]
pub struct TsStatus {
    installed: bool,
    /// NeedsLogin, Stopped, Starting, Running, ...
    state: String,
    ips: Vec<String>,
    dns_name: String,
    current_exit: String,
    exit_nodes: Vec<ExitNode>,
    error: String,
}

impl TsStatus {
    /// tailscaled sedang tersambung ke tailnet?
    pub fn running(&self) -> bool {
        self.state == "Running"
    }
}

// Di luar thread utama: CLI bisa butuh beberapa detik bila tailscaled mati.
#[tauri::command(async)]
pub fn ts_status() -> TsStatus {
    let ts = match tailscale() {
        Ok(t) => t,
        Err(error) => return TsStatus { error, ..Default::default() },
    };
    let out = match platform::command(&ts).args(["status", "--json"]).output() {
        Ok(o) => o,
        Err(e) => return TsStatus { installed: true, error: e.to_string(), ..Default::default() },
    };
    let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return TsStatus { installed: true, error: err, ..Default::default() };
    };
    let str_of = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_string();
    let mut st = TsStatus {
        installed: true,
        state: str_of(&v, "BackendState"),
        ips: v["TailscaleIPs"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(String::from)).collect(),
        dns_name: str_of(&v["Self"], "DNSName").trim_end_matches('.').to_string(),
        ..Default::default()
    };
    if st.state != "Running" {
        let h: Vec<&str> = v["Health"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
        st.error = h.join("; ");
    }
    if let Some(peers) = v["Peer"].as_object() {
        for p in peers.values().filter(|p| p["ExitNodeOption"].as_bool() == Some(true)) {
            let ip = p["TailscaleIPs"][0].as_str().unwrap_or_default().to_string();
            let name = str_of(p, "HostName");
            if p["ExitNode"].as_bool() == Some(true) {
                st.current_exit = name.clone();
            }
            st.exit_nodes.push(ExitNode { name, ip, online: p["Online"].as_bool() == Some(true) });
        }
        st.exit_nodes.sort_by(|a, b| a.name.cmp(&b.name));
    }
    st
}

fn log(app: &AppHandle, line: &str) {
    session::log(app, "", "tailscale", line);
}

/// Nama perangkat: huruf, angka, dan tanda minus.
pub fn valid_hostname(h: &str) -> bool {
    !h.starts_with('-') && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Jalankan perintah CLI `kind`, alirkan output ke log, dan buka URL login di browser bila muncul.
pub fn run(app: &AppHandle, kind: &'static str, cmd: Command, limit: Duration) -> Result<String, String> {
    exec(app, kind, cmd, limit, true)
}

/// Isi `run`; `open_urls` = buka URL yang muncul di output (untuk login).
pub fn exec(
    app: &AppHandle,
    kind: &'static str,
    mut cmd: Command,
    limit: Duration,
    open_urls: bool,
) -> Result<String, String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| trf!("Gagal menjalankan {kind}: {e}", "Failed to run {kind}: {e}"))?;
    let all = Arc::new(Mutex::new(String::new()));
    let streams: [Box<dyn Read + Send>; 2] =
        [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
    let readers: Vec<_> = streams
        .into_iter()
        .map(|s| {
            let (app, all) = (app.clone(), all.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(s).lines().map_while(Result::ok) {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    session::log(&app, "", kind, line);
                    if let Some(url) = line.split_whitespace().find(|w| open_urls && w.starts_with("https://")) {
                        let _ = app.emit("auth-url", url);
                        platform::open_url(&app, url);
                    }
                    let mut a = all.lock().unwrap();
                    a.push_str(line);
                    a.push('\n');
                }
            })
        })
        .collect();
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(st);
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    for r in readers {
        let _ = r.join();
    }
    let out = all.lock().unwrap().clone();
    let Some(status) = status else {
        return Err(TIMEOUT_ERR.into());
    };
    if status.success() {
        Ok(out)
    } else {
        Err(out.trim().lines().last().map_or_else(|| trf!("{kind} gagal", "{kind} failed"), str::to_string))
    }
}

/// Perjelas pesan pkexec saat dialog admin dibatalkan atau passwordnya ditolak.
pub fn explain_auth(e: String) -> String {
    // Baris terakhir pkexec saat ditolak: "This incident has been reported."
    if ["dismissed", "Not authorized", "incident has been reported"].iter().any(|s| e.contains(s)) {
        tr("Autentikasi admin dibatalkan", "Admin authentication cancelled").to_string()
    } else {
        e
    }
}

fn denied(e: &str) -> bool {
    let e = e.to_lowercase();
    e.contains("access denied") || e.contains("checkprefs") || e.contains("permission denied") || e.contains("--operator")
}

/// Coba sebagai user. Bila ditolak (user belum operator), jadikan user operator sekali
/// lewat pkexec, lalu ulangi sebagai user; berikutnya tidak perlu dialog admin lagi.
fn run_ts(app: &AppHandle, args: &[String], limit: Duration) -> Result<(), String> {
    let ts = tailscale()?;
    let attempt = || {
        let mut cmd = platform::command(&ts);
        cmd.args(args);
        run(app, "tailscale", cmd, limit).map(|_| ())
    };
    match attempt() {
        Err(e) if cfg!(target_os = "linux") && denied(&e) => {
            let Ok(user) = std::env::var("USER") else { return Err(e) };
            log(app, tr(
                "Butuh izin admin sekali untuk menjadikan user ini operator Tailscale…",
                "Admin rights needed once to make this user a Tailscale operator…",
            ));
            let mut cmd = Command::new("pkexec");
            cmd.arg(&ts).args(["set", &format!("--operator={user}")]);
            run(app, "tailscale", cmd, SHORT).map_err(explain_auth)?;
            attempt()
        }
        r => r,
    }
}

/// Connect koneksi Tailscale `id`: pindah ke akunnya (bila diatur), lalu `tailscale up`.
/// Dipakai command UI dan menu tray.
pub fn up(app: &AppHandle, id: &str) -> Result<(), String> {
    let p = profile::find(id)?;
    let profile::Config::Tailscale(c) = &p.config else {
        return Err("Bukan koneksi Tailscale".into());
    };
    c.validate()?;
    if !c.account_id.is_empty() && !ts_accounts().iter().any(|a| a.selected && a.id == c.account_id) {
        switch(&app, c.account_id.clone())?;
    }
    // --reset: flag yang tidak disebut kembali ke default, jadi tidak ada error
    // "requires mentioning all non-default flags".
    let mut args: Vec<String> = vec!["up".into(), "--reset".into(), "--timeout=180s".into()];
    if cfg!(target_os = "linux") {
        if let Ok(user) = std::env::var("USER") {
            args.push(format!("--operator={user}"));
        }
    }
    // Pakai login server akun yang aktif; --reset tanpa ini akan mengembalikannya ke
    // server Tailscale resmi dan merusak akun Headscale.
    if let Some(url) = current_control_url() {
        args.push(format!("--login-server={url}"));
    }
    if !c.hostname.is_empty() {
        args.push(format!("--hostname={}", c.hostname));
    }
    if !c.exit_node.is_empty() {
        args.push(format!("--exit-node={}", c.exit_node));
        args.push(format!("--exit-node-allow-lan-access={}", c.exit_node_allow_lan));
    }
    args.push(format!("--accept-routes={}", c.accept_routes));
    args.push(format!("--accept-dns={}", c.accept_dns));

    // Auth key lewat file agar tidak terlihat di daftar proses.
    let key_file = profile::get_secret(&id).map(|key| {
        let path = std::env::temp_dir().join(format!("vanta-ts-{}", std::process::id()));
        let _ = platform::write_private(&path, &key);
        path
    });
    if let Some(p) = &key_file {
        args.push(format!("--auth-key=file:{}", p.display()));
    }
    let r = run_ts(app, &args, LONG).map_err(explain);
    if let Some(p) = key_file {
        let _ = std::fs::remove_file(p);
    }
    let _ = app.emit("ts-changed", ());
    r
}

#[tauri::command]
pub async fn ts_up(app: AppHandle, id: String) -> Result<(), String> {
    up(&app, &id)
}

/// Pesan health check tailscaled, mis. server kontrol tak terjangkau.
fn health() -> Option<String> {
    let out = platform::command(&cli()?).args(["status", "--json"]).output().ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let h: Vec<&str> = v["Health"].as_array()?.iter().filter_map(|x| x.as_str()).collect();
    (!h.is_empty()).then(|| h.join("; "))
}

fn explain(e: String) -> String {
    if e != TIMEOUT_ERR {
        return e;
    }
    trf!("Tailscale tidak merespons. {}", "Tailscale is not responding. {}", health().unwrap_or_default()).trim().to_string()
}

fn current_control_url() -> Option<String> {
    let out = platform::command(&cli()?).args(["debug", "prefs"]).output().ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    v["ControlURL"].as_str().filter(|s| !s.is_empty()).map(String::from)
}

#[derive(Serialize, Deserialize)]
pub struct Account {
    id: String,
    nickname: String,
    tailnet: String,
    account: String,
    selected: bool,
}

#[tauri::command(async)]
pub fn ts_accounts() -> Vec<Account> {
    let Some(ts) = cli() else { return Vec::new() };
    platform::command(&ts)
        .args(["switch", "--list", "--json"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_default()
}

/// ID akun yang sedang dipilih (untuk mencocokkan profil di menu tray).
pub fn selected_account() -> String {
    ts_accounts()
        .iter()
        .find(|a| a.selected)
        .map(|a| a.id.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn ts_switch(app: AppHandle, id: String) -> Result<(), String> {
    let r = switch(&app, id);
    let _ = app.emit("ts-changed", ());
    r
}

fn switch(app: &AppHandle, id: String) -> Result<(), String> {
    if id.is_empty() || !valid_account(&id) {
        return Err(tr("ID akun tidak valid", "Invalid account ID").into());
    }
    // Profil sudah berganti meski perintah masih menunggu server kontrol; jangan tahan UI.
    run_ts(app, &["switch".into(), id], SWITCH).map_err(|e| match e.as_str() {
        TIMEOUT_ERR => trf!("Akun sudah dipilih, tetapi belum bisa terhubung. {}", "Account selected, but it cannot connect yet. {}", health().unwrap_or_default()),
        _ => e,
    })
}

/// Login akun baru (akun lama tetap tersimpan dan bisa dipilih lagi).
#[tauri::command]
pub async fn ts_add_account(app: AppHandle, login_server: String) -> Result<(), String> {
    let server = login_server.trim();
    if !server.is_empty() && !valid_url(server) {
        return Err(tr("Login server harus URL http(s) tanpa spasi", "Login server must be an http(s) URL without spaces").into());
    }
    let mut args: Vec<String> = vec!["login".into(), "--timeout=180s".into()];
    if !server.is_empty() {
        args.push(format!("--login-server={server}"));
    }
    let r = run_ts(&app, &args, LONG).map_err(explain);
    let _ = app.emit("ts-changed", ());
    r
}

/// Disconnect Tailscale (command UI dan menu tray).
pub fn down(app: &AppHandle) -> Result<(), String> {
    let r = run_ts(app, &["down".into()], SHORT).map_err(explain);
    let _ = app.emit("ts-changed", ());
    r
}

#[tauri::command]
pub async fn ts_down(app: AppHandle) -> Result<(), String> {
    down(&app)
}
