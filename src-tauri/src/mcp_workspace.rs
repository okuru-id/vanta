//! Tool ACP untuk data workspace. Tidak ada perintah untuk berpindah menu.
use crate::profile::{self, Config, Profile};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Service {
    Ssh,
    Proxy,
    Snippets,
    Logs,
}

impl Service {
    pub const ALL: [Self; 4] = [Self::Ssh, Self::Proxy, Self::Snippets, Self::Logs];

    pub fn name(self) -> &'static str {
        match self {
            Self::Ssh => "vanta-ssh",
            Self::Proxy => "vanta-proxy",
            Self::Snippets => "vanta-snippets",
            Self::Logs => "vanta-logs",
        }
    }

    pub fn flag(self) -> &'static str {
        match self {
            Self::Ssh => "--mcp-ssh",
            Self::Proxy => "--mcp-proxy",
            Self::Snippets => "--mcp-snippets",
            Self::Logs => "--mcp-logs",
        }
    }

    pub fn from_flag(flag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.flag() == flag)
    }

    pub fn instructions(self) -> &'static str {
        match self {
            Self::Ssh => "Kelola profil terminal SSH tanpa pindah menu. Gunakan ssh_list untuk id. Ubah profil atau sesi hanya atas permintaan pengguna. Kredensial diisi di Vanta, jangan minta lewat chat.",
            Self::Proxy => "Kelola proxy Vanta tanpa pindah menu. Uji atau ubah Proxy Exit hanya atas permintaan pengguna. Proxy Exit tidak mengubah proxy sistem.",
            Self::Snippets => "Kelola snippet tersimpan tanpa membuka menu atau menjalankan perintah. Hanya ubah atas permintaan pengguna. Jangan simpan rahasia dalam perintah.",
            Self::Logs => "Baca riwayat aktivitas lokal Vanta tanpa membuka menu. Gunakan filter level untuk memeriksa error dan anomali.",
        }
    }

    pub fn tools(self) -> Value {
        let text = json!({"type":"string"});
        let required_text = json!({"type":"string","minLength":1});
        let id = json!({"id":required_text});
        let tool = |name: &str, description: &str, props: Value, required: &[&str]| {
            json!({"name":name, "description":description, "inputSchema":{
                "type":"object","properties":props,"required":required,"additionalProperties":false
            }})
        };
        let edit = |mut props: Value| {
            props["id"] = required_text.clone();
            props
        };
        match self {
            Self::Ssh => {
                let fields = json!({
                    "name":text,"group":text,"host":required_text,"user":required_text,
                    "port":{"type":"integer","minimum":1,"maximum":65535},
                    "auth":{"type":"string","enum":["password","key"]},"key_path":text
                });
                json!([
                    tool("ssh_list","Daftar profil terminal SSH tanpa password dan private key. SSH Exit ada di vpn_list.",json!({}),&[]),
                    tool("ssh_add","Tambah profil SSH. Port bawaan 22. Isi kredensial langsung di Vanta.",fields.clone(),&["host","user"]),
                    tool("ssh_edit","Ubah field tertentu dari profil SSH. Perubahan tujuan dengan rahasia tersimpan harus dilakukan di Vanta.",edit(fields),&["id"]),
                    tool("ssh_delete","Hapus profil SSH dan rahasianya setelah semua tab profil ditutup.",id.clone(),&["id"]),
                    tool("ssh_sessions","Tab terminal SSH beserta id profil dan nomor tab. Tab terbuka belum memastikan login berhasil.",json!({}),&[]),
                    tool("ssh_connect","Mulai sesi SSH di tab latar belakang. Login interaktif diselesaikan di Terminal.",id.clone(),&["id"]),
                    tool("ssh_ubuntu_upgrade","Perbarui paket pada rilis Ubuntu yang terpasang, melalui tab SSH baru dengan host key yang sudah dikenal. Gunakan hanya atas permintaan pengguna. Selesaikan prompt login atau sudo di Vanta, lalu cek hasil dan kebutuhan reboot dengan ssh_ubuntu_upgrade_status.",id.clone(),&["id"]),
                    tool("ssh_ubuntu_upgrade_status","Cek status pembaruan Ubuntu untuk id profil dan nomor tab yang dikembalikan ssh_ubuntu_upgrade.",json!({"id":required_text,"tab":{"type":"integer","minimum":1}}),&["id","tab"]),
                    tool("ssh_disconnect","Tutup satu tab SSH beserta panelnya. Cocokkan id profil dan tab dari ssh_sessions.",json!({"id":required_text,"tab":{"type":"integer","minimum":1}}),&["id","tab"])
                ])
            }
            Self::Proxy => {
                let url = json!({"url":required_text});
                json!([
                    tool(
                        "proxy_list",
                        "Daftar URL proxy, hasil uji terakhir, dan Proxy Exit aktif.",
                        json!({}),
                        &[]
                    ),
                    tool(
                        "proxy_add",
                        "Simpan satu URL proxy HTTP, HTTPS atau SOCKS5 dengan IP publik dan port, tanpa kredensial.",
                        url.clone(),
                        &["url"]
                    ),
                    tool(
                        "proxy_edit",
                        "Ganti URL proxy nonaktif. Riwayat uji lama dihapus.",
                        json!({"url":required_text,"new_url":required_text}),
                        &["url", "new_url"]
                    ),
                    tool(
                        "proxy_delete",
                        "Hapus satu proxy nonaktif dari daftar.",
                        url.clone(),
                        &["url"]
                    ),
                    tool(
                        "proxy_check",
                        "Uji satu proxy tersimpan melalui layanan pemeriksa IP Vanta.",
                        url.clone(),
                        &["url"]
                    ),
                    tool(
                        "proxy_connect",
                        "Uji dan aktifkan Proxy Exit khusus Vanta jika HTTPS lolos. Proxy sistem tetap.",
                        url.clone(),
                        &["url"]
                    ),
                    tool(
                        "proxy_disconnect",
                        "Putuskan Proxy Exit aktif jika URL cocok.",
                        url.clone(),
                        &["url"]
                    )
                ])
            }
            Self::Snippets => {
                let fields = json!({"name":required_text,"tag":text,"favorite":{"type":"boolean"},"command":required_text});
                json!([
                    tool(
                        "snippet_list",
                        "Daftar id, nama, tag dan favorit snippet tanpa isi perintah.",
                        json!({}),
                        &[]
                    ),
                    tool(
                        "snippet_add",
                        "Simpan perintah tanpa menjalankannya. Pakai {{nama}} untuk variabel. Jangan simpan rahasia.",
                        fields.clone(),
                        &["name", "command"]
                    ),
                    tool(
                        "snippet_edit",
                        "Ubah field yang dikirim saja tanpa menjalankan perintah. Jangan simpan rahasia.",
                        edit(fields),
                        &["id"]
                    ),
                    tool("snippet_delete", "Hapus snippet berdasarkan id.", id.clone(), &["id"])
                ])
            }
            Self::Logs => json!([tool(
                "logs_list",
                "Baca aktivitas terbaru, berurutan dari yang terbaru. Waktu dalam milidetik Unix. Default 50.",
                json!({
                    "level":{"type":"string","enum":["info","warning","error","anomaly"]},
                    "source":required_text,"action":required_text,"profile_id":required_text,
                    "limit":{"type":"integer","minimum":1,"maximum":200}
                }),
                &[]
            )]),
        }
    }

    pub fn call(self, app: &AppHandle, tools: &Value, name: &str, args: &Value) -> Value {
        let empty = json!({});
        let args = if args.is_null() { &empty } else { args };
        match self.execute(app, tools, name, args) {
            Ok(response) => response,
            Err(error) => json!({"content":[{"type":"text","text":error}],"isError":true}),
        }
    }

    fn execute(self, app: &AppHandle, tools: &Value, name: &str, args: &Value) -> Result<Value, String> {
        if !crate::db::master_status()?.unlocked {
            return Err("Buka kunci Vanta terlebih dahulu.".into());
        }
        validate(tools, name, args)?;
        let ui = |action: &str, data: &Value| crate::browser::ask_ui(app, "workspace-tool", json!({"name":action,"args":data}));
        let result = match self {
            Self::Logs => {
                let rows = crate::activity_log::activity_log_list()?;
                Value::Array(filter_logs(rows.into_iter().rev().map(|row| json!(row)), args))
            }
            Self::Ssh if name == "ssh_list" => Value::Array(profile::try_load()?.iter().filter_map(ssh_summary).collect()),
            Self::Ssh if matches!(name, "ssh_add" | "ssh_edit" | "ssh_delete") => {
                let old = if name == "ssh_add" { None } else { Some(ssh_profile(args)?) };
                let (id, result) = if let Some(p) = old.as_ref().filter(|_| name == "ssh_delete") {
                    let check = ui("ssh_require_closed", args);
                    if check["isError"] == true {
                        return Ok(check);
                    }
                    profile::delete(app, &p.id, Some(p))?;
                    (p.id.clone(), json!({"id":p.id,"deleted":true}))
                } else {
                    let next = ssh_update(old.as_ref(), args)?;
                    let saved = profile::save(app, next, None, old.as_ref())?;
                    (saved.id.clone(), ssh_summary(&saved).ok_or("Profil SSH tidak valid.")?)
                };
                let _ = app.emit_to("main", "mcp-profile-changed", id);
                result
            }
            Self::Ssh if matches!(name, "ssh_connect" | "ssh_ubuntu_upgrade") => {
                let p = ssh_profile(args)?;
                p.validate()?;
                return Ok(ui(name, &json!({"id":p.id,"name":p.label()})));
            }
            _ => return Ok(ui(name, args)),
        };
        Ok(json!({"content":[{"type":"text","text":result.to_string()}]}))
    }
}

// Hanya skema datar di atas yang diterima. Tolak tool lintas server dan field tambahan
// sebelum mengirim apa pun ke webview.
fn validate(tools: &Value, name: &str, args: &Value) -> Result<(), String> {
    let definition = tools
        .as_array()
        .and_then(|items| items.iter().find(|t| t["name"] == name))
        .ok_or("Tool tidak dikenal.")?;
    let schema = &definition["inputSchema"];
    let args = args.as_object().ok_or("Argumen harus berupa objek.")?;
    for key in schema["required"].as_array().unwrap() {
        if !args.contains_key(key.as_str().unwrap()) {
            return Err(format!("Field {key} wajib diisi."));
        }
    }
    if matches!(name, "ssh_edit" | "snippet_edit") && args.len() < 2 {
        return Err("Tidak ada perubahan.".into());
    }
    for (key, value) in args {
        let field = schema["properties"].get(key).ok_or("Field tidak dikenal.")?;
        let valid = match field["type"].as_str() {
            Some("string") => value.as_str().is_some_and(|s| {
                (field["minLength"] != 1 || !s.trim().is_empty())
                    && field["enum"].as_array().is_none_or(|options| options.contains(value))
            }),
            Some("integer") => value.as_u64().is_some_and(|n| {
                n >= field["minimum"].as_u64().unwrap_or(0) && n <= field["maximum"].as_u64().unwrap_or(u64::MAX)
            }),
            Some("boolean") => value.is_boolean(),
            _ => false,
        };
        if !valid {
            return Err(format!("Nilai {key} tidak valid."));
        }
    }
    Ok(())
}

fn ssh_profile(args: &Value) -> Result<Profile, String> {
    profile::try_load()?
        .into_iter()
        .find(|p| args["id"] == p.id && matches!(p.config, Config::Ssh(_)))
        .ok_or_else(|| "Profil terminal SSH tidak ditemukan.".into())
}

fn ssh_summary(p: &Profile) -> Option<Value> {
    let Config::Ssh(s) = &p.config else { return None };
    Some(json!({"id":p.id,"name":p.label(),"group":p.group,"host":s.host,"port":s.port,"user":s.user,"auth":s.auth}))
}

fn ssh_update(old: Option<&Profile>, args: &Value) -> Result<Profile, String> {
    let mut data = old.map(|p| json!(p)).unwrap_or_else(|| json!({"kind":"ssh"}));
    for (field, value) in args.as_object().ok_or("Argumen tidak valid.")? {
        if field != "id" {
            data[field] = value.clone();
        }
    }
    serde_json::from_value(data).map_err(|_| "Profil SSH tidak valid.".into())
}

fn filter_logs(rows: impl Iterator<Item = Value>, args: &Value) -> Vec<Value> {
    let limit = args["limit"].as_u64().unwrap_or(50) as usize;
    rows.filter(|row| {
        [
            ("level", "level"),
            ("source", "source"),
            ("action", "action"),
            ("profile_id", "profileId"),
        ]
        .iter()
        .all(|(arg, key)| args.get(*arg).is_none_or(|filter| filter == &row[*key]))
    })
    .take(limit)
    .collect()
}
