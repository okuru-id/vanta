use crate::telegram_remote::TelegramRemote;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};
use zeroize::Zeroizing;

const TOKEN_SECRET: &str = "telegram:bot-token";
const OWNER_KEY: &str = "vanta-telegram-owner-id";
const ENABLED_KEY: &str = "vanta-telegram-enabled";
const AGENT_SEND_KEY: &str = "vanta-telegram-agent-send";
const AGENT_MESSAGE_LIMIT: usize = 3000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramStatus {
    enabled: bool,
    username: Option<String>,
    error: Option<String>,
    has_token: bool,
    auto_start: bool,
}

fn resume_error_slot() -> &'static Mutex<Option<String>> {
    static SLOT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn set_resume_error(error: Option<String>) {
    if let Ok(mut slot) = resume_error_slot().lock() {
        *slot = error;
    }
}

fn is_unlocked() -> bool {
    crate::db::master_status().is_ok_and(|status| status.unlocked)
}

fn ready() -> Result<(), String> {
    if is_unlocked() { Ok(()) } else { Err("Buka kunci Vanta terlebih dulu.".to_string()) }
}

fn saved_token() -> Option<Zeroizing<String>> {
    if !is_unlocked() { return None; }
    crate::db::secret_get(TOKEN_SECRET)
        .map(|s| Zeroizing::new(s.trim().to_string()))
        .filter(|s| !s.is_empty())
}

fn saved_owner() -> Option<String> {
    if !is_unlocked() { return None; }
    let raw = crate::db::kv_get(OWNER_KEY.into()).ok()??;
    let parsed = serde_json::from_str::<String>(&raw).unwrap_or(raw);
    let trimmed = parsed.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn auto_start_enabled() -> bool {
    if !is_unlocked() { return false; }
    crate::db::kv_get(ENABLED_KEY.into()).ok().flatten().as_deref() == Some("true")
}

fn agent_send_allowed() -> bool {
    is_unlocked() && crate::db::kv_get(AGENT_SEND_KEY.into()).ok().flatten().as_deref() == Some("true")
}

/// `telegram_status` for agents: never includes the token or the owner ID.
pub fn agent_status(app: &AppHandle) -> Value {
    let status = telegram_status(app.state());
    json!({
        "enabled": status.enabled, "username": status.username, "error": status.error,
        "send_allowed": agent_send_allowed(),
    })
}

/// `telegram_send` for agents: the recipient is always the configured owner.
pub fn agent_send(app: &AppHandle, text: &str) -> Result<Value, String> {
    if !agent_send_allowed() {
        return Err("Pengiriman oleh Agent belum diizinkan. Minta pengguna mengaktifkannya di Preferensi → Akses HP → Telegram.".into());
    }
    let text = text.trim();
    if text.chars().count() > AGENT_MESSAGE_LIMIT {
        return Err(format!("Pesan terlalu panjang. Maksimal {AGENT_MESSAGE_LIMIT} karakter."));
    }
    let state = app.state::<TelegramRemote>();
    tauri::async_runtime::block_on(state.notify(format!("🔔 Pesan dari Agent\n{text}")))?;
    Ok(json!({ "sent": true }))
}

fn dispatch(app: AppHandle) -> Arc<dyn Fn(String, crate::remote_http::Action) -> bool + Send + Sync> {
    Arc::new(move |id, action| {
        app.emit_to("main", "telegram-remote-request", json!({ "id": id, "request": action })).is_ok()
    })
}

#[tauri::command]
pub async fn telegram_start(
    app: AppHandle,
    state: State<'_, TelegramRemote>,
    token: Option<String>,
    owner: Option<String>,
) -> Result<(), String> {
    ready()?;
    let incoming_token = token.map(|t| Zeroizing::new(t.trim().to_string())).filter(|t| !t.is_empty());
    let save_token = incoming_token.is_some();
    let resolved_token = incoming_token
        .or_else(saved_token)
        .ok_or_else(|| "Masukkan token bot Telegram terlebih dulu.".to_string())?;
    let owner_text = owner
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
        .or_else(saved_owner)
        .ok_or_else(|| "Masukkan ID pengguna Telegram terlebih dulu.".to_string())?;
    let owner_id = owner_text.parse::<i64>().map_err(|_| "Telegram User ID harus berupa angka.")?;
    set_resume_error(None);
    state.start(resolved_token.as_str().to_string(), owner_id, ready, dispatch(app)).await?;
    let save_result = (|| -> Result<(), String> {
        ready()?;
        if save_token {
            crate::db::secret_set(TOKEN_SECRET, resolved_token.as_str())?;
        }
        crate::db::kv_set(OWNER_KEY.into(), Some(json!(owner_id.to_string()).to_string()))?;
        crate::db::kv_set(ENABLED_KEY.into(), Some("true".into()))?;
        Ok(())
    })();
    if let Err(err) = save_result {
        state.disable();
        return Err(err);
    }
    Ok(())
}

#[tauri::command]
pub async fn telegram_resume(app: AppHandle, state: State<'_, TelegramRemote>) -> Result<bool, String> {
    if state.status().enabled || !is_unlocked() { return Ok(false); }
    if !auto_start_enabled() {
        set_resume_error(None);
        return Ok(false);
    }
    let Some(token) = saved_token() else { return Ok(false); };
    let Some(owner_text) = saved_owner() else { return Ok(false); };
    let Ok(owner_id) = owner_text.parse::<i64>() else { return Ok(false); };
    match state.start(token.as_str().to_string(), owner_id, ready, dispatch(app)).await {
        Ok(()) => {
            set_resume_error(None);
            Ok(true)
        }
        Err(err) => {
            if !state.status().enabled && is_unlocked() && err != "Aktivasi bot dibatalkan." && err != "Bot Telegram sudah aktif." {
                set_resume_error(Some(err.clone()));
            }
            Err(err)
        }
    }
}

#[tauri::command]
pub fn telegram_stop(state: State<'_, TelegramRemote>) {
    state.disable();
    set_resume_error(None);
    if is_unlocked() {
        let _ = crate::db::kv_set(ENABLED_KEY.into(), Some("false".into()));
    }
}

#[tauri::command]
pub fn telegram_clear_token(state: State<'_, TelegramRemote>) -> Result<(), String> {
    ready()?;
    state.disable();
    set_resume_error(None);
    crate::db::secret_delete(TOKEN_SECRET);
    crate::db::kv_set(ENABLED_KEY.into(), Some("false".into()))?;
    Ok(())
}

#[tauri::command]
pub fn telegram_status(state: State<'_, TelegramRemote>) -> TelegramStatus {
    let base = state.status();
    let unlocked = is_unlocked();
    let auto_start = unlocked && auto_start_enabled();
    let error = base.error.map(String::from).or_else(|| {
        if !base.enabled && auto_start {
            resume_error_slot().lock().ok().and_then(|slot| slot.clone())
        } else {
            None
        }
    });
    TelegramStatus {
        enabled: base.enabled,
        username: base.username,
        error,
        has_token: unlocked && saved_token().is_some(),
        auto_start,
    }
}
#[tauri::command]
pub fn telegram_claim(state: State<'_, TelegramRemote>, id: String) -> bool { state.claim(&id) }
#[tauri::command]
pub fn telegram_complete(state: State<'_, TelegramRemote>, id: String, result: Value) -> bool { state.complete(&id, result) }
#[tauri::command]
pub fn telegram_progress(state: State<'_, TelegramRemote>, id: String, text: Option<String>, paused: bool) {
    state.progress(&id, text, paused);
}
#[tauri::command]
pub fn telegram_finish(state: State<'_, TelegramRemote>, id: String, text: Option<String>) { state.finish(&id, text); }
