//! Operations initiated through the workspace MCP. Native operations only run
//! after a positive reply from the main window for this specific request.
use crate::{browser, db, profile, sftp, ssh, workspace};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::Path,
    process::{Child, Stdio},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::AppHandle;

fn reply(data: Value) -> Value {
    json!({"content":[{"type":"text","text":data.to_string()}]})
}

pub fn execute(app: &AppHandle, name: &str, args: &Value) -> Result<Value, String> {
    for value in args.as_object().unwrap().values().filter_map(Value::as_str) {
        if value.len() > 16384
            || value.chars().any(|ch| {
                ch.is_control() && !(name == "database_query" && matches!(ch, '\n' | '\t'))
            })
        {
            return Err("Argumen terlalu panjang atau mengandung karakter kontrol.".into());
        }
    }
    let expires = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
        + 40000;
    if name.starts_with("terminal_") || name == "ssh_command" || name.starts_with("settings_") {
        return Ok(browser::ask_ui(
            app,
            "workspace-tool",
            json!({"name":"operation","args":{"expires":expires,"tool":name,"params":args}}),
        ));
    }
    if name == "tunnel_list" {
        return Ok(reply(tunnels()?));
    }
    let id = args["id"].as_str().unwrap_or_default();
    let server = || -> Result<Value, String> {
        if id.is_empty() {
            return Ok(Value::Null);
        }
        let p = profile::find(id)?;
        let profile::Config::Ssh(s) = p.config else {
            return Err("Profil SSH diperlukan.".into());
        };
        Ok(json!({"user":s.user,"host":s.host,"port":s.port}))
    };
    let target = server()?;
    let details = if name == "tunnel_close" {
        tunnels()?
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["local_port"] == args["local_port"])
            .cloned()
            .ok_or("Tunnel tidak ditemukan.")?
    } else {
        args.clone()
    };
    let approval = browser::ask_ui(
        app,
        "workspace-tool",
        json!({"name":"operation_approve","args":{"expires":expires,"tool":name,"params":details,"server":target}}),
    );
    if approval["content"][0]["text"] != "approved" || approval["isError"] == true {
        return Err("Operasi tidak disetujui.".into());
    }
    db::require_unlocked()?;
    if server()? != target {
        return Err("Profil SSH berubah.".into());
    }
    let path = args["path"].as_str().unwrap_or_default();
    let result = match name {
        "database_connect" | "database_query" => database(path, args)?,
        "sftp_list" => {
            let mut list = workspace::browse_folder(app.clone(), Some(id.into()), path.into())?;
            let total = list.items.len();
            list.items.truncate(500);
            json!({"listing":list,"total":total})
        }
        "sftp_upload" | "sftp_download" => {
            let transfer = serde_json::from_value(json!({
                "literal":true, "upload":name=="sftp_upload",
                "local":[args["local"].clone()], "remote":args["remote"]
            }))
            .map_err(|e| e.to_string())?;
            ssh::scp_run(app.clone(), id.into(), transfer)?;
            json!({"completed":true})
        }
        "sftp_mkdir" | "sftp_delete" | "sftp_rename" => {
            sftp::modify(
                ssh::profile_client(app, id, true)?,
                name,
                path,
                args["destination"].as_str().unwrap_or_default(),
                args["directory"] == true,
            )?;
            json!({"completed":true})
        }
        "tunnel_open" => open_tunnel(app, id, args)?,
        "tunnel_close" => close_tunnel(&details)?,
        _ => return Err("Operasi tidak dikenal.".into()),
    };
    db::require_unlocked()?;
    Ok(reply(result))
}

struct Tunnel {
    child: Child,
    info: Value,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
static TUNNELS: LazyLock<Mutex<BTreeMap<u64, Tunnel>>> = LazyLock::new(Default::default);
pub fn stop_all() {
    TUNNELS.lock().unwrap().clear();
}
fn tunnels() -> Result<Value, String> {
    let mut map = TUNNELS.lock().unwrap();
    map.retain(|_, t| matches!(t.child.try_wait(), Ok(None)));
    Ok(Value::Array(map.values().map(|t| t.info.clone()).collect()))
}
fn close_tunnel(info: &Value) -> Result<Value, String> {
    let port = info["local_port"].as_u64().unwrap();
    let mut map = TUNNELS.lock().unwrap();
    if map.get(&port).is_none_or(|t| t.info != *info) {
        return Err("Tunnel berubah.".into());
    }
    map.remove(&port);
    Ok(json!({"closed":true}))
}
fn forward_spec(args: &Value) -> Result<String, String> {
    let host = args["host"].as_str().unwrap_or_default();
    let host = if let Ok(ip) = host.parse::<std::net::Ipv6Addr>() {
        format!("[{ip}]")
    } else if !host.is_empty()
        && host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        host.to_owned()
    } else {
        return Err("Host tujuan tidak valid.".into());
    };
    Ok(format!(
        "127.0.0.1:{}:{host}:{}",
        args["local_port"], args["port"]
    ))
}
fn open_tunnel(app: &AppHandle, id: &str, args: &Value) -> Result<Value, String> {
    let spec = forward_spec(args)?;
    let port = args["local_port"].as_u64().unwrap();
    let mut cmd = ssh::profile_command(
        app,
        id,
        false,
        &["-N", "-o", "ExitOnForwardFailure=yes", "-L", &spec],
    )?;
    let mut map = TUNNELS.lock().unwrap();
    if let Some(existing) = map.get_mut(&port) {
        if existing
            .child
            .try_wait()
            .map_err(|e| e.to_string())?
            .is_none()
        {
            return Err("Port sudah digunakan.".into());
        }
    }
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut info = args.clone();
    info["pid"] = json!(child.id());
    map.insert(
        port,
        Tunnel {
            child,
            info: info.clone(),
        },
    );
    Ok(json!({"status":"starting","tunnel":info}))
}

fn database(path: &str, args: &Value) -> Result<Value, String> {
    let file = Path::new(path);
    if !file.is_absolute() || !file.is_file() {
        return Err("Pilih file SQLite dengan path absolut.".into());
    }
    let file = file.canonicalize().map_err(|e| e.to_string())?;
    if file.starts_with(profile::config_dir()) || file.file_name().is_some_and(|s| s == "vanta.db")
    {
        return Err("Database internal Vanta tidak diizinkan.".into());
    }
    sqlite(&file, args).map_err(|e| e.to_string())
}

fn sqlite(path: &Path, args: &Value) -> rusqlite::Result<Value> {
    use rusqlite::{
        fallible_iterator::FallibleIterator,
        hooks::{AuthAction, AuthContext, Authorization},
        limits::Limit,
        types::ValueRef,
        Batch, Connection, OpenFlags,
    };
    let write = args["write"] == true;
    let conn = Connection::open_with_flags(
        path,
        if write {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        },
    )?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1024 * 1024)?;
    conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    conn.execute_batch("PRAGMA trusted_schema=OFF;")?;
    let start = Instant::now();
    conn.progress_handler(
        10000,
        Some(move || start.elapsed() > Duration::from_secs(10)),
    );
    conn.authorizer(Some(|ctx: AuthContext<'_>| match ctx.action {
        AuthAction::Attach { .. }
        | AuthAction::Detach { .. }
        | AuthAction::Pragma { .. }
        | AuthAction::Transaction { .. }
        | AuthAction::Savepoint { .. } => Authorization::Deny,
        _ => Authorization::Allow,
    }));
    let Some(sql) = args["sql"].as_str() else {
        let count: i64 = conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0))?;
        return Ok(json!({"connected":true,"schema_objects":count}));
    };
    let mut batch = Batch::new(&conn, sql);
    let mut stmt = batch.next()?.ok_or(rusqlite::Error::InvalidQuery)?;
    if batch.next()?.is_some() {
        return Err(rusqlite::Error::MultipleStatement);
    }
    if !write && !stmt.readonly() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let columns = stmt.column_names();
    let mut result = json!({"columns":columns});
    let count = stmt.column_count();
    let mut rows = stmt.query([])?;
    let mut data = Vec::new();
    let mut size = 0;
    while let Some(row) = rows.next()? {
        if data.len() >= 200 || size >= 128 * 1024 {
            result["truncated"] = json!(true);
            if !write {
                break;
            }
            continue;
        }
        let mut values = Vec::new();
        for i in 0..count {
            let value = match row.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(x) => json!(x),
                ValueRef::Real(x) => json!(x),
                ValueRef::Text(x) if x.len() <= 32768 => json!(String::from_utf8_lossy(x)),
                ValueRef::Text(x) | ValueRef::Blob(x) => json!({"bytes":x.len(),"omitted":true}),
            };
            size += value.to_string().len();
            values.push(value);
        }
        data.push(values);
    }
    result["rows"] = json!(data);
    result["changes"] = json!(conn.changes());
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_read_write_and_limits() {
        let file = std::env::temp_dir().join(format!("vanta-mcp-{}.sqlite", uuid::Uuid::new_v4()));
        rusqlite::Connection::open(&file)
            .unwrap()
            .execute_batch("CREATE TABLE items(name TEXT)")
            .unwrap();
        let path = file.to_str().unwrap();
        assert_eq!(database(path, &json!({})).unwrap()["connected"], true);
        let insert = "INSERT INTO items VALUES ('sample')";
        assert!(database(path, &json!({"sql":insert})).is_err());
        assert_eq!(
            database(path, &json!({"sql":insert,"write":true})).unwrap()["changes"],
            1
        );
        for sql in [
            "ATTACH ':memory:' AS other",
            "DELETE FROM items; SELECT 1",
            "PRAGMA writable_schema=ON",
        ] {
            assert!(database(path, &json!({"sql":sql,"write":true})).is_err());
        }
        let result = database(path, &json!({"sql":"SELECT * FROM items"})).unwrap();
        assert_eq!(result["rows"], json!([["sample"]]));
        let rows=database(path,&json!({"sql":"WITH RECURSIVE t(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM t) SELECT x FROM t"})).unwrap();
        assert_eq!(rows["rows"].as_array().unwrap().len(), 200);
        assert_eq!(rows["truncated"], true);
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn forwarding_is_loopback_only() {
        let spec = |host: &str| forward_spec(&json!({"local_port":5555,"host":host,"port":22}));
        assert_eq!(
            spec("db.internal").unwrap(),
            "127.0.0.1:5555:db.internal:22"
        );
        assert_eq!(spec("::1").unwrap(), "127.0.0.1:5555:[::1]:22");
        assert!(spec("host:1234").is_err());
        assert!(spec("/tmp/socket").is_err());
    }
}
