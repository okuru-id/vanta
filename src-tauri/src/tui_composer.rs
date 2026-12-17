use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

#[derive(Clone, Default)]
pub(super) struct Draft {
    pub text: String,
    pub images: Vec<PathBuf>,
}

impl Draft {
    pub fn label(&self) -> String {
        let mut label = self.text.clone();
        for path in &self.images {
            if !label.is_empty() {
                label.push('\n');
            }
            label.push_str(&format!(
                "[Gambar: {}]",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
        label
    }
}

fn image_path(name: &str) -> bool {
    matches!(
        name.rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp"
    )
}

fn image_block(path: &Path) -> Result<Value, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("Pilih file gambar biasa.".into());
    }
    let mut data = vec![];
    file.take((10 << 20) + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > 10 << 20 {
        return Err("Ukuran gambar maksimal 10 MiB.".into());
    }
    let mime = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if data.starts_with(&[255, 216, 255]) {
        "image/jpeg"
    } else if data.starts_with(b"GIF89a") || data.starts_with(b"GIF87a") {
        "image/gif"
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return Err("Format gambar harus PNG, JPEG, GIF, atau WebP.".into());
    };
    Ok(json!({"type":"image","mimeType":mime,"data":STANDARD.encode(data)}))
}

#[derive(Default)]
pub(super) struct Composer {
    pub files: Vec<String>,
    pub skills: Vec<AgentSkill>,
    pub images: Vec<PathBuf>,
    pub supports_images: bool,
}

fn token(editor: &TextArea<'_>) -> String {
    let (row, col) = editor.cursor();
    let before: String = editor.lines()[row].chars().take(col).collect();
    if row == 0 && before.starts_with("/image ") {
        return before;
    }
    before
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or("")
        .to_string()
}

pub(super) fn skill_token(name: &str) -> String {
    if name.contains(char::is_whitespace) {
        format!(r#"$"{name}""#)
    } else {
        format!("${name}")
    }
}

impl Composer {
    pub fn suggestions(&self, editor: &TextArea<'_>) -> Vec<(String, String)> {
        let word = token(editor);
        let (prefix, query) = if let Some(q) = word.strip_prefix("/image ") {
            ("/image ", q)
        } else if let Some(q) = word.strip_prefix('@') {
            ("@", q)
        } else if let Some(q) = word.strip_prefix('$') {
            let query = q.to_lowercase();
            return self
                .skills
                .iter()
                .filter(|s| s.name.to_lowercase().contains(&query))
                .map(|s| {
                    let key = skill_token(&s.name);
                    let label = format!("{key}  {}", s.description);
                    (key, label)
                })
                .collect();
        } else {
            return vec![];
        };
        let query = query.to_lowercase();
        let mut matches: Vec<_> = self
            .files
            .iter()
            .filter(|p| (prefix == "@" || image_path(p)) && p.to_lowercase().contains(&query))
            .take(100)
            .map(|p| {
                let key = if prefix == "@" && p.contains(char::is_whitespace) {
                    format!("@\"{p}\"")
                } else {
                    format!("{prefix}{p}")
                };
                (key.clone(), key)
            })
            .collect();
        // A fully typed path takes precedence over substring matches.
        if let Some(index) = matches.iter().position(|(key, _)| key == &word) {
            matches.swap(0, index);
        }
        matches
    }

    pub fn complete(editor: &mut TextArea<'static>, key: &str) {
        let word = token(editor);
        for _ in word.chars() {
            editor.delete_char();
        }
        while editor.lines()[editor.cursor().0]
            .chars()
            .nth(editor.cursor().1)
            .is_some_and(|c| !c.is_whitespace())
        {
            editor.delete_next_char();
        }
        editor.insert_str(format!("{key} "));
    }

    pub fn attach(&mut self, dir: &str, name: &str) -> Result<(), String> {
        if !self.supports_images {
            return Err("Agent ini tidak mendukung gambar.".into());
        }
        let path = Path::new(dir).join(name.trim().trim_matches('"'));
        if !path.is_file() {
            return Err(format!("File tidak ditemukan: {}", path.display()));
        }
        image_block(&path)?;
        if !self.images.contains(&path) {
            self.images.push(path);
        }
        Ok(())
    }

    pub fn prompt(
        &self,
        dir: &str,
        draft: &Draft,
        mut text: String,
        leading: Option<&AgentSkill>,
    ) -> Result<Vec<Value>, String> {
        static REFERENCES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r#"(?:^|\s)([@$])(?:"([^"\n]+)"|([^\s"]+))"#).unwrap()
        });
        let mut paths: Vec<_> = leading
            .into_iter()
            .map(|s| PathBuf::from(&s.path))
            .collect();
        let mut skills = vec![];
        for cap in REFERENCES.captures_iter(&draft.text) {
            let name = cap.get(2).or_else(|| cap.get(3)).unwrap().as_str();
            if &cap[1] == "@" {
                let path = Path::new(dir).join(name);
                if Path::new(name).components().all(|c| {
                    matches!(
                        c,
                        std::path::Component::Normal(_) | std::path::Component::CurDir
                    )
                }) && path.is_file()
                    && path.canonicalize().is_ok_and(|p| p.starts_with(dir))
                {
                    paths.push(path);
                }
            } else if let Some(s) = self
                .skills
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(name))
            {
                if !paths.contains(&PathBuf::from(&s.path)) {
                    paths.push(PathBuf::from(&s.path));
                    skills.push(format!("{} ({})", s.name, s.path));
                }
            }
        }
        if !skills.is_empty() {
            text = format!("Referenced skills: {}\n\n{text}", skills.join(", "));
        }
        let mut prompt = vec![json!({"type":"text","text":text})];
        for path in &draft.images {
            if !self.supports_images {
                return Err("Agent ini tidak mendukung gambar.".into());
            }
            prompt.push(image_block(path)?);
        }
        paths.sort();
        paths.dedup();
        for path in paths {
            let uri = url::Url::from_file_path(&path).map_err(|_| "Path file tidak valid")?;
            prompt.push(json!({"type":"resource_link","uri":uri.as_str(),"name":path.file_name().unwrap_or_default().to_string_lossy()}));
        }
        Ok(prompt)
    }
}
