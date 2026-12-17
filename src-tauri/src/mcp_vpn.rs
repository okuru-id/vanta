//! Kelola VPN dari agent ACP tanpa menavigasi jendela Vanta.
use crate::profile::{self, Config, Profile};
use crate::session::{self, Phase};
use crate::tray::MeshState;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

pub const INSTRUCTIONS: &str = "Kelola VPN Vanta tanpa membuka menu. Gunakan vpn_list untuk memilih id dan memeriksa phase. Ubah, hapus, sambungkan atau putuskan hanya sesuai permintaan pengguna. Jangan minta rahasia lewat chat. Pengguna bisa mengisi rahasia di Vanta.";

pub fn tools() -> Value {
    let obj = |props: Value, required: &[&str]| {
        json!({
            "type": "object", "properties": props, "required": required, "additionalProperties": false
        })
    };
    let id = json!({ "type": "string", "minLength": 1, "description": "ID dari vpn_list." });
    let secret = json!({"type":"string", "description":"Password, passphrase, private key, auth key atau setup key baru. Edit biasa mempertahankan rahasia. Untuk mengalihkan kredensial ke server lain, isi ulang di Vanta."});
    let string = json!({"type":"string"});
    let boolean = json!({"type":"boolean"});
    let mut fields = json!({
        "name": string, "group": string, "auto_reconnect": boolean,
        "host": string, "port": {"type":"integer","minimum":1,"maximum":65535},
        "username": string, "trusted_certs": {"type":"array","items":string},
        "set_routes": boolean, "set_dns": boolean, "pppd_use_peerdns": boolean,
        "exit_node": {"description":"FortiGate memakai boolean, Tailscale memakai nama/IP.", "type":["boolean","string"]},
        "user": string, "auth":{"type":"string","enum":["password","key"]}, "key_path": string,
        "config": {"type":"string","description":"Isi .conf WireGuard atau .ovpn OpenVPN."},
        "account_id": string, "login_server": string, "hostname": string, "exit_node_allow_lan": boolean,
        "accept_routes": boolean, "accept_dns": boolean, "management_url": string, "nb_profile": string
    });
    let changes = obj(fields.clone(), &[]);
    fields["kind"] = json!({"type":"string","enum":["fortigate","ssh_exit","wireguard","openvpn","tailscale","netbird"]});
    let by_id = obj(json!({"id":id}), &["id"]);
    json!([
        {"name":"vpn_list","description":"Daftar VPN beserta id, name, kind, group, auto_reconnect dan phase. Tidak termasuk terminal SSH.","inputSchema":obj(json!({}), &[])},
        {"name":"vpn_add","description":"Tambah VPN. FortiGate memerlukan host dan username, ssh_exit host dan user, WireGuard/OpenVPN config, NetBird dapat memakai nb_profile, Tailscale account_id.",
         "inputSchema":obj(json!({"profile":obj(fields, &["kind"]), "secret":secret}), &["profile"])},
        {"name":"vpn_edit","description":"Ubah sebagian field sesuai jenis VPN. id dan kind tetap. Gunakan changes kosong untuk mengganti secret saja.",
         "inputSchema":obj(json!({"id":id, "changes":changes, "secret":secret}), &["id","changes"])},
        {"name":"vpn_delete","description":"Hapus profil VPN yang sudah terputus beserta rahasianya.","inputSchema":by_id},
        {"name":"vpn_connect","description":"Mulai koneksi dengan kredensial tersimpan. Periksa hasil lewat vpn_list. Login penyedia mungkin diperlukan.","inputSchema":by_id},
        {"name":"vpn_disconnect","description":"Putuskan koneksi VPN aktif berdasarkan id. Periksa hasil lewat vpn_list.","inputSchema":by_id}
    ])
}

fn is_vpn(p: &Profile) -> bool {
    !matches!(p.config, Config::Ssh(_))
}

fn summary(p: &Profile) -> Value {
    json!({"id":p.id, "name":p.label(), "kind":p.config.kind(), "group":p.group, "auto_reconnect":p.auto_reconnect})
}

fn parse_profile(input: &Value, current: Option<&Profile>) -> Result<Profile, String> {
    let changes = input.as_object().ok_or("Profil harus berupa objek.")?;
    if changes.contains_key("id") || (current.is_some() && changes.contains_key("kind")) {
        return Err("id ditentukan Vanta dan kind tidak bisa diubah.".into());
    }
    let mut data = match current {
        Some(p) => serde_json::to_value(p).map_err(|_| "Gagal membaca profil.")?,
        None => json!({}),
    };
    data.as_object_mut().unwrap().extend(changes.clone());
    let p: Profile = serde_json::from_value(data).map_err(|_| "Jenis atau nilai field VPN tidak valid.")?;
    if !is_vpn(&p) {
        return Err("Terminal SSH bukan profil VPN.".into());
    }
    // Serde mengabaikan field tak dikenal secara default. Jangan laporkan sukses untuk typo.
    let known = serde_json::to_value(&p).map_err(|_| "Gagal membaca profil.")?;
    if changes.keys().any(|k| known.get(k).is_none()) {
        return Err("Field tidak dikenal untuk jenis VPN ini.".into());
    }
    Ok(p)
}

fn find(args: &Value) -> Result<Profile, String> {
    let id = args["id"].as_str().filter(|s| !s.trim().is_empty()).ok_or("id wajib diisi.")?;
    profile::try_load()?
        .into_iter()
        .find(|p| p.id == id && is_vpn(p))
        .ok_or_else(|| "VPN tidak ditemukan.".into())
}

fn phase(app: &AppHandle, p: &Profile) -> Phase {
    MeshState::for_profiles(std::slice::from_ref(p)).phase(p, &session::statuses(app.state()))
}

fn execute(app: &AppHandle, name: &str, args: &Value) -> Result<Value, String> {
    if !crate::db::master_status()?.unlocked {
        return Err("Buka kunci Vanta terlebih dahulu.".into());
    }
    let allowed: &[&str] = match name {
        "vpn_list" => &[],
        "vpn_add" => &["profile", "secret"],
        "vpn_edit" => &["id", "changes", "secret"],
        "vpn_delete" | "vpn_connect" | "vpn_disconnect" => &["id"],
        _ => return Err("Tool VPN tidak dikenal.".into()),
    };
    if !(name == "vpn_list" && args.is_null()) && !args.as_object().is_some_and(|o| o.keys().all(|k| allowed.contains(&k.as_str()))) {
        return Err("Argumen tidak valid.".into());
    }
    match name {
        "vpn_list" => {
            let profiles = profile::try_load()?;
            let mesh = MeshState::for_profiles(&profiles);
            let snaps = session::statuses(app.state());
            Ok(Value::Array(
                profiles
                    .iter()
                    .filter(|p| is_vpn(p))
                    .map(|p| {
                        let mut row = summary(p);
                        row["phase"] = json!(mesh.phase(p, &snaps));
                        row
                    })
                    .collect(),
            ))
        }
        "vpn_add" | "vpn_edit" => {
            let secret = args
                .get("secret")
                .map(|v| v.as_str().ok_or("secret harus berupa string."))
                .transpose()?
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned);
            let current = if name == "vpn_edit" { Some(find(args)?) } else { None };
            let input = if current.is_some() { &args["changes"] } else { &args["profile"] };
            let p = parse_profile(input, current.as_ref())?;
            if input == &json!({}) && secret.is_none() {
                return Err("Tidak ada perubahan.".into());
            }
            let saved = profile::save(app, p, secret, current.as_ref())?;
            let _ = app.emit("mcp-profile-changed", &saved.id);
            Ok(summary(&saved))
        }
        "vpn_delete" => {
            let p = find(args)?;
            if !matches!(phase(app, &p), Phase::Disconnected | Phase::Error) {
                return Err("Putuskan VPN ini sebelum menghapusnya.".into());
            }
            profile::delete(app, &p.id, Some(&p))?;
            let _ = app.emit("mcp-profile-changed", &p.id);
            Ok(json!({"id":p.id,"deleted":true}))
        }
        "vpn_connect" | "vpn_disconnect" => {
            let p = find(args)?;
            let connect = name == "vpn_connect";
            let state = phase(app, &p);
            // down pada mesh berlaku untuk seluruh daemon, jadi cocokkan akun aktif dahulu.
            let allowed = if connect {
                matches!(state, Phase::Disconnected | Phase::Error)
            } else {
                matches!(state, Phase::Connecting | Phase::Connected | Phase::Reconnecting)
            };
            if !allowed {
                return Err("Status koneksi tidak sesuai. Periksa vpn_list.".into());
            }
            session::set_connected(app, &p, connect).map_err(|e| match p.config {
                // Keluaran CLI bisa berisi tautan login.
                Config::Tailscale(_) | Config::Netbird(_) => "Operasi gagal. Periksa Log di Vanta.".into(),
                _ => e,
            })?;
            Ok(json!({"id":p.id,"phase":phase(app,&p)}))
        }
        _ => Err("Tool VPN tidak dikenal.".into()),
    }
}

pub fn call_tool(app: &AppHandle, name: &str, args: &Value) -> Value {
    match execute(app, name, args) {
        Ok(v) => json!({"content":[{"type":"text","text":v.to_string()}]}),
        Err(message) => json!({"content":[{"type":"text","text":message}],"isError":true}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advertises_only_vpn_profiles_and_supported_fields() {
        let tools = tools();
        let schema = &tools[1]["inputSchema"]["properties"]["profile"];
        let kinds = schema["properties"]["kind"]["enum"].as_array().unwrap();
        assert_eq!(kinds.len(), 6);
        for kind in kinds {
            let p = parse_profile(&json!({"kind":kind}), None).unwrap();
            for field in serde_json::to_value(&p).unwrap().as_object().unwrap().keys() {
                assert!(field == "id" || schema["properties"].get(field).is_some(), "{kind} {field}");
            }
        }
        assert!(parse_profile(&json!({"kind":"ssh"}), None).is_err());
    }

    #[test]
    fn add_cannot_overwrite_and_edit_cannot_retype_or_ignore_invalid_fields() {
        let mut p = parse_profile(&json!({"kind":"fortigate","host":"vpn.example","username":"u"}), None).unwrap();
        assert!(p.id.is_empty());
        p.id = "p1".into();
        assert!(parse_profile(&json!({"kind":"fortigate","id":"p1"}), None).is_err());
        for patch in [
            json!({"kind":"netbird"}),
            json!({"id":"p2"}),
            json!({"autoReconnect":false}),
            json!({"user":"bad"}),
            json!({"port":-1}),
        ] {
            assert!(parse_profile(&patch, Some(&p)).is_err());
        }
        let edited = parse_profile(&json!({"group":"work","auto_reconnect":false}), Some(&p)).unwrap();
        assert_eq!(edited.id, "p1");
        assert_eq!(edited.group, "work");
        assert!(!edited.auto_reconnect);
        assert!(!profile::credential_target_changed(&p.config, &edited.config));
        let moved = parse_profile(&json!({"host":"other.example"}), Some(&p)).unwrap();
        assert!(profile::credential_target_changed(&p.config, &moved.config));
    }

    #[test]
    fn summaries_omit_credentials_and_inline_keys() {
        let p = parse_profile(
            &json!({"kind":"openvpn","name":"Office","username":"private","config":"<key>private</key>"}),
            None,
        )
        .unwrap();
        assert_eq!(
            summary(&p),
            json!({"id":"","kind":"openvpn","name":"Office","group":"","auto_reconnect":true})
        );
    }

    #[test]
    fn matches_session_status_by_id() {
        let mut vpn = parse_profile(&json!({"kind":"fortigate"}), None).unwrap();
        vpn.id = "p1".into();
        let mesh = MeshState::default();
        let snaps = [session::Snapshot {
            id: "p1".into(),
            phase: Phase::Reconnecting,
            message: "private".into(),
            connected_at: None,
        }];
        assert_eq!(mesh.phase(&vpn, &snaps), Phase::Reconnecting);
        vpn.id = "p2".into();
        assert_eq!(mesh.phase(&vpn, &snaps), Phase::Disconnected);
    }
}
