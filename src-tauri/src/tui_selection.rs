use super::*;
use crossterm::event::{MouseButton::Left, MouseEvent, MouseEventKind::*};
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub(super) struct Selection {
    anchor: Option<Position>,
    end: Position,
    snapshot: Buffer,
    pub notice: Option<String>,
}

impl Selection {
    pub fn clear(&mut self) {
        self.anchor = None;
        self.notice = None;
    }

    pub fn mouse(&mut self, mouse: MouseEvent, area: Rect) {
        let point = Position::new(mouse.column, mouse.row);
        match mouse.kind {
            Down(Left) => {
                self.clear();
                if area.contains(point) {
                    self.anchor = Some(point);
                    self.end = point;
                }
            }
            Drag(Left) | Up(Left) if self.anchor.is_some() && !area.is_empty() => {
                self.end = Position::new(
                    point.x.clamp(area.left(), area.right() - 1),
                    point.y.clamp(area.top(), area.bottom() - 1),
                );
                if mouse.kind == Up(Left) {
                    if self.anchor == Some(self.end) {
                        self.clear();
                        return;
                    }
                    let text = self.range(None);
                    self.notice = Some(if text.trim().is_empty() {
                        "Pilihan kosong".into()
                    } else {
                        copy_text(&text)
                    });
                }
            }
            _ => self.clear(),
        }
    }

    fn range(&self, mut output: Option<&mut Buffer>) -> String {
        let Some(mut start) = self.anchor else {
            return String::new();
        };
        let mut end = self.end;
        if (start.y, start.x) > (end.y, end.x) {
            std::mem::swap(&mut start, &mut end);
        }
        let mut lines = vec![];
        for y in start.y..=end.y {
            let mut line = String::new();
            let mut x = self.snapshot.area.left();
            while x < self.snapshot.area.right() {
                let symbol = self.snapshot[(x, y)].symbol();
                let next = x.saturating_add(symbol.width().max(1) as u16);
                if (y > start.y || next > start.x) && (y < end.y || x <= end.x) {
                    line.push_str(symbol);
                    if let Some(buffer) = output.as_deref_mut() {
                        buffer[(x, y)].set_bg(Color::LightCyan).set_fg(Color::Black);
                    }
                }
                x = next;
            }
            lines.push(line.trim_end().to_string());
        }
        lines.join("\n")
    }

    pub fn render(&mut self, buffer: &mut Buffer, area: Rect) {
        if self.snapshot.area != area {
            self.clear();
            self.snapshot = Buffer::empty(area);
        }
        if self.anchor.is_none() {
            for pos in area.positions() {
                self.snapshot[pos] = buffer[pos].clone();
            }
        } else {
            for pos in area.positions() {
                buffer[pos] = self.snapshot[pos].clone();
            }
            self.range(Some(buffer));
        }
    }
}

fn copy_text(text: &str) -> String {
    #[cfg(target_os = "linux")]
    {
        let available = |key| std::env::var_os(key).is_some_and(|s| !s.is_empty());
        for (display, program, args) in [
            ("WAYLAND_DISPLAY", "wl-copy", &[][..]),
            ("DISPLAY", "xclip", &["-selection", "clipboard"][..]),
            ("DISPLAY", "xsel", &["--clipboard", "--input"][..]),
        ] {
            if !available(display) {
                continue;
            }
            if let Ok(mut child) = Command::new(program)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                let written = child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(text.as_bytes())
                    .is_ok();
                if child.wait().is_ok_and(|s| s.success()) && written {
                    return "Teks disalin".into();
                }
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    if arboard::Clipboard::new()
        .and_then(|mut c| c.set_text(text))
        .is_ok()
    {
        return "Teks disalin".into();
    }
    use base64::{engine::general_purpose::STANDARD, Engine};
    let payload = STANDARD.encode(text);
    if write!(io::stdout(), "\x1b]52;c;{payload}\x07")
        .and_then(|_| io::stdout().flush())
        .is_ok()
    {
        "Salin via OSC 52 · jika diblokir terminal gunakan F2".into()
    } else {
        "Gagal menyalin · gunakan F2".into()
    }
}
