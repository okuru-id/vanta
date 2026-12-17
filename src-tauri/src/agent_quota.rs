use super::*;

pub(super) enum Source {
    Codex(Option<String>),
    Agy,
    Claude(String),
    Unsupported,
}

impl Source {
    pub fn new(profile: &Profile, env: &HashMap<String, String>) -> Self {
        let cmd = &profile.command;
        if cmd.to_ascii_lowercase().contains("claude") {
            Self::Claude(profile.id.clone())
        } else if cmd.split_whitespace().next() == Some("agy") && profile.account.trim().is_empty()
        {
            Self::Agy
        } else if regex::Regex::new(r"\bcodex\b").unwrap().is_match(cmd) {
            Self::Codex(
                env.get("CODEX_HOME")
                    .cloned()
                    .or_else(|| std::env::var("CODEX_HOME").ok())
                    .filter(|s| !s.is_empty()),
            )
        } else {
            Self::Unsupported
        }
    }

    pub fn read(&self) -> Result<Value, String> {
        match self {
            Self::Codex(home) => Ok(codex_quota(home.clone())),
            Self::Agy => {
                let output = platform::command("agy")
                    .args(["usage", "--json"])
                    .stdin(Stdio::null())
                    .output()
                    .map_err(|e| e.to_string())?;
                parse_agy_quota(&output.stdout, &output.stderr)
            }
            Self::Claude(id) => {
                let raw = crate::db::kv_get("vanta-claude-quota".into())?.unwrap_or_default();
                let cache = serde_json::from_str::<Value>(&raw).unwrap_or_default();
                Ok(claude_windows(&cache[id], &Value::Null))
            }
            Self::Unsupported => Ok(Value::Null),
        }
    }
}

fn claude_windows(windows: &Value, single: &Value) -> Value {
    let mut rows = Vec::new();
    let mut add = |name: &str, w: &Value| {
        let Some(used) = w["utilization"].as_f64() else {
            return;
        };
        let label = match name {
            "five_hour" => "5h",
            "seven_day" => "7d",
            "seven_day_opus" => "7d Opus",
            "seven_day_sonnet" => "7d Sonnet",
            _ => name,
        };
        let fraction = if used > 1.0 { used / 100.0 } else { used };
        rows.push(json!({"label": label, "remaining": 1.0 - fraction, "resets": w["resetsAt"]}));
    };
    for (name, w) in windows.as_object().into_iter().flatten() {
        add(name, w);
    }
    if let Some(name) = single["rateLimitType"].as_str() {
        if windows[name].is_null() {
            add(name, single);
        }
    }
    Value::Array(rows)
}

#[derive(Default)]
pub(super) struct Reading {
    pub summary: String,
    pub lines: Vec<String>,
    live: Value,
}

impl Reading {
    pub fn update_claude(&mut self, event: &Value) {
        let rows = claude_windows(&event["unifiedWindows"], event);
        for row in rows.as_array().unwrap() {
            self.live[row["label"].as_str().unwrap()] = row.clone();
        }
    }

    pub fn refresh(&mut self, result: Result<Value, String>) {
        self.summary.clear();
        self.lines.clear();
        let mut rows = match result {
            Ok(Value::Array(rows)) => rows,
            Ok(_) => {
                self.lines
                    .push("Kuota belum didukung untuk agent ini".into());
                return;
            }
            Err(_) => {
                self.lines.push("Gagal membaca kuota agent".into());
                return;
            }
        };
        for (label, row) in self.live.as_object().into_iter().flatten() {
            rows.retain(|r| r["label"] != *label);
            rows.push(row.clone());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        for row in &rows {
            let Some(left) = row["remaining"].as_f64() else {
                continue;
            };
            let label: String = row["label"]
                .as_str()
                .unwrap_or("Agent")
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect();
            let reset = &row["resets"];
            let seconds = reset
                .as_i64()
                .or_else(|| {
                    Some(
                        chrono::DateTime::parse_from_rfc3339(reset.as_str()?)
                            .ok()?
                            .timestamp(),
                    )
                })
                .map(|t| t.saturating_sub(now));
            let percent = if seconds.is_some_and(|s| s <= 0) {
                100.0
            } else {
                (100.0 * left.clamp(0.0, 1.0)).round()
            };
            let item = format!("{label} {percent}%");
            if self.summary.is_empty() {
                self.summary.push_str("Sisa ");
            } else {
                self.summary.push_str(" · ");
            }
            self.summary.push_str(&item);
            let when = match seconds {
                None => String::new(),
                Some(s) if s <= 0 => " · sudah reset".into(),
                Some(s) => {
                    let m = s.saturating_add(59) / 60;
                    let time = if m >= 1440 {
                        format!("{}d {}h", m / 1440, m % 1440 / 60)
                    } else if m >= 60 {
                        format!("{}h {}m", m / 60, m % 60)
                    } else {
                        format!("{m}m")
                    };
                    format!(" · reset dalam {time}")
                }
            };
            self.lines.push(format!("Sisa kuota {item}{when}"));
        }
        if self.lines.is_empty() {
            self.lines
                .push("Belum ada data kuota dari sesi agent".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_claude_windows_override_cached_values() {
        let cached = claude_windows(
            &json!({"five_hour":{"utilization":0.9},"seven_day":{"utilization":35}}),
            &Value::Null,
        );
        let mut reading = Reading::default();
        reading.update_claude(&json!({"rateLimitType":"five_hour","utilization":0.2,
            "unifiedWindows":{"seven_day_opus":{"utilization":12}}}));
        reading.refresh(Ok(cached));
        assert_eq!(reading.summary, "Sisa 7d 65% · 5h 80% · 7d Opus 88%");
    }

    #[test]
    fn agy_iso_reset_and_invalid_buckets() {
        let mut reading = Reading::default();
        reading.refresh(Ok(json!([{"remaining":null},{"label":"Weekly","remaining":0.0,"resets":"2020-12-12T00:00:00Z"}])));
        assert_eq!(reading.lines, ["Sisa kuota Weekly 100% · sudah reset"]);
    }
}
