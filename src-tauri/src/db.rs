// Penyimpanan key-value di SQLite (vanta.db) untuk data besar UI seperti riwayat chat agent,
// supaya tidak terbentur batas localStorage.
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

fn db() -> Result<&'static Mutex<Connection>, String> {
    static DB: OnceLock<Mutex<Connection>> = OnceLock::new();
    if let Some(c) = DB.get() {
        return Ok(c);
    }
    // Satu thread saja yang membuka; yang lain menunggu lalu memakai koneksi yang sama.
    static INIT: Mutex<()> = Mutex::new(());
    let _guard = INIT.lock().unwrap();
    if let Some(c) = DB.get() {
        return Ok(c);
    }
    // Test memakai folder sementara tanpa mengubah env (set_var saat test paralel tidak aman).
    #[cfg(test)]
    let dir = std::env::temp_dir().join(format!("vanta-db-test-{}", std::process::id()));
    #[cfg(not(test))]
    let dir = crate::profile::config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("vanta.db");
    let conn = Connection::open(&path).map_err(|e| e.to_string())?;
    // Proses lain (askpass SSH) atau pembukaan bersamaan menunggu, bukan gagal "database is locked".
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
    // Berisi config koneksi: hanya pemilik yang boleh membaca.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS profiles (
           id TEXT PRIMARY KEY, pos INTEGER NOT NULL, kind TEXT NOT NULL, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS secrets (id TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())?;
    Ok(DB.get_or_init(|| Mutex::new(conn)))
}

/// Semua isi yang key-nya diawali `prefix`.
#[tauri::command]
pub fn kv_load(prefix: String) -> Result<HashMap<String, String>, String> {
    let c = db()?.lock().unwrap();
    let mut st = c
        .prepare("SELECT key, value FROM kv WHERE substr(key, 1, length(?1)) = ?1")
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([&prefix], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// `value` null berarti hapus.
#[tauri::command]
pub fn kv_set(key: String, value: Option<String>) -> Result<(), String> {
    let c = db()?.lock().unwrap();
    match value {
        Some(v) => c.execute(
            "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, v],
        ),
        None => c.execute("DELETE FROM kv WHERE key = ?1", [key]),
    }
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Koneksi VPN/SSH tersimpan (JSON profil, tanpa rahasia), urut sesuai daftar.
pub fn profiles_load() -> Result<Vec<String>, String> {
    let c = db()?.lock().unwrap();
    let mut st = c.prepare("SELECT data FROM profiles ORDER BY pos").map_err(|e| e.to_string())?;
    let rows = st.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// Ganti seluruh isi tabel profil; `rows` = (id, kind, json).
pub fn profiles_store(rows: &[(String, String, String)]) -> Result<(), String> {
    let mut c = db()?.lock().unwrap();
    let tx = c.transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM profiles", []).map_err(|e| e.to_string())?;
    for (i, (id, kind, data)) in rows.iter().enumerate() {
        tx.execute("INSERT INTO profiles (id, pos, kind, data) VALUES (?1, ?2, ?3, ?4)", params![id, i as i64, kind, data])
            .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Rahasia koneksi (password, passphrase, private key, auth key) per id.
pub fn secret_get(id: &str) -> Option<String> {
    let c = db().ok()?.lock().unwrap();
    c.query_row("SELECT value FROM secrets WHERE id = ?1", [id], |r| r.get(0)).ok()
}

pub fn secret_set(id: &str, value: &str) -> Result<(), String> {
    let c = db()?.lock().unwrap();
    c.execute("INSERT INTO secrets (id, value) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET value = ?2", params![id, value])
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub fn secret_delete(id: &str) {
    if let Ok(c) = db() {
        let _ = c.lock().unwrap().execute("DELETE FROM secrets WHERE id = ?1", [id]);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn simpan_muat_hapus() {
        super::kv_set("vanta-agent-x".into(), Some("[1]".into())).unwrap();
        super::kv_set("lain".into(), Some("2".into())).unwrap();
        let m = super::kv_load("vanta-agent-".into()).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m["vanta-agent-x"], "[1]");
        super::kv_set("vanta-agent-x".into(), None).unwrap();
        assert!(super::kv_load("vanta-agent-".into()).unwrap().is_empty());
    }

    #[test]
    fn rahasia() {
        super::secret_set("t1", "a").unwrap();
        super::secret_set("t1", "b").unwrap();
        assert_eq!(super::secret_get("t1").as_deref(), Some("b"));
        super::secret_delete("t1");
        assert_eq!(super::secret_get("t1"), None);
    }
}
