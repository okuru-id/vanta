//! Config orkestrator disimpan dalam entri SQLite yang dipakai Preferences sejak awal.

use crate::db::{db, kv_read, kv_write};
use rusqlite::{Connection, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use tauri::{AppHandle, Emitter};

const PROFILES_KEY: &str = "vanta-agent-profiles";
const ORCHESTRATORS_KEY: &str = "vanta-agent-orchestrators";
const CHANGED: &str = "agent-orchestrators-changed";
const BRIEF_LIMIT: usize = 600;
const ROLE_LIMIT: usize = 80;
const MODEL_ID_LIMIT: usize = 200;
const POSITION_LIMIT: u16 = 10_000;
pub const INSTRUCTIONS: &str = "Buat dan atur orkestrator Vanta untuk pengguna. Pakai orchestrator_profiles untuk mengambil ID profil, lalu orchestrator_create atau orchestrator_update. Orkestrator yang disimpan muncul di Alat ruang kerja → Orkestrator dan dapat dipilih saat membuat thread proyek. Pengguna menyetujui delegasi dari thread proyek.";

#[derive(Deserialize, Serialize)]
struct Profile {
    id: String,
    name: String,
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Permission {
    Ask,
    Deny,
}

#[derive(Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct WorkflowNode {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    role: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    depends_on: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permission: Option<Permission>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failover_profile_id: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Orchestrator {
    id: String,
    name: String,
    coordinator_id: String,
    worker_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    coordinator_brief: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    worker_briefs: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    workflow: BTreeMap<String, WorkflowNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Changes {
    name: Option<String>,
    coordinator_id: Option<String>,
    worker_ids: Option<Vec<String>>,
    coordinator_brief: Option<String>,
    worker_briefs: Option<BTreeMap<String, String>>,
    workflow: Option<BTreeMap<String, WorkflowNode>>,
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

fn validate_workflow(item: &Orchestrator, workers: &HashSet<&str>, profiles: &[Profile]) -> Result<(), String> {
    let profiles: HashSet<_> = profiles.iter().map(|profile| profile.id.as_str()).collect();
    let mut remaining = BTreeMap::new();
    let mut unlocks: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for id in workers {
        let deps = item.workflow.get(*id).map(|node| node.depends_on.len()).unwrap_or(0);
        remaining.insert(*id, deps);
    }
    for (id, node) in &item.workflow {
        let id = id.as_str();
        let is_worker = workers.contains(id);
        if !is_worker && id != item.coordinator_id {
            return Err("Workflow hanya boleh memuat anggota tim.".into());
        }
        if !is_worker && (!node.depends_on.is_empty() || node.x.is_some() || node.y.is_some()
            || node.model_id.is_some() || node.failover_profile_id.is_some())
        {
            return Err("Dependensi, posisi, model, dan cadangan hanya untuk worker.".into());
        }
        if node.model_id.as_ref().is_some_and(|id| {
            id.chars().count() > MODEL_ID_LIMIT || id.chars().any(char::is_control)
        }) {
            return Err("ID model worker tidak valid.".into());
        }
        if let Some(fallback) = node.failover_profile_id.as_deref() {
            if fallback == item.coordinator_id || workers.contains(fallback) || !profiles.contains(fallback) {
                return Err("Cadangan harus profil yang tersedia di luar anggota tim.".into());
            }
        }
        if node.role.chars().count() > ROLE_LIMIT
            || node.x.is_some_and(|x| x > POSITION_LIMIT)
            || node.y.is_some_and(|y| y > POSITION_LIMIT)
        {
            return Err("Role atau posisi workflow melewati batas.".into());
        }
        let mut unique = HashSet::new();
        for dependency in &node.depends_on {
            let dependency = dependency.as_str();
            if dependency == id || !workers.contains(dependency) || !unique.insert(dependency) {
                return Err("Dependensi worker tidak valid.".into());
            }
            unlocks.entry(dependency).or_default().push(id);
        }
    }
    let mut ready: Vec<_> = remaining.iter().filter(|(_, n)| **n == 0).map(|(&id, _)| id).collect();
    let mut count = 0;
    while let Some(id) = ready.pop() {
        count += 1;
        for dependent in unlocks.remove(id).unwrap_or_default() {
            let pending = remaining.get_mut(dependent).expect("validated worker");
            *pending -= 1;
            if *pending == 0 {
                ready.push(dependent);
            }
        }
    }
    if count != workers.len() {
        return Err("Dependensi workflow membentuk siklus.".into());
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
                coordinator_brief: String::new(),
                worker_briefs: BTreeMap::new(),
                workflow: BTreeMap::new(),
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
        if let Some(brief) = changes.coordinator_brief {
            item.coordinator_brief = brief.trim().into();
        }
        if let Some(briefs) = changes.worker_briefs {
            item.worker_briefs = briefs.into_iter().map(|(id, brief)| (id, brief.trim().to_owned())).collect();
        }
        let workers: HashSet<_> = item.worker_ids.iter().map(String::as_str).collect();
        item.worker_briefs.retain(|id, brief| workers.contains(id.as_str()) && !brief.is_empty());
        if let Some(workflow) = changes.workflow {
            item.workflow = workflow;
            for node in item.workflow.values_mut() {
                node.role = node.role.trim().to_owned();
                node.model_id = node.model_id.take().and_then(|value| {
                    (!value.trim().is_empty()).then(|| value.trim().to_owned())
                });
            }
        } else {
            let coordinator_id = item.coordinator_id.as_str();
            item.workflow.retain(|id, node| {
                node.depends_on.retain(|dep| workers.contains(dep.as_str()));
                if id == coordinator_id {
                    node.depends_on.clear();
                    node.x = None;
                    node.y = None;
                    node.model_id = None;
                    node.failover_profile_id = None;
                    true
                } else {
                    workers.contains(id.as_str())
                }
            });
        }
        item.workflow.retain(|_, node| *node != WorkflowNode::default());
        let profiles = load(tx, PROFILES_KEY)?;
        validate(&item, &profiles)?;
        validate_workflow(&item, &workers, &profiles)?;
        if item.coordinator_brief.chars().count() > BRIEF_LIMIT
            || item.worker_briefs.values().any(|brief| brief.chars().count() > BRIEF_LIMIT)
        {
            return Err("Arahan per peran maksimal 600 karakter.".into());
        }
        if let Some(index) = index {
            items[index] = item.clone();
        } else {
            // Pengulangan panggilan MCP yang sama tetap mengembalikan profil yang sama.
            if let Some(existing) = items.iter().find(|existing| {
                existing.name == item.name
                    && existing.coordinator_id == item.coordinator_id
                    && existing.worker_ids == item.worker_ids
                    && existing.coordinator_brief == item.coordinator_brief
                    && existing.worker_briefs == item.worker_briefs
                    && existing.workflow == item.workflow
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

// ACP providers can inspect team membership, not the user's saved role instructions.
fn mcp_summary(item: &Orchestrator) -> Value {
    json!({
        "id": item.id,
        "name": item.name,
        "coordinatorId": item.coordinator_id,
        "workerIds": item.worker_ids,
    })
}

fn execute_tool(conn: &mut Connection, name: &str, args: Value) -> Result<(Value, bool), String> {
    match name {
        "orchestrator_profiles" => Ok((json!(load::<Profile>(conn, PROFILES_KEY)?), false)),
        "orchestrator_list" => {
            let teams = load::<Orchestrator>(conn, ORCHESTRATORS_KEY)?;
            Ok((Value::Array(teams.iter().map(mcp_summary).collect()), false))
        }
        "orchestrator_create" | "orchestrator_update" => {
            let mut data = args
                .as_object()
                .cloned()
                .ok_or("Argumen orkestrator harus berupa objek.")?;
            if ["coordinatorBrief", "workerBriefs", "workflow"].iter().any(|key| data.contains_key(*key)) {
                return Err("Arahan, alur, dan izin agent hanya dapat disunting melalui Pengaturan Vanta.".into());
            }
            let id = if name == "orchestrator_update" {
                Some(
                    data.remove("id")
                        .and_then(|value| value.as_str().map(str::to_owned))
                        .ok_or("ID orkestrator wajib diisi.")?,
                )
            } else {
                None
            };
            let changes: Changes = serde_json::from_value(Value::Object(data)).map_err(|e| e.to_string())?;
            if let Some(id) = id.as_deref() {
                if changes.coordinator_id.is_some() || changes.worker_ids.is_some() {
                    let teams = load::<Orchestrator>(conn, ORCHESTRATORS_KEY)?;
                    if let Some(team) = teams.iter().find(|team| team.id == id && !team.workflow.is_empty()) {
                        if changes.coordinator_id.as_ref().is_some_and(|value| value != &team.coordinator_id)
                            || changes.worker_ids.as_ref().is_some_and(|value| value != &team.worker_ids)
                        {
                            return Err("Keanggotaan tim dengan workflow atau izin khusus hanya dapat diubah melalui Pengaturan Vanta.".into());
                        }
                    }
                }
            }
            Ok((mcp_summary(&save(conn, id.as_deref(), changes)?), true))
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
    fn settings_persist_role_briefs_without_allowing_agent_edits() {
        let _guard = crate::db::TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        kv_write(&conn, PROFILES_KEY, Some(r#"[{"id":"A","name":"Lead"},{"id":"B","name":"PM"},{"id":"C","name":"QA"}]"#)).unwrap();
        let changes = serde_json::from_value(json!({
            "name": "Team", "coordinatorId": "A", "workerIds": ["B", "C"],
            "coordinatorBrief": " Coordinate ", "workerBriefs": {"B": " Review product ", "C": "QA", "A": "ignore"},
        })).unwrap();
        let team = save(&mut conn, None, changes).unwrap();
        assert_eq!(team.coordinator_brief, "Coordinate");
        assert_eq!(team.worker_briefs.len(), 2);
        assert_eq!(team.worker_briefs.get("B").map(String::as_str), Some("Review product"));
        let saved = load::<Orchestrator>(&conn, ORCHESTRATORS_KEY).unwrap();
        assert_eq!(saved[0].worker_briefs, team.worker_briefs);
        let (mcp, _) = execute_tool(&mut conn, "orchestrator_list", Value::Null).unwrap();
        assert!(mcp[0].get("workerBriefs").is_none());
        assert!(mcp[0].get("coordinatorBrief").is_none());

        let blocked = json!({"id": team.id, "workerBriefs": {"B": "agent-injected"}});
        assert!(execute_tool(&mut conn, "orchestrator_update", blocked).is_err());
        let remove = serde_json::from_value(json!({"workerIds": ["B"], "coordinatorBrief": ""})).unwrap();
        let updated = save(&mut conn, Some(&team.id), remove).unwrap();
        assert!(updated.coordinator_brief.is_empty());
        assert!(!updated.worker_briefs.contains_key("C"));
    }

    #[test]
    fn workflow_validates_dag_and_keeps_permission_overrides_private() {
        let _guard = crate::db::TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        kv_write(&conn, PROFILES_KEY, Some(r#"[{"id":"A","name":"Lead"},{"id":"B","name":"PM"},{"id":"C","name":"QA"}]"#)).unwrap();
        let config = json!({
            "name": "Team", "coordinatorId": "A", "workerIds": ["B", "C"],
            "workflow": {"A":{"permission":"ask"}, "B":{"role":" PM ","x":20,"y":10},
                         "C":{"role":"QA","dependsOn":["B"],"permission":"deny"}}
        });
        let saved = save(&mut conn, None, serde_json::from_value(config.clone()).unwrap()).unwrap();
        let repeat = save(&mut conn, None, serde_json::from_value(config).unwrap()).unwrap();
        assert_eq!(saved.id, repeat.id);
        let loaded = load::<Orchestrator>(&conn, ORCHESTRATORS_KEY).unwrap();
        assert_eq!(serde_json::to_value(&loaded[0]).unwrap()["workflow"]["C"]["permission"], "deny");
        assert_eq!(loaded[0].workflow["B"].role, "PM");
        for workflow in [
            json!({"B":{"dependsOn":["C"]},"C":{"dependsOn":["B"]}}),
            json!({"B":{"dependsOn":["bogus"]}}),
            json!({"B":{"dependsOn":["B"]}}),
            json!({"B":{"dependsOn":["C","C"]}}),
            json!({"A":{"dependsOn":["B"]}}),
            json!({"C":{"x":10001}}),
        ] {
            let changes = serde_json::from_value(json!({"workflow":workflow})).unwrap();
            assert!(save(&mut conn, Some(&saved.id), changes).is_err());
        }
        assert!(serde_json::from_value::<Changes>(json!({"workflow":{"B":{"permission":"auto"}}})).is_err());
        assert!(execute_tool(&mut conn, "orchestrator_update", json!({"id": saved.id, "workflow":{}})).is_err());
        assert!(mcp_summary(&saved).get("workflow").is_none());
        assert!(execute_tool(&mut conn, "orchestrator_update", json!({"id": saved.id, "workerIds":["B"]})).is_err());
        let removed = save(&mut conn, Some(&saved.id), serde_json::from_value(json!({"workerIds":["C"]})).unwrap()).unwrap();
        assert!(!removed.workflow.contains_key("B"));
        assert!(removed.workflow["C"].depends_on.is_empty());
    }

    #[test]
    fn workflow_stores_worker_model_and_validates_quota_failover() {
        let _guard = crate::db::TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);").unwrap();
        kv_write(&conn, PROFILES_KEY, Some(r#"[{"id":"A","name":"Lead"},{"id":"B","name":"UI"},{"id":"C","name":"QA"},{"id":"D","name":"Backup"}]"#)).unwrap();
        let config = serde_json::from_value(json!({
            "name":"Team","coordinatorId":"A","workerIds":["B","C"],
            "workflow":{"B":{"modelId":" local/model-v2 ","failoverProfileId":"D"}}
        })).unwrap();
        let saved = save(&mut conn, None, config).unwrap();
        let reloaded = load::<Orchestrator>(&conn, ORCHESTRATORS_KEY).unwrap();
        assert_eq!(reloaded[0].workflow["B"].model_id.as_deref(), Some("local/model-v2"));
        assert_eq!(reloaded[0].workflow["B"].failover_profile_id.as_deref(), Some("D"));
        for workflow in [
            json!({"B":{"failoverProfileId":"A"}}),
            json!({"B":{"failoverProfileId":"B"}}),
            json!({"B":{"failoverProfileId":"C"}}),
            json!({"B":{"failoverProfileId":"missing"}}),
            json!({"A":{"modelId":"not-a-worker"}}),
            json!({"B":{"modelId":"abc\ndef"}}),
            json!({"B":{"modelId":"x".repeat(201)}}),
        ] {
            assert!(save(&mut conn, Some(&saved.id), serde_json::from_value(json!({"workflow":workflow})).unwrap()).is_err());
        }
        assert!(mcp_summary(&saved).get("workflow").is_none());
    }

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
