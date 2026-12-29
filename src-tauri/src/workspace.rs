//! Native workspace operations. Vault values are stored in the `secrets` table of vanta.db.
use serde::Serialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Nilai vault di tabel `secrets` vanta.db (kunci `vault:<id>`). Nilai lama di keyring
/// sistem dipindah ke tabel saat pertama dibaca.
#[tauri::command(async)]
pub fn vault_value(id: String, action: String, value: Option<String>) -> Result<String, String> {
    crate::db::require_unlocked()?;
    if id.is_empty() || id.len() > 80 {
        return Err("Invalid vault entry".into());
    }
    let key = format!("vault:{id}");
    let old = keyring::Entry::new(&format!("vanta-vault{}", crate::platform::dev_suffix()), &id).ok();
    match action.as_str() {
        "read" => {
            if let Some(v) = crate::db::secret_get(&key) {
                return Ok(v);
            }
            let old = old.ok_or("Vault entry not found")?;
            let v = old.get_password().map_err(err)?;
            if crate::db::secret_set(&key, &v).is_ok() {
                let _ = old.delete_credential();
            }
            Ok(v)
        }
        "write" => {
            crate::db::secret_set(&key, &value.ok_or("Missing value")?)?;
            if let Some(old) = old {
                let _ = old.delete_credential();
            }
            Ok(String::new())
        }
        "delete" => {
            crate::db::secret_delete(&key);
            if let Some(old) = old {
                let _ = old.delete_credential();
            }
            Ok(String::new())
        }
        _ => Err("Unknown vault action".into()),
    }
}

fn pipe(mut cmd: Command, input: &[u8]) -> Result<String, String> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(err)?;
    let written = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().map_err(err)?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    written.map_err(err)?;
    String::from_utf8(output.stdout).map_err(err)
}

#[derive(Serialize)]
pub struct FileItem {
    pub(crate) name: String,
    pub(crate) path: String,
    pub(crate) directory: bool,
    pub(crate) size: u64,
    /// Waktu ubah terakhir, detik Unix (0 = tidak diketahui).
    pub(crate) modified: u64,
}
#[derive(Serialize)]
pub struct Listing {
    pub(crate) path: String,
    pub(crate) parent: Option<String>,
    pub(crate) items: Vec<FileItem>,
}

#[tauri::command(async)]
pub fn browse_folder(app: tauri::AppHandle, server: Option<String>, path: String) -> Result<Listing, String> {
    crate::db::require_unlocked()?;
    let mut listing = if let Some(id) = server {
        crate::sftp::browse(crate::ssh::profile_client(&app, &id, true)?, &path)?
    } else {
        let folder = if path.is_empty() {
            dirs::home_dir().ok_or("Home unavailable")?
        } else {
            PathBuf::from(path)
        }
        .canonicalize()
        .map_err(err)?;
        local_listing(folder)?
    };
    sort_listing(&mut listing);
    Ok(listing)
}

fn sort_listing(listing: &mut Listing) {
    listing.items.sort_by(|a, b| b.directory.cmp(&a.directory).then_with(|| a.name.cmp(&b.name)));
}

fn local_listing(folder: PathBuf) -> Result<Listing, String> {
    let mut items = Vec::new();
    for entry in fs::read_dir(&folder).map_err(err)? {
        items.push(local_item(&entry.map_err(err)?.path()));
    }
    Ok(Listing {
        path: folder.display().to_string(),
        parent: folder.parent().map(|p| p.display().to_string()),
        items,
    })
}

pub(crate) fn thread_root(root: &str) -> Result<PathBuf, String> {
    if root.is_empty() || root == "~" {
        dirs::home_dir().ok_or("Home unavailable")?
    } else if let Some(relative) = root.strip_prefix("~/") {
        dirs::home_dir().ok_or("Home unavailable")?.join(relative)
    } else {
        PathBuf::from(root)
    }
    .canonicalize()
    .map_err(err)
}

#[tauri::command(async)]
pub fn browse_thread_folder(root: String, path: Option<String>) -> Result<Listing, String> {
    let root = thread_root(&root)?;
    let folder = match path {
        Some(path) => PathBuf::from(path).canonicalize().map_err(err)?,
        None => root.clone(),
    };
    // Check the real path before reading entries, including when a symlink is selected.
    if !folder.starts_with(&root) {
        return Err("outside_workspace".into());
    }
    let mut listing = local_listing(folder.clone())?;
    if folder == root {
        listing.parent = None;
    }
    sort_listing(&mut listing);
    Ok(listing)
}

#[cfg(test)]
mod thread_folder_tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    #[test]
    fn thread_folder_does_not_navigate_above_root_or_to_similar_sibling() {
        let fixture = Fixture(std::env::temp_dir().join(format!("vanta-thread-{}", uuid::Uuid::new_v4())));
        let root = fixture.0.join("project");
        let child = root.join("src");
        let sibling = fixture.0.join("project-other");
        fs::create_dir_all(&child).unwrap();
        fs::create_dir_all(&sibling).unwrap();
        let as_string = |path: &std::path::Path| path.to_string_lossy().into_owned();
        let listing = browse_thread_folder(as_string(&root), None).unwrap();
        assert!(listing.parent.is_none());
        assert!(listing.items.iter().any(|entry| entry.name == "src" && entry.directory));
        let nested = browse_thread_folder(as_string(&root), Some(as_string(&child))).unwrap();
        assert_eq!(
            nested.parent.as_deref(),
            Some(root.canonicalize().unwrap().to_string_lossy().as_ref())
        );
        assert!(matches!(
            browse_thread_folder(as_string(&root), Some(as_string(&sibling))),
            Err(error) if error == "outside_workspace"
        ));
        #[cfg(unix)]
        {
            let link = root.join("elsewhere");
            std::os::unix::fs::symlink(&sibling, &link).unwrap();
            assert!(matches!(
                browse_thread_folder(as_string(&root), Some(as_string(&link))),
                Err(error) if error == "outside_workspace"
            ));
        }
    }
}

pub(crate) fn local_item(path: &std::path::Path) -> FileItem {
    let meta = fs::metadata(path).ok();
    FileItem {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into())
            .unwrap_or_default(),
        path: path.display().to_string(),
        directory: meta.as_ref().is_some_and(|m| m.is_dir()),
        size: meta.as_ref().map_or(0, |m| m.len()),
        modified: meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs()),
    }
}

/// Cari nama yang memuat `query` (tanpa beda huruf besar/kecil) di `root` dan semua subfolder.
/// Melebar per tingkat; `.git` dan `node_modules` dilewati; dibatasi agar tetap cepat.
pub(crate) fn walk(
    root: String,
    query: &str,
    mut read_dir: impl FnMut(&str) -> Result<Vec<FileItem>, String>,
) -> Result<Vec<FileItem>, String> {
    const MAX_RESULTS: usize = 300;
    const MAX_DIRS: usize = 3000;
    let query = query.to_lowercase();
    let mut queue = std::collections::VecDeque::from([root]);
    let (mut found, mut seen) = (Vec::new(), 0);
    while let Some(dir) = queue.pop_front() {
        seen += 1;
        // Folder yang tidak bisa dibaca (izin) dilewati, kecuali folder awal.
        let items = match read_dir(&dir) {
            Ok(items) => items,
            Err(e) if seen == 1 => return Err(e),
            Err(_) => continue,
        };
        for item in items {
            if item.directory
                && seen + queue.len() < MAX_DIRS
                && !matches!(item.name.as_str(), ".git" | "node_modules")
            {
                queue.push_back(item.path.clone());
            }
            if item.name.to_lowercase().contains(&query) {
                found.push(item);
                if found.len() >= MAX_RESULTS {
                    return Ok(found);
                }
            }
        }
    }
    Ok(found)
}

#[tauri::command(async)]
pub fn search_files(
    app: tauri::AppHandle,
    server: Option<String>,
    path: String,
    query: String,
) -> Result<Vec<FileItem>, String> {
    search_files_with(Some(&app), server, path, query)
}

pub(crate) fn search_files_with(
    app: Option<&tauri::AppHandle>,
    server: Option<String>,
    path: String,
    query: String,
) -> Result<Vec<FileItem>, String> {
    crate::db::require_unlocked()?;
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(id) = server {
        let app = app.ok_or("AppHandle diperlukan untuk koneksi SSH.")?;
        return crate::sftp::search(crate::ssh::profile_client(app, &id, true)?, &path, query);
    }
    walk(path, query, |dir| {
        let mut items = Vec::new();
        for entry in fs::read_dir(dir).map_err(err)?.flatten() {
            // Symlink ke folder tidak dimasuki, supaya tidak berputar.
            let link = entry.file_type().is_ok_and(|t| t.is_symlink());
            let mut item = local_item(&entry.path());
            item.directory &= !link;
            items.push(item);
        }
        Ok(items)
    })
}

#[derive(Serialize)]
pub struct PublicKey {
    path: String,
    fingerprint: String,
    public: String,
}
#[tauri::command(async)]
pub fn inspect_key(path: String) -> Result<PublicKey, String> {
    if !path.ends_with(".pub") {
        return Err("Select an OpenSSH .pub file".into());
    }
    let public = fs::read_to_string(&path).map_err(err)?;
    let mut fields = public.split_whitespace();
    let kind = fields.next().ok_or("Missing key type")?;
    let blob = fields.next().ok_or("Missing public key")?;
    if public.trim().lines().count() != 1
        || !blob
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
    {
        return Err("Invalid public key".into());
    }
    let fingerprint = pipe(
        {
            let mut c = Command::new("ssh-keygen");
            c.args(["-lf", &path]);
            c
        },
        &[],
    )?;
    Ok(PublicKey {
        path,
        fingerprint: fingerprint.trim().to_string(),
        public: format!("{kind} {blob}"),
    })
}
#[tauri::command(async)]
pub fn generate_key(name: String) -> Result<PublicKey, String> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    {
        return Err("Use letters, digits, - or _".into());
    }
    let dir = dirs::home_dir().ok_or("Home unavailable")?.join(".ssh");
    fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(name);
    let public = format!("{}.pub", path.display());
    if path.exists() || Path::new(&public).exists() {
        return Err("Key already exists".into());
    }
    let mut cmd = Command::new("ssh-keygen");
    cmd.args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&path);
    pipe(cmd, &[])?;
    inspect_key(public)
}
/// Isi key untuk disalin: public key, atau private key pasangannya (file yang sama tanpa .pub).
#[tauri::command(async)]
pub fn key_text(path: String, private: bool) -> Result<String, String> {
    let key = inspect_key(path)?;
    if !private {
        return Ok(key.public);
    }
    crate::ssh::read_key(key.path.trim_end_matches(".pub"))
}
/// Simpan salinan key ke `dest`; private key hanya bisa dibaca pemiliknya (0600).
#[tauri::command(async)]
pub fn export_key(path: String, private: bool, dest: String) -> Result<(), String> {
    let text = if private {
        key_text(path, true)?
    } else {
        inspect_key(path.clone())?;
        fs::read_to_string(&path).map_err(err)?
    };
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(if private { 0o600 } else { 0o644 });
    }
    opts.open(&dest)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(err)
}
#[tauri::command(async)]
pub fn deploy_key(app: tauri::AppHandle, server: String, path: String) -> Result<(), String> {
    let key = inspect_key(path)?.public;
    let mut cmd = crate::ssh::profile_client(&app, &server, false)?;
    cmd.arg("umask 077 && mkdir -p ~/.ssh && touch ~/.ssh/authorized_keys && IFS= read -r key && { grep -qxF -- \"$key\" ~/.ssh/authorized_keys || printf '\\n%s\\n' \"$key\" >> ~/.ssh/authorized_keys; }");
    pipe(cmd, format!("{key}\n").as_bytes()).map(|_| ())
}

#[derive(Serialize, Default)]
pub struct Route {
    dst: String,
    dev: String,
}
/// Trafik dan rute semua antarmuka tunnel (VPN) di komputer ini.
#[derive(Serialize, Default)]
pub struct Tunnels {
    rx: u64,
    tx: u64,
    routes: Vec<Route>,
}

#[tauri::command(async)]
pub fn tunnel_stats() -> Tunnels {
    #[cfg(target_os = "linux")]
    return linux_tunnels();
    #[cfg(not(target_os = "linux"))]
    Tunnels::default()
}

#[cfg(target_os = "linux")]
fn linux_tunnels() -> Tunnels {
    let mut t = Tunnels::default();
    let mut devs = Vec::new();
    for e in fs::read_dir("/sys/class/net").into_iter().flatten().flatten() {
        let p = e.path();
        // 65534 = tun (OpenVPN, WireGuard, Tailscale, NetBird), 512 = PPP (openfortivpn).
        if !matches!(fs::read_to_string(p.join("type")).unwrap_or_default().trim(), "65534" | "512") {
            continue;
        }
        let n = |f: &str| {
            fs::read_to_string(p.join("statistics").join(f)).ok().and_then(|s| s.trim().parse::<u64>().ok()).unwrap_or(0)
        };
        t.rx += n("rx_bytes");
        t.tx += n("tx_bytes");
        devs.push(e.file_name().to_string_lossy().into_owned());
    }
    let Ok(out) = Command::new("ip").args(["-j", "route", "show", "table", "all"]).output() else { return t };
    let Ok(serde_json::Value::Array(rows)) = serde_json::from_slice(&out.stdout) else { return t };
    for r in rows {
        let (Some(dst), Some(dev)) = (r["dst"].as_str(), r["dev"].as_str()) else { continue };
        let dst = if dst == "default" { "0.0.0.0/0" } else { dst };
        if r["type"].as_str().is_some_and(|k| k != "unicast")
            || !devs.iter().any(|d| d == dev)
            || t.routes.iter().any(|x| x.dst == dst && x.dev == dev)
        {
            continue;
        }
        t.routes.push(Route { dst: dst.into(), dev: dev.into() });
    }
    t
}

/// IP publik pertama dari nama host, atau `None` bila hanya ada alamat privat (LAN, VPN, Tailscale).
/// Alamat privat tidak dikirim ke layanan GeoIP.
#[tauri::command(async)]
pub fn resolve_host(host: String) -> Result<Option<String>, String> {
    use std::net::{IpAddr, ToSocketAddrs};
    let public = |ip: &IpAddr| match ip {
        IpAddr::V4(v) => {
            let [a, b, ..] = v.octets();
            !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(v) => !(v.is_loopback() || v.is_unspecified() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80),
    };
    let addrs: Vec<IpAddr> = (host.as_str(), 0).to_socket_addrs().map_err(err)?.map(|a| a.ip()).collect();
    Ok(addrs.iter().find(|ip| public(ip)).map(|ip| ip.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn private_hosts_stay_local() {
        assert_eq!(super::resolve_host("10.1.2.3".into()).unwrap(), None);
        assert_eq!(super::resolve_host("100.101.1.2".into()).unwrap(), None);
        assert_eq!(super::resolve_host("localhost".into()).unwrap(), None);
        assert_eq!(super::resolve_host("8.8.8.8".into()).unwrap().as_deref(), Some("8.8.8.8"));
    }
}
