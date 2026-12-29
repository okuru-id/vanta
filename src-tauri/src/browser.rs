//! Browser di dalam aplikasi (halaman Agent): proxy HTTP lokal ke server frontend yang sedang
//! dikembangkan (mis. localhost:5173). Halaman HTML disisipi skrip `browser_picker.js` agar
//! elemen bisa dipilih dan dikirim ke UI lewat `postMessage`; selain HTML (aset, WebSocket HMR)
//! diteruskan apa adanya. Hanya untuk http ke alamat lokal.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;

const PICKER: &str = include_str!("browser_picker.js");
/// Library pratinjau elemen (DOM → SVG), dipakai picker lewat `window.__vantaShot`.
const SHOT: &str = include_str!("modern_screenshot.js");
/// fetch/XHR ke alamat lokal lain (mis. API di localhost:8000) lewat `/__vanta/fwd/` di proxy ini.
/// Tanpa ini origin halaman (`localhost:<port proxy>`) ditolak CORS oleh backend.
const FETCH: &str = r#"(()=>{const H=['localhost','127.0.0.1','0.0.0.0','[::1]'];const fix=u=>{try{const x=new URL(u,location.href);if(x.protocol==='http:'&&H.includes(x.hostname)&&x.origin!==location.origin&&H.includes(location.hostname))return location.origin+'/__vanta/fwd/'+x.hostname+':'+(x.port||80)+x.pathname+x.search+x.hash}catch{}return u};const f=window.fetch;window.fetch=function(i,o){if(i instanceof Request){const u=fix(i.url);if(u!==i.url)i=new Request(u,i)}else if(i!=null)i=fix(String(i));return f.call(this,i,o)};const op=XMLHttpRequest.prototype.open;XMLHttpRequest.prototype.open=function(m,u,...r){return op.call(this,m,fix(String(u)),...r)}})();"#;

/// Satu proxy (port) per origin tujuan, jadi tiap tab browser bisa membuka situs yang berbeda.
static PROXIES: OnceLock<Mutex<HashMap<String, u16>>> = OnceLock::new();

const LOCAL_HOSTS: [&str; 4] = ["localhost", "127.0.0.1", "0.0.0.0", "[::1]"];

/// Buka (atau pakai lagi) proxy untuk `target`: origin `http(s)://host[:port]`, atau `host:port`
/// (= http). Hasilnya port proxy di 127.0.0.1. UI membukanya lewat `localhost:<port>` supaya
/// cookie `Domain=localhost` tetap berlaku. Alamat lokal http diteruskan apa adanya (termasuk
/// WebSocket HMR); alamat lain diambil lewat HTTP client (`serve_remote`).
#[tauri::command]
pub fn browser_proxy(target: String) -> Result<u16, String> {
    let target = target.trim().trim_end_matches('/');
    let origin = if target.contains("://") { target.to_string() } else { format!("http://{target}") };
    let (scheme, auth) = origin.split_once("://").ok_or("Alamat tidak valid.")?;
    if !matches!(scheme, "http" | "https") || auth.is_empty() || auth.contains(['/', '?', '#', '@']) {
        return Err("Alamat tidak valid.".into());
    }
    let host = auth.rsplit_once(':').filter(|(_, p)| !p.ends_with(']')).map_or(auth, |(h, _)| h);
    // Alamat lokal http: `host:port` untuk koneksi TCP langsung.
    let local = (scheme == "http" && LOCAL_HOSTS.contains(&host))
        .then(|| if auth == host { format!("{host}:80") } else { auth.to_string() });
    let key = local.clone().unwrap_or_else(|| origin.clone());
    let mut proxies = PROXIES.get_or_init(Default::default).lock().unwrap();
    if let Some(port) = proxies.get(&key) {
        return Ok(*port);
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let target = Arc::new(key.clone());
    thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let (target, remote) = (target.clone(), local.is_none());
            thread::spawn(move || {
                let _ = if remote { serve_remote(client, &target) } else { serve(client, &target) };
            });
        }
    });
    proxies.insert(key, port);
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

/// Path dari URL http ke alamat lokal (`port` = harus port ini), mis. `http://localhost:3000/a?b`
/// → `/a?b`. `None` bila bukan alamat lokal atau port-nya lain.
fn local_path(url: &str, port: Option<&str>) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let (auth, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (host, p) = auth.rsplit_once(':').filter(|(_, p)| !p.ends_with(']')).unwrap_or((auth, "80"));
    if !matches!(host, "localhost" | "127.0.0.1" | "0.0.0.0" | "[::1]") || port.is_some_and(|x| x != p) {
        return None;
    }
    Some(if path.starts_with('/') { path.into() } else { format!("/{path}") })
}

/// Permintaan `/__vanta/fwd/host:port/path` → (`host:port`, permintaan yang sama ke `/path`).
/// Skrip halaman (`FETCH`) mengirim panggilan ke port lokal lain (mis. API backend di :8000) lewat
/// sini, supaya tetap satu origin dengan halaman dan tidak ditolak CORS.
fn forwarded(head: &str) -> Option<(String, String)> {
    let (line, rest) = head.split_once("\r\n")?;
    let mut parts = line.splitn(3, ' ');
    let (method, path, version) = (parts.next()?, parts.next()?, parts.next()?);
    let path = path.strip_prefix("/__vanta/fwd/")?;
    let (auth, path) = path.split_at(path.find(['/', '?']).unwrap_or(path.len()));
    if !LOCAL_HOSTS.contains(&auth.rsplit_once(':')?.0) {
        return None;
    }
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    Some((auth.to_string(), format!("{method} {path} {version}\r\n{rest}")))
}

fn serve(mut client: TcpStream, target: &str) -> std::io::Result<()> {
    let (head, early) = read_head(&mut client)?;
    // Origin/Referer tetap origin halaman (`target`), walau permintaan diteruskan ke port lain.
    let (upstream_target, head, prefix) = match forwarded(&head) {
        Some((up, head)) => (up.clone(), head, format!("/__vanta/fwd/{up}")),
        None => (target.to_string(), head, String::new()),
    };
    let upgrade = header(&head, "upgrade").is_some();
    let get = head.starts_with("GET ");
    // Server dev (Next.js: resource /_next, HMR, server actions) hanya menerima Origin/Referer dari
    // dirinya sendiri, jadi keduanya ditulis seolah halaman dibuka langsung di `target`.
    let origin = format!("http://{target}");
    let mut extra = vec![format!("Host: {upstream_target}")];
    if header(&head, "origin").is_some() {
        extra.push(format!("Origin: {origin}"));
    }
    if let Some(r) = header(&head, "referer") {
        extra.push(match local_path(r, None) {
            Some(path) => format!("Referer: {origin}{path}"),
            None => format!("Referer: {r}"),
        });
    }
    // Satu permintaan per koneksi (tanpa keep-alive) dan tanpa kompresi, supaya HTML bisa diubah.
    let request = if upgrade {
        rewrite(&head, &["host", "origin", "referer"], &extra)
    } else {
        extra.push("Connection: close".into());
        rewrite(&head, &["host", "origin", "referer", "accept-encoding", "connection"], &extra)
    };
    let mut upstream = TcpStream::connect(upstream_target.replace("localhost", "127.0.0.1"))?;
    upstream.write_all(request.as_bytes())?;
    upstream.write_all(&early)?;
    if upgrade {
        pipe(client, upstream);
        return Ok(());
    }
    // Body permintaan (POST, dll.) dikirim terus selagi header jawaban dibaca.
    if !get {
        if let (Ok(mut c), Ok(mut u)) = (client.try_clone(), upstream.try_clone()) {
            thread::spawn(move || {
                let _ = std::io::copy(&mut c, &mut u);
            });
        }
    }

    let (mut resp, mut body) = read_head(&mut upstream)?;
    // Redirect ke `target` tetap di dalam proxy.
    let port = upstream_target.rsplit_once(':').map_or("80", |(_, p)| p);
    if let Some(path) = header(&resp, "location").and_then(|l| local_path(l, Some(port))) {
        resp = rewrite(&resp, &["location"], &[format!("Location: {prefix}{path}")]);
    }
    let html = get && header(&resp, "content-type").is_some_and(|t| t.contains("text/html"));
    if !html {
        client.write_all(resp.as_bytes())?;
        client.write_all(&body)?;
        let _ = std::io::copy(&mut upstream, &mut client);
        let _ = client.shutdown(std::net::Shutdown::Both);
        return Ok(());
    }
    upstream.read_to_end(&mut body)?;
    if header(&resp, "transfer-encoding").is_some_and(|t| t.contains("chunked")) {
        body = dechunk(&body);
    }
    let page = inject(&String::from_utf8_lossy(&body));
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

/// Sisipkan skrip pemilih elemen (dan library pratinjaunya) di awal `<head>`.
fn inject(text: &str) -> String {
    let script = format!(
        "<script>{FETCH}\n(()=>{{var module={{exports:{{}}}},exports=module.exports;{SHOT}\nwindow.__vantaShot=module.exports}})();\n{PICKER}</script>"
    );
    match text.find("<head>").or_else(|| text.find("<head ")) {
        Some(i) => {
            let at = text[i..].find('>').map_or(0, |j| i + j + 1);
            format!("{}{script}{}", &text[..at], &text[at..])
        }
        None => format!("{script}{text}"),
    }
}

fn http() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let _ = rustls::crypto::ring::default_provider().install_default();
            // Redirect tidak diikuti: browser yang mengikutinya, supaya URL dan cookie tetap benar.
            reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// Cookie situs internet disimpan untuk `localhost`: tanpa `Domain`/`Secure` (halaman proxy http).
fn local_cookie(cookie: &str) -> String {
    cookie
        .split(';')
        .map(str::trim)
        .filter(|a| {
            let a = a.to_ascii_lowercase();
            !(a.starts_with("domain=") || a == "secure" || a == "partitioned")
        })
        .map(|a| if a.eq_ignore_ascii_case("samesite=none") { "SameSite=Lax" } else { a })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Path dari URL absolut ke `origin`, mis. `https://a.com/x` → `/x`.
fn same_site_path(url: &str, origin: &str) -> Option<String> {
    let rest = url.strip_prefix(origin)?;
    match rest.chars().next() {
        None => Some("/".into()),
        Some('/') => Some(rest.into()),
        Some('?' | '#') => Some(format!("/{rest}")),
        _ => None,
    }
}

/// Redirect tetap di dalam proxy: ke situs yang sama menjadi path, ke situs lain (mis.
/// google.com → www.google.com) lewat proxy untuk situs itu. Kalau tidak, iframe membuka situs
/// aslinya dan biasanya diblokir (X-Frame-Options).
fn proxied_location(url: &str, origin: &str) -> String {
    if let Some(path) = same_site_path(url, origin) {
        return path;
    }
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return url.into() };
    let other = &url[..url.len() - rest.len() + rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    match (browser_proxy(other.into()), same_site_path(url, other)) {
        (Ok(port), Some(path)) => format!("http://localhost:{port}{path}"),
        _ => url.into(),
    }
}

/// Situs internet (http/https) lewat HTTP client: satu permintaan per koneksi, tanpa WebSocket.
/// URL absolut ke situs itu (redirect dan tautan di HTML) diubah ke path di proxy.
fn serve_remote(mut client: TcpStream, origin: &str) -> std::io::Result<()> {
    let (head, mut body) = read_head(&mut client)?;
    let len = header(&head, "content-length").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let mut chunk = [0u8; 8192];
    while body.len() < len {
        let n = client.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (method, path) = (first.next().unwrap_or("GET"), first.next().unwrap_or("/"));
    let get = method == "GET";
    let result = (|| -> Result<reqwest::Response, String> {
        let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let mut req = http()?.request(method, format!("{origin}{path}")).body(body);
        for line in head.lines().skip(1) {
            let Some((k, v)) = line.split_once(':') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k.to_ascii_lowercase().as_str() {
                "host" | "connection" | "keep-alive" | "proxy-connection" | "upgrade" | "te" | "transfer-encoding"
                | "content-length" | "accept-encoding" => {}
                "origin" => req = req.header(k, origin),
                "referer" => req = req.header(k, local_path(v, None).map_or(v.to_string(), |p| format!("{origin}{p}"))),
                _ => req = req.header(k, v),
            }
        }
        tauri::async_runtime::block_on(req.send()).map_err(|e| e.to_string())
    })();
    let mut resp = match result {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("Vanta tidak bisa membuka {origin}{path}: {e}");
            let out = format!("HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}", msg.len());
            return client.write_all(out.as_bytes());
        }
    };
    let status = resp.status();
    let html = get && resp.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|t| t.contains("text/html"));
    let mut out = format!("HTTP/1.1 {} {}\r\n", status.as_u16(), status.canonical_reason().unwrap_or(""));
    for (k, v) in resp.headers() {
        let Ok(v) = v.to_str() else { continue };
        match k.as_str() {
            "connection" | "keep-alive" | "transfer-encoding" | "x-frame-options" | "content-security-policy"
            | "strict-transport-security" | "alt-svc" => continue,
            "content-length" if html => continue,
            "location" => out += &format!("location: {}\r\n", proxied_location(v, origin)),
            "set-cookie" => out += &format!("set-cookie: {}\r\n", local_cookie(v)),
            _ => out += &format!("{k}: {v}\r\n"),
        }
    }
    out += "connection: close\r\n";
    if html {
        let bytes = tauri::async_runtime::block_on(resp.bytes()).unwrap_or_default();
        // Tautan absolut ke situs yang sama dijadikan path, supaya tetap terbuka di proxy.
        let text = String::from_utf8_lossy(&bytes).replace(&format!("{origin}/"), "/");
        let page = inject(&text);
        out += &format!("content-length: {}\r\n\r\n", page.len());
        client.write_all(out.as_bytes())?;
        return client.write_all(page.as_bytes());
    }
    client.write_all(format!("{out}\r\n").as_bytes())?;
    while let Ok(Some(bytes)) = tauri::async_runtime::block_on(resp.chunk()) {
        client.write_all(&bytes)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// MCP stdio: satu bridge per sesi ACP meneruskan JSON-RPC ke aplikasi utama.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::sync::mpsc::{channel, Sender};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use crate::mcp_workspace::Service;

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

/// Detail koneksi TCP MCP untuk jembatan khusus (mis. ekstensi Pi).
pub fn mcp_endpoint(scope: &str, thread: Option<&str>) -> Option<(u16, String, String)> {
    let (port, secret) = MCP.get()?;
    Some((*port, secret.clone(), json!([scope, thread]).to_string()))
}

/// Daftar `mcpServers` untuk `session/new` ACP; kosong bila socket gagal dibuka.
pub fn mcp_servers(scope: &str, thread: Option<&str>) -> Value {
    let (Some((port, secret, context)), Ok(exe)) = (mcp_endpoint(scope, thread), crate::platform::self_exe()) else {
        return json!([]);
    };
    json!([{
        "name": "vanta",
        "command": exe.to_string_lossy(),
        "args": ["--mcp-stdio", &port.to_string(), secret, context],
        "env": []
    }])
}

#[derive(Clone, Copy)]
enum McpTarget<'a> {
    Browser(&'a str),
    Studio(&'a str),
    Tasks(&'a str),
    Orchestrator,
    Resources,
    Vpn,
    Workspace(Service),
}

impl McpTarget<'_> {
    fn catalog(self) -> (&'static str, &'static str, Value) {
        match self {
            Self::Browser(_) => ("vanta-browser", INSTRUCTIONS, tools()),
            Self::Studio(_) => (
                "vanta-studio",
                "Edit only the page bound to the current Studio AI prompt.",
                serde_json::from_str(include_str!("../../ui/src/lib/studioTools.json")).expect("Studio tool catalog"),
            ),
            Self::Tasks(_) => ("vanta-tasks", crate::task::INSTRUCTIONS, crate::task::tools()),
            Self::Orchestrator => ("vanta-orchestrator", crate::orchestrator::INSTRUCTIONS, crate::orchestrator::tools()),
            Self::Resources => ("vanta-resources", crate::resource_usage::INSTRUCTIONS, crate::resource_usage::tools()),
            Self::Vpn => ("vanta-vpn", crate::mcp_vpn::INSTRUCTIONS, crate::mcp_vpn::tools()),
            Self::Workspace(service) => (service.name(), service.instructions(), service.tools()),
        }
    }

    fn call(self, app: &AppHandle, tools: &Value, tool: &str, args: Value) -> Value {
        match self {
            Self::Browser(thread) => call_tool(app, thread, tool, args),
            Self::Studio(thread) => {
                if let Err(error) = crate::db::require_unlocked() {
                    return format_mcp_tool_result(Err(error));
                }
                if !args.is_object() || args.to_string().len() > 128 * 1024 {
                    return format_mcp_tool_result(Err("Invalid Studio request or payload over 128 KiB.".into()));
                }
                let expires = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default().as_millis() as u64 + 40000;
                ask_ui(app, "studio-tool", json!({
                    "threadId": thread, "name": tool, "args": args, "expires": expires
                }))
            }
            Self::Tasks(scope) => crate::task::call_tool(app, scope, tool, &args),
            Self::Orchestrator => crate::orchestrator::call_tool(app, tool, args),
            Self::Resources => crate::resource_usage::call_tool(app, tool, args),
            Self::Vpn => crate::mcp_vpn::call_tool(app, tool, &args),
            Self::Workspace(service) => service.call(app, tools, tool, &args),
        }
    }
}

fn session_targets<'a>(scope: &'a str, thread: Option<&'a str>) -> Vec<McpTarget<'a>> {
    let mut targets = vec![McpTarget::Tasks(scope), McpTarget::Orchestrator, McpTarget::Resources, McpTarget::Vpn];
    targets.extend(Service::ALL.map(McpTarget::Workspace));
    targets.extend(thread.map(McpTarget::Studio));
    targets.extend(thread.map(McpTarget::Browser));
    targets
}

pub fn run_mcp_bridge(port: Option<&String>, secret: Option<&String>, context: Option<&String>) -> i32 {
    let (Some(secret), Some(context)) = (secret, context) else { return 2 };
    relay_stdio(port, &format!("stdio\t{secret}\t{context}"))
}

pub fn run_browser_bridge(port: Option<&String>, secret: Option<&String>, thread: Option<&String>) -> i32 {
    let Some(thread) = thread else { return 2 };
    bridge(port, secret, McpTarget::Browser(thread))
}

pub fn run_task_bridge(port: Option<&String>, secret: Option<&String>, scope: Option<&String>) -> i32 {
    let Some(scope) = scope else { return 2 };
    bridge(port, secret, McpTarget::Tasks(scope))
}

pub fn run_orchestrator_bridge(port: Option<&String>, secret: Option<&String>) -> i32 {
    bridge(port, secret, McpTarget::Orchestrator)
}

pub fn run_resources_bridge(port: Option<&String>, secret: Option<&String>) -> i32 {
    bridge(port, secret, McpTarget::Resources)
}

pub fn run_vpn_bridge(port: Option<&String>, secret: Option<&String>) -> i32 {
    bridge(port, secret, McpTarget::Vpn)
}

pub fn run_workspace_bridge(flag: &str, port: Option<&String>, secret: Option<&String>) -> i32 {
    let Some(service) = Service::from_flag(flag) else { return 2 };
    bridge(port, secret, McpTarget::Workspace(service))
}

fn bridge(port: Option<&String>, secret: Option<&String>, target: McpTarget<'_>) -> i32 {
    let (Some(port), Some(secret)) = (port, secret) else { return 2 };
    let hello = match target {
        McpTarget::Studio(_) => return 2, // Only exposed through a thread's consolidated ACP server.
        McpTarget::Browser(thread) => format!("browser\t{secret}\t{thread}"),
        McpTarget::Tasks(scope) => format!("{secret}\t{scope}"),
        McpTarget::Orchestrator => format!("orchestrator\t{secret}"),
        McpTarget::Resources => format!("resources\t{secret}"),
        McpTarget::Workspace(service) => format!("{}\t{secret}", service.flag()),
        McpTarget::Vpn => format!("vpn\t{secret}"),
    };
    relay_stdio(Some(port), &hello)
}

fn relay_stdio(port: Option<&String>, hello: &str) -> i32 {
    let Some(port) = port else { return 2 };
    let Ok(mut socket) = TcpStream::connect(format!("127.0.0.1:{port}")) else {
        eprintln!("Vanta tidak berjalan.");
        return 1;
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

// Some clients append the server instructions to every tool description.
const SESSION_INSTRUCTIONS: &str = "Vanta: ubah data atau koneksi hanya atas permintaan pengguna. Isi kredensial di Vanta, jangan minta lewat chat. Delegasi perlu persetujuan pengguna.";

fn mcp_session(stream: TcpStream, app: &AppHandle, secret: &str) -> std::io::Result<()> {
    let mut out = stream.try_clone()?;
    let mut lines = BufReader::new(stream).lines();
    let hello = lines.next().transpose()?.unwrap_or_default();
    let context;
    let (name, instructions, targets) = if let Some(rest) = hello.strip_prefix("stdio\t") {
        let Some((given, encoded)) = rest.split_once('\t') else { return Ok(()) };
        if given != secret {
            return Ok(());
        }
        let Ok(decoded) = serde_json::from_str::<(String, Option<String>)>(encoded) else { return Ok(()) };
        context = decoded;
        ("vanta", SESSION_INSTRUCTIONS, session_targets(&context.0, context.1.as_deref()))
    } else {
        let (given, target) = match hello.split_once('\t') {
            Some(("browser", rest)) => {
                let Some((token, thread)) = rest.split_once('\t') else { return Ok(()) };
                (token, McpTarget::Browser(thread))
            }
            Some(("orchestrator", token)) => (token, McpTarget::Orchestrator),
            Some(("resources", token)) => (token, McpTarget::Resources),
            Some(("vpn", token)) => (token, McpTarget::Vpn),
            Some((flag, token)) if flag.starts_with("--mcp-") => {
                let Some(service) = Service::from_flag(flag) else { return Ok(()) };
                (token, McpTarget::Workspace(service))
            }
            Some((token, scope)) => (token, McpTarget::Tasks(scope)),
            None => return Ok(()),
        };
        if given != secret {
            return Ok(());
        }
        let (name, instructions, _) = target.catalog();
        (name, instructions, vec![target])
    };
    let catalogs: Vec<_> = targets.into_iter().map(|target| (target, target.catalog())).collect();
    let mut routes = HashMap::new();
    let mut tools = Vec::new();
    for (target, (_, _, catalog)) in &catalogs {
        for tool in catalog.as_array().into_iter().flatten() {
            if let Some(name) = tool["name"].as_str() {
                routes.insert(name, (*target, catalog));
                tools.push(tool);
            }
        }
    }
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
                let route = routes.get(tool);
                let response = match route {
                    Some((target, catalog)) => target.call(app, catalog, tool, args),
                    None => json!({ "content": [{ "type": "text", "text": "Tool MCP tidak dikenal." }], "isError": true }),
                };
                let (level, detail) = if response["isError"] == true {
                    (crate::activity_log::Level::Error, "failed")
                } else {
                    (crate::activity_log::Level::Info, "completed")
                };
                if !matches!((tool, level), ("task_list" | "browser_status" | "browser_selected", crate::activity_log::Level::Info)) {
                    crate::activity_log::record(app, level, "mcp", if route.is_some() { tool } else { "unknown_tool" }, detail, "");
                }
                Ok(response)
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

const INSTRUCTIONS: &str = "Browser bawaan Vanta untuk thread ini (situs lokal maupun publik). Alur: browser_navigate, lalu browser_click/type/select dengan ref @eN. navigate, click, select, press, wait, dan type+submit sudah menunggu halaman tenang dan mengembalikan isi terbaru beserta ref-nya, jadi jangan panggil browser_snapshot, browser_wait, atau browser_screenshot setelahnya. Pakai browser_screenshot hanya untuk memeriksa tampilan visual.";

fn tools() -> Value {
    let obj = |props: Value, required: &[&str]| json!({ "type": "object", "properties": props, "required": required });
    json!([
        { "name": "browser_navigate", "description": "Buka URL lokal (http://localhost:PORT/...) atau situs publik (https://...) di browser Vanta; panel browser dibuka bila tertutup. Hasil: isi halaman beserta ref @eN, tidak perlu snapshot lagi.",
          "inputSchema": obj(json!({ "url": { "type": "string" } }), &["url"]) },
        { "name": "browser_status", "description": "URL, judul, ukuran viewport, dan ringkasan error console/network halaman yang sedang terbuka.", "inputSchema": obj(json!({}), &[]) },
        { "name": "browser_snapshot", "description": "Baca halaman sebagai teks berurutan: judul, isi, dan kontrol dengan ref (@e1 [button] \"Simpan\"). Bila dialog terbuka, hanya isi dialog. Ref tetap berlaku selama elemennya ada. selector membatasi ke satu bagian.",
          "inputSchema": obj(json!({ "selector": { "type": "string" }, "interactiveOnly": { "type": "boolean" }, "maxText": { "type": "integer" } }), &[]) },
        { "name": "browser_html", "description": "outerHTML elemen (ref @eN atau selector CSS) atau seluruh body bila kosong; dipotong 20.000 karakter.",
          "inputSchema": obj(json!({ "selector": { "type": "string" } }), &[]) },
        { "name": "browser_click", "description": "Klik elemen (ref @e1 atau selector CSS), tunggu halaman tenang, lalu kembalikan isi terbaru beserta ref.", "inputSchema": obj(json!({ "selector": { "type": "string" } }), &["selector"]) },
        { "name": "browser_hover", "description": "Arahkan kursor (hover) ke elemen berdasarkan ref (@e1) atau selector CSS.", "inputSchema": obj(json!({ "selector": { "type": "string" } }), &["selector"]) },
        { "name": "browser_type", "description": "Isi input/textarea (ref @e1 atau selector CSS) dengan teks; clear=false untuk menambah tanpa menghapus; submit=true mengirim form dan mengembalikan isi terbaru.",
          "inputSchema": obj(json!({ "selector": { "type": "string" }, "text": { "type": "string" }, "submit": { "type": "boolean" }, "clear": { "type": "boolean" } }), &["selector", "text"]) },
        { "name": "browser_select", "description": "Pilih opsi pada elemen <select> (ref @e1 atau selector CSS) berdasarkan value atau teks label; mengembalikan isi terbaru.",
          "inputSchema": obj(json!({ "selector": { "type": "string" }, "value": { "type": "string" } }), &["selector", "value"]) },
        { "name": "browser_press", "description": "Tekan tombol keyboard (Enter, Escape, Tab, ArrowDown, dll.) pada elemen aktif atau target (ref @e1 / selector CSS); mengembalikan isi terbaru.",
          "inputSchema": obj(json!({ "key": { "type": "string" }, "selector": { "type": "string" } }), &["key"]) },
        { "name": "browser_scroll", "description": "Gulir halaman (direction: up/down/left/right/top/bottom, amount piksel) atau gulir hingga elemen (ref @e1 / selector CSS) terlihat.",
          "inputSchema": obj(json!({ "direction": { "type": "string", "enum": ["up", "down", "left", "right", "top", "bottom"] }, "amount": { "type": "integer" }, "selector": { "type": "string" } }), &[]) },
        { "name": "browser_wait", "description": "Tunggu hingga elemen (ref @e1 / selector CSS) terlihat atau teks tertentu muncul di halaman (default 10 detik, maks 30 detik); mengembalikan isi terbaru.",
          "inputSchema": obj(json!({ "selector": { "type": "string" }, "text": { "type": "string" }, "timeoutMs": { "type": "integer" } }), &[]) },
        { "name": "browser_console", "description": "Baca log console (error, warn, info, log, uncaught exception, unhandled rejection) yang tertangkap sejak halaman dimuat.",
          "inputSchema": obj(json!({ "level": { "type": "string", "enum": ["all", "error", "warn", "info", "log"] }, "limit": { "type": "integer" }, "clear": { "type": "boolean" } }), &[]) },
        { "name": "browser_network", "description": "Baca daftar request fetch/XHR beserta status HTTP dan durasinya; failedOnly=true hanya menampilkan error/4xx/5xx.",
          "inputSchema": obj(json!({ "failedOnly": { "type": "boolean" }, "limit": { "type": "integer" }, "clear": { "type": "boolean" } }), &[]) },
        { "name": "browser_screenshot", "description": "Gambar viewport (atau elemen / fullPage=true) beserta isi teks dan ref-nya. Hanya untuk memeriksa tampilan; untuk membaca atau mengoperasikan halaman cukup browser_snapshot.",
          "inputSchema": obj(json!({ "selector": { "type": "string" }, "fullPage": { "type": "boolean" } }), &[]) },
        { "name": "browser_viewport", "description": "Ubah mode ukuran layar responsif browser (preset: fit/desktop, tablet, mobile, atau lebar/tinggi kustom).",
          "inputSchema": obj(json!({ "preset": { "type": "string", "enum": ["fit", "desktop", "tablet", "mobile"] }, "width": { "type": "integer" }, "height": { "type": "integer" } }), &[]) },
        { "name": "browser_eval", "description": "Jalankan ekspresi JavaScript di halaman; hasilnya (boleh Promise) dikembalikan sebagai JSON.",
          "inputSchema": obj(json!({ "expression": { "type": "string" } }), &["expression"]) },
        { "name": "browser_reload", "description": "Muat ulang halaman.", "inputSchema": obj(json!({}), &[]) },
        { "name": "browser_selected", "description": "Baca elemen yang dipilih pengguna di browser thread ini (selector, teks, html, style).",
          "inputSchema": obj(json!({}), &[]) },
    ])
}

fn format_mcp_tool_result(result: Result<Value, String>) -> Value {
    match result {
        Ok(v) => {
            if let Some(img) = v.get("__mcp_image").and_then(Value::as_object) {
                if let (Some(data), Some(mime)) = (
                    img.get("data").and_then(Value::as_str),
                    img.get("mimeType").and_then(Value::as_str),
                ) {
                    let mut content = vec![json!({
                        "type": "image",
                        "data": data,
                        "mimeType": mime,
                    })];
                    if let Some(caption) = img.get("caption").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                        content.push(json!({ "type": "text", "text": caption }));
                    }
                    return json!({ "content": content });
                }
            }
            let text = v.as_str().map(str::to_string).unwrap_or_else(|| serde_json::to_string_pretty(&v).unwrap_or_default());
            json!({ "content": [{ "type": "text", "text": text }] })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}

fn call_tool(app: &AppHandle, thread: &str, name: &str, args: Value) -> Value {
    ask_ui(app, "browser-tool", json!({ "threadId": thread, "name": name, "args": args }))
}

/// Kirim permintaan ke UI (event `event`, payload + `id`) dan tunggu jawabannya lewat `browser_tool_result`.
pub fn ask_ui(app: &AppHandle, event: &str, mut payload: Value) -> Value {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = channel();
    pending().lock().unwrap().insert(id, tx);
    payload["id"] = json!(id);
    let sent = app.emit_to("main", event, payload);
    let result = match sent {
        Ok(()) => rx.recv_timeout(TOOL_TIMEOUT).unwrap_or_else(|_| Err("Vanta tidak menjawab (waktu habis).".into())),
        Err(e) => Err(e.to_string()),
    };
    pending().lock().unwrap().remove(&id);
    format_mcp_tool_result(result)
}

/// Jawaban UI untuk satu panggilan tool.
#[tauri::command]
pub fn browser_tool_result(id: u64, ok: bool, result: Value) {
    if let Some(tx) = pending().lock().unwrap().remove(&id) {
        let _ = tx.send(if ok { Ok(result) } else { Err(result.as_str().unwrap_or("Gagal").to_string()) });
    }
}

#[cfg(test)]
mod tests {
    use super::{browser_proxy, local_cookie, local_path, same_site_path};
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn consolidated_mcp_keeps_unique_tools_and_thread_scoping() {
        use super::{session_targets, McpTarget};
        use std::collections::HashSet;

        let targets = session_targets("project#thread", Some("thread"));
        assert!(super::SESSION_INSTRUCTIONS.chars().count() <= 200);
        assert!(matches!(targets[0], McpTarget::Tasks("project#thread")));
        assert!(targets.iter().any(|t| matches!(t, McpTarget::Studio("thread"))));
        assert!(matches!(targets.last(), Some(McpTarget::Browser("thread"))));
        let mut names = HashSet::new();
        for target in targets {
            let (_, instructions, tools) = target.catalog();
            assert!(!instructions.is_empty());
            for tool in tools.as_array().unwrap() {
                let name = tool["name"].as_str().unwrap().to_string();
                assert!(names.insert(name), "duplicate tool name");
            }
        }
        for name in ["studio_read", "studio_apply", "studio_screenshot", "studio_export", "studio_image", "terminal_list", "terminal_open", "terminal_read", "terminal_command", "ssh_command",
            "terminal_split", "terminal_rename", "terminal_close", "sftp_list", "sftp_upload", "sftp_download",
            "sftp_mkdir", "sftp_rename", "sftp_delete", "tunnel_open", "tunnel_list", "tunnel_close",
            "database_connect", "database_query", "settings_get", "settings_set",
            "task_list", "resource_usage", "vpn_list", "ssh_list", "ssh_ubuntu_upgrade", "ssh_ubuntu_upgrade_status", "proxy_list", "snippet_list", "vault_list", "vault_add", "vault_delete", "logs_list", "telegram_status", "telegram_send",
            "browser_status", "browser_snapshot", "browser_click", "browser_hover", "browser_type", "browser_select", "browser_press", "browser_scroll", "browser_wait", "browser_console", "browser_network", "browser_screenshot", "browser_viewport"] {
            assert!(names.contains(name), "missing {name}");
        }
        assert!(!session_targets("project", None).into_iter().any(|target| matches!(target, McpTarget::Browser(_) | McpTarget::Studio(_))));
    }

    #[test]
    fn mcp_tool_result_formats_image_and_error_blocks() {
        use super::format_mcp_tool_result;
        use serde_json::json;

        let img = format_mcp_tool_result(Ok(json!({
            "__mcp_image": {
                "data": "abc123",
                "mimeType": "image/png",
                "caption": "Viewport"
            }
        })));
        assert_eq!(img["content"][0]["type"], "image");
        assert_eq!(img["content"][0]["data"], "abc123");
        assert_eq!(img["content"][0]["mimeType"], "image/png");
        assert_eq!(img["content"][1]["type"], "text");
        assert_eq!(img["content"][1]["text"], "Viewport");

        let err = format_mcp_tool_result(Err("boom".into()));
        assert_eq!(err["isError"], true);
        assert_eq!(err["content"][0]["text"], "boom");
    }

    #[test]
    fn local_path_only_for_local_urls() {
        assert_eq!(local_path("http://localhost:3000/dashboard?a=1", Some("3000")).as_deref(), Some("/dashboard?a=1"));
        assert_eq!(local_path("http://127.0.0.1:3000", Some("3000")).as_deref(), Some("/"));
        assert_eq!(local_path("http://[::1]:3000/x", Some("3000")).as_deref(), Some("/x"));
        assert_eq!(local_path("http://localhost:4000/x", Some("3000")), None);
        assert_eq!(local_path("http://localhost:41234/auth", None).as_deref(), Some("/auth"));
        assert_eq!(local_path("https://example.com/x", None), None);
        assert_eq!(local_path("/relative", None), None);
    }

    /// POST lewat proxy: Origin/Referer jadi origin target, body sampai, Location jadi relatif.
    #[test]
    fn proxy_rewrites_origin_and_location() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = format!("localhost:{}", server.local_addr().unwrap().port());
        let port = browser_proxy(target.clone()).unwrap();
        let seen = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            while !String::from_utf8_lossy(&req).ends_with("user=a") {
                let n = s.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
            }
            let reply = format!("HTTP/1.1 303 See Other\r\nLocation: http://{}/dashboard\r\nSet-Cookie: authjs.session-token=x; Path=/; HttpOnly; SameSite=Lax\r\nContent-Length: 0\r\n\r\n", s.local_addr().unwrap());
            s.write_all(reply.replace("127.0.0.1", "localhost").as_bytes()).unwrap();
            String::from_utf8(req).unwrap()
        });
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(c, "POST /auth HTTP/1.1\r\nHost: localhost:{port}\r\nOrigin: http://localhost:{port}\r\nReferer: http://localhost:{port}/auth\r\nContent-Length: 6\r\n\r\nuser=a").unwrap();
        let mut resp = String::new();
        c.read_to_string(&mut resp).unwrap();
        let req = seen.join().unwrap();
        assert!(req.contains(&format!("Host: {target}\r\n")), "{req}");
        assert!(req.contains(&format!("Origin: http://{target}\r\n")), "{req}");
        assert!(req.contains(&format!("Referer: http://{target}/auth\r\n")), "{req}");
        assert!(resp.contains("Location: /dashboard\r\n"), "{resp}");
        assert!(resp.contains("Set-Cookie: authjs.session-token=x; Path=/; HttpOnly; SameSite=Lax"), "{resp}");
    }

    /// `/__vanta/fwd/` meneruskan ke port lokal lain (API backend) dengan Origin halaman.
    #[test]
    fn proxy_forwards_to_other_local_port() {
        let page = TcpListener::bind("127.0.0.1:0").unwrap();
        let api = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = format!("localhost:{}", page.local_addr().unwrap().port());
        let api_addr = api.local_addr().unwrap();
        let port = browser_proxy(target.clone()).unwrap();
        let seen = std::thread::spawn(move || {
            let (mut s, _) = api.accept().unwrap();
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            while !String::from_utf8_lossy(&req).contains("\r\n\r\n") {
                let n = s.read(&mut buf).unwrap();
                req.extend_from_slice(&buf[..n]);
            }
            s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n[]").unwrap();
            String::from_utf8(req).unwrap()
        });
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(c, "GET /__vanta/fwd/{api_addr}/api/users?page=1 HTTP/1.1\r\nHost: localhost:{port}\r\nOrigin: http://localhost:{port}\r\n\r\n").unwrap();
        let mut resp = String::new();
        c.read_to_string(&mut resp).unwrap();
        let req = seen.join().unwrap();
        assert!(req.starts_with("GET /api/users?page=1 HTTP/1.1\r\n"), "{req}");
        assert!(req.contains(&format!("Host: {api_addr}\r\n")), "{req}");
        assert!(req.contains(&format!("Origin: http://{target}\r\n")), "{req}");
        assert!(resp.ends_with("[]"), "{resp}");
    }

    #[test]
    fn remote_helpers() {
        assert_eq!(same_site_path("https://a.com/x?y", "https://a.com").as_deref(), Some("/x?y"));
        assert_eq!(same_site_path("https://a.com", "https://a.com").as_deref(), Some("/"));
        assert_eq!(same_site_path("https://a.com.evil/x", "https://a.com"), None);
        assert_eq!(local_cookie("sid=1; Domain=.a.com; Path=/; Secure; HttpOnly; SameSite=None"), "sid=1; Path=/; HttpOnly; SameSite=Lax");
    }

    /// Situs internet lewat proxy: HTML disisipi skrip picker. Butuh internet, jadi tidak otomatis.
    #[test]
    #[ignore]
    fn proxy_opens_internet_site() {
        let port = browser_proxy("https://example.com".into()).unwrap();
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(c, "GET / HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n").unwrap();
        let mut resp = String::new();
        c.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200"), "{resp}");
        assert!(resp.contains("__vantaPicker") && resp.contains("Example Domain"), "{resp}");
    }

    /// Redirect ke situs lain (google.com → www.google.com) tetap lewat proxy. Butuh internet.
    #[test]
    #[ignore]
    fn proxy_keeps_cross_site_redirect() {
        let port = browser_proxy("https://google.com".into()).unwrap();
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(c, "GET / HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n").unwrap();
        let mut resp = String::new();
        c.read_to_string(&mut resp).unwrap();
        assert!(resp.contains("location: http://localhost:"), "{}", &resp[..resp.len().min(600)]);
    }
}
