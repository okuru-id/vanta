//! Browser di dalam aplikasi (halaman Agent): proxy HTTP lokal ke server frontend yang sedang
//! dikembangkan (mis. localhost:5173). Halaman HTML disisipi skrip `browser_picker.js` agar
//! elemen bisa dipilih dan dikirim ke UI lewat `postMessage`; selain HTML (aset, WebSocket HMR)
//! diteruskan apa adanya. Hanya untuk http ke alamat lokal.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

const PICKER: &str = include_str!("browser_picker.js");
/// Library pratinjau elemen (DOM → SVG), dipakai picker lewat `window.__vantaShot`.
const SHOT: &str = include_str!("modern_screenshot.js");

/// Satu proxy untuk seluruh aplikasi; tujuannya bisa diganti tanpa membuka port baru.
static PROXY: OnceLock<(u16, Arc<Mutex<String>>)> = OnceLock::new();

/// Arahkan proxy ke `target` (`host:port`), hasilnya port proxy di 127.0.0.1.
#[tauri::command]
pub fn browser_proxy(target: String) -> Result<u16, String> {
    let host = target.split(':').next().unwrap_or("");
    if !matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]") {
        return Err("Hanya alamat lokal (localhost/127.0.0.1) yang didukung.".into());
    }
    if let Some((port, current)) = PROXY.get() {
        *current.lock().unwrap() = target;
        return Ok(*port);
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let current = Arc::new(Mutex::new(target));
    let shared = current.clone();
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let target = shared.lock().unwrap().clone();
            thread::spawn(move || {
                let _ = serve(client, &target);
            });
        }
    });
    let _ = PROXY.set((port, current));
    Ok(port)
}

/// Baca sampai akhir header (`\r\n\r\n`); sisanya (awal body) ikut dikembalikan.
fn read_head(stream: &mut TcpStream) -> std::io::Result<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(i + 4);
            return Ok((String::from_utf8_lossy(&buf).into_owned(), rest));
        }
        if buf.len() > 64 * 1024 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// Header tanpa nama-nama di `drop`, ditambah `extra`.
fn rewrite(head: &str, drop: &[&str], extra: &[String]) -> String {
    let mut lines = head.trim_end().lines();
    let mut out = format!("{}\r\n", lines.next().unwrap_or(""));
    for l in lines {
        let name = l.split(':').next().unwrap_or("").trim();
        if !drop.iter().any(|d| d.eq_ignore_ascii_case(name)) {
            out += l;
            out += "\r\n";
        }
    }
    for e in extra {
        out += e;
        out += "\r\n";
    }
    out + "\r\n"
}

/// Salin dua arah sampai salah satu sisi tutup (aset biasa dan WebSocket HMR).
fn pipe(mut client: TcpStream, mut upstream: TcpStream) {
    if let (Ok(mut c), Ok(mut u)) = (client.try_clone(), upstream.try_clone()) {
        thread::spawn(move || {
            let _ = std::io::copy(&mut c, &mut u);
            let _ = u.shutdown(std::net::Shutdown::Write);
        });
    }
    let _ = std::io::copy(&mut upstream, &mut client);
    let _ = client.shutdown(std::net::Shutdown::Both);
}

fn dechunk(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(i) = rest.windows(2).position(|w| w == b"\r\n") {
        let size = std::str::from_utf8(&rest[..i]).ok().and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok());
        let Some(size) = size.filter(|s| *s > 0) else { break };
        let start = i + 2;
        let end = (start + size).min(rest.len());
        out.extend_from_slice(&rest[start..end]);
        rest = rest.get(end + 2..).unwrap_or(&[]);
    }
    out
}

fn serve(mut client: TcpStream, target: &str) -> std::io::Result<()> {
    let (head, early) = read_head(&mut client)?;
    let upgrade = header(&head, "upgrade").is_some();
    let get = head.starts_with("GET ");
    // Satu permintaan per koneksi (tanpa keep-alive) dan tanpa kompresi, supaya HTML bisa diubah.
    let request = if upgrade {
        rewrite(&head, &["host"], &[format!("Host: {target}")])
    } else {
        rewrite(&head, &["host", "accept-encoding", "connection"], &[format!("Host: {target}"), "Connection: close".into()])
    };
    let mut upstream = TcpStream::connect(target.replace("localhost", "127.0.0.1"))?;
    upstream.write_all(request.as_bytes())?;
    upstream.write_all(&early)?;
    if upgrade || !get {
        pipe(client, upstream);
        return Ok(());
    }

    let (resp, mut body) = read_head(&mut upstream)?;
    let html = header(&resp, "content-type").is_some_and(|t| t.contains("text/html"));
    if !html {
        client.write_all(resp.as_bytes())?;
        client.write_all(&body)?;
        pipe(client, upstream);
        return Ok(());
    }
    upstream.read_to_end(&mut body)?;
    if header(&resp, "transfer-encoding").is_some_and(|t| t.contains("chunked")) {
        body = dechunk(&body);
    }
    let script = format!(
        "<script>(()=>{{var module={{exports:{{}}}},exports=module.exports;{SHOT}\nwindow.__vantaShot=module.exports}})();\n{PICKER}</script>"
    );
    let text = String::from_utf8_lossy(&body);
    let page = match text.find("<head>").or_else(|| text.find("<head ")) {
        Some(i) => {
            let at = text[i..].find('>').map_or(0, |j| i + j + 1);
            format!("{}{script}{}", &text[..at], &text[at..])
        }
        None => format!("{script}{text}"),
    };
    // Header yang melarang tampil di iframe atau tidak cocok lagi setelah HTML diubah, dibuang.
    let resp = rewrite(
        &resp,
        &["content-length", "transfer-encoding", "content-encoding", "x-frame-options", "content-security-policy", "connection"],
        &[format!("Content-Length: {}", page.len()), "Connection: close".into()],
    );
    client.write_all(resp.as_bytes())?;
    client.write_all(page.as_bytes())?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// MCP "vanta-browser": agent bisa membuka dan memakai browser ini lewat tool MCP. Setiap sesi ACP
// mendapat server stdio `vanta --mcp-browser <port> <token>` (lihat `mcp_servers`); proses itu
// hanya meneruskan baris JSON-RPC ke socket lokal di aplikasi utama, yang menjalankan tool-nya
// di UI (event `browser-tool`, dijawab lewat `browser_tool_result`).

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::sync::mpsc::{channel, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

static MCP: OnceLock<(u16, String)> = OnceLock::new();
static PENDING: OnceLock<Mutex<HashMap<u64, Sender<Result<Value, String>>>>> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);
const TOOL_TIMEOUT: Duration = Duration::from_secs(45);

fn pending() -> &'static Mutex<HashMap<u64, Sender<Result<Value, String>>>> {
    PENDING.get_or_init(Default::default)
}

fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..2)
        .map(|_| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// Buka socket MCP di 127.0.0.1 (dipanggil sekali saat aplikasi mulai).
pub fn start_mcp(app: AppHandle) {
    let Ok(listener) = TcpListener::bind("127.0.0.1:0") else { return };
    let Ok(addr) = listener.local_addr() else { return };
    let secret = token();
    let _ = MCP.set((addr.port(), secret.clone()));
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            let secret = secret.clone();
            thread::spawn(move || {
                let _ = mcp_session(stream, &app, &secret);
            });
        }
    });
}

/// Daftar `mcpServers` untuk `session/new` ACP; kosong bila socket gagal dibuka.
/// `scope` = scope task manager untuk server `vanta-tasks`.
pub fn mcp_servers(scope: &str) -> Value {
    let (Some((port, secret)), Ok(exe)) = (MCP.get(), std::env::current_exe()) else { return json!([]) };
    let exe = exe.to_string_lossy();
    json!([
        { "name": "vanta-browser", "command": exe, "args": ["--mcp-browser", port.to_string(), secret], "env": [] },
        { "name": "vanta-tasks", "command": exe, "args": ["--mcp-browser", port.to_string(), secret, scope], "env": [] },
        { "name": "vanta-orchestrator", "command": exe, "args": ["--mcp-orchestrator", port.to_string(), secret], "env": [] },
    ])
}

enum McpTarget<'a> {
    Browser,
    Tasks(&'a str),
    Orchestrator,
}

pub fn run_bridge(port: Option<&String>, secret: Option<&String>, scope: Option<&String>) -> i32 {
    let target = scope.map_or(McpTarget::Browser, |scope| McpTarget::Tasks(scope.as_str()));
    bridge(port, secret, target)
}

pub fn run_orchestrator_bridge(port: Option<&String>, secret: Option<&String>) -> i32 {
    bridge(port, secret, McpTarget::Orchestrator)
}

fn bridge(port: Option<&String>, secret: Option<&String>, target: McpTarget<'_>) -> i32 {
    let (Some(port), Some(secret)) = (port, secret) else { return 2 };
    let Ok(mut socket) = TcpStream::connect(format!("127.0.0.1:{port}")) else {
        eprintln!("Vanta tidak berjalan.");
        return 1;
    };
    let hello = match target {
        McpTarget::Browser => secret.clone(),
        McpTarget::Tasks(scope) => format!("{secret}\t{scope}"),
        McpTarget::Orchestrator => format!("orchestrator\t{secret}"),
    };
    if writeln!(socket, "{hello}").is_err() {
        return 1;
    }
    if let Ok(mut up) = socket.try_clone() {
        thread::spawn(move || {
            relay(&mut std::io::stdin(), &mut up);
            let _ = up.shutdown(std::net::Shutdown::Write);
        });
    }
    relay(&mut socket, &mut std::io::stdout());
    0
}

/// Salin dengan flush tiap potong (io::copy ke stdout bisa tertahan di buffer).
fn relay(from: &mut impl Read, to: &mut impl Write) {
    let mut buf = [0u8; 16 * 1024];
    while let Ok(n) = from.read(&mut buf) {
        if n == 0 || to.write_all(&buf[..n]).and_then(|_| to.flush()).is_err() {
            break;
        }
    }
}

fn mcp_session(stream: TcpStream, app: &AppHandle, secret: &str) -> std::io::Result<()> {
    let mut out = stream.try_clone()?;
    let mut lines = BufReader::new(stream).lines();
    let hello = lines.next().transpose()?.unwrap_or_default();
    let (given, target) = match hello.split_once('\t') {
        Some(("orchestrator", token)) => (token, McpTarget::Orchestrator),
        Some((token, scope)) => (token, McpTarget::Tasks(scope)),
        None => (hello.as_str(), McpTarget::Browser),
    };
    if given != secret {
        return Ok(());
    }
    let (name, instructions, tools) = match target {
        McpTarget::Browser => ("vanta-browser", INSTRUCTIONS, tools()),
        McpTarget::Tasks(_) => ("vanta-tasks", crate::task::INSTRUCTIONS, crate::task::tools()),
        McpTarget::Orchestrator => ("vanta-orchestrator", crate::orchestrator::INSTRUCTIONS, crate::orchestrator::tools()),
    };
    for line in lines {
        let Ok(msg) = serde_json::from_str::<Value>(&line?) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue }; // notifikasi: tidak dijawab
        let result = match msg["method"].as_str().unwrap_or("") {
            "initialize" => Ok(json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": name, "version": env!("CARGO_PKG_VERSION") },
                "instructions": instructions,
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools })),
            "tools/call" => {
                let tool = msg["params"]["name"].as_str().unwrap_or("");
                let args = msg["params"]["arguments"].clone();
                Ok(match target {
                    McpTarget::Browser => call_tool(app, tool, args),
                    McpTarget::Tasks(scope) => crate::task::call_tool(app, scope, tool, &args),
                    McpTarget::Orchestrator => crate::orchestrator::call_tool(app, tool, args),
                })
            }
            m => Err(json!({ "code": -32601, "message": format!("Method not found: {m}") })),
        };
        let reply = match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
            Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
        };
        writeln!(out, "{reply}")?;
    }
    Ok(())
}

const INSTRUCTIONS: &str = "Browser bawaan aplikasi Vanta yang juga dilihat user di samping chat. Pakai untuk membuka frontend lokal (http://localhost:PORT) yang sedang dikembangkan, membaca isi halaman, mengklik, mengetik, dan menjalankan JavaScript. User bisa menunjuk elemen dengan mode pilih; ambil dengan browser_selected.";

fn tools() -> Value {
    let obj = |props: Value, required: &[&str]| json!({ "type": "object", "properties": props, "required": required });
    json!([
        { "name": "browser_navigate", "description": "Buka URL lokal (http://localhost:PORT/...) di browser Vanta; panel browser dibuka bila tertutup. Hasil: url dan judul halaman.",
          "inputSchema": obj(json!({ "url": { "type": "string" } }), &["url"]) },
        { "name": "browser_status", "description": "URL dan judul halaman yang sedang terbuka di browser Vanta.", "inputSchema": obj(json!({}), &[]) },
        { "name": "browser_snapshot", "description": "Isi halaman: teks yang terlihat dan daftar elemen interaktif (tombol, tautan, input) beserta selector CSS-nya.",
          "inputSchema": obj(json!({}), &[]) },
        { "name": "browser_html", "description": "outerHTML elemen (selector CSS) atau seluruh body bila kosong; dipotong 20.000 karakter.",
          "inputSchema": obj(json!({ "selector": { "type": "string" } }), &[]) },
        { "name": "browser_click", "description": "Klik elemen berdasarkan selector CSS.", "inputSchema": obj(json!({ "selector": { "type": "string" } }), &["selector"]) },
        { "name": "browser_type", "description": "Isi input/textarea (selector CSS) dengan teks; submit=true menekan Enter / mengirim form.",
          "inputSchema": obj(json!({ "selector": { "type": "string" }, "text": { "type": "string" }, "submit": { "type": "boolean" } }), &["selector", "text"]) },
        { "name": "browser_eval", "description": "Jalankan ekspresi JavaScript di halaman; hasilnya (boleh Promise) dikembalikan sebagai JSON.",
          "inputSchema": obj(json!({ "expression": { "type": "string" } }), &["expression"]) },
        { "name": "browser_reload", "description": "Muat ulang halaman.", "inputSchema": obj(json!({}), &[]) },
        { "name": "browser_selected", "description": "Elemen terakhir yang ditunjuk user dengan mode pilih (selector, teks, html, style).",
          "inputSchema": obj(json!({}), &[]) },
    ])
}

fn call_tool(app: &AppHandle, name: &str, args: Value) -> Value {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = channel();
    pending().lock().unwrap().insert(id, tx);
    let sent = app.emit("browser-tool", json!({ "id": id, "name": name, "args": args }));
    let result = match sent {
        Ok(()) => rx.recv_timeout(TOOL_TIMEOUT).unwrap_or_else(|_| Err("Browser Vanta tidak menjawab (waktu habis).".into())),
        Err(e) => Err(e.to_string()),
    };
    pending().lock().unwrap().remove(&id);
    match result {
        Ok(v) => {
            let text = v.as_str().map(str::to_string).unwrap_or_else(|| serde_json::to_string_pretty(&v).unwrap_or_default());
            json!({ "content": [{ "type": "text", "text": text }] })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

/// Jawaban UI untuk satu panggilan tool.
#[tauri::command]
pub fn browser_tool_result(id: u64, ok: bool, result: Value) {
    if let Some(tx) = pending().lock().unwrap().remove(&id) {
        let _ = tx.send(if ok { Ok(result) } else { Err(result.as_str().unwrap_or("Gagal").to_string()) });
    }
}
