//! Server loopback untuk memutar video dan audio di Editor kode. WebKitGTK tidak memutar media
//! dari skema khusus, dan blob harus memuat seluruh file ke memori. HTTP dengan Range tidak.
use crate::file_editor::{io_error, preview_root, regular_options, regular_path};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    thread,
    time::Duration,
};

/// Token acak → file. Hanya file yang dibuka pengguna yang bisa diminta.
static FILES: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Default::default);
static PORT: Mutex<Option<u16>> = Mutex::new(None);

fn mime(path: &Path) -> Option<&'static str> {
    Some(match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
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
                // Pemutar memutus koneksi setiap kali posisi digeser.
                let _ = serve(stream);
            });
        }
    });
    *port = Some(bound);
    Ok(bound)
}

#[tauri::command(async)]
pub fn open_thread_media(root: String, path: String) -> Result<String, String> {
    let path = regular_path(Path::new(&path))?;
    if !path.starts_with(preview_root(&root)?) {
        return Err("outside_workspace".into());
    }
    mime(&path).ok_or("unsupported")?;
    regular_options().read(true).open(&path).map_err(io_error)?;
    let port = port()?;
    let token = uuid::Uuid::new_v4().simple().to_string();
    let url = format!("http://127.0.0.1:{port}/{token}");
    FILES.lock().unwrap().insert(token, path);
    Ok(url)
}

#[tauri::command]
pub fn close_thread_media(url: String) {
    if let Some((_, token)) = url.rsplit_once('/') {
        FILES.lock().unwrap().remove(token);
    }
}

/// Rentang byte `(awal, akhir)` inklusif. `None` berarti tidak bisa dipenuhi (416).
fn byte_range(value: &str, len: u64) -> Option<(u64, u64)> {
    let (start, end) = value.trim().strip_prefix("bytes=")?.split_once('-')?;
    let last = len.checked_sub(1)?;
    let range = if start.is_empty() {
        (len.saturating_sub(end.parse().ok().filter(|n| *n > 0)?), last)
    } else {
        (start.parse().ok()?, if end.is_empty() { last } else { end.parse::<u64>().ok()?.min(last) })
    };
    (range.0 <= range.1).then_some(range)
}

fn open(token: &str) -> Option<(File, u64, &'static str)> {
    let path = FILES.lock().unwrap().get(token)?.clone();
    let file = regular_options().read(true).open(&path).ok()?;
    let meta = file.metadata().ok().filter(|meta| meta.is_file())?;
    Some((file, meta.len(), mime(&path)?))
}

fn serve(mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut lines = BufReader::new(stream.try_clone()?.take(16 * 1024)).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    let mut range = None;
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("range") {
                range = Some(value.to_owned());
            }
        }
    }
    let token = request.strip_prefix("GET /").and_then(|rest| rest.split(' ').next()).unwrap_or_default();
    let Some((mut file, len, mime)) = open(token) else {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    let (status, start, size) = match range.map(|value| byte_range(&value, len)) {
        None => ("200 OK", 0, len),
        Some(Some((start, end))) => ("206 Partial Content", start, end - start + 1),
        Some(None) => {
            return write!(stream, "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
    };
    let mut head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {size}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n"
    );
    if status.starts_with("206") {
        head += &format!("Content-Range: bytes {start}-{}/{len}\r\n", start + size - 1);
    }
    stream.write_all((head + "\r\n").as_bytes())?;
    file.seek(SeekFrom::Start(start))?;
    io::copy(&mut file.take(size), &mut stream).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(url: &str, range: &str) -> (String, Vec<u8>) {
        let (host, token) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        write!(stream, "GET /{token} HTTP/1.1\r\nHost: {host}\r\n{range}\r\n").unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        let split = bytes.windows(4).position(|part| part == b"\r\n\r\n").unwrap();
        (String::from_utf8(bytes[..split].to_vec()).unwrap(), bytes[split + 4..].to_vec())
    }

    #[test]
    fn parses_byte_ranges() {
        assert_eq!(byte_range(" bytes=2-", 10), Some((2, 9)));
        assert_eq!(byte_range("bytes=2-99", 10), Some((2, 9)));
        assert_eq!(byte_range("bytes=-3", 10), Some((7, 9)));
        for bad in ["bytes=10-", "bytes=5-2", "bytes=-0", "bytes=-", "items=0-1"] {
            assert_eq!(byte_range(bad, 10), None, "{bad}");
        }
        assert_eq!(byte_range("bytes=0-", 0), None);
    }

    #[test]
    fn streams_only_opened_media_inside_the_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proyek");
        std::fs::create_dir(&root).unwrap();
        let write = |path: PathBuf| {
            std::fs::write(&path, b"0123456789").unwrap();
            path.to_string_lossy().into_owned()
        };
        let root_text = root.to_string_lossy().into_owned();
        let open = |path| open_thread_media(root_text.clone(), path);
        assert_eq!(open(write(dir.path().join("luar.mp4"))), Err("outside_workspace".into()));
        assert_eq!(open(write(root.join("rahasia.env"))), Err("unsupported".into()));

        let url = open(write(root.join("Klip.MP4"))).unwrap();
        let (head, body) = get(&url, "");
        assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Type: video/mp4"), "{head}");
        assert_eq!(body, b"0123456789");
        let (head, body) = get(&url, "range: bytes=3-5\r\n");
        assert!(head.starts_with("HTTP/1.1 206") && head.contains("Content-Range: bytes 3-5/10"), "{head}");
        assert_eq!(body, b"345");
        assert!(get(&url, "Range: bytes=10-\r\n").0.starts_with("HTTP/1.1 416"));

        let wrong = format!("{}/salah", url.rsplit_once('/').unwrap().0);
        assert!(get(&wrong, "").0.starts_with("HTTP/1.1 404"));
        close_thread_media(url.clone());
        assert!(get(&url, "").0.starts_with("HTTP/1.1 404"));
    }
}
