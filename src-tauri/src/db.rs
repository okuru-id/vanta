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
/// Peringkasan otomatis riwayat agent; mati kecuali pengguna mengaktifkannya.
const HISTORY_AUTO_TRIM_KEY: &str = "vanta-history-auto-trim";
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
    let conn = open_fresh(&path)?;
    ENABLED.store(read_master(&conn)?.is_some(), Ordering::SeqCst);
    Ok(DB.get_or_init(|| Mutex::new(conn)))
}

/// Buka koneksi ke `path`, pasang PRAGMA, dan buat tabel bila belum ada.
fn open_fresh(path: &std::path::Path) -> Result<Connection, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut conn = Connection::open(path).map_err(|e| e.to_string())?;
    // Proses lain (askpass SSH) atau pembukaan bersamaan menunggu, bukan gagal "database is locked".
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
    // Berisi config koneksi: hanya pemilik yang boleh membaca.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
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
    Ok(conn)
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
    schedule_history_trim();
    Ok(())
}

pub fn master_enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

/// Cek master password tanpa mengubah status kunci. Gagal bila master password tidak aktif.
pub fn master_verify(password: &str) -> Result<(), String> {
    let master = read_master(&db()?.lock().unwrap())?
        .ok_or_else(|| tr("Master password belum diaktifkan", "Master password is not enabled"))?;
    unwrap_dek(&master, password).map(drop)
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
    remove_plain_safety_copies(db_path().parent().unwrap_or(std::path::Path::new(".")));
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

// ---------------------------------------------------------------- backup

/// Hasil backup: lokasi file, ukuran database asli, dan ukuran file terkompresi.
#[derive(Serialize)]
pub struct BackupInfo {
    pub path: String,
    pub bytes: u64,
    pub compressed: u64,
}

fn gzip_file(src: &std::path::Path, dest: &std::path::Path) -> Result<u64, String> {
    use flate2::{write::GzEncoder, Compression};
    use std::io::{copy, BufReader, BufWriter, Write};
    if let Some(dir) = dest.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let mut reader = BufReader::new(std::fs::File::open(src).map_err(|e| e.to_string())?);
    let mut encoder = GzEncoder::new(
        BufWriter::new(std::fs::File::create(dest).map_err(|e| e.to_string())?),
        Compression::new(6),
    );
    copy(&mut reader, &mut encoder).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())?.flush().map_err(|e| e.to_string())?;
    // Berisi rahasia (walau terenkripsi bila master password aktif).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dest, std::fs::Permissions::from_mode(0o600));
    }
    Ok(std::fs::metadata(dest).map_err(|e| e.to_string())?.len())
}

/// Salin vanta.db secara konsisten lewat VACUUM INTO lalu kompres gzip ke `dest`.
pub(crate) fn backup_to(dest: &std::path::Path) -> Result<BackupInfo, String> {
    let path = db_path();
    if dest == path {
        return Err(tr("Tujuan backup tidak boleh file database itu sendiri", "The backup target cannot be the database file itself").into());
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let raw = tmp.path().join("vanta.db");
    {
        // VACUUM INTO membuat salinan konsisten (termasuk isi WAL) tanpa mengganggu db aktif.
        let c = db()?.lock().unwrap();
        c.prepare("VACUUM INTO ?1")
            .map_err(|e| e.to_string())?
            .execute([raw.to_string_lossy().to_string()])
            .map_err(|e| e.to_string())?;
    }
    let bytes = std::fs::metadata(&raw).map_err(|e| e.to_string())?.len();
    let compressed = gzip_file(&raw, dest)?;
    Ok(BackupInfo { path: dest.to_string_lossy().into_owned(), bytes, compressed })
}

/// Simpan backup terkompresi (.db.gz). `dest` dipilih pengguna lewat dialog.
#[tauri::command(async)]
pub fn db_backup(dest: String) -> Result<BackupInfo, String> {
    backup_to(std::path::Path::new(&dest))
}

fn unpack_backup(src: &std::path::Path, out: &std::path::Path) -> Result<(), String> {
    use std::io::{copy, BufReader, BufWriter, Read, Write};
    let mut magic = [0u8; 16];
    let mut f = std::fs::File::open(src).map_err(|e| {
        format!("{}: {e}", tr("Gagal membuka file backup", "Failed to open the backup file"))
    })?;
    let n = f.read(&mut magic).map_err(|e| e.to_string())?;
    drop(f);
    let mut input = BufReader::new(std::fs::File::open(src).map_err(|e| e.to_string())?);
    let mut output = BufWriter::new(std::fs::File::create(out).map_err(|e| e.to_string())?);
    if n >= 2 && magic[..2] == [0x1f, 0x8b] {
        copy(&mut flate2::read::GzDecoder::new(&mut input), &mut output).map_err(|_| {
            tr("File backup .gz rusak atau terpotong", "The .gz backup file is damaged or truncated").to_string()
        })?;
    } else if magic[..n].starts_with(b"SQLite format 3\0") {
        // Salinan .db tanpa kompresi tetap diterima.
        copy(&mut input, &mut output).map_err(|e| e.to_string())?;
    } else {
        return Err(tr("File bukan backup database Vanta", "The file is not a Vanta database backup").into());
    }
    output.flush().map_err(|e| e.to_string())?;
    // File ini menggantikan database aktif lewat rename: isinya harus sudah sampai di disk.
    output.get_ref().sync_all().map_err(|e| e.to_string())
}

fn validate_backup(path: &std::path::Path) -> Result<(), String> {
    let conn = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(|_| tr("File bukan database SQLite yang valid", "The file is not a valid SQLite database").to_string())?;
    if check != "ok" {
        return Err(tr("Database di file backup rusak", "The database in the backup file is corrupted").into());
    }
    for table in ["kv", "profiles", "secrets", "meta"] {
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                [table],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !exists {
            return Err(tr("File bukan backup database Vanta", "The file is not a Vanta database backup").into());
        }
    }
    Ok(())
}

const SAFETY_PREFIX: &str = "vanta-before-restore-";
/// Jumlah salinan pengaman yang disimpan; yang lebih lama dihapus.
const SAFETY_KEEP: usize = 3;

/// Salinan database sebelum pemulihan, dari yang paling lama.
fn safety_copies(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut copies: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .map(|entry| entry.path())
        .filter(|path| path.file_name().and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(SAFETY_PREFIX) && name.ends_with(".db")))
        .collect();
    copies.sort();
    copies
}

/// Salinan pengaman tanpa enkripsi tidak boleh tertinggal setelah master password dipasang.
fn remove_plain_safety_copies(dir: &std::path::Path) {
    for path in safety_copies(dir) {
        let plain = Connection::open(&path).is_ok_and(|c| matches!(read_master(&c), Ok(None)));
        if plain {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Buka database dan pastikan isinya terbaca; bool = master password dipakai.
fn open_checked(path: &std::path::Path) -> Result<(Connection, bool), String> {
    let conn = open_fresh(path)?;
    let enabled = read_master(&conn)?.is_some();
    Ok((conn, enabled))
}

/// Pindahkan seluruh isi WAL ke file utama; Err bila proses lain masih memakainya.
fn checkpoint(c: &Connection) -> Result<(), String> {
    let busy: i64 = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if busy != 0 {
        return Err(tr("Database sedang dipakai proses lain. Coba lagi sebentar lagi.", "The database is in use by another process. Try again in a moment.").into());
    }
    Ok(())
}

/// WAL yang tertinggal akan diterapkan ke database pengganti dan merusaknya.
fn remove_sidecars(path: &std::path::Path) -> Result<(), String> {
    for side in ["-wal", "-shm"] {
        match std::fs::remove_file(format!("{}{side}", path.to_string_lossy())) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(())
}

/// Tukar database aktif di `path` dengan `staged` (harus satu sistem berkas). Database lama
/// disimpan sebagai salinan pengaman, dan dipasang kembali bila penggantinya gagal dibuka.
fn swap_database(live: &mut Connection, path: &std::path::Path, staged: &std::path::Path) -> Result<bool, String> {
    checkpoint(live)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let saved = path.with_file_name(format!("{SAFETY_PREFIX}{stamp:015}.db"));
    // Ganti sementara dengan koneksi in-memory supaya koneksi file tertutup.
    *live = Connection::open_in_memory().map_err(|e| e.to_string())?;
    let mut swapped = false;
    let result = (|| {
        remove_sidecars(path)?;
        // Hard link: `path` tidak pernah kosong walau proses mati di tengah penukaran.
        std::fs::hard_link(path, &saved)
            .or_else(|_| std::fs::copy(path, &saved).map(drop))
            .map_err(|e| e.to_string())?;
        std::fs::rename(staged, path).map_err(|e| e.to_string())?;
        swapped = true;
        open_checked(path)
    })();
    let error = match result {
        Ok((conn, enabled)) => {
            *live = conn;
            let copies = safety_copies(path.parent().unwrap_or(path));
            for old in copies.iter().take(copies.len().saturating_sub(SAFETY_KEEP)) {
                let _ = std::fs::remove_file(old);
            }
            return Ok(enabled);
        }
        Err(error) => error,
    };
    let rollback = if swapped {
        remove_sidecars(path).and_then(|_| std::fs::rename(&saved, path).map_err(|e| e.to_string()))
    } else {
        let _ = std::fs::remove_file(&saved);
        Ok(())
    };
    match rollback.and_then(|_| open_fresh(path)) {
        Ok(conn) => {
            *live = conn;
            Err(trf!("Pemulihan gagal, data sebelumnya tetap dipakai: {}", "Restore failed, your previous data is still in use: {}", error))
        }
        Err(e) => Err(trf!(
            "Pemulihan gagal ({}) dan data sebelumnya tidak bisa dibuka ({}). Tutup Vanta, lalu periksa {}",
            "Restore failed ({}) and the previous data could not be opened ({}). Quit Vanta, then check {}",
            error, e, if saved.exists() { saved.display() } else { path.display() }
        )),
    }
}

/// Ganti isi database aktif dengan isi file backup. Koneksi dibuka ulang; pemanggil
/// perlu memulai ulang aplikasi agar semua data di memori dibaca ulang.
pub(crate) fn restore_from(src: &std::path::Path) -> Result<(), String> {
    let path = db_path();
    // Satu folder dengan database aktif supaya penukaran cukup dengan rename.
    let tmp = tempfile::tempdir_in(path.parent().unwrap_or(&path)).map_err(|e| e.to_string())?;
    let staged = tmp.path().join("vanta.db");
    unpack_backup(src, &staged)?;
    validate_backup(&staged)?;
    // Migrasi skema dijalankan di sini, sebelum database aktif disentuh.
    let (conn, _) = open_checked(&staged)?;
    checkpoint(&conn)?;
    drop(conn);
    let mut guard = db()?.lock().unwrap();
    let enabled = swap_database(&mut guard, &path, &staged)?;
    ENABLED.store(enabled, Ordering::SeqCst);
    *KEY.lock().unwrap() = None;
    Ok(())
}

/// Pulihkan vanta.db dari file backup lalu mulai ulang Vanta.
#[tauri::command(async)]
pub fn db_restore(app: tauri::AppHandle, src: String) -> Result<(), String> {
    restore_from(std::path::Path::new(&src))?;
    app.restart()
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

// ---------------------------------------------------------------- retensi riwayat agent

/// Riwayat agent adalah porsi terbesar database: payload tool (gambar base64, keluaran
/// berkas besar) per entri bisa beberapa MB. Retensi menyimpan `keep` entri terbaru
/// tiap thread apa adanya dan meringkas entri yang lebih tua, sehingga backup tetap kecil.
pub(crate) const HISTORY_KEEP_ENTRIES: usize = 50;
/// Entri lama di bawah ukuran ini tidak perlu disentuh.
const HISTORY_TRIM_MIN_BYTES: usize = 4096;
/// Batas teks yang disimpan pada entri lama; sisanya diganti penanda.
const HISTORY_TRIM_TEXT_CHARS: usize = 4096;
const HISTORY_TRIM_THOUGHT_CHARS: usize = 160;
const HISTORY_TRIM_KEY: &str = "history-trim";
const HISTORY_TRIM_VERSION: &str = "1";
/// Retensi otomatis berjalan paling sering sekali seminggu.
const HISTORY_TRIM_INTERVAL: u64 = 7 * 24 * 60 * 60;

#[derive(Serialize, Default)]
pub struct HistoryTrim {
    /// Jumlah entri lama yang diringkas.
    pub entries: u64,
    /// Perkiraan byte yang dihemat (sebelum enkripsi).
    pub saved_bytes: u64,
}

fn valid_thread_id(thread: &str) -> bool {
    !thread.is_empty() && thread.len() <= 80
        && thread.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn clip_chars(text: &str, max: usize) -> Option<String> {
    if text.chars().count() <= max { return None; }
    Some(text.chars().take(max).collect::<String>() + "\n[…]")
}

/// Proyeksi ringan untuk entri lama; `None` bila entri sudah cukup kecil atau tak dikenal.
fn shrunk_history_entry(raw: &str, index: usize) -> Option<String> {
    if raw.len() <= HISTORY_TRIM_MIN_BYTES { return None; }
    let mut entry: serde_json::Value = serde_json::from_str(raw).ok()?;
    if entry["role"] == "tool" {
        // Kartu yang dipakai halaman riwayat sudah membuang semua isi tool yang besar.
        let mut card = history_card(raw, index, true).ok()?;
        let tool = card["tool"].as_object_mut()?;
        tool.remove("detailIndex");
        let notice = trf!(
            "Detail tool ini diringkas karena riwayat lama ({} KB).",
            "This tool's detail was compacted as old history ({} KB).",
            raw.len() / 1024
        );
        tool.insert("content".into(), serde_json::json!([
            {"type":"content","content":{"type":"text","text":notice}}
        ]));
        let shrunk = serde_json::to_string(&card).ok()?;
        return (shrunk.len() < raw.len()).then_some(shrunk);
    }
    let role = entry["role"].as_str().unwrap_or_default().to_string();
    let fields = entry.as_object_mut()?;
    match role.as_str() {
        "user" => {
            fields.remove("picks");
            if let Some(quotes) = fields.get_mut("quotes").and_then(serde_json::Value::as_array_mut) {
                for quote in quotes {
                    if let Some(image) = quote.get_mut("image").and_then(serde_json::Value::as_object_mut) {
                        image.remove("url");
                    }
                }
            }
        }
        "thought" => {
            if let Some(text) = fields.get("text").and_then(serde_json::Value::as_str) {
                if let Some(cut) = clip_chars(text, HISTORY_TRIM_THOUGHT_CHARS) {
                    fields.insert("text".into(), cut.into());
                }
            }
        }
        _ => {}
    }
    if role != "thought" {
        if let Some(text) = fields.get("text").and_then(serde_json::Value::as_str) {
            if let Some(cut) = clip_chars(text, HISTORY_TRIM_TEXT_CHARS) {
                fields.insert("text".into(), cut.into());
            }
        }
    }
    let shrunk = serde_json::to_string(&entry).ok()?;
    (shrunk.len() < raw.len()).then_some(shrunk)
}

/// Ringkas riwayat agent yang lebih tua dari `keep` entri terbaru per thread.
pub(crate) fn trim_agent_history(keep: usize) -> Result<HistoryTrim, String> {
    require_unlocked()?;
    let keep = keep.max(1);
    let (legacy_keys, patch_keys) = {
        let c = db()?.lock().unwrap();
        let mut st = c.prepare("SELECT key FROM kv WHERE key GLOB 'vanta-agent-history-*'").map_err(|e| e.to_string())?;
        let legacy_keys = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        let mut st = c.prepare("SELECT key FROM kv WHERE key GLOB 'agent-history/*'").map_err(|e| e.to_string())?;
        let patch_keys = st.query_map([], |r| r.get::<_, String>(0)).map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?;
        (legacy_keys, patch_keys)
    };
    let mut legacy_by_thread: HashMap<String, String> = HashMap::new();
    for key in legacy_keys {
        if let Some(thread) = key.strip_prefix("vanta-agent-history-") {
            if valid_thread_id(thread) {
                legacy_by_thread.insert(thread.to_string(), key);
            }
        }
    }
    let mut patches: HashMap<String, Vec<(String, usize)>> = HashMap::new();
    for key in patch_keys {
        let Some(rest) = key.strip_prefix("agent-history/") else { continue };
        let Some((thread, index)) = rest.split_once('/') else { continue };
        if !valid_thread_id(thread) { continue; }
        let Ok(index) = index.parse::<usize>() else { continue };
        patches.entry(thread.to_string()).or_default().push((key, index));
    }
    let mut threads: std::collections::BTreeSet<String> = legacy_by_thread.keys().cloned().collect();
    threads.extend(patches.keys().cloned());

    let mut report = HistoryTrim::default();
    for thread in threads {
        let legacy_key = legacy_by_thread.get(&thread);
        let thread_patches = patches.get(&thread).map(Vec::as_slice).unwrap_or(&[]);
        // Baris terenkripsi asli dipakai untuk memastikan baris belum berubah saat ditulis ulang.
        let (legacy_plain, legacy_stored) = match legacy_key {
            Some(key) => {
                let c = db()?.lock().unwrap();
                let stored: Option<String> = c
                    .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
                    .optional().map_err(|e| e.to_string())?;
                match stored {
                    Some(stored) => (Some(open("kv", key, stored.clone())?), Some(stored)),
                    None => (None, None),
                }
            }
            None => (None, None),
        };
        let legacy_len = legacy_plain.as_deref()
            .and_then(|plain| serde_json::from_str::<Vec<&RawValue>>(plain).ok())
            .map(|entries| entries.len()).unwrap_or(0);
        let max_patch = thread_patches.iter().map(|(_, index)| *index).max();
        let total = legacy_len.max(max_patch.map_or(0, |index| index.saturating_add(1)));
        if total <= keep { continue; }
        let cutoff = total - keep;

        if let (Some(key), Some(plain), Some(stored)) = (legacy_key, legacy_plain.as_deref(), legacy_stored.as_deref()) {
            if plain.len() > HISTORY_TRIM_MIN_BYTES {
                if let Ok(mut values) = serde_json::from_str::<Vec<serde_json::Value>>(plain) {
                    let mut changed = 0u64;
                    let mut saved = 0u64;
                    for (index, value) in values.iter_mut().enumerate().take(cutoff) {
                        let raw = value.to_string();
                        let Some(shrunk) = shrunk_history_entry(&raw, index) else { continue };
                        let Ok(next) = serde_json::from_str::<serde_json::Value>(&shrunk) else { continue };
                        saved += raw.len().saturating_sub(shrunk.len()) as u64;
                        *value = next;
                        changed += 1;
                    }
                    if changed > 0 {
                        let text = serde_json::to_string(&values).map_err(|e| e.to_string())?;
                        let c = db()?.lock().unwrap();
                        let current: Option<String> = c
                            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
                            .optional().map_err(|e| e.to_string())?;
                        if current.as_deref() == Some(stored) {
                            kv_write(&c, key, Some(&text))?;
                            report.entries += changed;
                            report.saved_bytes += saved;
                        }
                    }
                }
            }
        }

        for (key, index) in thread_patches {
            if *index >= cutoff { continue; }
            let c = db()?.lock().unwrap();
            let stored: Option<String> = c
                .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
                .optional().map_err(|e| e.to_string())?;
            let Some(stored) = stored else { continue };
            let plain = open("kv", key, stored)?;
            let Some(shrunk) = shrunk_history_entry(&plain, *index) else { continue };
            report.saved_bytes += plain.len().saturating_sub(shrunk.len()) as u64;
            kv_write(&c, key, Some(&shrunk))?;
            report.entries += 1;
        }
    }
    if report.saved_bytes > 0 {
        // Kembalikan halaman kosong ke sistem berkas, bukan hanya menandainya bebas.
        let c = db()?.lock().unwrap();
        compact(&c);
    }
    Ok(report)
}

fn history_auto_trim(c: &Connection) -> Result<bool, String> {
    Ok(kv_read(c, HISTORY_AUTO_TRIM_KEY)?.as_deref() == Some("true"))
}

fn history_trim_due(c: &Connection) -> bool {
    let stored: Option<String> = c
        .query_row("SELECT value FROM meta WHERE key = ?1", [HISTORY_TRIM_KEY], |r| r.get(0))
        .optional().ok().flatten();
    let Some(stored) = stored else { return true };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&stored) else { return true };
    if value["v"].as_str() != Some(HISTORY_TRIM_VERSION) { return true; }
    let observed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    observed.saturating_sub(value["at"].as_u64().unwrap_or(0)) >= HISTORY_TRIM_INTERVAL
}

fn mark_history_trimmed(c: &Connection) {
    let observed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let value = format!("{{\"v\":\"{HISTORY_TRIM_VERSION}\",\"at\":{observed}}}");
    let _ = c.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![HISTORY_TRIM_KEY, value],
    );
}

/// Retensi riwayat otomatis di latar belakang, paling sering sekali seminggu dan hanya
/// bila diaktifkan pengguna karena detail yang diringkas tidak bisa dikembalikan.
pub(crate) fn schedule_history_trim() {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    if RUNNING.swap(true, Ordering::SeqCst) { return; }
    std::thread::spawn(|| {
        let result = (|| -> Result<(), String> {
            {
                let c = db()?.lock().unwrap();
                if is_locked_inner() || !history_auto_trim(&c)? || !history_trim_due(&c) { return Ok(()); }
            }
            let _report = trim_agent_history(HISTORY_KEEP_ENTRIES)?;
            let c = db()?.lock().unwrap();
            mark_history_trimmed(&c);
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("Vanta history retention: {error}");
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}

/// Ringkas payload riwayat agent yang lebih tua dari entri terbaru tiap thread.
#[tauri::command(async)]
pub fn chat_history_trim() -> Result<HistoryTrim, String> {
    let report = trim_agent_history(HISTORY_KEEP_ENTRIES)?;
    let c = db()?.lock().unwrap();
    mark_history_trimmed(&c);
    Ok(report)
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
        assert!(crate::workspace::search_files_with(None, None, ".".into(), "x".into()).is_err());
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

#[cfg(test)]
mod retention_tests {
    use super::*;

    fn big_tool(id: &str) -> String {
        serde_json::json!({
            "role": "tool",
            "tool": {
                "toolCallId": id,
                "title": "browser screenshot",
                "status": "completed",
                "content": [{"type":"content","content":{"type":"image","mimeType":"image/png","data":"A".repeat(20_000)}}],
            }
        }).to_string()
    }

    fn patch_key(thread: &str, index: usize) -> String {
        format!("{}{index:020}", chat_history_range(thread).0)
    }

    #[test]
    fn retensi_meringkas_entri_lama_dan_menjaga_yang_baru() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let thread = "retensi-thread";
        let legacy_key = format!("vanta-agent-history-{thread}");
        // Baris lama berisi indeks 0; indeks 1..=3 ditulis sebagai baris patch.
        kv_write(&db().unwrap().lock().unwrap(), &legacy_key, Some(&format!("[{}]", big_tool("lama")))).unwrap();
        kv_write(&db().unwrap().lock().unwrap(), &patch_key(thread, 1), Some(&big_tool("e1"))).unwrap();
        let long_answer = serde_json::json!({"role":"agent","text":"x".repeat(12_000)}).to_string();
        kv_write(&db().unwrap().lock().unwrap(), &patch_key(thread, 2), Some(&long_answer)).unwrap();
        kv_write(&db().unwrap().lock().unwrap(), &patch_key(thread, 3), Some(&big_tool("e3"))).unwrap();

        // keep = 2 → indeks 0 dan 1 diringkas; indeks 2 dan 3 tidak disentuh.
        let report = trim_agent_history(2).unwrap();
        assert_eq!(report.entries, 2, "indeks 0 (baris lama) dan 1 diringkas");
        assert!(report.saved_bytes > 10_000);

        // Entri lama menjadi kartu tool dengan toolCallId yang sama dan tanpa gambar.
        {
            let c = db().unwrap().lock().unwrap();
            let key = patch_key(thread, 1);
            let old = open("kv", &key, c.query_row("SELECT value FROM kv WHERE key = ?1", [&key], |r| r.get(0)).unwrap()).unwrap();
            let entry: serde_json::Value = serde_json::from_str(&old).unwrap();
            assert_eq!(entry["tool"]["toolCallId"], "e1");
            assert!(entry["tool"].get("detailIndex").is_none());
            assert!(entry["tool"]["content"][0]["content"]["text"].as_str().unwrap().contains("diringkas"));
            assert!(!old.contains(&"A".repeat(1000)));
        }
        // Indeks terbaru tidak disentuh.
        {
            let c = db().unwrap().lock().unwrap();
            let key = patch_key(thread, 3);
            let fresh = open("kv", &key, c.query_row("SELECT value FROM kv WHERE key = ?1", [&key], |r| r.get(0)).unwrap()).unwrap();
            assert!(fresh.contains(&"A".repeat(1000)));
            let key = patch_key(thread, 2);
            let answer = open("kv", &key, c.query_row("SELECT value FROM kv WHERE key = ?1", [&key], |r| r.get(0)).unwrap()).unwrap();
            assert_eq!(answer, long_answer);
        }

        // keep = 1 → jawaban panjang pada indeks 2 kini ikut dipangkas dengan penanda.
        let tighter = trim_agent_history(1).unwrap();
        assert_eq!(tighter.entries, 1);
        {
            let c = db().unwrap().lock().unwrap();
            let key = patch_key(thread, 2);
            let answer = open("kv", &key, c.query_row("SELECT value FROM kv WHERE key = ?1", [&key], |r| r.get(0)).unwrap()).unwrap();
            let entry: serde_json::Value = serde_json::from_str(&answer).unwrap();
            assert!(entry["text"].as_str().unwrap().ends_with("[…]"));
            assert!(entry["text"].as_str().unwrap().chars().count() < 4200);
        }
        // Idempoten: tidak ada yang berubah lagi.
        assert_eq!(trim_agent_history(1).unwrap().entries, 0);

        // Riwayat tetap terbaca utuh dari sisi halaman: 4 entri, indeks 0 dari baris lama.
        {
            let c = db().unwrap().lock().unwrap();
            let page = history_page(&c, thread, None, None).unwrap();
            let parsed: serde_json::Value = serde_json::from_slice(&page).unwrap();
            let entries = parsed["entries"].as_array().unwrap();
            assert_eq!(entries.len(), 4);
            // Kartu tool pada indeks lama tidak lagi mengaku bergambar.
            assert_eq!(entries[0]["tool"]["hasImage"], false);
            assert_eq!(entries[3]["tool"]["hasImage"], true);
            let raw = history_detail(&c, thread, 0).unwrap();
            let entry: serde_json::Value = serde_json::from_slice(&raw).unwrap();
            assert_eq!(entry["tool"]["toolCallId"], "lama");
        }
        kv_write(&db().unwrap().lock().unwrap(), &legacy_key, None).unwrap();
        for index in 1..=3 {
            let key = patch_key(thread, index);
            kv_write(&db().unwrap().lock().unwrap(), &key, None).unwrap();
        }
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;

    fn tmp(path: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("vanta-backup-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(path)
    }

    #[test]
    fn backup_terkompresi_dan_restore() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        kv_set("vanta-backup-uji".into(), Some("isi-awal".into())).unwrap();
        let file = tmp("vanta.db.gz");
        let info = backup_to(&file).unwrap();
        let data = std::fs::read(&file).unwrap();
        assert_eq!(&data[..2], &[0x1f, 0x8b], "backup harus gzip");
        assert_eq!(info.compressed, data.len() as u64);
        assert!(info.compressed <= info.bytes, "hasil kompresi tidak boleh lebih besar dari aslinya");

        kv_set("vanta-backup-uji".into(), Some("diubah".into())).unwrap();
        restore_from(&file).unwrap();
        assert_eq!(kv_get("vanta-backup-uji".into()).unwrap().as_deref(), Some("isi-awal"));

        kv_set("vanta-backup-uji".into(), None).unwrap();
        let _ = std::fs::remove_file(&file);
    }

    fn value(c: &Connection) -> String {
        c.query_row("SELECT value FROM kv WHERE key = 'uji'", [], |r| r.get(0)).unwrap()
    }

    fn file_db(path: &std::path::Path, value: &str) -> Connection {
        let c = open_fresh(path).unwrap();
        c.execute("INSERT INTO kv (key, value) VALUES ('uji', ?1)", [value]).unwrap();
        c
    }

    #[test]
    fn swap_menyimpan_salinan_lama_dan_rollback_bila_gagal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vanta.db");
        let staged = dir.path().join("staged.db");
        let mut live = file_db(&path, "lama");

        // Gagal sebelum penukaran: file pengganti tidak ada.
        assert!(swap_database(&mut live, &path, &staged).is_err());
        assert_eq!(value(&live), "lama");
        assert!(safety_copies(dir.path()).is_empty());

        // Gagal setelah penukaran: pengganti tidak bisa dibuka.
        std::fs::write(&staged, "rusak".repeat(2000)).unwrap();
        assert!(swap_database(&mut live, &path, &staged).is_err());
        assert_eq!(value(&live), "lama");
        // Koneksi yang dipulihkan benar-benar menulis ke file, bukan ke memori.
        live.execute("UPDATE kv SET value = 'lama-2' WHERE key = 'uji'", []).unwrap();
        assert_eq!(value(&Connection::open(&path).unwrap()), "lama-2");

        // Berhasil berulang kali: salinan terakhir berisi database sebelumnya, maksimal tiga.
        for n in 0..5 {
            drop(file_db(&staged, &format!("baru-{n}")));
            swap_database(&mut live, &path, &staged).unwrap();
            assert_eq!(value(&live), format!("baru-{n}"));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let copies = safety_copies(dir.path());
        assert_eq!(copies.len(), SAFETY_KEEP);
        assert_eq!(value(&Connection::open(&copies[2]).unwrap()), "baru-3");

        // Hanya salinan tanpa master password yang dibuang.
        let c = Connection::open(&copies[0]).unwrap();
        let master = serde_json::to_string(&wrap("rahasia-uji", &random::<32>()).unwrap()).unwrap();
        c.execute("INSERT INTO meta (key, value) VALUES ('master', ?1)", [master]).unwrap();
        drop(c);
        remove_plain_safety_copies(dir.path());
        assert_eq!(safety_copies(dir.path()), copies[..1]);
    }

    #[test]
    fn salinan_pengaman_bisa_dipulihkan_lagi() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let dir = db_path().parent().unwrap().to_path_buf();
        kv_set("vanta-pengaman-uji".into(), Some("asli".into())).unwrap();
        let file = tmp("pengaman.db.gz");
        backup_to(&file).unwrap();
        kv_set("vanta-pengaman-uji".into(), Some("terbaru".into())).unwrap();
        restore_from(&file).unwrap();
        assert_eq!(kv_get("vanta-pengaman-uji".into()).unwrap().as_deref(), Some("asli"));
        restore_from(safety_copies(&dir).last().unwrap()).unwrap();
        assert_eq!(kv_get("vanta-pengaman-uji".into()).unwrap().as_deref(), Some("terbaru"));

        kv_set("vanta-pengaman-uji".into(), None).unwrap();
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn retensi_otomatis_mati_kecuali_diaktifkan() {
        let _s = TEST_DB_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let c = db().unwrap().lock().unwrap();
        assert!(!history_auto_trim(&c).unwrap());
        kv_write(&c, HISTORY_AUTO_TRIM_KEY, Some("true")).unwrap();
        assert!(history_auto_trim(&c).unwrap());
        kv_write(&c, HISTORY_AUTO_TRIM_KEY, None).unwrap();
    }

    #[test]
    fn restore_menolak_file_asing_dan_rusak() {
        let file = tmp("asing.bin");
        std::fs::write(&file, b"bukan backup").unwrap();
        assert!(restore_from(&file).is_err());

        // Gzip berisi teks yang bukan database.
        let gz = tmp("palsu.db.gz");
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut enc, b"halo dunia").unwrap();
        std::fs::write(&gz, enc.finish().unwrap()).unwrap();
        assert!(restore_from(&gz).is_err());

        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&gz);
    }
}
