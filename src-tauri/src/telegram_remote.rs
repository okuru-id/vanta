//! Outbound-only Bot API polling. No webhook, listening port, pairing, or general-purpose IPC.
use crate::remote_http::Action;
use reqwest::{Client, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{sync::oneshot, task::JoinHandle};
use uuid::Uuid;
use zeroize::Zeroizing;

type Dispatch = Arc<dyn Fn(String, Action) -> bool + Send + Sync>;
const HELP: &str = "Vanta · Akses Telegram\n/threads — daftar thread yang dibagikan\n/read 1 — lihat status dan pesan terakhir\n/reply 1 pesan — balas agent aktif (jika diizinkan)\n/read juga menampilkan kode persetujuan atau penghentian bila tersedia.";
const REPLY_LIMIT: usize = 3500;
const TICKET_TTL: Duration = Duration::from_secs(4);
const DECISION_TTL: Duration = Duration::from_secs(120);
const MAX_BODY: usize = 512_000;

#[derive(Clone, Default)]
pub struct TelegramRemote(Arc<Mutex<Control>>);
#[derive(Default)]
struct Control {
    generation: u64,
    run: Option<Running>,
    error: Option<&'static str>,
}
struct Running {
    name: String,
    id: Uuid,
    poller: JoinHandle<()>,
    ticket: Option<Ticket>,
}
struct Ticket {
    id: String,
    claimed: bool,
    result: oneshot::Sender<Value>,
}
#[derive(Serialize)]
pub struct BotStatus {
    enabled: bool,
    username: Option<String>,
    error: Option<&'static str>,
}
struct Bot {
    client: Client,
    token: Zeroizing<String>,
    owner: i64,
}

#[derive(Deserialize)]
struct Api<T> {
    ok: bool,
    result: Option<T>,
}
#[derive(Deserialize)]
struct BotUser {
    is_bot: bool,
    username: String,
}
#[derive(Deserialize)]
struct Update {
    update_id: i64,
    message: Option<Message>,
}
#[derive(Deserialize)]
struct Message {
    date: u64,
    chat: Chat,
    from: Option<User>,
    text: Option<String>,
    forward_origin: Option<Value>,
    via_bot: Option<Value>,
    sender_chat: Option<Value>,
}
#[derive(Deserialize)]
struct Chat {
    id: i64,
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize)]
struct User {
    id: i64,
    is_bot: bool,
}
impl Message {
    fn owner_command(&self, owner: i64, now: u64, start: u64) -> Option<&str> {
        if self.chat.kind != "private" || self.chat.id != owner
            || !self.from.as_ref().is_some_and(|sender| sender.id == owner && !sender.is_bot)
            || self.forward_origin.is_some() || self.via_bot.is_some() || self.sender_chat.is_some()
            || self.date < start || now.saturating_sub(self.date) > 120 || self.date > now + 5 {
            return None;
        }
        self.text.as_deref().filter(|text| text.len() <= 16_384)
    }
}
fn unix_secs() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }
fn valid_token(token: &str) -> bool {
    token.len() <= 110 && token.split_once(':').is_some_and(|(id, key)| {
        (5..=20).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_digit()) &&
        (20..=80).contains(&key.len()) && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    })
}
impl Bot {
    fn new(token: String, owner: i64) -> Result<Self, &'static str> {
        let token = Zeroizing::new(token);
        if !valid_token(token.as_str()) { return Err("Format token bot tidak valid."); }
        if !(1..(1i64 << 52)).contains(&owner) { return Err("Telegram User ID tidak valid."); }
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder().no_proxy().https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(38))
            .build().map_err(|_| "Klien Telegram tidak dapat dimulai.")?;
        Ok(Self { client, token, owner })
    }
    async fn api<T: DeserializeOwned>(&self, method: &'static str, body: Value) -> Result<T, &'static str> {
        // Never surface reqwest errors, URL, Telegram payloads, or server diagnostics containing the token.
        let mut response = self.client.post(format!("https://api.telegram.org/bot{}/{method}", self.token.as_str()))
            .json(&body).send().await.map_err(|_| "Telegram tidak dapat dihubungi.")?;
        match response.status() {
            StatusCode::OK => {},
            StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND => return Err("Token bot ditolak Telegram."),
            StatusCode::CONFLICT => return Err("Bot sudah dipakai polling di tempat lain atau masih memakai webhook."),
            StatusCode::TOO_MANY_REQUESTS => return Err("Telegram membatasi permintaan untuk sementara."),
            _ => return Err("Telegram menolak permintaan bot."),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "Respons Telegram tidak lengkap.")? {
            if bytes.len() + chunk.len() > MAX_BODY { return Err("Respons Telegram terlalu besar."); }
            bytes.extend_from_slice(&chunk);
        }
        let api: Api<T> = serde_json::from_slice(&bytes).map_err(|_| "Respons Telegram tidak valid.")?;
        api.result.filter(|_| api.ok).ok_or("Telegram menolak permintaan bot.")
    }
    async fn updates(&self, offset: i64, wait: u32) -> Result<Vec<Update>, &'static str> {
        self.api("getUpdates", json!({ "offset":offset, "timeout":wait, "limit":16, "allowed_updates":["message"] })).await
    }
    async fn send(&self, text: &str) -> Result<(), &'static str> {
        let _: Value = self.api("sendMessage", json!({
            "chat_id": self.owner, "text": clipped(text, REPLY_LIMIT),
            "protect_content": true, "link_preview_options": { "is_disabled": true }
        })).await?;
        Ok(())
    }
}

impl TelegramRemote {
    pub async fn start(&self, token: String, owner: i64, ready: impl Fn() -> Result<(), String>, dispatch: Dispatch) -> Result<(), String> {
        // Stop, reload, or lock must also invalidate an in-flight connection attempt.
        let generation = {
            let control = self.0.lock().unwrap();
            ready()?;
            if control.run.is_some() { return Err("Bot Telegram sudah aktif.".into()); }
            control.generation
        };
        let bot = Bot::new(token, owner)?;
        let user: BotUser = bot.api("getMe", json!({})).await?;
        if !user.is_bot || user.username.is_empty() || user.username.len() > 64 ||
            !user.username.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return Err("Identitas bot tidak valid.".into());
        }
        // Never execute queued commands from before enabling Vanta.
        let boot = bot.updates(-1, 0).await?;
        let offset = boot.iter().map(|u| u.update_id.saturating_add(1)).max().unwrap_or(0);
        let start = unix_secs().saturating_add(1);
        let mut control = self.0.lock().unwrap();
        if control.generation != generation { return Err("Aktivasi bot dibatalkan.".into()); }
        ready()?;
        if control.run.is_some() { return Err("Bot Telegram sudah aktif.".into()); }
        let id = Uuid::new_v4();
        let poller = tokio::spawn(self.clone().poll(bot, user.username.clone(), id, offset, start, dispatch));
        control.error = None;
        control.run = Some(Running { name: user.username, id, poller, ticket: None });
        Ok(())
    }
    pub fn disable(&self) {
        let mut control = self.0.lock().unwrap();
        control.generation = control.generation.wrapping_add(1);
        if let Some(old) = control.run.take() { old.poller.abort(); }
        control.error = None;
    }
    pub fn status(&self) -> BotStatus {
        let control = self.0.lock().unwrap();
        BotStatus { enabled: control.run.is_some(), username: control.run.as_ref().map(|r| r.name.clone()), error: control.error }
    }
    fn set_error(&self, id: Uuid, error: Option<&'static str>) {
        let mut control = self.0.lock().unwrap();
        if control.run.as_ref().is_some_and(|r| r.id == id) { control.error = error; }
    }
    pub fn claim(&self, id: &str) -> bool {
        let mut control = self.0.lock().unwrap();
        let Some(ticket) = control.run.as_mut().and_then(|r| r.ticket.as_mut()).filter(|t| t.id == id) else { return false; };
        if ticket.claimed { return false; }
        ticket.claimed = true;
        true
    }
    pub fn complete(&self, id: &str, result: Value) {
        let mut control = self.0.lock().unwrap();
        if let Some(run) = control.run.as_mut() {
            if run.ticket.as_ref().is_some_and(|t| t.id == id && t.claimed) {
                if let Some(ticket) = run.ticket.take() { let _ = ticket.result.send(result); }
            }
        }
    }
    async fn request(&self, run_id: Uuid, action: Action, dispatch: &Dispatch) -> Result<Value, &'static str> {
        if !action.valid() { return Err("Format perintah tidak valid."); }
        let id = Uuid::new_v4().to_string();
        let (result, rx) = oneshot::channel();
        {
            let mut control = self.0.lock().unwrap();
            let run = control.run.as_mut().filter(|r| r.id == run_id).ok_or("Akses Telegram tidak aktif.")?;
            run.ticket = Some(Ticket { id: id.clone(), result, claimed: false });
        }
        let result = if dispatch(id, action) { tokio::time::timeout(TICKET_TTL, rx).await.ok().and_then(Result::ok) } else { None };
        if let Some(run) = self.0.lock().unwrap().run.as_mut().filter(|r| r.id == run_id) { run.ticket = None; }
        result.ok_or("Panel agent tidak merespons. Periksa Vanta lalu coba lagi.")
    }
    async fn poll(self, bot: Bot, username: String, id: Uuid, mut offset: i64, start: u64, dispatch: Dispatch) {
        let mut view = BotView::default();
        let mut retry = 1;
        loop {
            let mut updates = match bot.updates(offset, 25).await {
                Ok(updates) => { retry = 1; self.set_error(id, None); updates }
                Err(error) => {
                    self.set_error(id, Some(error));
                    tokio::time::sleep(Duration::from_secs(retry)).await;
                    retry = (retry * 2).min(60);
                    continue;
                }
            };
            updates.sort_by_key(|u| u.update_id);
            for update in updates {
                if update.update_id < offset { continue; }
                offset = update.update_id.saturating_add(1);
                let Some(text) = update.message.as_ref().and_then(|m| m.owner_command(bot.owner, unix_secs(), start)) else { continue; };
                let out = self.execute(&mut view, id, &dispatch, &username, text).await;
                if let Some(text) = out {
                    if let Err(error) = bot.send(&text).await { self.set_error(id, Some(error)); }
                    // No burst of API sends while draining an authorized queue.
                    tokio::time::sleep(Duration::from_millis(1050)).await;
                }
            }
        }
    }
    async fn execute(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, username: &str, text: &str) -> Option<String> {
        let (command, rest) = text.trim().split_once(char::is_whitespace).unwrap_or((text.trim(), ""));
        let command = match command.split_once('@') {
            Some((name, target)) if target.eq_ignore_ascii_case(username) => name,
            Some(_) => return None,
            None => command,
        };
        let rest = rest.trim();
        let (action, read_thread) = match command {
            "/start" | "/help" => return Some(HELP.into()),
            "/threads" if rest.is_empty() => (Action::List, None),
            "/read" => {
                let Some(thread) = view.resolve(rest) else { return Some("Nomor thread tidak dikenal. Jalankan /threads.".into()); };
                (Action::Read { thread: thread.clone() }, Some(thread))
            }
            "/reply" => {
                let Some((alias, text)) = rest.split_once(char::is_whitespace) else { return Some("Gunakan /reply nomor pesan.".into()); };
                let Some(thread) = view.resolve(alias) else { return Some("Nomor thread tidak dikenal. Jalankan /threads.".into()); };
                (Action::Reply { thread, text: text.trim().to_string() }, None)
            }
            "/approve" | "/reject" | "/cancel" => {
                let Some(action) = view.take_decision(command, rest) else { return Some("Kode tidak berlaku. Buka /read lagi untuk meninjau aksi terbaru.".into()); };
                (action, None)
            }
            _ if command.starts_with('/') => return Some(HELP.into()),
            _ => return None,
        };
        let list = matches!(action, Action::List);
        match self.request(id, action, dispatch).await {
            Err(error) => Some(error.into()),
            Ok(value) if value["error"].is_string() => value["error"].as_str().map(|s| clipped(s, 240)),
            Ok(value) if list => Some(view.list(&value)),
            Ok(value) => match read_thread {
                Some(thread) => Some(view.read(&thread, rest, &value)),
                None => Some("Permintaan diterima oleh Vanta.".into()),
            },
        }
    }
}

fn clipped(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let mut out: String = chars.by_ref().take(max.saturating_sub(1)).collect();
    if let Some(c) = chars.next() {
        out.push(if chars.next().is_some() { '…' } else { c });
    }
    out
}
fn field<'a>(obj: &'a Value, key: &str) -> &'a str { obj[key].as_str().unwrap_or("") }

#[derive(Default)]
struct BotView {
    // Aliases are never recycled during an activation, so an old /reply cannot target a different thread.
    next_alias: u64,
    aliases: HashMap<String, u64>,
    decisions: HashMap<String, Decision>,
}
enum Kind { Delegation(String), Cancel(String) }
struct Decision { thread: String, kind: Kind, expires: Instant }
impl BotView {
    fn resolve(&self, value: &str) -> Option<String> {
        let alias = value.parse::<u64>().ok()?;
        self.aliases.iter().find(|(_, id)| **id == alias).map(|(thread, _)| thread.clone())
    }
    fn list(&mut self, value: &Value) -> String {
        let Some(threads) = value["threads"].as_array() else { return "Belum ada thread dibagikan.".into(); };
        self.aliases.retain(|id, _| threads.iter().any(|entry| field(entry, "id") == id));
        if threads.is_empty() { return "Belum ada thread dibagikan ke Telegram. Pilih thread di Vanta.".into(); }
        let mut result = String::from("Thread dibagikan · gunakan /read nomor\n");
        for entry in threads.iter().take(30) {
            let id = self.aliases.entry(field(entry, "id").to_string()).or_insert_with(|| { self.next_alias += 1; self.next_alias });
            result.push_str(&format!("\n{id}. {} · {}", clipped(field(entry, "title"), 68), clipped(field(entry, "status"), 36)));
        }
        result
    }
    fn issue(&mut self, thread: &str, kind: Kind) -> String {
        let now = Instant::now();
        self.decisions.retain(|_, d| d.expires > now);
        if self.decisions.len() >= 32 {
            self.decisions.clear();
        }
        let code = Uuid::new_v4().simple().to_string()[..12].to_string();
        self.decisions.insert(code.clone(), Decision { thread: thread.to_owned(), kind, expires: now + DECISION_TTL });
        code
    }
    fn take_decision(&mut self, command: &str, code: &str) -> Option<Action> {
        let d = self.decisions.get(code)?;
        if d.expires <= Instant::now() { return None; }
        let action = match (&d.kind, command) {
            (Kind::Delegation(proposal), "/approve") => Action::Approve { thread: d.thread.clone(), proposal: proposal.clone() },
            (Kind::Delegation(proposal), "/reject") => Action::Reject { thread: d.thread.clone(), proposal: proposal.clone() },
            (Kind::Cancel(operation), "/cancel") => Action::Cancel { thread: d.thread.clone(), operation: operation.clone() },
            _ => return None,
        };
        self.decisions.remove(code);
        Some(action)
    }
    fn read(&mut self, thread: &str, alias: &str, value: &Value) -> String {
        let mut out = format!("{}\nStatus: {}\n", clipped(field(value, "title"), 160), clipped(field(value, "status"), 60));
        if value["canReply"].as_bool() == Some(true) {
            out.push_str(&format!("Balas: /reply {alias} pesan\n"));
        }
        if let Some(operation) = value["cancelId"].as_str() {
            out.push_str(&format!("Hentikan tugas ini: /cancel {}\n", self.issue(thread, Kind::Cancel(operation.into()))));
        }
        if let Some(workers) = value["workers"].as_array() {
            for worker in workers.iter().take(8) {
                out.push_str(&format!("• {} · {}\n", clipped(field(worker,"name"), 38), clipped(field(worker,"status"), 30)));
            }
        }
        if let Some(tasks) = value["proposal"]["tasks"].as_array().filter(|t| !t.is_empty()) {
            let mut preview = String::new();
            for task in tasks {
                preview.push_str(&format!("\n{}: {}\n", field(task,"worker"), field(task,"task")));
            }
            if out.chars().count() + preview.chars().count() + 320 <= REPLY_LIMIT {
                let proposal = field(&value["proposal"], "id");
                if !proposal.is_empty() {
                    // Only issue the code if every task fits; the sensitive action stays bound to its desktop snapshot.
                    let code = self.issue(thread, Kind::Delegation(proposal.into()));
                    out.push_str(&format!("\nUsulan delegasi:{preview}\nSetujui: /approve {code}\nTolak: /reject {code}\nKode aksi berlaku 2 menit.\n"));
                }
            } else { out.push_str("\nUsulan terlalu panjang. Tinjau lengkap di Vanta desktop.\n"); }
        }
        if let Some(messages) = value["messages"].as_array() {
            let remaining = REPLY_LIMIT.saturating_sub(out.chars().count() + 30);
            if !messages.is_empty() && remaining > 180 {
                out.push_str("\nPesan terakhir:\n");
                let cap = (remaining / messages.len().min(3)).saturating_sub(18).min(620);
                for item in messages.iter().skip(messages.len().saturating_sub(3)) {
                    let role = if field(item,"role") == "user" { "Kamu" } else { "Agent" };
                    out.push_str(&format!("{role}: {}\n", clipped(field(item,"text"), cap)));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_message(chat: &str, chat_id: i64, sender_id: i64, when: u64) -> Message {
        serde_json::from_value(json!({
            "date": when, "chat": { "id": chat_id, "type":chat },
            "from": { "id":sender_id, "is_bot":false }, "text":"/threads"
        })).unwrap()
    }

    #[test]
    fn configured_owner_only_in_direct_fresh_private_chat() {
        assert_eq!(sample_message("private", 42, 42, 130).owner_command(42, 140, 100), Some("/threads"));
        for message in [
            sample_message("private", 43, 43, 130),
            sample_message("private", 42, 43, 130),
            sample_message("group", 42, 42, 130),
            sample_message("private", 42, 42, 99),
            sample_message("private", 42, 42, 150),
        ] { assert!(message.owner_command(42, 140, 100).is_none()); }
        let mut forwarded = sample_message("private", 42, 42, 130);
        forwarded.forward_origin = Some(json!({"type":"hidden_user"}));
        assert!(forwarded.owner_command(42, 140, 100).is_none());
    }

    #[test]
    fn aliases_never_retarget_and_approval_requires_full_preview() {
        let mut view = BotView::default();
        view.list(&json!({"threads":[{"id":"first"}]}));
        assert_eq!(view.resolve("1").as_deref(), Some("first"));
        view.list(&json!({"threads":[{"id":"second"}]}));
        assert_eq!(view.resolve("1"), None);
        assert_eq!(view.resolve("2").as_deref(), Some("second"));
        let long = view.read("second", "2", &json!({"proposal":{"id":"old-id","tasks":[{"worker":"A","task":"a".repeat(4000)}]}}));
        assert!(long.contains("Tinjau lengkap"));
        assert!(view.decisions.is_empty());
        let short = view.read("second", "2", &json!({"proposal":{"id":"current","tasks":[{"worker":"A","task":"whole task"}]}}));
        assert!(short.contains("whole task"));
        let code = view.decisions.keys().next().unwrap().clone();
        assert!(view.take_decision("/cancel", &code).is_none());
        assert!(matches!(view.take_decision("/approve", &code), Some(Action::Approve {thread, proposal}) if thread == "second" && proposal == "current"));
        assert!(view.take_decision("/reject", &code).is_none());
        let code = view.issue("second", Kind::Cancel("turn-one".into()));
        view.decisions.get_mut(&code).unwrap().expires = Instant::now();
        assert!(view.take_decision("/cancel", &code).is_none());
    }

    #[test]
    fn prevent_token_url_injection_and_bound_message_length() {
        let good = "123456789:abcdefghijklmnopqrstuvwx-ABC_123";
        assert!(valid_token(good));
        for bad in [format!("{good}/other"), format!("{good}?x=1"), format!("https:{good}"), format!("{good}#x")] {
            assert!(!valid_token(&bad));
        }
        assert_eq!(clipped("🙂🙂🙂🙂", 3), "🙂🙂…");
    }

    #[tokio::test(flavor = "current_thread")]
    async fn explicit_commands_go_to_scoped_bridge_once() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        state.0.lock().unwrap().run = Some(Running {
            name:"test_bot".into(), id, poller:tokio::spawn(std::future::pending()), ticket:None,
        });
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            assert!(!bridge.claim(&ticket));
            let v = match action {
                Action::List => json!({"threads":[{"id":"abc","title":"Shared","status":"Siap"}]}),
                Action::Read{thread} => {
                    assert_eq!(thread, "abc");
                    json!({"title":"Shared","messages":[{"role":"agent","text":"hello"}]})
                },
                Action::Reply{thread,text} => {
                    assert_eq!(thread, "abc"); assert_eq!(text,"check tests"); json!({"ok":true})
                },
                _ => panic!("unexpected action"),
            };
            bridge.complete(&ticket,v);
            true
        });
        let mut view = BotView::default();
        assert!(state.execute(&mut view, id, &mock, "test_bot", "ordinary text").await.is_none());
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads@different_bot").await.is_none());
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads").await.unwrap().contains("1. Shared"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/read 1").await.unwrap().contains("hello"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/reply 1 /shell").await.unwrap().contains("tidak valid"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/reply 1 check tests").await.unwrap().contains("diterima"));
        state.disable();
        assert!(!state.claim("previous-ticket"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads").await.unwrap().contains("tidak aktif"));
    }
}
