use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const MAX_BYTES: usize = 1024 * 1024;
// Saves are explicit and bounded. Hold the lock through rename so two Vanta tabs
// saving from one revision can't both pass validation and overwrite one another.
static SAVE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalText {
    pub(crate) text: String,
    pub(crate) revision: String,
    read_only: bool,
}

fn valid_text(text: &str) -> Result<(), String> {
    if text.len() > MAX_BYTES {
        return Err("too_large".into());
    }
    if text.chars().any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t' | '\u{000C}')) {
        return Err("not_text".into());
    }
    Ok(())
}

fn io_error(error: std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "missing_file",
        std::io::ErrorKind::PermissionDenied => "permission_denied",
        _ => "io_error",
    }
    .into()
}

fn regular_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() || path.to_string_lossy().contains('\u{FFFD}') {
        return Err("invalid_path".into());
    }
    if !fs::symlink_metadata(path).map_err(io_error)?.is_file() {
        return Err("not_regular".into());
    }
    // Resolve the parent once, while refusing to follow a symlink in the final component.
    let parent = path.parent().ok_or("invalid_path")?.canonicalize().map_err(io_error)?;
    Ok(parent.join(path.file_name().ok_or("invalid_path")?))
}

fn regular_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    options
}

fn read_file(path: &Path) -> Result<(String, Metadata), String> {
    if !fs::symlink_metadata(path).map_err(io_error)?.is_file() {
        return Err("not_regular".into());
    }
    let file = regular_options().read(true).open(path).map_err(io_error)?;
    let meta = file.metadata().map_err(io_error)?;
    if !meta.is_file() {
        return Err("not_regular".into());
    }
    if meta.len() > MAX_BYTES as u64 {
        return Err("too_large".into());
    }
    let mut bytes = Vec::new();
    file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes).map_err(io_error)?;
    if bytes.len() > MAX_BYTES {
        return Err("too_large".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "not_text".to_owned())?;
    valid_text(&text)?;
    Ok((text, meta))
}

fn revision(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn protected_file(meta: &Metadata) -> bool {
    if meta.permissions().readonly() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // Atomic replacement must not silently break links or take ownership of another user's file.
        // geteuid has no preconditions; it only returns the identity of this process.
        meta.nlink() != 1 || meta.mode() & 0o7000 != 0 || meta.uid() != unsafe { libc::geteuid() }
    }
    #[cfg(not(unix))]
    false
}

fn writable(path: &Path) -> bool {
    regular_options()
        .write(true)
        .open(path)
        .and_then(|file| file.metadata())
        .is_ok_and(|meta| meta.is_file())
}

#[cfg(unix)]
fn preserve_group(file: &File, source: &Metadata) -> Result<(), String> {
    use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
    if file.metadata().map_err(io_error)?.gid() != source.gid() {
        // The descriptor is open. uid_t::MAX tells fchown not to change ownership.
        if unsafe { libc::fchown(file.as_raw_fd(), libc::uid_t::MAX, source.gid()) } != 0 {
            return Err(io_error(std::io::Error::last_os_error()));
        }
    }
    Ok(())
}

fn same_source(a: &Metadata, b: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino() && a.gid() == b.gid()
    }
    #[cfg(not(unix))]
    {
        // Revision and permissions are checked separately on every platform.
        let _ = (a, b);
        true
    }
}

#[tauri::command(async)]
pub fn read_local_text(path: String) -> Result<LocalText, String> {
    let path = regular_path(Path::new(&path))?;
    let (text, meta) = read_file(&path)?;
    Ok(LocalText { revision: revision(&text), text, read_only: protected_file(&meta) || !writable(&path) })
}

fn open_temp(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(io_error)
}

#[tauri::command(async)]
pub fn write_local_text(path: String, text: String, expected_revision: String) -> Result<String, String> {
    valid_text(&text)?;
    let _save = SAVE_LOCK.lock().map_err(|_| "io_error".to_owned())?;
    let path = regular_path(Path::new(&path))?;
    let (old, meta) = read_file(&path)?;
    if revision(&old) != expected_revision {
        return Err("changed_on_disk".into());
    }
    if protected_file(&meta) || !writable(&path) {
        return Err("permission_denied".into());
    }
    if text == old {
        return Ok(expected_revision);
    }

    let tmp = path.with_file_name(format!(".vanta-edit-{}.tmp", uuid::Uuid::new_v4()));
    let mut file = open_temp(&tmp)?;
    let result = (|| {
        file.write_all(text.as_bytes()).map_err(io_error)?;
        #[cfg(unix)]
        preserve_group(&file, &meta)?;
        file.set_permissions(meta.permissions()).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        drop(file);
        // Revalidate before replacing the original. A failed save leaves it untouched.
        let (current, current_meta) = read_file(&path)?;
        if revision(&current) != expected_revision
            || !same_source(&meta, &current_meta)
            || current_meta.permissions() != meta.permissions()
            || protected_file(&current_meta)
        {
            return Err("changed_on_disk".into());
        }
        fs::rename(&tmp, &path).map_err(io_error)?;
        Ok(revision(&text))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("vanta-editor-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn file(&self, name: &str) -> String {
            self.0.join(name).to_string_lossy().into_owned()
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn saves_explicitly_and_rejects_stale_revisions() {
        let fixture = Fixture::new();
        let file = fixture.file("note.txt");
        fs::write(&file, "before\r\n").unwrap();
        let baseline = read_local_text(file.clone()).unwrap();
        assert_eq!(baseline.text, "before\r\n");
        assert!(!baseline.read_only);
        let saved = write_local_text(file.clone(), "after\r\n".into(), baseline.revision.clone()).unwrap();
        assert_eq!(read_local_text(file.clone()).unwrap().revision, saved);
        assert_eq!(write_local_text(file.clone(), "stale".into(), baseline.revision).unwrap_err(), "changed_on_disk");
        assert_eq!(fs::read_to_string(file).unwrap(), "after\r\n");
    }

    #[test]
    fn concurrent_saves_from_one_revision_have_one_winner() {
        let fixture = Fixture::new();
        let path = fixture.file("shared.txt");
        fs::write(&path, "original").unwrap();
        let revision = read_local_text(path.clone()).unwrap().revision;
        let barrier = std::sync::Barrier::new(2);
        let (first, second) = std::thread::scope(|scope| {
            let one = scope.spawn(|| {
                barrier.wait();
                write_local_text(path.clone(), "first".into(), revision.clone())
            });
            let two = scope.spawn(|| {
                barrier.wait();
                write_local_text(path.clone(), "second".into(), revision.clone())
            });
            (one.join().unwrap(), two.join().unwrap())
        });
        match (first, second) {
            (Ok(_), Err(e)) => {
                assert_eq!(e, "changed_on_disk");
                assert_eq!(fs::read_to_string(&path).unwrap(), "first");
            }
            (Err(e), Ok(_)) => {
                assert_eq!(e, "changed_on_disk");
                assert_eq!(fs::read_to_string(&path).unwrap(), "second");
            }
            results => panic!("expected one successful save, got {:?}", results),
        }
    }

    #[test]
    fn bounds_reads_and_rejects_binary() {
        let fixture = Fixture::new();
        let file = fixture.file("data");
        fs::write(&file, vec![b'a'; MAX_BYTES + 1]).unwrap();
        assert_eq!(read_local_text(file.clone()).err().as_deref(), Some("too_large"));
        fs::write(&file, [b'a', 0, 255]).unwrap();
        assert_eq!(read_local_text(file).err().as_deref(), Some("not_text"));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_and_marks_hardlinks_read_only() {
        let fixture = Fixture::new();
        let file = fixture.file("original");
        let link = fixture.file("link");
        fs::write(&file, "test").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        assert_eq!(read_local_text(link).err().as_deref(), Some("not_regular"));
        fs::hard_link(&file, fixture.file("hardlink")).unwrap();
        assert!(read_local_text(file).unwrap().read_only);
    }
}
