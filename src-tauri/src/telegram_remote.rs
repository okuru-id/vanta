//! Outbound-only Bot API polling. No webhook, listening port, pairing, or general-purpose IPC.
use crate::remote_http::Action;
use reqwest::{Client, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{sync::{mpsc, oneshot, Notify}, task::JoinHandle};
use uuid::Uuid;
use zeroize::Zeroizing;

type Dispatch = Arc<dyn Fn(String, Action) -> bool + Send + Sync>;
const HELP: &str = "Vanta · Akses Telegram
Kirim pesan biasa untuk langsung mengobrol di thread aktif.
Bisa pindah langsung tanpa command, misalnya:
• \"pindah ke project vanta\"
• \"pindah ke thread 2\" atau \"buka thread login\"
• \"thread baru di project vanta\"

/threads — daftar thread per project · /threads nama
/projects — pilih project lewat tombol
/use 1 — pilih thread aktif
/agent — pilih agent, lalu pilih akun dan mode akses · model & sisa kuota
/account — pilih akun untuk agent yang sedang dipakai, lalu mode aksesnya
/model — ganti model Agent yang aktif
/new — buat thread baru · /new pesan
/status atau /read — status, pesan terakhir & tombol aksi
/stop — hentikan tugas yang sedang berjalan
/reply 1 pesan — kirim ke thread lain tanpa pindah
/approve kode · /reject kode · /cancel kode";
const BTN_THREADS: &str = "≡ Threads";
const BTN_PROJECTS: &str = "📁 Projects";
const BTN_NEW: &str = "＋ Baru";
const BTN_AGENT: &str = "🤖 Agent";
const REPLY_LIMIT: usize = 3500;
const TICKET_TTL: Duration = Duration::from_secs(4);
const DECISION_TTL: Duration = Duration::from_secs(120);
const MAX_BODY: usize = 512_000;
const MAX_PARTS: usize = 4;
const MAX_UI_BUTTONS: usize = 96;
const WORKING_TEXT: &str = "⏳ Berpikir…";
// Telegram typing status expires after about five seconds; refresh it while a turn runs.
const TYPING_INTERVAL: Duration = Duration::from_secs(4);
const NOTIFY_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Default)]
pub struct TelegramRemote(Arc<Mutex<Control>>);
#[derive(Default)]
struct Control {
    generation: u64,
    run: Option<Running>,
    error: Option<&'static str>,
}
struct PendingTurn {
    thread: String,
    placeholder: Option<i64>,
    placeholder_seq: u64,
    paused: bool,
}
enum TurnEvent {
    Progress {
        placeholder: Option<i64>,
        placeholder_seq: u64,
        text: String,
        paused: bool,
    },
    Answer {
        thread: String,
        text: String,
        placeholder: Option<i64>,
        placeholder_seq: u64,
    },
    Notify {
        text: String,
        done: oneshot::Sender<Result<(), &'static str>>,
    },
}
struct Running {
    name: String,
    id: Uuid,
    poller: JoinHandle<()>,
    ticket: Option<Ticket>,
    // A turn can outlive the short IPC ticket, but never the bot activation.
    pending: HashMap<String, PendingTurn>,
    started: Arc<Notify>,
    events: mpsc::Sender<TurnEvent>,
}
struct Ticket {
    id: String,
    claimed: bool,
    result: oneshot::Sender<Value>,
}
#[derive(Serialize)]
pub struct BotStatus {
    pub(crate) enabled: bool,
    pub(crate) username: Option<String>,
    pub(crate) error: Option<&'static str>,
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
struct SentMessage {
    message_id: i64,
}
#[derive(Deserialize)]
struct Update {
    update_id: i64,
    message: Option<Message>,
    callback_query: Option<CallbackQuery>,
}
#[derive(Deserialize)]
struct CallbackQuery {
    id: String,
    from: User,
    message: Option<CallbackMessage>,
    data: Option<String>,
}
#[derive(Deserialize)]
struct CallbackMessage {
    message_id: i64,
    chat: Chat,
    date: u64,
}
impl CallbackQuery {
    fn owner_message(&self, owner: i64, start: u64) -> Option<i64> {
        let message = self.message.as_ref()?;
        // The timestamp belongs to the original menu, not to the tap.
        (self.from.id == owner && !self.from.is_bot && message.chat.kind == "private"
            && message.chat.id == owner && message.date >= start && message.message_id > 0)
            .then_some(message.message_id)
    }
}
struct BotReply {
    text: String,
    keyboard: Option<Value>,
    pending_ticket: Option<String>,
}
impl BotReply {
    fn pending(text: String, ticket: String) -> Self {
        Self { text, keyboard: None, pending_ticket: Some(ticket) }
    }
}
impl From<&str> for BotReply {
    fn from(text: &str) -> Self { Self { text: text.into(), keyboard: None, pending_ticket: None } }
}
impl From<String> for BotReply {
    fn from(text: String) -> Self { Self { text, keyboard: None, pending_ticket: None } }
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
    async fn api_raw(&self, method: &'static str, body: Value) -> Result<Vec<u8>, (StatusCode, &'static str)> {
        // Never surface reqwest errors, URL, Telegram payloads, or server diagnostics containing the token.
        let mut response = self.client.post(format!("https://api.telegram.org/bot{}/{method}", self.token.as_str()))
            .json(&body).send().await.map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Telegram tidak dapat dihubungi."))?;
        let status = response.status();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| (status, "Respons Telegram tidak lengkap."))? {
            if bytes.len() + chunk.len() > MAX_BODY { return Err((status, "Respons Telegram terlalu besar.")); }
            bytes.extend_from_slice(&chunk);
        }
        match status {
            StatusCode::OK => Ok(bytes),
            StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND => Err((status, "Token bot ditolak Telegram.")),
            StatusCode::CONFLICT => Err((status, "Bot sudah dipakai polling di tempat lain atau masih memakai webhook.")),
            StatusCode::TOO_MANY_REQUESTS => Err((status, "Telegram membatasi permintaan untuk sementara.")),
            StatusCode::BAD_REQUEST => {
                // Benign no-op edits must not surface as an error banner; never leak Telegram's body.
                if method == "editMessageText" && is_not_modified(&bytes) {
                    Ok(Vec::new())
                } else {
                    Err((status, "Telegram menolak permintaan bot."))
                }
            }
            _ => Err((status, "Telegram menolak permintaan bot.")),
        }
    }
    async fn api<T: DeserializeOwned>(&self, method: &'static str, body: Value) -> Result<T, &'static str> {
        let bytes = self.api_raw(method, body).await.map_err(|(_, msg)| msg)?;
        let api: Api<T> = serde_json::from_slice(&bytes).map_err(|_| "Respons Telegram tidak valid.")?;
        api.result.filter(|_| api.ok).ok_or("Telegram menolak permintaan bot.")
    }
    async fn register_commands(&self) {
        let commands = json!({
            "commands": [
                { "command": "new", "description": "Mulai percakapan baru" },
                { "command": "threads", "description": "Daftar thread per project" },
                { "command": "projects", "description": "Pilih project lewat tombol" },
                { "command": "agent", "description": "Pilih agent, lalu akun dan mode akses" },
                { "command": "account", "description": "Pilih akun dan mode akses agent yang dipakai" },
                { "command": "model", "description": "Ganti model Agent yang aktif" },
                { "command": "status", "description": "Status & pesan terakhir thread aktif" },
                { "command": "stop", "description": "Hentikan tugas yang berjalan" },
                { "command": "help", "description": "Bantuan perintah" },
            ]
        });
        let _ = tokio::time::timeout(Duration::from_secs(3), self.api::<bool>("setMyCommands", commands)).await;
    }
    async fn updates(&self, offset: i64, wait: u32) -> Result<Vec<Update>, &'static str> {
        self.api("getUpdates", json!({ "offset":offset, "timeout":wait, "limit":16, "allowed_updates":["message","callback_query"] })).await
    }
    async fn acknowledge(&self, query: &CallbackQuery, note: Option<&str>) {
        let mut body = json!({"callback_query_id": query.id});
        if let Some(text) = note { body["text"] = json!(text); }
        let _ = tokio::time::timeout(Duration::from_secs(2), self.api::<bool>("answerCallbackQuery", body)).await;
    }
    async fn typing(&self) {
        // Best effort only: a failed typing ping must not surface as a bot error.
        let _ = tokio::time::timeout(Duration::from_secs(2), self.api::<bool>("sendChatAction", json!({"chat_id": self.owner, "action": "typing"}))).await;
    }
    async fn send_with_mode(&self, reply: BotReply, edit: Option<i64>, clear_inline: bool) -> Result<Option<i64>, (StatusCode, &'static str)> {
        let mut body = send_body(self.owner, &reply, edit, clear_inline);
        if let Some(message_id) = edit {
            body["message_id"] = json!(message_id);
            let bytes = self.api_raw("editMessageText", body).await?;
            if bytes.is_empty() { return Ok(Some(message_id)); }
            let api: Api<Value> = serde_json::from_slice(&bytes).map_err(|_| (StatusCode::BAD_GATEWAY, "Respons Telegram tidak valid."))?;
            if !api.ok { return Err((StatusCode::BAD_GATEWAY, "Telegram menolak permintaan bot.")); }
            Ok(Some(message_id))
        } else {
            body["protect_content"] = json!(true);
            let bytes = self.api_raw("sendMessage", body).await?;
            let api: Api<SentMessage> = serde_json::from_slice(&bytes).map_err(|_| (StatusCode::BAD_GATEWAY, "Respons Telegram tidak valid."))?;
            let sent = api.result.filter(|_| api.ok).ok_or((StatusCode::BAD_GATEWAY, "Telegram menolak permintaan bot."))?;
            Ok(Some(sent.message_id))
        }
    }
    async fn send(&self, reply: BotReply, edit: Option<i64>) -> Result<Option<i64>, &'static str> {
        self.send_with_mode(reply, edit, edit.is_some()).await.map_err(|(_, msg)| msg)
    }
    async fn send_placeholder_update(&self, view: &mut BotView, text: String, edit_target: Option<i64>) -> Result<(), &'static str> {
        if let Some(message_id) = edit_target {
            match self.send_with_mode(text.clone().into(), Some(message_id), false).await {
                Ok(_) => return Ok(()),
                // If Telegram rejects editing the placeholder (e.g. deleted, too old, markup mismatch),
                // deliver as a new message instead of dropping the agent reply.
                Err((StatusCode::BAD_REQUEST, _)) => {}
                Err((_, msg)) => return Err(msg),
            }
        }
        if self.send_with_mode(text.into(), None, false).await.map_err(|(_, msg)| msg)?.is_some() {
            view.last_message_seq += 1;
        }
        Ok(())
    }
}

fn send_body(owner: i64, reply: &BotReply, edit: Option<i64>, clear_inline: bool) -> Value {
    let mut body = json!({
        "chat_id": owner, "text": clipped(&reply.text, REPLY_LIMIT),
        "link_preview_options": { "is_disabled": true }
    });
    if let Some(rows) = &reply.keyboard {
        body["reply_markup"] = json!({"inline_keyboard": rows});
    } else if edit.is_some() && clear_inline {
        body["reply_markup"] = json!({"inline_keyboard": []});
    } else if edit.is_none() {
        // Keep one-tap navigation pinned at the bottom of chat without hiding inline keyboards.
        body["reply_markup"] = reply_keyboard();
    }
    body
}

fn is_not_modified(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Value>(bytes).ok()
        .and_then(|v| v["description"].as_str().map(|d| d.to_ascii_lowercase().contains("message is not modified")))
        .unwrap_or(false)
}

impl TelegramRemote {
    pub(crate) fn needs_ui(&self) -> bool {
        self.0.try_lock().map_or(true, |state| state.run.is_some())
    }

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
        // Boot offset already skips queued updates; avoid +1 which drops same-second commands/taps.
        let start = unix_secs();
        let mut control = self.0.lock().unwrap();
        if control.generation != generation { return Err("Aktivasi bot dibatalkan.".into()); }
        ready()?;
        if control.run.is_some() { return Err("Bot Telegram sudah aktif.".into()); }
        let id = Uuid::new_v4();
        let (events, rx) = mpsc::channel(32);
        let started = Arc::new(Notify::new());
        let poller = tokio::spawn(self.clone().poll(bot, user.username.clone(), id, offset, start, dispatch, rx, started.clone()));
        control.error = None;
        control.run = Some(Running { name: user.username, id, poller, ticket: None, pending: HashMap::new(), started, events });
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
    pub fn complete(&self, id: &str, result: Value) -> bool {
        let mut control = self.0.lock().unwrap();
        let Some(run) = control.run.as_mut() else { return false; };
        if !run.ticket.as_ref().is_some_and(|t| t.id == id && t.claimed) { return false; }
        let ticket = run.ticket.take().unwrap();
        let pending = result["pending"].as_str().map(str::to_owned);
        // Publish the pending turn before waking the poller, so typing starts with the reply.
        if let Some(thread) = &pending {
            run.pending.insert(id.into(), PendingTurn { thread: thread.clone(), placeholder: None, placeholder_seq: 0, paused: false });
        }
        if ticket.result.send(result).is_err() {
            if pending.is_some() { run.pending.remove(id); }
            return false;
        }
        if pending.is_some() { run.started.notify_waiters(); }
        true
    }
    pub fn progress(&self, id: &str, text: Option<String>, paused: bool) {
        let mut control = self.0.lock().unwrap();
        let Some(run) = control.run.as_mut() else { return; };
        let Some(turn) = run.pending.get_mut(id) else { return; };
        turn.paused = paused;
        let message = text.map(|s| clipped(&s, 360)).unwrap_or_else(|| WORKING_TEXT.into());
        let _ = run.events.try_send(TurnEvent::Progress {
            placeholder: turn.placeholder,
            placeholder_seq: turn.placeholder_seq,
            text: message,
            paused,
        });
    }
    pub fn finish(&self, id: &str, text: Option<String>) {
        let mut control = self.0.lock().unwrap();
        let Some(run) = control.run.as_mut() else { return; };
        let Some(turn) = run.pending.remove(id) else { return; };
        if let Some(text) = text {
            if run.events.try_send(TurnEvent::Answer {
                thread: turn.thread,
                text,
                placeholder: turn.placeholder,
                placeholder_seq: turn.placeholder_seq,
            }).is_err() {
                control.error = Some("Antrean balasan Telegram penuh. Buka thread di Vanta.");
            }
        } else if turn.placeholder.is_some() {
            // Avoid leaving "⏳ Berpikir…" stuck forever when a turn is cancelled, revoked, or empty.
            let _ = run.events.try_send(TurnEvent::Progress {
                placeholder: turn.placeholder,
                placeholder_seq: turn.placeholder_seq,
                text: "Permintaan dihentikan atau izin berbagi di Vanta berubah.".into(),
                paused: false,
            });
        }
    }
    /// Send one message to the owner through the poller, so it stops with the bot and keeps message order.
    pub async fn notify(&self, text: String) -> Result<(), &'static str> {
        let (done, sent) = oneshot::channel();
        {
            let control = self.0.lock().unwrap();
            let run = control.run.as_ref().ok_or("Bot Telegram tidak aktif.")?;
            run.events.try_send(TurnEvent::Notify { text, done }).map_err(|_| "Antrean Telegram penuh. Coba lagi nanti.")?;
        }
        // A timeout drops the receiver; the poller then skips the message if it has not started sending.
        match tokio::time::timeout(NOTIFY_TIMEOUT, sent).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("Bot Telegram berhenti sebelum pengiriman terkonfirmasi."),
            Err(_) => Err("Telegram belum mengonfirmasi. Pesan mungkin sudah terkirim, jangan langsung kirim ulang."),
        }
    }
    fn is_pending(&self, run_id: Uuid, ticket_id: &str) -> bool {
        self.0.lock().unwrap().run.as_ref().is_some_and(|r| r.id == run_id && r.pending.contains_key(ticket_id))
    }
    fn attach_placeholder(&self, run_id: Uuid, ticket_id: &str, message_id: i64, seq: u64) {
        if let Some(turn) = self.0.lock().unwrap().run.as_mut().filter(|r| r.id == run_id).and_then(|r| r.pending.get_mut(ticket_id)) {
            turn.placeholder = Some(message_id);
            turn.placeholder_seq = seq;
        }
    }
    fn has_active_typing(&self, run_id: Uuid) -> bool {
        self.0.lock().unwrap().run.as_ref().is_some_and(|run| run.id == run_id && run.pending.values().any(|t| !t.paused))
    }
    #[cfg(test)]
    fn has_pending_turns(&self, run_id: Uuid) -> bool {
        self.0.lock().unwrap().run.as_ref().is_some_and(|run| run.id == run_id && !run.pending.is_empty())
    }
    async fn request_with_id(&self, run_id: Uuid, action: Action, dispatch: &Dispatch) -> Result<(String, Value), &'static str> {
        if !action.valid() { return Err("Format perintah tidak valid."); }
        let id = Uuid::new_v4().to_string();
        let (result, rx) = oneshot::channel();
        {
            let mut control = self.0.lock().unwrap();
            let run = control.run.as_mut().filter(|r| r.id == run_id).ok_or("Akses Telegram tidak aktif.")?;
            run.ticket = Some(Ticket { id: id.clone(), result, claimed: false });
        }
        let result = if dispatch(id.clone(), action) { tokio::time::timeout(TICKET_TTL, rx).await.ok().and_then(Result::ok) } else { None };
        if let Some(run) = self.0.lock().unwrap().run.as_mut().filter(|r| r.id == run_id) { run.ticket = None; }
        result.map(|value| (id, value)).ok_or("Panel agent tidak merespons. Periksa Vanta lalu coba lagi.")
    }
    async fn request(&self, run_id: Uuid, action: Action, dispatch: &Dispatch) -> Result<Value, &'static str> {
        self.request_with_id(run_id, action, dispatch).await.map(|(_, value)| value)
    }
    async fn check_thread_access(&self, run_id: Uuid, thread: &str, dispatch: &Dispatch) -> Result<(), (bool, &'static str)> {
        // Retry once on transient IPC timeout, but abort immediately if sharing was revoked.
        for attempt in 0..2 {
            match self.request(run_id, Action::Use { thread: thread.to_owned() }, dispatch).await {
                Ok(data) if data["ok"] == true => return Ok(()),
                Ok(_) => return Err((true, "Akses thread di Vanta telah dihentikan.")),
                Err(_) if attempt == 0 => tokio::time::sleep(Duration::from_millis(250)).await,
                Err(err) => return Err((false, err)),
            }
        }
        Err((false, "Panel agent tidak merespons. Periksa Vanta lalu coba lagi."))
    }
    async fn deliver_answer(&self, bot: &Bot, view: &mut BotView, id: Uuid, dispatch: &Dispatch, thread: String, answer: String, placeholder: Option<i64>, placeholder_seq: u64) {
        let alias = view.alias(&thread);
        let (parts, truncated) = split_reply(&answer, REPLY_LIMIT, MAX_PARTS);
        let parts = if parts.is_empty() { vec!["Giliran selesai tanpa pesan teks.".to_string()] } else { parts };
        let total = parts.len();
        let is_active = view.active.as_deref() == Some(thread.as_str());
        for (idx, body) in parts.into_iter().enumerate() {
            // Edit the placeholder message cleanly if no newer message appeared below it.
            let edit_target = if idx == 0 {
                placeholder.filter(|_| placeholder_seq > 0 && placeholder_seq == view.last_message_seq)
            } else {
                None
            };
            // Sharing can change while the reply waits behind other messages.
            if let Err((revoked, msg)) = self.check_thread_access(id, &thread, dispatch).await {
                if !revoked { self.set_error(id, Some(msg)); }
                if edit_target.is_some() {
                    let _ = bot.send_placeholder_update(view, msg.into(), edit_target).await;
                }
                break;
            }
            let header = if is_active || total > 1 && idx > 0 { String::new() } else { format!("Thread {alias} · Agent\n") };
            let footer = if truncated && idx + 1 == total {
                "\n… Buka Vanta untuk membaca selengkapnya.".to_string()
            } else if total > 1 {
                format!("\n\n({}/{total})", idx + 1)
            } else {
                String::new()
            };
            let text = format!("{header}{body}{footer}");
            if let Err(error) = bot.send_placeholder_update(view, text, edit_target).await {
                self.set_error(id, Some(error));
                break;
            }
            if idx + 1 < total { tokio::time::sleep(Duration::from_millis(1050)).await; }
        }
    }
    async fn poll(self, bot: Bot, username: String, id: Uuid, mut offset: i64, start: u64, dispatch: Dispatch, mut events: mpsc::Receiver<TurnEvent>, started: Arc<Notify>) {
        bot.register_commands().await;
        let mut view = BotView::default();
        let mut retry = 1;
        let mut typing = tokio::time::interval(TYPING_INTERVAL);
        typing.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            // Keep the long poll alive while completed agent turns arrive.
            let updates = bot.updates(offset, 25);
            tokio::pin!(updates);
            let response = loop {
                tokio::select! {
                    result = &mut updates => break result,
                    _ = typing.tick() => {
                        if self.has_active_typing(id) { bot.typing().await; }
                    },
                    _ = started.notified() => {
                        if self.has_active_typing(id) { bot.typing().await; }
                    },
                    Some(event) = events.recv() => match event {
                        TurnEvent::Progress { placeholder, placeholder_seq, text, paused } => {
                            let edit_target = placeholder.filter(|_| placeholder_seq > 0 && placeholder_seq == view.last_message_seq);
                            if edit_target.is_some() || paused {
                                if let Err(error) = bot.send_placeholder_update(&mut view, text, edit_target).await {
                                    self.set_error(id, Some(error));
                                }
                            }
                        }
                        TurnEvent::Answer { thread, text, placeholder, placeholder_seq } => {
                            self.deliver_answer(&bot, &mut view, id, &dispatch, thread, text, placeholder, placeholder_seq).await;
                        }
                        TurnEvent::Notify { text, done } => {
                            if !done.is_closed() {
                                let _ = done.send(bot.send_placeholder_update(&mut view, text, None).await);
                            }
                        }
                    }
                }
            };
            let mut updates = match response {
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
                let (out, edit) = if let Some(query) = update.callback_query {
                    let Some(message_id) = query.owner_message(bot.owner, start) else {
                        if query.from.id == bot.owner && !query.from.is_bot {
                            bot.acknowledge(&query, Some("Menu sudah tidak aktif. Kirim /threads atau /agent lagi.")).await;
                        }
                        continue;
                    };
                    let data = query.data.as_deref().unwrap_or("");
                    if let Some(button) = view.take_agent_button(data) {
                        bot.acknowledge(&query, None).await;
                        (Some(self.agent_reply(&mut view, id, &dispatch, button).await), Some(message_id))
                    } else if let Some(ui) = view.take_ui_button(data) {
                        bot.acknowledge(&query, None).await;
                        let (reply, edit_this) = self.handle_ui_button(&mut view, id, &dispatch, ui).await;
                        (Some(reply), edit_this.then_some(message_id))
                    } else {
                        bot.acknowledge(&query, Some("Menu sudah tidak aktif. Kirim /agent atau /threads lagi.")).await;
                        continue;
                    }
                } else {
                    let Some(text) = update.message.as_ref().and_then(|m| m.owner_command(bot.owner, unix_secs(), start)) else { continue; };
                    bot.typing().await;
                    (self.execute(&mut view, id, &dispatch, &username, text).await, None)
                };
                if let Some(reply) = out {
                    let pending_ticket = reply.pending_ticket.clone();
                    if pending_ticket.as_deref().is_some_and(|ticket| !self.is_pending(id, ticket)) {
                        continue;
                    }
                    match bot.send(reply, edit).await {
                        Ok(sent_id) => {
                            if edit.is_none() && sent_id.is_some() { view.last_message_seq += 1; }
                            if let (Some(ticket), Some(msg_id)) = (pending_ticket, sent_id) {
                                self.attach_placeholder(id, &ticket, msg_id, view.last_message_seq);
                            }
                        }
                        Err(error) => self.set_error(id, Some(error)),
                    }
                    // No burst of API sends while draining an authorized queue.
                    tokio::time::sleep(Duration::from_millis(1050)).await;
                }
            }
        }
    }
    async fn handle_ui_button(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, button: UiButton) -> (BotReply, bool) {
        match button {
            UiButton::Threads(page) => match self.request(id, Action::List, dispatch).await {
                Err(error) => (error.into(), true),
                Ok(value) if value["error"].is_string() => (clipped(field(&value, "error"), 240).into(), true),
                Ok(value) => (view.list_reply(&value, page), true),
            },
            UiButton::Projects(page) => match self.request(id, Action::List, dispatch).await {
                Err(error) => (error.into(), true),
                Ok(value) if value["error"].is_string() => (clipped(field(&value, "error"), 240).into(), true),
                Ok(value) => (view.projects_reply(&value, page), true),
            },
            UiButton::Project(project_id, page) => match self.request(id, Action::List, dispatch).await {
                Err(error) => (error.into(), true),
                Ok(value) if value["error"].is_string() => (clipped(field(&value, "error"), 240).into(), true),
                Ok(value) => {
                    view.sync_threads(&value);
                    view.active_project = Some(project_id.clone());
                    (view.project_reply(&project_id, page), true)
                }
            },
            UiButton::UseThread(thread) => {
                let alias = view.alias(&thread).to_string();
                match self.request(id, Action::Use { thread: thread.clone() }, dispatch).await {
                    Err(error) => (error.into(), true),
                    Ok(value) if value["error"].is_string() => (clipped(field(&value, "error"), 240).into(), true),
                    Ok(value) => {
                        view.active = Some(thread);
                        let project = field(&value, "project");
                        if let Some(pid) = value["projectId"].as_str().filter(|s| !s.is_empty()) {
                            view.active_project = Some(pid.into());
                        }
                        let heading = if project.is_empty() {
                            format!("Thread aktif {alias} · {}", clipped(field(&value, "title"), 160))
                        } else {
                            format!("Thread aktif {alias} · {} · 📁 {}", clipped(field(&value, "title"), 140), clipped(project, 40))
                        };
                        let text = format!("{heading}\n{} · Kirim pesan langsung di sini.", field(&value, "status"));
                        let keyboard = view.active_thread_keyboard();
                        (BotReply { text, keyboard: Some(keyboard), pending_ticket: None }, true)
                    }
                }
            }
            UiButton::ReadActive => match view.active.clone() {
                Some(thread) => {
                    let alias = view.alias(&thread).to_string();
                    (self.read_thread(view, id, dispatch, &thread, &alias).await, false)
                }
                None => (view.no_active_reply(), false),
            },
            UiButton::ReadThread(thread) => {
                let alias = view.alias(&thread).to_string();
                (self.read_thread(view, id, dispatch, &thread, &alias).await, true)
            }
            UiButton::AgentMenu => (self.agent_reply(view, id, dispatch, AgentButton::Page(0)).await, true),
            UiButton::NewThread(project) => match self.request(id, Action::New { text: String::new(), project }, dispatch).await {
                Err(error) => (error.into(), false),
                Ok(value) if value["error"].is_string() => (clipped(field(&value, "error"), 240).into(), false),
                Ok(value) => match value["id"].as_str() {
                    Some(thread) => {
                        let alias = view.alias(thread);
                        view.active = Some(thread.into());
                        if let Some(pid) = value["projectId"].as_str().filter(|s| !s.is_empty()) {
                            view.active_project = Some(pid.into());
                        }
                        let project = field(&value, "project");
                        let suffix = if project.is_empty() { String::new() } else { format!(" · 📁 {}", clipped(project, 40)) };
                        (format!("Thread baru {alias} · {}{suffix}. Kirim pesan langsung di sini.", clipped(field(&value, "agent"), 80)).into(), false)
                    }
                    None => ("Tidak dapat membuat thread baru.".into(), false),
                },
            },
            UiButton::Decision(code) => {
                let Some((command, action)) = view.take_any_decision(&code) else {
                    return ("Kode tidak berlaku. Buka /status lagi untuk meninjau aksi terbaru.".into(), true);
                };
                let verb = match command {
                    "/approve" => "Delegasi disetujui.",
                    "/reject" => "Delegasi ditolak.",
                    "/cancel" => "Permintaan penghentian dikirim.",
                    _ => "Permintaan diterima oleh Vanta.",
                };
                match self.request(id, action, dispatch).await {
                    Err(error) => (error.into(), true),
                    Ok(value) if value["error"].is_string() => (clipped(field(&value, "error"), 240).into(), true),
                    Ok(_) => (verb.into(), true),
                }
            }
        }
    }
    async fn read_thread(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, thread: &str, alias: &str) -> BotReply {
        match self.request(id, Action::Read { thread: thread.to_owned() }, dispatch).await {
            Err(error) => error.into(),
            Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
            Ok(value) => view.read_reply(thread, alias, &value),
        }
    }
    async fn stop_active(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch) -> BotReply {
        let Some(thread) = view.active.clone() else {
            return view.no_active_reply();
        };
        let value = match self.request(id, Action::Read { thread: thread.clone() }, dispatch).await {
            Err(error) => return error.into(),
            Ok(value) if value["error"].is_string() => return clipped(field(&value, "error"), 240).into(),
            Ok(value) => value,
        };
        let Some(operation) = value["cancelId"].as_str() else {
            return "Tidak ada tugas aktif yang sedang berjalan.".into();
        };
        match self.request(id, Action::Cancel { thread, operation: operation.into() }, dispatch).await {
            Err(error) => error.into(),
            Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
            Ok(_) => "⏹ Permintaan penghentian dikirim ke Vanta.".into(),
        }
    }
    async fn agent_reply(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, button: AgentButton) -> BotReply {
        let (choice, page) = match button {
            AgentButton::Select(choice) => (choice, 0),
            AgentButton::Page(page) => (String::new(), page),
            AgentButton::AccountPage(choice, page) => (choice, page),
            AgentButton::Model(choice, page) => return self.model_reply(view, id, dispatch, choice, page).await,
        };
        match self.request(id, Action::Agent { choice }, dispatch).await {
            Err(error) => error.into(),
            Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
            Ok(value) if value["agent"].is_string() => {
                let text = agent_response(&value);
                let keyboard = json!([[
                    view.ui_button("‹ Daftar Agent".into(), UiButton::AgentMenu),
                    view.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
                ]]);
                BotReply { text, keyboard: Some(keyboard), pending_ticket: None }
            }
            Ok(value) if value["fullAccessChoice"].is_object() => view.agent_access_menu(&value),
            Ok(value) if value["accounts"].is_array() => view.agent_account_menu(&value, page),
            Ok(value) => view.agent_menu(&value, page),
        }
    }
    async fn account_reply(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, choice: String) -> BotReply {
        match self.request(id, Action::Account { choice }, dispatch).await {
            Err(error) => error.into(),
            Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
            Ok(value) if value["agent"].is_string() => {
                let text = agent_response(&value);
                let keyboard = json!([[
                    view.ui_button("🤖 Ganti Agent".into(), UiButton::AgentMenu),
                    view.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
                ]]);
                BotReply { text, keyboard: Some(keyboard), pending_ticket: None }
            }
            Ok(value) if value["fullAccessChoice"].is_object() => view.agent_access_menu(&value),
            Ok(value) if value["accounts"].is_array() => view.agent_account_menu(&value, 0),
            Ok(_) => "Kirim /agent untuk memilih Agent, lalu /account untuk memilih akunnya.".into(),
        }
    }
    async fn model_reply(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, choice: String, page: usize) -> BotReply {
        let thread = view.active.clone();
        match self.request(id, Action::Model { choice, thread }, dispatch).await {
            Err(error) => error.into(),
            Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
            Ok(value) if value["models"].is_array() => view.model_menu(&value, page),
            Ok(value) if value["model"].is_string() => {
                let label = clipped(field(&value, "model"), 120);
                let agent = clipped(field(&value, "agent"), 80);
                let note = if value["live"] == true { "" } else { "\nBerlaku untuk sesi berikutnya." };
                format!("Model aktif diganti ke {label}\nAgent · {agent}{note}").into()
            }
            Ok(_) => "Kirim /model untuk melihat daftar model Agent yang aktif.".into(),
        }
    }
    async fn handle_intent(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, intent: ChatIntent) -> BotReply {
        match intent {
            ChatIntent::Threads => match self.request(id, Action::List, dispatch).await {
                Err(error) => error.into(),
                Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
                Ok(value) => view.list_reply(&value, 1),
            },
            ChatIntent::Projects => match self.request(id, Action::List, dispatch).await {
                Err(error) => error.into(),
                Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
                Ok(value) => view.projects_reply(&value, 1),
            },
            ChatIntent::AgentMenu => self.agent_reply(view, id, dispatch, AgentButton::Page(0)).await,
            ChatIntent::NewThread(target) => {
                let project = if let Some(query) = target {
                    let value = match self.request(id, Action::List, dispatch).await {
                        Err(error) => return error.into(),
                        Ok(value) if value["error"].is_string() => return clipped(field(&value, "error"), 240).into(),
                        Ok(value) => value,
                    };
                    view.sync_threads(&value);
                    let matches = view.match_projects(&query);
                    if matches.len() == 1 {
                        Some(matches[0].0.clone())
                    } else if matches.is_empty() {
                        return view.no_project_match(&query);
                    } else {
                        return view.pick_projects_reply(&format!("Beberapa project cocok dengan \"{query}\":"), &matches);
                    }
                } else {
                    None
                };
                match self.request(id, Action::New { text: String::new(), project }, dispatch).await {
                    Err(error) => error.into(),
                    Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
                    Ok(value) => match value["id"].as_str() {
                        Some(thread) => {
                            let alias = view.alias(thread);
                            view.active = Some(thread.into());
                            if let Some(pid) = value["projectId"].as_str().filter(|s| !s.is_empty()) {
                                view.active_project = Some(pid.into());
                            }
                            let project = field(&value, "project");
                            let suffix = if project.is_empty() { String::new() } else { format!(" · 📁 {}", clipped(project, 40)) };
                            format!("Thread baru {alias} · {}{suffix}. Kirim pesan langsung di sini.", clipped(field(&value, "agent"), 80)).into()
                        }
                        None => "Tidak dapat membuat thread baru.".into(),
                    },
                }
            }
            ChatIntent::SwitchProject(query) => {
                let value = match self.request(id, Action::List, dispatch).await {
                    Err(error) => return error.into(),
                    Ok(value) if value["error"].is_string() => return clipped(field(&value, "error"), 240).into(),
                    Ok(value) => value,
                };
                view.sync_threads(&value);
                let matches = view.match_projects(&query);
                if matches.len() == 1 {
                    let project_id = matches[0].0.clone();
                    view.active_project = Some(project_id.clone());
                    view.project_reply(&project_id, 1)
                } else if matches.is_empty() {
                    view.no_project_match(&query)
                } else {
                    view.pick_projects_reply(&format!("Beberapa project cocok dengan \"{query}\":"), &matches)
                }
            }
            ChatIntent::SwitchThread(query) => {
                let value = match self.request(id, Action::List, dispatch).await {
                    Err(error) => return error.into(),
                    Ok(value) if value["error"].is_string() => return clipped(field(&value, "error"), 240).into(),
                    Ok(value) => value,
                };
                view.sync_threads(&value);
                let matches = if let Some(thread) = view.resolve(&query) {
                    vec![thread]
                } else {
                    view.match_threads(&query)
                };
                if matches.len() == 1 {
                    let thread = matches[0].clone();
                    let alias = view.alias(&thread).to_string();
                    match self.request(id, Action::Use { thread: thread.clone() }, dispatch).await {
                        Err(error) => error.into(),
                        Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
                        Ok(value) => {
                            view.active = Some(thread);
                            let project = field(&value, "project");
                            if let Some(pid) = value["projectId"].as_str().filter(|s| !s.is_empty()) {
                                view.active_project = Some(pid.into());
                            }
                            let heading = if project.is_empty() {
                                format!("Thread aktif {alias} · {}", clipped(field(&value, "title"), 160))
                            } else {
                                format!("Thread aktif {alias} · {} · 📁 {}", clipped(field(&value, "title"), 140), clipped(project, 40))
                            };
                            let text = format!("{heading}\n{} · Kirim pesan langsung di sini.", field(&value, "status"));
                            BotReply { text, keyboard: Some(view.active_thread_keyboard()), pending_ticket: None }
                        }
                    }
                } else if matches.is_empty() {
                    let mut reply = view.list_reply(&value, 1);
                    reply.text = format!("Thread \"{}\" tidak ditemukan.\n\n{}", clipped(&query, 40), reply.text);
                    reply
                } else {
                    view.pick_threads_reply(&format!("Beberapa thread cocok dengan \"{}\":", clipped(&query, 40)), &matches)
                }
            }
        }
    }
    async fn execute(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, username: &str, text: &str) -> Option<BotReply> {
        let (command, rest) = text.trim().split_once(char::is_whitespace).unwrap_or((text.trim(), ""));
        let command = match command.split_once('@') {
            Some((name, target)) if name.starts_with('/') => {
                if !target.eq_ignore_ascii_case(username) { return None; }
                name
            }
            _ => command,
        };
        let rest = rest.trim();
        let mut page = 1;
        let (action, read_thread) = match command {
            "/start" | "/help" => return Some(view.help_reply()),
            "/stop" => return Some(self.stop_active(view, id, dispatch).await),
            "/projects" => return Some(self.handle_intent(view, id, dispatch, ChatIntent::Projects).await),
            "/threads" => {
                if !rest.is_empty() {
                    if let Ok(n @ 1..) = rest.parse::<usize>() {
                        page = n;
                    } else {
                        return Some(self.handle_intent(view, id, dispatch, ChatIntent::SwitchProject(rest.into())).await);
                    }
                }
                (Action::List, None)
            }
            "/agent" => {
                let choice = if rest.is_empty() { AgentButton::Page(0) } else { AgentButton::Select(rest.into()) };
                return Some(self.agent_reply(view, id, dispatch, choice).await);
            }
            "/account" => return Some(self.account_reply(view, id, dispatch, rest.to_string()).await),
            "/model" => return Some(self.model_reply(view, id, dispatch, rest.to_string(), 0).await),
            "/new" => (Action::New { text: rest.into(), project: None }, None),
            "/use" => {
                let Some(thread) = view.resolve(rest) else { return Some("Nomor thread tidak dikenal. Jalankan /threads.".into()); };
                (Action::Use { thread: thread.clone() }, Some(thread))
            }
            "/read" | "/status" => {
                let (thread, alias) = if rest.is_empty() {
                    let Some(thread) = view.active.clone() else { return Some(view.no_active_reply()); };
                    let alias = view.alias(&thread).to_string();
                    (thread, alias)
                } else {
                    let Some(thread) = view.resolve(rest) else { return Some("Nomor thread tidak dikenal. Jalankan /threads.".into()); };
                    (thread, rest.to_string())
                };
                return Some(self.read_thread(view, id, dispatch, &thread, &alias).await);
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
            _ => {
                if let Some(intent) = detect_chat_intent(text) {
                    return Some(self.handle_intent(view, id, dispatch, intent).await);
                }
                let Some(thread) = view.active.clone() else {
                    return Some(view.no_active_reply());
                };
                (Action::Reply { thread, text: text.trim().into() }, None)
            }
        };
        let list = matches!(action, Action::List);
        let (ticket, value) = match self.request_with_id(id, action, dispatch).await {
            Err(error) => return Some(error.into()),
            Ok(pair) => pair,
        };
        if value["error"].is_string() {
            return value["error"].as_str().map(|s| clipped(s, 240).into());
        }
        if list {
            return Some(view.list_reply(&value, page));
        }
        if command == "/new" {
            let thread = value["id"].as_str()?;
            let alias = view.alias(thread);
            view.active = Some(thread.into());
            if let Some(pid) = value["projectId"].as_str().filter(|s| !s.is_empty()) {
                view.active_project = Some(pid.into());
            }
            let agent = clipped(field(&value, "agent"), 80);
            let project = field(&value, "project");
            let suffix = if project.is_empty() { String::new() } else { format!(" · 📁 {}", clipped(project, 40)) };
            if value["pending"].is_string() {
                return Some(BotReply::pending(format!("Thread baru {alias} · {agent}{suffix}\n{WORKING_TEXT}"), ticket));
            }
            return Some(format!("Thread baru {alias} · {agent}{suffix}. Kirim pesan langsung di sini.").into());
        }
        if command == "/use" {
            view.active = read_thread;
            if let Some(pid) = value["projectId"].as_str().filter(|s| !s.is_empty()) {
                view.active_project = Some(pid.into());
            }
            let project = field(&value, "project");
            let heading = if project.is_empty() {
                format!("Thread aktif {rest} · {}", clipped(field(&value, "title"), 160))
            } else {
                format!("Thread aktif {rest} · {} · 📁 {}", clipped(field(&value, "title"), 140), clipped(project, 40))
            };
            let text = format!("{heading}\n{} · Kirim pesan langsung di sini.", field(&value, "status"));
            return Some(BotReply { text, keyboard: Some(view.active_thread_keyboard()), pending_ticket: None });
        }
        if value["pending"].is_string() {
            let pending_thread = field(&value, "pending");
            let alias = view.alias(pending_thread);
            let label = if view.active.as_deref() == Some(pending_thread) {
                WORKING_TEXT.to_string()
            } else {
                format!("Thread {alias} · {WORKING_TEXT}")
            };
            return Some(BotReply::pending(label, ticket));
        }
        Some("Permintaan diterima oleh Vanta.".into())
    }
}

fn agent_response(value: &Value) -> String {
    let name = field(value, "agent");
    let model = value["model"].as_str().filter(|s| !s.is_empty()).unwrap_or("Bawaan Agent");
    let access = match value["fullAccess"].as_bool() {
        Some(true) => "\nAkses · penuh (izin otomatis disetujui)",
        Some(false) => "\nAkses · tanpa akses penuh (Agent bertanya dulu)",
        None => "",
    };
    let mut out = format!("Agent untuk thread baru · {}\nModel · {}{}\nSisa kuota", clipped(name, 80), clipped(model, 120), access);
    if let Some(windows) = value["quota"].as_array().filter(|rows| !rows.is_empty()) {
        for window in windows {
            let Some(percent) = window["percent"].as_u64().filter(|p| *p <= 100) else { continue; };
            let label = clipped(field(window, "label"), 100);
            let reset = field(window, "resetIn");
            out.push_str(&format!("\n• {label} · {percent}%"));
            if window["resetPassed"] == true {
                out.push_str(" · sudah reset");
            } else if !reset.is_empty() {
                out.push_str(&format!(" · reset dalam {}", clipped(reset, 32)));
            }
            if out.chars().count() > REPLY_LIMIT - 300 {
                out.push_str("\n… Lihat kuota lengkap di Vanta.");
                break;
            }
        }
    } else {
        out.push_str(match field(value, "quotaStatus") {
            "unsupported" => " · Belum didukung untuk Agent ini.",
            "loading" => " · Masih dimuat. Pilih ulang Agent sebentar lagi.",
            "failed" => " · Gagal dibaca. Periksa akun di Vanta.",
            _ => " · Belum ada data dari sesi Agent.",
        });
    }
    out.push_str("\n\nKirim /new atau /new pesan. Thread aktif tetap sama.");
    out
}

fn status_icon(status: &str) -> &'static str {
    let lower = status.to_ascii_lowercase();
    if lower.contains("izin") || lower.contains("approval") { "⏸ " }
    else if lower.contains("bekerja") || lower.contains("working") || lower.contains("menghubungkan") || lower.contains("connecting") { "● " }
    else { "" }
}

/// Split long replies cleanly on paragraph/line/space boundaries and balance fenced code blocks.
fn split_reply(text: &str, max_chars: usize, max_parts: usize) -> (Vec<String>, bool) {
    let text = text.trim();
    if text.is_empty() || max_chars == 0 || max_parts == 0 { return (Vec::new(), false); }
    let mut parts = Vec::new();
    let mut remaining = text;
    let mut open_fence: Option<String> = None;
    let mut truncated = false;
    while !remaining.is_empty() {
        if parts.len() == max_parts {
            truncated = true;
            break;
        }
        let prefix = open_fence.as_ref().map(|lang| format!("```{lang}\n")).unwrap_or_default();
        // Reserve room to close an open code fence cleanly if this chunk splits inside one.
        let budget = max_chars.saturating_sub(prefix.chars().count() + 5).max(1);
        let char_count = remaining.chars().count();
        let (chunk_raw, next_rest) = if char_count <= budget {
            (remaining, "")
        } else {
            let limit_byte = remaining.char_indices().nth(budget).map(|(i, _)| i).unwrap_or(remaining.len());
            let window = &remaining[..limit_byte];
            let min_split = budget / 3;
            let split_byte = window.rfind("\n\n")
                .filter(|&i| remaining[..i].chars().count() >= min_split)
                .map(|i| (i, i + 2))
                .or_else(|| window.rfind('\n').filter(|&i| remaining[..i].chars().count() >= min_split).map(|i| (i, i + 1)))
                .or_else(|| window.rfind(' ').filter(|&i| remaining[..i].chars().count() >= min_split).map(|i| (i, i + 1)))
                .unwrap_or((limit_byte, limit_byte));
            (&remaining[..split_byte.0], remaining[split_byte.1..].trim_start_matches('\n'))
        };
        // Track fenced code blocks across chunk boundaries.
        let mut fence = open_fence.clone();
        for line in chunk_raw.lines() {
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix("```") {
                if fence.is_some() {
                    fence = None;
                } else {
                    let lang: String = rest.chars().take_while(|c| !c.is_whitespace()).take(24).collect();
                    fence = Some(lang);
                }
            }
        }
        let mut part = String::with_capacity(prefix.len() + chunk_raw.len() + 4);
        part.push_str(&prefix);
        part.push_str(chunk_raw.trim_end());
        if fence.is_some() && !next_rest.is_empty() {
            part.push_str("\n```");
        }
        parts.push(part);
        open_fence = fence;
        remaining = next_rest;
    }
    (parts, truncated)
}

fn reply_keyboard() -> Value {
    json!({
        "keyboard": [[BTN_THREADS, BTN_PROJECTS], [BTN_NEW, BTN_AGENT]],
        "resize_keyboard": true,
        "is_persistent": true
    })
}

#[derive(Debug, PartialEq, Eq)]
enum ChatIntent {
    Threads,
    Projects,
    AgentMenu,
    NewThread(Option<String>),
    SwitchProject(String),
    SwitchThread(String),
}

fn clean_target(raw: &str) -> Option<String> {
    let target = raw.trim().trim_matches(|c| c == '"' || c == '\'' || c == '`' || c == '.');
    (!target.is_empty() && target.chars().count() <= 60 && !target.contains(['?', ',', ';', '\n'])).then(|| target.to_string())
}

fn strip_ci_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if text.len() < prefix.len() || !text.is_char_boundary(prefix.len()) { return None; }
    text[..prefix.len()].eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// Detect short, unambiguous navigation requests written directly in chat without `/` commands.
fn detect_chat_intent(raw: &str) -> Option<ChatIntent> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.chars().count() > 80 { return None; }
    match trimmed {
        BTN_THREADS => return Some(ChatIntent::Threads),
        BTN_PROJECTS => return Some(ChatIntent::Projects),
        BTN_NEW => return Some(ChatIntent::NewThread(None)),
        BTN_AGENT => return Some(ChatIntent::AgentMenu),
        _ => {}
    }
    let lower = trimmed.to_lowercase();
    if matches!(lower.as_str(),
        "threads" | "thread" | "daftar thread" | "list thread" | "semua thread" | "lihat thread" | "ganti thread" | "pindah thread"
    ) {
        return Some(ChatIntent::Threads);
    }
    if matches!(lower.as_str(),
        "projects" | "project" | "proyek" | "daftar project" | "daftar proyek" | "list project" | "semua project"
        | "lihat project" | "lihat proyek" | "ganti project" | "ganti proyek" | "pindah project" | "pindah proyek"
    ) {
        return Some(ChatIntent::Projects);
    }
    if matches!(lower.as_str(),
        "daftar agent" | "list agent" | "pilih agent" | "ganti agent" | "pindah agent"
    ) {
        return Some(ChatIntent::AgentMenu);
    }
    if matches!(lower.as_str(),
        "thread baru" | "buat thread baru" | "new thread" | "mulai thread baru"
    ) {
        return Some(ChatIntent::NewThread(None));
    }
    for prefix in [
        "buat thread baru di project ", "buat thread baru di proyek ", "buat thread baru di ",
        "thread baru di project ", "thread baru di proyek ", "thread baru di ",
        "new thread in project ", "new thread in ",
    ] {
        if let Some(rest) = strip_ci_prefix(trimmed, prefix) {
            return clean_target(rest).map(|t| ChatIntent::NewThread(Some(t)));
        }
    }
    if trimmed.contains('?') { return None; }
    for prefix in [
        "pindah ke project ", "pindah ke proyek ", "ganti ke project ", "ganti ke proyek ",
        "pindah project ", "pindah proyek ", "ganti project ", "ganti proyek ",
        "buka project ", "buka proyek ", "switch to project ", "open project ", "project ",
    ] {
        if let Some(rest) = strip_ci_prefix(trimmed, prefix) {
            return clean_target(rest).map(ChatIntent::SwitchProject);
        }
    }
    for prefix in [
        "pindah ke thread ", "ganti ke thread ", "lanjutkan thread ", "lanjut thread ",
        "pindah thread ", "ganti thread ", "buka thread ", "switch to thread ", "open thread ", "thread ",
    ] {
        if let Some(rest) = strip_ci_prefix(trimmed, prefix) {
            return clean_target(rest).map(ChatIntent::SwitchThread);
        }
    }
    None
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

#[derive(Clone)]
struct ThreadEntry {
    id: String,
    title: String,
    status: String,
    project_id: String,
    project: String,
}

struct ProjectGroup<'a> {
    id: String,
    label: String,
    raw_name: String,
    threads: Vec<&'a ThreadEntry>,
}

fn group_threads(threads: &[ThreadEntry]) -> Vec<ProjectGroup<'_>> {
    let mut order: Vec<String> = Vec::new();
    let mut by_id: HashMap<String, (String, Vec<&ThreadEntry>)> = HashMap::new();
    for entry in threads {
        let entry_ref = by_id.entry(entry.project_id.clone()).or_insert_with(|| {
            order.push(entry.project_id.clone());
            (entry.project.clone(), Vec::new())
        });
        entry_ref.1.push(entry);
    }
    let mut name_counts: HashMap<String, usize> = HashMap::new();
    for id in &order {
        if let Some((name, _)) = by_id.get(id) {
            *name_counts.entry(name.to_lowercase()).or_default() += 1;
        }
    }
    let mut seen_names: HashMap<String, usize> = HashMap::new();
    order.into_iter().filter_map(|id| {
        let (name, rows) = by_id.remove(&id)?;
        let key = name.to_lowercase();
        let count = name_counts.get(&key).copied().unwrap_or(1);
        let label = if count > 1 {
            let n = seen_names.entry(key).or_default();
            *n += 1;
            format!("{name} ({n})")
        } else {
            name.clone()
        };
        Some(ProjectGroup { id, label, raw_name: name, threads: rows })
    }).collect()
}

#[derive(Default)]
struct BotView {
    // Aliases are never recycled during an activation, so an old /reply cannot target a different thread.
    active: Option<String>,
    active_project: Option<String>,
    next_alias: u64,
    aliases: HashMap<String, u64>,
    threads_cache: Vec<ThreadEntry>,
    decisions: HashMap<String, Decision>,
    agent_buttons: HashMap<String, AgentButton>,
    ui_buttons: HashMap<String, UiButton>,
    last_message_seq: u64,
}
enum AgentButton {
    Select(String),
    Page(usize),
    AccountPage(String, usize),
    Model(String, usize),
}
enum UiButton {
    Threads(usize),
    Projects(usize),
    Project(String, usize),
    UseThread(String),
    ReadThread(String),
    ReadActive,
    AgentMenu,
    NewThread(Option<String>),
    Decision(String),
}
enum Kind { Delegation(String), Cancel(String) }
struct Decision { thread: String, kind: Kind, expires: Instant }
impl BotView {
    fn agent_button(&mut self, text: String, action: AgentButton) -> Value {
        let key = Uuid::new_v4().simple().to_string();
        self.agent_buttons.insert(key.clone(), action);
        json!({ "text": text, "callback_data": key })
    }
    fn take_agent_button(&mut self, data: &str) -> Option<AgentButton> {
        // Only the most recent menu is live. A double tap must not switch profiles twice.
        let action = self.agent_buttons.remove(data)?;
        self.agent_buttons.clear();
        Some(action)
    }
    fn ui_button(&mut self, text: String, action: UiButton) -> Value {
        if self.ui_buttons.len() >= MAX_UI_BUTTONS { self.ui_buttons.clear(); }
        let key = Uuid::new_v4().simple().to_string();
        self.ui_buttons.insert(key.clone(), action);
        json!({ "text": text, "callback_data": key })
    }
    fn take_ui_button(&mut self, data: &str) -> Option<UiButton> {
        self.ui_buttons.remove(data)
    }
    fn help_reply(&mut self) -> BotReply {
        let keyboard = json!([[
            self.ui_button("≡ Pilih Thread".into(), UiButton::Threads(1)),
            self.ui_button("📁 Projects".into(), UiButton::Projects(1)),
        ], [
            self.ui_button("🤖 Pilih Agent".into(), UiButton::AgentMenu),
            self.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
        ], [
            self.ui_button("↻ Status".into(), UiButton::ReadActive),
        ]]);
        BotReply { text: HELP.into(), keyboard: Some(keyboard), pending_ticket: None }
    }
    fn no_active_reply(&mut self) -> BotReply {
        let keyboard = json!([[
            self.ui_button("≡ Pilih Thread".into(), UiButton::Threads(1)),
            self.ui_button("📁 Projects".into(), UiButton::Projects(1)),
        ], [
            self.ui_button("🤖 Pilih Agent".into(), UiButton::AgentMenu),
            self.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
        ]]);
        BotReply {
            text: "Pilih thread lewat /threads lalu /use nomor, ketik \"pindah ke project …\", atau buat dengan /new.".into(),
            keyboard: Some(keyboard),
            pending_ticket: None,
        }
    }
    fn active_thread_keyboard(&mut self) -> Value {
        json!([[
            self.ui_button("↻ Status".into(), UiButton::ReadActive),
            self.ui_button("≡ Thread lain".into(), UiButton::Threads(1)),
        ], [
            self.ui_button("📁 Projects".into(), UiButton::Projects(1)),
            self.ui_button("＋ Baru di sini".into(), UiButton::NewThread(self.active_project.clone())),
        ]])
    }
    fn agent_menu(&mut self, value: &Value, page: usize) -> BotReply {
        const PAGE_SIZE: usize = 12;
        self.agent_buttons.clear();
        let Some(agents) = value["agents"].as_array().filter(|a| !a.is_empty()) else {
            return "Belum ada Agent yang tersedia. Periksa profil dan login di Vanta.".into();
        };
        let pages = agents.len().div_ceil(PAGE_SIZE);
        let page = page.min(pages - 1);
        let mut text = String::from("Pilih Agent untuk thread baru");
        if pages > 1 { text.push_str(&format!(" · {}/{pages}", page + 1)); }
        text.push_str("\nSetelah memilih Agent, pilih akunnya di langkah berikutnya.");
        let mut rows = Vec::new();
        for pair in agents[page * PAGE_SIZE..].chunks(2).take(PAGE_SIZE / 2) {
            let mut row = Vec::new();
            for agent in pair {
                let Some(number) = agent["number"].as_u64() else { continue; };
                let mark = if agent["selected"] == true { "✓ " } else { "" };
                let count = agent["accounts"].as_u64().unwrap_or(1);
                let suffix = if count > 1 { format!(" ({count})") } else { String::new() };
                let max_name = 36usize.saturating_sub(suffix.len());
                let label = format!("{mark}{number}. {}{suffix}", clipped(field(agent, "name"), max_name));
                row.push(self.agent_button(label, AgentButton::Select(format!("p:{number}"))));
            }
            if !row.is_empty() { rows.push(row); }
        }
        let mut nav = Vec::new();
        if page > 0 { nav.push(self.agent_button("‹ Sebelumnya".into(), AgentButton::Page(page - 1))); }
        if page + 1 < pages { nav.push(self.agent_button("Berikutnya ›".into(), AgentButton::Page(page + 1))); }
        if !nav.is_empty() { rows.push(nav); }
        BotReply { text, keyboard: Some(json!(rows)), pending_ticket: None }
    }
    fn agent_account_menu(&mut self, value: &Value, page: usize) -> BotReply {
        const PAGE_SIZE: usize = 8;
        self.agent_buttons.clear();
        let Some(accounts) = value["accounts"].as_array().filter(|a| !a.is_empty()) else {
            return "Belum ada akun yang tersedia untuk Agent ini. Kirim /agent untuk melihat daftar terbaru.".into();
        };
        let provider_name = clipped(field(value, "provider"), 60);
        let provider_num = value["providerNumber"].as_u64();
        let pages = accounts.len().div_ceil(PAGE_SIZE);
        let page = page.min(pages - 1);
        let mut text = if provider_name.is_empty() {
            String::from("Pilih akun untuk thread baru")
        } else {
            format!("Pilih akun · {provider_name}")
        };
        if pages > 1 { text.push_str(&format!(" · {}/{pages}", page + 1)); }
        text.push_str("\nKetuk akun untuk memilih mode akses, model, dan sisa kuota.");
        let mut rows = Vec::new();
        for account in accounts.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
            let Some(number) = account["number"].as_u64() else { continue; };
            let mark = if account["selected"] == true { "✓ " } else { "" };
            let label = format!("{mark}{}", clipped(field(account, "name"), 44));
            rows.push(vec![self.agent_button(label, AgentButton::Select(format!("a:{number}")))]);
        }
        let mut nav = Vec::new();
        if let Some(pnum) = provider_num {
            if page > 0 { nav.push(self.agent_button("‹ Sebelumnya".into(), AgentButton::AccountPage(format!("p:{pnum}"), page - 1))); }
            if page + 1 < pages { nav.push(self.agent_button("Berikutnya ›".into(), AgentButton::AccountPage(format!("p:{pnum}"), page + 1))); }
        }
        if !nav.is_empty() { rows.push(nav); }
        rows.push(vec![self.agent_button("‹ Daftar Agent".into(), AgentButton::Page(0))]);
        BotReply { text, keyboard: Some(json!(rows)), pending_ticket: None }
    }
    fn agent_access_menu(&mut self, value: &Value) -> BotReply {
        self.agent_buttons.clear();
        let choice = &value["fullAccessChoice"];
        let Some(number) = choice["number"].as_u64() else {
            return "Akun tidak tersedia. Kirim /agent untuk melihat daftar terbaru.".into();
        };
        let name = clipped(field(choice, "name"), 60);
        let provider = clipped(field(value, "provider"), 60);
        let mut text = format!("Pilih mode akses · {name}");
        if !provider.is_empty() { text.push_str(&format!("\nAgent · {provider}")); }
        text.push_str("\n\nTanpa akses penuh: Agent tetap bertanya sebelum menjalankan aksi.\nAkses penuh: semua permintaan izin disetujui otomatis.");
        if choice["defaultFullAccess"] == true {
            text.push_str("\n\nProfil akun ini disetel akses penuh di Vanta.");
        }
        let mut rows = vec![
            vec![self.agent_button("Tanpa akses penuh".into(), AgentButton::Select(format!("s:{number}")))],
            vec![self.agent_button("Akses penuh".into(), AgentButton::Select(format!("f:{number}")))],
        ];
        if let Some(pnum) = value["providerNumber"].as_u64() {
            rows.push(vec![self.agent_button("‹ Pilih akun lain".into(), AgentButton::AccountPage(format!("p:{pnum}"), 0))]);
        } else {
            rows.push(vec![self.agent_button("‹ Daftar Agent".into(), AgentButton::Page(0))]);
        }
        BotReply { text, keyboard: Some(json!(rows)), pending_ticket: None }
    }
    fn model_menu(&mut self, value: &Value, page: usize) -> BotReply {
        const PAGE_SIZE: usize = 8;
        self.agent_buttons.clear();
        let Some(models) = value["models"].as_array().filter(|m| !m.is_empty()) else {
            return "Belum ada model yang diketahui untuk Agent ini. Jalankan sesi Agent dulu di Vanta agar daftar modelnya terbaca.".into();
        };
        let agent = clipped(field(value, "agent"), 60);
        let current = clipped(field(value, "currentLabel"), 80);
        let pages = models.len().div_ceil(PAGE_SIZE);
        let page = page.min(pages - 1);
        let mut text = if agent.is_empty() { "Pilih model".to_string() } else { format!("Pilih model · {agent}") };
        if pages > 1 { text.push_str(&format!(" · {}/{pages}", page + 1)); }
        if !current.is_empty() { text.push_str(&format!("\nModel aktif: {current}")); }
        let mut rows = Vec::new();
        for model in models.iter().skip(page * PAGE_SIZE).take(PAGE_SIZE) {
            let Some(number) = model["number"].as_u64() else { continue; };
            let mark = if model["selected"] == true { "✓ " } else { "" };
            let label = format!("{mark}{}", clipped(field(model, "label"), 44));
            rows.push(vec![self.agent_button(label, AgentButton::Model(format!("m:{number}"), 0))]);
        }
        let mut nav = Vec::new();
        if page > 0 { nav.push(self.agent_button("‹ Sebelumnya".into(), AgentButton::Model(String::new(), page - 1))); }
        if page + 1 < pages { nav.push(self.agent_button("Berikutnya ›".into(), AgentButton::Model(String::new(), page + 1))); }
        if !nav.is_empty() { rows.push(nav); }
        BotReply { text, keyboard: Some(json!(rows)), pending_ticket: None }
    }
    fn resolve(&self, value: &str) -> Option<String> {
        let alias = value.parse::<u64>().ok()?;
        self.aliases.iter().find(|(_, id)| **id == alias).map(|(thread, _)| thread.clone())
    }
    fn alias(&mut self, thread: &str) -> u64 {
        *self.aliases.entry(thread.into()).or_insert_with(|| { self.next_alias += 1; self.next_alias })
    }
    fn sync_threads(&mut self, value: &Value) -> bool {
        let Some(threads) = value["threads"].as_array() else { return false; };
        let shared: HashSet<_> = threads.iter().map(|entry| field(entry, "id")).collect();
        self.aliases.retain(|id, _| shared.contains(id.as_str()));
        if self.active.as_ref().is_some_and(|id| !self.aliases.contains_key(id)) {
            self.active = None;
            self.active_project = None;
        }
        self.threads_cache = threads.iter().map(|entry| {
            let id = field(entry, "id").to_owned();
            let raw_project = field(entry, "project");
            let project = if raw_project.is_empty() { "Umum".to_string() } else { raw_project.to_owned() };
            let raw_pid = field(entry, "projectId");
            let project_id = if raw_pid.is_empty() {
                if raw_project.is_empty() { "__default__".to_string() } else { format!("name:{}", raw_project.to_lowercase()) }
            } else {
                raw_pid.to_owned()
            };
            ThreadEntry {
                id,
                title: field(entry, "title").to_owned(),
                status: field(entry, "status").to_owned(),
                project_id,
                project,
            }
        }).collect();
        true
    }
    fn match_projects(&self, query: &str) -> Vec<(String, String)> {
        let q = query.trim().to_lowercase();
        let groups = group_threads(&self.threads_cache);
        let exact: Vec<_> = groups.iter()
            .filter(|g| g.raw_name.to_lowercase() == q || g.label.to_lowercase() == q || g.id.to_lowercase() == q)
            .map(|g| (g.id.clone(), g.label.clone()))
            .collect();
        if !exact.is_empty() { return exact; }
        groups.iter()
            .filter(|g| g.raw_name.to_lowercase().contains(&q) || g.label.to_lowercase().contains(&q))
            .map(|g| (g.id.clone(), g.label.clone()))
            .collect()
    }
    fn match_threads(&self, query: &str) -> Vec<String> {
        let q = query.trim().to_lowercase();
        let exact: Vec<_> = self.threads_cache.iter()
            .filter(|t| t.title.to_lowercase() == q)
            .map(|t| t.id.clone())
            .collect();
        if !exact.is_empty() { return exact; }
        self.threads_cache.iter()
            .filter(|t| t.title.to_lowercase().contains(&q) || t.project.to_lowercase() == q)
            .map(|t| t.id.clone())
            .collect()
    }
    fn no_project_match(&mut self, query: &str) -> BotReply {
        let groups = group_threads(&self.threads_cache);
        let pairs: Vec<(String, String)> = groups.into_iter().map(|g| (g.id, g.label)).collect();
        self.pick_projects_reply(&format!("Project \"{}\" tidak ditemukan. Pilih yang tersedia:", clipped(query, 40)), &pairs)
    }
    fn pick_projects_reply(&mut self, heading: &str, projects: &[(String, String)]) -> BotReply {
        let mut rows = Vec::new();
        for (pid, label) in projects.iter().take(8) {
            rows.push(vec![self.ui_button(format!("📁 {}", clipped(label, 40)), UiButton::Project(pid.clone(), 1))]);
        }
        rows.push(vec![
            self.ui_button("≡ Semua Thread".into(), UiButton::Threads(1)),
            self.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
        ]);
        BotReply { text: heading.into(), keyboard: Some(json!(rows)), pending_ticket: None }
    }
    fn pick_threads_reply(&mut self, heading: &str, thread_ids: &[String]) -> BotReply {
        let mut rows = Vec::new();
        for tid in thread_ids.iter().take(8) {
            if let Some(entry) = self.threads_cache.iter().find(|t| &t.id == tid).cloned() {
                let alias = self.alias(&entry.id);
                let prefix = if self.active.as_deref() == Some(&entry.id) { "✓ " } else { status_icon(&entry.status) };
                let label = format!("{prefix}{alias}. {} · {}", clipped(&entry.title, 28), clipped(&entry.project, 16));
                rows.push(vec![self.ui_button(label, UiButton::UseThread(entry.id.clone()))]);
            }
        }
        rows.push(vec![self.ui_button("≡ Semua Thread".into(), UiButton::Threads(1))]);
        BotReply { text: heading.into(), keyboard: Some(json!(rows)), pending_ticket: None }
    }
    fn projects_reply(&mut self, value: &Value, page: usize) -> BotReply {
        const PAGE_SIZE: usize = 8;
        if !self.sync_threads(value) { return "Belum ada thread dibagikan.".into(); }
        if self.threads_cache.is_empty() {
            let keyboard = json!([[
                self.ui_button("🤖 Pilih Agent".into(), UiButton::AgentMenu),
                self.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
            ]]);
            return BotReply {
                text: "Belum ada project. Gunakan /new atau bagikan thread di Vanta.".into(),
                keyboard: Some(keyboard),
                pending_ticket: None,
            };
        }
        let summaries: Vec<(String, String, usize, bool)> = group_threads(&self.threads_cache)
            .into_iter()
            .map(|g| {
                let is_active = self.active_project.as_deref() == Some(&g.id)
                    || g.threads.iter().any(|t| self.active.as_deref() == Some(&t.id));
                (g.id, g.label, g.threads.len(), is_active)
            })
            .collect();
        let pages = summaries.len().div_ceil(PAGE_SIZE);
        let page = page.clamp(1, pages);
        let mut text = if pages > 1 {
            format!("Project · {page}/{pages} · ketuk untuk melihat thread\n")
        } else {
            String::from("Project · ketuk untuk melihat thread\n")
        };
        let mut rows = Vec::new();
        for (gid, label, count, is_active) in summaries.iter().skip((page - 1) * PAGE_SIZE).take(PAGE_SIZE) {
            let mark = if *is_active { " ✓" } else { "" };
            text.push_str(&format!("\n📁 {} ({count}){mark}", clipped(label, 48)));
            let prefix = if *is_active { "✓ " } else { "📁 " };
            rows.push(vec![self.ui_button(
                format!("{prefix}{} ({count})", clipped(label, 34)),
                UiButton::Project(gid.clone(), 1),
            )]);
        }
        let mut nav = Vec::new();
        if page > 1 { nav.push(self.ui_button("‹ Sebelumnya".into(), UiButton::Projects(page - 1))); }
        if page < pages { nav.push(self.ui_button("Berikutnya ›".into(), UiButton::Projects(page + 1))); }
        if !nav.is_empty() { rows.push(nav); }
        rows.push(vec![
            self.ui_button("≡ Semua Thread".into(), UiButton::Threads(1)),
            self.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
        ]);
        BotReply { text, keyboard: Some(json!(rows)), pending_ticket: None }
    }
    fn project_reply(&mut self, project_id: &str, page: usize) -> BotReply {
        const PAGE_SIZE: usize = 8;
        let Some((label, entries)) = group_threads(&self.threads_cache)
            .into_iter()
            .find(|g| g.id == project_id)
            .map(|g| (g.label, g.threads.into_iter().cloned().collect::<Vec<_>>())) else {
            return self.projects_reply(&json!({"threads": []}), 1);
        };
        let pages = entries.len().div_ceil(PAGE_SIZE).max(1);
        let page = page.clamp(1, pages);
        let mut text = format!("📁 {} ({})\n", clipped(&label, 60), entries.len());
        if pages > 1 { text.push_str(&format!("Halaman {page}/{pages}\n")); }
        let mut rows = Vec::new();
        for entry in entries.iter().skip((page - 1) * PAGE_SIZE).take(PAGE_SIZE) {
            let id = self.alias(&entry.id);
            let mark = if self.active.as_deref() == Some(&entry.id) { " ✓" } else { "" };
            text.push_str(&format!("\n{id}. {} · {}{mark}", clipped(&entry.title, 68), clipped(&entry.status, 36)));
            let prefix = if self.active.as_deref() == Some(&entry.id) { "✓ " } else { status_icon(&entry.status) };
            rows.push(vec![self.ui_button(format!("{prefix}{id}. {}", clipped(&entry.title, 40)), UiButton::UseThread(entry.id.clone()))]);
        }
        let mut nav = Vec::new();
        if page > 1 { nav.push(self.ui_button("‹ Sebelumnya".into(), UiButton::Project(project_id.into(), page - 1))); }
        if page < pages { nav.push(self.ui_button("Berikutnya ›".into(), UiButton::Project(project_id.into(), page + 1))); }
        if !nav.is_empty() { rows.push(nav); }
        let new_project = (!project_id.starts_with("__") && !project_id.starts_with("name:")).then(|| project_id.to_owned());
        rows.push(vec![
            self.ui_button("‹ Semua Project".into(), UiButton::Projects(1)),
            self.ui_button("＋ Baru di sini".into(), UiButton::NewThread(new_project)),
        ]);
        BotReply { text, keyboard: Some(json!(rows)), pending_ticket: None }
    }
    #[cfg(test)]
    fn list(&mut self, value: &Value, page: usize) -> String {
        self.list_reply(value, page).text
    }
    fn list_reply(&mut self, value: &Value, page: usize) -> BotReply {
        const PAGE_SIZE: usize = 20;
        if !self.sync_threads(value) { return "Belum ada thread dibagikan.".into(); }
        if self.threads_cache.is_empty() {
            let keyboard = json!([[
                self.ui_button("🤖 Pilih Agent".into(), UiButton::AgentMenu),
                self.ui_button("＋ Thread baru".into(), UiButton::NewThread(None)),
            ]]);
            return BotReply {
                text: "Belum ada thread. Gunakan /new atau pilih thread di Vanta.".into(),
                keyboard: Some(keyboard),
                pending_ticket: None,
            };
        }
        let pages = self.threads_cache.len().div_ceil(PAGE_SIZE);
        if page > pages { return format!("Hanya ada {pages} halaman. Gunakan /threads.").into(); }
        let page_slice: Vec<ThreadEntry> = self.threads_cache.iter().skip((page - 1) * PAGE_SIZE).take(PAGE_SIZE).cloned().collect();
        let (has_real_projects, all_summaries): (bool, Vec<(String, String, usize, bool)>) = {
            let all_groups = group_threads(&self.threads_cache);
            let real = all_groups.len() > 1 || all_groups.first().is_some_and(|g| g.id != "__default__");
            let items = all_groups.into_iter().map(|g| {
                let is_active = g.threads.iter().any(|t| self.active.as_deref() == Some(&t.id));
                (g.id, g.label, g.threads.len(), is_active)
            }).collect();
            (real, items)
        };
        // Assign aliases strictly when threads are rendered on screen so page numbers stay intuitive.
        for entry in &page_slice {
            self.alias(&entry.id);
        }
        let page_groups = group_threads(&page_slice);
        let mut result = format!("Thread · {page}/{pages} · ketuk tombol atau /use nomor\n");
        for group in &page_groups {
            if has_real_projects {
                result.push_str(&format!("\n📁 {} ({})\n", clipped(&group.label, 52), group.threads.len()));
            } else {
                result.push('\n');
            }
            for entry in &group.threads {
                let id = self.aliases.get(&entry.id).copied().unwrap_or(0);
                let mark = if self.active.as_deref() == Some(&entry.id) { " ✓" } else { "" };
                result.push_str(&format!("{id}. {} · {}{mark}\n", clipped(&entry.title, 68), clipped(&entry.status, 36)));
            }
        }
        let mut rows = Vec::new();
        if all_summaries.len() > 1 {
            // Multiple projects: let the user jump straight into any project in one tap.
            for (gid, label, count, is_active) in all_summaries.iter().take(8) {
                let prefix = if *is_active { "✓ " } else { "📁 " };
                rows.push(vec![self.ui_button(
                    format!("{prefix}{} ({count})", clipped(label, 34)),
                    UiButton::Project(gid.clone(), 1),
                )]);
            }
        } else {
            for entry in page_slice.iter().take(8) {
                let id = self.aliases.get(&entry.id).copied().unwrap_or(0);
                let prefix = if self.active.as_deref() == Some(&entry.id) { "✓ " } else { status_icon(&entry.status) };
                rows.push(vec![self.ui_button(format!("{prefix}{id}. {}", clipped(&entry.title, 40)), UiButton::UseThread(entry.id.clone()))]);
            }
        }
        let mut nav = Vec::new();
        if page > 1 { nav.push(self.ui_button("‹ Sebelumnya".into(), UiButton::Threads(page - 1))); }
        if page < pages {
            result.push_str(&format!("\nBerikutnya /threads {}", page + 1));
            nav.push(self.ui_button("Berikutnya ›".into(), UiButton::Threads(page + 1)));
        }
        if !nav.is_empty() { rows.push(nav); }
        let single_project = (all_summaries.len() == 1).then(|| &all_summaries[0].0)
            .filter(|pid| !pid.starts_with("__") && !pid.starts_with("name:"))
            .cloned();
        rows.push(vec![
            self.ui_button("🤖 Pilih Agent".into(), UiButton::AgentMenu),
            self.ui_button("＋ Thread baru".into(), UiButton::NewThread(single_project)),
        ]);
        BotReply { text: result.trim_end().to_owned(), keyboard: Some(json!(rows)), pending_ticket: None }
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
    fn take_any_decision(&mut self, code: &str) -> Option<(&'static str, Action)> {
        let (kind_cmd, explicit_code) = match code.split_once(':') {
            Some(("r", c)) => ("/reject", c),
            Some(("a", c)) => ("/approve", c),
            Some(("c", c)) => ("/cancel", c),
            _ => {
                let command = match &self.decisions.get(code)?.kind {
                    Kind::Delegation(_) => "/approve",
                    Kind::Cancel(_) => "/cancel",
                };
                (command, code)
            }
        };
        self.take_decision(kind_cmd, explicit_code).map(|action| (kind_cmd, action))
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
    #[cfg(test)]
    fn read(&mut self, thread: &str, alias: &str, value: &Value) -> String {
        self.read_reply(thread, alias, value).text
    }
    fn read_reply(&mut self, thread: &str, alias: &str, value: &Value) -> BotReply {
        let mut out = format!("{}\nStatus: {}\n", clipped(field(value, "title"), 160), clipped(field(value, "status"), 60));
        let mut rows = Vec::new();
        if value["canReply"].as_bool() == Some(true) {
            out.push_str(&format!("Balas: /reply {alias} pesan\n"));
        }
        if let Some(operation) = value["cancelId"].as_str() {
            let code = self.issue(thread, Kind::Cancel(operation.into()));
            out.push_str(&format!("Hentikan tugas ini: /cancel {code}\n"));
            rows.push(vec![self.ui_button("⏹ Hentikan".into(), UiButton::Decision(format!("c:{code}")))]);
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
                    rows.push(vec![
                        self.ui_button("✓ Setujui".into(), UiButton::Decision(format!("a:{code}"))),
                        self.ui_button("✕ Tolak".into(), UiButton::Decision(format!("r:{code}"))),
                    ]);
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
        rows.push(vec![
            self.ui_button("↻ Perbarui".into(), UiButton::ReadThread(thread.to_owned())),
            self.ui_button("≡ Daftar Thread".into(), UiButton::Threads(1)),
        ]);
        BotReply { text: out, keyboard: Some(json!(rows)), pending_ticket: None }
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
        // Same-second activation messages must be accepted.
        assert_eq!(sample_message("private", 42, 42, 100).owner_command(42, 100, 100), Some("/threads"));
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
        view.list(&json!({"threads":[{"id":"first"}]}), 1);
        assert_eq!(view.resolve("1").as_deref(), Some("first"));
        view.list(&json!({"threads":[{"id":"second"}]}), 1);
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
    fn agent_buttons_require_the_owners_private_chat_and_current_session() {
        let update: Update = serde_json::from_value(json!({
            "update_id": 20,
            "callback_query": {
                "id":"tap", "data":"choice", "from":{"id":42,"is_bot":false},
                "message":{"message_id":8,"date":130,"chat":{"id":42,"type":"private"}}
            }
        })).unwrap();
        let mut query = update.callback_query.unwrap();
        assert_eq!(query.owner_message(42, 100), Some(8));
        assert_eq!(query.owner_message(42, 130), Some(8));
        assert_eq!(query.owner_message(42, 131), None);
        query.from.id = 43;
        assert_eq!(query.owner_message(42, 100), None);
        query.from.id = 42;
        query.message.as_mut().unwrap().chat.kind = "group".into();
        assert_eq!(query.owner_message(42, 100), None);
        query.message = None;
        assert_eq!(query.owner_message(42, 100), None);
    }

    #[test]
    fn agent_pages_have_two_columns_and_reject_stale_or_forged_choices() {
        let mut view = BotView::default();
        let list = json!({"agents": (1..=13).map(|i| json!({"number":i,"name":"Agent"})).collect::<Vec<_>>()});
        let rows = view.agent_menu(&list, 0).keyboard.unwrap();
        assert_eq!(rows[0].as_array().unwrap().len(), 2);
        let first = rows[0][0]["callback_data"].as_str().unwrap();
        assert!(first.len() <= 64);
        assert!(view.take_agent_button("/new malicious").is_none());
        let next = rows[6][0]["callback_data"].as_str().unwrap();
        assert!(matches!(view.take_agent_button(next), Some(AgentButton::Page(1))));
        let last = view.agent_menu(&list, 1).keyboard.unwrap();
        assert_eq!(last[0][0]["text"], "13. Agent");
        assert!(view.take_agent_button(first).is_none());
        let back = last[1][0]["callback_data"].as_str().unwrap();
        assert!(matches!(view.take_agent_button(back), Some(AgentButton::Page(0))));
        assert!(view.agent_menu(&json!({"agents":[]}), 0).keyboard.is_none());
    }

    #[test]
    fn agent_selection_shows_model_and_quota_without_local_details() {
        let reply = agent_response(&json!({
            "agent":"My Codex", "model":"Model A", "account":"private-account", "cwd":"private-folder",
            "quota":[
                {"label":"5h","percent":0,"resetIn":"18m"},
                {"label":"7d","percent":73,"resetIn":"4d 2h"},
                {"label":"Other","percent":100,"resetPassed":true}
            ]
        }));
        assert!(reply.contains("Model · Model A"));
        assert!(reply.contains("5h · 0% · reset dalam 18m"));
        assert!(reply.contains("7d · 73% · reset dalam 4d 2h"));
        assert!(reply.contains("Other · 100% · sudah reset"));
        assert!(!reply.contains("private-"));
        for (status, hint) in [
            ("unsupported", "Belum didukung"), ("loading", "Masih dimuat"),
            ("failed", "Gagal dibaca"), ("", "Belum ada data"),
        ] {
            let reply = agent_response(&json!({"agent":"Test", "quotaStatus":status, "quota":[]}));
            assert!(reply.contains(hint) && reply.contains("/new"));
            assert!(!reply.contains('%'));
        }
    }

    #[test]
    fn paged_threads_preserve_selection_until_revoked() {
        let mut view = BotView::default();
        let list = json!({"threads": (0..46).map(|i| json!({"id":i.to_string(),"title":format!("Item {i}")})).collect::<Vec<_>>()});
        let reply = view.list_reply(&list, 3);
        assert!(reply.text.contains("1. Item 40"));
        assert!(reply.keyboard.is_some());
        view.active = view.resolve("1");
        assert!(view.list(&list, 1).contains("/threads 2"));
        assert_eq!(view.active.as_deref(), Some("40"));
        view.list(&json!({"threads":[]}), 1);
        assert!(view.active.is_none());
        assert!(view.resolve("1").is_none());
    }

    #[test]
    fn split_reply_respects_boundaries_and_fences() {
        let code = format!("Intro\n\n```rust\n{}\n```\n\nOutro", (0..12).map(|i| format!("let x{i} = {i};")).collect::<Vec<_>>().join("\n"));
        let (parts, truncated) = split_reply(&code, 90, 4);
        assert!(!truncated);
        assert!(parts.len() >= 2);
        for part in &parts {
            let fence_count = part.lines().filter(|l| l.trim_start().starts_with("```")).count();
            assert_eq!(fence_count % 2, 0, "unbalanced fence in part: {part}");
        }
        let long = "kata ".repeat(200);
        let (parts, truncated) = split_reply(&long, 120, 2);
        assert!(truncated);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].chars().count() <= 120);
        assert!(split_reply("   ", 100, 4).0.is_empty());
        assert_eq!(split_reply("halo", 100, 4), (vec!["halo".to_string()], false));
    }

    #[test]
    fn not_modified_edit_is_ignored_without_error() {
        assert!(is_not_modified(br#"{"ok":false,"error_code":400,"description":"Bad Request: message is not modified: specified new message content..."}"#));
        assert!(!is_not_modified(br#"{"ok":false,"error_code":400,"description":"Bad Request: chat not found"}"#));
        assert!(!is_not_modified(b"not json"));
    }

    #[test]
    fn failed_use_and_new_preserve_active_thread_and_decision_buttons_are_single_use() {
        let mut view = BotView::default();
        view.alias("alpha");
        view.active = Some("alpha".into());
        let reply = view.read_reply("alpha", "1", &json!({
            "title": "Alpha",
            "status": "Menunggu",
            "cancelId": "op-1",
            "proposal": {"id": "prop-1", "tasks": [{"worker": "W", "task": "do work"}]},
        }));
        let kb = reply.keyboard.unwrap();
        let cancel_key = kb[0][0]["callback_data"].as_str().unwrap();
        let reject_key = kb[1][1]["callback_data"].as_str().unwrap();
        let approve_key = kb[1][0]["callback_data"].as_str().unwrap();
        let Some(UiButton::Decision(cancel_code)) = view.take_ui_button(cancel_key) else { panic!("expected cancel decision"); };
        let Some(UiButton::Decision(reject_code)) = view.take_ui_button(reject_key) else { panic!("expected reject decision"); };
        let Some(UiButton::Decision(approve_code)) = view.take_ui_button(approve_key) else { panic!("expected approve decision"); };
        assert!(matches!(view.take_any_decision(&cancel_code), Some(("/cancel", Action::Cancel { operation, .. })) if operation == "op-1"));
        assert!(view.take_any_decision(&cancel_code).is_none());
        assert!(matches!(view.take_any_decision(&reject_code), Some(("/reject", Action::Reject { proposal, .. })) if proposal == "prop-1"));
        // Reject already consumed the shared decision code, so approve must fail.
        assert!(view.take_any_decision(&approve_code).is_none());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn agent_messages_need_an_active_bot_and_wait_for_delivery() {
        let state = TelegramRemote::default();
        assert!(state.notify("halo".into()).await.is_err());
        let (events, mut rx) = mpsc::channel(1);
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id: Uuid::new_v4(), poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events,
        });
        for result in [Ok(()), Err("Telegram menolak permintaan bot.")] {
            let (sent, _) = tokio::join!(state.notify("halo".into()), async {
                let Some(TurnEvent::Notify { text, done }) = rx.recv().await else { panic!("expected notify") };
                assert_eq!(text, "halo");
                done.send(result).unwrap();
            });
            assert_eq!(sent, result);
        }
        // Stopping the bot drops the queue and must not look like a delivery.
        let (sent, _) = tokio::join!(state.notify("halo".into()), async {
            drop(rx.recv().await);
            state.disable();
        });
        assert!(sent.is_err());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn direct_messages_follow_selection_and_answers_are_single_use() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        let (events, mut rx) = mpsc::channel(4);
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events,
        });
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            let result = match action {
                Action::Use { thread } if thread == "old" => json!({"ok":true,"title":"Old"}),
                Action::Agent { choice } if choice.is_empty() => json!({
                    "agents":[{"number":2,"name":"MiniMax Code","selected":true,"accounts":1}]
                }),
                Action::Agent { choice } if matches!(choice.as_str(), "2" | "p:2" | "MiniMax Code") => json!({"agent":"MiniMax Code"}),
                Action::Agent { .. } => json!({"error":"Agent tidak tersedia."}),
                Action::New { text, project: None } if text == "first" => json!({"id":"fresh","agent":"Test","pending":"fresh"}),
                Action::Reply { thread, text } => {
                    assert!(matches!((thread.as_str(), text.as_str()), ("old","@agent hello") | ("fresh","next")));
                    json!({"pending":thread})
                },
                _ => panic!("unexpected action"),
            };
            assert!(bridge.complete(&ticket, result));
            bridge.finish(&ticket, Some("done".into()));
            bridge.finish(&ticket, Some("duplicate".into()));
            true
        });
        let mut view = BotView::default();
        view.alias("old");
        state.execute(&mut view, id, &mock, "test_bot", "/use 1").await.unwrap();
        // A typo in /use must keep the existing active thread.
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/use 99").await.unwrap().text.contains("tidak dikenal"));
        assert_eq!(view.active.as_deref(), Some("old"));
        let menu = state.execute(&mut view, id, &mock, "test_bot", "/agent").await.unwrap();
        let rows = menu.keyboard.unwrap();
        assert_eq!(rows[0][0]["text"], "✓ 2. MiniMax Code");
        let data = rows[0][0]["callback_data"].as_str().unwrap();
        let selection = view.take_agent_button(data).unwrap();
        assert!(view.take_agent_button(data).is_none());
        let selected = state.agent_reply(&mut view, id, &mock, selection).await;
        assert!(selected.text.contains("Agent untuk thread baru · MiniMax Code"));
        assert!(selected.keyboard.is_some());
        assert_eq!(view.active.as_deref(), Some("old"));
        for (cmd, expected) in [
            ("/agent 2", "Agent untuk thread baru · MiniMax Code"),
            ("/agent@test_bot MiniMax Code", "/new"),
            ("/agent 99", "Agent tidak tersedia."),
        ] {
            let response = state.execute(&mut view, id, &mock, "test_bot", cmd).await.unwrap();
            assert!(response.text.contains(expected));
            assert_eq!(view.active.as_deref(), Some("old"));
        }
        for cmd in ["@agent hello", "/new first", "next"] {
            let reply = state.execute(&mut view, id, &mock, "test_bot", cmd).await.unwrap();
            assert!(reply.pending_ticket.is_some());
        }
        for expected_thread in ["old", "fresh", "fresh"] {
            match rx.try_recv().unwrap() {
                TurnEvent::Answer { thread, text, .. } => assert_eq!((thread.as_str(), text.as_str()), (expected_thread, "done")),
                _ => panic!("expected answer"),
            }
        }
        assert!(rx.try_recv().is_err());
        assert!(!Action::New { text: "/shell".into(), project: None }.valid());
        assert!(!Action::New { text: "ok".into(), project: Some("../etc".into()) }.valid());
        assert!(Action::New { text: "ok".into(), project: Some("p1".into()) }.valid());
        state.disable();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn multi_account_agent_picks_provider_before_account() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events: mpsc::channel(1).0,
        });
        let bound = Arc::new(Mutex::new(Option::<String>::None));
        let bound_ref = bound.clone();
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            let result = match action {
                Action::Agent { choice } if choice.is_empty() => json!({
                    "agents": [
                        {"number": 1, "name": "Claude", "selected": false, "accounts": 1},
                        {"number": 2, "name": "Antigravity", "selected": true, "accounts": 3},
                    ]
                }),
                Action::Agent { choice } if matches!(choice.as_str(), "p:2" | "Antigravity") => json!({
                    "provider": "Antigravity",
                    "providerNumber": 2,
                    "accounts": [
                        {"number": 1, "name": "Default", "selected": false},
                        {"number": 2, "name": "work", "selected": true},
                        {"number": 3, "name": "personal", "selected": false},
                    ]
                }),
                Action::Agent { choice } if choice == "a:3" => json!({
                    "provider": "Antigravity",
                    "providerNumber": 2,
                    "fullAccessChoice": {"number": 3, "name": "personal", "defaultFullAccess": false},
                }),
                Action::Agent { choice } if matches!(choice.as_str(), "s:3" | "f:3") => {
                    *bound_ref.lock().unwrap() = Some("agy-personal".into());
                    json!({
                        "agent": "Antigravity (personal)",
                        "model": "Gemini 4",
                        "fullAccess": choice == "f:3",
                    })
                }
                _ => panic!("unexpected action"),
            };
            bridge.complete(&ticket, result);
            true
        });
        let mut view = BotView::default();
        let menu = state.execute(&mut view, id, &mock, "test_bot", "/agent").await.unwrap();
        let rows = menu.keyboard.unwrap();
        assert_eq!(rows[0][0]["text"], "1. Claude");
        assert_eq!(rows[0][1]["text"], "✓ 2. Antigravity (3)");
        let claude_key = rows[0][0]["callback_data"].as_str().unwrap();
        let agy_key = rows[0][1]["callback_data"].as_str().unwrap();
        let agy_btn = view.take_agent_button(agy_key).unwrap();
        assert!(view.take_agent_button(claude_key).is_none());

        // Step 1 -> Step 2 must not bind an account yet.
        let accounts = state.agent_reply(&mut view, id, &mock, agy_btn).await;
        assert!(accounts.text.contains("Pilih akun · Antigravity"));
        assert!(bound.lock().unwrap().is_none());
        let acc_rows = accounts.keyboard.unwrap();
        assert_eq!(acc_rows[0][0]["text"], "Default");
        assert_eq!(acc_rows[1][0]["text"], "✓ work");
        assert_eq!(acc_rows[2][0]["text"], "personal");
        assert_eq!(acc_rows[3][0]["text"], "‹ Daftar Agent");

        // Text command "/agent Antigravity" also opens the account menu without binding.
        let by_name = state.execute(&mut view, id, &mock, "test_bot", "/agent Antigravity").await.unwrap();
        assert!(by_name.text.contains("Pilih akun · Antigravity"));
        assert!(bound.lock().unwrap().is_none());

        // Step 2 back button returns to the provider list cleanly.
        let acc_rows2 = by_name.keyboard.unwrap();
        let personal_key = acc_rows2[2][0]["callback_data"].as_str().unwrap();
        let personal_btn = view.take_agent_button(personal_key).unwrap();
        let prompt = state.agent_reply(&mut view, id, &mock, personal_btn).await;
        assert!(prompt.text.contains("Pilih mode akses · personal"));
        assert!(bound.lock().unwrap().is_none());
        let prompt_rows = prompt.keyboard.unwrap();
        assert_eq!(prompt_rows[0][0]["text"], "Tanpa akses penuh");
        assert_eq!(prompt_rows[1][0]["text"], "Akses penuh");
        assert_eq!(prompt_rows[2][0]["text"], "‹ Pilih akun lain");
        let safe_key = prompt_rows[0][0]["callback_data"].as_str().unwrap().to_owned();
        let safe_btn = view.take_agent_button(&safe_key).unwrap();
        let selected = state.agent_reply(&mut view, id, &mock, safe_btn).await;
        assert!(selected.text.contains("Agent untuk thread baru · Antigravity (personal)"));
        assert!(selected.text.contains("tanpa akses penuh"));
        assert_eq!(bound.lock().unwrap().as_deref(), Some("agy-personal"));

        // Account menu pagination keeps provider context and clears stale buttons.
        let paged = view.agent_account_menu(&json!({
            "provider": "Antigravity",
            "providerNumber": 2,
            "accounts": (1..=9).map(|i| json!({"number": i, "name": format!("acct-{i}"), "selected": i == 1})).collect::<Vec<_>>()
        }), 0);
        let pkb = paged.keyboard.unwrap();
        assert_eq!(pkb[0][0]["text"], "✓ acct-1");
        let next_key = pkb[8][0]["callback_data"].as_str().unwrap();
        assert!(matches!(view.take_agent_button(next_key), Some(AgentButton::AccountPage(ref c, 1)) if c == "p:2"));
        let page2 = view.agent_account_menu(&json!({
            "provider": "Antigravity",
            "providerNumber": 2,
            "accounts": (1..=9).map(|i| json!({"number": i, "name": format!("acct-{i}"), "selected": i == 1})).collect::<Vec<_>>()
        }), 1);
        let p2kb = page2.keyboard.unwrap();
        assert_eq!(p2kb[0][0]["text"], "acct-9");
        let back_key = p2kb[2][0]["callback_data"].as_str().unwrap();
        assert!(matches!(view.take_agent_button(back_key), Some(AgentButton::Page(0))));
        state.disable();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn account_command_picks_account_for_the_agent_in_use() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events: mpsc::channel(1).0,
        });
        let bound = Arc::new(Mutex::new(Option::<String>::None));
        let bound_ref = bound.clone();
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            let result = match action {
                Action::Account { choice } if choice.is_empty() => json!({
                    "provider": "Antigravity",
                    "providerNumber": 2,
                    "accounts": [
                        {"number": 1, "name": "Default", "selected": false},
                        {"number": 2, "name": "work", "selected": true},
                    ]
                }),
                Action::Account { choice } if choice == "1" => json!({
                    "provider": "Antigravity",
                    "providerNumber": 2,
                    "fullAccessChoice": {"number": 1, "name": "Default", "defaultFullAccess": false},
                }),
                Action::Agent { choice } if choice == "s:1" => {
                    *bound_ref.lock().unwrap() = Some("agy-default".into());
                    json!({"agent": "Antigravity (default)", "model": "Gemini 4", "fullAccess": false})
                }
                Action::Agent { choice } if choice == "a:1" => json!({
                    "provider": "Antigravity",
                    "providerNumber": 2,
                    "fullAccessChoice": {"number": 1, "name": "Default", "defaultFullAccess": false},
                }),
                Action::Account { .. } => {
                    json!({"error": "Akun tidak tersedia untuk Agent ini. Kirim /account untuk melihat daftar terbaru."})
                }
                _ => panic!("unexpected action"),
            };
            bridge.complete(&ticket, result);
            true
        });
        let mut view = BotView::default();

        // /account lists only the accounts of the agent in use; nothing binds yet.
        let menu = state.execute(&mut view, id, &mock, "test_bot", "/account").await.unwrap();
        assert!(menu.text.contains("Pilih akun · Antigravity"));
        let rows = menu.keyboard.unwrap();
        assert_eq!(rows[0][0]["text"], "Default");
        assert_eq!(rows[1][0]["text"], "✓ work");
        assert!(bound.lock().unwrap().is_none());

        // Tapping an account opens the access-mode choice; nothing binds yet.
        let default_key = rows[0][0]["callback_data"].as_str().unwrap();
        let default_btn = view.take_agent_button(default_key).unwrap();
        let prompt = state.agent_reply(&mut view, id, &mock, default_btn).await;
        assert!(prompt.text.contains("Pilih mode akses · Default"));
        assert!(bound.lock().unwrap().is_none());
        let prompt_rows = prompt.keyboard.unwrap();
        let safe_key = prompt_rows[0][0]["callback_data"].as_str().unwrap().to_owned();
        let safe_btn = view.take_agent_button(&safe_key).unwrap();
        let selected = state.agent_reply(&mut view, id, &mock, safe_btn).await;
        assert!(selected.text.contains("Agent untuk thread baru · Antigravity (default)"));
        assert_eq!(bound.lock().unwrap().as_deref(), Some("agy-default"));

        // /account <nomor> also asks access mode first, and an unknown one is refused.
        let by_number = state.execute(&mut view, id, &mock, "test_bot", "/account 1").await.unwrap();
        assert!(by_number.text.contains("Pilih mode akses · Default"));
        let missing = state.execute(&mut view, id, &mock, "test_bot", "/account 9").await.unwrap();
        assert!(missing.text.contains("Akun tidak tersedia"));
        state.disable();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn model_command_lists_and_switches_model_for_active_agent() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events: mpsc::channel(1).0,
        });
        let chosen = Arc::new(Mutex::new(Option::<(String, Option<String>)>::None));
        let chosen_ref = chosen.clone();
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            let result = match action {
                Action::Model { choice, thread } if choice.is_empty() => {
                    assert_eq!(thread.as_deref(), Some("thread-1"));
                    json!({
                        "agent": "Antigravity",
                        "current": "gemini-4",
                        "currentLabel": "Gemini 4",
                        "models": [
                            {"number": 1, "id": "gemini-4", "label": "Gemini 4", "selected": true},
                            {"number": 2, "id": "gemini-4-pro", "label": "Gemini 4 Pro", "selected": false},
                        ]
                    })
                }
                Action::Model { choice, thread } if choice == "m:2" => {
                    *chosen_ref.lock().unwrap() = Some((choice, thread));
                    json!({"agent": "Antigravity", "model": "Gemini 4 Pro", "modelId": "gemini-4-pro", "live": true})
                }
                Action::Model { .. } => {
                    json!({"error": "Model tidak tersedia untuk Agent ini. Kirim /model untuk melihat daftar model."})
                }
                _ => panic!("unexpected action"),
            };
            bridge.complete(&ticket, result);
            true
        });
        let mut view = BotView::default();
        view.active = Some("thread-1".into());

        // /model lists the active Agent's models with the current one marked.
        let menu = state.execute(&mut view, id, &mock, "test_bot", "/model").await.unwrap();
        assert!(menu.text.contains("Pilih model · Antigravity"));
        assert!(menu.text.contains("Model aktif: Gemini 4"));
        let rows = menu.keyboard.unwrap();
        assert_eq!(rows[0][0]["text"], "✓ Gemini 4");

        // Tapping another model switches the active thread's model.
        let key = rows[1][0]["callback_data"].as_str().unwrap();
        let button = view.take_agent_button(key).unwrap();
        let switched = state.agent_reply(&mut view, id, &mock, button).await;
        assert!(switched.text.contains("Model aktif diganti ke Gemini 4 Pro"));
        assert_eq!(chosen.lock().unwrap().clone(), Some(("m:2".into(), Some("thread-1".into()))));

        // An unknown model is refused and leaves the thread active.
        let missing = state.execute(&mut view, id, &mock, "test_bot", "/model m:9").await.unwrap();
        assert!(missing.text.contains("Model tidak tersedia"));
        assert_eq!(view.active.as_deref(), Some("thread-1"));
        state.disable();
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
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events: mpsc::channel(1).0,
        });
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            assert!(!bridge.claim(&ticket));
            let v = match action {
                Action::List => json!({"threads":[{"id":"abc","title":"Shared","status":"Siap"}]}),
                Action::Read{thread} => {
                    assert_eq!(thread, "abc");
                    json!({"title":"Shared","status":"Bekerja","cancelId":"op-42","messages":[{"role":"agent","text":"hello"}]})
                },
                Action::Cancel{thread, operation} => {
                    assert_eq!(thread, "abc"); assert_eq!(operation, "op-42"); json!({"ok":true})
                },
                Action::Reply{thread,text} => {
                    assert_eq!(thread, "abc"); assert_eq!(text,"check tests"); json!({"ok":true})
                },
                Action::New { .. } => json!({"error":"Thread baru dinonaktifkan."}),
                _ => panic!("unexpected action"),
            };
            bridge.complete(&ticket,v);
            true
        });
        let mut view = BotView::default();
        let no_active = state.execute(&mut view, id, &mock, "test_bot", "ordinary text").await.unwrap();
        assert!(no_active.text.contains("/use") && no_active.keyboard.is_some());
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads@different_bot").await.is_none());
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads").await.unwrap().text.contains("1. Shared"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/read 1").await.unwrap().text.contains("hello"));
        view.active = Some("abc".into());
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/status").await.unwrap().text.contains("hello"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/stop").await.unwrap().text.contains("penghentian"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/new").await.unwrap().text.contains("dinonaktifkan"));
        assert_eq!(view.active.as_deref(), Some("abc"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/reply 1 /shell").await.unwrap().text.contains("tidak valid"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/reply 1 check tests").await.unwrap().text.contains("diterima"));
        state.disable();
        assert!(!state.claim("previous-ticket"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads").await.unwrap().text.contains("tidak aktif"));
    }

    #[test]
    fn threads_grouped_by_project_with_disambiguation() {
        let mut view = BotView::default();
        let data = json!({"threads": [
            {"id": "t1", "title": "Fix telegram", "status": "Siap", "projectId": "p1", "project": "vanta"},
            {"id": "t2", "title": "Sidebar bug", "status": "Bekerja", "projectId": "p1", "project": "vanta"},
            {"id": "t3", "title": "API check", "status": "Siap", "projectId": "p2", "project": "app"},
            {"id": "t4", "title": "Web UI", "status": "Siap", "projectId": "p3", "project": "app"},
        ]});
        let reply = view.list_reply(&data, 1);
        assert!(reply.text.contains("📁 vanta (2)"));
        assert!(reply.text.contains("📁 app (1) (1)"));
        assert!(reply.text.contains("📁 app (2) (1)"));
        // Multiple projects show project buttons first instead of dumping all threads flat.
        let kb = reply.keyboard.unwrap();
        assert_eq!(kb[0][0]["text"], "📁 vanta (2)");
        let project_key = kb[0][0]["callback_data"].as_str().unwrap();
        let Some(UiButton::Project(pid, 1)) = view.take_ui_button(project_key) else { panic!("expected project button"); };
        assert_eq!(pid, "p1");
        let sub = view.project_reply(&pid, 1);
        assert!(sub.text.contains("Fix telegram") && sub.text.contains("Sidebar bug"));
        assert!(!sub.text.contains("API check"));
        let sub_kb = sub.keyboard.unwrap();
        let new_btn = sub_kb.as_array().unwrap().last().unwrap()[1]["callback_data"].as_str().unwrap();
        assert!(matches!(view.take_ui_button(new_btn), Some(UiButton::NewThread(Some(p))) if p == "p1"));
    }

    #[test]
    fn chat_intents_switch_without_commands_and_avoid_false_positives() {
        assert_eq!(detect_chat_intent(BTN_THREADS), Some(ChatIntent::Threads));
        assert_eq!(detect_chat_intent(BTN_PROJECTS), Some(ChatIntent::Projects));
        assert_eq!(detect_chat_intent(BTN_NEW), Some(ChatIntent::NewThread(None)));
        assert_eq!(detect_chat_intent(BTN_AGENT), Some(ChatIntent::AgentMenu));
        assert_eq!(detect_chat_intent("pindah ke project vanta"), Some(ChatIntent::SwitchProject("vanta".into())));
        assert_eq!(detect_chat_intent("switch to project billing-api"), Some(ChatIntent::SwitchProject("billing-api".into())));
        assert_eq!(detect_chat_intent("buka thread login"), Some(ChatIntent::SwitchThread("login".into())));
        assert_eq!(detect_chat_intent("pindah ke thread 2"), Some(ChatIntent::SwitchThread("2".into())));
        assert_eq!(detect_chat_intent("thread baru di project vanta"), Some(ChatIntent::NewThread(Some("vanta".into()))));
        assert_eq!(detect_chat_intent("daftar thread"), Some(ChatIntent::Threads));
        assert_eq!(detect_chat_intent("daftar project"), Some(ChatIntent::Projects));
        // Normal prompts and questions must go straight to the agent.
        for prompt in [
            "ordinary text",
            "tolong jelaskan cara kerja thread pool di Rust",
            "project apa yang paling cocok untuk belajar async?",
            "pindah fungsi ke project baru,\nlalu rapikan tesnya",
            "@agent hello",
            "next",
        ] {
            assert_eq!(detect_chat_intent(prompt), None, "unexpected intent for: {prompt}");
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn switch_thread_and_project_directly_from_chat() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events: mpsc::channel(1).0,
        });
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            let v = match action {
                Action::List => json!({"threads": [
                    {"id": "t1", "title": "Fix login", "status": "Siap", "projectId": "p1", "project": "vanta"},
                    {"id": "t2", "title": "Check billing", "status": "Siap", "projectId": "p2", "project": "billing"},
                ]}),
                Action::Use { thread } if thread == "t2" => json!({
                    "ok": true, "title": "Check billing", "status": "Siap", "projectId": "p2", "project": "billing"
                }),
                Action::New { text, project } => {
                    assert!(text.is_empty());
                    assert_eq!(project.as_deref(), Some("p2"));
                    json!({"id": "t3", "agent": "Codex", "projectId": "p2", "project": "billing"})
                }
                _ => panic!("unexpected action"),
            };
            bridge.complete(&ticket, v);
            true
        });
        let mut view = BotView::default();
        let proj = state.execute(&mut view, id, &mock, "test_bot", "pindah ke project billing").await.unwrap();
        assert!(proj.text.contains("📁 billing (1)") && proj.text.contains("Check billing"));
        assert_eq!(view.active_project.as_deref(), Some("p2"));
        let sw = state.execute(&mut view, id, &mock, "test_bot", "buka thread billing").await.unwrap();
        assert!(sw.text.contains("Thread aktif") && sw.text.contains("billing"));
        assert_eq!(view.active.as_deref(), Some("t2"));
        let created = state.execute(&mut view, id, &mock, "test_bot", "thread baru di project billing").await.unwrap();
        assert!(created.text.contains("Thread baru") && created.text.contains("billing"));
        assert_eq!(view.active.as_deref(), Some("t3"));
        let filtered = state.execute(&mut view, id, &mock, "test_bot", "/threads vanta").await.unwrap();
        assert!(filtered.text.contains("📁 vanta (1)") && filtered.text.contains("Fix login"));
        state.disable();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn typing_indicator_tracks_pending_turns_and_permission_pause() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        let (events, mut rx) = mpsc::channel(4);
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events,
        });
        assert!(!state.has_pending_turns(id));
        assert!(!state.has_active_typing(id));
        assert!(!state.has_pending_turns(Uuid::new_v4()));
        // A result whose receiver is gone must not leave a stale pending turn typing forever.
        let (tx, rx_lost) = oneshot::channel();
        state.0.lock().unwrap().run.as_mut().unwrap().ticket = Some(Ticket { id: "lost".into(), result: tx, claimed: false });
        drop(rx_lost);
        assert!(state.claim("lost"));
        assert!(!state.complete("lost", json!({"pending":"thread-1"})));
        assert!(!state.has_pending_turns(id));
        let (tx, _rx_live) = oneshot::channel();
        state.0.lock().unwrap().run.as_mut().unwrap().ticket = Some(Ticket { id: "turn".into(), result: tx, claimed: false });
        assert!(state.claim("turn"));
        assert!(state.complete("turn", json!({"pending":"thread-1"})));
        assert!(state.has_pending_turns(id));
        assert!(state.has_active_typing(id));
        // Pausing for desktop approval stops typing spam and emits a progress update.
        state.progress("turn", Some("Menunggu izin di desktop.".into()), true);
        assert!(state.has_pending_turns(id));
        assert!(!state.has_active_typing(id));
        assert!(matches!(rx.try_recv().unwrap(), TurnEvent::Progress { paused: true, text, .. } if text.contains("Menunggu izin")));
        state.progress("turn", None, false);
        assert!(state.has_active_typing(id));
        assert!(matches!(rx.try_recv().unwrap(), TurnEvent::Progress { paused: false, .. }));
        assert!(state.is_pending(id, "turn"));
        state.attach_placeholder(id, "turn", 42, 3);
        state.finish("turn", None);
        assert!(!state.is_pending(id, "turn"));
        assert!(!state.has_pending_turns(id));
        assert!(!state.has_active_typing(id));
        assert!(matches!(rx.try_recv().unwrap(), TurnEvent::Progress { placeholder: Some(42), placeholder_seq: 3, paused: false, .. }));
        state.disable();
    }

    #[test]
    fn placeholder_edit_omits_inline_keyboard_markup() {
        let plain: BotReply = "Balasan agent".into();
        let placeholder_edit = send_body(123, &plain, Some(42), false);
        assert!(placeholder_edit.get("reply_markup").is_none());
        let menu_edit = send_body(123, &plain, Some(42), true);
        assert_eq!(menu_edit["reply_markup"], json!({"inline_keyboard": []}));
        let new_msg = send_body(123, &plain, None, false);
        assert!(new_msg["reply_markup"]["keyboard"].is_array());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn check_thread_access_distinguishes_revoked_from_timeout() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), events: mpsc::channel(1).0,
        });
        let bridge = state.clone();
        let ok_dispatch: Dispatch = Arc::new(move |ticket, _| {
            bridge.claim(&ticket) && bridge.complete(&ticket, json!({"ok": true}))
        });
        assert!(state.check_thread_access(id, "t1", &ok_dispatch).await.is_ok());
        let bridge = state.clone();
        let revoked_dispatch: Dispatch = Arc::new(move |ticket, _| {
            bridge.claim(&ticket) && bridge.complete(&ticket, json!({"error": "revoked"}))
        });
        assert!(matches!(state.check_thread_access(id, "t1", &revoked_dispatch).await, Err((true, _))));
        state.disable();
    }
}
