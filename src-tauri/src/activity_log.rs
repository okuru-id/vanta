//! Local history of app actions and diagnostics. Keep event metadata separate from command data.

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc::{self, Receiver, Sender, SyncSender, TrySendError},
    Arc,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

const LIMIT: usize = 2_000;
const UNFINISHED_SESSION: &str = "activity_log_running";
pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS activity_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT, time INTEGER NOT NULL, level TEXT NOT NULL,
    source TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL, profile_id TEXT NOT NULL,
    count INTEGER NOT NULL DEFAULT 1
);";

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warning,
    Error,
    Anomaly,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
            Self::Anomaly => "anomaly",
        }
    }
}

struct Entry {
    time: i64,
    level: Level,
    source: &'static str,
    action: String,
    detail: &'static str,
    profile_id: String,
}

impl Entry {
    fn new(
        level: Level,
        source: &'static str,
        action: &str,
        detail: &'static str,
        profile_id: &str,
    ) -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        Self {
            time,
            level,
            source,
            action: action.into(),
            detail,
            profile_id: profile_id.into(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogRow {
    id: i64,
    time: i64,
    level: String,
    source: String,
    action: String,
    detail: String,
    profile_id: String,
    count: i64,
}

enum Message {
    Entry(Entry),
    Clear(Sender<Result<(), String>>),
    Stop(Sender<()>),
}

#[derive(Clone)]
pub struct ActivityLog {
    queue: SyncSender<Message>,
    dropped: Arc<AtomicUsize>,
}

impl ActivityLog {
    pub fn start(app: &AppHandle) {
        let (queue, messages) = mpsc::sync_channel(512);
        let log = Self {
            queue,
            dropped: Arc::default(),
        };
        let writer = log.clone();
        let handle = app.clone();
        std::thread::spawn(move || writer.run(&handle, messages));
        app.manage(log.clone());

        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log.push(Entry::new(Level::Error, "app", "panic", "", ""));
            previous(info);
        }));
    }

    fn push(&self, entry: Entry) {
        if let Err(TrySendError::Full(_)) = self.queue.try_send(Message::Entry(entry)) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub fn stop(app: &AppHandle) {
        if let Some(log) = app.try_state::<Self>() {
            let (reply, response) = mpsc::channel();
            if log.queue.try_send(Message::Stop(reply)).is_ok() {
                let _ = response.recv_timeout(Duration::from_secs(2));
            }
        }
    }

    fn run(&self, app: &AppHandle, messages: Receiver<Message>) {
        publish(app, write(begin_session));

        let mut pending = None;
        while let Some(message) = pending.take().or_else(|| messages.recv().ok()) {
            match message {
                Message::Entry(first) => {
                    let mut entries = vec![first];
                    while entries.len() < 64 {
                        match messages.try_recv() {
                            Ok(Message::Entry(entry)) => entries.push(entry),
                            other => {
                                pending = other.ok();
                                break;
                            }
                        }
                    }
                    if self.dropped.swap(0, Ordering::Relaxed) > 0 {
                        entries.push(Entry::new(Level::Anomaly, "app", "log_queue_full", "", ""));
                    }
                    publish(
                        app,
                        write(|tx| entries.iter().try_for_each(|entry| insert(tx, entry))),
                    );
                }
                Message::Clear(reply) => {
                    let result = write(|tx| {
                        tx.execute("DELETE FROM activity_log", [])?;
                        Ok(())
                    });
                    if result.is_ok() {
                        let _ = app.emit("activity-log-changed", ());
                    }
                    let _ = reply.send(result);
                }
                Message::Stop(reply) => {
                    let _ = write(end_session);
                    let _ = reply.send(());
                    break;
                }
            }
        }
    }
}

fn begin_session(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let unfinished = tx.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES (?1, '1')",
        [UNFINISHED_SESSION],
    )? == 0;
    if unfinished {
        insert(
            tx,
            &Entry::new(
                Level::Anomaly,
                "app",
                "previous_session_interrupted",
                "",
                "",
            ),
        )?;
    }
    insert(tx, &Entry::new(Level::Info, "app", "started", "", ""))
}

fn end_session(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    insert(tx, &Entry::new(Level::Info, "app", "stopped", "", ""))?;
    tx.execute("DELETE FROM meta WHERE key = ?1", [UNFINISHED_SESSION])?;
    Ok(())
}

fn publish(app: &AppHandle, result: Result<(), String>) {
    match result {
        Ok(()) => {
            let _ = app.emit("activity-log-changed", ());
        }
        Err(_) => {
            let _ = app.emit("activity-log-storage-error", ());
        }
    }
}

fn write(operation: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<()>) -> Result<(), String> {
    let mut db = crate::db::db()?.lock().map_err(|e| e.to_string())?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    operation(&tx).map_err(|e| e.to_string())?;
    prune(&tx).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

fn prune(tx: &Transaction<'_>) -> rusqlite::Result<usize> {
    tx.execute(
        "DELETE FROM activity_log WHERE id <= (SELECT id FROM activity_log ORDER BY id DESC LIMIT 1 OFFSET ?1)",
        [LIMIT],
    )
}

fn insert(tx: &Transaction<'_>, entry: &Entry) -> rusqlite::Result<()> {
    let level = entry.level.as_str();
    if !matches!(entry.level, Level::Info) {
        let previous: Option<i64> = tx.query_row(
            "SELECT id FROM activity_log WHERE level = ?1 AND source = ?2 AND action = ?3 AND detail = ?4
               AND profile_id = ?5 AND time >= ?6 ORDER BY id DESC LIMIT 1",
            params![level, entry.source, entry.action, entry.detail, entry.profile_id, entry.time - 30_000],
            |row| row.get(0),
        ).optional()?;
        if let Some(id) = previous {
            tx.execute(
                "UPDATE activity_log SET time = ?1, count = count + 1 WHERE id = ?2",
                params![entry.time, id],
            )?;
            return Ok(());
        }
    }
    tx.execute(
        "INSERT INTO activity_log (time, level, source, action, detail, profile_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![entry.time, level, entry.source, entry.action, entry.detail, entry.profile_id],
    )?;
    Ok(())
}

pub fn record(
    app: &AppHandle,
    level: Level,
    source: &'static str,
    action: &str,
    detail: &'static str,
    profile_id: &str,
) {
    if let Some(log) = app.try_state::<ActivityLog>() {
        log.push(Entry::new(level, source, action, detail, profile_id));
    }
}

fn recent(db: &Connection) -> rusqlite::Result<Vec<LogRow>> {
    let mut statement = db.prepare(
        "SELECT id, time, level, source, action, detail, profile_id, count FROM activity_log ORDER BY time, id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(LogRow {
            id: row.get(0)?,
            time: row.get(1)?,
            level: row.get(2)?,
            source: row.get(3)?,
            action: row.get(4)?,
            detail: row.get(5)?,
            profile_id: row.get(6)?,
            count: row.get(7)?,
        })
    })?;
    rows.collect()
}

#[tauri::command(async)]
pub fn activity_log_list() -> Result<Vec<LogRow>, String> {
    let db = crate::db::db()?.lock().map_err(|e| e.to_string())?;
    if crate::db::is_locked_inner() {
        return Err(
            crate::i18n::tr("Buka kunci Vanta terlebih dahulu.", "Unlock Vanta first.").into(),
        );
    }
    recent(&db).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub async fn activity_log_clear(log: State<'_, ActivityLog>) -> Result<(), String> {
    if !crate::db::master_status()?.unlocked {
        return Err(
            crate::i18n::tr("Buka kunci Vanta terlebih dahulu.", "Unlock Vanta first.").into(),
        );
    }
    let queue = log.queue.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (reply, response) = mpsc::channel();
        queue
            .send(Message::Clear(reply))
            .map_err(|e| e.to_string())?;
        response.recv().map_err(|e| e.to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiEvent {
    Menu,
    Snippet,
    Exception,
    UnhandledRejection,
    VueError,
    AssetError,
    Ipc,
}

const MENUS: &[&str] = &[
    "overview",
    "connections",
    "vpn",
    "ssh",
    "proxy",
    "local",
    "files",
    "snippets",
    "vault",
    "keys",
    "agent",
    "orchestrators",
    "logs",
    "preferences",
    "detail",
    "terminal",
    "transfer",
];

const DIAGNOSTIC_CODES: &[&str] = &[
    "completed",
    "failed",
    "authentication_failed",
    "permission_denied",
    "not_found",
    "timed_out",
    "unavailable",
    "connection_refused",
    "invalid",
    "slow",
    "unexpected_exit",
    "locked",
    "connection_failed",
    "reference_error",
    "syntax_error",
    "range_error",
    "type_error",
];

fn ipc_source(action: &str) -> &'static str {
    match action {
        "connect" | "disconnect" | "statuses" | "tunnel_stats" => "vpn",
        "save_profile" | "delete_profile" | "import_config" | "list_profiles" => "connections",
        "shell_open" | "shell_cwd" => "terminal",
        "settings_changed" => "settings",
        "snippets_changed" => "snippets",
        "vault_changed" | "vault_value" => "vault",
        _ if action.starts_with("ssh_") || action.starts_with("scp_") => "ssh",
        _ if action.starts_with("proxy_") => "proxy",
        _ if action.starts_with("ts_") || action.starts_with("nb_") => "vpn",
        _ if action.starts_with("acp_")
            || action.starts_with("agent_")
            || action.starts_with("orchestrator_") =>
        {
            "agent"
        }
        _ if action.starts_with("task_") => "tasks",
        _ if action.starts_with("master_") => "security",
        _ if action.starts_with("pet_") => "appearance",
        _ if action.ends_with("_update") => "update",
        _ if action.starts_with("browser_") => "browser",
        _ if action.contains("file") || action.contains("folder") || action.contains("thread_") => {
            "files"
        }
        _ => "app",
    }
}

fn command_identifier(action: &str) -> bool {
    !action.is_empty()
        && action.len() <= 48
        && action.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

#[tauri::command]
pub fn activity_log_report(
    app: AppHandle,
    event: UiEvent,
    action: Option<String>,
    level: Option<Level>,
    detail: Option<String>,
    profile_id: Option<String>,
) {
    let action = action.as_deref().unwrap_or("");
    let detail =
        detail.and_then(|value| DIAGNOSTIC_CODES.iter().copied().find(|&code| code == value));
    let (level, source, action, detail) = match event {
        UiEvent::Menu => {
            let Some(menu) = MENUS.iter().copied().find(|&menu| menu == action) else {
                return;
            };
            (Level::Info, "app", "menu_opened", menu)
        }
        UiEvent::Snippet => (Level::Info, "snippets", "snippet_sent", ""),
        UiEvent::Exception => (Level::Error, "ui", "exception", detail.unwrap_or("")),
        UiEvent::UnhandledRejection => (
            Level::Error,
            "ui",
            "unhandled_rejection",
            detail.unwrap_or(""),
        ),
        UiEvent::VueError => (Level::Error, "ui", "vue_error", detail.unwrap_or("")),
        UiEvent::AssetError => (Level::Warning, "ui", "asset_error", ""),
        UiEvent::Ipc if command_identifier(action) => {
            let Some(detail) = detail else {
                return;
            };
            (
                level.unwrap_or(Level::Info),
                ipc_source(action),
                action,
                detail,
            )
        }
        UiEvent::Ipc => return,
    };
    let profile_id = profile_id
        .as_deref()
        .filter(|id| {
            id.strip_prefix('p').is_some_and(|digits| {
                !digits.is_empty()
                    && digits.len() <= 24
                    && digits.bytes().all(|b| b.is_ascii_digit())
            })
        })
        .unwrap_or("");
    record(&app, level, source, action, detail, profile_id);
}

/// Provider output and IPC errors may contain credentials. Persist a diagnostic code only.
pub fn provider_issue(line: &str) -> Option<(Level, &'static str)> {
    let text = line.to_ascii_lowercase();
    let known = [
        ("auth_failed", "authentication_failed"),
        ("authentication failed", "authentication_failed"),
        ("host key verification failed", "host_key_failed"),
        ("permission denied", "permission_denied"),
        ("connection refused", "connection_refused"),
        ("could not resolve", "resolve_failed"),
        ("timed out", "timed_out"),
    ];
    if let Some((_, detail)) = known.iter().find(|(signal, _)| text.contains(signal)) {
        return Some((Level::Error, detail));
    }
    if text.starts_with("error:") || text.starts_with("fatal:") {
        return Some((Level::Error, "provider_error"));
    }
    if text.starts_with("warn:") || text.starts_with("warning:") {
        return Some((Level::Warning, "provider_warning"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db.execute(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        )
        .unwrap();
        db
    }

    #[test]
    fn marks_only_sessions_without_shutdown() {
        let mut db = database();
        let tx = db.transaction().unwrap();
        begin_session(&tx).unwrap();
        end_session(&tx).unwrap();
        begin_session(&tx).unwrap();
        assert!(recent(&tx).unwrap().iter().all(|row| row.level == "info"));

        begin_session(&tx).unwrap();
        let anomalies: Vec<_> = recent(&tx)
            .unwrap()
            .into_iter()
            .filter(|row| row.level == "anomaly")
            .collect();
        assert_eq!(anomalies.len(), 1);
        assert_eq!(anomalies[0].action, "previous_session_interrupted");
    }

    #[test]
    fn coalesces_diagnostics_and_prunes_oldest_rows() {
        let mut db = database();
        let tx = db.transaction().unwrap();
        let (level, code) = provider_issue("ERROR: permission denied; secret=fixture").unwrap();
        let issue = Entry::new(level, "vpn", "provider_message", code, "p1");
        insert(&tx, &issue).unwrap();
        insert(&tx, &issue).unwrap();
        let rows = recent(&tx).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].count, 2);
        assert_eq!(rows[0].detail, "permission_denied");

        let entry = Entry::new(Level::Info, "app", "menu_opened", "logs", "");
        for _ in 0..LIMIT {
            insert(&tx, &entry).unwrap();
        }
        assert_eq!(prune(&tx).unwrap(), 1);
        assert_eq!(recent(&tx).unwrap().len(), LIMIT);
    }
}
