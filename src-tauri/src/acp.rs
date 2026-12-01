//! Klien ACP (Agent Client Protocol): menjalankan agent harness (mis. `gemini --acp`) sebagai
//! subprocess dan meneruskan percakapannya ke UI lewat event `acp-event`.
//!
//! Wire format: JSON-RPC 2.0, satu pesan per baris, lewat stdin/stdout agent (lihat
//! agentclientprotocol.com/protocol/transports). Kemampuan `fs/*` dan `terminal/*` tidak
//! diiklankan, jadi bila agent tetap memintanya, jawabannya "tidak didukung".

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// Kejadian untuk UI: `{kind: "update"|"permission"|"log"|"exit", ...}`.
const EVENT: &str = "acp-event";
/// ACP saat ini hanya punya versi protokol 1.
const PROTOCOL_VERSION: u32 = 1;
/// `initialize` dan `session/new` harus cepat; satu giliran `session/prompt` bisa lama.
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
    /// id `session/request_permission` dari agent yang belum dijawab user.
    waiting: Mutex<HashSet<Id>>,
    /// Sesi aktif (dibuat lewat `session/new`).
    session: Mutex<Option<String>>,
}

struct Agent {
    child: Mutex<Child>,
    stdin: Mutex<ChildStdin>,
    next_id: AtomicU64,
    shared: Arc<Shared>,
}

impl Agent {
    /// Jalankan `command` (dipisah spasi) di `cwd`, lalu sambungkan pipa JSON-RPC-nya.
    fn spawn<A: Notify>(app: A, command: &str, cwd: &str) -> Result<Arc<Self>, String> {
        let mut parts = command.split_whitespace();
        let program = parts.next().ok_or("perintah agent masih kosong")?;
        let mut child = Command::new(program)
            .args(parts)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{program}: {e}"))?;
        let stdin = child.stdin.take().ok_or("stdin agent tidak tersedia")?;
        let stdout = child.stdout.take().ok_or("stdout agent tidak tersedia")?;
        let stderr = child.stderr.take();
        let shared = Arc::new(Shared::default());
        let agent = Arc::new(Self {
            child: Mutex::new(child),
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
            for (_, tx) in reader.shared.pending.lock().unwrap().drain() {
                let _ = tx.send(Err("agent berhenti".into()));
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
                Err(format!("{method}: agent tidak menjawab"))
            }
        }
    }

    fn stop(&self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn emit(app: &AppHandle, payload: Value) {
    let _ = app.emit(EVENT, payload);
}

/// Penerima kejadian: `AppHandle` di aplikasi, kolektor di test.
pub trait Notify: Send + Sync + 'static + Clone {
    fn notify(&self, payload: Value);
}

impl Notify for AppHandle {
    fn notify(&self, payload: Value) {
        emit(self, payload);
    }
}

/// Bagian pesan yang masuk: jawaban untuk kita, permintaan agent, atau notifikasi.
fn dispatch<A: Notify>(agent: &Agent, app: &A, msg: Value) {
    let id = msg.get("id").and_then(Value::as_u64);
    let method = msg.get("method").and_then(Value::as_str);

    match (id, method) {
        // Jawaban untuk permintaan kita.
        (Some(id), None) => {
            let Some(tx) = agent.shared.pending.lock().unwrap().remove(&id) else { return };
            let reply = match msg.get("error") {
                Some(err) => Err(err
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("agent mengembalikan kesalahan")
                    .to_string()),
                None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = tx.send(reply);
        }
        // Permintaan dari agent. Yang kita dukung hanya izin tool call.
        (Some(id), Some(method)) => {
            if method == "session/request_permission" {
                agent.shared.waiting.lock().unwrap().insert(id);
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

fn current(state: &State<'_, Acp>) -> Result<Arc<Agent>, String> {
    state.0.lock().unwrap().clone().ok_or_else(|| "agent belum berjalan".to_string())
}

/// Direktori kerja: `cwd` dari UI, atau home user bila kosong.
fn workdir(cwd: &str) -> String {
    if !cwd.trim().is_empty() {
        return cwd.trim().to_string();
    }
    dirs::home_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into())
}

/// Mulai agent, `initialize`, lalu buat sesi baru. Mengembalikan `{sessionId, agent}`.
#[tauri::command]
pub async fn acp_start(
    app: AppHandle,
    state: State<'_, Acp>,
    command: String,
    cwd: String,
) -> Result<Value, String> {
    if let Some(old) = state.0.lock().unwrap().take() {
        old.stop();
    }
    let dir = workdir(&cwd);
    let (agent, info) = tauri::async_runtime::spawn_blocking(move || -> Result<(Arc<Agent>, Value), String> {
        let agent = Agent::spawn(app, &command, &dir)?;
        let init = match agent.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                // Tidak ada fs/terminal: agent memakai tool miliknya sendiri.
                "clientCapabilities": {
                    "fs": { "readTextFile": false, "writeTextFile": false },
                    "terminal": false
                }
            }),
            SETUP_TIMEOUT,
        ) {
            Ok(v) => v,
            Err(e) => {
                agent.stop();
                return Err(e);
            }
        };
        let session = match agent.request("session/new", json!({ "cwd": dir, "mcpServers": [] }), SETUP_TIMEOUT) {
            Ok(v) => v,
            Err(e) => {
                agent.stop();
                return Err(e);
            }
        };
        let id = session.get("sessionId").and_then(Value::as_str).unwrap_or_default().to_string();
        if id.is_empty() {
            agent.stop();
            return Err("agent tidak memberi sessionId".into());
        }
        *agent.shared.session.lock().unwrap() = Some(id.clone());
        Ok((agent, json!({ "sessionId": id, "agent": init })))
    })
    .await
    .map_err(|e| e.to_string())??;
    *state.0.lock().unwrap() = Some(agent);
    Ok(info)
}

/// Kirim satu giliran percakapan; selesai saat agent mengembalikan `stopReason`.
#[tauri::command]
pub async fn acp_prompt(state: State<'_, Acp>, text: String) -> Result<Value, String> {
    let agent = current(&state)?;
    let session = agent.shared.session.lock().unwrap().clone().ok_or("sesi belum dibuat")?;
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
    let session = agent.shared.session.lock().unwrap().clone().ok_or("sesi belum dibuat")?;
    for id in agent.shared.waiting.lock().unwrap().drain() {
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
pub fn acp_permission(state: State<'_, Acp>, request_id: u64, option_id: Option<String>) -> Result<(), String> {
    let agent = current(&state)?;
    if !agent.shared.waiting.lock().unwrap().remove(&request_id) {
        return Err("permintaan itu sudah dijawab".into());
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

/// Dipanggil saat halaman dimuat ulang: tidak ada UI lagi yang bisa menjawab izin.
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
    const FAKE: &str = r#"#!/bin/sh
prompt_id=""
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id" ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"uji"}}\n' "$id" ;;
    *'"method":"session/prompt"'*)
      prompt_id=$id
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"uji","update":{"sessionUpdate":"agent_message_chunk","messageId":"m1","content":{"type":"text","text":"halo"}}}}\n'
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"uji","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"Baca file","kind":"read","status":"pending"}}}\n'
      printf '{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"uji","toolCall":{"toolCallId":"c1"},"options":[{"optionId":"allow-once","name":"Allow once","kind":"allow_once"}]}}\n' ;;
    *'"id":7'*)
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

        let init = agent.request("initialize", json!({ "protocolVersion": 1 }), Duration::from_secs(5)).unwrap();
        assert_eq!(init["protocolVersion"], 1);

        let session = agent.request("session/new", json!({ "cwd": dir, "mcpServers": [] }), Duration::from_secs(5)).unwrap();
        assert_eq!(session["sessionId"], "uji");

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
        let request_id = permission["requestId"].as_u64().unwrap();
        assert_eq!(permission["params"]["options"][0]["optionId"], "allow-once");
        agent
            .send(json!({ "jsonrpc": "2.0", "id": request_id, "result": { "outcome": { "outcome": "selected", "optionId": "allow-once" } } }))
            .unwrap();

        let result = prompt.join().unwrap().unwrap();
        assert_eq!(result["stopReason"], "end_turn");

        // Permintaan yang tidak didukung harus dijawab error, bukan menggantung.
        agent.send(json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": { "sessionId": "uji" } })).unwrap();
        agent.stop();
        // stdout tertutup -> event exit.
        assert!(events.wait_for(3000, |v| v["kind"] == "exit").is_some());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::io::stdout().flush();
    }
}
