//! Navigasi menu aplikasi dari agent ACP.

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::i18n::tr;

const MENUS: [&str; 5] = ["vpn", "ssh", "proxy", "snippets", "logs"];

pub const INSTRUCTIONS: &str =
    "Buka menu VPN, SSH, Proxy, Snippets, atau Logs di jendela utama Vanta dengan open_menu saat pengguna meminta navigasi.";

pub fn tools() -> Value {
    json!([{
        "name": "open_menu",
        "description": "Buka menu VPN, SSH, Proxy, Snippets, atau Logs di Vanta. Hasil berisi menu yang dipilih di jendela utama.",
        "inputSchema": {
            "type": "object",
            "properties": { "menu": { "type": "string", "enum": MENUS } },
            "required": ["menu"],
            "additionalProperties": false
        }
    }])
}

fn requested_menu(name: &str, args: &Value) -> Result<&'static str, String> {
    if name != "open_menu" {
        return Err(trf!("Tool tidak dikenal: {name}", "Unknown tool: {name}"));
    }
    let menu = args
        .as_object()
        .filter(|obj| obj.len() == 1)
        .and_then(|obj| obj.get("menu"))
        .and_then(Value::as_str);
    MENUS
        .into_iter()
        .find(|candidate| Some(*candidate) == menu)
        .ok_or_else(|| {
            trf!(
                "Pilihan menu: {}.",
                "Available menus: {}.",
                MENUS.join(", ")
            )
        })
}

pub fn call_tool(app: &AppHandle, name: &str, args: &Value) -> Value {
    let result = (|| {
        let menu = requested_menu(name, args)?;
        if !crate::db::master_status()?.unlocked {
            return Err(tr("Buka kunci Vanta terlebih dahulu.", "Unlock Vanta first.").into());
        }
        let handle = app.clone();
        app.run_on_main_thread(move || crate::tray::show_window(&handle))
            .map_err(|err| err.to_string())?;
        Ok(crate::browser::ask_ui(
            app,
            "menu-tool",
            json!({ "menu": menu }),
        ))
    })();
    result.unwrap_or_else(|message: String| {
        json!({ "content": [{ "type": "text", "text": message }], "isError": true })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_the_advertised_menu_arguments() {
        let tools = tools();
        let tool = &tools[0];
        let name = tool["name"].as_str().unwrap();
        let menu_choices = &tool["inputSchema"]["properties"]["menu"]["enum"];
        assert_eq!(
            menu_choices,
            &json!(["vpn", "ssh", "proxy", "snippets", "logs"])
        );
        for menu in menu_choices.as_array().unwrap() {
            assert_eq!(
                requested_menu(name, &json!({ "menu": menu })).ok(),
                menu.as_str()
            );
        }
        for args in [
            json!({}),
            json!({ "menu": "vault" }),
            json!({ "menu": 1 }),
            json!({ "menu": "ssh", "command": "list_profiles" }),
        ] {
            assert!(requested_menu(name, &args).is_err());
        }
        assert!(requested_menu("other_tool", &json!({ "menu": "ssh" })).is_err());
    }
}
