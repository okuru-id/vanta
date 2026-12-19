use super::*;
#[path = "tui_composer.rs"]
mod composer;
#[path = "tui_markdown.rs"]
mod markdown;
#[path = "tui_selection.rs"]
mod selection;
use composer::{Composer, Draft};
use crossterm::{
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
        Event, KeyCode as Key, KeyEventKind, KeyModifiers as Mods, MouseEventKind,
    },
    execute,
};
use ratatui::{
    prelude::*,
    widgets::{Block, BorderType, Clear, List, ListState, Paragraph, Wrap},
};
use std::{collections::VecDeque, sync::mpsc::Receiver, time::Instant};
use tui_textarea::TextArea;

pub(super) fn threads(dir: &Path) -> Result<Vec<Value>, String> {
    let raw = crate::db::kv_get(THREADS.into())?.unwrap_or_else(|| "[]".into());
    let mut rows: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    rows.retain(|t| {
        t["archivedAt"].is_null()
            && t["parentId"].is_null()
            && t["orchestrator"].is_null()
            && t["cwd"].as_str().is_some_and(|path| {
                Path::new(path) == dir
                    || (Path::new(path).is_absolute()
                        && Path::new(path).canonicalize().is_ok_and(|p| p == dir))
            })
    });
    Ok(rows)
}
const THREADS: &str = "vanta-agent-threads";
pub(super) fn thread_label(t: &Value) -> String {
    format!(
        "{}  {}  {}",
        t["id"].as_str().unwrap_or(""),
        t["profile"]["name"].as_str().unwrap_or(""),
        t["title"].as_str().unwrap_or("")
    )
}

fn transcript(history: &[Value]) -> String {
    let mut lines = Vec::new();
    let mut budget = 12000;
    for entry in history.iter().rev() {
        let Some(role @ ("user" | "agent" | "report")) = entry["role"].as_str() else {
            continue;
        };
        let Some(text) = entry["text"].as_str().filter(|s| !s.trim().is_empty()) else {
            continue;
        };
        let limit = if lines.len() < 4 { 2500 } else { 500 };
        let line = format!("{role}: {}", text.chars().take(limit).collect::<String>());
        let size = line.chars().count() + 1;
        if size > budget {
            break;
        }
        budget -= size;
        lines.push(line);
    }
    lines.reverse();
    lines.join("\n")
}

struct Conversation {
    thread: Value,
    next: usize,
    fresh: bool,
}

impl Conversation {
    // Commit the pair and index together. Reload the index under a write lock so
    // independent CLI processes creating threads cannot discard each other's rows.
    fn save(&mut self, message: &str, answer: &str, tokens: Option<u64>) -> Result<(), String> {
        use crate::db::{chat_history_range, db, kv_read, kv_write};
        let mut conn = db()?.lock().unwrap();
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
        let mut rows: Vec<Value> =
            serde_json::from_str(&kv_read(&tx, THREADS)?.unwrap_or_else(|| "[]".into()))
                .map_err(|e| e.to_string())?;
        let id = self.thread["id"]
            .as_str()
            .ok_or("Missing thread ID")?
            .to_owned();
        if self.fresh {
            self.thread["title"] = message
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(72)
                .collect::<String>()
                .into();
            rows.insert(0, self.thread.clone());
        } else {
            let index = rows
                .iter()
                .position(|r| {
                    r["id"] == id
                        && r["archivedAt"].is_null()
                        && r["profile"]["id"] == self.thread["profile"]["id"]
                        && r["cwd"] == self.thread["cwd"]
                })
                .ok_or("Thread changed or removed. Reopen it.")?;
            let row = rows.remove(index);
            rows.insert(0, row);
        }
        let (prefix, _) = chat_history_range(&id);
        if kv_read(&tx, &format!("{prefix}{:020}", self.next))?.is_some() {
            return Err("Thread updated elsewhere. Resume it again.".into());
        }
        for (i, (role, text)) in [("user", message), ("agent", answer)]
            .into_iter()
            .enumerate()
        {
            let mut entry = json!({"role":role,"text":text});
            if role == "agent" {
                entry["promptTokens"] = json!(tokens);
            }
            kv_write(
                &tx,
                &format!("{prefix}{:020}", self.next + i),
                Some(&entry.to_string()),
            )?;
        }
        kv_write(&tx, THREADS, Some(&Value::Array(rows).to_string()))?;
        tx.commit().map_err(|e| e.to_string())?;
        self.next += 2;
        self.fresh = false;
        Ok(())
    }
}

enum Update {
    Quota(Result<Value, String>),
    Files(Vec<String>),
    Acp(Value),
    Ready(Result<Value, String>),
    Model(String, Result<Value, String>),
    Done(Result<Value, String>),
}
#[derive(Clone)]
struct Stream(Sender<Update>);
impl Notify for Stream {
    #[cfg(unix)]
    fn launch(command: &str, env: &HashMap<String, String>) -> Command {
        terminal_shell(command, env)
    }
    fn notify(&self, payload: Value) {
        let _ = self.0.send(Update::Acp(payload));
    }
    fn permission(&self, _: &Agent, id: &Value, params: &Value) {
        self.notify(json!({"permission":id,"params":params}))
    }
}

struct Session {
    quota_tx: std::sync::mpsc::SyncSender<()>,
    agent: Arc<Agent>,
    tx: Sender<Update>,
    rx: Receiver<Update>,
    id: Option<Value>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.agent.stop();
    }
}

#[derive(Clone, Copy)]
enum Browse {
    Resume,
    Models,
    Commands,
    Skills,
}

struct Picker {
    kind: Browse,
    query: String,
    items: Vec<(String, String)>,
}

impl Picker {
    fn filtered(&self) -> impl Iterator<Item = &(String, String)> {
        let query = self.query.to_lowercase();
        self.items.iter().filter(move |(key, label)| {
            query.is_empty()
                || label.to_lowercase().contains(&query)
                || key.to_lowercase().contains(&query)
        })
    }
}

// Match the desktop's tokenUsage.ts. Context occupancy (used/size) is not turn usage.
#[derive(Default)]
struct TurnTokens {
    total: Option<u64>,
    parts: [Option<u64>; 5],
}

impl TurnTokens {
    fn record(&mut self, usage: &Value, is_final: bool) -> bool {
        let pick = |names: &[&str]| names.iter().find_map(|&name| usage[name].as_u64());
        let total = pick(&["totalTokens", "total_tokens"]);
        let parts = [
            pick(&[
                "inputTokens",
                "input_tokens",
                "promptTokens",
                "prompt_tokens",
            ]),
            pick(&[
                "outputTokens",
                "output_tokens",
                "completionTokens",
                "completion_tokens",
            ]),
            pick(&[
                "cachedReadTokens",
                "cacheReadTokens",
                "cached_read_tokens",
                "cache_read_input_tokens",
                "cachedTokens",
                "cached_tokens",
                "cacheRead",
            ]),
            pick(&[
                "cachedWriteTokens",
                "cacheWriteTokens",
                "cached_write_tokens",
                "cache_creation_input_tokens",
                "cacheWrite",
            ]),
            pick(&["thoughtTokens", "thought_tokens"]),
        ];
        if total.is_none() && parts.iter().all(Option::is_none) {
            return false;
        }
        if is_final && parts[0].is_some() && parts[1].is_some() {
            self.total = None;
        }
        // Streaming updates are snapshots, not increments.
        let merge = |old: Option<u64>, new: Option<u64>| {
            if is_final {
                new.or(old)
            } else {
                old.max(new)
            }
        };
        self.total = merge(self.total, total);
        for (old, new) in self.parts.iter_mut().zip(parts) {
            *old = merge(*old, new);
        }
        true
    }

    fn finish(&mut self, result: Option<&Value>) -> Option<u64> {
        if let Some(result) = result {
            for source in [
                &result["usage"],
                &result["_meta"]["usage"],
                &result["_meta"]["quota"]["token_count"],
            ] {
                if self.record(source, true) {
                    break;
                }
            }
        }
        self.total.or_else(|| {
            self.parts
                .iter()
                .flatten()
                .copied()
                .reduce(u64::saturating_add)
        })
    }
}

fn token_label(tokens: Option<u64>) -> String {
    tokens.map_or_else(|| "— token".into(), |count| format!("{count} token"))
}

#[derive(Default)]
struct Details {
    quota: quota::Reading,
    tokens: TurnTokens,
    model_id: String,
    current: String,
    models: Vec<(String, String)>,
    commands: Vec<(String, String)>,
    usage: String,
    plan: Vec<String>,
    tools: Vec<(String, String, String)>,
    changing: bool,
    timeline: VecDeque<String>,
    started: Option<Instant>,
    tool_count: usize,
    phase: String,
}

impl Details {
    fn elapsed(&self) -> String {
        let secs = self.started.map_or(0, |start| start.elapsed().as_secs());
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }

    fn record(&mut self, label: &str) {
        if self.timeline.len() == 500 {
            self.timeline.pop_front();
        }
        self.timeline
            .push_back(format!("{}  {}", self.elapsed(), preview(label)));
    }

    fn phase(&mut self, label: &str) {
        if self.phase != label {
            self.record(label);
            self.phase = label.into();
        }
    }

    fn models(&mut self, options: &Value, legacy: &Value) {
        let option = options
            .as_array()
            .into_iter()
            .flatten()
            .find(|o| o["category"] == "model" || o["id"] == "model");
        let list = if let Some(o) = option {
            self.model_id = o["id"].as_str().unwrap_or_default().into();
            self.current = o["currentValue"].as_str().unwrap_or_default().into();
            &o["options"]
        } else if legacy.is_object() {
            self.model_id.clear();
            self.current = legacy["currentModelId"].as_str().unwrap_or_default().into();
            &legacy["availableModels"]
        } else {
            return;
        };
        self.models = list
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|o| {
                o["options"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(std::slice::from_ref(o))
            })
            .filter_map(|o| {
                let id = o["value"].as_str().or_else(|| o["modelId"].as_str())?;
                Some((id.into(), o["name"].as_str().unwrap_or(id).into()))
            })
            .collect();
    }

    fn event(&mut self, u: &Value) {
        match u["sessionUpdate"].as_str() {
            Some("config_option_update") => self.models(&u["configOptions"], &Value::Null),
            Some("available_commands_update") => {
                self.commands = u["availableCommands"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| {
                        let name = c["name"].as_str().filter(|name| {
                            !name.is_empty() && !name.contains(char::is_whitespace)
                        })?;
                        let desc = c["description"].as_str().unwrap_or_default();
                        Some((format!("/{name}"), format!("/{name}  {desc}")))
                    })
                    .collect();
            }
            Some("usage_update") => {
                if let (Some(used), Some(size)) = (u["used"].as_u64(), u["size"].as_u64()) {
                    self.usage = format!("Konteks {used}/{size} token");
                }
            }
            Some("agent_thought_chunk") => self.phase("Berpikir"),
            Some("agent_message_chunk") => self.phase("Menulis jawaban"),
            Some("plan") => {
                self.plan = u["entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| {
                        let mark = match e["status"].as_str() {
                            Some("completed") => "✓",
                            Some("in_progress") => "▶",
                            _ => "○",
                        };
                        Some(format!("{mark} {}", e["content"].as_str()?))
                    })
                    .collect();
                self.record(&format!("Rencana diperbarui · {} langkah", self.plan.len()));
            }
            Some("tool_call" | "tool_call_update") => {
                let Some(id) = u["toolCallId"].as_str() else {
                    return;
                };
                // An agent can reuse tool IDs in a later turn.
                let first = self.tools.len().saturating_sub(self.tool_count);
                let index = self.tools[first..]
                    .iter()
                    .position(|t| t.0 == id)
                    .map(|i| first + i);
                if index.is_none() {
                    self.tool_count += 1;
                    if self.tools.len() == 50 {
                        self.tools.remove(0);
                    }
                    self.tools
                        .push((id.into(), "Tool".into(), "pending".into()));
                }
                let last = self.tools.len() - 1;
                let tool = &mut self.tools[index.unwrap_or(last)];
                let before = tool.clone();
                if let Some(title) = u["title"].as_str() {
                    tool.1 = title.into();
                }
                if let Some(status) = u["status"].as_str() {
                    tool.2 = status.into();
                }
                if index.is_none() || *tool != before {
                    let label = format!("{}  {}", tool.2, tool.1);
                    self.phase = label.clone();
                    self.record(&label);
                }
            }
            _ => {}
        }
    }

    fn activity(&self) -> Vec<String> {
        let mut lines = vec![if self.usage.is_empty() {
            "Konteks belum dilaporkan".into()
        } else {
            self.usage.clone()
        }];
        lines.extend(self.quota.lines.iter().cloned());
        lines.push(format!("Rencana ({})", self.plan.len()));
        lines.extend(self.plan.iter().cloned());
        lines.push(format!("Tool terbaru ({})", self.tools.len()));
        lines.extend(
            self.tools
                .iter()
                .rev()
                .map(|(_, title, status)| format!("{status}  {title}")),
        );
        lines
    }
}

fn preview(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(160)
        .collect()
}

enum Menu {
    Profiles(Vec<usize>),
    Browse(Picker),
    Activity,
    Timeline,
    Queue,
    Permission(Value),
}

// Braille cells sampled from the four paths in ui/public/favicon.svg.
const VANTA_MARK: [&str; 7] = [
    "⠱⣦⣀⠀⠀⠀⠀⣠⣄⠀⠀⠀⠀⣀⣴⠎",
    "⠀⠘⣿⣿⣶⣄⠠⣿⣿⠄⣠⣶⣿⣿⠃⠀",
    "⠀⠀⠘⢿⣿⣿⣷⡝⢫⣾⣿⣿⡿⠃⠀⠀",
    "⠀⠀⠀⠈⠙⢿⣿⣿⣿⣿⡿⠋⠁⠀⠀⠀",
    "⠀⠀⠀⠀⠀⠀⢨⣿⣿⡅⠀⠀⠀⠀⠀⠀",
    "⠀⠀⠀⠀⠀⠀⢿⣿⣿⡿⠀⠀⠀⠀⠀⠀",
    "⠀⠀⠀⠀⠀⠀⠈⠻⠟⠁⠀⠀⠀⠀⠀⠀",
];

fn wrapped_rows(text: &str, width: u16) -> usize {
    text.lines()
        .map(|line| {
            Paragraph::new(Line::from(line))
                .wrap(Wrap { trim: false })
                .line_count(width)
        })
        .sum()
}

#[derive(Default)]
struct StreamedAnswer {
    text: String,
    message_id: Option<String>,
    interrupted: bool,
}

impl StreamedAnswer {
    fn append(&mut self, chunk: &str, id: Option<&str>) {
        if chunk.is_empty() {
            return;
        }
        // ACP chunks can split a word. Separate messages, never individual tokens.
        let new_message = match (self.message_id.as_deref(), id) {
            (Some(previous), Some(current)) => previous != current,
            _ => self.interrupted,
        };
        if new_message && !self.text.is_empty() {
            let trailing = self.text.bytes().rev().take_while(|&b| b == b'\n').count();
            let leading = chunk.bytes().take_while(|&b| b == b'\n').count();
            for _ in trailing + leading..2 {
                self.text.push('\n');
            }
        }
        if new_message || id.is_some() && self.message_id.as_deref() != id {
            self.message_id = id.map(str::to_owned);
        }
        self.interrupted = false;
        self.text.push_str(chunk);
    }
}

struct App {
    dir: String,
    profiles: Vec<Profile>,
    rows: Vec<Value>,
    chat: Option<Conversation>,
    session: Option<Session>,
    details: Details,
    messages: Vec<(String, String)>,
    context: String,
    pending: Option<String>,
    queue: VecDeque<Draft>,
    composer: Composer,
    selection: selection::Selection,
    rendered: HashMap<usize, Vec<Line<'static>>>,
    cancelling: bool,
    answer: StreamedAnswer,
    status: String,
    log: String,
    menu: Option<Menu>,
    selected: usize,
    editor: TextArea<'static>,
    suggestion: Option<usize>,
    scroll: usize,
    viewport: Rect,
    tick: usize,
}

fn editor() -> TextArea<'static> {
    let mut input = TextArea::default();
    input.set_cursor_line_style(Style::default());
    input.set_placeholder_text("Tulis pesan atau /resume …");
    input
}

impl App {
    fn select_profile(&mut self, key: Option<&str>) -> Result<(), String> {
        let profiles = &self.profiles;
        if let Some(name) = key {
            if let Some(i) = profiles.iter().position(|p| p.id == name).or_else(|| {
                profiles
                    .iter()
                    .position(|p| p.name.eq_ignore_ascii_case(name))
            }) {
                return self.open(i, None);
            }
        }
        let choices: Vec<_> = profiles
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                key.is_none_or(|name| {
                    p.name
                        .to_lowercase()
                        .starts_with(&format!("{} (", name.to_lowercase()))
                })
            })
            .map(|(i, _)| i)
            .collect();
        if choices.is_empty() {
            return Err("Profil tidak ditemukan. Coba vanta agent list.".into());
        }
        if choices.len() == 1 {
            return self.open(choices[0], None);
        }
        if key.is_none() {
            if let Some(i) = profiles.iter().position(|p| {
                self.rows
                    .first()
                    .is_some_and(|t| t["profile"]["id"] == p.id)
            }) {
                return self.open(i, None);
            }
        }
        self.menu = Some(Menu::Profiles(choices));
        self.selected = 0;
        Ok(())
    }

    fn resume(&mut self, i: usize) -> Result<(), String> {
        let row = self.rows.get(i).ok_or("Belum ada thread di folder ini.")?;
        let index = self
            .profiles
            .iter()
            .position(|p| row["profile"]["id"] == p.id)
            .ok_or("Profil thread sudah tidak tersedia.")?;
        self.open(index, Some(row.clone()))
    }

    fn open(&mut self, index: usize, row: Option<Value>) -> Result<(), String> {
        let profile = self.profiles[index].clone();
        let fresh = row.is_none();
        let thread=row.unwrap_or_else(||json!({"id":uuid::Uuid::new_v4().to_string(),"profile":profile,"cwd":self.dir,"title":"Thread baru"}));
        let id = thread["id"].as_str().ok_or("Invalid thread ID")?;
        if !self.queue.is_empty()
            && self
                .chat
                .as_ref()
                .is_some_and(|chat| chat.thread["id"] != id)
        {
            return Err("Selesaikan atau hapus antrean sebelum pindah thread (Ctrl+G).".into());
        }
        let raw =
            crate::db::kv_get(format!("vanta-agent-history-{id}"))?.unwrap_or_else(|| "[]".into());
        let history: Vec<Value> = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        let mut env = environment(&profile)?;
        let (command, jcode_home) = profile.jcode_launch(&mut env)?;
        let (tx, rx) = channel();
        let agent = Agent::spawn(Stream(tx.clone()), &command, &self.dir, &env, jcode_home)?;
        // Coalesce refreshes while a log scan or agy subprocess is running.
        let source = quota::Source::new(&profile, &env);
        let (quota_tx, requests) = std::sync::mpsc::sync_channel(1);
        let updates = tx.clone();
        std::thread::spawn(move || {
            while requests.recv().is_ok() {
                if updates.send(Update::Quota(source.read())).is_err() {
                    break;
                }
            }
        });
        let _ = quota_tx.try_send(());
        self.session = Some(Session {
            quota_tx,
            agent: agent.clone(),
            tx: tx.clone(),
            rx,
            id: None,
        });
        self.details = Details::default();
        self.details.quota.lines.push("Memuat kuota…".into());
        self.context = transcript(&history);
        self.messages.clear();
        self.rendered.clear();
        self.composer = Composer::default();
        if let Some(home) = dirs::home_dir() {
            self.composer.skills = read_skills_dir(&home.join(".agents/skills"));
        }
        let files_tx = tx.clone();
        let root = self.dir.clone();
        std::thread::spawn(move || {
            if let Ok(files) = project_files(&root) {
                let _ = files_tx.send(Update::Files(files));
            }
        });
        for entry in &history {
            let (Some(role @ ("user" | "agent" | "report")), Some(text)) =
                (entry["role"].as_str(), entry["text"].as_str())
            else {
                continue;
            };
            self.messages.push((role.into(), text.into()));
            if role == "agent" && entry.get("promptTokens").is_some() {
                self.messages.push((
                    "activity".into(),
                    token_label(entry["promptTokens"].as_u64()),
                ));
            }
        }
        self.chat = Some(Conversation {
            thread,
            next: history.len(),
            fresh,
        });
        self.status = "Menghubungkan".into();
        self.log.clear();
        self.scroll = 0;
        self.menu = None;
        self.editor = editor();
        self.suggestion = Some(0);
        let dir = self.dir.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Update::Ready(connect(&agent, &dir, &profile)));
        });
        Ok(())
    }

    fn submit(&mut self, draft: Draft) -> Result<(), String> {
        if self.details.changing {
            return Err("Tunggu pergantian model.".into());
        }
        let session = self.session.as_ref().ok_or("Pilih Agent dengan Ctrl+A.")?;
        let id = session.id.clone().ok_or("Agent belum siap.")?;
        let message = draft.label();
        let skill = self.leading_skill(&draft.text);
        let body = if let Some(skill) = skill {
            let args = message[1 + skill.name.len()..].trim_start();
            format!(
                "Use the skill \"{}\" ({}).\n\n{args}",
                skill.name, skill.path
            )
        } else {
            message.clone()
        };
        let text = if self.context.is_empty() || (skill.is_none() && message.starts_with('/')) {
            body
        } else {
            format!(
                "Earlier conversation (local transcript):\n{}\n\n{body}",
                self.context
            )
        };
        let prompt = self.composer.prompt(&self.dir, &draft, text, skill)?;
        self.scroll = 0;
        self.details.started = Some(Instant::now());
        self.details.tool_count = 0;
        self.details.tokens = TurnTokens::default();
        self.details.phase.clear();
        self.details.plan.clear();
        self.details.record(&format!("◆ {}", preview(&message)));
        self.cancelling = false;
        self.pending = Some(message);
        self.status = "Memproses".into();
        let agent = session.agent.clone();
        let tx = session.tx.clone();
        std::thread::spawn(move || {
            let result = agent.request(
                "session/prompt",
                json!({"sessionId":id,"prompt":prompt}),
                PROMPT_TIMEOUT,
            );
            let _ = tx.send(Update::Done(result));
        });
        Ok(())
    }

    fn send_next(&mut self) -> Result<(), String> {
        if let Some(message) = self.queue.front() {
            let offset = self.scroll;
            self.submit(message.clone())?;
            if offset > 0 {
                // A queued turn adds the prompt and two headers with spacers.
                self.scroll = offset
                    + 4
                    + wrapped_rows(
                        self.pending.as_deref().unwrap_or_default(),
                        self.viewport.width,
                    );
            }
            self.queue.pop_front();
            if matches!(self.menu, Some(Menu::Queue)) {
                self.selected = self.selected.saturating_sub(1);
            }
        }
        Ok(())
    }

    fn update(&mut self, event: Update) -> Result<(), String> {
        match event {
            Update::Quota(result) => self.details.quota.refresh(result),
            Update::Files(files) => self.composer.files = files,
            Update::Ready(result) => {
                if result.is_err() {
                    self.session = None;
                    self.status = "Terputus".into()
                }
                let info = result?;
                self.composer.supports_images = info["image"] == true;
                self.details.models(&info["configOptions"], &info["models"]);
                if let Some(s) = &mut self.session {
                    s.id = Some(info["sessionId"].clone());
                    self.status = "Siap".into()
                }
            }
            Update::Model(value, result) => {
                self.details.changing = false;
                self.status = "Siap".into();
                let options = result?;
                self.details.current = value;
                self.details.models(&options, &Value::Null);
            }
            Update::Done(result) => {
                self.refresh_quota();
                if self.selection.notice.is_some() {
                    self.selection.clear();
                }
                let Some(message) = self.pending.take() else {
                    return Ok(());
                };
                self.rendered.remove(&self.messages.len());
                let answer = std::mem::take(&mut self.answer).text;
                self.status = "Siap".into();
                self.messages.push(("user".into(), message.clone()));
                if !answer.is_empty() {
                    self.messages.push(("agent".into(), answer.clone()))
                }
                let cancelled = result
                    .as_ref()
                    .is_ok_and(|v| v["stopReason"] == "cancelled");
                let outcome = if cancelled {
                    "Dibatalkan"
                } else if result.is_err() || answer.is_empty() {
                    "Gagal"
                } else {
                    "Selesai"
                };
                self.details.record(outcome);
                let tokens = self.details.tokens.finish(result.as_ref().ok());
                let summary = format!(
                    "{outcome} · {} · {} tool · {}",
                    self.details.elapsed(),
                    self.details.tool_count,
                    token_label(tokens)
                );
                if self.scroll > 0 {
                    self.scroll += wrapped_rows(&format!("  ◇ {summary}"), self.viewport.width);
                    if answer.is_empty() {
                        self.scroll = self.scroll.saturating_sub(2);
                    }
                }
                self.messages.push(("activity".into(), summary));
                self.details.started = None;
                if result.is_err() || answer.is_empty() {
                    self.status = "Gagal".into();
                }
                result?;
                if cancelled {
                    self.status = "Dibatalkan".into();
                    return Ok(());
                }
                if !message.starts_with('/') || self.leading_skill(&message).is_some() {
                    self.context.clear()
                }
                if answer.is_empty() {
                    return Err("Agent tidak mengirim jawaban teks.".into());
                }
                if let Some(chat) = &mut self.chat {
                    chat.save(&message, &answer, tokens)?;
                    self.rows = threads(Path::new(&self.dir))?;
                }
                if !self.cancelling {
                    self.send_next()?;
                }
            }
            Update::Acp(v) => {
                let u = &v["params"]["update"];
                self.details.event(u);
                if let Some(limit) = u["_meta"].get("_claude/rateLimit") {
                    self.details.quota.update_claude(limit);
                    self.refresh_quota();
                }
                if self.pending.is_some() {
                    if let Some(usage) = u["_meta"].get("usage").or_else(|| u.get("usage")) {
                        self.details.tokens.record(usage, false);
                    }
                }
                if matches!(
                    u["sessionUpdate"].as_str(),
                    Some("agent_thought_chunk" | "plan" | "tool_call" | "tool_call_update")
                ) {
                    self.answer.interrupted = true;
                }
                if matches!(self.menu, Some(Menu::Activity)) {
                    self.selected = self
                        .selected
                        .min(self.details.activity().len().saturating_sub(1));
                }
                if v.get("permission").is_some() {
                    if matches!(self.menu, Some(Menu::Permission(_))) {
                        self.reply(&v, None)?;
                    } else {
                        self.selected = v["params"]["options"]
                            .as_array()
                            .and_then(|opts| opts.iter().position(|o| o["kind"] == "reject_once"))
                            .unwrap_or(0);
                        self.details.record("Menunggu izin");
                        self.menu = Some(Menu::Permission(v));
                    }
                } else if v["kind"] == "exit" {
                    self.status = "Terputus".into();
                    self.session = None;
                    self.menu = None;
                    if let Some(m) = self.pending.take() {
                        self.editor.insert_str(m);
                    }
                    self.details.record("Terputus");
                    self.details.started = None;
                    self.answer = StreamedAnswer::default();
                    return Err(format!(
                        "Agent berhenti. {}  Ctrl+A untuk memilih ulang.",
                        self.log
                    ));
                } else if let Some(line) = v["line"].as_str() {
                    self.log = line.into();
                } else if u["sessionUpdate"] == "agent_message_chunk" {
                    if let Some(text) = u["content"]["text"].as_str() {
                        // Measure only the tail, including any new paragraph separator.
                        let before = (self.scroll > 0).then(|| {
                            let start = self.answer.text.rfind('\n').map_or(0, |i| i + 1);
                            (
                                start,
                                wrapped_rows(&self.answer.text[start..], self.viewport.width),
                            )
                        });
                        self.rendered.remove(&self.messages.len());
                        if self.selection.notice.is_some() {
                            self.selection.clear();
                        }
                        self.answer.append(text, u["messageId"].as_str());
                        if let Some((start, old)) = before {
                            let new = wrapped_rows(&self.answer.text[start..], self.viewport.width);
                            self.scroll = self.scroll.saturating_add(new).saturating_sub(old);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn reply(&self, v: &Value, choice: Option<usize>) -> Result<(), String> {
        let outcome = choice
            .and_then(|i| v["params"]["options"].get(i))
            .map(|opt| json!({"outcome":"selected","optionId":opt["optionId"]}))
            .unwrap_or(json!({"outcome":"cancelled"}));
        if let Some(s) = &self.session {
            s.agent
                .send(json!({"jsonrpc":"2.0","id":v["permission"],"result":{"outcome":outcome}}))?
        }
        Ok(())
    }

    fn picker(&mut self, resume: bool) -> Result<(), String> {
        if self.pending.is_some() {
            return Ok(());
        }
        self.selected = 0;
        self.menu = Some(if resume {
            self.rows = threads(Path::new(&self.dir))?;
            if self.rows.is_empty() {
                return Err("Belum ada thread di folder ini.".into());
            }
            Menu::Browse(Picker {
                kind: Browse::Resume,
                query: String::new(),
                items: self
                    .rows
                    .iter()
                    .enumerate()
                    .map(|(i, t)| {
                        (
                            i.to_string(),
                            format!(
                                "{}  ·  {}",
                                t["profile"]["name"].as_str().unwrap_or(""),
                                t["title"].as_str().unwrap_or("")
                            ),
                        )
                    })
                    .collect(),
            })
        } else {
            Menu::Profiles((0..self.profiles.len()).collect())
        });
        Ok(())
    }

    fn refresh_quota(&self) {
        if let Some(session) = &self.session {
            let _ = session.quota_tx.try_send(());
        }
    }

    fn commands(&self) -> impl Iterator<Item = (&str, &str)> {
        [
            ("/model", "/model  Ganti model sesi"),
            ("/skills", "/skills  Pilih skill"),
            ("/image", "/image  Lampirkan gambar dari path"),
            ("/detach", "/detach  Lepas gambar terakhir"),
            ("/quota", "/quota  Sisa kuota dan waktu reset"),
            ("/activity", "/activity  Rencana, tool dan konteks (Ctrl+T)"),
            ("/timeline", "/timeline  Kronologi sesi"),
            ("/queue", "/queue  Kelola antrean (Ctrl+G)"),
            ("/resume", "/resume  Lanjutkan thread"),
            ("/new", "/new  Thread baru"),
            ("/agent", "/agent  Pilih agent"),
            ("/exit", "/exit  Keluar"),
            ("/help", "/help  Cari perintah"),
        ]
        .into_iter()
        .chain(
            self.details
                .commands
                .iter()
                .map(|(key, label)| (key.as_str(), label.as_str())),
        )
    }

    fn skill_alias(&self, name: &str) -> bool {
        !name.is_empty()
            && !name.contains(char::is_whitespace)
            && !["quit", "commands"]
                .iter()
                .any(|key| key.eq_ignore_ascii_case(name))
            && !self.commands().any(|(key, _)| {
                let key = key.trim_start_matches('/').trim_start_matches('$');
                key.eq_ignore_ascii_case(name)
            })
    }

    fn leading_skill(&self, message: &str) -> Option<&AgentSkill> {
        let name = message
            .strip_prefix('/')?
            .split(char::is_whitespace)
            .next()?;
        self.composer
            .skills
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name) && self.skill_alias(&s.name))
    }

    fn command_items(&self, skills_only: bool) -> Vec<(String, String)> {
        let mut items = Vec::new();
        if !skills_only {
            items.extend(
                self.commands()
                    .map(|(key, label)| (key.to_owned(), label.to_owned())),
            );
        }
        for skill in &self.composer.skills {
            let key = if self.skill_alias(&skill.name) {
                format!("/{}", skill.name)
            } else if skills_only {
                composer::skill_token(&skill.name)
            } else {
                continue;
            };
            let label = format!("{key}  [Skill] {}", skill.description);
            items.push((key, label));
        }
        items
    }

    fn suggestions(&self) -> Vec<(String, String)> {
        if self.menu.is_some() || self.suggestion.is_none() {
            return vec![];
        }
        if let [line] = self.editor.lines() {
            if line.starts_with('/') && !line.contains(char::is_whitespace) {
                let query = line.to_lowercase();
                let mut items = self.command_items(false);
                items.retain(|(key, _)| key.to_lowercase().starts_with(&query));
                items.sort_by_key(|(key, _)| key.to_lowercase() != query);
                return items;
            }
        }
        self.composer.suggestions(&self.editor)
    }

    fn browse(&mut self, kind: Browse) -> Result<(), String> {
        let items = match kind {
            Browse::Resume => return self.picker(true),
            Browse::Models => {
                if self.details.changing || self.pending.is_some() {
                    return Ok(());
                }
                if self.details.models.is_empty() {
                    return Err("Agent belum menyediakan pilihan model.".into());
                }
                self.details
                    .models
                    .iter()
                    .map(|(id, label)| {
                        (
                            id.clone(),
                            format!(
                                "{} {label}",
                                if *id == self.details.current {
                                    "✓"
                                } else {
                                    " "
                                }
                            ),
                        )
                    })
                    .collect()
            }
            Browse::Commands => self.command_items(false),
            Browse::Skills => self.command_items(true),
        };
        self.selected = 0;
        self.menu = Some(Menu::Browse(Picker {
            kind,
            items,
            query: String::new(),
        }));
        Ok(())
    }

    fn choose(&mut self, kind: Browse, key: String) -> Result<(), String> {
        self.menu = None;
        match kind {
            Browse::Resume => self.resume(key.parse().map_err(|_| "Thread tidak valid")?)?,
            Browse::Commands if key == "/skills" => self.browse(Browse::Skills)?,
            Browse::Commands | Browse::Skills => {
                self.editor.insert_str(format!("{key} "));
            }
            Browse::Models => {
                let session = self
                    .session
                    .as_ref()
                    .filter(|s| s.id.is_some())
                    .ok_or("Agent belum siap.")?;
                let agent = session.agent.clone();
                let tx = session.tx.clone();
                let id = self.details.model_id.clone();
                self.details.changing = true;
                self.status = "Mengganti model".into();
                std::thread::spawn(move || {
                    let result = set_option(&agent, &id, &key);
                    let _ = tx.send(Update::Model(key, result));
                });
            }
        }
        Ok(())
    }

    fn handle(&mut self, event: Event) -> Result<bool, String> {
        if let Event::Mouse(mouse) = event {
            if self.menu.is_none() {
                self.selection.mouse(mouse, self.viewport);
            }
            if self.menu.is_none()
                && self
                    .viewport
                    .contains(Position::new(mouse.column, mouse.row))
            {
                match mouse.kind {
                    MouseEventKind::ScrollUp => self.scroll = self.scroll.saturating_add(3),
                    MouseEventKind::ScrollDown => self.scroll = self.scroll.saturating_sub(3),
                    _ => {}
                }
            }
            return Ok(false);
        }
        if self.selection.notice.is_some()
            && matches!(&event,Event::Key(k) if k.code==Key::Esc || k.modifiers.contains(Mods::CONTROL)&&matches!(k.code,Key::Char('c'|'C')))
        {
            self.selection.clear();
            return Ok(false);
        }
        self.selection.clear();
        if let Event::Paste(text) = event {
            if self.menu.is_none() {
                self.editor.insert_str(text);
                self.suggestion = Some(0);
            }
            return Ok(false);
        }
        let Event::Key(k) = event else {
            return Ok(false);
        };
        if k.kind == KeyEventKind::Release {
            return Ok(false);
        }
        let ctrl = k.modifiers.contains(Mods::CONTROL);
        if ctrl && matches!(k.code, Key::Char('c' | 'q')) {
            return Ok(true);
        }
        if matches!(self.menu, Some(Menu::Activity | Menu::Timeline)) && k.code == Key::Tab {
            self.show_panel(if matches!(self.menu, Some(Menu::Activity)) {
                Menu::Timeline
            } else {
                Menu::Activity
            });
            return Ok(false);
        }
        if matches!(self.menu, Some(Menu::Queue)) && self.selected < self.queue.len() {
            match k.code {
                Key::Delete => {
                    self.queue.remove(self.selected);
                    self.selected = self.selected.min(self.queue.len().saturating_sub(1));
                    return Ok(false);
                }
                Key::Char('e') if !ctrl => {
                    if !self.composer.images.is_empty()
                        || self.editor.lines().iter().any(|line| !line.is_empty())
                    {
                        return Err("Kosongkan draf sebelum mengedit antrean.".into());
                    }
                    let draft = self.queue.remove(self.selected).unwrap();
                    self.composer.images = draft.images;
                    self.editor.insert_str(draft.text);
                    self.menu = None;
                    return Ok(false);
                }
                _ => {}
            }
        }
        if let Some(Menu::Browse(picker)) = &mut self.menu {
            match k.code {
                Key::Char(ch) if !ctrl => {
                    picker.query.push(ch);
                    self.selected = 0;
                    return Ok(false);
                }
                Key::Backspace => {
                    picker.query.pop();
                    self.selected = 0;
                    return Ok(false);
                }
                _ => {}
            }
        }
        if let Some(menu) = &self.menu {
            let count = match menu {
                Menu::Profiles(v) => v.len(),
                Menu::Browse(picker) => picker.filtered().count(),
                Menu::Activity => self.details.activity().len(),
                Menu::Timeline => self.details.timeline.len(),
                Menu::Queue => self.queue.len(),
                Menu::Permission(v) => v["params"]["options"].as_array().map_or(0, Vec::len),
            };
            match k.code {
                Key::Up => self.selected = self.selected.saturating_sub(1),
                Key::Down => self.selected = (self.selected + 1).min(count.saturating_sub(1)),
                Key::Esc => {
                    if let Menu::Permission(v) = menu {
                        self.reply(v, None)?
                    }
                    self.menu = None;
                }
                Key::Enter => match menu {
                    Menu::Profiles(v) => self.open(v[self.selected], None)?,
                    Menu::Browse(picker) => {
                        let choice = picker
                            .filtered()
                            .nth(self.selected)
                            .map(|(key, _)| (picker.kind, key.clone()));
                        if let Some((kind, key)) = choice {
                            self.choose(kind, key)?;
                        }
                    }
                    Menu::Activity | Menu::Timeline => self.menu = None,
                    Menu::Queue => {
                        if let Some(message) = self.queue.remove(self.selected) {
                            self.queue.push_front(message);
                            if self.pending.is_none() {
                                self.send_next()?;
                            }
                        }
                        self.menu = None;
                    }
                    Menu::Permission(v) => {
                        self.reply(v, Some(self.selected))?;
                        self.menu = None;
                    }
                },
                Key::Char('r') if ctrl && !matches!(menu, Menu::Permission(_)) => {
                    self.picker(true)?
                }
                Key::Char('a') if ctrl && !matches!(menu, Menu::Permission(_)) => {
                    self.picker(false)?
                }
                _ => {}
            }
            return Ok(false);
        }
        if k.modifiers.is_empty() {
            let items = self.suggestions();
            if !items.is_empty() {
                let index = self.suggestion.unwrap_or_default().min(items.len() - 1);
                match k.code {
                    Key::Up => self.suggestion = Some(index.saturating_sub(1)),
                    Key::Down => self.suggestion = Some((index + 1).min(items.len() - 1)),
                    Key::Esc => self.suggestion = None,
                    Key::Enter if items[index].0.starts_with("/image ") => {
                        let path = &items[index].0[7..];
                        self.composer.attach(&self.dir, path)?;
                        self.editor = editor();
                        self.suggestion = None;
                    }
                    Key::Tab | Key::Enter
                        if items[index].0.starts_with(['@', '$'])
                            || items[index].0.starts_with("/image ") =>
                    {
                        Composer::complete(&mut self.editor, &items[index].0);
                        self.suggestion = None;
                    }
                    Key::Tab | Key::Enter
                        if k.code == Key::Tab
                            || items[index].0 == "/skills"
                            || self.leading_skill(&items[index].0).is_some() =>
                    {
                        let key = items[index].0.to_owned();
                        self.editor = editor();
                        self.choose(Browse::Commands, key)?;
                    }
                    _ => return self.handle_editor(k),
                }
                return Ok(false);
            }
        }
        self.handle_editor(k)
    }

    fn show_panel(&mut self, menu: Menu) {
        self.selected = if matches!(menu, Menu::Timeline) {
            self.details.timeline.len().saturating_sub(1)
        } else {
            0
        };
        self.menu = Some(menu);
    }

    fn handle_editor(&mut self, k: event::KeyEvent) -> Result<bool, String> {
        let ctrl = k.modifiers.contains(Mods::CONTROL);
        let empty = matches!(self.editor.lines(), [line] if line.is_empty());
        let page = usize::from(self.viewport.height.saturating_sub(1).max(1));
        match k.code {
            Key::Char('t') if ctrl => self.show_panel(Menu::Activity),
            Key::Char('g') if ctrl => self.show_panel(Menu::Queue),
            Key::PageUp => self.scroll = self.scroll.saturating_add(page),
            Key::PageDown => self.scroll = self.scroll.saturating_sub(page),
            Key::Up if empty => self.scroll = self.scroll.saturating_add(1),
            Key::Down if empty => self.scroll = self.scroll.saturating_sub(1),
            Key::End if empty || ctrl => self.scroll = 0,
            Key::Char('a') if ctrl => self.picker(false)?,
            Key::Char('r') if ctrl => self.picker(true)?,
            Key::Esc if self.pending.is_some() => {
                if let Some(s) = &self.session {
                    s.agent.send(json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":s.id}}))?;
                    self.cancelling = true;
                    self.status = "Membatalkan".into();
                }
            }
            Key::Char('j') if ctrl => {
                self.editor.insert_newline();
                self.suggestion = None;
            }
            Key::Enter if !k.modifiers.is_empty() => {
                self.editor.insert_newline();
            }
            Key::Enter => {
                let message = self.editor.lines().join("\n");
                match message.trim() {
                    "" if self.composer.images.is_empty() => return Ok(false),
                    "/image" => {
                        self.editor = editor();
                        self.editor.insert_str("/image ");
                        self.suggestion = Some(0);
                        return Ok(false);
                    }
                    cmd if cmd.starts_with("/image ") && !cmd.contains('\n') => {
                        self.composer.attach(&self.dir, &cmd[7..])?
                    }
                    "/detach" => {
                        self.composer.images.pop();
                    }
                    "/activity" | "/quota" => {
                        self.refresh_quota();
                        self.show_panel(Menu::Activity)
                    }
                    "/timeline" => self.show_panel(Menu::Timeline),
                    "/queue" => self.show_panel(Menu::Queue),
                    "/exit" | "/quit" => return Ok(true),
                    "/resume" | "/agent" | "/new" | "/model" if self.pending.is_some() => {
                        return Err("Tunggu respons selesai.".into())
                    }
                    "/resume" => self.picker(true)?,
                    "/skills" => self.browse(Browse::Skills)?,
                    "/model" => self.browse(Browse::Models)?,
                    "/" | "/help" | "/commands" => self.browse(Browse::Commands)?,
                    "/agent" => self.picker(false)?,
                    "/new" => {
                        let key = self
                            .chat
                            .as_ref()
                            .and_then(|chat| chat.thread["profile"]["id"].as_str())
                            .map(str::to_owned);
                        self.select_profile(key.as_deref())?
                    }
                    _ => {
                        let draft = Draft {
                            text: message,
                            images: self.composer.images.clone(),
                        };
                        if self.pending.is_some() || !self.queue.is_empty() {
                            self.queue.push_back(draft)
                        } else {
                            self.submit(draft)?
                        }
                        self.composer.images.clear();
                    }
                }
                self.editor = editor();
            }

            _ => {
                if self.editor.input(k) {
                    self.suggestion = Some(0);
                }
            }
        }
        Ok(false)
    }

    fn draw(&mut self, f: &mut Frame, selecting: bool) {
        let area = f.area();
        let accent = Color::Rgb(90, 222, 192);
        let muted = Color::Rgb(145, 158, 181);
        let panel = Color::Rgb(27, 36, 53);
        let bright = Color::Rgb(225, 232, 244);
        let bg = Color::Rgb(15, 21, 33);
        f.render_widget(Block::new().bg(bg).fg(bright), area);
        if area.width < 36 || area.height < 12 {
            f.render_widget(
                Paragraph::new("Perbesar terminal · Ctrl+Q keluar").fg(accent),
                area,
            );
            return;
        }
        let inner = area.inner(Margin::new(2, 0));
        let suggestions = self.suggestions();
        let queued = u16::from(!self.queue.is_empty());
        let input_height =
            (2 + self.editor.lines().len().min(5) as u16).min(area.height - 6 - queued);
        let rows = (suggestions.len().min(9) as u16).min(area.height - 6 - queued - input_height);
        let [bar, body, progress, queue, choices, input, session, help] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(2),
            Constraint::Length(1),
            Constraint::Length(queued),
            Constraint::Length(rows),
            Constraint::Length(input_height),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        if rows > 0 {
            let index = self
                .suggestion
                .unwrap_or_default()
                .min(suggestions.len() - 1);
            f.render_stateful_widget(
                List::new(suggestions.into_iter().map(|(_, label)| label))
                    .bg(panel)
                    .highlight_symbol(" › ")
                    .highlight_style(Style::default().bg(accent).fg(bg).bold()),
                choices,
                &mut ListState::default().with_selected(Some(index)),
            );
        }
        if self.scroll > 0 {
            self.scroll = (self.scroll + usize::from(self.viewport.height))
                .saturating_sub(usize::from(body.height));
        }
        self.viewport = body;
        let profile = self
            .chat
            .as_ref()
            .and_then(|c| c.thread["profile"]["name"].as_str())
            .unwrap_or("Agent");
        let title = self
            .chat
            .as_ref()
            .and_then(|c| c.thread["title"].as_str())
            .unwrap_or("Thread baru");
        f.render_widget(
            Line::from(vec![
                " ⠻⣦⣒⣴⠟ ".fg(accent).bold(),
                " VANTA ".fg(bg).bg(accent).bold(),
                "  ".into(),
                title.bold(),
            ])
            .bg(panel),
            bar,
        );
        let spin = if self.details.changing
            || self.pending.is_some()
            || self.session.as_ref().is_some_and(|s| s.id.is_none())
        {
            ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"][self.tick % 8]
        } else {
            "●"
        };
        let status = if self.pending.is_some() {
            let phase = if matches!(self.menu, Some(Menu::Permission(_))) {
                "Menunggu izin"
            } else if self.cancelling || self.details.phase.is_empty() {
                &self.status
            } else {
                &self.details.phase
            };
            format!(
                "Bekerja {} · {} tool · {}",
                self.details.elapsed(),
                self.details.tool_count,
                phase
            )
        } else {
            self.status.clone()
        };
        f.render_widget(
            Line::from(vec![format!(" {spin}  ").fg(accent), status.bold()]).bg(panel),
            progress,
        );
        if let Some(first) = self.queue.front() {
            let state = if self.pending.is_some() {
                "Antrean"
            } else {
                "Antrean dijeda"
            };
            f.render_widget(
                Line::from(format!(
                    " {state} ({}) · Ctrl+G · {}",
                    self.queue.len(),
                    preview(&first.label())
                ))
                .fg(Color::LightYellow),
                queue,
            );
        }
        if self.messages.is_empty() && self.pending.is_none() {
            let mut intro = Vec::new();
            if body.height >= 10 {
                intro.extend(VANTA_MARK.iter().map(|line| Line::from(*line).fg(accent)));
                intro.push(Line::from(""));
            }
            intro.push(Line::from("Apa yang ingin Anda kerjakan?").bold());
            intro.push(Line::from(format!("{} thread di project ini", self.rows.len())).fg(muted));
            let margin = body.height.saturating_sub(intro.len() as u16) / 2;
            f.render_widget(
                Paragraph::new(intro).centered(),
                body.inner(Margin::new(0, margin)),
            );
        } else {
            // Walk backwards only far enough to fill the viewport. Ratatui's
            // scroll offset is u16, so keep it relative to this slice.
            let pending = self.pending.iter().flat_map(|message| {
                [
                    (self.messages.len(), "agent", self.answer.text.as_str()),
                    (self.messages.len(), "user", message.as_str()),
                ]
            });
            let history = self
                .messages
                .iter()
                .enumerate()
                .rev()
                .map(|(i, (role, text))| (i, role.as_str(), text.as_str()));
            let target = self.scroll.saturating_add(body.height as usize);
            let wrap = Wrap { trim: false };
            let mut lines = Vec::new();
            let mut height = 0;
            'entries: for (i, role, value) in pending.chain(history) {
                if role == "activity" {
                    let line = Line::from(format!("  ◇ {value}")).fg(muted);
                    height += Paragraph::new(line.clone())
                        .wrap(wrap)
                        .line_count(body.width);
                    lines.push(line);
                    if height >= target {
                        break;
                    }
                    continue;
                }
                let (name, color) = match role {
                    "user" => ("Anda", Color::LightBlue),
                    "system" => ("Vanta", Color::LightYellow),
                    _ => (profile, accent),
                };
                let header = Line::from(format!("╭─ {name}")).fg(color).bold();
                let content: Box<dyn Iterator<Item = Line<'_>> + '_> = if role == "agent" {
                    let rendered = self
                        .rendered
                        .entry(i)
                        .or_insert_with(|| markdown::render(value));
                    Box::new(rendered.iter().rev().cloned())
                } else {
                    Box::new(value.lines().rev().map(|line| Line::from(line).fg(bright)))
                };
                for line in std::iter::once(Line::from(""))
                    .chain(content)
                    .chain([header])
                {
                    height += Paragraph::new(line.clone())
                        .wrap(wrap)
                        .line_count(body.width);
                    lines.push(line);
                    if height >= target {
                        break 'entries;
                    }
                }
            }
            self.scroll = self.scroll.min(height.saturating_sub(body.height as usize));
            lines.reverse();
            let offset = height.saturating_sub(target).min(u16::MAX as usize) as u16;
            f.render_widget(Paragraph::new(lines).wrap(wrap).scroll((offset, 0)), body);
        }
        if self.menu.is_none() && !selecting {
            self.selection.render(f.buffer_mut(), body);
        } else {
            self.selection.clear();
        }
        let border = |name: &str| {
            Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(accent))
                .title(format!(" {name} "))
                .bg(panel)
        };
        let attachment = format!(
            "{} gambar · /detach · {}",
            self.composer.images.len(),
            self.composer
                .images
                .last()
                .and_then(|p| p.file_name())
                .unwrap_or_default()
                .to_string_lossy()
        );
        self.editor
            .set_block(border(if !self.composer.images.is_empty() {
                &attachment
            } else if self.pending.is_some() {
                "Enter antrekan · Esc batalkan respons"
            } else {
                "Pesan · Ctrl+J baris baru · @ file · /skills · /image gambar"
            }));
        f.render_widget(&self.editor, input);
        // Keep the end of the workdir visible even with long model or profile names.
        let model = if self.details.current.is_empty() {
            "—"
        } else {
            self.details.current.as_str()
        };
        let agent = Line::from(profile).fg(accent).bold();
        let model = Line::from(model).fg(bright);

        let dir = Line::from(self.dir.as_str()).fg(muted).right_aligned();
        let width = session.width as usize;
        let available = width - 14; // two separators and eight columns for the directory
        let agent_len = agent
            .width()
            .min(available - model.width().min(available / 2));
        let model_len = model.width().min(available - agent_len);
        let remaining = width - agent_len - model_len - 6;
        let quota = &self.details.quota.summary;
        let context = &self.details.usage;
        let both = format!("{quota} · {context}");
        let fits = |s: &str| Line::from(s).width() + 3 + dir.width().min(12) <= remaining;
        let usage = Line::from(if !quota.is_empty() && !context.is_empty() && fits(&both) {
            both.as_str()
        } else if !quota.is_empty() && fits(quota) {
            quota.as_str()
        } else {
            context.as_str()
        })
        .fg(muted);
        let usage_len = if usage.width() > 0 && usage.width() + 3 + dir.width().min(12) <= remaining
        {
            usage.width() + 3
        } else {
            0
        };
        let [name, dot, engine, gap, context, path] = Layout::horizontal([
            Constraint::Length(agent_len as u16),
            Constraint::Length(3),
            Constraint::Length(model_len as u16),
            Constraint::Length(3),
            Constraint::Length(usage_len as u16),
            Constraint::Min(8),
        ])
        .areas(session);
        f.render_widget(agent, name);
        f.render_widget(" · ".fg(muted), dot);
        f.render_widget(model, engine);
        f.render_widget(" · ".fg(muted), gap);
        if usage_len > 0 {
            f.render_widget(usage, context);
        }
        f.render_widget(dir, path);
        let keys = if let Some(msg) = &self.selection.notice {
            msg.as_str()
        } else if selecting {
            if inner.width < 60 {
                "Blok teks · F2/Esc kembali"
            } else {
                "Blok teks dengan mouse · Ctrl+Shift+C salin · F2/Esc kembali"
            }
        } else if matches!(self.menu, Some(Menu::Queue)) {
            "↑↓ pilih  Enter dahulukan  e edit  Del hapus  Esc tutup"
        } else if matches!(self.menu, Some(Menu::Activity | Menu::Timeline)) {
            "Tab Aktivitas / Timeline  ↑↓ gulir  Esc tutup"
        } else if self.menu.is_some() {
            "↑↓ pilih   Enter buka   Esc batal   ^Q keluar"
        } else if self.scroll > 0 && rows == 0 {
            "Ctrl+End terbaru  Seret salin  PgUp/Dn gulir  Ctrl+T Aktivitas"
        } else if rows > 0 {
            "↑↓ pilih  Tab lengkapi  Esc tutup"
        } else if inner.width < 57 {
            "Ctrl+T Aktivitas  Seret salin  / Perintah"
        } else if inner.width < 84 {
            "Ctrl+T Aktivitas  Seret salin  Ctrl+R Resume  / Perintah  Ctrl+Q Keluar"
        } else {
            "Seret salin  Ctrl+R Resume  / Perintah  Ctrl+T Aktivitas  Ctrl+G Antrean  Ctrl+Q Keluar"
        };
        f.render_widget(Line::from(keys).fg(muted), help);
        if let Some(menu) = &self.menu {
            let (name, items, detail): (_, Vec<String>, String) = match menu {
                Menu::Profiles(indices) => (
                    "Pilih Agent",
                    indices
                        .iter()
                        .map(|&i| self.profiles[i].name.clone())
                        .collect(),
                    String::new(),
                ),
                Menu::Browse(picker) => (
                    match picker.kind {
                        Browse::Resume => "Lanjutkan thread",
                        Browse::Models => "Model sesi",
                        Browse::Commands => "Perintah dan skill",
                        Browse::Skills => "Pilih skill",
                    },
                    picker.filtered().map(|(_, label)| label.clone()).collect(),
                    format!("Cari  {}▏", picker.query),
                ),
                Menu::Activity => (
                    "Aktivitas sesi  ·  Tab → Timeline",
                    self.details.activity(),
                    String::new(),
                ),
                Menu::Timeline => (
                    "Timeline  ·  Tab → Aktivitas",
                    self.details.timeline.iter().cloned().collect(),
                    "Waktu sejak awal tiap pesan".into(),
                ),
                Menu::Queue => (
                    "Antrean pesan",
                    self.queue
                        .iter()
                        .enumerate()
                        .map(|(i, m)| format!("{}  {}", i + 1, preview(&m.label())))
                        .collect(),
                    if self.pending.is_some() {
                        "Enter untuk mengirim setelah respons ini"
                    } else {
                        "Enter untuk melanjutkan dari pesan pilihan"
                    }
                    .into(),
                ),
                Menu::Permission(v) => (
                    "Izin diperlukan",
                    v["params"]["options"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|opt| opt["name"].as_str().unwrap_or("?").into())
                        .collect(),
                    v["params"]["toolCall"].to_string(),
                ),
            };
            let popup = inner.inner(Margin::new(inner.width.saturating_sub(76) / 2, 2));
            f.render_widget(Clear, popup);
            let items = if items.is_empty() && matches!(menu, Menu::Queue | Menu::Timeline) {
                vec!["Belum ada entri".into()]
            } else if items.is_empty() && matches!(menu, Menu::Browse(_)) {
                vec!["Tidak ada hasil".into()]
            } else {
                items
            };
            let block = border(name);
            let inside = block.inner(popup);
            f.render_widget(block, popup);
            let description = Paragraph::new(detail.as_str()).wrap(Wrap { trim: false });
            let height = if detail.is_empty() {
                0
            } else {
                description
                    .line_count(inside.width)
                    .min(inside.height.saturating_sub(3) as usize) as u16
            };
            let [desc, list] =
                Layout::vertical([Constraint::Length(height), Constraint::Min(1)]).areas(inside);
            f.render_widget(description, desc);
            f.render_stateful_widget(
                List::new(items)
                    .highlight_symbol(" › ")
                    .highlight_style(Style::default().bg(accent).fg(bg).bold()),
                list,
                &mut ListState::default().with_selected(Some(self.selected)),
            );
        }
    }
    fn run_loop(&mut self, terminal: &mut ratatui::DefaultTerminal) -> Result<(), String> {
        const FRAME_INTERVAL: Duration = Duration::from_millis(80);
        let mut next_frame = Instant::now();
        let mut selecting = false;
        let mut dirty = true;
        loop {
            while let Some(event) = self.session.as_ref().and_then(|s| s.rx.try_recv().ok()) {
                // Process updates while keeping the terminal selection stationary.
                dirty |= !selecting;
                let follow = matches!(self.menu, Some(Menu::Timeline))
                    && self.selected == self.details.timeline.len().saturating_sub(1);
                if let Err(err) = self.update(event) {
                    self.messages.push(("system".into(), err))
                }
                if follow && matches!(self.menu, Some(Menu::Timeline)) {
                    self.selected = self.details.timeline.len().saturating_sub(1);
                }
            }
            if selecting && matches!(self.menu, Some(Menu::Permission(_))) {
                execute!(io::stdout(), EnableMouseCapture).map_err(|e| e.to_string())?;
                selecting = false;
                dirty = true;
            }
            let busy = self.details.changing
                || self.pending.is_some()
                || self.session.as_ref().is_some_and(|s| s.id.is_none());
            // Input may redraw the screen, but only the timer advances the spinner.
            let now = Instant::now();
            if busy && now >= next_frame {
                self.tick = self.tick.wrapping_add(1);
                next_frame = now + FRAME_INTERVAL;
                dirty |= !selecting;
            }
            if dirty {
                terminal
                    .draw(|f| self.draw(f, selecting))
                    .map_err(|e| e.to_string())?;
                dirty = false;
            }
            let timeout = if busy {
                next_frame.saturating_duration_since(Instant::now())
            } else {
                Duration::from_millis(500)
            };
            if event::poll(timeout).map_err(|e| e.to_string())? {
                let event = event::read().map_err(|e| e.to_string())?;
                if let Event::Key(k) = &event {
                    if k.kind == KeyEventKind::Press
                        && ((k.code == Key::F(2) && self.menu.is_none())
                            || (selecting && k.code == Key::Esc))
                    {
                        if selecting {
                            execute!(io::stdout(), EnableMouseCapture)
                        } else {
                            execute!(io::stdout(), DisableMouseCapture)
                        }
                        .map_err(|e| e.to_string())?;
                        selecting = !selecting;
                        dirty = true;
                        continue;
                    }
                }
                if selecting {
                    match &event {
                        Event::Resize(..) => {}
                        Event::Key(k)
                            if matches!(k.code, Key::PageUp | Key::PageDown)
                                || (k.modifiers.contains(Mods::CONTROL)
                                    && k.code == Key::Char('q')) => {}
                        _ => continue,
                    }
                }
                if let Event::Mouse(mouse) = &event {
                    if !matches!(
                        mouse.kind,
                        MouseEventKind::ScrollUp
                            | MouseEventKind::ScrollDown
                            | MouseEventKind::Down(_)
                            | MouseEventKind::Drag(_)
                            | MouseEventKind::Up(_)
                    ) {
                        continue;
                    }
                }
                dirty = true;
                match self.handle(event) {
                    Ok(true) => return Ok(()),
                    Err(err) => {
                        self.menu = None;
                        self.messages.push(("system".into(), err));
                    }
                    _ => {}
                }
            }
        }
    }
}

pub(super) fn run(profiles: Vec<Profile>, args: &[String]) -> Result<(), String> {
    let dir = std::env::current_dir().map_err(|e| e.to_string())?;
    let mut app = App {
        rows: threads(&dir)?,
        dir: dir.to_string_lossy().into_owned(),
        profiles,
        chat: None,
        session: None,
        details: Details::default(),
        messages: vec![],
        context: String::new(),
        pending: None,
        queue: VecDeque::new(),
        composer: Composer::default(),
        selection: selection::Selection::default(),
        rendered: HashMap::new(),
        cancelling: false,
        answer: StreamedAnswer::default(),
        status: "Pilih profil".into(),
        log: String::new(),
        menu: None,
        selected: 0,
        editor: editor(),
        suggestion: Some(0),
        scroll: 0,
        viewport: Rect::default(),
        tick: 0,
    };
    match args.first().map(String::as_str) {
        Some("resume") => {
            if let Some(id) = args.get(1) {
                let index = app
                    .rows
                    .iter()
                    .position(|t| t["id"] == *id)
                    .ok_or("Thread tidak ditemukan di folder ini.")?;
                app.resume(index)?
            } else {
                app.picker(true)?
            }
        }
        Some("chat") => app.select_profile(args.get(1).map(String::as_str))?,
        key => app.select_profile(key)?,
    }
    let mut terminal = ratatui::try_init().map_err(|e| {
        ratatui::restore();
        e.to_string()
    })?;
    let result = execute!(io::stdout(), EnableBracketedPaste, EnableMouseCapture)
        .map_err(|e| e.to_string())
        .and_then(|_| app.run_loop(&mut terminal));
    let _ = execute!(io::stdout(), DisableMouseCapture, DisableBracketedPaste);
    ratatui::restore();
    result
}
