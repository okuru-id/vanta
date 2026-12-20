// Penyimpanan di SQLite (vanta.db): pengaturan UI (kv), profil koneksi, dan rahasia.
//
// Master password (opsional): isi tabel dienkripsi XChaCha20-Poly1305 dengan kunci data acak
// (DEK). DEK disimpan terbungkus kunci dari master password (Argon2id) di tabel `meta`, jadi
// mengganti password tidak perlu mengenkripsi ulang data. DEK hanya ada di memori selama
// Vanta terbuka kuncinya.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use zeroize::Zeroizing;

use crate::i18n::tr;

type Key = Zeroizing<[u8; 32]>;

/// Kunci data selama terbuka; None = terkunci (atau master password tidak dipakai).
static KEY: Mutex<Option<Key>> = Mutex::new(None);
/// Master password dipakai (ada baris `master` di tabel meta).
static ENABLED: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
pub(crate) static TEST_DB_SERIAL: Mutex<()> = Mutex::new(());

const ENC: &str = "enc1:";
const BACKGROUND_KEY: &str = "vanta-background";
pub(crate) const TASK_NOTIFICATIONS_KEY: &str = "vanta-task-notifications";
pub(crate) const TASK_NOTIFICATION_SOUND_KEY: &str = "vanta-task-notification-sound";
/// Pengaturan tampilan dan notifikasi yang tetap berlaku saat basis data terkunci.
const PLAIN_KV: &[&str] = &[
    "vanta-lang", "vanta-theme", "vanta-accent", BACKGROUND_KEY, "vanta-font", "vanta-font-size",
    "vanta-window-radius", "vanta-window-border",
    TASK_NOTIFICATIONS_KEY, TASK_NOTIFICATION_SOUND_KEY,
];
const MIN_PASSWORD: usize = 8;

pub(crate) fn db_path() -> std::path::PathBuf {
    // Test memakai folder sementara tanpa mengubah env (set_var saat test paralel tidak aman).
    #[cfg(test)]
    let dir = std::env::temp_dir().join(format!("vanta-db-test-{}", std::process::id()));
    #[cfg(not(test))]
    let dir = crate::profile::config_dir();
    dir.join("vanta.db")
}

pub(crate) fn db() -> Result<&'static Mutex<Connection>, String> {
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
    let path = db_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut conn = Connection::open(&path).map_err(|e| e.to_string())?;
    // Proses lain (askpass SSH) atau pembukaan bersamaan menunggu, bukan gagal "database is locked".
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
    // Berisi config koneksi: hanya pemilik yang boleh membaca.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    // secure_delete: isi yang dihapus atau ditimpa diisi nol, tidak tertinggal di file.
    // cache_size=-1024 & temp_store=FILE membatasi jejak RAM SQLite di proses desktop (~1 MiB).
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA secure_delete=ON;
         PRAGMA cache_size=-1024;
         PRAGMA temp_store=FILE;
         CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS profiles (
           id TEXT PRIMARY KEY, pos INTEGER NOT NULL, kind TEXT NOT NULL, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS secrets (id TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS tasks (
           id INTEGER PRIMARY KEY AUTOINCREMENT, scope TEXT NOT NULL, title TEXT NOT NULL,
           status TEXT NOT NULL, note TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, updated INTEGER NOT NULL);
         CREATE INDEX IF NOT EXISTS tasks_scope ON tasks (scope);",
    )
    .map_err(|e| e.to_string())?;
    conn.execute_batch(crate::activity_log::SCHEMA).map_err(|e| e.to_string())?;
    migrate_task_children(&mut conn).map_err(|e| e.to_string())?;
    ENABLED.store(read_master(&conn)?.is_some(), Ordering::SeqCst);
    Ok(DB.get_or_init(|| Mutex::new(conn)))
}

fn migrate_task_children(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for column in ["parent_id", "plan_order"] {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('tasks') WHERE name = ?1)",
            [column],
            |row| row.get(0),
        )?;
        if !exists {
            tx.execute_batch(&format!("ALTER TABLE tasks ADD COLUMN {column} INTEGER;"))?;
        }
    }
    tx.execute_batch("CREATE INDEX IF NOT EXISTS tasks_parent ON tasks (scope, parent_id);")?;
    tx.commit()
}

// ---------------------------------------------------------------- enkripsi

fn locked() -> String {
    tr("Vanta terkunci: buka dulu dengan master password", "Vanta is locked: unlock it with the master password first").into()
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).expect("OS random number generator unavailable");
    b
}

/// Token acak (hex) untuk keperluan lain, mis. askpass.
pub fn random_token() -> String {
    random::<32>().iter().map(|b| format!("{b:02x}")).collect()
}

fn seal_with(key: &[u8; 32], aad: &str, plain: &[u8]) -> String {
    let nonce = random::<24>();
    let ct = XChaCha20Poly1305::new(key.into())
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: aad.as_bytes() })
        .expect("encryption failed");
    let mut out = nonce.to_vec();
    out.extend(ct);
    format!("{ENC}{}", B64.encode(out))
}

fn open_with(key: &[u8; 32], aad: &str, stored: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let bad = || tr("Data terenkripsi rusak atau kuncinya salah", "Encrypted data is damaged or the key is wrong").to_string();
    let raw = B64.decode(stored.strip_prefix(ENC).ok_or_else(bad)?).map_err(|_| bad())?;
    if raw.len() < 24 {
        return Err(bad());
    }
    let (nonce, ct) = raw.split_at(24);
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg: ct, aad: aad.as_bytes() })
        .map(Zeroizing::new)
        .map_err(|_| bad())
}

/// Associated data: nilai terikat ke tabel dan barisnya, jadi tidak bisa ditukar antarbaris.
fn aad(table: &str, id: &str) -> String {
    format!("{table}\0{id}")
}

fn plain_kv(table: &str, id: &str) -> bool {
    table == "kv" && PLAIN_KV.contains(&id)
}

/// Nilai untuk disimpan: dienkripsi bila master password dipakai.
fn seal(table: &str, id: &str, plain: &str) -> Result<String, String> {
    if !ENABLED.load(Ordering::SeqCst) || plain_kv(table, id) {
        return Ok(plain.into());
    }
    let key = KEY.lock().unwrap();
    let key = key.as_ref().ok_or_else(locked)?;
    Ok(seal_with(key, &aad(table, id), plain.as_bytes()))
}

/// Nilai tersimpan, dibuka bila terenkripsi.
fn open(table: &str, id: &str, stored: String) -> Result<String, String> {
    if !stored.starts_with(ENC) {
        return Ok(stored);
    }
    let key = KEY.lock().unwrap();
    let key = key.as_ref().ok_or_else(locked)?;
    let plain = open_with(key, &aad(table, id), &stored)?;
    String::from_utf8(plain.to_vec()).map_err(|e| e.to_string())
}

/// Pengaturan master password di tabel meta. `dek` = kunci data, terbungkus kunci dari password.
#[derive(Serialize, Deserialize)]
struct Master {
    v: u32,
    /// Parameter Argon2id: memori (KiB), iterasi, paralelisme.
    m: u32,
    t: u32,
    p: u32,
    salt: String,
    dek: String,
}

const DEK_AAD: &str = "vanta-master-dek";

fn read_master(c: &Connection) -> Result<Option<Master>, String> {
    let text: Option<String> =
        c.query_row("SELECT value FROM meta WHERE key = 'master'", [], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    text.map(|t| serde_json::from_str(&t).map_err(|e| e.to_string())).transpose()
}

fn derive(password: &str, m: u32, t: u32, p: u32, salt: &[u8]) -> Result<Key, String> {
    let params = argon2::Params::new(m, t, p, Some(32)).map_err(|e| e.to_string())?;
    let argon = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon.hash_password_into(password.as_bytes(), salt, key.as_mut()).map_err(|e| e.to_string())?;
    Ok(key)
}

/// Bungkus `dek` dengan password baru (salt baru).
fn wrap(password: &str, dek: &[u8; 32]) -> Result<Master, String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(trf!("Master password minimal {MIN_PASSWORD} karakter", "The master password needs at least {MIN_PASSWORD} characters"));
    }
    // OWASP: Argon2id 19 MiB / 2 iterasi adalah batas bawah; ini lebih berat tapi tetap < 1 detik.
    let (m, t, p) = if cfg!(test) { (8, 1, 1) } else { (64 * 1024, 3, 1) };
    let salt = random::<16>();
    let kek = derive(password, m, t, p, &salt)?;
    Ok(Master { v: 1, m, t, p, salt: B64.encode(salt), dek: seal_with(&kek, DEK_AAD, dek) })
}

/// Buka kunci data dengan password; Err bila salah.
fn unwrap_dek(master: &Master, password: &str) -> Result<Key, String> {
    let salt = B64.decode(&master.salt).map_err(|e| e.to_string())?;
    let kek = derive(password, master.m, master.t, master.p, &salt)?;
    let dek = open_with(&kek, DEK_AAD, &master.dek).map_err(|_| tr("Master password salah", "Wrong master password").to_string())?;
    let mut key = Zeroizing::new([0u8; 32]);
    if dek.len() != 32 {
        return Err(tr("Kunci data rusak", "The data key is damaged").into());
    }
    key.copy_from_slice(&dek);
    Ok(key)
}

const TABLES: [(&str, &str, &str); 3] = [("secrets", "id", "value"), ("profiles", "id", "data"), ("kv", "key", "value")];

/// Ubah semua isi tabel dengan `f(table, id, value)`, dalam satu transaksi.
fn rewrite_all(c: &mut Connection, f: impl Fn(&str, &str, String) -> Result<String, String>) -> Result<(), String> {
    let tx = c.transaction().map_err(|e| e.to_string())?;
    for (table, id_col, val_col) in TABLES {
        let rows: Vec<(String, String)> = {
            let mut st = tx.prepare(&format!("SELECT {id_col}, {val_col} FROM {table}")).map_err(|e| e.to_string())?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(|e| e.to_string())?;
            rows.collect::<Result<_, _>>().map_err(|e| e.to_string())?
        };
        for (id, value) in rows {
            let new = f(table, &id, value)?;
            tx.execute(&format!("UPDATE {table} SET {val_col} = ?1 WHERE {id_col} = ?2"), params![new, id])
                .map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Buang isi lama (plaintext atau terenkripsi) dari file dan WAL.
fn compact(c: &Connection) {
    let _ = c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
}

/// Salinan data lama yang belum terenkripsi, ditinggalkan migrasi sebelumnya.
fn remove_legacy_files() {
    #[cfg(not(test))]
    {
        let dir = crate::profile::config_dir();
        for name in ["profiles.json.migrated", "profiles.v1.json", "tailscale.v1.json"] {
            let _ = std::fs::remove_file(dir.join(name));
        }
    }
}

#[derive(Serialize)]
pub struct MasterStatus {
    enabled: bool,
    pub(crate) unlocked: bool,
}

#[cfg(test)]
fn is_locked() -> bool {
    let _ = db();
    ENABLED.load(Ordering::SeqCst) && KEY.lock().unwrap().is_none()
}

#[tauri::command]
pub fn master_status() -> Result<MasterStatus, String> {
    db()?;
    let enabled = ENABLED.load(Ordering::SeqCst);
    Ok(MasterStatus { enabled, unlocked: !enabled || KEY.lock().unwrap().is_some() })
}

pub(crate) fn require_unlocked() -> Result<(), String> {
    if master_status()?.unlocked {
        Ok(())
    } else {
        Err(locked())
    }
}

pub(crate) fn unlock_with(password: &str) -> Result<(), String> {
    let c = db()?.lock().unwrap();
    let master = read_master(&c)?.ok_or_else(|| tr("Master password belum diatur", "No master password is set"))?;
    let key = unwrap_dek(&master, password)?;
    // Versi lama mengenkripsi warna latar. Pulihkan nilainya untuk layar kunci berikutnya.
    if let Err(error) = migrate_background(&c, &key) {
        eprintln!("Vanta background migration: {error}");
    }
    *KEY.lock().unwrap() = Some(key);
    Ok(())
}

fn migrate_background(c: &Connection, key: &[u8; 32]) -> Result<(), String> {
    let stored: Option<String> = c.query_row("SELECT value FROM kv WHERE key = ?1", [BACKGROUND_KEY], |row| row.get(0))
        .optional().map_err(|e| e.to_string())?;
    if let Some(value) = stored.filter(|value| value.starts_with(ENC)) {
        let plain = open_with(key, &aad("kv", BACKGROUND_KEY), &value)?;
        let background = std::str::from_utf8(&plain).map_err(|e| e.to_string())?;
        kv_write(c, BACKGROUND_KEY, Some(background))?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn master_unlock(app: tauri::AppHandle, password: String) -> Result<(), String> {
    unlock_with(&password)?;
    crate::tray::sync_profiles(&app);
    Ok(())
}

/// Cek master password tanpa mengubah status kunci. Tanpa master password: selalu lolos.
pub fn master_verify(password: &str) -> Result<(), String> {
    let master = read_master(&db()?.lock().unwrap())?;
    master.map_or(Ok(()), |m| unwrap_dek(&m, password).map(drop))
}

fn lock_db() {
    if ENABLED.load(Ordering::SeqCst) {
        *KEY.lock().unwrap() = None;
    }
}

#[tauri::command]
pub fn master_lock(app: tauri::AppHandle) {
    use tauri::Manager;
    lock_db();
    crate::remote_access::disable(&app.state::<crate::remote_access::RemoteAccess>());
    app.state::<crate::telegram_remote::TelegramRemote>().disable();
    crate::tray::sync_profiles(&app);
}

/// Pasang master password: enkripsi semua isi yang ada.
#[tauri::command(async)]
pub fn master_enable(password: String) -> Result<(), String> {
    let mut c = db()?.lock().unwrap();
    if read_master(&c)?.is_some() {
        return Err(tr("Master password sudah diatur", "A master password is already set").into());
    }
    let dek = Zeroizing::new(random::<32>());
    let master = wrap(&password, &dek)?;
    rewrite_all(&mut c, |table, id, v| Ok(if v.starts_with(ENC) || plain_kv(table, id) { v } else { seal_with(&dek, &aad(table, id), v.as_bytes()) }))?;
    c.execute("INSERT INTO meta (key, value) VALUES ('master', ?1)", [serde_json::to_string(&master).unwrap()])
        .map_err(|e| e.to_string())?;
    *KEY.lock().unwrap() = Some(dek);
    ENABLED.store(true, Ordering::SeqCst);
    compact(&c);
    remove_legacy_files();
    Ok(())
}

#[tauri::command(async)]
pub fn master_change(old: String, new: String) -> Result<(), String> {
    let c = db()?.lock().unwrap();
    let master = read_master(&c)?.ok_or_else(|| tr("Master password belum diatur", "No master password is set"))?;
    let dek = unwrap_dek(&master, &old)?;
    let master = wrap(&new, &dek)?;
    c.execute("UPDATE meta SET value = ?1 WHERE key = 'master'", [serde_json::to_string(&master).unwrap()])
        .map_err(|e| e.to_string())?;
    compact(&c);
    Ok(())
}

/// Lepas master password: simpan lagi semua isi tanpa enkripsi.
#[tauri::command(async)]
pub fn master_disable(password: String) -> Result<(), String> {
    let mut c = db()?.lock().unwrap();
    let master = read_master(&c)?.ok_or_else(|| tr("Master password belum diatur", "No master password is set"))?;
    let dek = unwrap_dek(&master, &password)?;
    rewrite_all(&mut c, |table, id, v| {
        if !v.starts_with(ENC) {
            return Ok(v);
        }
        String::from_utf8(open_with(&dek, &aad(table, id), &v)?.to_vec()).map_err(|e| e.to_string())
    })?;
    c.execute("DELETE FROM meta WHERE key = 'master'", []).map_err(|e| e.to_string())?;
    ENABLED.store(false, Ordering::SeqCst);
    *KEY.lock().unwrap() = None;
    compact(&c);
    Ok(())
}

/// Lupa master password: hapus semua data terenkripsi dan master password-nya.
fn reset_db() -> Result<(), String> {
    let mut c = db()?.lock().unwrap();
    let tx = c.transaction().map_err(|e| e.to_string())?;
    for (table, _, val_col) in TABLES {
        tx.execute(&format!("DELETE FROM {table} WHERE substr({val_col}, 1, {}) = ?1", ENC.len()), [ENC])
            .map_err(|e| e.to_string())?;
    }
    tx.execute("DELETE FROM meta WHERE key = 'master'", []).map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM activity_log", []).map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    ENABLED.store(false, Ordering::SeqCst);
    *KEY.lock().unwrap() = None;
    compact(&c);
    Ok(())
}

#[tauri::command(async)]
pub fn master_reset(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    crate::remote_access::disable(&app.state::<crate::remote_access::RemoteAccess>());
    app.state::<crate::telegram_remote::TelegramRemote>().disable();
    reset_db()?;
    crate::tray::sync_profiles(&app);
    Ok(())
}

// ---------------------------------------------------------------- kv

/// Data yang dibutuhkan untuk startup. Riwayat dan proposal dibaca per thread.
#[tauri::command(async)]
pub fn kv_load_settings() -> Result<HashMap<String, String>, String> {
    let c = db()?.lock().unwrap();
    let locked = is_locked_inner();
    let mut st = c
        .prepare(
            "SELECT key, value FROM kv WHERE key GLOB 'vanta-*'
             AND key NOT GLOB 'vanta-agent-history-*'
             AND key NOT GLOB 'vanta-agent-proposal-*'",
        )
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut settings = HashMap::new();
    for row in rows {
        let (key, value) = row.map_err(|e| e.to_string())?;
        if !locked || !value.starts_with(ENC) {
            let value = open("kv", &key, value)?;
            settings.insert(key, value);
        }
    }
    Ok(settings)
}

#[tauri::command(async)]
pub fn kv_get(key: String) -> Result<Option<String>, String> {
    let c = db()?.lock().unwrap();
    let base = kv_read(&c, &key)?;
    let Some(thread) = key.strip_prefix("vanta-agent-history-") else { return Ok(base) };
    read_chat_history(&c, thread, base)
}

#[tauri::command(async)]
pub fn chat_history_load(thread: String) -> Result<tauri::ipc::Response, String> {
    let history = kv_get(format!("vanta-agent-history-{thread}"))?.unwrap_or_else(|| "[]".into());
    // Avoid wrapping a potentially large JSON array in an escaped IPC JSON string.
    Ok(tauri::ipc::Response::new(history.into_bytes()))
}

// Read just the image flag for large off-screen tools. Unknown fields
// (including rawInput, rawOutput and diff bodies) are skipped by serde.
fn tool_index_image(raw: &str) -> Option<bool> {
    #[derive(Deserialize)]
    struct Entry<'a> {
        role: &'a str,
        #[serde(borrow)]
        tool: Tool<'a>,
    }
    #[derive(Deserialize)]
    struct Tool<'a> {
        #[serde(borrow)]
        content: Option<Vec<Block<'a>>>,
    }
    #[derive(Deserialize)]
    struct Block<'a> {
        r#type: &'a str,
        #[serde(borrow)]
        content: Option<Content<'a>>,
    }
    #[derive(Deserialize)]
    struct Content<'a> {
        r#type: &'a str,
        data: Option<&'a str>,
    }
    let entry: Entry = serde_json::from_str(raw).ok()?;
    (entry.role == "tool").then(|| entry.tool.content.into_iter().flatten().any(|block| {
        block.r#type == "content" && block.content.is_some_and(|c|
            c.r#type == "image" && c.data.is_some_and(|data| !data.is_empty()))
    }))
}

fn pending_tool(image: bool) -> serde_json::Value {
    serde_json::json!({"role":"tool","tool":{"toolCallId":"","hasImage":image,"pendingCard":true}})
}

/// The first request returns a light index for navigation, search and prompt
/// context. Only subsequent pages contain activity cards. Large tool bodies
/// stay in SQLite until an expanded row or an inline image needs them.
fn history_card(raw: &str, index: usize, in_page: bool) -> Result<serde_json::Value, String> {
    use serde_json::{json, Value};
    if !in_page && raw.len() > 4096 {
        if let Some(image) = tool_index_image(raw) {
            return Ok(pending_tool(image));
        }
    }
    let mut entry: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    // Attachments and long thoughts are unnecessary for search,
    // scroll markers or restored prompt context.
    if !in_page && raw.len() > 4096 {
        if entry["role"] == "thought" {
            let text = entry["text"].as_str().unwrap_or_default().trim();
            return Ok(json!({"role":"thought","text":text.chars().take(160).collect::<String>(),"pendingContent":true}));
        }
        if entry["role"] == "user" {
            if let Some(fields) = entry.as_object_mut() {
                fields.remove("picks");
                if let Some(quotes) = fields.get_mut("quotes").and_then(Value::as_array_mut) {
                    for quote in quotes {
                        if let Some(image) = quote.get_mut("image").and_then(Value::as_object_mut) {
                            image.remove("url");
                        }
                    }
                }
                fields.insert("pendingContent".into(), true.into());
            }
        }
    }
    if entry["role"] != "tool" {
        return Ok(entry);
    }
    let tool = entry.get_mut("tool").filter(|v| v.is_object()).ok_or("Invalid tool history")?;
    let image = tool["content"].as_array().is_some_and(|blocks| blocks.iter().any(|b|
        b["type"] == "content" && b["content"]["type"] == "image"
            && b["content"]["data"].as_str().is_some_and(|s| !s.is_empty())
    ));
    if !in_page {
        return Ok(pending_tool(image));
    }
    if raw.len() <= 4096 {
        return Ok(entry);
    }
    let mut card = json!({"detailIndex":index, "hasImage":image});
    for field in ["toolCallId", "kind", "name", "status", "locations"] {
        if !tool[field].is_null() {
            card[field] = tool[field].take();
        }
    }
    if let Some(title) = tool["title"].as_str() {
        card["title"] = title.chars().take(512).collect::<String>().into();
    }
    let input = &tool["rawInput"];
    let command = input.get("command").filter(|v| !v.is_null()).or_else(|| input.get("cmd"));
    if let Some(cmd) = command {
        let line = match cmd.as_array() {
            Some(parts) => parts.iter().take(12).filter_map(Value::as_str)
                .map(|s| s.chars().take(512).collect::<String>()).collect::<Vec<_>>().join(" "),
            None => cmd.as_str().unwrap_or_default().chars().take(512).collect(),
        };
        card["rawInput"] = json!({"command":line});
    }
    for key in ["exitCode", "exit_code"] {
        if tool["rawOutput"][key].is_number() {
            card["rawOutput"] = json!({"exitCode":tool["rawOutput"][key]});
            break;
        }
    }
    if let Some(blocks) = tool["content"].as_array() {
        let paths: Vec<_> = blocks.iter().filter(|b| b["type"] == "diff")
            .filter_map(|b| b["path"].as_str()).collect();
        if !paths.is_empty() {
            card["diffPaths"] = json!(paths);
        }
    }
    Ok(json!({"role":"tool","tool":card}))
}

// Match the chat preview before serialization so WebKit never has to decode
// the full backlog. Explicit page reads still return the original answer.
fn preview_old_answer(entry: &mut serde_json::Value) {
    if entry["role"] != "agent" {
        return;
    }
    let Some(text) = entry["text"].as_str() else { return };
    // JS String.length counts UTF-16 code units. Keep whole Unicode characters.
    if text.len() > 4096 && text.encode_utf16().nth(4096).is_some() {
        entry["text"] = text.trim().chars().take(160).collect::<String>().into();
        entry["pendingContent"] = true.into();
    }
}

fn history_page(c: &Connection, thread: &str, before: Option<usize>, visible_from: Option<usize>) -> Result<Vec<u8>, String> {
    let (prefix, end) = chat_history_range(thread);
    let from = before.map_or(0, |stop| stop.saturating_sub(128).max(visible_from.unwrap_or(0).min(stop)));
    let lower = format!("{prefix}{from:020}");
    let upper = before.map(|stop| format!("{prefix}{stop:020}")).unwrap_or(end);
    // Recent pages often consist entirely of per-entry updates. In that
    // case don't decrypt and parse a multi-megabyte legacy row on each turn.
    let mut st = c.prepare("SELECT key FROM kv WHERE key >= ?1 AND key < ?2 ORDER BY key")
        .map_err(|e| e.to_string())?;
    let mut changed = Vec::new();
    for row in st.query_map(params![lower, upper], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())? {
        let key = row.map_err(|e| e.to_string())?;
        let index = key[prefix.len()..].parse::<usize>().map_err(|_| "Invalid chat history index")?;
        changed.push(index);
    }
    let base = if before == Some(from + changed.len()) {
        None
    } else {
        kv_read(c, &format!("vanta-agent-history-{thread}"))?
    };
    let legacy: Vec<&RawValue> = serde_json::from_str(base.as_deref().unwrap_or("[]")).map_err(|e| e.to_string())?;
    let latest = changed.last().copied().map_or(0, |i| i.saturating_add(1));
    let stop = before.unwrap_or_else(|| legacy.len().max(latest));
    if stop - from > legacy.len().saturating_sub(from) + changed.len() {
        return Err("Missing chat history entry".into());
    }
    let mut output = format!(r#"{{"start":{from},"entries":["#).into_bytes();
    let mut st = c.prepare("SELECT key, value FROM kv WHERE key >= ?1 AND key < ?2 ORDER BY key")
        .map_err(|e| e.to_string())?;
    let mut rows = st.query(params![lower, upper]).map_err(|e| e.to_string())?;
    let mut changes = changed.into_iter().peekable();
    for i in from..stop {
        let owned;
        let raw = if changes.next_if_eq(&i).is_some() {
            let row = rows.next().map_err(|e| e.to_string())?.ok_or("Missing chat history entry")?;
            let key: String = row.get(0).map_err(|e| e.to_string())?;
            owned = open("kv", &key, row.get(1).map_err(|e| e.to_string())?)?;
            owned.as_str()
        } else {
            legacy.get(i).ok_or("Missing chat history entry")?.get()
        };
        if i > from { output.push(b','); }
        let in_page = before.is_some();
        let mut card = history_card(raw, i, in_page)?;
        if !in_page && stop - i > 128 {
            preview_old_answer(&mut card);
        }
        serde_json::to_writer(&mut output, &card).map_err(|e| e.to_string())?;
    }
    output.extend_from_slice(b"]}");
    Ok(output)
}

#[tauri::command(async)]
pub fn chat_history_page(thread: String, before: Option<usize>, visible_from: Option<usize>) -> Result<tauri::ipc::Response, String> {
    let c = db()?.lock().unwrap();
    history_page(&c, &thread, before, visible_from).map(tauri::ipc::Response::new)
}

fn history_detail(c: &Connection, thread: &str, index: usize) -> Result<Vec<u8>, String> {
    let (prefix, _) = chat_history_range(thread);
    if let Some(entry) = kv_read(c, &format!("{prefix}{index:020}"))? {
        return Ok(entry.into_bytes());
    }
    let base = kv_read(c, &format!("vanta-agent-history-{thread}"))?.ok_or("Missing chat history")?;
    let entries: Vec<&RawValue> = serde_json::from_str(&base).map_err(|e| e.to_string())?;
    Ok(entries.get(index).ok_or("Missing chat history entry")?.get().as_bytes().to_vec())
}

#[tauri::command(async)]
pub fn chat_history_detail(thread: String, index: usize) -> Result<tauri::ipc::Response, String> {
    let c = db()?.lock().unwrap();
    history_detail(&c, &thread, index).map(tauri::ipc::Response::new)
}

pub(crate) fn chat_history_range(thread: &str) -> (String, String) {
    // '/' and '0' are adjacent in SQLite's binary collation.
    (format!("agent-history/{thread}/"), format!("agent-history/{thread}0"))
}

/// Bounded plain-text projection for phone access; never return attachment or tool records.
#[tauri::command(async)]
pub fn remote_chat_tail(thread: String) -> Result<Vec<serde_json::Value>, String> {
    require_unlocked()?;
    if thread.is_empty() || thread.len() > 80 || !thread.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
        return Err("Invalid thread ID".into());
    }
    let c = db()?.lock().unwrap();
    let (start, end) = chat_history_range(&thread);
    let mut statement = c.prepare("SELECT key, value FROM kv WHERE key >= ?1 AND key < ?2 ORDER BY key DESC LIMIT 250")
        .map_err(|e| e.to_string())?;
    let rows = statement.query_map(params![start, end], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut patches = std::collections::BTreeMap::new();
    for row in rows {
        let (key, value) = row.map_err(|e| e.to_string())?;
        let index = key[start.len()..].parse::<usize>().map_err(|_| "Invalid history index")?;
        patches.insert(index, open("kv", &key, value)?);
    }
    // If we already have 250 recent indexed records no legacy data is read.
    let base = if patches.len() < 250 { kv_read(&c, &format!("vanta-agent-history-{thread}"))? } else { None };
    let base: Vec<&RawValue> = serde_json::from_str(base.as_deref().unwrap_or("[]")).map_err(|e| e.to_string())?;
    let mut records = std::collections::BTreeMap::new();
    for index in base.len().saturating_sub(250)..base.len() { records.insert(index, base[index].get()); }
    for (index, value) in &patches { records.insert(*index, value); }

    #[derive(serde::Deserialize)]
    struct Text<'a> { role: &'a str, text: Option<std::borrow::Cow<'a, str>> }
    let mut messages = Vec::new();
    for record in records.values().rev().take(250) {
        let Ok(Text { role, text: Some(text) }) = serde_json::from_str(record) else { continue; };
        if !matches!(role, "user" | "agent") { continue; }
        let mut bounded: String = text.chars().take(1800).collect();
        if text.len() > bounded.len() { bounded.push_str("\n[…]"); }
        messages.push(serde_json::json!({ "role": role, "text": bounded }));
        if messages.len() == 25 { break; }
    }
    messages.reverse();
    Ok(messages)
}

fn read_chat_history(c: &Connection, thread: &str, base: Option<String>) -> Result<Option<String>, String> {
    let (start, end) = chat_history_range(thread);
    let mut st = c.prepare("SELECT key, value FROM kv WHERE key >= ?1 AND key < ?2 ORDER BY key")
        .map_err(|e| e.to_string())?;
    let rows = st.query_map(params![start, end], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?;
    let mut changes = Vec::new();
    for row in rows {
        let (key, value) = row.map_err(|e| e.to_string())?;
        let index: usize = key[start.len()..].parse().map_err(|_| "Invalid chat history index")?;
        changes.push((index, open("kv", &key, value)?));
    }
    if changes.is_empty() {
        return Ok(base);
    }

    // Legacy history stays in its original row. Borrow the JSON entries rather than parsing
    // nested tool output just to combine the original entries and subsequent edits.
    let mut entries: Vec<&RawValue> = serde_json::from_str(base.as_deref().unwrap_or("[]"))
        .map_err(|e| e.to_string())?;
    for (index, value) in &changes {
        let entry = serde_json::from_str(value).map_err(|e| e.to_string())?;
        if *index == entries.len() {
            entries.push(entry);
        } else {
            *entries.get_mut(*index).ok_or("Missing chat history entry")? = entry;
        }
    }
    serde_json::to_string(&entries).map(Some).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn chat_history_save(thread: String, updates: Vec<(usize, String)>) -> Result<(), String> {
    let (prefix, _) = chat_history_range(&thread);
    let mut c = db()?.lock().unwrap();
    let tx = c.transaction().map_err(|e| e.to_string())?;
    for (index, value) in updates {
        kv_write(&tx, &format!("{prefix}{index:020}"), Some(&value))?;
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Seperti `is_locked`, untuk dipanggil saat koneksi sudah dipegang.
pub(crate) fn is_locked_inner() -> bool {
    ENABLED.load(Ordering::SeqCst) && KEY.lock().unwrap().is_none()
}

/// `value` null berarti hapus.
#[tauri::command]
pub fn kv_set(key: String, value: Option<String>) -> Result<(), String> {
    let c = db()?.lock().unwrap();
    if let Some(thread) = key.strip_prefix("vanta-agent-history-") {
        let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
        let (start, end) = chat_history_range(thread);
        tx.execute("DELETE FROM kv WHERE key >= ?1 AND key < ?2", params![start, end])
            .map_err(|e| e.to_string())?;
        if value.is_none() {
            tx.execute("DELETE FROM kv WHERE instr(key, ?1) = 1", [format!("acp-events/{thread}/")])
                .map_err(|e| e.to_string())?;
        }
        kv_write(&tx, &key, value.as_deref())?;
        return tx.commit().map_err(|e| e.to_string());
    }
    kv_write(&c, &key, value.as_deref())
}

pub(crate) fn kv_read(conn: &Connection, key: &str) -> Result<Option<String>, String> {
    let stored = conn.query_row("SELECT value FROM kv WHERE key = ?1", [key], |row| row.get(0))
        .optional().map_err(|e| e.to_string())?;
    stored.map(|value| open("kv", key, value)).transpose()
}

pub(crate) fn kv_write(conn: &Connection, key: &str, value: Option<&str>) -> Result<(), String> {
    match value {
        Some(v) => {
            let v = seal("kv", key, v)?;
            conn.execute(
                "INSERT INTO kv (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
                params![key, v],
            )
        }
        None => conn.execute("DELETE FROM kv WHERE key = ?1", [key]),
    }
    .map(|_| ())
    .map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- profil dan rahasia

/// Koneksi VPN/SSH tersimpan (JSON profil, tanpa rahasia), urut sesuai daftar.
pub fn profiles_load() -> Result<Vec<String>, String> {
    let c = db()?.lock().unwrap();
    let mut st = c.prepare("SELECT id, data FROM profiles ORDER BY pos").map_err(|e| e.to_string())?;
    let rows: Vec<(String, String)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    rows.into_iter().map(|(id, data)| open("profiles", &id, data)).collect()
}

#[derive(Clone, Copy)]
pub(crate) enum SecretChange<'a> {
    Keep,
    Set(&'a str, &'a str),
    Delete(&'a str),
}

/// Simpan profil dan perubahan rahasia bersama agar tujuan baru tidak memakai rahasia lama.
pub(crate) fn profiles_store(rows: &[(String, String, String)], secret: SecretChange<'_>) -> Result<(), String> {
    let mut c = db()?.lock().unwrap();
    // Saat terkunci, tabel tidak boleh terhapus (mis. daftar kosong karena gagal dimuat).
    if is_locked_inner() {
        return Err(locked());
    }
    let sealed = rows
        .iter()
        .map(|(id, kind, data)| Ok((id, if ENABLED.load(Ordering::SeqCst) { "" } else { kind.as_str() }, seal("profiles", id, data)?)))
        .collect::<Result<Vec<_>, String>>()?;
    let tx = c.transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM profiles", []).map_err(|e| e.to_string())?;
    for (i, (id, kind, data)) in sealed.iter().enumerate() {
        tx.execute("INSERT INTO profiles (id, pos, kind, data) VALUES (?1, ?2, ?3, ?4)", params![id, i as i64, kind, data])
            .map_err(|e| e.to_string())?;
    }
    match secret {
        SecretChange::Keep => {}
        SecretChange::Set(id, value) => write_secret(&tx, id, value)?,
        SecretChange::Delete(id) => {
            tx.execute("DELETE FROM secrets WHERE id = ?1", [id]).map_err(|e| e.to_string())?;
        }
    }
    tx.commit().map_err(|e| e.to_string())
}

/// Rahasia koneksi (password, passphrase, private key, auth key) per id.
pub fn secret_get(id: &str) -> Option<String> {
    let c = db().ok()?.lock().unwrap();
    let v: String = c.query_row("SELECT value FROM secrets WHERE id = ?1", [id], |r| r.get(0)).ok()?;
    open("secrets", id, v).ok()
}

pub fn secret_set(id: &str, value: &str) -> Result<(), String> {
    let c = db()?.lock().unwrap();
    write_secret(&c, id, value)
}

fn write_secret(c: &Connection, id: &str, value: &str) -> Result<(), String> {
    let v = seal("secrets", id, value)?;
    c.execute("INSERT INTO secrets (id, value) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET value = ?2", params![id, v])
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
    use super::*;

    #[test]
    fn migration_preserves_existing_root_tasks() {
        let mut conn = super::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE tasks (id INTEGER PRIMARY KEY, scope TEXT, title TEXT);
                            INSERT INTO tasks VALUES (1, '/proyek', 'Task lama');").unwrap();
        super::migrate_task_children(&mut conn).unwrap();
        super::migrate_task_children(&mut conn).unwrap();
        let data: (String, Option<i64>, Option<i64>) = conn.query_row(
            "SELECT title, parent_id, plan_order FROM tasks WHERE id = 1", [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(data, ("Task lama".into(), None, None));
    }

    #[test]
    fn simpan_muat_hapus() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        kv_set("vanta-agent-x".into(), Some("[1]".into())).unwrap();
        kv_set("lain".into(), Some("2".into())).unwrap();
        let m = kv_load_settings().unwrap();
        assert!(!m.contains_key("lain"));
        assert_eq!(m["vanta-agent-x"], "[1]");
        kv_set("vanta-agent-x".into(), None).unwrap();
        assert_eq!(kv_get("vanta-agent-x".into()).unwrap(), None);
        kv_set("lain".into(), None).unwrap();
    }

    #[test]
    fn startup_omits_chat_data_and_reads_existing_keys_on_demand() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let rows = [
            ("vanta-agent-history-deferred", r#"[{"role":"agent","text":"older reply"}]"#),
            ("vanta-agent-history-deferred-other", "[]"),
            ("vanta-agent-proposal-deferred", r#"{"profileId":"worker","task":"Review"}"#),
            ("acp-events/deferred/1", "[]"),
        ];
        for (key, value) in rows {
            kv_set(key.into(), Some(value.into())).unwrap();
        }
        let settings = kv_load_settings().unwrap();
        for (key, value) in rows {
            assert!(!settings.contains_key(key));
            assert_eq!(kv_get(key.into()).unwrap().as_deref(), Some(value));
        }
        for (key, _) in rows {
            kv_set(key.into(), None).unwrap();
        }
    }

    #[test]
    fn large_tool_index_handles_empty_images_and_escaped_data() {
        use serde_json::json;
        for (data, expected) in [("", false), ("xxx", true), ("a\nb", true)] {
            let raw = json!({"role":"tool","tool":{
                "rawOutput":"x".repeat(8192),
                "content":[{"type":"content","content":{"type":"image","data":data}}]
            }}).to_string();
            assert_eq!(history_card(&raw, 0, false).unwrap(), pending_tool(expected));
        }
    }

    #[test]
    fn history_index_defers_only_old_long_answers() {
        use serde_json::{json, Value};
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT)").unwrap();
        let mut entries = vec![json!({"role":"agent","text":"ok"}); 130];
        entries[0] = json!({"role":"agent","text":"界".repeat(4096)});
        entries[1] = json!({"role":"agent","text":"🦀".repeat(20000),"promptTokens":42});
        entries[2] = entries[1].clone();
        c.execute("INSERT INTO kv VALUES ('vanta-agent-history-preview', ?1)",
            [json!(entries).to_string()]).unwrap();
        let bytes = history_page(&c, "preview", None, None).unwrap();
        assert!(bytes.len() < 100_000);
        let index: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(index["entries"][0], entries[0]);
        assert_eq!(index["entries"][1], json!({"role":"agent","text":"🦀".repeat(160),
            "promptTokens":42,"pendingContent":true}));
        assert_eq!(index["entries"][2], entries[2]);
        let page: Value = serde_json::from_slice(&history_page(&c, "preview", Some(2), Some(1)).unwrap()).unwrap();
        assert_eq!(page["entries"][0], entries[1]);
    }

    #[test]
    fn paged_history_preserves_absolute_indexes_and_full_tool_details() {
        use serde_json::{json, Value};
        let _serial = TEST_DB_SERIAL.lock().unwrap_or_else(|guard| guard.into_inner());
        let thread = "history-pages";
        let key = format!("vanta-agent-history-{thread}");
        let mut base = vec![json!({"role":"agent","text":"old reply"}); 130];
        let tool = json!({"role":"tool","tool":{
            "toolCallId":"abc","title":"run","status":"completed","kind":"execute",
            "rawInput":{"command":["cargo","test"],"body":"z".repeat(20000)},
            "rawOutput":{"exit_code":1,"text":"x".repeat(100000)},
            "content":[{"type":"diff","path":"app.rs","newText":"new"},
                       {"type":"content","content":{"type":"image","data":"abc"}}]
        }});
        base[0] = tool.clone();
        base[2] = json!({"role":"user","text":"ask","picks":["x".repeat(10000)]});
        kv_set(key.clone(), Some(json!(base).to_string())).unwrap();
        chat_history_save(thread.into(), vec![(129, tool.to_string()), (130, tool.to_string())]).unwrap();
        {
            let c = db().unwrap().lock().unwrap();
            let bytes = history_page(&c, thread, None, None).unwrap();
            assert!(bytes.len() < 10000);
            let page: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(page["start"], 0);
            assert_eq!(page["entries"][0]["tool"]["pendingCard"], true);
            assert_eq!(page["entries"][0]["tool"]["hasImage"], true);
            assert_eq!(tool_index_image(&tool.to_string()), Some(true));
            assert_eq!(page["entries"][1]["text"], "old reply");
            assert_eq!(page["entries"][2]["pendingContent"], true);
            assert!(page["entries"][2].get("picks").is_none());
            assert_eq!(page["entries"][129]["tool"]["pendingCard"], true);
            let recent: Value = serde_json::from_slice(&history_page(&c, thread, Some(131), Some(129)).unwrap()).unwrap();
            assert_eq!(recent["start"], 129);
            assert_eq!(recent["entries"].as_array().unwrap().len(), 2);
            let card = &recent["entries"][0]["tool"];
            assert_eq!(card["detailIndex"], 129);
            assert_eq!(card["rawInput"]["command"], "cargo test");
            assert_eq!(card["rawOutput"]["exitCode"], 1);
            assert_eq!(card["diffPaths"][0], "app.rs");
            assert_eq!(card["hasImage"], true);
            let older: Value = serde_json::from_slice(&history_page(&c, thread, Some(3), None).unwrap()).unwrap();
            assert_eq!(older["entries"].as_array().unwrap().len(), 3);
            assert_eq!(older["entries"][0]["tool"]["detailIndex"], 0);
            assert_eq!(older["entries"][2], base[2]);
            for i in [0, 129, 130] {
                assert_eq!(serde_json::from_slice::<Value>(&history_detail(&c, thread, i).unwrap()).unwrap(), tool);
            }
            assert!(history_page(&c, thread, Some(132), None).is_err());
            assert!(history_detail(&c, thread, 131).is_err());
        }
        kv_set(key, None).unwrap();
        assert!(history_detail(&db().unwrap().lock().unwrap(), thread, 129).is_err());
    }

    #[test]
    fn chat_history_merges_and_retries_individual_entries() {
        let _serial = TEST_DB_SERIAL.lock().unwrap_or_else(|guard| guard.into_inner());
        let key = "vanta-agent-history-patches";
        let base = r#"[{"role":"user","text":"original"},{"role":"agent","text":"draft"}]"#;
        let edited = r#"{"role":"agent","text":"final"}"#;
        let tool = r#"{"role":"tool","tool":{"rawOutput":{"lines":[1,2]}}}"#;
        kv_set(key.into(), Some(base.into())).unwrap();

        let updates = vec![(2, tool.to_owned()), (1, edited.to_owned())];
        chat_history_save("patches".into(), updates.clone()).unwrap();
        chat_history_save("patches".into(), updates).unwrap();
        assert_eq!(
            kv_get(key.into()).unwrap().unwrap(),
            format!(r#"[{{"role":"user","text":"original"}},{edited},{tool}]"#)
        );
        assert_eq!(kv_read(&db().unwrap().lock().unwrap(), key).unwrap().as_deref(), Some(base));
        assert!(!kv_load_settings().unwrap().keys().any(|key| key.starts_with("agent-history/")));

        kv_set(key.into(), None).unwrap();
        assert_eq!(kv_get(key.into()).unwrap(), None);
        chat_history_save("patches".into(), vec![(0, edited.into())]).unwrap();
        assert_eq!(kv_get(key.into()).unwrap().as_deref(), Some(format!("[{edited}]").as_str()));
        kv_set(key.into(), None).unwrap();
    }

    #[test]
    fn deleting_history_removes_only_its_event_batches() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let first = "acp-events/thread/1";
        let second = "acp-events/thread-2/1";
        for key in [first, second] {
            kv_set(key.into(), Some("[]".into())).unwrap();
        }
        kv_set("vanta-agent-history-thread".into(), None).unwrap();
        assert_eq!(kv_get(first.into()).unwrap(), None);
        assert_eq!(kv_get(second.into()).unwrap().as_deref(), Some("[]"));
        kv_set(second.into(), None).unwrap();
    }

    #[test]
    fn profile_and_secret_changes_are_atomic() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let row = |host: &str| [("vpn1".into(), "fortigate".into(), host.to_owned())];
        profiles_store(&row("old"), SecretChange::Set("vpn1", "first")).unwrap();
        db().unwrap().lock().unwrap().execute_batch(
            "CREATE TEMP TRIGGER reject_secret BEFORE UPDATE ON secrets
             WHEN NEW.id='vpn1' BEGIN SELECT RAISE(ABORT, 'write failed'); END;",
        ).unwrap();
        let failed = profiles_store(&row("new"), SecretChange::Set("vpn1", "second"));
        db().unwrap().lock().unwrap().execute_batch("DROP TRIGGER reject_secret").unwrap();
        assert!(failed.is_err());
        assert_eq!(profiles_load().unwrap(), ["old"]);
        assert_eq!(secret_get("vpn1").as_deref(), Some("first"));
        profiles_store(&row("renamed"), SecretChange::Keep).unwrap();
        assert_eq!(secret_get("vpn1").as_deref(), Some("first"));
        profiles_store(&[], SecretChange::Delete("vpn1")).unwrap();
        assert!(profiles_load().unwrap().is_empty());
        assert_eq!(secret_get("vpn1"), None);
    }

    #[test]
    fn rahasia() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        secret_set("t1", "a").unwrap();
        secret_set("t1", "b").unwrap();
        assert_eq!(secret_get("t1").as_deref(), Some("b"));
        secret_delete("t1");
        assert_eq!(secret_get("t1"), None);
    }

    fn raw(table: &str, id_col: &str, col: &str, id: &str) -> String {
        let c = db().unwrap().lock().unwrap();
        c.query_row(&format!("SELECT {col} FROM {table} WHERE {id_col} = ?1"), [id], |r| r.get(0)).unwrap()
    }

    #[test]
    fn master_password() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        secret_set("m1", "rahasia-vpn").unwrap();
        kv_set("vanta-m-snippets".into(), Some("[\"df -h\"]".into())).unwrap();
        kv_set("vanta-theme".into(), Some("dark".into())).unwrap();
        kv_set(BACKGROUND_KEY.into(), Some("forest".into())).unwrap();
        profiles_store(&[("pm".into(), "ssh".into(), "{\"host\":\"srv\"}".into())], SecretChange::Keep).unwrap();

        assert!(master_enable("pendek".into()).is_err());
        master_enable("kata-sandi-panjang".into()).unwrap();
        // Pengaturan yang dibutuhkan saat terkunci tetap dapat dibaca.
        kv_set(TASK_NOTIFICATIONS_KEY.into(), Some("false".into())).unwrap();
        kv_set(TASK_NOTIFICATION_SOUND_KEY.into(), Some("false".into())).unwrap();
        assert!(raw("secrets", "id", "value", "m1").starts_with(ENC));
        assert!(raw("kv", "key", "value", "vanta-m-snippets").starts_with(ENC));
        {
            let c = db().unwrap().lock().unwrap();
            assert_eq!(kv_read(&c, "vanta-m-snippets").unwrap().as_deref(), Some("[\"df -h\"]"));
        }
        assert!(raw("profiles", "id", "data", "pm").starts_with(ENC));
        assert_eq!(raw("kv", "key", "value", "vanta-theme"), "dark");
        assert_eq!(raw("kv", "key", "value", BACKGROUND_KEY), "forest");
        assert_eq!(secret_get("m1").as_deref(), Some("rahasia-vpn"));

        // Simpan warna latar dalam format versi lama sebelum mencoba startup terkunci.
        {
            let c = db().unwrap().lock().unwrap();
            let key = KEY.lock().unwrap();
            let encrypted = seal_with(key.as_ref().unwrap(), &aad("kv", BACKGROUND_KEY), b"forest");
            c.execute("UPDATE kv SET value = ?1 WHERE key = ?2", params![encrypted, BACKGROUND_KEY]).unwrap();
        }

        // Terkunci: rahasia tidak terbaca, tabel profil tidak boleh tertimpa.
        lock_db();
        assert!(is_locked());
        assert!(require_unlocked().is_err());
        assert!(crate::thread_search::global_file_index("~".into()).is_err());
        assert!(crate::workspace::search_files(None, ".".into(), "x".into()).is_err());
        assert!(kv_get("vanta-m-snippets".into()).is_err());
        assert_eq!(secret_get("m1"), None);
        assert!(profiles_load().is_err());
        assert!(profiles_store(&[], SecretChange::Keep).is_err());
        assert!(secret_set("m2", "x").is_err());
        let kv = kv_load_settings().unwrap();
        assert!(kv.contains_key("vanta-theme") && !kv.contains_key("vanta-m-snippets"));
        assert!(!kv.contains_key(BACKGROUND_KEY));
        assert_eq!(kv[TASK_NOTIFICATIONS_KEY], "false");
        assert_eq!(kv[TASK_NOTIFICATION_SOUND_KEY], "false");

        assert!(unlock_with("salah-sandinya").is_err());
        unlock_with("kata-sandi-panjang").unwrap();
        assert_eq!(raw("kv", "key", "value", BACKGROUND_KEY), "forest");
        assert_eq!(profiles_load().unwrap(), vec!["{\"host\":\"srv\"}".to_string()]);

        // Ganti password: data tetap terbaca dengan password baru saja.
        assert!(master_change("salah-sandinya".into(), "sandi-baru-123".into()).is_err());
        master_change("kata-sandi-panjang".into(), "sandi-baru-123".into()).unwrap();
        lock_db();
        assert!(unlock_with("kata-sandi-panjang").is_err());
        unlock_with("sandi-baru-123").unwrap();

        // Baris tidak bisa ditukar: nilai m1 yang dipindah ke id lain gagal dibuka.
        {
            let c = db().unwrap().lock().unwrap();
            c.execute("INSERT INTO secrets (id, value) SELECT 'm3', value FROM secrets WHERE id = 'm1'", []).unwrap();
        }
        assert_eq!(secret_get("m3"), None);
        secret_delete("m3");

        master_disable("sandi-baru-123".into()).unwrap();
        assert_eq!(raw("secrets", "id", "value", "m1"), "rahasia-vpn");
        assert_eq!(raw("kv", "key", "value", "vanta-m-snippets"), "[\"df -h\"]");
        assert!(!is_locked());

        // Lupa password: data terenkripsi dihapus, sisanya tetap.
        master_enable("kata-sandi-panjang".into()).unwrap();
        lock_db();
        assert_eq!(kv_load_settings().unwrap()[BACKGROUND_KEY], "forest");
        reset_db().unwrap();
        assert_eq!(secret_get("m1"), None);
        assert_eq!(kv_load_settings().unwrap()["vanta-theme"], "dark");
        assert!(!is_locked());
        secret_set("m1", "baru").unwrap();
        assert_eq!(raw("secrets", "id", "value", "m1"), "baru");
        secret_delete("m1");
        kv_set(TASK_NOTIFICATIONS_KEY.into(), None).unwrap();
        kv_set(TASK_NOTIFICATION_SOUND_KEY.into(), None).unwrap();
        kv_set(BACKGROUND_KEY.into(), None).unwrap();
        kv_set("vanta-m-snippets".into(), None).unwrap();
        profiles_store(&[], SecretChange::Keep).unwrap();
    }
}
