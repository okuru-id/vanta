use crate::{
    file_editor::{read_search_text, MAX_BYTES},
    workspace::thread_root,
};
use ignore::{DirEntry, WalkBuilder};
use regex::RegexBuilder;
use serde::Serialize;
use std::path::Path;

const MAX_ENTRIES: usize = 30_000;
const MAX_FILE_RESULTS: usize = 100;
const MAX_TEXT_RESULTS: usize = 300;
const MAX_SEARCH_BYTES: usize = 64 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults<T> {
    items: Vec<T>,
    truncated: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchFile {
    path: String,
    relative_path: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMatch {
    file: SearchFile,
    line: usize,
    column: usize,
    end_column: usize,
    preview: String,
}

fn entries(
    root: &Path,
    include_hidden: bool,
) -> impl Iterator<Item = Result<DirEntry, ignore::Error>> {
    WalkBuilder::new(root)
        .hidden(!include_hidden)
        .follow_links(false)
        .git_global(false)
        .require_git(false)
        .sort_by_file_name(|left, right| left.cmp(right))
        .filter_entry(|entry| !matches!(entry.file_name().to_str(), Some(".git" | "node_modules")))
        .build()
}

fn search_file(root: &Path, entry: &DirEntry) -> Option<SearchFile> {
    if !entry.file_type()?.is_file() {
        return None;
    }
    let path = entry.path();
    let relative_path = path
        .strip_prefix(root)
        .ok()?
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect::<Option<Vec<_>>>()?
        .join("/");
    Some(SearchFile {
        name: entry.file_name().to_str()?.to_owned(),
        path: path.to_str()?.to_owned(),
        relative_path,
    })
}

fn path_score(file: &SearchFile, query: &str) -> Option<(u8, usize)> {
    if query.is_empty() {
        return Some((0, file.relative_path.matches('/').count()));
    }
    let name = file.name.to_lowercase();
    if name == query {
        return Some((0, 0));
    }
    if name.starts_with(query) {
        return Some((1, name.len() - query.len()));
    }
    if let Some(index) = name.find(query) {
        return Some((2, index));
    }
    let relative = file.relative_path.to_lowercase();
    if let Some(index) = relative.find(query) {
        return Some((3, index));
    }
    let mut haystack = relative.chars();
    let mut skipped = 0;
    for needle in query.chars() {
        let gap = haystack.position(|character| character == needle)?;
        skipped += gap;
    }
    Some((4, skipped))
}

#[tauri::command(async)]
pub fn thread_search_files(
    root: String,
    query: String,
    include_hidden: bool,
) -> Result<SearchResults<SearchFile>, String> {
    let root = thread_root(&root)?;
    if !root.is_dir() {
        return Err("invalid_path".into());
    }
    let query = query.trim().replace('\\', "/").to_lowercase();
    let mut found = Vec::new();
    let mut truncated = false;
    for (index, entry) in entries(&root, include_hidden).enumerate() {
        if index >= MAX_ENTRIES {
            truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        if let Some(file) = search_file(&root, &entry) {
            if let Some(score) = path_score(&file, &query) {
                found.push((score, file));
            }
        }
    }
    found.sort_unstable_by(|(a, left), (b, right)| {
        a.cmp(b)
            .then_with(|| left.relative_path.cmp(&right.relative_path))
    });
    Ok(SearchResults {
        truncated: truncated || found.len() > MAX_FILE_RESULTS,
        items: found
            .into_iter()
            .take(MAX_FILE_RESULTS)
            .map(|(_, file)| file)
            .collect(),
    })
}

// Snapshot for the palette. Only names and filesystem metadata cross IPC.
#[tauri::command(async)]
pub fn global_file_index(
    root: String,
) -> Result<SearchResults<crate::workspace::FileItem>, String> {
    crate::db::require_unlocked()?;
    let root = thread_root(&root)?;
    let home = dirs::home_dir().and_then(|dir| dir.canonicalize().ok());
    // The default Files pane starts at home. Never recursively index that by default.
    if root.parent().is_none() || home.as_ref() == Some(&root) {
        return Ok(SearchResults {
            items: Vec::new(),
            truncated: false,
        });
    }
    let result = file_index(&root, MAX_ENTRIES)?;
    crate::db::require_unlocked()?;
    Ok(result)
}

fn file_index(
    root: &Path,
    limit: usize,
) -> Result<SearchResults<crate::workspace::FileItem>, String> {
    std::fs::read_dir(root).map_err(|_| "invalid_path")?;
    let mut items = Vec::new();
    let mut truncated = false;
    for (index, entry) in entries(root, false).enumerate() {
        if index >= limit {
            truncated = true;
            break;
        }
        if index % 256 == 0 && crate::db::is_locked_inner() {
            return Err("locked".into());
        }
        let Ok(entry) = entry else { continue };
        if entry.file_type().is_some_and(|kind| kind.is_file()) && entry.path().to_str().is_some() {
            items.push(crate::workspace::local_item(entry.path()));
        }
    }
    Ok(SearchResults { items, truncated })
}

fn preview(line: &str, start: usize) -> String {
    let before = &line[..start];
    let from = before
        .char_indices()
        .rev()
        .nth(60)
        .map_or(0, |(offset, _)| offset);
    let mut text = String::new();
    if from > 0 {
        text.push('…');
    }
    let mut chars = line[from..].chars();
    text.extend(chars.by_ref().take(200));
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

#[tauri::command(async)]
pub fn thread_search_text(
    root: String,
    query: String,
    case_sensitive: bool,
    include_hidden: bool,
) -> Result<SearchResults<TextMatch>, String> {
    let root = thread_root(&root)?;
    if !root.is_dir() || query.len() > 4096 {
        return Err("invalid_query".into());
    }
    let mut items = Vec::new();
    let mut truncated = false;
    if query.is_empty() {
        return Ok(SearchResults { items, truncated });
    }
    let pattern = RegexBuilder::new(&regex::escape(&query))
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|_| "invalid_query")?;
    let mut bytes = 0usize;
    'entries: for (index, entry) in entries(&root, include_hidden).enumerate() {
        if index >= MAX_ENTRIES || bytes >= MAX_SEARCH_BYTES {
            truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            continue;
        };
        let Some(file) = search_file(&root, &entry) else {
            continue;
        };
        if entry
            .metadata()
            .is_ok_and(|metadata| metadata.len() > MAX_BYTES as u64)
        {
            continue;
        }
        let Ok(raw) = read_search_text(&root, entry.path()) else {
            continue;
        };
        bytes += raw.len();
        let raw = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
        let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
        for (index, line) in normalized.split('\n').enumerate() {
            // Count from the previous match so even a long line is scanned only once.
            let mut previous = 0;
            let mut column = 1;
            for matched in pattern.find_iter(line) {
                if items.len() == MAX_TEXT_RESULTS {
                    truncated = true;
                    break 'entries;
                }
                column += line[previous..matched.start()].encode_utf16().count();
                let end_column = column + matched.as_str().encode_utf16().count();
                items.push(TextMatch {
                    file: SearchFile {
                        path: file.path.clone(),
                        relative_path: file.relative_path.clone(),
                        name: file.name.clone(),
                    },
                    line: index + 1,
                    column,
                    end_column,
                    preview: preview(line, matched.start()),
                });
                previous = matched.end();
                column = end_column;
            }
        }
    }
    Ok(SearchResults { items, truncated })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn palette_index_is_bounded_and_skips_hidden_ignored_and_linked_files() {
        let _guard = crate::db::TEST_DB_SERIAL
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("vanta-index-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join(".gitignore"), "ignored.txt").unwrap();
        fs::write(root.join("ignored.txt"), "hidden").unwrap();
        fs::write(root.join("node_modules/pkg.js"), "dependency").unwrap();
        fs::write(root.join(".env"), "secret").unwrap();
        fs::write(root.join("notes.txt"), "text").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join(".env"), root.join("alias")).unwrap();
        let index = file_index(&root, 100).unwrap();
        assert_eq!(index.items.len(), 1);
        assert_eq!(index.items[0].name, "notes.txt");
        assert_eq!(index.items[0].size, 4);
        assert!(file_index(&root, 1).unwrap().truncated);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn searches_nested_files_and_preserves_editor_coordinates() {
        let root = std::env::temp_dir().join(format!("vanta-search-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("ignored")).unwrap();
        fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
        fs::write(root.join("ignored/example.ts"), "needle").unwrap();
        fs::write(
            root.join("src/example.ts"),
            "\u{feff}🧪 Needle needle\r\nother\rneedle",
        )
        .unwrap();
        fs::write(root.join("binary"), b"needle\0").unwrap();

        let path = root.to_string_lossy().into_owned();
        let files = thread_search_files(path.clone(), "sex.ts".into(), false).unwrap();
        let results = thread_search_text(path.clone(), "needle".into(), false, false).unwrap();
        let sensitive = thread_search_text(path, "needle".into(), true, false).unwrap();
        fs::remove_dir_all(root).unwrap();
        assert_eq!(files.items.len(), 1);
        assert_eq!(files.items[0].relative_path, "src/example.ts");
        assert_eq!(
            results
                .items
                .iter()
                .map(|m| (m.line, m.column, m.end_column))
                .collect::<Vec<_>>(),
            vec![(1, 4, 10), (1, 11, 17), (3, 1, 7)]
        );
        assert_eq!(sensitive.items.len(), 2);
    }
}
