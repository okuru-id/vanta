//! Config orkestrator disimpan dalam entri SQLite yang dipakai Preferences sejak awal.

use crate::db::{db, kv_read, kv_write};
use rusqlite::{Connection, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use tauri::{AppHandle, Emitter};

const PROFILES_KEY: &str = "vanta-agent-profiles";
const ORCHESTRATORS_KEY: &str = "vanta-agent-orchestrators";
const CHANGED: &str = "agent-orchestrators-changed";
pub const INSTRUCTIONS: &str = "Buat dan atur orkestrator Vanta untuk pengguna. Pakai orchestrator_profiles untuk mengambil ID profil, lalu orchestrator_create atau orchestrator_update. Orkestrator yang disimpan muncul di Preferences → Agent dan dapat dipilih saat membuat thread proyek. Pengguna menyetujui delegasi dari thread proyek.";

#[derive(Deserialize, Serialize)]
struct Profile {
    id: String,
    name: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Orchestrator {
    id: String,
    name: String,
    coordinator_id: String,
    worker_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Changes {
    name: Option<String>,
    coordinator_id: Option<String>,
    worker_ids: Option<Vec<String>>,
}

fn load<T: DeserializeOwned>(conn: &Connection, key: &str) -> Result<Vec<T>, String> {
    match kv_read(conn, key)? {
        Some(value) => serde_json::from_str(&value).map_err(|e| e.to_string()),
        None => Ok(Vec::new()),
    }
}

fn validate(item: &Orchestrator, profiles: &[Profile]) -> Result<(), String> {
    if item.name.is_empty() {
        return Err("Nama orkestrator wajib diisi.".into());
    }
    let ids: HashSet<_> = profiles.iter().map(|profile| profile.id.as_str()).collect();
    if !ids.contains(item.coordinator_id.as_str()) {
        return Err(format!(
            "Profil koordinator tidak tersedia: {}",
            item.coordinator_id
        ));
    }
    if item.worker_ids.is_empty() {
        return Err("Pilih minimal satu worker.".into());
    }
    let mut used = HashSet::from([item.coordinator_id.as_str()]);
    for worker in &item.worker_ids {
        if !ids.contains(worker.as_str()) {
            return Err(format!("Profil worker tidak tersedia: {worker}"));
        }
        if !used.insert(worker.as_str()) {
            return Err(format!(
                "Profil harus unik dalam satu orkestrator: {worker}"
            ));
        }
    }
    Ok(())
}

fn edit_store<T>(
    conn: &mut Connection,
    edit: impl FnOnce(&Connection, &mut Vec<Orchestrator>) -> Result<T, String>,
) -> Result<T, String> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let mut items = load(&tx, ORCHESTRATORS_KEY)?;
    let result = edit(&tx, &mut items)?;
    let value = serde_json::to_string(&items).map_err(|e| e.to_string())?;
    kv_write(&tx, ORCHESTRATORS_KEY, Some(&value))?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(result)
}

fn save(conn: &mut Connection, id: Option<&str>, changes: Changes) -> Result<Orchestrator, String> {
    edit_store(conn, |tx, items| {
        let index = id
            .map(|id| {
                items
                    .iter()
                    .position(|item| item.id == id)
                    .ok_or_else(|| format!("Orkestrator tidak ditemukan: {id}"))
            })
            .transpose()?;
        let mut item = index
            .map(|index| items[index].clone())
            .unwrap_or_else(|| Orchestrator {
                id: uuid::Uuid::new_v4().to_string(),
                name: String::new(),
                coordinator_id: String::new(),
                worker_ids: Vec::new(),
            });
        if let Some(name) = changes.name {
            item.name = name.trim().into();
        }
        if let Some(coordinator) = changes.coordinator_id {
            item.coordinator_id = coordinator;
        }
        if let Some(workers) = changes.worker_ids {
            item.worker_ids = workers;
        }
        validate(&item, &load(tx, PROFILES_KEY)?)?;
        if let Some(index) = index {
            items[index] = item.clone();
        } else {
            // Pengulangan panggilan MCP yang sama tetap mengembalikan profil yang sama.
            if let Some(existing) = items.iter().find(|existing| {
                existing.name == item.name
                    && existing.coordinator_id == item.coordinator_id
                    && existing.worker_ids == item.worker_ids
            }) {
                return Ok(existing.clone());
            }
            items.push(item.clone());
        }
        Ok(item)
    })
}

fn changed(app: &AppHandle) {
    let _ = app.emit(CHANGED, ());
}

#[tauri::command]
pub fn orchestrator_list() -> Result<Vec<Orchestrator>, String> {
    let conn = db()?.lock().unwrap();
    load(&conn, ORCHESTRATORS_KEY)
}

#[tauri::command]
pub fn orchestrator_save(
    app: AppHandle,
    id: Option<String>,
    changes: Changes,
) -> Result<Orchestrator, String> {
    let item = save(&mut db()?.lock().unwrap(), id.as_deref(), changes)?;
    changed(&app);
    Ok(item)
}

#[tauri::command]
pub fn orchestrator_delete(app: AppHandle, id: String) -> Result<(), String> {
    edit_store(&mut db()?.lock().unwrap(), |_, items| {
        items.retain(|item| item.id != id);
        Ok(())
    })?;
    changed(&app);
    Ok(())
}

pub fn tools() -> Value {
    let schema = |properties: Value, required: &[&str]| {
        json!({
            "type": "object", "properties": properties, "required": required, "additionalProperties": false,
        })
    };
    let fields = json!({
        "name": { "type": "string" },
        "coordinatorId": { "type": "string", "description": "ID profil koordinator dari orchestrator_profiles." },
        "workerIds": { "type": "array", "items": { "type": "string" }, "minItems": 1, "uniqueItems": true,
            "description": "ID profil worker dari orchestrator_profiles. Koordinator memakai ID terpisah." },
    });
    let mut update_fields = fields.clone();
    update_fields["id"] =
        json!({ "type": "string", "description": "ID orkestrator dari orchestrator_list." });
    json!([
        { "name": "orchestrator_profiles", "description": "Daftar ID dan nama profil agent yang bisa dipilih sebagai koordinator atau worker.",
          "inputSchema": schema(json!({}), &[]), "annotations": { "readOnlyHint": true } },
        { "name": "orchestrator_list", "description": "Daftar konfigurasi orkestrator yang tersimpan di Vanta.",
          "inputSchema": schema(json!({}), &[]), "annotations": { "readOnlyHint": true } },
        { "name": "orchestrator_create", "description": "Simpan orkestrator dengan satu koordinator dan satu atau lebih worker. Hasil memuat ID orkestrator.",
          "inputSchema": schema(fields, &["name", "coordinatorId", "workerIds"]), "annotations": { "idempotentHint": true, "destructiveHint": false } },
        { "name": "orchestrator_update", "description": "Ubah konfigurasi orkestrator berdasarkan ID. Field yang tidak dikirim ikut dipertahankan; workerIds mengganti daftar worker.",
          "inputSchema": schema(update_fields, &["id"]), "annotations": { "idempotentHint": true } },
    ])
}

fn execute_tool(conn: &mut Connection, name: &str, args: Value) -> Result<(Value, bool), String> {
    match name {
        "orchestrator_profiles" => Ok((json!(load::<Profile>(conn, PROFILES_KEY)?), false)),
        "orchestrator_list" => Ok((json!(load::<Orchestrator>(conn, ORCHESTRATORS_KEY)?), false)),
        "orchestrator_create" | "orchestrator_update" => {
            let mut data = args
                .as_object()
                .cloned()
                .ok_or("Argumen orkestrator harus berupa objek.")?;
            let id = if name == "orchestrator_update" {
                Some(
                    data.remove("id")
                        .and_then(|value| value.as_str().map(str::to_owned))
                        .ok_or("ID orkestrator wajib diisi.")?,
                )
            } else {
                None
            };
            let changes = serde_json::from_value(Value::Object(data)).map_err(|e| e.to_string())?;
            Ok((json!(save(conn, id.as_deref(), changes)?), true))
        }
        _ => Err(format!("Tool tidak dikenal: {name}")),
    }
}

pub fn call_tool(app: &AppHandle, name: &str, args: Value) -> Value {
    let result = db().and_then(|conn| execute_tool(&mut conn.lock().unwrap(), name, args));
    match result {
        Ok((value, edited)) => {
            if edited {
                changed(app);
            }
            json!({ "content": [{ "type": "text", "text": value.to_string() }] })
        }
        Err(error) => json!({ "content": [{ "type": "text", "text": error }], "isError": true }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_reads_and_updates_existing_sqlite_config() {
        let _guard = crate::db::TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        kv_write(&conn, PROFILES_KEY, Some(r#"[{"id":"A","name":"Agent A","command":"private command"},{"id":"B","name":"Agent B"}]"#)).unwrap();
        kv_write(
            &conn,
            ORCHESTRATORS_KEY,
            Some(r#"[{"id":"saved","name":"Existing","coordinatorId":"A","workerIds":["B"]}]"#),
        )
        .unwrap();

        let (profiles, _) = execute_tool(&mut conn, "orchestrator_profiles", Value::Null).unwrap();
        assert_eq!(profiles[0], json!({ "id": "A", "name": "Agent A" }));

        let create = json!({ "name": "Team", "coordinatorId": "B", "workerIds": ["A"] });
        let (first, _) = execute_tool(&mut conn, "orchestrator_create", create.clone()).unwrap();
        let (retry, _) = execute_tool(&mut conn, "orchestrator_create", create).unwrap();
        assert_eq!(first, retry);
        for workers in [
            json!(["missing"]),
            json!(["A"]),
            json!(["B", "B"]),
            json!([]),
        ] {
            assert!(execute_tool(
                &mut conn,
                "orchestrator_update",
                json!({ "id": "saved", "workerIds": workers })
            )
            .is_err());
        }
        let (updated, _) = execute_tool(
            &mut conn,
            "orchestrator_update",
            json!({ "id": "saved", "name": " Renamed " }),
        )
        .unwrap();
        assert_eq!(
            updated,
            json!({ "id": "saved", "name": "Renamed", "coordinatorId": "A", "workerIds": ["B"] })
        );
        let (list, _) = execute_tool(&mut conn, "orchestrator_list", Value::Null).unwrap();
        assert_eq!(list, json!([updated, first]));
    }
}
