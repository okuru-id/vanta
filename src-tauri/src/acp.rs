//! Klien ACP (Agent Client Protocol): menjalankan agent harness (mis. `gemini --acp`) sebagai
//! subprocess dan meneruskan percakapannya ke UI lewat event `acp-event`.
//!
//! Wire format: JSON-RPC 2.0, satu pesan per baris, lewat stdin/stdout agent (lihat
//! agentclientprotocol.com/protocol/transports). Kemampuan `fs/*` dan `terminal/*` tidak
//! diiklankan, jadi bila agent tetap memintanya, jawabannya "tidak didukung".

#[path = "agent_cli.rs"]
pub(crate) mod cli;

use crate::i18n::tr;
use crate::platform;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{hash_map::Entry, HashMap};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(any(test, windows))]
#[path = "agent_windows_path.rs"]
pub(crate) mod agent_windows_path;

/// Kejadian untuk UI: `{run, kind: "update"|"permission"|"log"|"exit", ...}`.
const EVENT: &str = "acp-event";
/// ACP saat ini hanya punya versi protokol 1.
const PROTOCOL_VERSION: u32 = 1;
/// `initialize` bisa lama: `npx` mengunduh adapternya dulu (Claude dan Codex ratusan MB).
const INIT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// `session/new` dan ganti pengaturan harus cepat; satu giliran `session/prompt` bisa lama.
const SETUP_TIMEOUT: Duration = Duration::from_secs(60);
const PROMPT_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// State aplikasi: proses ACP yang sedang berjalan, dipisahkan menurut run thread.
#[derive(Default)]
pub struct Acp(Mutex<HashMap<u64, Arc<Agent>>>);

type Id = u64;
/// Jawaban untuk permintaan kita yang masih ditunggu.
type Reply = Sender<Result<Value, String>>;

#[derive(Default)]
struct Shared {
    /// id permintaan kita -> kanal jawaban.
    pending: Mutex<HashMap<Id, Reply>>,
    /// id `session/request_permission` dari agent yang belum dijawab user. Menurut JSON-RPC,
    /// id dari agent boleh angka atau teks, jadi dikembalikan apa adanya.
    waiting: Mutex<Vec<Value>>,
    /// Sesi aktif (dibuat lewat `session/new`).
    session: Mutex<Option<String>>,
}

struct Agent {
    /// None = sudah dihentikan.
    child: Mutex<Option<Child>>,
    stdin: Mutex<ChildStdin>,
    next_id: AtomicU64,
    shared: Arc<Shared>,
    jcode_runtime: Mutex<Option<crate::jcode::Runtime>>,
}

impl Agent {
    /// Jalankan `command` di `cwd`, lalu sambungkan pipa JSON-RPC-nya.
    /// `env` = variabel lingkungan tambahan dari profil (mis. API key), di atas lingkungan aplikasi.
    fn spawn<A: Notify>(app: A, command: &str, cwd: &str, env: &HashMap<String, String>, jcode_runtime: Option<crate::jcode::Runtime>) -> Result<Arc<Self>, String> {
        let command = command.trim();
        if command.is_empty() {
            return Err(tr("Perintah agent masih kosong.", "The agent command is empty.").into());
        }
        let mut child = A::launch(command, env)
            .current_dir(cwd)
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{command}: {e}"))?;
        let stdin = child.stdin.take().ok_or("stdin agent tidak tersedia")?;
        let stdout = child.stdout.take().ok_or("stdout agent tidak tersedia")?;
        let stderr = child.stderr.take();
        let shared = Arc::new(Shared::default());
        let agent = Arc::new(Self {
            child: Mutex::new(Some(child)),
            stdin: Mutex::new(stdin),
            next_id: AtomicU64::new(0),
            shared: shared.clone(),
            jcode_runtime: Mutex::new(jcode_runtime),
        });

        // stdout: satu pesan JSON-RPC per baris. Habisnya stdout = prosesnya berhenti.
        let reader = agent.clone();
        let reader_app = app.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Value>(&line) {
                    Ok(msg) => dispatch(&reader, &reader_app, msg),
                    // Bukan pesan ACP: tampilkan sebagai log, protokol tetap jalan.
                    Err(_) => reader_app.notify(json!({ "kind": "log", "line": line })),
                }
            }
            // Sebelum `pending` dikosongkan: permintaan baru langsung gagal, tidak menunggu sia-sia.
            let unexpected = reader.stop();
            for (_, tx) in reader.shared.pending.lock().unwrap().drain() {
                let _ = tx.send(Err(tr("Agent berhenti. Periksa log agent.", "The agent stopped. Check the agent log.").into()));
            }
            reader.shared.waiting.lock().unwrap().clear();
            reader_app.notify(json!({ "kind": "exit", "unexpected": unexpected }));
        });

        // stderr: log agent, tidak pernah bagian dari protokol.
        if let Some(err) = stderr {
            std::thread::spawn(move || {
                for line in BufReader::new(err).lines() {
                    let Ok(line) = line else { break };
                    app.notify(json!({ "kind": "log", "line": line }))
                }
            });
        }
        Ok(agent)
    }

    fn send(&self, msg: Value) -> Result<(), String> {
        let mut line = serde_json::to_string(&msg).map_err(|e| e.to_string())?;
        line.push('\n');
        let mut stdin = self.stdin.lock().unwrap();
        stdin.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
        stdin.flush().map_err(|e| e.to_string())
    }

    /// Kirim permintaan dan tunggu jawabannya.
    fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = channel();
        self.shared.pending.lock().unwrap().insert(id, tx);
        let sent = self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        if let Err(e) = sent {
            self.shared.pending.lock().unwrap().remove(&id);
            return Err(e);
        }
        match rx.recv_timeout(timeout) {
            Ok(reply) => reply,
            Err(_) => {
                self.shared.pending.lock().unwrap().remove(&id);
                Err(trf!("{}: agent tidak menjawab", "{}: the agent did not respond", method))
            }
        }
    }

    /// Hentikan agent beserta proses turunannya: gemini menjalankan dirinya lagi sebagai proses
    /// anak, sedangkan server MCP dan perintah yang dijalankan agent bisa punya grup sendiri.
    /// Dilakukan sebelum `wait`, selagi PID agent pasti belum dipakai ulang.
    fn stop(&self) -> bool {
        let Some(mut child) = self.child.lock().unwrap().take() else { return false };
        #[cfg(unix)]
        {
            let pid = child.id() as libc::pid_t;
            // Dicatat dulu: setelah induknya mati, turunannya pindah ke induk lain.
            let family = descendants(pid);
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
                for pid in family {
                    libc::kill(pid, libc::SIGKILL);
                }
            }
        }
        #[cfg(windows)]
        let _ = platform::command("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).output();
        let _ = child.kill();
        let _ = child.wait();
        self.jcode_runtime.lock().unwrap().take();
        true
    }
}

/// Semua proses turunan `root`. Lewat `ps`, yang ada di Linux dan macOS.
#[cfg(unix)]
fn descendants(root: libc::pid_t) -> Vec<libc::pid_t> {
    let out = platform::command("ps").args(["-A", "-o", "pid=,ppid="]).output().map(|o| o.stdout).unwrap_or_default();
    let mut children: HashMap<libc::pid_t, Vec<libc::pid_t>> = HashMap::new();
    for line in String::from_utf8_lossy(&out).lines() {
        let mut ids = line.split_whitespace().filter_map(|x| x.parse().ok());
        if let (Some(pid), Some(parent)) = (ids.next(), ids.next()) {
            children.entry(parent).or_default().push(pid);
        }
    }
    let mut found = children.remove(&root).unwrap_or_default();
    let mut i = 0;
    while i < found.len() {
        found.extend(children.remove(&found[i]).unwrap_or_default());
        i += 1;
    }
    found
}

/// Run cached npm adapters directly. On a cache miss for a built-in profile,
/// npm resolves the adapter and exits before it takes over the ACP pipes.
#[cfg(unix)]
fn npx_adapter_command(command: &str, env: &HashMap<String, String>) -> Option<String> {
    let mut words = command.split_ascii_whitespace();
    if words.next()? != "npx" || words.next()? != "-y" {
        return None;
    }
    let package = words.next()?;
    let name = package.rsplit('/').next()?;
    if package.starts_with('-') || name.contains('@') {
        return None;
    }
    let args: Vec<_> = words.collect();
    let cache = ["npm_config_cache", "NPM_CONFIG_CACHE"].into_iter()
        .find_map(|key| env.get(key).map(PathBuf::from).or_else(|| std::env::var_os(key).map(PathBuf::from)))
        .or_else(|| dirs::home_dir().map(|h| h.join(".npm")));
    if let Some(cache) = cache {
        let bin = cache.join("_npx").join(crate::agent_versions::npx_slot(package)).join("node_modules/.bin").join(name);
        if let Some(path) = bin.to_str().filter(|_| bin.is_absolute() && bin.is_file()) {
            return Some(format!("{} {}", quote_shell_word(path), args.join(" ")).trim_end().to_string());
        }
    }
    if !args.is_empty() || !matches!(package, "@agentclientprotocol/codex-acp" | "@agentclientprotocol/claude-agent-acp" | "pi-acp") {
        return None;
    }
    let script = format!(
        r#"adapter=$(npx -y --package={package} -c 'command -v {name}' </dev/null) && exec "$adapter""#
    );
    Some(format!("sh -c {}", quote_shell_word(&script)))
}

#[cfg(windows)]
fn npx_adapter_command(_: &str, _: &HashMap<String, String>) -> Option<String> {
    None
}

#[cfg(unix)]
pub(crate) fn quote_shell_word(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn agent_shell(command: &str, env: &HashMap<String, String>) -> Command {
    agent_shell_with(command, env, shell)
}

fn agent_shell_with(command: &str, env: &HashMap<String, String>, shell: fn(&str) -> Command) -> Command {
    let adapter = npx_adapter_command(command, env);
    let launch = adapter.as_deref().unwrap_or(command);
    // Keep Claude's CLI fallback after resolving the npm adapter so the
    // environment assignment does not hide the npx command from the resolver.
    #[cfg(unix)]
    if (command.contains("claude-agent-acp") || command.contains("claude-code-acp"))
        && !command.contains("CLAUDE_CODE_EXECUTABLE=")
    {
        return shell(&format!(
            r#"CLAUDE_CODE_EXECUTABLE="${{CLAUDE_CODE_EXECUTABLE:-$(command -v claude)}}" {launch}"#
        ));
    }
    shell(launch)
}

/// Perintah agent lewat shell user. Aplikasi yang dibuka dari menu desktop tidak membaca
/// ~/.bashrc dan sejenisnya, jadi tanpa ini program dari nvm atau Homebrew tidak ditemukan dan
/// API key di sana tidak terbaca. `exec env`: shell diganti agent, dan `KUNCI=nilai agent` bisa.
#[cfg(unix)]
pub(crate) fn shell(command: &str) -> Command {
    agent_login_shell(&format!("exec env {command}"))
}

#[cfg(unix)]
pub(crate) fn agent_login_shell(script: &str) -> Command {
    unix_shell("-ilc", script)
}

#[cfg(unix)]
fn unix_shell(flags: &str, script: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = platform::command(&shell.to_string_lossy());
    crate::desktop::strip_webview_env(&mut cmd);
    // Keep the login profile for tools such as nvm, but skip Conda's implicit activation.
    cmd.args([flags, script])
        .env("CONDA_AUTO_ACTIVATE", "false")
        .env("CONDA_AUTO_ACTIVATE_BASE", "false");
    // Sesi sendiri: shell interaktif tidak merebut terminal tempat aplikasi dijalankan, dan
    // seluruh turunannya bisa dihentikan sekaligus.
    unsafe {
        cmd.pre_exec(|| match libc::setsid() {
            -1 => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
    cmd
}

/// Lewat cmd: CLI dari npm di Windows berupa file `.cmd`.
#[cfg(windows)]
pub(crate) fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let system_cmd = crate::win::windows_dir().join("System32").join("cmd.exe");
    let mut cmd = platform::command(&system_cmd.to_string_lossy());
    agent_windows_path::refresh(&mut cmd);
    cmd.raw_arg(format!("/D /S /C \"{command}\""));
    cmd
}

/// Penerima kejadian: `Ui` di aplikasi, kolektor di test.
trait Notify: Send + Sync + 'static + Clone {
    fn launch(command: &str, env: &HashMap<String, String>) -> Command {
        agent_shell(command, env)
    }
    fn notify(&self, payload: Value);
    fn permission(&self, agent: &Agent, id: &Value, params: &Value) {
        agent.shared.waiting.lock().unwrap().push(id.clone());
        self.notify(json!({ "kind": "permission", "requestId": id, "params": params }));
    }
}

/// `run` menandai kejadian, supaya sisa kejadian agent lama tidak dikira milik agent baru.
#[derive(Clone)]
struct Ui {
    app: AppHandle,
    run: u64,
}

impl Notify for Ui {
    fn notify(&self, mut payload: Value) {
        if payload["kind"] == "exit" && payload["unexpected"] == true {
            crate::activity_log::record(
                &self.app, crate::activity_log::Level::Anomaly, "agent", "agent_exited", "", "",
            );
        }
        payload["run"] = self.run.into();
        let _ = self.app.emit(EVENT, payload);
    }
}

/// Teks kesalahan JSON-RPC, termasuk rinciannya bila ada.
fn error_text(err: &Value) -> String {
    let mut text = err["message"]
        .as_str()
        .unwrap_or(tr("Agent mengembalikan kesalahan.", "The agent returned an error."))
        .to_string();
    let data = &err["data"];
    if let Some(detail) = [data, &data["details"], &data["message"]].into_iter().find_map(Value::as_str) {
        text = format!("{text}: {detail}");
    }
    // JSON-RPC's numeric code alone (including HTTP 429) does not distinguish
    // exhausted account quota from throttling. Preserve explicit provider codes.
    let provider = &data["error"];
    if [&err["code"], &err["type"], &data["code"], &data["type"], &provider["code"], &provider["type"]]
        .iter()
        .filter_map(|value| value.as_str())
        .any(|code| matches!(code, "insufficient_quota" | "quota_exceeded" | "quota_exhausted" | "usage_limit_reached" | "billing_hard_limit_reached"))
    {
        text = format!("[ACP_QUOTA_EXHAUSTED] {text}");
    }
    // -32000 = auth_required di ACP.
    if err["code"] == -32000 {
        text.push_str(tr(
            "\nLogin dulu ke agent ini lewat terminal, lalu coba lagi.",
            "\nSign in to this agent from a terminal first, then try again.",
        ));
    }
    text
}

/// Bagian pesan yang masuk: jawaban untuk kita, permintaan agent, atau notifikasi.
fn dispatch<A: Notify>(agent: &Agent, app: &A, msg: Value) {
    let id = msg.get("id").filter(|id| !id.is_null());
    let method = msg.get("method").and_then(Value::as_str);

    match (id, method) {
        // Jawaban untuk permintaan kita.
        (Some(id), None) => {
            let tx = id.as_u64().and_then(|id| agent.shared.pending.lock().unwrap().remove(&id));
            let Some(tx) = tx else { return };
            let reply = match msg.get("error") {
                Some(err) => Err(error_text(err)),
                None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = tx.send(reply);
        }
        // Permintaan dari agent. Yang kita dukung hanya izin tool call.
        (Some(id), Some(method)) => {
            if method == "session/request_permission" {
                app.permission(agent, id, &msg["params"]);
            } else {
                // Kemampuan yang tidak diiklankan di `initialize`.
                let _ = agent.send(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("{method} tidak didukung") }
                }));
            }
        }
        // Notifikasi (`session/update` dan lain-lain) diteruskan apa adanya.
        (None, Some(_)) => app.notify(json!({ "kind": "update", "params": msg.get("params") })),
        _ => {}
    }
}

fn no_session() -> String {
    tr("Sesi agent belum dibuat.", "The agent session has not been created.").into()
}

impl Acp {
    pub(crate) fn needs_ui(&self) -> bool {
        self.0.try_lock().map_or(true, |state| !state.is_empty())
    }

    fn start<A: Notify>(&self, run: u64, ui: A, command: &str, dir: &str, env: &HashMap<String, String>, jcode_runtime: Option<crate::jcode::Runtime>) -> Result<Arc<Agent>, String> {
        let mut runs = self.0.lock().unwrap();
        let Entry::Vacant(slot) = runs.entry(run) else {
            return Err(tr("Run sudah aktif.", "This run is already active.").into());
        };
        let agent = Agent::spawn(ui, command, dir, env, jcode_runtime)?;
        slot.insert(agent.clone());
        Ok(agent)
    }

    fn current(&self, run: u64) -> Result<Arc<Agent>, String> {
        self.0.lock().unwrap().get(&run).cloned()
            .ok_or_else(|| tr("Agent belum berjalan.", "The agent is not running.").to_string())
    }

    fn stop(&self, run: u64) {
        let removed = self.0.lock().unwrap().remove(&run);
        if let Some(agent) = removed {
            agent.stop();
        }
    }
}

/// Folder lokal per tujuan SSH, terpisah dari repositori pengguna.
#[tauri::command(async)]
pub fn agent_ssh_dir(app: AppHandle, target: String) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let label: String = target.chars().take(48).map(|c| {
        if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }
    }).collect();
    let key = format!("{:x}", Sha256::digest(target.as_bytes()));
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("SSH").join(format!("{label}-{}", &key[..16]));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

/// Panel Git: tanpa `path` hasil `git status` (porcelain, dengan baris branch);
/// dengan `path` diff file itu terhadap HEAD (file baru dibandingkan dengan file kosong).
#[tauri::command]
pub async fn agent_git(cwd: String, path: Option<String>) -> Result<String, String> {
    let dir = workdir(&cwd)?;
    tauri::async_runtime::spawn_blocking(move || {
        let git = |args: &[&str]| {
            platform::command("git").arg("-C").arg(&dir).args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())
        };
        let out = match &path {
            None => git(&["status", "--porcelain=v1", "-b", "-uall"])?,
            Some(p) => {
                let out = git(&["diff", "--no-color", "HEAD", "--", p])?;
                if !out.stdout.is_empty() {
                    return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
                }
                // Belum dilacak (atau repo belum punya commit): diff --no-index keluar dengan kode 1 bila ada beda.
                let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
                let new = git(&["diff", "--no-color", "--no-index", "--", null, p])?;
                if !new.stdout.is_empty() || out.status.success() {
                    return Ok(String::from_utf8_lossy(&new.stdout).into_owned());
                }
                out
            }
        };
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Buat git worktree baru untuk thread: `<induk repo>/<nama repo>.worktrees/<name>`
/// dengan branch `vanta/<name>` dari HEAD. Hasil: path absolut worktree.
#[tauri::command]
pub async fn agent_worktree(cwd: String, name: String) -> Result<String, String> {
    let dir = workdir(&cwd)?;
    tauri::async_runtime::spawn_blocking(move || {
        let git = |dir: &str, args: &[&str]| -> Result<String, String> {
            let out = platform::command("git").arg("-C").arg(dir).args(args).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
            Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        let top = PathBuf::from(git(&dir, &["rev-parse", "--show-toplevel"])?);
        let repo = top.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let path = top.with_file_name(format!("{repo}.worktrees")).join(&name);
        let path = path.to_string_lossy().into_owned();
        git(&dir, &["worktree", "add", "-b", &format!("vanta/{name}"), &path])?;
        Ok(path)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Hapus worktree thread (`git worktree remove`) dan branch `vanta/<name>`-nya. Git menolak bila
/// worktree masih berisi perubahan yang belum di-commit; branch yang belum di-merge tetap disimpan.
#[tauri::command]
pub async fn agent_worktree_remove(repo: String, path: String) -> Result<(), String> {
    let dir = workdir(&repo)?;
    tauri::async_runtime::spawn_blocking(move || {
        let git = |args: &[&str]| platform::command("git").arg("-C").arg(&dir).args(args).stdin(Stdio::null()).output();
        let out = git(&["worktree", "remove", &path]).map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        if let Some(name) = std::path::Path::new(&path).file_name() {
            let _ = git(&["branch", "-d", &format!("vanta/{}", name.to_string_lossy())]);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command(async)]
pub fn agent_project_icon(cwd: String) -> Option<String> {
    let dir = workdir(&cwd).ok()?;
    crate::file_editor::read_project_icon(Path::new(&dir))
}

/// File di folder kerja untuk menu `@` (path relatif). Repo git: `git ls-files` (ikut .gitignore);
/// selain itu ditelusuri tanpa folder tersembunyi dan folder build. Maksimal 20.000.
#[tauri::command]
pub async fn agent_files(cwd: String) -> Result<Vec<String>, String> {
    let dir = workdir(&cwd)?;
    tauri::async_runtime::spawn_blocking(move || project_files(&dir))
        .await
        .map_err(|e| e.to_string())?
}

fn project_files(dir: &str) -> Result<Vec<String>, String> {
    const LIMIT: usize = 20_000;
    let git = platform::command("git")
        .args(["-C", dir, "ls-files", "-z", "-co", "--exclude-standard"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    if let Some(out) = git.ok().filter(|o| o.status.success()) {
        return Ok(String::from_utf8_lossy(&out.stdout).split_terminator('\0').take(LIMIT).map(str::to_string).collect());
    }
    const SKIP: [&str; 6] = ["node_modules", "target", "dist", "build", "vendor", "__pycache__"];
    let root = PathBuf::from(dir);
    let mut files = vec![];
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || SKIP.contains(&name.as_str()) {
                continue;
            }
            let path = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(&root) {
                files.push(rel.to_string_lossy().replace('\\', "/"));
                if files.len() >= LIMIT {
                    return Ok(files);
                }
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Skill global dari `~/.agents/skills/<nama>/SKILL.md` untuk kotak tulis chat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AgentSkill {
    pub name: String,
    pub description: String,
    pub path: String,
}

fn unquote_yaml(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        s[1..s.len() - 1].replace("''", "'")
    } else {
        s.to_string()
    }
}

/// Baca `name` dan `description` dari frontmatter YAML `SKILL.md` (single-line, quoted, atau `>`/`|`).
fn parse_skill_frontmatter(content: &str, fallback_name: &str) -> (String, String) {
    let mut lines = content.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim) != Some("---") {
        return (fallback_name.to_string(), String::new());
    }
    let mut name = String::new();
    let mut description = String::new();
    let mut in_description = false;
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "..." {
            break;
        }
        if in_description {
            if line.starts_with(' ') || line.starts_with('\t') {
                if !trimmed.is_empty() {
                    if !description.is_empty() {
                        description.push(' ');
                    }
                    description.push_str(trimmed);
                }
                continue;
            }
            if trimmed.is_empty() {
                continue;
            }
            in_description = false;
        }
        let Some((key, val)) = line.split_once(':') else { continue };
        match key.trim() {
            "name" => name = unquote_yaml(val),
            "description" => {
                let v = val.trim();
                if matches!(v, ">" | ">-" | "|" | "|-") {
                    description.clear();
                    in_description = true;
                } else {
                    description = unquote_yaml(v);
                }
            }
            _ => {}
        }
    }
    if name.is_empty() {
        name = fallback_name.to_string();
    }
    (name, description)
}

fn read_skills_dir(dir: &Path) -> Vec<AgentSkill> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut skills = Vec::new();
    for entry in entries.flatten() {
        let fallback = entry.file_name().to_string_lossy().into_owned();
        if fallback.starts_with('.') {
            continue;
        }
        let folder = entry.path();
        // `is_dir()` dan `is_file()` mengikuti symlink supaya skill dari skillshare ikut terbaca.
        if !folder.is_dir() {
            continue;
        }
        let skill_file = folder.join("SKILL.md");
        if !skill_file.is_file() {
            continue;
        }
        let Ok(file) = std::fs::File::open(&skill_file) else {
            continue;
        };
        let mut buf = String::new();
        if file.take(8192).read_to_string(&mut buf).is_err() {
            continue;
        }
        let (name, description) = parse_skill_frontmatter(&buf, &fallback);
        skills.push(AgentSkill {
            name,
            description,
            path: skill_file.to_string_lossy().into_owned(),
        });
    }
    skills.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.name.cmp(&b.name)));
    skills
}

/// Daftar skill global di `~/.agents/skills` untuk menu `/` dan `$` pada chat box.
#[tauri::command]
pub async fn agent_skills() -> Result<Vec<AgentSkill>, String> {
    let Some(dir) = dirs::home_dir().map(|h| h.join(".agents").join("skills")) else {
        return Ok(Vec::new());
    };
    tauri::async_runtime::spawn_blocking(move || Ok(read_skills_dir(&dir)))
        .await
        .map_err(|e| e.to_string())?
}

/// Direktori kerja absolut (syarat ACP): kosong = home; `~/proyek` dan `proyek` dihitung dari home.
pub(crate) fn workdir(cwd: &str) -> Result<String, String> {
    let home = dirs::home_dir().unwrap_or_else(|| "/".into());
    let cwd = cwd.trim();
    let dir = match cwd.strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches(['/', '\\'])),
        None => home.join(cwd),
    };
    if !dir.is_dir() {
        return Err(trf!("Folder kerja tidak ditemukan: {}", "Working folder not found: {}", dir.display()));
    }
    // Lewat components: membuang garis miring di akhir.
    Ok(dir.components().collect::<PathBuf>().to_string_lossy().into_owned())
}

/// `initialize`, lalu buat sesi baru. Hasilnya `{agent, cwd, taskScope, configOptions, models}` untuk UI.
/// `scope` = scope task manager thread ini (lihat `acp_start`).
fn handshake(agent: &Agent, dir: &str, scope: &str, thread: Option<&str>) -> Result<Value, String> {
    let init = agent.request(
        "initialize",
        json!({
            "protocolVersion": PROTOCOL_VERSION,
            // Tidak ada fs/terminal: agent memakai tool miliknya sendiri.
            "clientCapabilities": {
                "fs": { "readTextFile": false, "writeTextFile": false },
                "terminal": false
            }
        }),
        INIT_TIMEOUT,
    )?;
    let session = agent.request("session/new", json!({ "cwd": dir, "mcpServers": crate::browser::mcp_servers(scope, thread) }), SETUP_TIMEOUT)?;
    let id = session["sessionId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or(tr("Agent tidak memberi sessionId.", "The agent did not return a sessionId."))?;
    *agent.shared.session.lock().unwrap() = Some(id.to_string());
    Ok(json!({
        "agent": init["agentInfo"],
        "protocolVersion": init["protocolVersion"],
        "sessionId": id,
        "cwd": dir,
        "taskScope": scope,
        "configOptions": session["configOptions"],
        "models": session["models"],
        "image": init["agentCapabilities"]["promptCapabilities"]["image"],
    }))
}

/// Ganti pengaturan sesi, mis. model. Hasilnya seluruh pengaturan terbaru, atau null bila agent
/// tidak mengirimnya. `id` kosong = cara lama yang hanya bisa mengganti model (mis. Gemini CLI).
fn set_option(agent: &Agent, id: &str, value: &str) -> Result<Value, String> {
    let session = agent.shared.session.lock().unwrap().clone().ok_or_else(no_session)?;
    if matches!(id, "" | "model")
        && agent.jcode_runtime.lock().unwrap().as_ref().is_some_and(|runtime| {
            !runtime.provider.models.iter().any(|model| model == value)
        })
    {
        return Err(tr(
            "Model tidak tersedia di provider Jcode untuk sesi ini.",
            "The model is unavailable on this session's Jcode provider.",
        ).into());
    }
    let (method, params) = match id {
        "" => ("session/set_model", json!({ "sessionId": session, "modelId": value })),
        _ => ("session/set_config_option", json!({ "sessionId": session, "configId": id, "value": value })),
    };
    Ok(agent.request(method, params, SETUP_TIMEOUT)?["configOptions"].take())
}

#[tauri::command]
pub async fn acp_set_option(state: State<'_, Acp>, run: u64, id: String, value: String) -> Result<Value, String> {
    let agent = state.current(run)?;
    tauri::async_runtime::spawn_blocking(move || set_option(&agent, &id, &value))
        .await
        .map_err(|e| e.to_string())?
}

fn jcode_model_providers(catalog: &Value) -> HashMap<String, Vec<String>> {
    let mut providers: HashMap<String, Vec<String>> = HashMap::new();
    for route in catalog["routes"].as_array().into_iter().flatten() {
        let (Some(model), Some(provider)) = (route["model"].as_str(), route["provider"].as_str()) else {
            continue;
        };
        if route["available"].as_bool() != Some(true) || model.is_empty() || provider.trim().is_empty() {
            continue;
        }
        let names = providers.entry(model.to_owned()).or_default();
        if !names.iter().any(|name| name == provider) {
            names.push(provider.to_owned());
        }
    }
    providers
}

// ACP Jcode memberi ID model. Katalog CLI juga memberi nama provider untuk setiap rute.
async fn read_jcode_model_providers(dir: &str, env: &HashMap<String, String>) -> Option<HashMap<String, Vec<String>>> {
    let mut command = shell("jcode --quiet --no-update --no-selfdev model list --json");
    command.current_dir(dir).envs(env).stdin(Stdio::null()).stderr(Stdio::null());
    let mut command = tokio::process::Command::from(command);
    let output = tokio::time::timeout(Duration::from_secs(4), command.kill_on_drop(true).output())
        .await.ok()?.ok()?;
    if !output.status.success() {
        return None;
    }
    let catalog = serde_json::from_slice(&output.stdout).ok()?;
    Some(jcode_model_providers(&catalog))
}

/// Setiap run memiliki proses dan sesi sendiri.
#[tauri::command]
pub async fn acp_start(
    app: AppHandle,
    state: State<'_, Acp>,
    run: u64,
    command: String,
    cwd: String,
    env: Option<HashMap<String, String>>,
    thread: Option<String>,
    open_code_providers: Option<Vec<crate::agent_providers::Provider>>,
    jcode: Option<crate::jcode::Providers>,
) -> Result<Value, String> {
    let dir = workdir(&cwd)?;
    // Task dipisah per thread: thread lain di folder yang sama punya daftar sendiri.
    let scope = thread.as_deref().map_or_else(|| dir.clone(), |t| format!("{dir}#{t}"));
    let mut env = env.unwrap_or_default();
    crate::opencode::apply_providers(&mut env, &open_code_providers.unwrap_or_default())?;
    let (command, jcode_runtime) = match jcode {
        Some(jcode) => jcode.prepare(&command, &mut env)?,
        None => (command, None),
    };
    crate::pi_mcp::prepare(&command, &dir, &scope, thread.as_deref(), &mut env).await;
    let custom_model_providers = jcode_runtime.as_ref().map(|runtime| {
        runtime.provider.models.iter().map(|model| {
            (model.clone(), vec![runtime.provider.id.clone()])
        }).collect::<HashMap<_, _>>()
    });
    for (var, kind) in [("CODEX_HOME", "codex"), ("VIBE_HOME", "vibe")] {
        if let Some(account_dir) = env.get(var).map(|v| v.trim()).filter(|v| !v.is_empty()) {
            if let Ok(cfg) = default_account_config(kind) {
                let _ = prepare_account_dir(Path::new(account_dir), cfg.as_deref());
            }
        }
    }
    let agent = state.start(run, Ui { app, run }, &command, &dir, &env, jcode_runtime)?;
    let connecting = agent.clone();
    let session_dir = dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || handshake(&connecting, &session_dir, &scope, thread.as_deref()))
        .await
        .map_err(|e| e.to_string())
        .and_then(|v| v);
    match result {
        Ok(mut info) => {
            let mut words = command.split_ascii_whitespace();
            if let Some(providers) = custom_model_providers {
                info["modelProviders"] = json!(providers);
            } else if info["agent"]["name"].as_str() == Some("jcode")
                && words.next() == Some("jcode") && words.next() == Some("acp")
            {
                if let Some(providers) = read_jcode_model_providers(&dir, &env).await {
                    info["modelProviders"] = json!(providers);
                }
            }
            Ok(info)
        }
        Err(error) => {
            let mut runs = state.0.lock().unwrap();
            if runs.get(&run).is_some_and(|live| Arc::ptr_eq(live, &agent)) {
                runs.remove(&run);
            }
            drop(runs);
            agent.stop();
            Err(error)
        }
    }
}

/// Kirim satu giliran percakapan; selesai saat agent mengembalikan `stopReason`.
#[tauri::command]
pub async fn acp_prompt(
    state: State<'_, Acp>,
    run: u64,
    text: String,
    files: Option<Vec<String>>,
    images: Option<Vec<Value>>,
) -> Result<Value, String> {
    let agent = state.current(run)?;
    let session = agent.shared.session.lock().unwrap().clone().ok_or_else(no_session)?;
    // File yang di-mention (@) ikut sebagai resource_link; semua agent ACP wajib mendukungnya.
    let mut prompt = vec![json!({ "type": "text", "text": text })];
    // Gambar lampiran (`{mimeType, data}` base64), hanya bila agent mengiklankan promptCapabilities.image.
    for image in images.unwrap_or_default() {
        prompt.push(json!({ "type": "image", "mimeType": image["mimeType"], "data": image["data"] }));
    }
    for path in files.unwrap_or_default() {
        let path = PathBuf::from(path);
        if path.is_file() {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            prompt.push(json!({ "type": "resource_link", "uri": format!("file://{}", path.display()), "name": name }));
        }
    }
    tauri::async_runtime::spawn_blocking(move || {
        agent.request("session/prompt", json!({ "sessionId": session, "prompt": prompt }), PROMPT_TIMEOUT)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Simpan file yang ditempel ke chat (badan mentah, nama di header `x-name`) ke folder sementara;
/// hasilnya path file supaya agent bisa membacanya.
#[tauri::command]
pub fn agent_upload(request: tauri::ipc::Request) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected raw body".into());
    };
    let name = request.headers().get("x-name").and_then(|v| v.to_str().ok()).unwrap_or("file");
    let name = Path::new(name).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("file".into());
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join("vanta-uploads").join(stamp.to_string());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

/// Isi file gambar yang dipilih lewat dialog (pratinjau + blok image), maks. 10 MB.
#[tauri::command]
pub fn agent_read_file(path: String) -> Result<tauri::ipc::Response, String> {
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > 10 << 20 {
        return Err("file too large".into());
    }
    std::fs::read(&path).map(tauri::ipc::Response::new).map_err(|e| e.to_string())
}

/// Batalkan giliran yang sedang berjalan (notifikasi, bukan permintaan).
#[tauri::command]
pub fn acp_cancel(state: State<'_, Acp>, run: u64) -> Result<(), String> {
    let agent = state.current(run)?;
    let session = agent.shared.session.lock().unwrap().clone().ok_or_else(no_session)?;
    for id in agent.shared.waiting.lock().unwrap().drain(..) {
        let _ = agent.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": { "outcome": { "outcome": "cancelled" } }
        }));
    }
    agent.send(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": session } }))
}

/// Sisa kuota akun agent: `[{label, remaining (0..1), resets}]`. `resets` = waktu reset (ISO
/// atau detik unix). Hanya agy (`agy usage --json`) dan Codex (account/rateLimits/read) yang
/// menyediakannya; agent lain menghasilkan daftar kosong.
#[tauri::command]
pub async fn agent_quota(kind: String, command: Option<String>, home: Option<String>) -> Result<Value, String> {
    match kind.as_str() {
        "agy" => {
            let out = crate::agent_versions::quota_output(command.as_deref().unwrap_or("agy usage --json")).await?;
            parse_agy_quota(&out.stdout, &out.stderr)
        }
        "codex" => read_live_codex_quota(home.as_deref()).await,
        _ => Ok(json!([])),
    }
}

fn default_account_config(kind: &str) -> Result<Option<PathBuf>, String> {
    let sub = match kind {
        "codex" => ".codex",
        "vibe" => ".vibe",
        _ => return Err(format!("unsupported agent account kind: {kind}")),
    };
    Ok(dirs::home_dir().map(|h| h.join(sub).join("config.toml")))
}

fn link_or_copy_config(src: &Path, dst: &Path) {
    #[cfg(unix)]
    {
        if std::os::unix::fs::symlink(src, dst).is_ok() {
            return;
        }
        let _ = std::fs::copy(src, dst);
    }
    #[cfg(windows)]
    {
        if std::os::windows::fs::symlink_file(src, dst).is_ok() {
            return;
        }
        if std::fs::hard_link(src, dst).is_ok() {
            return;
        }
        let _ = std::fs::copy(src, dst);
    }
}

fn prepare_account_dir(dir: &Path, default_config: Option<&Path>) -> Result<(), String> {
    if dir.as_os_str().is_empty() {
        return Err("empty agent account directory".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let dst = dir.join("config.toml");
    if std::fs::symlink_metadata(&dst).is_err() {
        if let Some(src) = default_config.filter(|p| p.exists()) {
            link_or_copy_config(src, &dst);
        }
    }
    Ok(())
}

/// Siapkan folder akun agent (Codex/Vibe) beserta tautan/salinan `config.toml` bawaan,
/// supaya login terminal lintas OS dan `acp_start` di Windows tidak bergantung pada shell POSIX.
#[tauri::command]
pub fn prepare_agent_account(kind: String, dir: String) -> Result<(), String> {
    let default_config = default_account_config(&kind)?;
    prepare_account_dir(Path::new(dir.trim()), default_config.as_deref())
}

fn parse_agy_quota(stdout: &[u8], stderr: &[u8]) -> Result<Value, String> {
    let Ok(v) = serde_json::from_slice::<Value>(stdout) else {
        let err = String::from_utf8_lossy(stderr).trim().to_string();
        let out = String::from_utf8_lossy(stdout).trim().to_string();
        let detail = if !err.is_empty() { err } else { out };
        return Err(if detail.is_empty() {
            tr("Kuota agy tidak terbaca. Sudah login?", "Could not read agy quota. Signed in?").into()
        } else {
            detail
        });
    };
    let mut list = vec![];
    for group in v["command"]["data"]["groups"].as_array().into_iter().flatten() {
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            let window = bucket["window"].as_str().unwrap_or("");
            list.push(json!({
                "label": format!("{} · {}", group["name"].as_str().unwrap_or("agy"), window),
                "remaining": bucket["remaining_fraction"],
                "resets": bucket["reset_time"],
            }));
        }
    }
    Ok(Value::Array(list))
}

/// Read Claude Code's structured /usage reply without starting a model turn.
#[tauri::command]
pub async fn claude_usage(env: HashMap<String, String>) -> Result<Value, String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let mut command = shell("claude -p --input-format stream-json --output-format stream-json --verbose --no-session-persistence --strict-mcp-config --setting-sources user");
    command.current_dir(std::env::temp_dir()).envs(env.into_iter().filter(|(k, _)| {
        k.starts_with("ANTHROPIC_") || k.starts_with("CLAUDE_CODE_") || k == "CLAUDE_CONFIG_DIR"
    }));
    let mut child = tokio::process::Command::from(command)
        .kill_on_drop(true).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let reply = tokio::time::timeout(Duration::from_secs(30), async {
        let request = json!({"type":"control_request","request_id":"quota","request":{"subtype":"get_usage","skip_behaviors":true}});
        input.write_all(format!("{request}\n").as_bytes()).await.map_err(|e| e.to_string())?;
        while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
            let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
            let response = &message["response"];
            if message["type"] == "control_response" && response["request_id"] == "quota" {
                return claude_usage_windows(response);
            }
        }
        Err(tr("Claude Code berhenti sebelum mengirim kuota.", "Claude Code exited before reporting quota.").into())
    }).await;
    drop(input);
    let _ = child.kill().await;
    reply.map_err(|_| tr("Waktu permintaan kuota Claude habis.", "Claude quota request timed out.").to_string())?
}

fn claude_usage_windows(reply: &Value) -> Result<Value, String> {
    let data = &reply["response"];
    if reply["subtype"] != "success" || !data["rate_limits_available"].is_boolean() {
        return Err(tr("Permintaan kuota gagal. Pastikan Claude Code mendukung get_usage.", "Quota request failed. Check that Claude Code supports get_usage.").into());
    }
    let mut windows = serde_json::Map::new();
    if data["rate_limits_available"] == true {
        for (key, value) in data["rate_limits"].as_object().into_iter().flatten() {
            if let Some(percent) = value["utilization"].as_f64() {
                let reset = value["resets_at"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok());
                windows.insert(key.clone(), json!({"utilization":percent.clamp(0.0, 100.0) / 100.0, "resetsAt":reset.map(|t| t.timestamp())}));
            }
        }
    }
    Ok(Value::Object(windows))
}

async fn read_live_codex_quota(home: Option<&str>) -> Result<Value, String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let mut command = shell("codex app-server");
    if let Some(home) = home {
        command.env("CODEX_HOME", home);
    }
    let mut child = tokio::process::Command::from(command)
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn().map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().unwrap();
    let mut lines = tokio::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let response = tokio::time::timeout(Duration::from_secs(30), async {
        for (id, message) in [
            (1, json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"vanta","version":env!("CARGO_PKG_VERSION")}}})),
            (2, json!({"id":2,"method":"account/rateLimits/read","params":{}})),
        ] {
            if id == 2 {
                input.write_all(b"{\"method\":\"initialized\"}\n").await.map_err(|e| e.to_string())?;
            }
            input.write_all(format!("{message}\n").as_bytes()).await.map_err(|e| e.to_string())?;
            loop {
                let line = lines.next_line().await.map_err(|e| e.to_string())?
                    .ok_or_else(|| tr("Codex berhenti sebelum mengirim kuota.", "Codex exited before reporting quota.").to_string())?;
                let Ok(reply) = serde_json::from_str::<Value>(&line) else { continue };
                if reply["id"].as_i64() != Some(id) { continue }
                if let Some(error) = reply.get("error") { return Err(error_text(error)) }
                if id == 2 { return codex_live_windows(&reply["result"]["rateLimits"]) }
                break;
            }
        }
        unreachable!()
    }).await;
    drop(input);
    let _ = child.kill().await;
    response.map_err(|_| tr("Waktu permintaan kuota Codex habis.", "Codex quota request timed out.").to_string())?
}

fn codex_live_windows(limits: &Value) -> Result<Value, String> {
    let mut rows = Vec::new();
    for key in ["primary", "secondary"] {
        let window = &limits[key];
        let Some(used) = window["usedPercent"].as_f64() else { continue };
        let label = match window["windowDurationMins"].as_u64() {
            Some(m) if m > 0 && m % 1440 == 0 => format!("{}d", m / 1440),
            Some(m) if m > 0 && m % 60 == 0 => format!("{}h", m / 60),
            Some(m) if m > 0 => format!("{m}m"),
            _ => key.into(),
        };
        rows.push(json!({"label":label, "remaining":(1.0 - used / 100.0).clamp(0.0, 1.0), "resets":window["resetsAt"]}));
    }
    if rows.is_empty() {
        return Err(tr("Codex belum menyediakan kuota untuk akun ini.", "Codex has no quota data for this account.").into());
    }
    Ok(Value::Array(rows))
}

/// Baca kuota terakhir dari event token_count untuk klien terminal.
fn codex_quota(home: Option<String>) -> Value {
    let Some(root) = home.map(std::path::PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".codex"))).map(|h| h.join("sessions")) else { return json!([]) };
    let mut files = vec![];
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "jsonl") {
                let time = e.metadata().and_then(|m| m.modified()).ok();
                files.push((time, path));
            }
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().take(20) {
        let Ok(Some(limits)) = std::fs::File::open(&path).and_then(read_codex_rate_limits) else { continue };
        let list: Vec<Value> = ["primary", "secondary"]
            .iter()
            .filter_map(|k| {
                let w = limits.get(*k).filter(|w| !w.is_null())?;
                let minutes = w["window_minutes"].as_u64().unwrap_or(0);
                let label = if minutes > 0 && minutes % 1440 == 0 { format!("{}d", minutes / 1440) } else { format!("{}h", minutes / 60) };
                Some(json!({
                    "label": label,
                    "remaining": 1.0 - w["used_percent"].as_f64().unwrap_or(0.0) / 100.0,
                    "resets": w["resets_at"],
                }))
            })
            .collect();
        return Value::Array(list);
    }
    json!([])
}

const CODEX_LOG_TAIL: usize = 64 * 1024;

fn read_codex_rate_limits(mut log: impl Read + Seek) -> io::Result<Option<Value>> {
    let size = log.seek(SeekFrom::End(0))?;
    if size > CODEX_LOG_TAIL as u64 {
        log.seek(SeekFrom::Start(size - CODEX_LOG_TAIL as u64))?;
        let mut tail = vec![0; CODEX_LOG_TAIL];
        log.read_exact(&mut tail)?;
        // Posisi awal bisa jatuh di tengah baris JSON atau karakter UTF-8.
        if let Some(start) = tail.iter().position(|&byte| byte == b'\n') {
            if let Ok(text) = std::str::from_utf8(&tail[start + 1..]) {
                if let Some(limits) = latest_codex_rate_limits(text) {
                    return Ok(Some(limits));
                }
            }
        }
    }
    // Event kuota lama atau baris besar tetap bisa ditemukan.
    log.rewind()?;
    // Bound fallback memory by the largest line, even for long sessions.
    let mut reader = BufReader::with_capacity(CODEX_LOG_TAIL, log.take(size));
    let mut line = Vec::new();
    let mut latest = None;
    while reader.read_until(b'\n', &mut line)? != 0 {
        if let Some(limits) = codex_limits_event(&line) {
            latest = Some(limits);
        }
        line.clear();
    }
    Ok(latest)
}

fn latest_codex_rate_limits(text: &str) -> Option<Value> {
    text.lines().rev().find_map(|line| codex_limits_event(line.as_bytes()))
}

fn codex_limits_event(line: &[u8]) -> Option<Value> {
    // Ignore unrelated payloads without allocating copies of tool output.
    #[derive(serde::Deserialize)]
    struct Event { payload: Payload }
    #[derive(serde::Deserialize)]
    struct Payload { r#type: String, rate_limits: Option<Value> }

    let event: Event = serde_json::from_slice(line).ok()?;
    let limits = event.payload.rate_limits?;
    (event.payload.r#type == "token_count" && limits["limit_id"] == "codex" && !limits["primary"].is_null())
        .then_some(limits)
}

/// Jawab `session/request_permission`. `option_id` kosong = tolak/batalkan.
#[tauri::command]
pub fn acp_permission(state: State<'_, Acp>, run: u64, request_id: Value, option_id: Option<String>) -> Result<(), String> {
    let agent = state.current(run)?;
    {
        let mut waiting = agent.shared.waiting.lock().unwrap();
        let Some(i) = waiting.iter().position(|id| *id == request_id) else {
            return Err(tr("Permintaan izin itu sudah dijawab.", "That permission request was already answered.").into());
        };
        waiting.remove(i);
    }
    let outcome = match option_id {
        Some(id) => json!({ "outcome": "selected", "optionId": id }),
        None => json!({ "outcome": "cancelled" }),
    };
    agent.send(json!({ "jsonrpc": "2.0", "id": request_id, "result": { "outcome": outcome } }))
}

/// Hentikan agent dan buang sesinya.
#[tauri::command]
pub fn acp_stop(state: State<'_, Acp>, run: u64) {
    state.stop(run);
}

/// Dipanggil saat halaman dimuat ulang atau aplikasi keluar: tidak ada UI lagi yang bisa
/// menjawab izin.
pub fn stop_all(app: &AppHandle) {
    if let Some(acp) = app.try_state::<Acp>() {
        let runs = std::mem::take(&mut *acp.0.lock().unwrap());
        for agent in runs.into_values() {
            agent.stop();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::Mutex as StdMutex;

    #[test]
    fn agent_shell_disables_automatic_conda_activation() {
        let command = shell("agent --acp");
        let env: HashMap<_, _> = command.get_envs().collect();
        assert_eq!(env.get(std::ffi::OsStr::new("CONDA_AUTO_ACTIVATE")), Some(&Some(std::ffi::OsStr::new("false"))));
        assert_eq!(env.get(std::ffi::OsStr::new("CONDA_AUTO_ACTIVATE_BASE")), Some(&Some(std::ffi::OsStr::new("false"))));
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["-ilc", "exec env agent --acp"]);
    }

    #[test]
    fn cached_claude_and_pi_adapters_launch_directly() {
        use std::os::unix::fs::PermissionsExt;

        let cache = std::env::temp_dir().join(format!("vanta npm '{}'", uuid::Uuid::new_v4()));
        let env = HashMap::from([
            ("npm_config_cache".into(), cache.to_str().unwrap().into()),
            ("CLAUDE_CODE_EXECUTABLE".into(), "/custom path/claude".into()),
        ]);
        let cases = [
            ("@agentclientprotocol/claude-agent-acp", "claude-agent-acp"),
            ("pi-acp", "pi-acp"),
        ];
        for (package, name) in cases {
            let bin = cache.join("_npx").join(crate::agent_versions::npx_slot(package)).join("node_modules/.bin");
            std::fs::create_dir_all(&bin).unwrap();
            let adapter = bin.join(name);
            std::fs::write(&adapter, "#!/bin/sh\nprintf '%s' \"$CLAUDE_CODE_EXECUTABLE\"\n").unwrap();
            std::fs::set_permissions(&adapter, std::fs::Permissions::from_mode(0o755)).unwrap();
            let command = agent_shell(&format!("npx -y {package}"), &env);
            let script = command.get_args().last().unwrap();
            assert!(!script.to_str().unwrap().contains("npx -y"));
            let output = Command::new("sh").arg("-c").arg(script).envs(&env).output().unwrap();
            assert!(output.status.success());
            assert_eq!(output.stdout, b"/custom path/claude");
        }
        std::fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn label_provider_jcode_memakai_rute_tersedia() {
        let catalog = json!({ "routes": [
            { "model": "shared/model", "provider": "Provider A", "available": true },
            { "model": "shared/model", "provider": "Provider A", "available": true },
            { "model": "shared/model", "provider": "Provider B", "available": true },
            { "model": "shared/model", "provider": "Provider C", "available": false },
            { "model": "offline", "provider": "Provider C", "available": false },
            { "model": "unknown", "available": true }
        ] });

        assert_eq!(jcode_model_providers(&catalog), HashMap::from([
            ("shared/model".into(), vec!["Provider A".into(), "Provider B".into()]),
        ]));
        assert!(jcode_model_providers(&json!({ "models": ["legacy"] })).is_empty());
    }

    /// Agent palsu: menjawab initialize/session, mengalirkan satu chunk, lalu minta izin
    /// sebelum menyelesaikan giliran. Cukup untuk menguji framing dan dispatch klien.
    const FAKE: &str = r#"#!/bin/bash
# Turunan di grup proses sendiri (set -m) yang ikut memegang stdout: harus ikut berhenti.
set -m
sleep 300 &
echo $! > anak.pid
prompt_id=""
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id" ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"uji"}}\n' "$id" ;;
    *'"configId":"model"'*'"value":"besar"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"configOptions":[{"id":"model","currentValue":"besar"}]}}\n' "$id" ;;
    *'"method":"session/set_model"'*'"modelId":"kecil"'*|*'"modelId":"kecil"'*'"method":"session/set_model"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{}}\n' "$id" ;;
    *'"method":"session/prompt"'*)
      prompt_id=$id
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"uji","update":{"sessionUpdate":"agent_message_chunk","messageId":"m1","content":{"type":"text","text":"halo"}}}}\n'
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"uji","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"Baca file","kind":"read","status":"pending"}}}\n'
      printf '{"jsonrpc":"2.0","id":"izin-7","method":"session/request_permission","params":{"sessionId":"uji","toolCall":{"toolCallId":"c1"},"options":[{"optionId":"allow-once","name":"Allow once","kind":"allow_once"}]}}\n' ;;
    *'"id":"izin-7"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$prompt_id" ;;
  esac
done
"#;

    #[derive(Clone, Default)]
    struct Collector(Arc<StdMutex<Vec<Value>>>);

    impl Notify for Collector {
        fn notify(&self, payload: Value) {
            self.0.lock().unwrap().push(payload);
        }
    }

    impl Collector {
        /// Tunggu kejadian yang cocok, paling lama `ms`.
        fn wait_for(&self, ms: u64, f: impl Fn(&Value) -> bool) -> Option<Value> {
            for _ in 0..ms / 10 {
                if let Some(v) = self.0.lock().unwrap().iter().find(|v| f(v)) {
                    return Some(v.clone());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            None
        }
    }

    #[test]
    fn percakapan_penuh_lewat_acp() {
        let dir = std::env::temp_dir().join(format!("vanta-acp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("agent-palsu.sh");
        std::fs::write(&script, FAKE).unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let events = Collector::default();
        let agent = Agent::spawn(events.clone(), script.to_str().unwrap(), dir.to_str().unwrap(), &HashMap::new(), None).unwrap();

        let init = agent.request("initialize", json!({ "protocolVersion": 1 }), Duration::from_secs(30)).unwrap();
        assert_eq!(init["protocolVersion"], 1);

        let session = agent.request("session/new", json!({ "cwd": dir, "mcpServers": [] }), Duration::from_secs(5)).unwrap();
        assert_eq!(session["sessionId"], "uji");

        // Ganti model: cara baru membalas seluruh pengaturan, cara lama tidak.
        assert!(set_option(&agent, "model", "besar").is_err(), "sesi belum dicatat");
        *agent.shared.session.lock().unwrap() = Some("uji".into());
        assert_eq!(set_option(&agent, "model", "besar").unwrap()[0]["currentValue"], "besar");
        assert!(set_option(&agent, "", "kecil").unwrap().is_null());

        // Permintaan prompt menunggu izin, jadi dijalankan di thread lain.
        let prompt = {
            let agent = agent.clone();
            std::thread::spawn(move || {
                agent.request(
                    "session/prompt",
                    json!({ "sessionId": "uji", "prompt": [{ "type": "text", "text": "hai" }] }),
                    Duration::from_secs(5),
                )
            })
        };

        let chunk = events.wait_for(3000, |v| v["kind"] == "update" && v["params"]["update"]["sessionUpdate"] == "agent_message_chunk");
        assert_eq!(chunk.unwrap()["params"]["update"]["content"]["text"], "halo");
        assert!(events.wait_for(3000, |v| v["params"]["update"]["sessionUpdate"] == "tool_call").is_some());

        let permission = events.wait_for(3000, |v| v["kind"] == "permission").expect("izin tidak diminta");
        let request_id = permission["requestId"].clone();
        assert_eq!(request_id, "izin-7");
        assert_eq!(permission["params"]["options"][0]["optionId"], "allow-once");
        agent
            .send(json!({ "jsonrpc": "2.0", "id": request_id, "result": { "outcome": { "outcome": "selected", "optionId": "allow-once" } } }))
            .unwrap();

        let result = prompt.join().unwrap().unwrap();
        assert_eq!(result["stopReason"], "end_turn");

        // Permintaan yang tidak didukung harus dijawab error, bukan menggantung.
        agent.send(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "uji" } })).unwrap();
        agent.stop();
        // stdout baru tertutup setelah turunannya ikut berhenti -> event exit.
        assert!(events.wait_for(3000, |v| v["kind"] == "exit").is_some());
        let child: i32 = std::fs::read_to_string(dir.join("anak.pid")).unwrap().trim().parse().unwrap();
        let stat = std::fs::read_to_string(format!("/proc/{child}/stat")).unwrap_or_default();
        assert!(stat.is_empty() || stat.contains(") Z "), "proses turunan masih hidup: {stat}");
        // Setelah berhenti, permintaan langsung gagal.
        assert!(agent.request("session/prompt", json!({}), Duration::from_secs(5)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::io::stdout().flush();
    }
    #[test]
    fn stopping_one_thread_keeps_the_other_session_alive() {
        let registry = Acp::default();
        let dir = std::env::temp_dir().join(format!("vanta-threads-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Setiap agent palsu menulis anak.pid di folder kerjanya sendiri.
        let mut clients = Vec::new();
        for run in [1, 2] {
            let cwd = dir.join(run.to_string());
            std::fs::create_dir_all(&cwd).unwrap();
            std::fs::write(cwd.join("fake.sh"), FAKE).unwrap();
            let path = cwd.to_str().unwrap();
            let agent = registry.start(run, Collector::default(), "bash fake.sh", path, &HashMap::new(), None).unwrap();
            handshake(&agent, path, path, None).unwrap();
            clients.push(agent);
        }
        assert!(registry.start(2, Collector::default(), "bash fake.sh", "/", &HashMap::new(), None).is_err());
        registry.stop(1);
        assert!(registry.current(1).is_err());
        let survivor = registry.current(2).unwrap();
        assert!(Arc::ptr_eq(&survivor, &clients[1]));
        assert_eq!(set_option(&survivor, "model", "besar").unwrap()[0]["currentValue"], "besar");
        registry.stop(2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn folder_kerja_selalu_absolut() {
        let home = dirs::home_dir().unwrap().to_string_lossy().into_owned();
        for cwd in ["", " ", "~", "~/"] {
            assert_eq!(workdir(cwd).unwrap(), home);
        }
        assert_eq!(workdir("/").unwrap(), "/");
        assert!(workdir("~/tidak-ada-folder-ini").is_err());
    }

    #[test]
    fn kesalahan_agent_memuat_rincian() {
        assert_eq!(error_text(&json!({ "message": "Internal error", "data": { "details": "kuota habis" } })), "Internal error: kuota habis");
        assert_eq!(
            error_text(&json!({ "message": "Request failed", "data": { "error": { "code": "insufficient_quota" } } })),
            "[ACP_QUOTA_EXHAUSTED] Request failed"
        );
        assert_eq!(error_text(&json!({ "code": 429, "message": "Rate limited" })), "Rate limited");
        assert!(error_text(&json!({ "code": -32000, "message": "Authentication required" })).contains('\n'));
    }

    #[test]
    fn claude_usage_converts_percent_and_reset_time() {
        let reply = json!({"subtype":"success","response":{"rate_limits_available":true,
            "rate_limits":{"five_hour":{"utilization":1,"resets_at":"1970-01-01T00:02:03Z"},"seven_day":null}}});
        assert_eq!(claude_usage_windows(&reply).unwrap(), json!({"five_hour":{"utilization":0.01,"resetsAt":123}}));
        assert_eq!(claude_usage_windows(&json!({"subtype":"success","response":{"rate_limits_available":false}})).unwrap(), json!({}));
        assert!(claude_usage_windows(&json!({"subtype":"error"})).is_err());
    }

    #[test]
    fn codex_quota_parses_live_response() {
        let limits = json!({"primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":123},
                            "secondary":{"usedPercent":50,"windowDurationMins":10080}});
        assert_eq!(codex_live_windows(&limits).unwrap(), json!([
            {"label":"5h","remaining":0.75,"resets":123}, {"label":"7d","remaining":0.5,"resets":null}
        ]));
        assert!(codex_live_windows(&Value::Null).is_err());
    }

    #[test]
    fn codex_quota_reads_recent_and_older_events() {
        let event = |used_percent| json!({ "payload": {
            "type": "token_count",
            "rate_limits": { "limit_id": "codex", "primary": { "used_percent": used_percent } },
        } });
        let older = event(12);
        let newer = event(23);
        let large_line = json!({ "payload": { "type": "output", "text": "é".repeat(CODEX_LOG_TAIL) } });
        let log = format!("{older}\n{large_line}\n{newer}\n{{incomplete");
        let limits = read_codex_rate_limits(io::Cursor::new(log)).unwrap().unwrap();
        assert_eq!(limits["primary"]["used_percent"], 23);

        let log = format!("{newer}\n{{invalid\n{older}\n{large_line}\n");
        let limits = read_codex_rate_limits(io::Cursor::new(log)).unwrap().unwrap();
        assert_eq!(limits["primary"]["used_percent"], 12);
    }

    #[test]
    fn kuota_agy_mengembalikan_stderr_saat_perlu_verifikasi() {
        let stderr = b"Error: Eligibility check failed.\nhttps://accounts.google.com/v3/signin/continue?plt=abc\n";
        let err = parse_agy_quota(b"", stderr).unwrap_err();
        assert!(err.contains("Eligibility check failed"));
        assert!(err.contains("https://accounts.google.com/v3/signin/continue?plt=abc"));
        let ok = parse_agy_quota(
            br#"{"command":{"data":{"groups":[{"name":"Gemini","buckets":[{"window":"weekly","remaining_fraction":0.5,"reset_time":"2026-12-12T00:00:00Z"}]}]}}}"#,
            b"",
        )
        .unwrap();
        assert_eq!(ok[0]["label"], "Gemini · weekly");
    }

    #[test]
    fn skill_frontmatter_reads_quoted_multiline_and_symlinks() {
        let (n1, d1) = parse_skill_frontmatter(
            "---\nname: \"brainstorming\"\ndescription: 'Explore \"intent\" before coding'\n---\n# Body\n",
            "fallback",
        );
        assert_eq!(n1, "brainstorming");
        assert_eq!(d1, "Explore \"intent\" before coding");

        let (n2, d2) = parse_skill_frontmatter(
            "---\nname: caveman\ndescription: >-\n  First line\n  second line.\nallowed-tools: Read\n---\n",
            "fallback",
        );
        assert_eq!(n2, "caveman");
        assert_eq!(d2, "First line second line.");

        let (n3, d3) = parse_skill_frontmatter("# No frontmatter\n", "my-skill");
        assert_eq!(n3, "my-skill");
        assert_eq!(d3, "");

        let root = std::env::temp_dir().join(format!("vanta-skills-{}", std::process::id()));
        let dir = root.join("skills");
        let alpha = dir.join("alpha");
        let target = root.join("external-beta");
        std::fs::create_dir_all(&alpha).unwrap();
        std::fs::create_dir_all(&target).unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        std::fs::write(dir.join(".hidden/SKILL.md"), "---\nname: hidden\n---\n").unwrap();
        std::fs::write(alpha.join("SKILL.md"), "---\nname: alpha\ndescription: Alpha skill\n---\n").unwrap();
        std::fs::write(target.join("SKILL.md"), "---\nname: beta\ndescription: Beta skill\n---\n").unwrap();
        std::fs::create_dir_all(dir.join("ignored-without-md")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, dir.join("beta")).unwrap();

        let skills = read_skills_dir(&dir);
        #[cfg(unix)]
        assert_eq!(skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["alpha", "beta"]);
        #[cfg(not(unix))]
        assert_eq!(skills.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["alpha"]);
        assert_eq!(skills[0].description, "Alpha skill");
        #[cfg(unix)]
        assert_eq!(skills[1].description, "Beta skill");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn prepare_account_dir_creates_folder_and_preserves_existing_config() {
        let root = std::env::temp_dir().join(format!("vanta-acct-{}", uuid::Uuid::new_v4()));
        let default_dir = root.join(".codex");
        let default_cfg = default_dir.join("config.toml");
        std::fs::create_dir_all(&default_dir).unwrap();
        std::fs::write(&default_cfg, "model = \"gpt-5\"\n").unwrap();

        let acct_dir = root.join("codex-accounts").join("akun-2");
        prepare_account_dir(&acct_dir, Some(&default_cfg)).unwrap();
        assert!(acct_dir.is_dir());
        assert_eq!(std::fs::read_to_string(acct_dir.join("config.toml")).unwrap(), "model = \"gpt-5\"\n");

        // Existing per-account config.toml must not be overwritten.
        let custom_dir = root.join("codex-accounts").join("custom");
        std::fs::create_dir_all(&custom_dir).unwrap();
        std::fs::write(custom_dir.join("config.toml"), "model = \"custom\"\n").unwrap();
        prepare_account_dir(&custom_dir, Some(&default_cfg)).unwrap();
        assert_eq!(std::fs::read_to_string(custom_dir.join("config.toml")).unwrap(), "model = \"custom\"\n");

        // Missing default config still creates the account folder cleanly.
        let no_src_dir = root.join("codex-accounts").join("no-default");
        prepare_account_dir(&no_src_dir, Some(&root.join("missing.toml"))).unwrap();
        assert!(no_src_dir.is_dir());
        assert!(!no_src_dir.join("config.toml").exists());

        assert!(default_account_config("unknown").is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
