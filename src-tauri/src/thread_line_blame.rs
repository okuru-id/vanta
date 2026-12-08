use crate::{file_editor::read_local_text, platform};
use serde::Serialize;
use std::{ffi::OsStr, path::Path, process::Stdio};

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LineBlame {
    Committed { author: String, timestamp: i64, commit: String, summary: String },
    Uncommitted,
    Untracked,
    NotRepo,
    NoLine,
}

fn parse_porcelain(output: &str, line: u32) -> Result<LineBlame, String> {
    let mut lines = output.lines();
    let mut fields = lines.next().ok_or("git_blame_failed")?.split_whitespace();
    let commit = fields.next().ok_or("git_blame_failed")?;
    let attributed = fields.nth(1).and_then(|field| field.parse::<u32>().ok());
    if attributed != Some(line)
        || !matches!(commit.len(), 40 | 64)
        || !commit.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("git_blame_failed".into());
    }
    if commit.bytes().all(|b| b == b'0') {
        return Ok(LineBlame::Uncommitted);
    }

    let mut author = None;
    let mut timestamp = None;
    let mut summary = String::new();
    for entry in lines.take_while(|line| !line.starts_with('\t')) {
        if let Some(value) = entry.strip_prefix("author ") {
            author = Some(value.chars().take(200).collect());
        } else if let Some(value) = entry.strip_prefix("author-time ") {
            timestamp = value.parse::<i64>().ok();
        } else if let Some(value) = entry.strip_prefix("summary ") {
            summary = value.chars().take(500).collect();
        }
    }
    Ok(LineBlame::Committed {
        author: author.ok_or("git_blame_failed")?,
        timestamp: timestamp.ok_or("git_blame_failed")?,
        commit: commit.to_owned(),
        summary,
    })
}

fn blame(path: &str, line: u32, expected_revision: &str) -> Result<LineBlame, String> {
    if line == 0 || line > 1024 * 1024 + 1 {
        return Ok(LineBlame::NoLine);
    }
    let saved = read_local_text(path.to_owned())?;
    if saved.revision != expected_revision {
        return Err("changed_on_disk".into());
    }
    if saved.text.lines().nth(line as usize - 1).is_none() {
        return Ok(LineBlame::NoLine);
    }
    let file = Path::new(path);
    let cwd = file.parent().ok_or("invalid_path")?;
    let name = file.file_name().ok_or("invalid_path")?;
    let git = |args: &[&str], name: Option<&OsStr>| {
        let mut command = platform::command("git");
        command.args(["--no-pager", "--no-optional-locks", "--literal-pathspecs", "-c", "core.fsmonitor=false", "-C"]).arg(cwd);
        command.args(args);
        if let Some(name) = name {
            command.arg("--").arg(name);
        }
        command.stdin(Stdio::null()).output().map_err(|_| "git_unavailable".to_owned())
    };
    if !git(&["rev-parse", "--is-inside-work-tree"], None)?.status.success() {
        return Ok(LineBlame::NotRepo);
    }
    if !git(&["ls-files", "--error-unmatch"], Some(name))?.status.success() {
        return Ok(LineBlame::Untracked);
    }
    if !git(&["rev-parse", "--verify", "--quiet", "HEAD"], None)?.status.success() {
        return Ok(LineBlame::Uncommitted);
    }

    let range = format!("{line},{line}");
    let out = git(&["blame", "--no-textconv", "--line-porcelain", "-L", &range], Some(name))?;
    if read_local_text(path.to_owned())?.revision != expected_revision {
        return Err("changed_on_disk".into());
    }
    if !out.status.success() {
        return Err("git_blame_failed".into());
    }
    parse_porcelain(&String::from_utf8_lossy(&out.stdout), line)
}

#[tauri::command]
pub async fn agent_line_blame(path: String, line: u32, expected_revision: String) -> Result<LineBlame, String> {
    tauri::async_runtime::spawn_blocking(move || blame(&path, line, &expected_revision))
        .await
        .map_err(|_| "git_blame_failed".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_committed_line_without_email() {
        let text = "abcdabcdabcdabcdabcdabcdabcdabcdabcdabcd 5 9 1\nauthor Jane Doe\nauthor-mail <private@example.com>\nauthor-time 1700000000\nsummary Refactor parser\n\tlet x = 1;\n";
        match parse_porcelain(text, 9).unwrap() {
            LineBlame::Committed { author, timestamp, summary, .. } => {
                assert_eq!(author, "Jane Doe");
                assert_eq!(timestamp, 1700000000);
                assert_eq!(summary, "Refactor parser");
            }
            _ => panic!("expected a committed line"),
        }
        assert!(parse_porcelain(text, 5).is_err());
    }

    #[test]
    fn does_not_attribute_edited_lines() {
        let text = "0000000000000000000000000000000000000000 2 2 1\nauthor Not Committed Yet\n";
        assert!(matches!(parse_porcelain(text, 2), Ok(LineBlame::Uncommitted)));
    }
}
