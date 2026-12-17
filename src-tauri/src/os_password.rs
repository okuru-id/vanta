//! Dialog password native OS untuk prompt terminal saat jendela Vanta tidak aktif/diminimalkan.
//!
//! Password tidak pernah lewat argumen CLI atau WebView: dialog dijalankan dari Rust,
//! hasilnya disimpan dalam `Zeroizing<String>`, lalu ditulis langsung ke PTY yang meminta.

use crate::platform;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use zeroize::{Zeroize, Zeroizing};

pub struct PromptRequest {
    pub title: String,
    pub description: String,
    pub prompt: String,
    pub ok_label: String,
    pub cancel_label: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PromptOutcome {
    Submitted(Zeroizing<String>),
    Cancelled,
    Unavailable,
}

#[derive(Clone, Default)]
pub struct ActivePrompt(Arc<Mutex<ActiveState>>);

#[derive(Default)]
struct ActiveState {
    next_id: u64,
    current: Option<ActiveEntry>,
}

struct ActiveEntry {
    id: u64,
    session: u32,
    cancelled: bool,
    child: Option<Child>,
}

struct PromptToken {
    id: u64,
    active: ActivePrompt,
}

impl ActivePrompt {
    pub(crate) fn needs_ui(&self) -> bool {
        self.0.try_lock().map_or(true, |state| state.current.is_some())
    }

    fn begin(&self, session: u32) -> PromptToken {
        let mut state = self.0.lock().unwrap();
        if let Some(prev) = state.current.as_mut() {
            prev.cancelled = true;
            if let Some(child) = prev.child.as_mut() {
                terminate_child(child);
            }
        }
        state.next_id = state.next_id.wrapping_add(1);
        let id = state.next_id;
        state.current = Some(ActiveEntry {
            id,
            session,
            cancelled: false,
            child: None,
        });
        PromptToken { id, active: self.clone() }
    }

    pub fn cancel(&self, session: Option<u32>) {
        let mut state = self.0.lock().unwrap();
        let Some(entry) = state.current.as_mut() else { return };
        if session.is_some_and(|s| s != entry.session) {
            return;
        }
        entry.cancelled = true;
        if let Some(child) = entry.child.as_mut() {
            terminate_child(child);
        }
    }

    fn attach(&self, id: u64, mut child: Child) -> bool {
        let mut state = self.0.lock().unwrap();
        if let Some(entry) = state.current.as_mut().filter(|e| e.id == id && !e.cancelled) {
            entry.child = Some(child);
            return true;
        }
        drop(state);
        terminate_child(&mut child);
        let _ = child.wait();
        false
    }

    fn take_child(&self, id: u64) -> Option<Child> {
        let mut state = self.0.lock().unwrap();
        state.current.as_mut().filter(|e| e.id == id).and_then(|e| e.child.take())
    }

    fn is_cancelled(&self, id: u64) -> bool {
        let state = self.0.lock().unwrap();
        state.current.as_ref().is_none_or(|e| e.id != id || e.cancelled)
    }
}

impl PromptToken {
    fn attach(&self, child: Child) -> bool {
        self.active.attach(self.id, child)
    }

    fn take_child(&self) -> Option<Child> {
        self.active.take_child(self.id)
    }

    fn is_cancelled(&self) -> bool {
        self.active.is_cancelled(self.id)
    }
}

impl Drop for PromptToken {
    fn drop(&mut self) {
        let leftover = {
            let mut state = self.active.0.lock().unwrap();
            if state.current.as_ref().is_some_and(|e| e.id == self.id) {
                state.current.take().and_then(|e| e.child)
            } else {
                None
            }
        };
        if let Some(mut child) = leftover {
            terminate_child(&mut child);
            let _ = child.wait();
        }
    }
}

fn terminate_child(child: &mut Child) {
    #[cfg(unix)]
    platform::interrupt(child);
    #[cfg(not(unix))]
    let _ = child.kill();
}

/// Tampilkan dialog password native OS secara sinkron (panggil dari `spawn_blocking`).
pub fn prompt(req: &PromptRequest, session: u32, active: ActivePrompt) -> PromptOutcome {
    let token = active.begin(session);
    prompt_platform(req, &token)
}

#[cfg(target_os = "linux")]
fn prompt_platform(req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_ascii_lowercase();
    let prefer_kde = desktop.contains("kde") || desktop.contains("plasma") || desktop.contains("lxqt");

    let pinentry_names: &[&str] = if prefer_kde {
        &["pinentry-qt", "pinentry-qt5", "pinentry-gnome3", "pinentry-gtk-2", "pinentry-fltk", "pinentry-x11", "pinentry"]
    } else {
        &["pinentry-gnome3", "pinentry-gtk-2", "pinentry-qt", "pinentry-qt5", "pinentry-fltk", "pinentry-x11", "pinentry"]
    };

    let mut seen = Vec::new();
    for name in pinentry_names {
        let Some(path) = platform::find_program(name, &[]) else { continue };
        let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone().into());
        if !is_gui_pinentry(&canonical) || seen.contains(&canonical) {
            continue;
        }
        seen.push(canonical);
        match run_pinentry(&path, req, token) {
            PromptOutcome::Unavailable => {
                if token.is_cancelled() {
                    return PromptOutcome::Cancelled;
                }
            }
            outcome => return outcome,
        }
    }

    let fallbacks: &[&str] = if prefer_kde { &["kdialog", "zenity"] } else { &["zenity", "kdialog"] };
    for tool in fallbacks {
        let Some(path) = platform::find_program(tool, &[]) else { continue };
        let outcome = if *tool == "kdialog" {
            run_kdialog(&path, req, token)
        } else {
            run_zenity(&path, req, token)
        };
        match outcome {
            PromptOutcome::Unavailable => {
                if token.is_cancelled() {
                    return PromptOutcome::Cancelled;
                }
            }
            other => return other,
        }
    }

    PromptOutcome::Unavailable
}

#[cfg(target_os = "macos")]
fn prompt_platform(req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    let Some(path) = platform::find_program("osascript", &["/usr/bin/osascript"]) else {
        return PromptOutcome::Unavailable;
    };
    run_osascript(&path, req, token)
}

#[cfg(windows)]
fn prompt_platform(req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    let ps = platform::find_program(
        "powershell",
        &[r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"],
    );
    let Some(path) = ps else {
        return PromptOutcome::Unavailable;
    };
    run_windows_powershell(&path, req, token)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn prompt_platform(_req: &PromptRequest, _token: &PromptToken) -> PromptOutcome {
    PromptOutcome::Unavailable
}

#[cfg(any(target_os = "linux", test))]
fn is_gui_pinentry(path: &std::path::Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    !name.contains("curses") && !name.contains("tty")
}

#[cfg(any(target_os = "linux", test))]
fn assuan_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\r' => out.push_str("%0D"),
            '\n' => out.push_str("%0A"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(any(target_os = "linux", test))]
fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(any(target_os = "linux", test))]
fn assuan_unescape_bytes(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

#[cfg(any(target_os = "linux", test))]
fn is_assuan_cancel(err_line: &str) -> bool {
    let rest = err_line.strip_prefix("ERR ").unwrap_or(err_line);
    if let Some(code) = rest.split_whitespace().next().and_then(|s| s.parse::<u32>().ok()) {
        // libgpg-error: GPG_ERR_CANCELED = 99, GPG_ERR_FULLY_CANCELED = 277.
        let low = code & 0xffff;
        if low == 99 || low == 277 {
            return true;
        }
    }
    rest.to_ascii_lowercase().contains("cancel")
}

#[cfg(any(target_os = "linux", test))]
enum AssuanError {
    Cancelled,
    Failed,
}

#[cfg(any(target_os = "linux", test))]
fn read_assuan_response(reader: &mut BufReader<impl Read>) -> Result<Vec<u8>, AssuanError> {
    let mut data = Vec::new();
    let mut line = String::new();
    loop {
        line.zeroize();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => {
                data.zeroize();
                return Err(AssuanError::Failed);
            }
            Ok(_) => {}
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("S ") {
            continue;
        }
        if let Some(payload) = trimmed.strip_prefix("D ") {
            data.extend_from_slice(&assuan_unescape_bytes(payload));
        } else if trimmed == "OK" || trimmed.starts_with("OK ") {
            line.zeroize();
            return Ok(data);
        } else if trimmed.starts_with("ERR") {
            let cancelled = is_assuan_cancel(trimmed);
            line.zeroize();
            data.zeroize();
            return Err(if cancelled { AssuanError::Cancelled } else { AssuanError::Failed });
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn send_assuan(stdin: &mut impl Write, reader: &mut BufReader<impl Read>, cmd: &str) -> Result<Vec<u8>, AssuanError> {
    stdin.write_all(cmd.as_bytes()).map_err(|_| AssuanError::Failed)?;
    stdin.write_all(b"\n").map_err(|_| AssuanError::Failed)?;
    stdin.flush().map_err(|_| AssuanError::Failed)?;
    read_assuan_response(reader)
}

#[cfg(any(target_os = "linux", test))]
fn run_pinentry(program: &str, req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    let mut cmd = platform::command(program);
    cmd.env_remove("GPG_TTY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return PromptOutcome::Unavailable;
    };
    let Some(mut stdin) = child.stdin.take() else {
        terminate_child(&mut child);
        let _ = child.wait();
        return PromptOutcome::Unavailable;
    };
    let Some(stdout) = child.stdout.take() else {
        terminate_child(&mut child);
        let _ = child.wait();
        return PromptOutcome::Unavailable;
    };
    if !token.attach(child) {
        return PromptOutcome::Cancelled;
    }

    let mut reader = BufReader::new(stdout);
    let outcome = (|| {
        read_assuan_response(&mut reader).map_err(|_| PromptOutcome::Unavailable)?;
        let _ = send_assuan(&mut stdin, &mut reader, &format!("SETTITLE {}", assuan_escape(&req.title)));
        let _ = send_assuan(&mut stdin, &mut reader, &format!("SETDESC {}", assuan_escape(&req.description)));
        let _ = send_assuan(&mut stdin, &mut reader, &format!("SETPROMPT {}", assuan_escape(&req.prompt)));
        let _ = send_assuan(&mut stdin, &mut reader, &format!("SETOK {}", assuan_escape(&req.ok_label)));
        let _ = send_assuan(&mut stdin, &mut reader, &format!("SETCANCEL {}", assuan_escape(&req.cancel_label)));
        match send_assuan(&mut stdin, &mut reader, "GETPIN") {
            Ok(mut bytes) => match String::from_utf8(std::mem::take(&mut bytes)) {
                Ok(secret) => Ok(PromptOutcome::Submitted(Zeroizing::new(secret))),
                Err(err) => {
                    let mut raw = err.into_bytes();
                    raw.zeroize();
                    Err(PromptOutcome::Unavailable)
                }
            },
            Err(AssuanError::Cancelled) => Ok(PromptOutcome::Cancelled),
            Err(AssuanError::Failed) => {
                if token.is_cancelled() {
                    Ok(PromptOutcome::Cancelled)
                } else {
                    Err(PromptOutcome::Unavailable)
                }
            }
        }
    })();

    let _ = stdin.write_all(b"BYE\n");
    let _ = stdin.flush();
    drop(stdin);
    drop(reader);

    if let Some(mut child) = token.take_child() {
        let _ = child.wait();
    }

    match outcome {
        Ok(res) | Err(res) => res,
    }
}

#[cfg(any(target_os = "linux", test))]
fn escape_pango(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn run_zenity(program: &str, req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    let mut cmd = platform::command(program);
    cmd.args(["--entry", "--hide-text"])
        .arg(format!("--title={}", req.title))
        .arg(format!("--text={}", escape_pango(&req.description)))
        .arg(format!("--ok-label={}", req.ok_label))
        .arg(format!("--cancel-label={}", req.cancel_label));
    run_stdout_dialog(cmd, token, &[1, 5])
}

#[cfg(target_os = "linux")]
fn run_kdialog(program: &str, req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    let mut cmd = platform::command(program);
    cmd.arg("--title")
        .arg(&req.title)
        .arg("--password")
        .arg(&req.description);
    run_stdout_dialog(cmd, token, &[1])
}

#[cfg(target_os = "macos")]
fn run_osascript(program: &str, req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    const SCRIPT: &str = r#"on run argv
set dlgTitle to item 1 of argv
set dlgText to item 2 of argv
set okLabel to item 3 of argv
set cancelLabel to item 4 of argv
tell application "System Events"
  activate
  display dialog dlgText with title dlgTitle default answer "" with hidden answer buttons {cancelLabel, okLabel} default button okLabel
  return text returned of result
end tell
end run"#;
    let mut cmd = platform::command(program);
    cmd.args(["-e", SCRIPT, "--"])
        .arg(&req.title)
        .arg(&req.description)
        .arg(&req.ok_label)
        .arg(&req.cancel_label);
    run_stdout_dialog(cmd, token, &[1])
}

#[cfg(windows)]
fn run_windows_powershell(program: &str, req: &PromptRequest, token: &PromptToken) -> PromptOutcome {
    const SCRIPT: &str = r#"Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$form = New-Object System.Windows.Forms.Form
$form.Text = $env:VANTA_PWD_TITLE
$form.StartPosition = 'CenterScreen'
$form.FormBorderStyle = 'FixedDialog'
$form.MaximizeBox = $false
$form.MinimizeBox = $false
$form.TopMost = $true
$form.AutoSize = $true
$form.AutoSizeMode = 'GrowAndShrink'
$form.Padding = New-Object System.Windows.Forms.Padding(12)
$layout = New-Object System.Windows.Forms.TableLayoutPanel
$layout.AutoSize = $true
$layout.ColumnCount = 1
$label = New-Object System.Windows.Forms.Label
$label.Text = $env:VANTA_PWD_DESC
$label.MaximumSize = New-Object System.Drawing.Size(380, 0)
$label.AutoSize = $true
$label.Margin = New-Object System.Windows.Forms.Padding(0, 0, 0, 8)
$box = New-Object System.Windows.Forms.TextBox
$box.UseSystemPasswordChar = $true
$box.Width = 360
$box.Margin = New-Object System.Windows.Forms.Padding(0, 0, 0, 12)
$buttons = New-Object System.Windows.Forms.FlowLayoutPanel
$buttons.FlowDirection = 'RightToLeft'
$buttons.AutoSize = $true
$buttons.Dock = 'Fill'
$ok = New-Object System.Windows.Forms.Button
$ok.Text = $env:VANTA_PWD_OK
$ok.DialogResult = [System.Windows.Forms.DialogResult]::OK
$cancel = New-Object System.Windows.Forms.Button
$cancel.Text = $env:VANTA_PWD_CANCEL
$cancel.DialogResult = [System.Windows.Forms.DialogResult]::Cancel
$buttons.Controls.Add($ok)
$buttons.Controls.Add($cancel)
$layout.Controls.Add($label)
$layout.Controls.Add($box)
$layout.Controls.Add($buttons)
$form.Controls.Add($layout)
$form.AcceptButton = $ok
$form.CancelButton = $cancel
$form.Add_Shown({ $form.Activate(); $box.Focus() })
if ($form.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
  [Console]::Out.Write($box.Text)
  exit 0
}
exit 1"#;
    let mut cmd = platform::command(program);
    cmd.args(["-NoProfile", "-NonInteractive", "-STA", "-Command", SCRIPT])
        .env("VANTA_PWD_TITLE", &req.title)
        .env("VANTA_PWD_DESC", &req.description)
        .env("VANTA_PWD_OK", &req.ok_label)
        .env("VANTA_PWD_CANCEL", &req.cancel_label);
    run_stdout_dialog(cmd, token, &[1])
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn run_stdout_dialog(mut cmd: Command, token: &PromptToken, cancel_codes: &[i32]) -> PromptOutcome {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        return PromptOutcome::Unavailable;
    };
    let Some(mut stdout) = child.stdout.take() else {
        terminate_child(&mut child);
        let _ = child.wait();
        return PromptOutcome::Unavailable;
    };
    if !token.attach(child) {
        return PromptOutcome::Cancelled;
    }

    let mut raw = Vec::new();
    let _ = stdout.read_to_end(&mut raw);
    drop(stdout);

    let status = token.take_child().and_then(|mut c| c.wait().ok());
    if token.is_cancelled() {
        raw.zeroize();
        return PromptOutcome::Cancelled;
    }
    let Some(status) = status else {
        raw.zeroize();
        return PromptOutcome::Unavailable;
    };
    if status.success() {
        while matches!(raw.last(), Some(b'\n' | b'\r')) {
            raw.pop();
        }
        match String::from_utf8(std::mem::take(&mut raw)) {
            Ok(secret) => PromptOutcome::Submitted(Zeroizing::new(secret)),
            Err(err) => {
                let mut bytes = err.into_bytes();
                bytes.zeroize();
                PromptOutcome::Unavailable
            }
        }
    } else if status.code().is_some_and(|c| cancel_codes.contains(&c)) {
        raw.zeroize();
        PromptOutcome::Cancelled
    } else {
        raw.zeroize();
        PromptOutcome::Unavailable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_request() -> PromptRequest {
        PromptRequest {
            title: "Vanta — Terminal password".into(),
            description: "Local\n[sudo] password for user:".into(),
            prompt: "Password:".into(),
            ok_label: "Send".into(),
            cancel_label: "Cancel".into(),
        }
    }

    #[test]
    fn assuan_escaping_and_unescaping() {
        assert_eq!(assuan_escape("100% ok\nline2\r\t!"), "100%25 ok%0Aline2%0D !");
        assert_eq!(
            String::from_utf8(assuan_unescape_bytes("p%25ss%20w%3Ard%ZZ")).unwrap(),
            "p%ss w:rd%ZZ"
        );
        assert!(is_assuan_cancel("ERR 83886179 Operation cancelled <Pinentry>"));
        assert!(is_assuan_cancel("ERR 83886357 Fully canceled"));
        assert!(!is_assuan_cancel("ERR 83886145 No pinentry"));
        assert_eq!(escape_pango("a < b & c > d"), "a &lt; b &amp; c &gt; d");
        assert!(is_gui_pinentry(std::path::Path::new("/usr/bin/pinentry-gnome3")));
        assert!(!is_gui_pinentry(std::path::Path::new("/usr/bin/pinentry-curses")));
        assert!(!is_gui_pinentry(std::path::Path::new("/usr/bin/pinentry-tty")));
    }

    #[cfg(unix)]
    fn write_mock_script(name: &str, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::temp_dir().join(format!("vanta-pinentry-test-{}-{name}.sh", std::process::id()));
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    #[cfg(unix)]
    fn pinentry_submit_cancel_error_and_external_cancel() {
        let req = sample_request();
        let active = ActivePrompt::default();

        // 1. Successful submission with percent-encoded characters and status/comment lines.
        let ok_script = write_mock_script(
            "ok",
            r##"echo "OK Pleased to meet you"
while IFS= read -r line; do
  case "$line" in
    GETPIN)
      echo "# comment"
      echo "S PROGRESS"
      echo "D s3cr%25t p%3Ass"
      echo "OK"
      ;;
    BYE)
      echo "OK closing"
      exit 0
      ;;
    *)
      echo "OK"
      ;;
  esac
done"##,
        );
        let token = active.begin(1);
        let res = run_pinentry(&ok_script.display().to_string(), &req, &token);
        drop(token);
        assert_eq!(res, PromptOutcome::Submitted(Zeroizing::new("s3cr%t p:ss".into())));
        let _ = std::fs::remove_file(&ok_script);

        // 2. User cancelled.
        let cancel_script = write_mock_script(
            "cancel",
            r#"echo "OK Pleased to meet you"
while IFS= read -r line; do
  case "$line" in
    GETPIN) echo "ERR 83886179 Operation cancelled <Pinentry>" ;;
    BYE) echo "OK"; exit 0 ;;
    *) echo "OK" ;;
  esac
done"#,
        );
        let token = active.begin(2);
        let res = run_pinentry(&cancel_script.display().to_string(), &req, &token);
        drop(token);
        assert_eq!(res, PromptOutcome::Cancelled);
        let _ = std::fs::remove_file(&cancel_script);

        // 3. Backend unavailable (e.g. cannot connect to display/DBus).
        let fail_script = write_mock_script(
            "fail",
            r#"echo "OK Pleased to meet you"
while IFS= read -r line; do
  case "$line" in
    GETPIN) echo "ERR 83886145 No pinentry" ;;
    BYE) echo "OK"; exit 0 ;;
    *) echo "OK" ;;
  esac
done"#,
        );
        let token = active.begin(3);
        let res = run_pinentry(&fail_script.display().to_string(), &req, &token);
        drop(token);
        assert_eq!(res, PromptOutcome::Unavailable);
        let _ = std::fs::remove_file(&fail_script);

        // 4. External cancel while GETPIN is waiting.
        let wait_script = write_mock_script(
            "wait",
            r#"echo "OK Pleased to meet you"
while IFS= read -r line; do
  case "$line" in
    GETPIN) exec sleep 30 ;;
    BYE) echo "OK"; exit 0 ;;
    *) echo "OK" ;;
  esac
done"#,
        );
        let active_clone = active.clone();
        let script_str = wait_script.display().to_string();
        let started = std::time::Instant::now();
        let handle = std::thread::spawn(move || {
            let token = active_clone.begin(4);
            run_pinentry(&script_str, &sample_request(), &token)
        });
        std::thread::sleep(std::time::Duration::from_millis(120));
        active.cancel(Some(4));
        assert_eq!(handle.join().unwrap(), PromptOutcome::Cancelled);
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "external cancel took too long");
        let _ = std::fs::remove_file(&wait_script);
    }
}
