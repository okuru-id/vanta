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
use tokio::{sync::{mpsc, oneshot, Notify}, task::JoinHandle};
use uuid::Uuid;
use zeroize::Zeroizing;

type Dispatch = Arc<dyn Fn(String, Action) -> bool + Send + Sync>;
const HELP: &str = "Vanta · Akses Telegram
/threads — daftar thread · /threads 2 untuk halaman kedua
/use 1 — pilih thread, lalu kirim teks biasa
/agent — pilih lewat tombol untuk melihat model dan kuota
/new — buat dan pilih thread baru
/new pesan — mulai thread dengan pesan pertama
/read 1 — status, pesan terakhir dan kode aksi
/reply 1 pesan — kirim sekali tanpa berganti thread
/approve kode · /reject kode · /cancel kode";
const REPLY_LIMIT: usize = 3500;
const TICKET_TTL: Duration = Duration::from_secs(4);
const DECISION_TTL: Duration = Duration::from_secs(120);
const MAX_BODY: usize = 512_000;
// Telegram typing status expires after about five seconds; refresh it while a turn runs.
const TYPING_INTERVAL: Duration = Duration::from_secs(4);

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
    // A turn can outlive the short IPC ticket, but never the bot activation.
    pending: HashMap<String, String>,
    started: Arc<Notify>,
    answers: mpsc::Sender<(String, String)>,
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
}
impl From<&str> for BotReply {
    fn from(text: &str) -> Self { Self { text: text.into(), keyboard: None } }
}
impl From<String> for BotReply {
    fn from(text: String) -> Self { Self { text, keyboard: None } }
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
        self.api("getUpdates", json!({ "offset":offset, "timeout":wait, "limit":16, "allowed_updates":["message","callback_query"] })).await
    }
    async fn acknowledge(&self, query: &CallbackQuery, valid: bool) {
        let mut body = json!({"callback_query_id": query.id});
        if !valid { body["text"] = json!("Menu sudah tidak aktif. Kirim /agent lagi."); }
        let _ = tokio::time::timeout(Duration::from_secs(2), self.api::<bool>("answerCallbackQuery", body)).await;
    }
    async fn typing(&self) {
        // Best effort only: a failed typing ping must not surface as a bot error.
        let _ = tokio::time::timeout(Duration::from_secs(2), self.api::<bool>("sendChatAction", json!({"chat_id": self.owner, "action": "typing"}))).await;
    }
    async fn send(&self, reply: BotReply, edit: Option<i64>) -> Result<(), &'static str> {
        let mut body = json!({
            "chat_id": self.owner, "text": clipped(&reply.text, REPLY_LIMIT),
            "link_preview_options": { "is_disabled": true }
        });
        if let Some(rows) = reply.keyboard {
            body["reply_markup"] = json!({"inline_keyboard": rows});
        } else if edit.is_some() {
            body["reply_markup"] = json!({"inline_keyboard": []});
        }
        if let Some(message_id) = edit {
            body["message_id"] = json!(message_id);
            let _: Value = self.api("editMessageText", body).await?;
        } else {
            body["protect_content"] = json!(true);
            let _: Value = self.api("sendMessage", body).await?;
        }
        Ok(())
    }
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
        let start = unix_secs().saturating_add(1);
        let mut control = self.0.lock().unwrap();
        if control.generation != generation { return Err("Aktivasi bot dibatalkan.".into()); }
        ready()?;
        if control.run.is_some() { return Err("Bot Telegram sudah aktif.".into()); }
        let id = Uuid::new_v4();
        let (answers, rx) = mpsc::channel(32);
        let started = Arc::new(Notify::new());
        let poller = tokio::spawn(self.clone().poll(bot, user.username.clone(), id, offset, start, dispatch, rx, started.clone()));
        control.error = None;
        control.run = Some(Running { name: user.username, id, poller, ticket: None, pending: HashMap::new(), started, answers });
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
        if let Some(thread) = &pending { run.pending.insert(id.into(), thread.clone()); }
        if ticket.result.send(result).is_err() {
            if pending.is_some() { run.pending.remove(id); }
            return false;
        }
        if pending.is_some() { run.started.notify_waiters(); }
        true
    }
    pub fn finish(&self, id: &str, text: Option<String>) {
        let mut control = self.0.lock().unwrap();
        let Some(run) = control.run.as_mut() else { return; };
        let Some(thread) = run.pending.remove(id) else { return; };
        if let Some(text) = text {
            if run.answers.try_send((thread, text)).is_err() {
                control.error = Some("Antrean balasan Telegram penuh. Buka thread di Vanta.");
            }
        }
    }
    fn has_pending_turns(&self, run_id: Uuid) -> bool {
        self.0.lock().unwrap().run.as_ref().is_some_and(|run| run.id == run_id && !run.pending.is_empty())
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
    async fn poll(self, bot: Bot, username: String, id: Uuid, mut offset: i64, start: u64, dispatch: Dispatch, mut answers: mpsc::Receiver<(String, String)>, started: Arc<Notify>) {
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
                        if self.has_pending_turns(id) { bot.typing().await; }
                    },
                    _ = started.notified() => {
                        if self.has_pending_turns(id) { bot.typing().await; }
                    },
                    Some((thread, answer)) = answers.recv() => {
                        let Some(alias) = view.aliases.get(&thread) else { continue; };
                        let mut chars = answer.chars().peekable();
                        for part in 1..=4 {
                            // Sharing can change while the reply waits behind other messages.
                            let access = self.request(id, Action::Use { thread: thread.clone() }, &dispatch).await;
                            if !matches!(access, Ok(ref data) if data["ok"] == true) { break; }
                            let body: String = chars.by_ref().take(1900).collect();
                            let more = chars.peek().is_some();
                            let tail = if more && part == 4 { "\n… Buka Vanta untuk membaca selengkapnya." } else { "" };
                            let message = format!("Thread {alias} · Agent\n{body}{tail}");
                            if let Err(error) = bot.send(message.into(), None).await {
                                self.set_error(id, Some(error));
                                break;
                            }
                            tokio::time::sleep(Duration::from_millis(1050)).await;
                            if !more { break; }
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
                        if query.from.id == bot.owner && !query.from.is_bot { bot.acknowledge(&query, false).await; }
                        continue;
                    };
                    let button = query.data.as_deref().and_then(|data| view.take_agent_button(data));
                    bot.acknowledge(&query, button.is_some()).await;
                    let Some(button) = button else { continue; };
                    (Some(self.agent_reply(&mut view, id, &dispatch, button).await), Some(message_id))
                } else {
                    let Some(text) = update.message.as_ref().and_then(|m| m.owner_command(bot.owner, unix_secs(), start)) else { continue; };
                    bot.typing().await;
                    (self.execute(&mut view, id, &dispatch, &username, text).await, None)
                };
                if let Some(reply) = out {
                    if let Err(error) = bot.send(reply, edit).await { self.set_error(id, Some(error)); }
                    // No burst of API sends while draining an authorized queue.
                    tokio::time::sleep(Duration::from_millis(1050)).await;
                }
            }
        }
    }
    async fn agent_reply(&self, view: &mut BotView, id: Uuid, dispatch: &Dispatch, button: AgentButton) -> BotReply {
        let (choice, page) = match button {
            AgentButton::Select(choice) => (choice, 0),
            AgentButton::Page(page) => (String::new(), page),
        };
        match self.request(id, Action::Agent { choice }, dispatch).await {
            Err(error) => error.into(),
            Ok(value) if value["error"].is_string() => clipped(field(&value, "error"), 240).into(),
            Ok(value) if value["agent"].is_string() => agent_response(&value).into(),
            Ok(value) => view.agent_menu(&value, page),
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
            "/start" | "/help" => return Some(HELP.into()),
            "/threads" => {
                if !rest.is_empty() {
                    let Ok(n @ 1..) = rest.parse::<usize>() else { return Some("Gunakan /threads atau /threads 2.".into()); };
                    page = n;
                }
                (Action::List, None)
            }
            "/agent" => {
                let choice = if rest.is_empty() { AgentButton::Page(0) } else { AgentButton::Select(rest.into()) };
                return Some(self.agent_reply(view, id, dispatch, choice).await);
            }
            "/new" => {
                view.active = None;
                (Action::New { text: rest.into() }, None)
            }
            "/use" | "/read" => {
                if command == "/use" { view.active = None; }
                let Some(thread) = view.resolve(rest) else { return Some("Nomor thread tidak dikenal. Jalankan /threads.".into()); };
                let action = if command == "/use" { Action::Use { thread: thread.clone() } }
                    else { Action::Read { thread: thread.clone() } };
                (action, Some(thread))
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
                let Some(thread) = view.active.clone() else {
                    return Some("Pilih thread lewat /threads lalu /use nomor, atau buat dengan /new.".into());
                };
                (Action::Reply { thread, text: text.trim().into() }, None)
            }
        };
        let list = matches!(action, Action::List);
        let response: Option<String> = match self.request(id, action, dispatch).await {
            Err(error) => Some(error.into()),
            Ok(value) if value["error"].is_string() => value["error"].as_str().map(|s| clipped(s, 240)),
            Ok(value) if list => Some(view.list(&value, page)),
            Ok(value) if command == "/new" => {
                let thread = value["id"].as_str()?;
                let alias = view.alias(thread);
                view.active = Some(thread.into());
                let hint = if rest.is_empty() { "Kirim pesan langsung di sini." } else { "Pesan diterima." };
                Some(format!("Thread baru {alias} · {}. {hint}", clipped(field(&value, "agent"), 80)))
            }
            Ok(value) if command == "/use" => {
                view.active = read_thread;
                Some(format!("Thread aktif {rest} · {}\n{} · Kirim pesan langsung di sini.",
                    clipped(field(&value, "title"), 160), field(&value, "status")))
            }
            Ok(value) if value["pending"].is_string() => {
                let alias = view.alias(field(&value, "pending"));
                Some(format!("Pesan diterima · thread {alias}."))
            }
            Ok(value) => match read_thread {
                Some(thread) => Some(view.read(&thread, rest, &value)),
                None => Some("Permintaan diterima oleh Vanta.".into()),
            },
        };
        response.map(BotReply::from)
    }
}

fn agent_response(value: &Value) -> String {
    let name = field(value, "agent");
    let model = value["model"].as_str().filter(|s| !s.is_empty()).unwrap_or("Bawaan Agent");
    let mut out = format!("Agent untuk thread baru · {}\nModel · {}\nSisa kuota", clipped(name, 80), clipped(model, 120));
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
    active: Option<String>,
    next_alias: u64,
    aliases: HashMap<String, u64>,
    decisions: HashMap<String, Decision>,
    agent_buttons: HashMap<String, AgentButton>,
}
enum AgentButton { Select(String), Page(usize) }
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
        text.push_str("\nKetuk tombol untuk melihat model dan sisa kuota.");
        let mut rows = Vec::new();
        for pair in agents[page * PAGE_SIZE..].chunks(2).take(PAGE_SIZE / 2) {
            let mut row = Vec::new();
            for agent in pair {
                let Some(number) = agent["number"].as_u64() else { continue; };
                let mark = if agent["selected"] == true { "✓ " } else { "" };
                let label = format!("{mark}{number}. {}", clipped(field(agent, "name"), 36));
                row.push(self.agent_button(label, AgentButton::Select(number.to_string())));
            }
            if !row.is_empty() { rows.push(row); }
        }
        let mut nav = Vec::new();
        if page > 0 { nav.push(self.agent_button("‹ Sebelumnya".into(), AgentButton::Page(page - 1))); }
        if page + 1 < pages { nav.push(self.agent_button("Berikutnya ›".into(), AgentButton::Page(page + 1))); }
        if !nav.is_empty() { rows.push(nav); }
        BotReply { text, keyboard: Some(json!(rows)) }
    }
    fn resolve(&self, value: &str) -> Option<String> {
        let alias = value.parse::<u64>().ok()?;
        self.aliases.iter().find(|(_, id)| **id == alias).map(|(thread, _)| thread.clone())
    }
    fn alias(&mut self, thread: &str) -> u64 {
        *self.aliases.entry(thread.into()).or_insert_with(|| { self.next_alias += 1; self.next_alias })
    }
    fn list(&mut self, value: &Value, page: usize) -> String {
        let Some(threads) = value["threads"].as_array() else { return "Belum ada thread dibagikan.".into(); };
        let shared: std::collections::HashSet<_> = threads.iter().map(|entry| field(entry, "id")).collect();
        self.aliases.retain(|id, _| shared.contains(id.as_str()));
        if self.active.as_ref().is_some_and(|id| !self.aliases.contains_key(id)) { self.active = None; }
        if threads.is_empty() { return "Belum ada thread. Gunakan /new atau pilih thread di Vanta.".into(); }
        let pages = threads.len().div_ceil(20);
        if page > pages { return format!("Hanya ada {pages} halaman. Gunakan /threads."); }
        let mut result = format!("Thread · {page}/{pages} · pilih dengan /use nomor\n");
        for entry in threads.iter().skip((page - 1) * 20).take(20) {
            let thread = field(entry, "id");
            let id = self.alias(thread);
            let mark = if self.active.as_deref() == Some(thread) { " ✓" } else { "" };
            result.push_str(&format!("\n{id}. {} · {}{mark}", clipped(field(entry, "title"), 68), clipped(field(entry, "status"), 36)));
        }
        if page < pages { result.push_str(&format!("\n\nBerikutnya /threads {}", page + 1)); }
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
        assert!(view.list(&list, 3).contains("1. Item 40"));
        view.active = view.resolve("1");
        assert!(view.list(&list, 1).contains("/threads 2"));
        assert_eq!(view.active.as_deref(), Some("40"));
        view.list(&json!({"threads":[]}), 1);
        assert!(view.active.is_none());
        assert!(view.resolve("1").is_none());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn direct_messages_follow_selection_and_answers_are_single_use() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        let (answers, mut rx) = mpsc::channel(4);
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), answers,
        });
        let bridge = state.clone();
        let mock: Dispatch = Arc::new(move |ticket, action| {
            assert!(bridge.claim(&ticket));
            let result = match action {
                Action::Use { thread } if thread == "old" => json!({"ok":true,"title":"Old"}),
                Action::Agent { choice } if choice.is_empty() => json!({
                    "agents":[{"number":2,"name":"MiniMax Code","selected":true}]
                }),
                Action::Agent { choice } if choice == "2" || choice == "MiniMax Code" => json!({"agent":"MiniMax Code"}),
                Action::Agent { .. } => json!({"error":"Agent tidak tersedia."}),
                Action::New { text } if text == "first" => json!({"id":"fresh","agent":"Test","pending":"fresh"}),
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
        let menu = state.execute(&mut view, id, &mock, "test_bot", "/agent").await.unwrap();
        let rows = menu.keyboard.unwrap();
        assert_eq!(rows[0][0]["text"], "✓ 2. MiniMax Code");
        let data = rows[0][0]["callback_data"].as_str().unwrap();
        let selection = view.take_agent_button(data).unwrap();
        assert!(view.take_agent_button(data).is_none());
        let selected = state.agent_reply(&mut view, id, &mock, selection).await;
        assert!(selected.text.contains("Agent untuk thread baru · MiniMax Code"));
        assert!(selected.keyboard.is_none());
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
            assert!(state.execute(&mut view, id, &mock, "test_bot", cmd).await.is_some());
        }
        for thread in ["old", "fresh", "fresh"] {
            assert_eq!(rx.try_recv().unwrap(), (thread.to_string(), "done".to_string()));
        }
        assert!(rx.try_recv().is_err());
        assert!(!Action::New { text: "/shell".into() }.valid());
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
            pending: HashMap::new(), started: Arc::new(Notify::new()), answers: mpsc::channel(1).0,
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
        assert!(state.execute(&mut view, id, &mock, "test_bot", "ordinary text").await.unwrap().text.contains("/use"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads@different_bot").await.is_none());
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads").await.unwrap().text.contains("1. Shared"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/read 1").await.unwrap().text.contains("hello"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/reply 1 /shell").await.unwrap().text.contains("tidak valid"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/reply 1 check tests").await.unwrap().text.contains("diterima"));
        state.disable();
        assert!(!state.claim("previous-ticket"));
        assert!(state.execute(&mut view, id, &mock, "test_bot", "/threads").await.unwrap().text.contains("tidak aktif"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn typing_indicator_tracks_pending_turns() {
        let state = TelegramRemote::default();
        let id = Uuid::new_v4();
        let (answers, _rx) = mpsc::channel(4);
        state.0.lock().unwrap().run = Some(Running {
            name: "test_bot".into(), id, poller: tokio::spawn(std::future::pending()), ticket: None,
            pending: HashMap::new(), started: Arc::new(Notify::new()), answers,
        });
        assert!(!state.has_pending_turns(id));
        assert!(!state.has_pending_turns(Uuid::new_v4()));
        // A result whose receiver is gone must not leave a stale pending turn typing forever.
        let (tx, rx) = oneshot::channel();
        state.0.lock().unwrap().run.as_mut().unwrap().ticket = Some(Ticket { id: "lost".into(), result: tx, claimed: false });
        drop(rx);
        assert!(state.claim("lost"));
        assert!(!state.complete("lost", json!({"pending":"thread-1"})));
        assert!(!state.has_pending_turns(id));
        let (tx, _rx) = oneshot::channel();
        state.0.lock().unwrap().run.as_mut().unwrap().ticket = Some(Ticket { id: "turn".into(), result: tx, claimed: false });
        assert!(state.claim("turn"));
        assert!(state.complete("turn", json!({"pending":"thread-1"})));
        assert!(state.has_pending_turns(id));
        state.finish("turn", None);
        assert!(!state.has_pending_turns(id));
        state.disable();
    }
}
