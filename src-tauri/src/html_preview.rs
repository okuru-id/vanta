//! Server loopback untuk pratinjau file HTML di Editor kode.
//! Melayani buffer HTML aktif (termasuk draf belum disimpan) dan aset web relatif
//! di dalam workspace dengan token acak per sesi.

use crate::file_editor::{io_error, preview_root, regular_options, regular_path, MAX_BYTES};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Component, Path, PathBuf},
    sync::{LazyLock, Mutex},
    thread,
    time::Duration,
};

const MAX_ASSET_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HtmlPreviewHandle {
    pub token: String,
    pub url: String,
}

struct HtmlPreviewSession {
    root: PathBuf,
    entry_rel: String,
    entry_dir_parts: Vec<String>,
    entry_path: PathBuf,
    live_html: Option<String>,
}

enum ResolvedTarget {
    LiveBytes(Vec<u8>),
    DiskFile {
        root: PathBuf,
        candidate: PathBuf,
        mime: &'static str,
    },
}

/// Token acak → sesi pratinjau HTML. Hanya workspace & file yang dibuka pengguna yang dilayani.
static SESSIONS: LazyLock<Mutex<HashMap<String, HtmlPreviewSession>>> = LazyLock::new(Default::default);
static PORT: Mutex<Option<u16>> = Mutex::new(None);

fn is_html_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

fn asset_mime(path: &Path) -> Option<&'static str> {
    Some(match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "xml" => "application/xml; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "vtt" => "text/vtt; charset=utf-8",
        "wasm" => "application/wasm",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "eot" => "application/vnd.ms-fontobject",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        _ => return None,
    })
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_value(bytes[i + 1])?;
            let lo = hex_value(bytes[i + 2])?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn parse_relative_segments(rest: &str) -> Option<Vec<String>> {
    if rest.is_empty() {
        return Some(vec!["index.html".into()]);
    }
    let trailing_slash = rest.ends_with('/');
    let body = rest.strip_suffix('/').unwrap_or(rest);
    let mut segments = Vec::new();
    if !body.is_empty() {
        for raw in body.split('/') {
            if raw.is_empty() {
                return None;
            }
            let decoded = percent_decode(raw)?;
            if decoded.is_empty()
                || decoded == "."
                || decoded == ".."
                || decoded.contains(['/', '\\', '\0'])
            {
                return None;
            }
            let mut components = Path::new(&decoded).components();
            if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
                return None;
            }
            segments.push(decoded);
        }
    }
    if trailing_slash {
        segments.push("index.html".into());
    }
    if segments.is_empty() {
        return None;
    }
    Some(segments)
}

fn is_hidden_asset(segments: &[String], entry_dir_parts: &[String]) -> bool {
    segments.iter().enumerate().any(|(idx, seg)| {
        seg.starts_with('.')
            && !(idx < entry_dir_parts.len() && entry_dir_parts[idx] == *seg)
    })
}

fn port() -> Result<u16, String> {
    let mut port = PORT.lock().unwrap();
    if let Some(port) = *port {
        return Ok(port);
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(io_error)?;
    let bound = listener.local_addr().map_err(io_error)?.port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let _ = serve(stream, bound);
            });
        }
    });
    *port = Some(bound);
    Ok(bound)
}

#[tauri::command(async)]
pub fn open_thread_html_preview(
    root: String,
    path: String,
    html: Option<String>,
) -> Result<HtmlPreviewHandle, String> {
    let root = preview_root(&root)?;
    let path = regular_path(Path::new(&path))?;
    if !path.starts_with(&root) {
        return Err("outside_workspace".into());
    }
    if !is_html_file(&path) {
        return Err("unsupported".into());
    }
    if html.as_ref().is_some_and(|text| text.len() > MAX_BYTES) {
        return Err("too_large".into());
    }
    regular_options().read(true).open(&path).map_err(io_error)?;

    let relative = path.strip_prefix(&root).map_err(|_| "outside_workspace")?;
    let mut rel_parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_str().ok_or("invalid_path")?;
                rel_parts.push(text.to_owned());
            }
            _ => return Err("invalid_path".into()),
        }
    }
    if rel_parts.is_empty() {
        return Err("invalid_path".into());
    }
    let entry_rel = rel_parts.join("/");
    let entry_dir_parts = rel_parts[..rel_parts.len() - 1].to_vec();

    let port = port()?;
    let token = uuid::Uuid::new_v4().simple().to_string();
    let mut url = url::Url::parse(&format!("http://127.0.0.1:{port}/")).map_err(|_| "invalid_path")?;
    {
        let mut segments = url.path_segments_mut().map_err(|_| "invalid_path")?;
        segments.push(&token);
        for part in &rel_parts {
            segments.push(part);
        }
    }
    SESSIONS.lock().unwrap().insert(
        token.clone(),
        HtmlPreviewSession {
            root,
            entry_rel,
            entry_dir_parts,
            entry_path: path,
            live_html: html,
        },
    );
    Ok(HtmlPreviewHandle {
        token,
        url: url.into(),
    })
}

#[tauri::command]
pub fn update_thread_html_preview(token: String, html: Option<String>) -> Result<(), String> {
    if html.as_ref().is_some_and(|text| text.len() > MAX_BYTES) {
        return Err("too_large".into());
    }
    let mut sessions = SESSIONS.lock().unwrap();
    let Some(session) = sessions.get_mut(&token) else {
        return Err("missing_session".into());
    };
    session.live_html = html;
    Ok(())
}

#[tauri::command]
pub fn close_thread_html_preview(token: String) {
    SESSIONS.lock().unwrap().remove(&token);
}

fn write_status(stream: &mut TcpStream, status: &str) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n"
    )
}

fn write_ok_head(stream: &mut TcpStream, mime: &str, len: u64) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {len}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n"
    )
}

fn resolve_target(token: &str, segments: &[String]) -> Option<ResolvedTarget> {
    let normalized_rel = segments.join("/");
    let sessions = SESSIONS.lock().unwrap();
    let session = sessions.get(token)?;
    if normalized_rel == session.entry_rel {
        if let Some(ref html) = session.live_html {
            return Some(ResolvedTarget::LiveBytes(html.as_bytes().to_vec()));
        }
        return Some(ResolvedTarget::DiskFile {
            root: session.root.clone(),
            candidate: session.entry_path.clone(),
            mime: "text/html; charset=utf-8",
        });
    }
    if is_hidden_asset(segments, &session.entry_dir_parts) {
        return None;
    }
    let mut candidate = session.root.clone();
    for seg in segments {
        candidate.push(seg);
    }
    let mime = asset_mime(&candidate)?;
    Some(ResolvedTarget::DiskFile {
        root: session.root.clone(),
        candidate,
        mime,
    })
}

fn serve(mut stream: TcpStream, bound_port: u16) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut lines = BufReader::new(stream.try_clone()?.take(16 * 1024)).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    let mut parts = request.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    let mut host = None;
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("host") {
                host = Some(value.trim().to_owned());
            }
        }
    }
    if method != "GET" && method != "HEAD" {
        return write_status(&mut stream, "405 Method Not Allowed");
    }
    let expected_host = format!("127.0.0.1:{bound_port}");
    if host
        .as_deref()
        .is_some_and(|value| !value.eq_ignore_ascii_case(&expected_host))
    {
        return write_status(&mut stream, "403 Forbidden");
    }
    let head_only = method == "HEAD";
    let raw_path = target.split(['?', '#']).next().unwrap_or_default();
    let Some((token, rest)) = raw_path.strip_prefix('/').and_then(|value| value.split_once('/')) else {
        return write_status(&mut stream, "404 Not Found");
    };
    let Some(segments) = parse_relative_segments(rest) else {
        return write_status(&mut stream, "404 Not Found");
    };
    let Some(resolved) = resolve_target(token, &segments) else {
        return write_status(&mut stream, "404 Not Found");
    };

    match resolved {
        ResolvedTarget::LiveBytes(bytes) => {
            write_ok_head(&mut stream, "text/html; charset=utf-8", bytes.len() as u64)?;
            if !head_only {
                stream.write_all(&bytes)?;
            }
            Ok(())
        }
        ResolvedTarget::DiskFile { root, candidate, mime } => {
            let Ok(canonical) = regular_path(&candidate) else {
                return write_status(&mut stream, "404 Not Found");
            };
            if !canonical.starts_with(&root) {
                return write_status(&mut stream, "404 Not Found");
            }
            let Ok(file) = regular_options().read(true).open(&canonical) else {
                return write_status(&mut stream, "404 Not Found");
            };
            let Ok(meta) = file.metadata() else {
                return write_status(&mut stream, "404 Not Found");
            };
            if !meta.is_file() {
                return write_status(&mut stream, "404 Not Found");
            }
            let len = meta.len();
            if len > MAX_ASSET_BYTES {
                return write_status(&mut stream, "413 Payload Too Large");
            }
            write_ok_head(&mut stream, mime, len)?;
            if !head_only {
                io::copy(&mut file.take(len), &mut stream)?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_request(url: &str, method: &str, host_override: Option<&str>) -> (String, Vec<u8>) {
        let parsed = url::Url::parse(url).unwrap();
        let host = format!("{}:{}", parsed.host_str().unwrap(), parsed.port().unwrap());
        let path_and_query = match parsed.query() {
            Some(q) => format!("{}?{q}", parsed.path()),
            None => parsed.path().to_owned(),
        };
        let host_header = host_override.unwrap_or(&host);
        let mut stream = TcpStream::connect(&host).unwrap();
        write!(
            stream,
            "{method} {path_and_query} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        let split = bytes.windows(4).position(|part| part == b"\r\n\r\n").unwrap();
        (
            String::from_utf8(bytes[..split].to_vec()).unwrap(),
            bytes[split + 4..].to_vec(),
        )
    }

    #[test]
    fn test_parse_relative_segments_rejects_traversal_and_malformed_encoding() {
        assert_eq!(parse_relative_segments(""), Some(vec!["index.html".into()]));
        assert_eq!(
            parse_relative_segments("sub/"),
            Some(vec!["sub".into(), "index.html".into()])
        );
        assert_eq!(
            parse_relative_segments("halaman%201/uji%20coba.html"),
            Some(vec!["halaman 1".into(), "uji coba.html".into()])
        );
        for bad in [
            "../a.html",
            "a/../b.html",
            "%2e%2e/a.html",
            "a%2fb.html",
            "a%5cb.html",
            "a%00b.html",
            "a//b.html",
            "%zz",
            "a%",
        ] {
            assert_eq!(parse_relative_segments(bad), None, "{bad}");
        }
    }

    #[test]
    fn test_open_thread_html_preview_validates_workspace_and_extension() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proyek");
        std::fs::create_dir(&root).unwrap();
        let outside = dir.path().join("luar.html");
        std::fs::write(&outside, "<h1>outside</h1>").unwrap();
        let secret = root.join(".env");
        std::fs::write(&secret, "SECRET=1").unwrap();
        let script = root.join("app.js");
        std::fs::write(&script, "console.log(1)").unwrap();
        let ok_html = root.join("index.html");
        std::fs::write(&ok_html, "<h1>ok</h1>").unwrap();

        let root_str = root.to_string_lossy().into_owned();
        assert_eq!(
            open_thread_html_preview(root_str.clone(), outside.to_string_lossy().into_owned(), None),
            Err("outside_workspace".into())
        );
        assert_eq!(
            open_thread_html_preview(root_str.clone(), secret.to_string_lossy().into_owned(), None),
            Err("unsupported".into())
        );
        assert_eq!(
            open_thread_html_preview(root_str.clone(), script.to_string_lossy().into_owned(), None),
            Err("unsupported".into())
        );
        assert_eq!(
            open_thread_html_preview(
                root_str,
                ok_html.to_string_lossy().into_owned(),
                Some("a".repeat(MAX_BYTES + 1)),
            ),
            Err("too_large".into())
        );
    }

    #[test]
    fn test_html_preview_serves_live_html_relative_assets_and_blocks_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proyek");
        let pages = root.join("halaman 1");
        let assets = root.join("assets");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::create_dir_all(&assets).unwrap();

        let html_file = pages.join("uji coba.html");
        std::fs::write(&html_file, "<h1>Dari Disk</h1>").unwrap();
        std::fs::write(pages.join("index.html"), "<h1>Index Halaman</h1>").unwrap();
        std::fs::write(pages.join("style.css"), "body { color: red; }").unwrap();
        std::fs::write(assets.join("app.js"), "window.ok = true;").unwrap();
        std::fs::write(root.join(".env"), "API_KEY=rahasia").unwrap();
        std::fs::write(root.join("notes.rs"), "fn main() {}").unwrap();

        let handle = open_thread_html_preview(
            root.to_string_lossy().into_owned(),
            html_file.to_string_lossy().into_owned(),
            Some("<h1>Draf Langsung</h1>".into()),
        )
        .unwrap();

        // Entry serves live unsaved HTML with safe headers.
        let (head, body) = http_request(&handle.url, "GET", None);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("Content-Type: text/html; charset=utf-8"), "{head}");
        assert!(head.contains("Cache-Control: no-store"), "{head}");
        assert!(head.contains("X-Content-Type-Options: nosniff"), "{head}");
        assert!(head.contains("Referrer-Policy: no-referrer"), "{head}");
        assert_eq!(body, b"<h1>Draf Langsung</h1>");

        // Query string still matches entry HTML.
        let (head, body) = http_request(&format!("{}?v=2", handle.url), "GET", None);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert_eq!(body, b"<h1>Draf Langsung</h1>");

        // Clearing live buffer falls back to disk content.
        update_thread_html_preview(handle.token.clone(), None).unwrap();
        let (head, body) = http_request(&handle.url, "GET", None);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert_eq!(body, b"<h1>Dari Disk</h1>");

        // Trailing directory slash resolves to index.html inside that directory.
        let base = url::Url::parse(&handle.url).unwrap();
        let dir_url = base.join("./").unwrap();
        let (head, body) = http_request(dir_url.as_str(), "GET", None);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert_eq!(body, b"<h1>Index Halaman</h1>");

        // Relative CSS & JS assets inside workspace resolve cleanly.
        let css_url = base.join("style.css").unwrap();
        let (head, body) = http_request(css_url.as_str(), "GET", None);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("Content-Type: text/css; charset=utf-8"), "{head}");
        assert_eq!(body, b"body { color: red; }");

        let js_url = base.join("../assets/app.js").unwrap();
        let (head, body) = http_request(js_url.as_str(), "GET", None);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(head.contains("Content-Type: text/javascript; charset=utf-8"), "{head}");
        assert_eq!(body, b"window.ok = true;");

        // HEAD returns headers without body; POST is rejected.
        let (head, body) = http_request(css_url.as_str(), "HEAD", None);
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert!(body.is_empty());
        let (head, _) = http_request(&handle.url, "POST", None);
        assert!(head.starts_with("HTTP/1.1 405"), "{head}");

        // DNS rebinding Host header is rejected.
        let (head, _) = http_request(&handle.url, "GET", Some("evil.example:80"));
        assert!(head.starts_with("HTTP/1.1 403"), "{head}");

        // Dotfiles, non-web extensions, and traversal are blocked.
        let env_url = base.join("../.env").unwrap();
        assert!(http_request(env_url.as_str(), "GET", None).0.starts_with("HTTP/1.1 404"));
        let rs_url = base.join("../notes.rs").unwrap();
        assert!(http_request(rs_url.as_str(), "GET", None).0.starts_with("HTTP/1.1 404"));
        let encoded_traversal = format!(
            "http://{}:{}/{}/%2e%2e/luar.html",
            base.host_str().unwrap(),
            base.port().unwrap(),
            handle.token
        );
        assert!(http_request(&encoded_traversal, "GET", None).0.starts_with("HTTP/1.1 404"));

        // Oversized live update is rejected.
        assert_eq!(
            update_thread_html_preview(handle.token.clone(), Some("x".repeat(MAX_BYTES + 1))),
            Err("too_large".into())
        );

        // Closing the session revokes access immediately.
        close_thread_html_preview(handle.token.clone());
        assert!(http_request(&handle.url, "GET", None).0.starts_with("HTTP/1.1 404"));
        assert_eq!(
            update_thread_html_preview(handle.token, Some("x".into())),
            Err("missing_session".into())
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_html_preview_blocks_symlinks_pointing_outside_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proyek");
        std::fs::create_dir(&root).unwrap();
        let outside = dir.path().join("secret.css");
        std::fs::write(&outside, "body { content: 'secret'; }").unwrap();
        let html_file = root.join("index.html");
        std::fs::write(&html_file, "<h1>ok</h1>").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("linked.css")).unwrap();

        let handle = open_thread_html_preview(
            root.to_string_lossy().into_owned(),
            html_file.to_string_lossy().into_owned(),
            None,
        )
        .unwrap();

        let base = url::Url::parse(&handle.url).unwrap();
        let linked = base.join("linked.css").unwrap();
        assert!(http_request(linked.as_str(), "GET", None).0.starts_with("HTTP/1.1 404"));

        close_thread_html_preview(handle.token);
    }

    #[test]
    fn test_html_preview_allows_assets_next_to_hidden_dir_entry_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proyek");
        let hidden = root.join(".storybook");
        std::fs::create_dir_all(&hidden).unwrap();
        let html_file = hidden.join("demo.htm");
        std::fs::write(&html_file, "<h1>Story</h1>").unwrap();
        std::fs::write(hidden.join("theme.css"), "body{}").unwrap();
        std::fs::write(hidden.join(".env"), "NO=1").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git/config.txt"), "secret").unwrap();

        let handle = open_thread_html_preview(
            root.to_string_lossy().into_owned(),
            html_file.to_string_lossy().into_owned(),
            None,
        )
        .unwrap();
        let base = url::Url::parse(&handle.url).unwrap();
        assert!(http_request(base.join("theme.css").unwrap().as_str(), "GET", None)
            .0
            .starts_with("HTTP/1.1 200"));
        assert!(http_request(base.join(".env").unwrap().as_str(), "GET", None)
            .0
            .starts_with("HTTP/1.1 404"));
        assert!(http_request(base.join("../.git/config.txt").unwrap().as_str(), "GET", None)
            .0
            .starts_with("HTTP/1.1 404"));

        close_thread_html_preview(handle.token);
    }
}
