//! Jembatan MCP Vanta untuk sesi Pi (`pi-acp`).
//!
//! `pi-acp` menerima `mcpServers` pada `session/new` namun tidak meneruskannya ke subprocess `pi`.
//! Saat Vanta menjalankan sesi `pi-acp`, modul ini memastikan ekstensi ringan `vanta-mcp.js`
//! terpasang di `<PI_CODING_AGENT_DIR>/extensions/` dan meneruskan detail socket MCP per-sesi
//! lewat variabel lingkungan `VANTA_MCP_*`. Di luar Vanta (tanpa env tersebut), ekstensi tidak aktif.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

const EXTENSION_FILE: &str = "vanta-mcp.js";
const MANAGED_MARKER: &str = "// @vanta-managed-pi-extension";
const EXTENSION_SCRIPT: &str = include_str!("pi_mcp_extension.js");

pub const PORT_ENV: &str = "VANTA_MCP_PORT";
pub const SECRET_ENV: &str = "VANTA_MCP_SECRET";
pub const CONTEXT_ENV: &str = "VANTA_MCP_CONTEXT";

/// True bila perintah ACP menjalankan adapter `pi-acp` (langsung, lewat `npx`, atau path penuh).
pub fn is_pi_acp_command(command: &str) -> bool {
    command.split_whitespace().any(|raw| {
        let token = raw.trim_matches(|c| matches!(c, '"' | '\''));
        // Tangani `--package=pi-acp` / `--package=pi-acp@1.0.0` atau argumen biasa.
        let candidate = token.strip_prefix("--package=").unwrap_or(token);
        let base = candidate.rsplit(['/', '\\']).next().unwrap_or(candidate);
        let without_version = base.split_once('@').map_or(base, |(name, _)| name);
        let lower = without_version.to_ascii_lowercase();
        matches!(lower.as_str(), "pi-acp" | "pi-acp.cmd" | "pi-acp.exe")
    })
}

/// Siapkan ekstensi jembatan MCP Pi dan suntikkan env `VANTA_MCP_*` untuk sesi ini.
pub async fn prepare(
    command: &str,
    cwd: &str,
    scope: &str,
    thread: Option<&str>,
    env: &mut HashMap<String, String>,
) {
    if !is_pi_acp_command(command) {
        return;
    }
    let Some((port, secret, context)) = crate::browser::mcp_endpoint(scope, thread) else {
        return;
    };
    let explicit_dir = env
        .get("PI_CODING_AGENT_DIR")
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let Ok(agent_dir) = crate::agent_versions::pi_agent_dir(cwd, explicit_dir).await else {
        return;
    };
    if ensure_extension(&agent_dir).is_ok() {
        env.insert(PORT_ENV.into(), port.to_string());
        env.insert(SECRET_ENV.into(), secret);
        env.insert(CONTEXT_ENV.into(), context);
    }
}

/// Pastikan `<agent_dir>/extensions/vanta-mcp.js` tersedia dan mutakhir tanpa menimpa file milik user.
pub(crate) fn ensure_extension(agent_dir: &Path) -> Result<(), String> {
    let ext_dir = agent_dir.join("extensions");
    let target = ext_dir.join(EXTENSION_FILE);
    if let Ok(existing) = fs::read_to_string(&target) {
        if existing == EXTENSION_SCRIPT {
            return Ok(());
        }
        if !existing.starts_with(MANAGED_MARKER) {
            // File bukan buatan Vanta: jangan timpa.
            return Ok(());
        }
    }
    fs::create_dir_all(&ext_dir).map_err(|e| e.to_string())?;
    let temp = ext_dir.join(format!(".vanta-mcp.{}.tmp", std::process::id()));
    fs::write(&temp, EXTENSION_SCRIPT).map_err(|e| e.to_string())?;
    if let Err(err) = fs::rename(&temp, &target) {
        // Di Windows, rename gagal bila target sudah ada; fallback ke write langsung.
        let _ = fs::remove_file(&temp);
        fs::write(&target, EXTENSION_SCRIPT).map_err(|_| err.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pi_acp_commands() {
        assert!(is_pi_acp_command("npx -y pi-acp"));
        assert!(is_pi_acp_command("npx -y pi-acp@0.0.36"));
        assert!(is_pi_acp_command("pi-acp"));
        assert!(is_pi_acp_command("/usr/local/bin/pi-acp"));
        assert!(is_pi_acp_command(r#"C:\Users\dev\pi-acp.cmd"#));
        assert!(is_pi_acp_command("FOO=1 npx --yes --package=pi-acp pi-acp"));
        assert!(!is_pi_acp_command("npx -y @agentclientprotocol/claude-agent-acp"));
        assert!(!is_pi_acp_command("opencode acp"));
        assert!(!is_pi_acp_command("jcode acp"));
        assert!(!is_pi_acp_command("pi-acp-fork"));
    }

    #[test]
    fn installs_updates_and_respects_unmanaged_extension() {
        let dir = std::env::temp_dir().join(format!(
            "vanta-pi-mcp-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let path = dir.join("extensions").join(EXTENSION_FILE);

        ensure_extension(&dir).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), EXTENSION_SCRIPT);

        // File managed lama diperbarui.
        fs::write(&path, format!("{MANAGED_MARKER}\n// old")).unwrap();
        ensure_extension(&dir).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), EXTENSION_SCRIPT);

        // File kustom milik user tidak ditimpa.
        fs::write(&path, "// custom user extension\nexport default function() {}\n").unwrap();
        ensure_extension(&dir).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "// custom user extension\nexport default function() {}\n"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
