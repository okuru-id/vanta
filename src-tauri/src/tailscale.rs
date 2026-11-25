//! Tailscale: konfigurasi dan connect/disconnect lewat CLI `tailscale`.
//! Perintah dijalankan sebagai user (butuh operator); bila ditolak, diulang lewat
//! pkexec. `up` selalu menyertakan `--operator=<user>` agar berikutnya tanpa dialog.

use crate::profile;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const TAILSCALE: &str = "/usr/bin/tailscale";
const AUTHKEY_ENTRY: &str = "tailscale:authkey";
/// `up`/`login` sudah punya --timeout=180s sendiri; ini hanya jaring pengaman.
const LONG: Duration = Duration::from_secs(200);
/// Batas untuk `down`.
const SHORT: Duration = Duration::from_secs(20);
/// `switch` menunggu backend siap; macet selamanya bila server kontrol tak terjangkau.
const SWITCH: Duration = Duration::from_secs(5);
const TIMEOUT_ERR: &str = "timeout";

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct TsConfig {
    /// Kosong = server Tailscale resmi. Isi untuk Headscale.
    pub login_server: String,
    pub hostname: String,
    /// IP atau nama node exit. Kosong = tanpa exit node.
    pub exit_node: String,
    pub exit_node_allow_lan: bool,
    pub accept_routes: bool,
    pub accept_dns: bool,
}

impl TsConfig {
    fn validate(&self) -> Result<(), String> {
        let s = &self.login_server;
        if !s.is_empty() && (!(s.starts_with("https://") || s.starts_with("http://")) || s.contains(char::is_whitespace)) {
            return Err("Login server harus URL http(s) tanpa spasi".into());
        }
        let ok = |v: &str, extra: &str| v.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
        if !ok(&self.hostname, "-") || self.hostname.starts_with('-') {
            return Err("Hostname hanya huruf, angka, dan tanda minus".into());
        }
        if !ok(&self.exit_node, ".-:") || self.exit_node.starts_with('-') {
            return Err("Exit node tidak valid".into());
        }
        Ok(())
    }
}

fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("openfortie").join("tailscale.json")
}

const DEFAULT_LOGIN_SERVER: &str = "https://controlplane.tailscale.com";

fn load() -> TsConfig {
    let mut c = std::fs::read_to_string(config_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(TsConfig {
        accept_dns: true,
        ..Default::default()
    });
    if c.login_server.is_empty() {
        c.login_server = DEFAULT_LOGIN_SERVER.into();
    }
    c
}

#[derive(Serialize)]
pub struct TsConfigView {
    config: TsConfig,
    auth_key: Option<String>,
}

#[tauri::command]
pub fn ts_get_config() -> TsConfigView {
    TsConfigView { config: load(), auth_key: profile::get_password(AUTHKEY_ENTRY) }
}

#[tauri::command]
pub fn ts_save_config(mut config: TsConfig, auth_key: Option<String>) -> Result<(), String> {
    for f in [&mut config.login_server, &mut config.hostname, &mut config.exit_node] {
        *f = f.trim().to_string();
    }
    config.validate()?;
    let path = config_path();
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&path, serde_json::to_string_pretty(&config).unwrap()).map_err(|e| e.to_string())?;
    let key = auth_key.unwrap_or_default();
    if key.trim().is_empty() {
        if let Ok(e) = keyring::Entry::new("openfortie", AUTHKEY_ENTRY) {
            let _ = e.delete_credential();
        }
        Ok(())
    } else {
        profile::set_password(AUTHKEY_ENTRY, key.trim())
    }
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

#[tauri::command]
pub fn ts_status() -> TsStatus {
    if !std::path::Path::new(TAILSCALE).exists() {
        return TsStatus { error: "tailscale belum terpasang (lihat tailscale.com/download)".into(), ..Default::default() };
    }
    let out = match Command::new(TAILSCALE).args(["status", "--json"]).output() {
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
    let _ = app.emit("ts-log", line);
}

/// Jalankan perintah, alirkan output ke log, dan buka URL login di browser bila muncul.
fn run(app: &AppHandle, mut cmd: Command, limit: Duration) -> Result<String, String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Gagal menjalankan tailscale: {e}"))?;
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
                    log(&app, line);
                    if let Some(url) = line.split_whitespace().find(|w| w.starts_with("https://")) {
                        let _ = app.emit("ts-auth-url", url);
                        let _ = Command::new("xdg-open").arg(url).spawn();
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
        Err(out.trim().lines().last().unwrap_or("tailscale gagal").to_string())
    }
}

fn denied(e: &str) -> bool {
    let e = e.to_lowercase();
    e.contains("access denied") || e.contains("checkprefs") || e.contains("permission denied")
}

/// Coba sebagai user; bila ditolak (user belum operator), ulangi lewat pkexec.
fn run_ts(app: &AppHandle, args: &[String], limit: Duration) -> Result<(), String> {
    let mut cmd = Command::new(TAILSCALE);
    cmd.args(args);
    match run(app, cmd, limit) {
        Err(e) if denied(&e) => {
            log(app, "Butuh izin admin; menjalankan lewat pkexec…");
            let mut cmd = Command::new("pkexec");
            cmd.arg(TAILSCALE).args(args);
            run(app, cmd, limit).map(|_| ())
        }
        r => r.map(|_| ()),
    }
}

#[tauri::command]
pub async fn ts_up(app: AppHandle) -> Result<(), String> {
    let c = load();
    c.validate()?;
    // --reset: flag yang tidak disebut kembali ke default, jadi tidak ada error
    // "requires mentioning all non-default flags".
    let mut args: Vec<String> = vec!["up".into(), "--reset".into(), "--timeout=180s".into()];
    if let Ok(user) = std::env::var("USER") {
        args.push(format!("--operator={user}"));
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
    let key_file = profile::get_password(AUTHKEY_ENTRY).map(|key| {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let path = dir.join(format!("openfortie-ts-{}", std::process::id()));
        let _ = std::fs::write(&path, key);
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        path
    });
    if let Some(p) = &key_file {
        args.push(format!("--auth-key=file:{}", p.display()));
    }
    // --operator ikut di args, jadi setelah sekali lewat pkexec berikutnya cukup sebagai user.
    let r = run_ts(&app, &args, LONG).map_err(explain);
    if let Some(p) = key_file {
        let _ = std::fs::remove_file(p);
    }
    let _ = app.emit("ts-changed", ());
    r
}

/// Pesan health check tailscaled, mis. server kontrol tak terjangkau.
fn health() -> Option<String> {
    let out = Command::new(TAILSCALE).args(["status", "--json"]).output().ok()?;
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    let h: Vec<&str> = v["Health"].as_array()?.iter().filter_map(|x| x.as_str()).collect();
    (!h.is_empty()).then(|| h.join("; "))
}

fn explain(e: String) -> String {
    if e != TIMEOUT_ERR {
        return e;
    }
    format!("Tailscale tidak merespons. {}", health().unwrap_or_default()).trim().to_string()
}

fn current_control_url() -> Option<String> {
    let out = Command::new(TAILSCALE).args(["debug", "prefs"]).output().ok()?;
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

#[tauri::command]
pub fn ts_accounts() -> Vec<Account> {
    Command::new(TAILSCALE)
        .args(["switch", "--list", "--json"])
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub async fn ts_switch(app: AppHandle, id: String) -> Result<(), String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("ID akun tidak valid".into());
    }
    // Profil sudah berganti meski perintah masih menunggu server kontrol; jangan tahan UI.
    let r = run_ts(&app, &["switch".into(), id], SWITCH).map_err(|e| match e.as_str() {
        TIMEOUT_ERR => format!("Akun sudah dipilih, tetapi belum bisa terhubung. {}", health().unwrap_or_default()),
        _ => e,
    });
    let _ = app.emit("ts-changed", ());
    r
}

/// Login akun baru (akun lama tetap tersimpan dan bisa dipilih lagi).
#[tauri::command]
pub async fn ts_add_account(app: AppHandle) -> Result<(), String> {
    let c = load();
    c.validate()?;
    let mut args: Vec<String> = vec!["login".into(), "--timeout=180s".into()];
    if !c.login_server.is_empty() {
        args.push(format!("--login-server={}", c.login_server));
    }
    let r = run_ts(&app, &args, LONG).map_err(explain);
    let _ = app.emit("ts-changed", ());
    r
}

#[tauri::command]
pub async fn ts_down(app: AppHandle) -> Result<(), String> {
    let r = run_ts(&app, &["down".into()], SHORT).map_err(explain);
    let _ = app.emit("ts-changed", ());
    r
}
