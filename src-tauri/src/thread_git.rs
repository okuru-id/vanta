//! Read-only Git operations for the thread file editor.

use serde::Serialize;
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const STATUS_CAP: usize = 512 * 1024;
const DIFF_CAP: usize = 192 * 1024;

struct GitOutput {
    code: Option<i32>,
    bytes: Vec<u8>,
    truncated: bool,
}

fn run(dir: &Path, args: &[&OsStr], limit: usize) -> Result<GitOutput, String> {
    let mut command = crate::platform::command("git");
    let mut child = command
        .current_dir(dir)
        .args(["--no-pager", "--literal-pathspecs", "-c", "core.fsmonitor=false"])
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_PREFIX")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "git_missing" } else { "git_failed" }.to_string())?;
    let mut bytes = Vec::new();
    let mut pipe = child.stdout.take().ok_or("git_failed")?;
    let read = (&mut pipe).take((limit + 1) as u64).read_to_end(&mut bytes);
    drop(pipe);
    let truncated = bytes.len() > limit;
    if truncated || read.is_err() {
        let _ = child.kill();
    }
    let code = child.wait().map_err(|_| "git_failed")?.code();
    read.map_err(|_| "git_failed")?;
    bytes.truncate(limit);
    Ok(GitOutput { code, bytes, truncated })
}

fn git(dir: &Path, args: &[&str], limit: usize) -> Result<GitOutput, String> {
    run(dir, &args.iter().map(OsStr::new).collect::<Vec<_>>(), limit)
}

fn root_dir(root: &str) -> Result<PathBuf, String> {
    let dir = if root.is_empty() || root == "~" {
        dirs::home_dir().ok_or("outside_workspace")?
    } else if let Some(relative) = root.strip_prefix("~/") {
        dirs::home_dir().ok_or("outside_workspace")?.join(relative)
    } else {
        PathBuf::from(root)
    };
    dir.canonicalize().map_err(|_| "outside_workspace".into())
}

fn within(root: &str, path: &Path) -> Result<PathBuf, String> {
    let original = path.canonicalize().map_err(|_| "outside_workspace")?;
    if !original.starts_with(root_dir(root)?) {
        return Err("outside_workspace".into());
    }
    Ok(original)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GitEntry {
    name: String,
    code: String,
    directory: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    in_repo: bool,
    entries: Vec<GitEntry>,
    truncated: bool,
}

fn parse_status(bytes: &[u8], prefix: &[u8]) -> Vec<GitEntry> {
    let mut records = bytes.split_inclusive(|b| *b == 0);
    let mut entries = std::collections::BTreeMap::new();
    while let Some(record) = records.next() {
        // A partial record at the output limit must not become a different filename.
        let Some(item) = record.strip_suffix(&[0]) else { break };
        if item.len() < 4 || item[2] != b' ' { continue; }
        let code = &item[..2];
        if code.iter().any(|c| matches!(c, b'R' | b'C')) {
            // In -z mode destination comes first, original follows as a separate NUL record.
            records.next();
        }
        let Some(path) = item[3..].strip_prefix(prefix) else { continue };
        let folder = path.iter().position(|b| *b == b'/');
        let name = &path[..folder.unwrap_or(path.len())];
        if name.is_empty() { continue; }
        let (Ok(name), Ok(code)) = (std::str::from_utf8(name), std::str::from_utf8(code)) else { continue };
        entries.entry(name).or_insert_with(|| GitEntry { name: name.into(), code: code.into(), directory: folder.is_some() });
    }
    entries.into_values().collect()
}

fn status(dir: &Path) -> Result<GitStatus, String> {
    let prefix = git(dir, &["rev-parse", "--show-prefix"], STATUS_CAP)?;
    if prefix.code != Some(0) || prefix.truncated {
        return Ok(GitStatus { in_repo: false, entries: vec![], truncated: false });
    }
    let prefix = prefix.bytes.strip_suffix(b"\r\n")
        .or_else(|| prefix.bytes.strip_suffix(b"\n"))
        .unwrap_or(&prefix.bytes);
    let output = git(dir, &["status", "--porcelain=v1", "-z", "-uall", "--", "."], STATUS_CAP)?;
    if !output.truncated && output.code != Some(0) { return Err("git_failed".into()); }
    Ok(GitStatus { in_repo: true, entries: parse_status(&output.bytes, prefix), truncated: output.truncated })
}

#[tauri::command(async)]
pub fn thread_git_status(root: String, path: String) -> Result<GitStatus, String> {
    status(&within(&root, Path::new(&path))?)
}

#[derive(Serialize)]
pub struct GitDiff {
    patch: String,
    truncated: bool,
}

fn diff(dir: &Path, file: &OsStr) -> Result<GitDiff, String> {
    let args = |part: &[&'static str]| -> Vec<&OsStr> { part.iter().copied().map(OsStr::new).chain(std::iter::once(file)).collect() };
    let has_head = git(dir, &["rev-parse", "--verify", "HEAD"], 128)?.code == Some(0);
    if has_head {
        let out = run(dir, &args(&["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--no-renames", "HEAD", "--"]), DIFF_CAP)?;
        if out.truncated || (out.code == Some(0) && !out.bytes.is_empty()) { return Ok(as_diff(out)); }
        if out.code != Some(0) { return Err("git_failed".into()); }
    }
    let list = if has_head {
        args(&["ls-files", "--others", "--exclude-standard", "-z", "--"])
    } else {
        args(&["ls-files", "--cached", "--others", "--exclude-standard", "-z", "--"])
    };
    let new = run(dir, &list, STATUS_CAP)?;
    if !new.truncated && new.code != Some(0) { return Err("git_failed".into()); }
    if new.bytes.is_empty() { return Ok(GitDiff { patch: String::new(), truncated: false }); }

    // `/dev/null` is Git's cross-platform spelling for an absent side of a --no-index diff.
    let out = run(dir, &args(&["diff", "--no-index", "--no-ext-diff", "--no-textconv", "--no-color", "--", "/dev/null"]), DIFF_CAP)?;
    if !out.truncated && !matches!(out.code, Some(0 | 1)) { return Err("git_failed".into()); }
    Ok(as_diff(out))
}

fn as_diff(out: GitOutput) -> GitDiff {
    GitDiff { patch: String::from_utf8_lossy(&out.bytes).into_owned(), truncated: out.truncated }
}

#[tauri::command(async)]
pub fn thread_git_diff(root: String, path: String) -> Result<GitDiff, String> {
    let path = Path::new(&path);
    let real = within(&root, path)?;
    if !real.is_file() { return Err("git_failed".into()); }
    if std::fs::symlink_metadata(path).map_err(|_| "git_failed")?.file_type().is_symlink() {
        return Err("git_symlink".into());
    }
    diff(real.parent().ok_or("outside_workspace")?, real.file_name().ok_or("outside_workspace")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nul_records_keep_rename_destination_and_literal_names() {
        let entries = parse_status(b"R  sub/new -> name\0sub/old\0 M sub/[a].txt\0?? sub/dir/line\nbreak\0?? other/f\0?? sub/partial", b"sub/");
        let entries: Vec<_> = entries.iter().map(|x| (x.name.as_str(), x.code.as_str(), x.directory)).collect();
        assert_eq!(entries, [("[a].txt", " M", false), ("dir", "??", true), ("new -> name", "R ", false)]);
    }

    #[test]
    fn saved_diff_distinguishes_clean_literal_tracked_and_new_files() {
        let dir = std::env::temp_dir().join(format!("vanta-thread-git-{}", std::process::id()));
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
        }
        std::fs::create_dir(&dir).unwrap();
        let _cleanup = Cleanup(dir.clone());
        let g = |args| {
            let output = git(&dir, args, STATUS_CAP).unwrap();
            assert_eq!(output.code, Some(0), "{args:?}");
        };
        g(&["init", "--quiet"]);
        let sub = dir.join("sub");
        std::fs::create_dir(&sub).unwrap();
        let literal = sub.join("[a].txt");
        let other = sub.join("a.txt");
        std::fs::write(&literal, "old\n").unwrap();
        std::fs::write(&other, "untouched\n").unwrap();
        assert!(diff(&sub, OsStr::new("[a].txt")).unwrap().patch.contains("+old"));
        g(&["add", "--", "sub"]);
        g(&["-c", "user.name=Vanta Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "commit", "-qm", "first"]);
        assert!(diff(&sub, OsStr::new("[a].txt")).unwrap().patch.is_empty());

        std::fs::write(&literal, "saved\n").unwrap();
        std::fs::write(&other, "blackbird\n").unwrap();
        std::fs::write(sub.join("new.txt"), "new file\n").unwrap();
        std::fs::write(sub.join(".gitignore"), "ignore.txt\n").unwrap();
        std::fs::write(sub.join("ignore.txt"), "ignored\n").unwrap();
        let patch = diff(&sub, OsStr::new("[a].txt")).unwrap().patch;
        assert!(patch.contains("-old") && patch.contains("+saved") && !patch.contains("blackbird"));
        assert!(diff(&sub, OsStr::new("new.txt")).unwrap().patch.contains("+new file"));
        assert!(diff(&sub, OsStr::new("ignore.txt")).unwrap().patch.is_empty());
        assert!(status(&sub).unwrap().entries.iter().any(|x| x.name == "[a].txt" && x.code == " M"));
        std::fs::write(&literal, "a very long line\n".repeat(30_000)).unwrap();
        assert!(diff(&sub, OsStr::new("[a].txt")).unwrap().truncated);
    }
}
