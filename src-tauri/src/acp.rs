//! Klien ACP (Agent Client Protocol): menjalankan agent harness (mis. `gemini --acp`) sebagai
//! subprocess dan meneruskan percakapannya ke UI lewat event `acp-event`.
//!
//! Wire format: JSON-RPC 2.0, satu pesan per baris, lewat stdin/stdout agent (lihat
//! agentclientprotocol.com/protocol/transports). Kemampuan `fs/*` dan `terminal/*` tidak
//! diiklankan, jadi bila agent tetap memintanya, jawabannya "tidak didukung".

use crate::i18n::tr;
use crate::platform;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// Kejadian untuk UI: `{run, kind: "update"|"permission"|"log"|"exit", ...}`.
const EVENT: &str = "acp-event";
/// ACP saat ini hanya punya versi protokol 1.
const PROTOCOL_VERSION: u32 = 1;
/// `initialize` bisa lama: `npx` mengunduh adapternya dulu (Claude dan Codex ratusan MB).
const INIT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// `session/new` dan ganti pengaturan harus cepat; satu giliran `session/prompt` bisa lama.
const SETUP_TIMEOUT: Duration = Duration::from_secs(60);
const PROMPT_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// State aplikasi: agent yang sedang berjalan (satu per aplikasi, seperti terminal).
#[derive(Default)]
pub struct Acp(Mutex<Option<Arc<Agent>>>);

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
}

impl Agent {
    /// Jalankan `command` di `cwd`, lalu sambungkan pipa JSON-RPC-nya.
    fn spawn<A: Notify>(app: A, command: &str, cwd: &str) -> Result<Arc<Self>, String> {
        let command = command.trim();
        if command.is_empty() {
            return Err(tr("Perintah agent masih kosong.", "The agent command is empty.").into());
        }
        let mut child = shell(command)
            .current_dir(cwd)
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
            reader.stop();
            for (_, tx) in reader.shared.pending.lock().unwrap().drain() {
                let _ = tx.send(Err(tr("Agent berhenti. Periksa log agent.", "The agent stopped. Check the agent log.").into()));
            }
            reader.shared.waiting.lock().unwrap().clear();
            reader_app.notify(json!({ "kind": "exit" }));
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
    fn stop(&self) {
        let Some(mut child) = self.child.lock().unwrap().take() else { return };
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

/// Perintah agent lewat shell user. Aplikasi yang dibuka dari menu desktop tidak membaca
/// ~/.bashrc dan sejenisnya, jadi tanpa ini program dari nvm atau Homebrew tidak ditemukan dan
/// API key di sana tidak terbaca. `exec env`: shell diganti agent, dan `KUNCI=nilai agent` bisa.
#[cfg(unix)]
fn shell(command: &str) -> Command {
    use std::os::unix::process::CommandExt;
    let shell = std::env::var_os("SHELL").filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    let mut cmd = platform::command(&shell.to_string_lossy());
    cmd.args(["-ilc", &format!("exec env {command}")]);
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
fn shell(command: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let mut cmd = platform::command("cmd");
    cmd.raw_arg(format!("/D /S /C \"{command}\""));
    cmd
}

/// Penerima kejadian: `Ui` di aplikasi, kolektor di test.
trait Notify: Send + Sync + 'static + Clone {
    fn notify(&self, payload: Value);
}

/// `run` menandai kejadian, supaya sisa kejadian agent lama tidak dikira milik agent baru.
#[derive(Clone)]
struct Ui {
    app: AppHandle,
    run: u64,
}

impl Notify for Ui {
    fn notify(&self, mut payload: Value) {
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
                agent.shared.waiting.lock().unwrap().push(id.clone());
                app.notify(
                    json!({ "kind": "permission", "requestId": id, "params": msg.get("params") }),
                );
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

fn current(state: &State<'_, Acp>) -> Result<Arc<Agent>, String> {
    state.0.lock().unwrap().clone().ok_or_else(|| tr("Agent belum berjalan.", "The agent is not running.").to_string())
}

/// Direktori kerja absolut (syarat ACP): kosong = home; `~/proyek` dan `proyek` dihitung dari home.
fn workdir(cwd: &str) -> Result<String, String> {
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

/// `initialize`, lalu buat sesi baru. Hasilnya `{agent, cwd, configOptions, models}` untuk UI.
fn handshake(agent: &Agent, dir: &str) -> Result<Value, String> {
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
    let session = agent.request("session/new", json!({ "cwd": dir, "mcpServers": [] }), SETUP_TIMEOUT)?;
    let id = session["sessionId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or(tr("Agent tidak memberi sessionId.", "The agent did not return a sessionId."))?;
    *agent.shared.session.lock().unwrap() = Some(id.to_string());
    Ok(json!({
        "agent": init["agentInfo"],
        "cwd": dir,
        "configOptions": session["configOptions"],
        "models": session["models"],
    }))
}

/// Ganti pengaturan sesi, mis. model. Hasilnya seluruh pengaturan terbaru, atau null bila agent
/// tidak mengirimnya. `id` kosong = cara lama yang hanya bisa mengganti model (mis. Gemini CLI).
fn set_option(agent: &Agent, id: &str, value: &str) -> Result<Value, String> {
    let session = agent.shared.session.lock().unwrap().clone().ok_or_else(no_session)?;
    let (method, params) = match id {
        "" => ("session/set_model", json!({ "sessionId": session, "modelId": value })),
        _ => ("session/set_config_option", json!({ "sessionId": session, "configId": id, "value": value })),
    };
    Ok(agent.request(method, params, SETUP_TIMEOUT)?["configOptions"].take())
}

#[tauri::command]
pub async fn acp_set_option(state: State<'_, Acp>, id: String, value: String) -> Result<Value, String> {
    let agent = current(&state)?;
    tauri::async_runtime::spawn_blocking(move || set_option(&agent, &id, &value))
        .await
        .map_err(|e| e.to_string())?
}

/// Mulai agent dan sesinya, menggantikan yang sedang berjalan. `run` = nomor dari UI untuk `Ui`.
#[tauri::command]
pub async fn acp_start(
    app: AppHandle,
    state: State<'_, Acp>,
    run: u64,
    command: String,
    cwd: String,
) -> Result<Value, String> {
    acp_stop(state.clone());
    let dir = workdir(&cwd)?;
    let agent = Agent::spawn(Ui { app, run }, &command, &dir)?;
    // Dicatat sebelum handshake, supaya bisa dihentikan selagi masih menyambung.
    let old = state.0.lock().unwrap().replace(agent.clone());
    if let Some(old) = old {
        old.stop();
    }
    tauri::async_runtime::spawn_blocking(move || handshake(&agent, &dir).inspect_err(|_| agent.stop()))
        .await
        .map_err(|e| e.to_string())?
}

/// Kirim satu giliran percakapan; selesai saat agent mengembalikan `stopReason`.
#[tauri::command]
pub async fn acp_prompt(state: State<'_, Acp>, text: String) -> Result<Value, String> {
    let agent = current(&state)?;
    let session = agent.shared.session.lock().unwrap().clone().ok_or_else(no_session)?;
    tauri::async_runtime::spawn_blocking(move || {
        agent.request(
            "session/prompt",
            json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] }),
            PROMPT_TIMEOUT,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Batalkan giliran yang sedang berjalan (notifikasi, bukan permintaan).
#[tauri::command]
pub fn acp_cancel(state: State<'_, Acp>) -> Result<(), String> {
    let agent = current(&state)?;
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

/// Jawab `session/request_permission`. `option_id` kosong = tolak/batalkan.
#[tauri::command]
pub fn acp_permission(state: State<'_, Acp>, request_id: Value, option_id: Option<String>) -> Result<(), String> {
    let agent = current(&state)?;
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
pub fn acp_stop(state: State<'_, Acp>) {
    if let Some(agent) = state.0.lock().unwrap().take() {
        agent.stop();
    }
}

/// Dipanggil saat halaman dimuat ulang atau aplikasi keluar: tidak ada UI lagi yang bisa
/// menjawab izin.
pub fn stop_all(app: &AppHandle) {
    if let Some(acp) = app.try_state::<Acp>() {
        if let Some(agent) = acp.0.lock().unwrap().take() {
            agent.stop();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::Mutex as StdMutex;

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
        let agent = Agent::spawn(events.clone(), script.to_str().unwrap(), dir.to_str().unwrap()).unwrap();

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
        assert!(error_text(&json!({ "code": -32000, "message": "Authentication required" })).contains('\n'));
    }
}
