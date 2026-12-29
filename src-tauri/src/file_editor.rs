use base64::{engine::general_purpose::STANDARD, Engine};
use calamine::{Data, DataType, Reader, SheetType, SheetVisible, Xls, XlsError, XlsOptions, Xlsx};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(crate) const MAX_BYTES: usize = 1024 * 1024;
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

pub(crate) fn io_error(error: std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::NotFound => "missing_file",
        std::io::ErrorKind::PermissionDenied => "permission_denied",
        _ => "io_error",
    }
    .into()
}

pub(crate) fn regular_path(path: &Path) -> Result<PathBuf, String> {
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

pub(crate) fn regular_options() -> OpenOptions {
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

pub(crate) fn read_search_text(root: &Path, path: &Path) -> Result<String, String> {
    let path = regular_path(path)?;
    if !path.starts_with(root) {
        return Err("outside_workspace".into());
    }
    read_file(&path).map(|(text, _)| text)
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

pub(crate) fn preview_root(root: &str) -> Result<PathBuf, String> {
    if root.is_empty() || root == "~" {
        dirs::home_dir().ok_or("invalid_path")?
    } else if let Some(relative) = root.strip_prefix("~/") {
        dirs::home_dir().ok_or("invalid_path")?.join(relative)
    } else {
        PathBuf::from(root)
    }
    .canonicalize()
    .map_err(io_error)
}

fn read_preview_bytes(root: &str, path: &str) -> Result<Vec<u8>, String> {
    read_workspace_bytes(&preview_root(root)?, Path::new(path), 20 * 1024 * 1024)
}

fn read_workspace_bytes(root: &Path, path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let path = regular_path(path)?;
    if !path.starts_with(root) {
        return Err("outside_workspace".into());
    }
    let file = regular_options().read(true).open(path).map_err(io_error)?;
    let meta = file.metadata().map_err(io_error)?;
    if !meta.is_file() {
        return Err("not_regular".into());
    }
    if meta.len() > limit {
        return Err("too_large".into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() as u64 > limit {
        return Err("too_large".into());
    }
    Ok(bytes)
}

#[tauri::command(async)]
pub fn read_thread_preview(root: String, path: String) -> Result<tauri::ipc::Response, String> {
    read_preview_bytes(&root, &path).map(tauri::ipc::Response::new)
}

pub(crate) fn read_project_icon(folder: &Path) -> Option<String> {
    let folder = folder.canonicalize().ok()?;
    project_icon_in(&folder).or_else(|| {
        let repo = folder.ancestors().find(|path| path.join(".git").exists())?;
        if repo == folder {
            return None;
        }
        project_icon_in(repo)
    })
}

fn project_icon_in(root: &Path) -> Option<String> {
    const LIMIT: u64 = 256 * 1024;
    const ICON_NAMES: &[&str] = &[
        ".vanta/icon", "icon", "favicon", "logo", "src-tauri/icons/icon", "icons/icon",
        "app/icon", "app/favicon", "src/app/icon", "src/app/favicon", "public/favicon",
        "public/icon", "ui/public/favicon", "ui/public/icon", "web/favicon", "assets/icon",
    ];
    for name in ICON_NAMES {
        for extension in ["svg", "png", "webp", "ico"] {
            let path = root.join(name).with_extension(extension);
            let Ok(bytes) = read_workspace_bytes(root, &path, LIMIT) else {
                continue;
            };
            let mime = match (extension, bytes.as_slice()) {
                ("svg", _) if std::str::from_utf8(&bytes).is_ok_and(|text| text.contains("<svg")) => "image/svg+xml",
                ("png", [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, ..]) => "image/png",
                ("webp", [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..]) => "image/webp",
                ("ico", [0, 0, 1, 0, ..]) => "image/x-icon",
                _ => continue,
            };
            return Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)));
        }
    }
    None
}

const PREVIEW_ROWS: usize = 150;
const PREVIEW_COLUMNS: usize = 32;
const INVALID_WORKBOOK: &str = "invalid_workbook";
const WORKBOOK_TOO_LARGE: &str = "workbook_too_large";
type WorkbookBytes = Cursor<Vec<u8>>;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkbookPreview {
    sheets: Vec<String>,
    sheet: String,
    first_row: u32,
    first_column: u32,
    rows: Vec<Vec<String>>,
    truncated: bool,
}

impl WorkbookPreview {
    fn new(workbook: &impl Reader<WorkbookBytes>, sheet: Option<String>) -> Result<Self, String> {
        let sheets: Vec<_> = workbook
            .sheets_metadata()
            .iter()
            .filter(|sheet| {
                sheet.typ == SheetType::WorkSheet && sheet.visible == SheetVisible::Visible
            })
            .map(|sheet| sheet.name.clone())
            .collect();
        let sheet = match sheet {
            Some(sheet) if sheets.contains(&sheet) => sheet,
            Some(_) => return Err(INVALID_WORKBOOK.into()),
            None => sheets.first().cloned().ok_or(INVALID_WORKBOOK)?,
        };
        Ok(Self {
            sheets,
            sheet,
            ..Self::default()
        })
    }

    fn cell_text(&mut self, value: &Data) -> String {
        let text = match value {
            Data::Bool(value) => if *value { "TRUE" } else { "FALSE" }.into(),
            Data::DateTime(date) if date.is_datetime() => {
                let (year, month, day, hour, minute, second, millis) = date.to_ymd_hms_milli();
                if (hour, minute, second, millis) == (0, 0, 0, 0) {
                    format!("{year:04}-{month:02}-{day:02}")
                } else {
                    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
                }
            }
            value => value.to_string(),
        };
        if let Some((end, _)) = text.char_indices().nth(512) {
            self.truncated = true;
            return format!("{}…", &text[..end]);
        }
        text
    }
}

fn read_xlsx_preview(
    bytes: WorkbookBytes,
    sheet: Option<String>,
) -> Result<WorkbookPreview, String> {
    // Limit the inflated archive, including shared strings loaded on open.
    let mut archive = zip::ZipArchive::new(bytes).map_err(|_| INVALID_WORKBOOK)?;
    let mut expanded_bytes = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).map_err(|_| INVALID_WORKBOOK)?;
        expanded_bytes = expanded_bytes.saturating_add(entry.size());
        if expanded_bytes > 64 * 1024 * 1024 {
            return Err(WORKBOOK_TOO_LARGE.into());
        }
    }
    let mut workbook = Xlsx::new(archive.into_inner()).map_err(|_| INVALID_WORKBOOK)?;
    let mut preview = WorkbookPreview::new(&workbook, sheet)?;
    let mut cells = workbook
        .worksheet_cells_reader(&preview.sheet)
        .map_err(|_| INVALID_WORKBOOK)?;
    // Keep a bounded window even when a sheet has cells far apart.
    let mut values = BTreeMap::new();
    let mut first_row = None;
    while let Some(cell) = cells.next_cell().map_err(|_| INVALID_WORKBOOK)? {
        if cell.get_value().is_empty() {
            continue;
        }
        let (row, column) = cell.get_position();
        if first_row.is_none() {
            preview.first_column = column;
        }
        if row.saturating_sub(*first_row.get_or_insert(row)) as usize >= PREVIEW_ROWS {
            preview.truncated = true;
            break;
        }
        if column < preview.first_column {
            preview.first_column = column;
            let end = column.saturating_add(PREVIEW_COLUMNS as u32);
            preview.truncated |= !values.split_off(&(end, 0)).is_empty();
        }
        if (column - preview.first_column) as usize >= PREVIEW_COLUMNS {
            preview.truncated = true;
            continue;
        }
        values.insert(
            (column, row),
            preview.cell_text(&Data::from(cell.get_value().clone())),
        );
    }
    if let (Some(first_row), Some(&(last_column, _))) = (first_row, values.keys().next_back()) {
        preview.first_row = first_row;
        let rows = values
            .keys()
            .map(|&(_, row)| row.saturating_sub(first_row) as usize)
            .max()
            .unwrap_or(0)
            + 1;
        let columns = (last_column - preview.first_column) as usize + 1;
        preview.rows = vec![vec![String::new(); columns]; rows];
        for ((column, row), text) in values {
            preview.rows[row.saturating_sub(first_row) as usize]
                [(column - preview.first_column) as usize] = text;
        }
    }
    Ok(preview)
}

fn read_xls_preview(
    bytes: WorkbookBytes,
    sheet: Option<String>,
) -> Result<WorkbookPreview, String> {
    let mut options = XlsOptions::default();
    options.max_cells = 500_000;
    let mut workbook = Xls::new_with_options(bytes, options).map_err(|error| match error {
        XlsError::CellLimitExceeded { .. } => WORKBOOK_TOO_LARGE,
        _ => INVALID_WORKBOOK,
    })?;
    let mut preview = WorkbookPreview::new(&workbook, sheet)?;
    let range = workbook
        .worksheet_range(&preview.sheet)
        .map_err(|_| INVALID_WORKBOOK)?;
    if let Some((row, column)) = range.start() {
        (preview.first_row, preview.first_column) = (row, column);
    }
    let (rows, columns) = range.get_size();
    preview.truncated = rows > PREVIEW_ROWS || columns > PREVIEW_COLUMNS;
    preview.rows = range
        .rows()
        .take(PREVIEW_ROWS)
        .map(|row| {
            row.iter()
                .take(PREVIEW_COLUMNS)
                .map(|cell| preview.cell_text(cell))
                .collect()
        })
        .collect();
    Ok(preview)
}

#[tauri::command]
pub async fn read_thread_workbook(
    root: String,
    path: String,
    sheet: Option<String>,
) -> Result<WorkbookPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let extension = Path::new(&path)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        let read = match extension.to_ascii_lowercase().as_str() {
            "xls" => read_xls_preview,
            "xlsx" => read_xlsx_preview,
            _ => return Err(INVALID_WORKBOOK.into()),
        };
        read(Cursor::new(read_preview_bytes(&root, &path)?), sheet)
    })
    .await
    .map_err(|_| INVALID_WORKBOOK.to_owned())?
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

// Studio exports can only create a new source file at a user-chosen destination.
// No path from the design or MCP is accepted as a write target.
#[tauri::command(async)]
pub fn save_studio_code(
    window: tauri::WebviewWindow,
    filename: String,
    code: String,
) -> Result<bool, String> {
    let (stem, ext) = filename.rsplit_once('.').ok_or("invalid_name")?;
    if !matches!(ext, "vue" | "html") || !valid_export_stem(stem) {
        return Err("invalid_name".into());
    }
    save_text_export(window, &filename, ext, &code)
}

fn valid_export_stem(stem: &str) -> bool {
    !stem.is_empty() && stem.len() <= 80 && stem.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[tauri::command(async)]
pub fn save_studio_image(window: tauri::WebviewWindow, filename: String, data: String) -> Result<bool, String> {
    let (stem, ext) = filename.rsplit_once('.').ok_or("invalid_name")?;
    if !valid_export_stem(stem) {
        return Err("invalid_name".into());
    }
    let bytes = match ext {
        "png" => decode_png(&data)?,
        "svg" if data.len() > MAX_IMAGE => return Err("too_large".into()),
        "svg" if data.starts_with("<svg ") => data.into_bytes(),
        "svg" => return Err("invalid_image".into()),
        _ => return Err("invalid_name".into()),
    };
    save_export(window, &filename, ext, &bytes)
}

// Matches documentLimit in studioDocument.ts.
const MAX_DOCUMENT: usize = 100 * 1024 * 1024;
#[tauri::command(async)]
pub fn save_studio_document(window: tauri::WebviewWindow, filename: String, data: String) -> Result<bool, String> {
    if !filename.strip_suffix(".json").is_some_and(valid_export_stem) {
        return Err("invalid_name".into());
    }
    if data.len() > MAX_DOCUMENT {
        return Err("too_large".into());
    }
    if !data.starts_with(r#"{"format":"vanta-studio","#) {
        return Err("invalid_document".into());
    }
    save_export(window, &filename, "json", data.as_bytes())
}

const MAX_IMAGE: usize = 50 * 1024 * 1024;
fn decode_png(data: &str) -> Result<Vec<u8>, String> {
    if data.len() > MAX_IMAGE.div_ceil(3) * 4 {
        return Err("too_large".into());
    }
    let bytes = STANDARD.decode(data).map_err(|_| "invalid_image")?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("invalid_image".into());
    }
    Ok(bytes)
}

#[tauri::command(async)]
pub fn save_context_stats(window: tauri::WebviewWindow, data: String) -> Result<bool, String> {
    save_text_export(window, "vanta-context.json", "json", &data)
}

fn save_text_export(window: tauri::WebviewWindow, filename: &str, ext: &str, code: &str) -> Result<bool, String> {
    valid_text(code)?;
    save_export(window, filename, ext, code.as_bytes())
}

fn save_export(window: tauri::WebviewWindow, filename: &str, ext: &str, bytes: &[u8]) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    crate::db::require_unlocked()?;
    let Some(file) = window.dialog().file()
        .set_parent(&window)
        .set_file_name(filename)
        .add_filter(ext.to_uppercase(), &[ext])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    crate::db::require_unlocked()?;
    let mut path = file.into_path().map_err(|_| "invalid_name")?;
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    create_export_file(&path, ext, bytes)?;
    Ok(true)
}

fn create_export_file(path: &Path, ext: &str, bytes: &[u8]) -> Result<(), String> {
    if !path.is_absolute() || path.extension().and_then(|s| s.to_str()) != Some(ext) {
        return Err("invalid_name".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("invalid_name")?)
        .map_err(io_error)?;
    tmp.write_all(bytes).map_err(io_error)?;
    tmp.persist_noclobber(path).map_err(|e| match e.error.kind() {
        std::io::ErrorKind::AlreadyExists => "already_exists".to_owned(),
        _ => io_error(e.error),
    })?;
    Ok(())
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
    fn studio_png_requires_png_data() {
        let png = b"\x89PNG\r\n\x1a\nrest";
        assert_eq!(decode_png(&STANDARD.encode(png)).unwrap(), png);
        for bad in ["not base64!".to_owned(), STANDARD.encode("<svg/>")] {
            assert_eq!(decode_png(&bad), Err("invalid_image".into()));
        }
    }

    #[test]
    fn studio_export_creates_only_new_files_of_the_chosen_type() {
        let dir = Fixture::new();
        let path = dir.0.join("StudioCard.vue");
        assert_eq!(create_export_file(&path, "html", b"wrong"), Err("invalid_name".into()));
        assert!(!path.exists());
        create_export_file(&path, "vue", b"first").unwrap();
        assert_eq!(create_export_file(&path, "vue", b"second"), Err("already_exists".into()));
        assert_eq!(fs::read_to_string(path).unwrap(), "first");
        assert_eq!(fs::read_dir(dir.0.as_path()).unwrap().count(), 1);
    }

    #[test]
    fn context_export_accepts_only_new_json_files() {
        let dir = Fixture::new();
        let data = r#"{"turns":2}"#;
        let path = dir.0.join("vanta-context.json");
        assert_eq!(create_export_file(&path.with_extension("html"), "json", data.as_bytes()), Err("invalid_name".into()));
        create_export_file(&path, "json", data.as_bytes()).unwrap();
        assert_eq!(create_export_file(&path, "json", b"{}"), Err("already_exists".into()));
        assert_eq!(fs::read_to_string(path).unwrap(), data);
    }

    #[test]
    fn project_icon_prefers_project_file_and_falls_back_to_git_root() {
        let fixture = Fixture::new();
        let subfolder = fixture.0.join("packages/app");
        fs::create_dir_all(&subfolder).unwrap();
        fs::create_dir(fixture.file(".git")).unwrap();
        assert!(read_project_icon(&subfolder).is_none());

        let repo_icon = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"/>"#;
        fs::create_dir(fixture.file("public")).unwrap();
        fs::write(fixture.file("public/favicon.svg"), repo_icon).unwrap();
        fs::write(subfolder.join("icon.svg"), "invalid icon").unwrap();
        let expected = format!("data:image/svg+xml;base64,{}", STANDARD.encode(repo_icon));
        assert_eq!(read_project_icon(&subfolder), Some(expected));

        let local_icon = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"/>"#;
        fs::write(subfolder.join("icon.svg"), local_icon).unwrap();
        let expected = format!("data:image/svg+xml;base64,{}", STANDARD.encode(local_icon));
        assert_eq!(read_project_icon(&subfolder), Some(expected));
    }

    #[cfg(unix)]
    #[test]
    fn project_icon_does_not_read_through_symlinks_outside_project() {
        let project = Fixture::new();
        let outside = Fixture::new();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"/>"#;
        fs::write(outside.file("favicon.svg"), svg).unwrap();
        std::os::unix::fs::symlink(outside.file("favicon.svg"), project.file("icon.svg")).unwrap();
        std::os::unix::fs::symlink(&outside.0, project.file("public")).unwrap();
        assert!(read_project_icon(&project.0).is_none());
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
