//! Versi CLI/adapter yang dikenal. Perintah dari profil hanya dipakai untuk memilih preset.

use crate::{acp::shell, i18n::tr};
use semver::Version;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use sha2::{Digest, Sha512};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Mutex;
use tokio::time::timeout;

const PROBE_TIMEOUT: Duration = Duration::from_secs(12);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);
const NPM_REGISTRY: &str = "https://registry.npmjs.org";
// Tanpa TTY, `mcode update` hanya mencetak perintah instal lalu keluar sukses tanpa memasang.
// `script` memberinya pseudo-TTY dan "y" menjawab konfirmasinya.
#[cfg(target_os = "linux")]
const MCODE_UPDATE: &str = "printf 'y\\n' | script -qec 'mcode update' /dev/null";
#[cfg(target_os = "macos")]
const MCODE_UPDATE: &str = "printf 'y\\n' | script -q /dev/null mcode update";
#[cfg(not(unix))]
const MCODE_UPDATE: &str = "mcode update";
static HTTP: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
static INSTALLING: Mutex<()> = Mutex::const_new(());

#[derive(Clone, Copy)]
enum Agent {
    Adapter(&'static str),
    Copilot,
    Gemini,
    OpenCode,
    Antigravity,
    MiniMax,
    Qoder(&'static str),
    NpmCli {
        bin: &'static str,
        package: &'static str,
    },
    Goose,
    Vibe,
}

impl Agent {
    fn from_command(command: &str) -> Option<Self> {
        let command = command
            .split_ascii_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        Some(match command.as_str() {
            "npx -y @agentclientprotocol/claude-agent-acp" => {
                Self::Adapter("@agentclientprotocol/claude-agent-acp")
            }
            "npx -y @agentclientprotocol/codex-acp" => {
                Self::Adapter("@agentclientprotocol/codex-acp")
            }
            "npx -y pi-acp" => Self::Adapter("pi-acp"),
            "copilot --acp" | "copilot --acp --stdio" => Self::Copilot,
            "gemini --acp" => Self::Gemini,
            "opencode acp" => Self::OpenCode,
            "agy acp" => Self::Antigravity,
            "mcode acp" => Self::MiniMax,
            "qodercli --acp" => Self::Qoder("qodercli"),
            "qoder --acp" => Self::Qoder("qoder"),
            "qwen --experimental-acp" | "qwen --acp" => Self::NpmCli {
                bin: "qwen",
                package: "@qwen-code/qwen-code",
            },
            "auggie --acp" => Self::NpmCli {
                bin: "auggie",
                package: "@augmentcode/auggie",
            },
            "goose acp" => Self::Goose,
            "vibe-acp" => Self::Vibe,
            _ => return None,
        })
    }

    async fn installed(self) -> Option<Installation> {
        let (bin, updater) = match self {
            Self::Adapter(package) => return adapter_installation(package).await,
            // `vibe` tidak punya --version; uv mencatat versi paketnya.
            Self::Vibe => {
                let output = run("uv tool list", PROBE_TIMEOUT).await.ok()?;
                let line = output.lines().find(|l| l.starts_with("mistral-vibe "))?;
                return Some(Installation {
                    version: read_version(line)?,
                    updater: Update::ManagedCli("uv tool upgrade mistral-vibe"),
                });
            }
            Self::Copilot => ("copilot", Update::ManagedCli("copilot update")),
            Self::Gemini => ("gemini", Update::Manual),
            Self::OpenCode => ("opencode", Update::ManagedCli("opencode upgrade")),
            Self::Antigravity => ("agy", Update::ManagedCli("agy update")),
            Self::MiniMax => ("mcode", Update::ManagedCli(MCODE_UPDATE)),
            Self::Qoder("qoder") => ("qoder", Update::ManagedCli("qoder update")),
            Self::Qoder(_) => ("qodercli", Update::ManagedCli("qodercli update")),
            Self::NpmCli { bin, .. } => (bin, Update::Manual),
            Self::Goose => ("goose", Update::ManagedCli("goose update")),
        };
        let output = run(&format!("{bin} --version"), PROBE_TIMEOUT).await.ok()?;
        let version = read_version(&output)?;
        let updater = match self {
            Self::Copilot | Self::Gemini | Self::NpmCli { .. } => {
                let package = self.npm_package()?;
                cli_installation(bin, package).await.unwrap_or(updater)
            }
            Self::OpenCode if version.major >= 2 => {
                cli_installation(bin, "@opencode/cli").await.unwrap_or(updater)
            }
            _ => updater,
        };
        Some(Installation { version, updater })
    }

    fn npm_package(self) -> Option<&'static str> {
        match self {
            Self::Adapter(package) | Self::NpmCli { package, .. } => Some(package),
            Self::Copilot => Some("@github/copilot"),
            Self::Gemini => Some("@google/gemini-cli"),
            Self::OpenCode => Some("@opencode/cli"),
            Self::MiniMax => Some("@minimax-ai/code"),
            _ => None,
        }
    }

    async fn latest(self, installed: &Version) -> Result<Version, String> {
        if let Some(package) = self.npm_package() {
            let package = package.replace('/', "%2f");
            return remote_version(&format!("{NPM_REGISTRY}/{package}/latest"), "/version").await;
        }
        match self {
            Self::Qoder(bin) => {
                let output = run(&format!("{bin} update --check"), PROBE_TIMEOUT).await?;
                // Saat sudah terbaru, Qoder keluar sukses tanpa baris versi lama -> versi baru.
                Ok(qoder_update_version(&output).unwrap_or_else(|| installed.clone()))
            }
            Self::Antigravity => {
                // Format nama platform dari installer resmi antigravity.google/cli/install.sh.
                let arch = match std::env::consts::ARCH {
                    "x86_64" => "amd64",
                    "aarch64" => "arm64",
                    _ => return Err(unavailable()),
                };
                let os = match std::env::consts::OS {
                    "macos" => "darwin",
                    os => os,
                };
                let libc = if cfg!(all(target_os = "linux", target_env = "musl")) {
                    "_musl"
                } else {
                    ""
                };
                let manifest = format!("https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{os}_{arch}{libc}.json");
                remote_version(&manifest, "/version").await
            }
            Self::Goose => {
                remote_version(
                    "https://api.github.com/repos/aaif-goose/goose/releases/latest",
                    "/tag_name",
                )
                .await
            }
            Self::Vibe => {
                remote_version("https://pypi.org/pypi/mistral-vibe/json", "/info/version").await
            }
            _ => Err(unavailable()),
        }
    }

    /// Perintah pemasangan pertama; None = pengguna memasang sendiri.
    fn install_command(self) -> Option<String> {
        let npm = format!("npm --registry={NPM_REGISTRY}/ --fetch-retries=1 --fetch-timeout=15000");
        let global = |package: &str| format!("{npm} install --global --no-audit --no-fund {package}");
        Some(match self {
            Self::Adapter(package) => Update::NpxCache(package).command(&Version::new(0, 0, 0))?,
            Self::Copilot => global("@github/copilot"),
            Self::Gemini => global("@google/gemini-cli"),
            Self::OpenCode => global("@opencode/cli"),
            Self::MiniMax => global("@minimax-ai/code"),
            Self::Qoder(_) => global("@qoder-ai/qodercli"),
            Self::NpmCli { package, .. } => global(package),
            // Installer resmi juga memasang uv jika belum ada (docs.mistral.ai/vibe/code/cli).
            Self::Vibe if cfg!(unix) => {
                "curl -LsSf https://mistral.ai/vibe/install.sh | bash".into()
            }
            Self::Vibe => "uv tool install --python 3.14 mistral-vibe".into(),
            Self::Antigravity if cfg!(unix) => {
                "curl -fsSL https://antigravity.google/cli/install.sh | bash".into()
            }
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
enum Update {
    GlobalNpm(&'static str),
    NpxCache(&'static str),
    ManagedCli(&'static str),
    Brew(&'static str),
    Manual,
}

impl Update {
    fn command(self, latest: &Version) -> Option<String> {
        let npm = format!("npm --registry={NPM_REGISTRY}/ --fetch-retries=1 --fetch-timeout=15000");
        Some(match self {
            Self::GlobalNpm(package) => {
                format!("{npm} install --global --no-audit --no-fund {package}@{latest}")
            }
            // npm exec uses the same cache slot as the unpinned preset. Only npm runs the
            // install; the selected command just verifies that Node can start in that environment.
            Self::NpxCache(package) => {
                format!("{npm} exec --yes --prefer-online --package={package} -- node --version")
            }
            Self::ManagedCli(command) => command.into(),
            Self::Brew(bin) => format!("brew upgrade {bin}"),
            Self::Manual => return None,
        })
    }
}

struct Installation {
    version: Version,
    updater: Update,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    installed: Option<String>,
    latest: Option<String>,
    update_available: bool,
    check_failed: bool,
    installable: bool,
}

impl VersionInfo {
    fn from_versions(installed: Option<Installation>, latest: Option<Version>) -> Self {
        let update_available = match (&installed, &latest) {
            (Some(installation), Some(latest)) => {
                latest.cmp_precedence(&installation.version).is_gt()
                    && !matches!(installation.updater, Update::Manual)
            }
            _ => false,
        };
        Self {
            check_failed: installed.is_some() && latest.is_none(),
            installed: installed.map(|i| i.version.to_string()),
            latest: latest.map(|v| v.to_string()),
            update_available,
            installable: false,
        }
    }
}

/// Status login agent. Hanya Claude yang punya `claude auth status --json`; CLI lain atau
/// versi lama tanpa subcommand itu menghasilkan `supported: false` (status tidak diketahui).
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    supported: bool,
    logged_in: bool,
    auth_method: Option<String>,
    expires_at: Option<String>,
}

const AUTH_TIMEOUT: Duration = Duration::from_secs(15);

/// `bin` dibatasi ke CLI yang dikenal, jadi perintah dari UI tidak bisa menjalankan apa saja.
/// `env` = variabel lingkungan profil yang memengaruhi login (mis. `ANTHROPIC_API_KEY`).
#[tauri::command]
pub async fn agent_auth_status(bin: String, env: Option<HashMap<String, String>>) -> AuthStatus {
    if bin != "claude" {
        return AuthStatus::default();
    }
    // Keluar dengan kode 1 saat belum login, jadi keluarannya tetap dibaca.
    probe(&format!("{bin} auth status --json"), env.unwrap_or_default())
        .await
        .map(|out| parse_auth_status(&out))
        .unwrap_or_default()
}

/// Token pertama perintah profil: executable yang harus ada agar profil bisa dipilih.
/// Diawali tugas env (`FOO=bar agent …` atau `env FOO=bar agent …`) dilewati.
/// `None` bila tidak dapat ditentukan dengan aman (perintah kosong atau berisi
/// operator shell), yang oleh UI diperlakukan sebagai "tidak diketahui" → tetap ditampilkan.
fn profile_executable(command: &str) -> Option<String> {
    fn next_token<'a>(s: &'a str) -> Option<(&'a str, &'a str)> {
        let s = s.trim_start();
        if s.is_empty() {
            return None;
        }
        let (quote, first) = (s.as_bytes()[0], s.chars().next().unwrap());
        if quote == b'"' || quote == b'\'' {
            let body = &s[1..];
            let end = body.find(first)?;
            Some((&body[..end], body[end + 1..].trim_start()))
        } else {
            match s.find(char::is_whitespace) {
                Some(i) => Some((&s[..i], s[i..].trim_start())),
                None => Some((s, "")),
            }
        }
    }
    fn unsafe_token(token: &str) -> bool {
        token.is_empty()
            || token
                .chars()
                .any(|c| matches!(c, ';' | '&' | '|' | '<' | '>' | '$' | '`' | '(' | ')' | '\n' | '\r'))
    }
    let (mut token, mut rest) = next_token(command.trim())?;
    if unsafe_token(token) {
        return None;
    }
    if token == "env" {
        loop {
            let (next, after) = next_token(rest)?;
            if next.contains('=') && !next.starts_with('/') && !next.starts_with('.') || next.starts_with('-') {
                rest = after;
                continue;
            }
            token = next;
            break;
        }
    }
    while token.contains('=') && !token.starts_with('/') && !token.starts_with('.') {
        let (next, after) = next_token(rest)?;
        token = next;
        rest = after;
    }
    if unsafe_token(token) {
        return None;
    }
    Some(token.to_string())
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn parse_availability(stdout: &str) -> Option<bool> {
    stdout.lines().map(str::trim).rev().find_map(|line| match line {
        "ok" => Some(true),
        "missing" => Some(false),
        _ => None,
    })
}

/// Ketersediaan executable milik suatu perintah profil, lewat shell login yang sama
/// dengan peluncuran ACP sehingga PATH dari konfigurasi shell pengguna ikut terbaca.
/// `shell()` memakai `exec env`, jadi probe ditulis sebagai perintah yang bisa
/// menggantikan shell: `command -v` mencetak path saat ada dan gagal diam saat tidak ada.
/// `Some(true)`/`Some(false)` = terpasang/tidak; `None` = tidak diketahui (UI menampilkan).
#[tauri::command]
pub async fn command_available(command: String) -> Option<bool> {
    let exe = profile_executable(&command)?;
    let quoted = shell_quote(&exe);
    let probe_command = if cfg!(windows) {
        format!("where {quoted} >nul 2>&1 && echo ok || echo missing")
    } else {
        format!("command -v {quoted}")
    };
    let out = probe(&probe_command, HashMap::new()).await?;
    if cfg!(windows) {
        parse_availability(&out)
    } else {
        Some(out.lines().any(|line| !line.trim().is_empty()))
    }
}

fn parse_auth_status(stdout: &str) -> AuthStatus {
    // Shell login bisa mencetak teks lain sebelum JSON; ambil objek JSON terluar.
    let (Some(start), Some(end)) = (stdout.find('{'), stdout.rfind('}')) else {
        return AuthStatus::default();
    };
    let Ok(value) = serde_json::from_str::<Value>(&stdout[start..=end]) else {
        return AuthStatus::default();
    };
    let Some(logged_in) = value["loggedIn"].as_bool() else {
        return AuthStatus::default();
    };
    AuthStatus {
        supported: true,
        logged_in,
        auth_method: value["authMethod"].as_str().map(str::to_string),
        expires_at: value["loginExpiresAt"].as_str().map(str::to_string),
    }
}

/// stdout perintah singkat, apa pun kode keluarnya; `None` bila gagal atau melewati batas waktu.
async fn probe(command: &str, env: HashMap<String, String>) -> Option<String> {
    let mut process = shell(command);
    if let Some(home) = dirs::home_dir() {
        process.current_dir(home);
    }
    // Lewat lingkungan proses, bukan argumen, supaya nilainya tidak terlihat di daftar proses.
    process.envs(env);
    let child = Command::from(process)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    #[cfg(unix)]
    let pid = child.id();
    match timeout(AUTH_TIMEOUT, child.wait_with_output()).await {
        Ok(Ok(out)) => Some(String::from_utf8_lossy(&out.stdout).into_owned()),
        Ok(Err(_)) => None,
        Err(_) => {
            #[cfg(unix)]
            if let Some(pid) = pid {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
            None
        }
    }
}

fn unavailable() -> String {
    tr(
        "Pembaruan agent tidak dapat diperiksa.",
        "Could not check for agent updates.",
    )
    .into()
}

fn read_version(output: &str) -> Option<Version> {
    output
        .split(|c: char| c.is_whitespace() || c == '/')
        .find_map(|word| {
            let word =
                word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '-' | '+'));
            Version::parse(word.trim_start_matches(['v', 'V'])).ok()
        })
}

fn qoder_update_version(output: &str) -> Option<Version> {
    output
        .lines()
        .filter_map(|line| line.split_once("->"))
        .find_map(|(_, version)| read_version(version))
}

async fn remote_version(url: &str, field: &str) -> Result<Version, String> {
    let client = HTTP
        .get_or_init(|| {
            let _ = rustls::crypto::ring::default_provider().install_default();
            reqwest::Client::builder()
                .timeout(PROBE_TIMEOUT)
                .user_agent("Vanta")
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)?;
    let response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())?;
    let data: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    data.pointer(field)
        .and_then(|v| v.as_str())
        .and_then(read_version)
        .ok_or_else(unavailable)
}

async fn run(command: &str, limit: Duration) -> Result<String, String> {
    let mut process = shell(command);
    if let Some(home) = dirs::home_dir() {
        process.current_dir(home);
    }
    let child = Command::from(process)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    let pid = child.id();
    let out = match timeout(limit, child.wait_with_output()).await {
        Ok(result) => result.map_err(|e| e.to_string())?,
        Err(_) => {
            // acp::shell makes a process group for the shell and its subprocesses on Unix.
            #[cfg(unix)]
            if let Some(pid) = pid {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
            return Err(tr(
                "Waktu tunggu perintah agent habis.",
                "The agent command timed out.",
            )
            .into());
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        return Ok(if stdout.trim().is_empty() {
            stderr.into_owned()
        } else {
            stdout.into_owned()
        });
    }
    let detail = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let lines = detail.lines().rev().take(6).collect::<Vec<_>>();
    Err(if lines.is_empty() {
        out.status.to_string()
    } else {
        lines.into_iter().rev().collect::<Vec<_>>().join("\n")
    })
}

async fn run_install(command: &str) -> Result<String, String> {
    #[cfg(windows)]
    if let Some(prerequisite) = command.split_ascii_whitespace().next() {
        match prerequisite {
            "npm" if run("node --version && npm --version", PROBE_TIMEOUT).await.is_err() => {
                return Err(tr(
                    "Node.js atau npm belum bisa dijalankan. Pasang Node.js LTS dari https://nodejs.org/en/download dan pastikan npm dapat dijalankan di Command Prompt, lalu coba lagi.",
                    "Node.js or npm could not start. Install Node.js LTS from https://nodejs.org/en/download and confirm npm runs in Command Prompt, then try again.",
                ).into());
            }
            "uv" if run("uv --version", PROBE_TIMEOUT).await.is_err() => {
                return Err(tr(
                    "uv belum bisa dijalankan. Ikuti panduan instalasi Windows di https://docs.astral.sh/uv/getting-started/installation/ lalu coba lagi.",
                    "uv could not start. Follow the Windows installation guide at https://docs.astral.sh/uv/getting-started/installation/ and try again.",
                ).into());
            }
            _ => {}
        }
    }
    run(command, INSTALL_TIMEOUT).await
}

async fn command_path(command: &str) -> Option<PathBuf> {
    let output = run(command, PROBE_TIMEOUT).await.ok()?;
    // On Windows `where` can return several entries in PATH order.
    output
        .lines()
        .map(str::trim)
        .map(PathBuf::from)
        .find(|path| path.is_absolute() && path.exists())
}

fn package_version(root: &Path, package: &str) -> Option<Version> {
    let manifest = std::fs::read(root.join(package).join("package.json")).ok()?;
    let data: serde_json::Value = serde_json::from_slice(&manifest).ok()?;
    Version::parse(data.get("version")?.as_str()?).ok()
}

pub(crate) fn npx_slot(package: &str) -> String {
    format!("{:x}", Sha512::digest(package))[..16].to_string()
}

async fn adapter_installation(package: &'static str) -> Option<Installation> {
    if let Some(root) = command_path("npm root --global").await {
        if let Some(version) = package_version(&root, package) {
            return Some(Installation {
                version,
                updater: Update::GlobalNpm(package),
            });
        }
    }
    let cache = command_path("npm config get cache").await?;
    let modules = cache
        .join("_npx")
        .join(npx_slot(package))
        .join("node_modules");
    let version = package_version(&modules, package)?;
    Some(Installation {
        version,
        updater: Update::NpxCache(package),
    })
}

async fn cli_installation(bin: &'static str, package: &'static str) -> Option<Update> {
    let locate = if cfg!(windows) {
        format!("where.exe {bin}")
    } else {
        format!("sh -c 'command -v {bin}'")
    };
    let path = command_path(&locate).await?.canonicalize().ok()?;
    if let Some(root) = command_path("npm root --global").await {
        let package_dir = root.join(package).canonicalize().ok();
        // Unix npm symlinks resolve inside the package. Windows shims live beside node_modules.
        let npm_bin = if cfg!(windows) {
            package_dir.is_some()
                && root.parent().and_then(|p| p.canonicalize().ok()).as_deref() == path.parent()
        } else {
            package_dir
                .as_ref()
                .is_some_and(|dir| path.starts_with(dir))
        };
        if npm_bin {
            return Some(Update::GlobalNpm(package));
        }
    }
    if path.components().any(|part| part.as_os_str() == "Cellar") {
        return Some(Update::Brew(if bin == "gemini" {
            "gemini-cli"
        } else {
            bin
        }));
    }
    if bin == "copilot" && path.components().any(|part| part.as_os_str() == "Caskroom") {
        return Some(Update::Brew("--cask copilot-cli"));
    }
    None
}

#[tauri::command]
pub async fn agent_version(command: String) -> Option<VersionInfo> {
    let agent = Agent::from_command(&command)?;
    let installed = agent.installed().await;
    let latest = match &installed {
        Some(installation) => agent.latest(&installation.version).await.ok(),
        None => None,
    };
    let installable = installed.is_none() && agent.install_command().is_some();
    Some(VersionInfo {
        installable,
        ..VersionInfo::from_versions(installed, latest)
    })
}

#[tauri::command]
pub async fn agent_install_update(command: String) -> Result<VersionInfo, String> {
    let _guard = INSTALLING.try_lock().map_err(|_| {
        tr(
            "Agent lain sedang diperbarui.",
            "Another agent is being updated.",
        )
    })?;
    let agent = Agent::from_command(&command).ok_or_else(unavailable)?;
    let Some(installation) = agent.installed().await else {
        run_install(&agent.install_command().ok_or_else(unavailable)?).await?;
        let installed = agent.installed().await.ok_or_else(|| {
            tr(
                "Agent belum terdeteksi setelah dipasang.",
                "The agent was not detected after installing.",
            )
            .to_string()
        })?;
        let latest = agent.latest(&installed.version).await.ok();
        return Ok(VersionInfo::from_versions(Some(installed), latest));
    };
    let latest = agent.latest(&installation.version).await?;
    if !latest.cmp_precedence(&installation.version).is_gt() {
        return Ok(VersionInfo::from_versions(Some(installation), Some(latest)));
    }
    let update = installation
        .updater
        .command(&latest)
        .ok_or_else(unavailable)?;
    run_install(&update).await?;
    let updated = agent
        .installed()
        .await
        .filter(|i| !i.version.cmp_precedence(&latest).is_lt())
        .ok_or_else(|| {
            tr(
                "Versi baru belum terdeteksi setelah pembaruan.",
                "The new version was not detected after updating.",
            )
            .to_string()
        })?;
    Ok(VersionInfo::from_versions(Some(updated), Some(latest)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically_and_ignores_build_metadata() {
        let installed = |version: &str| {
            Some(Installation {
                version: Version::parse(version).unwrap(),
                updater: Update::ManagedCli("copilot update"),
            })
        };
        assert!(
            VersionInfo::from_versions(installed("1.9.0"), read_version("v1.10.0."))
                .update_available
        );
        assert!(
            !VersionInfo::from_versions(installed("1.10.0"), read_version("1.10.0+build"))
                .update_available
        );
        assert!(
            !VersionInfo::from_versions(installed("1.11.0"), read_version("1.10.0"))
                .update_available
        );
    }

    #[test]
    fn resolves_presets_without_executing_profile_commands() {
        assert!(matches!(
            Agent::from_command(" copilot  --acp "),
            Some(Agent::Copilot)
        ));
        assert!(Agent::from_command("copilot --acp; echo hello").is_none());
        assert_eq!(npx_slot("pi-acp"), "6d9a10beb461d405");
        assert_eq!(
            read_version("GitHub Copilot CLI 1.0.121.")
                .unwrap()
                .to_string(),
            "1.0.121"
        );
        assert_eq!(
            qoder_update_version("Update available: 1.1.95 -> 1.1.106"),
            read_version("1.1.106")
        );
    }

    #[test]
    fn resolves_profile_executable() {
        assert_eq!(profile_executable("agy acp").as_deref(), Some("agy"));
        assert_eq!(profile_executable("npx -y pi-acp").as_deref(), Some("npx"));
        assert_eq!(profile_executable("FOO=bar gemini --acp").as_deref(), Some("gemini"));
        assert_eq!(profile_executable("env FOO=bar opencode acp").as_deref(), Some("opencode"));
        assert_eq!(profile_executable("'/opt/a b/tool' acp").as_deref(), Some("/opt/a b/tool"));
        assert_eq!(profile_executable("").as_deref(), None);
        assert_eq!(profile_executable("copilot --acp; echo hi").as_deref(), Some("copilot"));
        assert_eq!(profile_executable("$(evil) acp").as_deref(), None);
    }

    #[test]
    fn reads_availability_markers() {
        assert_eq!(parse_availability("ok\n"), Some(true));
        assert_eq!(parse_availability("missing\n"), Some(false));
        assert_eq!(parse_availability("noise\nmissing\n"), Some(false));
        assert_eq!(parse_availability(""), None);
    }

    #[test]
    fn reads_login_state_from_claude_auth_status() {
        let out = parse_auth_status(
            "noise from login shell\n{\n  \"loggedIn\": false,\n  \"authMethod\": \"none\",\n  \"loginExpiresAt\": null\n}\n",
        );
        assert!(out.supported);
        assert!(!out.logged_in);
        assert_eq!(out.auth_method.as_deref(), Some("none"));

        let key = parse_auth_status(
            "{\"loggedIn\": true, \"authMethod\": \"api_key\", \"loginExpiresAt\": \"2026-01-01T00:00:00Z\"}",
        );
        assert!(key.supported && key.logged_in);
        assert_eq!(key.auth_method.as_deref(), Some("api_key"));
        assert_eq!(key.expires_at.as_deref(), Some("2026-01-01T00:00:00Z"));

        // CLI lama tanpa subcommand itu, atau keluaran yang tidak berisi status login.
        assert!(!parse_auth_status("error: unknown command 'auth'").supported);
        assert!(!parse_auth_status("{\"projectsDirectory\": \"/home/x\"}").supported);
        assert!(!parse_auth_status("").supported);
    }
}
