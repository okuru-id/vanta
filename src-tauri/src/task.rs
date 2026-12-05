//! Task manager agent: daftar tugas per folder kerja (`scope`) di tabel `tasks` vanta.db.
//! Dipakai UI (setiap permintaan ke agent jadi task, antrean = task `queued`) dan agent lewat
//! server MCP `vanta-tasks` (lihat browser.rs). Setiap perubahan memancarkan `tasks-changed`.

use crate::db::db;
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use tauri::{AppHandle, Emitter};

pub const STATUSES: [&str; 5] = ["queued", "running", "done", "failed", "cancelled"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    id: i64,
    parent_id: Option<i64>,
    title: String,
    status: String,
    note: String,
    created: i64,
    updated: i64,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn check_status(s: &str) -> Result<(), String> {
    if STATUSES.contains(&s) {
        Ok(())
    } else {
        Err(format!(
            "status harus salah satu dari: {}",
            STATUSES.join(", ")
        ))
    }
}

pub fn list(scope: &str) -> Result<Vec<Task>, String> {
    let c = db()?.lock().unwrap();
    let mut st = c
        .prepare("SELECT id, title, status, note, created, updated, parent_id FROM tasks WHERE scope = ?1
                  ORDER BY COALESCE(parent_id, id), parent_id IS NOT NULL, plan_order IS NULL, plan_order, id")
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([scope], |r| {
            Ok(Task {
                id: r.get(0)?,
                title: r.get(1)?,
                status: r.get(2)?,
                note: r.get(3)?,
                created: r.get(4)?,
                updated: r.get(5)?,
                parent_id: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

pub fn add(scope: &str, title: &str, status: &str, parent_id: Option<i64>) -> Result<i64, String> {
    check_status(status)?;
    let title = title.trim();
    if title.is_empty() {
        return Err("title kosong".into());
    }
    let c = db()?.lock().unwrap();
    let t = now();
    let inserted = c.execute(
        "INSERT INTO tasks (scope, title, status, created, updated, parent_id)
         SELECT ?1, ?2, ?3, ?4, ?4, ?5 WHERE ?5 IS NULL OR EXISTS (
           SELECT 1 FROM tasks WHERE scope = ?1 AND id = ?5 AND parent_id IS NULL AND status = 'running'
         )",
        params![scope, title, status, t, parent_id],
    )
    .map_err(|e| e.to_string())?;
    if inserted == 0 {
        return Err("Task induk aktif tidak ditemukan di folder kerja ini.".into());
    }
    Ok(c.last_insert_rowid())
}

/// Field `None` tidak diubah.
pub fn update(
    scope: &str,
    id: i64,
    title: Option<&str>,
    status: Option<&str>,
    note: Option<&str>,
) -> Result<(), String> {
    if let Some(s) = status {
        check_status(s)?;
    }
    let c = db()?.lock().unwrap();
    let n = c
        .execute(
            "UPDATE tasks SET title = COALESCE(?3, title), status = COALESCE(?4, status), note = COALESCE(?5, note), updated = ?6
             WHERE id = ?1 AND scope = ?2",
            params![id, scope, title.map(str::trim).filter(|t| !t.is_empty()), status, note, now()],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        Err(format!("task {id} tidak ditemukan"))
    } else {
        Ok(())
    }
}

/// `id` None = hapus semua task yang sudah selesai (done/failed/cancelled).
pub fn delete(scope: &str, id: Option<i64>) -> Result<(), String> {
    let c = db()?.lock().unwrap();
    match id {
        Some(id) => c.execute("DELETE FROM tasks WHERE scope = ?1 AND (id = ?2 OR parent_id = ?2)", params![scope, id]),
        None => c.execute(
            "DELETE FROM tasks WHERE scope = ?1 AND COALESCE(parent_id, id) IN (
               SELECT parent.id FROM tasks parent
               WHERE parent.scope = ?1 AND parent.parent_id IS NULL AND parent.status IN ('done', 'failed', 'cancelled')
                 AND NOT EXISTS (SELECT 1 FROM tasks child WHERE child.scope = ?1 AND child.parent_id = parent.id
                                 AND child.status IN ('queued', 'running'))
             )",
            [scope],
        ),
    }
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
pub struct PlanStep {
    content: String,
    status: Option<String>,
}

fn sync_plan(scope: &str, parent_id: i64, steps: &[PlanStep]) -> Result<bool, String> {
    let mut conn = db()?.lock().unwrap();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let running: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE scope = ?1 AND id = ?2 AND parent_id IS NULL AND status = 'running')",
        params![scope, parent_id], |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    // Abaikan snapshot yang sampai setelah giliran ditutup atau task dihapus.
    if !running {
        return Ok(false);
    }

    let mut existing: HashMap<String, VecDeque<(i64, i64)>> = HashMap::new();
    {
        let mut stmt = tx
            .prepare(
                "SELECT title, id, plan_order FROM tasks WHERE scope = ?1 AND parent_id = ?2
                                   AND plan_order IS NOT NULL ORDER BY plan_order, id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![scope, parent_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (title, id, order) = row.map_err(|e| e.to_string())?;
            existing.entry(title).or_default().push_back((id, order));
        }
    }

    let time = now();
    let mut changes = 0;
    let mut order = 0_i64;
    for step in steps {
        let title = step.content.trim();
        if title.is_empty() {
            continue;
        }
        let status = match step.status.as_deref() {
            Some("completed") => "done",
            Some("in_progress") => "running",
            _ => "queued",
        };
        changes += match existing.get_mut(title).and_then(VecDeque::pop_front) {
            Some((id, _)) => tx.execute(
                "UPDATE tasks SET status = ?1, plan_order = ?2, updated = ?3 WHERE id = ?4 AND (status != ?1 OR plan_order != ?2)",
                params![status, order, time, id],
            ),
            None => tx.execute(
                "INSERT INTO tasks (scope, title, status, created, updated, parent_id, plan_order) VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6)",
                params![scope, title, status, time, parent_id, order],
            ),
        }.map_err(|e| e.to_string())?;
        order += 1;
    }

    // Simpan jejak langkah yang dicoret setelah langkah rencana aktif. Task dari MCP tetap terpisah.
    let mut removed: Vec<_> = existing.into_values().flatten().collect();
    removed.sort_by_key(|&(id, order)| (order, id));
    for (id, _) in removed {
        changes += tx.execute(
            "UPDATE tasks SET status = CASE WHEN status IN ('queued', 'running') THEN 'cancelled' ELSE status END,
                              plan_order = ?1, updated = ?2
             WHERE id = ?3 AND (status IN ('queued', 'running') OR plan_order != ?1)",
            params![order, time, id],
        ).map_err(|e| e.to_string())?;
        order += 1;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(changes > 0)
}

fn finish(scope: &str, id: i64, status: &str, note: Option<&str>) -> Result<bool, String> {
    if !matches!(status, "done" | "failed" | "cancelled") {
        return Err("Status akhir task tidak valid.".into());
    }
    let conn = db()?.lock().unwrap();
    // Langkah yang belum selesai ditutup tanpa mengklaim bahwa agent telah menyelesaikannya.
    let changes = conn.execute(
        "UPDATE tasks SET status = CASE
           WHEN id = ?2 THEN ?3 WHEN status = 'running' AND ?3 = 'failed' THEN 'failed' ELSE 'cancelled' END,
         note = CASE WHEN id = ?2 THEN COALESCE(?4, note) ELSE note END, updated = ?5
         WHERE scope = ?1 AND (id = ?2 OR (parent_id = ?2 AND status IN ('queued', 'running')))",
        params![scope, id, status, note, now()],
    ).map_err(|e| e.to_string())?;
    Ok(changes > 0)
}

fn changed(app: &AppHandle, scope: &str) {
    let _ = app.emit("tasks-changed", scope);
}

#[tauri::command]
pub fn task_list(scope: String) -> Result<Vec<Task>, String> {
    list(&scope)
}

#[tauri::command]
pub fn task_add(
    app: AppHandle,
    scope: String,
    title: String,
    status: String,
    parent_id: Option<i64>,
) -> Result<i64, String> {
    let id = add(&scope, &title, &status, parent_id)?;
    changed(&app, &scope);
    Ok(id)
}

#[tauri::command]
pub fn task_sync_plan(
    app: AppHandle,
    scope: String,
    id: i64,
    steps: Vec<PlanStep>,
) -> Result<(), String> {
    if sync_plan(&scope, id, &steps)? {
        changed(&app, &scope);
    }
    Ok(())
}

#[tauri::command]
pub fn task_finish(
    app: AppHandle,
    scope: String,
    id: i64,
    status: String,
    note: Option<String>,
) -> Result<(), String> {
    if finish(&scope, id, &status, note.as_deref())? {
        changed(&app, &scope);
    }
    Ok(())
}

#[tauri::command]
pub fn task_update(
    app: AppHandle,
    scope: String,
    id: i64,
    title: Option<String>,
    status: Option<String>,
    note: Option<String>,
) -> Result<(), String> {
    update(
        &scope,
        id,
        title.as_deref(),
        status.as_deref(),
        note.as_deref(),
    )?;
    changed(&app, &scope);
    Ok(())
}

#[tauri::command]
pub fn task_delete(app: AppHandle, scope: String, id: Option<i64>) -> Result<(), String> {
    delete(&scope, id)?;
    changed(&app, &scope);
    Ok(())
}

// --- MCP `vanta-tasks` ---------------------------------------------------------------------

pub const INSTRUCTIONS: &str = "Task manager Vanta untuk folder kerja ini. Vanta membuat task induk untuk setiap permintaan user dan menyinkronkan rencana ACP sebagai subtugas. Jika tidak memakai rencana ACP, buat subtugas dengan task_add dan parentId dari prompt, lalu ubah status lewat task_update. Sesuaikan subtugas saat pekerjaan berubah.";

pub fn tools() -> Value {
    let obj = |props: Value, required: &[&str]| json!({ "type": "object", "properties": props, "required": required });
    let status = json!({ "type": "string", "enum": STATUSES });
    json!([
        { "name": "task_list", "description": "Semua task di folder kerja ini (id, title, status, note).", "inputSchema": obj(json!({}), &[]) },
        { "name": "task_add", "description": "Tambah task atau subtugas. status default queued.",
          "inputSchema": obj(json!({ "title": { "type": "string" }, "status": status,
            "parentId": { "type": "integer", "description": "ID task induk aktif untuk menambahkan subtugas." } }), &["title"]) },
        { "name": "task_update", "description": "Ubah title, status, atau note (catatan hasil/progres) sebuah task.",
          "inputSchema": obj(json!({ "id": { "type": "integer" }, "title": { "type": "string" }, "status": status, "note": { "type": "string" } }), &["id"]) },
        { "name": "task_delete", "description": "Hapus task berdasarkan id.", "inputSchema": obj(json!({ "id": { "type": "integer" } }), &["id"]) },
    ])
}

pub fn call_tool(app: &AppHandle, scope: &str, name: &str, args: &Value) -> Value {
    let s = |k: &str| args[k].as_str();
    let id = args["id"].as_i64();
    let result = match name {
        "task_list" => list(scope).map(|t| json!(t)),
        "task_add" => {
            let parent = args
                .get("parentId")
                .filter(|value| !value.is_null())
                .map(|value| {
                    value
                        .as_i64()
                        .ok_or_else(|| "parentId harus berupa bilangan bulat.".to_string())
                })
                .transpose();
            parent
                .and_then(|parent| {
                    add(
                        scope,
                        s("title").unwrap_or(""),
                        s("status").unwrap_or("queued"),
                        parent,
                    )
                })
                .map(|id| json!({ "id": id }))
        }
        "task_update" => id
            .ok_or("id wajib".to_string())
            .and_then(|id| update(scope, id, s("title"), s("status"), s("note")))
            .map(|_| json!("ok")),
        "task_delete" => id
            .ok_or("id wajib".to_string())
            .and_then(|id| delete(scope, Some(id)))
            .map(|_| json!("ok")),
        _ => Err(format!("tool tidak dikenal: {name}")),
    };
    if result.is_ok() && name != "task_list" {
        changed(app, scope);
    }
    match result {
        Ok(v) => {
            json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default() }] })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alur_task() {
        let scope = "/tmp/test-task-scope";
        let id = super::add(scope, " Tulis test ", "running", None).unwrap();
        assert!(super::add(scope, "x", "aneh", None).is_err());
        super::update(scope, id, None, Some("done"), Some("selesai")).unwrap();
        assert!(super::update("lain", id, None, Some("done"), None).is_err());
        let t = &super::list(scope).unwrap()[0];
        assert_eq!(
            (t.title.as_str(), t.status.as_str(), t.note.as_str()),
            ("Tulis test", "done", "selesai")
        );
        super::delete(scope, None).unwrap();
        assert!(super::list(scope).unwrap().is_empty());
    }

    #[test]
    fn plan_changes_keep_matching_steps_and_manual_subtasks() {
        let scope = "/tmp/vanta-test-plan-subtasks";
        let parent = add(scope, "Tambah fitur", "running", None).unwrap();
        let independent = add(scope, "Prompt lain", "queued", None).unwrap();
        let manual = add(scope, "Verifikasi manual", "running", Some(parent)).unwrap();
        assert!(add("lain", "Salah folder", "queued", Some(parent)).is_err());
        assert!(add(scope, "Induk belum aktif", "queued", Some(independent)).is_err());
        assert!(add(scope, "Salah tingkat", "queued", Some(manual)).is_err());

        let step = |content: &str, status: &str| PlanStep {
            content: content.into(),
            status: Some(status.into()),
        };
        let first = [
            step("Implementasi", "in_progress"),
            step("Langkah lama", "pending"),
        ];
        assert!(sync_plan(scope, parent, &first).unwrap());
        assert!(!sync_plan(scope, parent, &first).unwrap());
        let id_of = |title| {
            list(scope)
                .unwrap()
                .into_iter()
                .find(|task| task.title == title)
                .unwrap()
                .id
        };
        let implementation_id = id_of("Implementasi");
        let revised = [
            step("Pemeriksaan baru", "in_progress"),
            step("Implementasi", "completed"),
        ];
        assert!(sync_plan(scope, parent, &revised).unwrap());
        assert!(!sync_plan(scope, parent, &revised).unwrap());
        assert_eq!(id_of("Implementasi"), implementation_id);
        let children = |tasks: Vec<Task>| {
            tasks
                .into_iter()
                .filter(|task| task.parent_id == Some(parent))
                .collect::<Vec<_>>()
        };
        let current = children(list(scope).unwrap());
        assert_eq!(
            current
                .iter()
                .map(|task| (task.title.as_str(), task.status.as_str()))
                .collect::<Vec<_>>(),
            [
                ("Pemeriksaan baru", "running"),
                ("Implementasi", "done"),
                ("Langkah lama", "cancelled"),
                ("Verifikasi manual", "running"),
            ]
        );
        delete(scope, None).unwrap();
        assert_eq!(children(list(scope).unwrap()).len(), 4);

        assert!(finish(scope, parent, "cancelled", None).unwrap());
        assert!(!sync_plan(scope, parent, &first).unwrap());
        let current = children(list(scope).unwrap());
        assert_eq!(current[1].status, "done");
        assert!(current
            .iter()
            .filter(|task| task.id != implementation_id)
            .all(|task| task.status == "cancelled"));
        delete(scope, None).unwrap();
        assert_eq!(
            list(scope)
                .unwrap()
                .iter()
                .map(|task| task.id)
                .collect::<Vec<_>>(),
            [independent]
        );
    }
}
