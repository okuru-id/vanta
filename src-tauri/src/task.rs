//! Task manager agent: daftar tugas per folder kerja (`scope`) di tabel `tasks` vanta.db.
//! Dipakai UI (setiap permintaan ke agent jadi task, antrean = task `queued`) dan agent lewat
//! server MCP `vanta-tasks` (lihat browser.rs). Setiap perubahan memancarkan `tasks-changed`.

use crate::db::{db, kv_read, TASK_NOTIFICATIONS_KEY, TASK_NOTIFICATION_SOUND_KEY};
use crate::i18n::tr;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::{ActionPerformed, NotificationExt};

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

/// Task satu scope, untuk panel Task global (semua project).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeTasks {
    scope: String,
    tasks: Vec<Task>,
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
    list_in(&c, scope)
}

fn list_in(c: &Connection, scope: &str) -> Result<Vec<Task>, String> {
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

/// Semua task di semua project dan thread, dikelompokkan per `scope`.
pub fn list_all() -> Result<Vec<ScopeTasks>, String> {
    let c = db()?.lock().unwrap();
    let mut st = c
        .prepare(
            "SELECT scope, id, title, status, note, created, updated, parent_id FROM tasks
             ORDER BY scope, COALESCE(parent_id, id), parent_id IS NOT NULL, plan_order IS NULL, plan_order, id",
        )
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Task {
                    id: r.get(1)?,
                    title: r.get(2)?,
                    status: r.get(3)?,
                    note: r.get(4)?,
                    created: r.get(5)?,
                    updated: r.get(6)?,
                    parent_id: r.get(7)?,
                },
            ))
        })
        .map_err(|e| e.to_string())?;
    let mut all: Vec<ScopeTasks> = Vec::new();
    for row in rows {
        let (scope, task) = row.map_err(|e| e.to_string())?;
        match all.last_mut() {
            Some(group) if group.scope == scope => group.tasks.push(task),
            _ => all.push(ScopeTasks {
                scope,
                tasks: vec![task],
            }),
        }
    }
    Ok(all)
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

fn completed_title(
    conn: &Connection,
    scope: &str,
    id: i64,
    status: Option<&str>,
) -> Result<Option<String>, String> {
    if status != Some("done") {
        return Ok(None);
    }
    conn.query_row(
        "SELECT title FROM tasks WHERE id = ?1 AND scope = ?2 AND status != 'done'",
        params![id, scope],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Field `None` tidak diubah. Kembalikan judul bila task baru saja selesai.
pub fn update(
    scope: &str,
    id: i64,
    title: Option<&str>,
    status: Option<&str>,
    note: Option<&str>,
) -> Result<Option<String>, String> {
    if let Some(s) = status {
        check_status(s)?;
    }
    let title = title.map(str::trim).filter(|t| !t.is_empty());
    let mut conn = db()?.lock().unwrap();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let completed = completed_title(&tx, scope, id, status)?;
    let n = tx
        .execute(
            "UPDATE tasks SET title = COALESCE(?3, title), status = COALESCE(?4, status), note = COALESCE(?5, note), updated = ?6
             WHERE id = ?1 AND scope = ?2",
            params![id, scope, title, status, note, now()],
        )
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Err(format!("task {id} tidak ditemukan"));
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(completed.map(|previous| title.map_or(previous, str::to_owned)))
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

fn sync_plan(scope: &str, parent_id: i64, steps: &[PlanStep]) -> Result<(bool, Vec<String>), String> {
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
        return Ok((false, Vec::new()));
    }

    let mut existing: HashMap<String, VecDeque<(i64, i64, bool)>> = HashMap::new();
    {
        let mut stmt = tx
            .prepare(
                "SELECT title, id, plan_order, status = 'done' FROM tasks WHERE scope = ?1 AND parent_id = ?2
                                   AND plan_order IS NOT NULL ORDER BY plan_order, id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![scope, parent_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (title, id, order, done) = row.map_err(|e| e.to_string())?;
            existing.entry(title).or_default().push_back((id, order, done));
        }
    }

    let time = now();
    let mut changes = 0;
    let mut completed = Vec::new();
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
        let previous = existing.get_mut(title).and_then(VecDeque::pop_front);
        if status == "done" && !previous.is_some_and(|(_, _, done)| done) {
            completed.push(title.to_owned());
        }
        changes += match previous {
            Some((id, _, _)) => tx.execute(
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
    removed.sort_by_key(|&(id, order, _)| (order, id));
    for (id, _, _) in removed {
        changes += tx.execute(
            "UPDATE tasks SET status = CASE WHEN status IN ('queued', 'running') THEN 'cancelled' ELSE status END,
                              plan_order = ?1, updated = ?2
             WHERE id = ?3 AND (status IN ('queued', 'running') OR plan_order != ?1)",
            params![order, time, id],
        ).map_err(|e| e.to_string())?;
        order += 1;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok((changes > 0, completed))
}

fn finish(scope: &str, id: i64, status: &str, note: Option<&str>) -> Result<(bool, Option<String>), String> {
    if !matches!(status, "done" | "failed" | "cancelled") {
        return Err("Status akhir task tidak valid.".into());
    }
    let mut conn = db()?.lock().unwrap();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| e.to_string())?;
    let completed = completed_title(&tx, scope, id, Some(status))?;
    // Langkah yang belum selesai ditutup tanpa mengklaim bahwa agent telah menyelesaikannya.
    let changes = tx.execute(
        "UPDATE tasks SET status = CASE
           WHEN id = ?2 THEN ?3 WHEN status = 'running' AND ?3 = 'failed' THEN 'failed' ELSE 'cancelled' END,
         note = CASE WHEN id = ?2 THEN COALESCE(?4, note) ELSE note END, updated = ?5
         WHERE scope = ?1 AND (id = ?2 OR (parent_id = ?2 AND status IN ('queued', 'running')))",
        params![scope, id, status, note, now()],
    ).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok((changes > 0, completed))
}

const EXTRA_THREAD_ID: &str = "threadId";

fn thread_id_from_scope(scope: &str) -> Option<&str> {
    scope
        .rsplit_once('#')
        .map(|(_, id)| id.trim())
        .filter(|id| !id.is_empty())
}

fn notification_thread_id(performed: &ActionPerformed) -> Option<String> {
    if performed.action_id() == "dismiss" {
        return None;
    }
    performed
        .notification()
        .and_then(|n| n.extra().get(EXTRA_THREAD_ID))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

/// Daftarkan listener klik notifikasi OS agar klik langsung memunculkan jendela
/// dan membuka thread terkait bila notifikasi berasal dari pekerjaan thread.
pub fn init_notifications(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.notification().on_action(move |performed| {
        if performed.action_id() == "dismiss" {
            return;
        }
        let thread_id = notification_thread_id(performed);
        let app_for_main = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            crate::tray::show_window(&app_for_main);
            if let Some(id) = thread_id {
                let _ = app_for_main.emit("notification-open-thread", id);
            }
        });
    });
}

fn changed(app: &AppHandle, scope: &str, completed: impl IntoIterator<Item = String>) {
    let _ = app.emit("tasks-changed", scope);
    let thread_id = thread_id_from_scope(scope);
    for title in completed {
        show_notice(
            app,
            &format!("{} · {title}", tr("Task selesai", "Task completed")),
            None,
            thread_id,
        );
    }
}

/// Notifikasi sistem untuk semua proses; mengikuti pengaturan notifikasi dan suara.
fn show_notice(app: &AppHandle, title: &str, body: Option<&str>, thread_id: Option<&str>) {
    let Ok((true, play_sound)) = notification_preferences() else {
        return;
    };
    let mut notice = app.notification().builder().title(title);
    if let Some(body) = body.filter(|b| !b.is_empty()) {
        notice = notice.body(body);
    }
    if let Some(thread_id) = thread_id.map(str::trim).filter(|id| !id.is_empty()) {
        notice = notice.extra(EXTRA_THREAD_ID, thread_id);
    }
    if play_sound {
        notice = notice.sound(if cfg!(target_os = "macos") {
            "Ping"
        } else if cfg!(windows) {
            "Default"
        } else {
            "complete"
        });
    }
    let _ = notice.show();
}

#[tauri::command]
pub fn notify(app: AppHandle, title: String, body: Option<String>, thread_id: Option<String>) {
    show_notice(&app, &title, body.as_deref(), thread_id.as_deref());
}

fn notification_preferences() -> Result<(bool, bool), String> {
    let conn = db()?.lock().unwrap();
    Ok((
        kv_read(&conn, TASK_NOTIFICATIONS_KEY)?.as_deref() != Some("false"),
        kv_read(&conn, TASK_NOTIFICATION_SOUND_KEY)?.as_deref() != Some("false"),
    ))
}

#[tauri::command]
pub fn task_list(scope: String) -> Result<Vec<Task>, String> {
    list(&scope)
}

#[tauri::command]
pub fn task_list_all() -> Result<Vec<ScopeTasks>, String> {
    list_all()
}

#[derive(Serialize)]
pub struct TaskFooter {
    active: i64,
    total: i64,
    running: bool,
    tasks: Vec<Task>,
}

#[tauri::command]
pub fn task_footer(scope: String) -> Result<TaskFooter, String> {
    let c = db()?.lock().unwrap();
    let (active, total, running) = c
        .query_row(
            "SELECT COUNT(CASE WHEN status NOT IN ('done', 'failed', 'cancelled') THEN 1 END),
                    COUNT(*), COALESCE(MAX(status = 'running'), 0) FROM tasks",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|error| error.to_string())?;
    let tasks = if scope.is_empty() { Vec::new() } else { list_in(&c, &scope)? };
    Ok(TaskFooter { active, total, running, tasks })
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
    changed(&app, &scope, (status == "done").then(|| title.trim().to_owned()));
    Ok(id)
}

#[tauri::command]
pub fn task_sync_plan(
    app: AppHandle,
    scope: String,
    id: i64,
    steps: Vec<PlanStep>,
) -> Result<(), String> {
    let (changed_plan, completed) = sync_plan(&scope, id, &steps)?;
    if changed_plan {
        changed(&app, &scope, completed);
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
    let (updated, completed) = finish(&scope, id, &status, note.as_deref())?;
    if updated {
        changed(&app, &scope, completed);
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
    let completed = update(
        &scope,
        id,
        title.as_deref(),
        status.as_deref(),
        note.as_deref(),
    )?;
    changed(&app, &scope, completed);
    Ok(())
}

#[tauri::command]
pub fn task_delete(app: AppHandle, scope: String, id: Option<i64>) -> Result<(), String> {
    delete(&scope, id)?;
    changed(&app, &scope, None);
    Ok(())
}

// --- MCP `vanta-tasks` ---------------------------------------------------------------------

pub const INSTRUCTIONS: &str = "Task manager Vanta untuk thread ini. Vanta membuat task induk untuk setiap permintaan user dan menyinkronkan rencana ACP sebagai subtugas. Jika tidak memakai rencana ACP, buat subtugas dengan task_add dan parentId dari prompt, lalu ubah status lewat task_update. Sesuaikan subtugas saat pekerjaan berubah.";

pub fn tools() -> Value {
    let obj = |props: Value, required: &[&str]| json!({ "type": "object", "properties": props, "required": required });
    let status = json!({ "type": "string", "enum": STATUSES });
    json!([
        { "name": "task_list", "description": "Semua task di thread ini (id, title, status, note).", "inputSchema": obj(json!({}), &[]) },
        { "name": "task_add", "description": "Tambah subtugas dengan parentId dari prompt bila tanpa rencana ACP. Rencana ACP otomatis disinkronkan. Status awal queued.",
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
                    task_add(
                        app.clone(),
                        scope.to_owned(),
                        s("title").unwrap_or("").to_owned(),
                        s("status").unwrap_or("queued").to_owned(),
                        parent,
                    )
                })
                .map(|id| json!({ "id": id }))
        }
        "task_update" => id
            .ok_or("id wajib".to_string())
            .and_then(|id| {
                task_update(
                    app.clone(), scope.to_owned(), id,
                    s("title").map(str::to_owned), s("status").map(str::to_owned),
                    s("note").map(str::to_owned),
                )
            })
            .map(|_| json!("ok")),
        "task_delete" => id
            .ok_or("id wajib".to_string())
            .and_then(|id| task_delete(app.clone(), scope.to_owned(), Some(id)))
            .map(|_| json!("ok")),
        _ => Err(format!("tool tidak dikenal: {name}")),
    };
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
        assert_eq!(
            super::update(scope, id, None, Some("done"), Some("selesai")).unwrap(),
            Some("Tulis test".into())
        );
        assert_eq!(finish(scope, id, "done", None).unwrap(), (true, None));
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
    fn completion_is_reported_only_for_a_new_done_status() {
        let scope = "/tmp/vanta-test-task-completion";
        let id = add(scope, "Judul awal", "running", None).unwrap();
        assert_eq!(update(scope, id, None, None, Some("progres")).unwrap(), None);
        assert_eq!(
            update(scope, id, Some(" Judul akhir "), Some("done"), None).unwrap(),
            Some("Judul akhir".into())
        );
        assert_eq!(update(scope, id, None, Some("done"), None).unwrap(), None);

        let next = add(scope, "Tugas berikutnya", "queued", None).unwrap();
        assert_eq!(
            finish(scope, next, "done", None).unwrap(),
            (true, Some("Tugas berikutnya".into()))
        );
        assert_eq!(finish(scope, next, "done", None).unwrap(), (true, None));
        let failed = add(scope, "Percobaan", "running", None).unwrap();
        assert_eq!(finish(scope, failed, "failed", None).unwrap(), (true, None));
        assert_eq!(finish(scope, failed, "cancelled", None).unwrap(), (true, None));
    }

    #[test]
    fn list_all_groups_tasks_per_scope() {
        let folder = "/tmp/vanta-test-task-list-all";
        let thread = "/tmp/vanta-test-task-list-all#thread-2";
        let parent = add(folder, "Induk folder", "running", None).unwrap();
        let child = add(folder, "Subtugas", "queued", Some(parent)).unwrap();
        let other = add(thread, "Induk thread", "queued", None).unwrap();

        let groups = list_all().unwrap();
        let ids = |scope: &str| {
            groups
                .iter()
                .find(|group| group.scope == scope)
                .map(|group| group.tasks.iter().map(|task| task.id).collect::<Vec<_>>())
        };
        assert_eq!(ids(folder), Some(vec![parent, child]));
        assert_eq!(ids(thread), Some(vec![other]));

        delete(folder, Some(parent)).unwrap();
        delete(thread, Some(other)).unwrap();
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
        assert_eq!(sync_plan(scope, parent, &first).unwrap(), (true, vec![]));
        assert_eq!(sync_plan(scope, parent, &first).unwrap(), (false, vec![]));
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
        assert_eq!(sync_plan(scope, parent, &revised).unwrap(), (true, vec!["Implementasi".into()]));
        assert_eq!(sync_plan(scope, parent, &revised).unwrap(), (false, vec![]));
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

        assert_eq!(finish(scope, parent, "cancelled", None).unwrap(), (true, None));
        assert_eq!(sync_plan(scope, parent, &first).unwrap(), (false, vec![]));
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

    #[test]
    fn extracts_thread_id_from_task_scope() {
        assert_eq!(thread_id_from_scope("/home/user/repo#thread-123"), Some("thread-123"));
        assert_eq!(thread_id_from_scope("/home/user/c#proj#thread-456"), Some("thread-456"));
        assert_eq!(thread_id_from_scope("/home/user/repo"), None);
        assert_eq!(thread_id_from_scope("/home/user/repo#"), None);
        assert_eq!(thread_id_from_scope("/home/user/repo#   "), None);
    }

    #[test]
    fn extracts_thread_id_from_notification_action() {
        let tap: ActionPerformed = serde_json::from_value(json!({
            "actionId": "tap",
            "notification": {
                "id": 1,
                "title": "Task completed",
                "extra": { "threadId": "thread-abc" }
            }
        }))
        .unwrap();
        assert_eq!(notification_thread_id(&tap).as_deref(), Some("thread-abc"));

        let dismiss: ActionPerformed = serde_json::from_value(json!({
            "actionId": "dismiss",
            "notification": {
                "id": 1,
                "extra": { "threadId": "thread-abc" }
            }
        }))
        .unwrap();
        assert_eq!(notification_thread_id(&dismiss), None);

        let no_thread: ActionPerformed = serde_json::from_value(json!({
            "actionId": "tap",
            "notification": { "id": 2, "title": "VPN connected" }
        }))
        .unwrap();
        assert_eq!(notification_thread_id(&no_thread), None);
    }
}
