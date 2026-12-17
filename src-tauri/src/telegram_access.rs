use crate::telegram_remote::{BotStatus, TelegramRemote};
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn telegram_start(app: AppHandle, state: State<'_, TelegramRemote>, token: String, owner: String) -> Result<(), String> {
    let owner = owner.trim().parse::<i64>().map_err(|_| "Telegram User ID harus berupa angka.")?;
    let ready = || {
        if crate::db::master_status()?.unlocked { Ok(()) }
        else { Err("Buka kunci Vanta terlebih dulu.".to_string()) }
    };
    state.start(token, owner, ready, Arc::new(move |id, action| {
        app.emit_to("main", "telegram-remote-request", json!({ "id": id, "request": action })).is_ok()
    })).await
}
#[tauri::command]
pub fn telegram_stop(state: State<'_, TelegramRemote>) { state.disable(); }
#[tauri::command]
pub fn telegram_status(state: State<'_, TelegramRemote>) -> BotStatus { state.status() }
#[tauri::command]
pub fn telegram_claim(state: State<'_, TelegramRemote>, id: String) -> bool { state.claim(&id) }
#[tauri::command]
pub fn telegram_complete(state: State<'_, TelegramRemote>, id: String, result: Value) -> bool { state.complete(&id, result) }
#[tauri::command]
pub fn telegram_finish(state: State<'_, TelegramRemote>, id: String, text: Option<String>) { state.finish(&id, text); }
