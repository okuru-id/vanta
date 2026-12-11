//! Explicit bridge from the small phone protocol to the main desktop window.
use std::sync::Arc;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

pub use crate::remote_http::RemoteAccess;
use crate::remote_http::{Setup, Status};

pub fn disable(state: &RemoteAccess) { state.disable(); }

#[tauri::command]
pub async fn remote_start(app: AppHandle, state: State<'_, RemoteAccess>, origin: String) -> Result<(), String> {
    let ready = || if crate::db::master_status()?.unlocked { Ok(()) } else { Err("Unlock Vanta first.".into()) };
    ready()?;
    state.start(&origin, ready, Arc::new(move |id, action| {
        app.emit_to("main", "remote-access-request", json!({ "id": id, "request": action })).is_ok()
    })).await
}
#[tauri::command]
pub fn remote_stop(state: State<'_, RemoteAccess>) { state.disable(); }

#[tauri::command]
pub fn remote_status(state: State<'_, RemoteAccess>) -> Status { state.status() }

#[tauri::command]
pub fn remote_pairing(state: State<'_, RemoteAccess>) -> Result<Setup, String> { state.pairing() }

#[tauri::command]
pub fn remote_claim(state: State<'_, RemoteAccess>, id: String) -> bool { state.claim(&id) }

#[tauri::command]
pub fn remote_complete(state: State<'_, RemoteAccess>, id: String, result: Value) { state.complete(&id, result); }
