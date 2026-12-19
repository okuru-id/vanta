//! Versi CLI/adapter yang dikenal. Perintah dari profil hanya dipakai untuk memilih preset.

use crate::{acp::shell, i18n::tr, proxy_exit::ProxyExit};
#[cfg(unix)]
use crate::acp::agent_login_shell;
use semver::Version;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
#[cfg(unix)]
use std::ffi::OsString;
use sha2::{Digest, Sha512};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;
use tauri::{AppHandle, Manager};
use tokio::process::Command;
use tokio::sync::{Mutex, Semaphore};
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
// Some CLIs load their full runtime even for --version or usage.
static PROBING: Semaphore = Semaphore::const_new(1);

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
                let output = run_probe("uv tool list").await.ok()?;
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
        let output = run_probe(&format!("{bin} --version")).await.ok()?;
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

    async fn latest(self, installed: &Version, exit: Option<&reqwest::Client>) -> Result<Version, String> {
        if let Some(package) = self.npm_package() {
            let package = package.replace('/', "%2f");
            return remote_version(&format!("{NPM_REGISTRY}/{package}/latest"), "/version", exit).await;
        }
        match self {
            Self::Qoder(bin) => {
                if exit.is_some() {
                    return Err(tr(
                        "Pengecekan versi lewat CLI Qoder tidak didukung saat Proxy Exit aktif.",
                        "Qoder's CLI version check is unavailable while Proxy Exit is active.",
                    ).into());
                }
                let output = run_probe(&format!("{bin} update --check")).await?;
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
                remote_version(&manifest, "/version", exit).await
            }
            Self::Goose => {
                remote_version(
                    "https://api.github.com/repos/aaif-goose/goose/releases/latest",
                    "/tag_name",
                    exit,
                )
                .await
            }
            Self::Vibe => {
                remote_version("https://pypi.org/pypi/mistral-vibe/json", "/info/version", exit).await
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
            let rest = &body[end + 1..];
            if !rest.is_empty() && !rest.starts_with(char::is_whitespace) { return None; }
            Some((&body[..end], rest.trim_start()))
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
    fn path_assignment(token: &str) -> bool {
        token.split_once('=').is_some_and(|(key, _)| key.eq_ignore_ascii_case("PATH") || key.eq_ignore_ascii_case("PATHEXT"))
    }
    if token == "env" {
        loop {
            let (next, after) = next_token(rest)?;
            if path_assignment(next) || next.starts_with('-') { return None; }
            if next.contains('=') && !next.starts_with('/') && !next.starts_with('.') {
                rest = after;
                continue;
            }
            token = next;
            break;
        }
    }
    while token.contains('=') && !token.starts_with('/') && !token.starts_with('.') {
        if path_assignment(token) { return None; }
        let (next, after) = next_token(rest)?;
        token = next;
        rest = after;
    }
    if unsafe_token(token) {
        return None;
    }
    Some(token.to_string())
}

#[cfg(any(windows, test))]
fn windows_candidates(exe: &str, extensions: &str) -> Vec<PathBuf> {
    if Path::new(exe).extension().is_some() {
        return vec![PathBuf::from(exe)];
    }
    extensions.split(';').filter_map(|extension| {
        let extension = extension.trim().strip_prefix('.')?;
        (!extension.is_empty() && extension.bytes().all(|b| b.is_ascii_alphanumeric()))
            .then(|| PathBuf::from(format!("{exe}.{extension}")))
    }).collect()
}

fn executable_file(path: &Path) -> Option<bool> {
    match std::fs::metadata(path) {
        Ok(metadata) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                Some(metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            Some(metadata.is_file())
        }
        Err(error) if matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => Some(false),
        Err(_) => None,
    }
}

fn search_executable(exe: &Path, candidates: &[PathBuf], path: Option<&std::ffi::OsStr>) -> Option<bool> {
    if candidates.is_empty() { return None; }
    let mut unknown = false;
    let mut found = |candidate: &Path| match executable_file(candidate) {
        Some(true) => true,
        Some(false) => false,
        None => { unknown = true; false }
    };
    if exe.is_absolute() {
        if candidates.iter().any(|candidate| found(candidate)) { return Some(true); }
    } else {
        // The ACP working directory is not known to this probe. Do not hide a relative launch command.
        if exe.components().count() != 1 || exe.file_name() != Some(exe.as_os_str()) { return None; }
        for dir in std::env::split_paths(path?) {
            if !dir.is_absolute() { continue; }
            if candidates.iter().any(|candidate| found(&dir.join(candidate))) { return Some(true); }
        }
        unknown |= std::env::split_paths(path?).any(|dir| !dir.is_absolute());
    }
    (!unknown).then_some(false)
}

#[cfg(unix)]
const LOGIN_PATH_MARKER: &[u8] = b"VANTA_AGENT_LOGIN_PATH:";
#[cfg(unix)]
const LOGIN_PATH_SCRIPT: &str = "printf '\\000VANTA_AGENT_LOGIN_PATH:%s\\000' \"$PATH\"";
#[cfg(unix)]
const LOGIN_PATH_REFRESH_WINDOW: Duration = Duration::from_secs(2);
#[cfg(unix)]
static LOGIN_PATH_CACHE: Mutex<Option<(Instant, Option<OsString>)>> = Mutex::const_new(None);

#[cfg(unix)]
fn parse_login_path(stdout: &[u8]) -> Option<&std::ffi::OsStr> {
    use std::os::unix::ffi::OsStrExt;
    stdout.split(|&byte| byte == 0)
        .filter_map(|part| part.strip_prefix(LOGIN_PATH_MARKER))
        .last().map(std::ffi::OsStr::from_bytes)
}

#[cfg(unix)]
async fn login_path() -> Option<OsString> {
    // A window-focus event checks multiple profiles against the same login PATH.
    let mut cache = LOGIN_PATH_CACHE.lock().await;
    if let Some((_, path)) = cache.as_ref().filter(|(checked_at, _)| checked_at.elapsed() < LOGIN_PATH_REFRESH_WINDOW) {
        return path.clone();
    }
    let path = probe_login_path().await;
    *cache = Some((Instant::now(), path.clone()));
    path
}

#[cfg(unix)]
async fn probe_login_path() -> Option<OsString> {
    let output = probe_output(agent_login_shell(LOGIN_PATH_SCRIPT), HashMap::new()).await?;
    if !output.status.success() { return None; }
    parse_login_path(&output.stdout).map(std::ffi::OsStr::to_os_string)
}

/// Check PATH without starting the provider. `None` leaves unverifiable profiles visible.
#[tauri::command]
pub async fn command_available(command: String) -> Option<bool> {
    let exe = profile_executable(&command)?;
    let path = Path::new(&exe);
    #[cfg(unix)]
    {
        let env_path = if path.is_absolute() { None } else { login_path().await };
        search_executable(path, &[path.to_path_buf()], env_path.as_deref())
    }
    #[cfg(windows)]
    {
        // The command builder refreshes PATH for npm/user wrappers without launching cmd.exe.
        let launcher = shell("");
        let env_path = launcher.get_envs().find_map(|(key, value)| (key == "PATH").then_some(value).flatten())
            .map(std::ffi::OsStr::to_os_string).or_else(|| std::env::var_os("PATH"));
        let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        search_executable(path, &windows_candidates(&exe, &extensions), env_path.as_deref())
    }
    #[cfg(not(any(unix, windows)))]
    None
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
    let output = probe_output(shell(command), env).await?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

async fn probe_output(mut process: std::process::Command, env: HashMap<String, String>) -> Option<std::process::Output> {
    let _permit = PROBING.acquire().await.ok()?;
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
        Ok(Ok(out)) => Some(out),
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

async fn remote_version(
    url: &str,
    field: &str,
    exit: Option<&reqwest::Client>,
) -> Result<Version, String> {
    // Every URL passed here is a hard-coded public metadata endpoint. An active exit is
    // used as-is; never retry with the direct client after a proxy error.
    let client = match exit {
        Some(client) => client,
        None => HTTP
            .get_or_init(|| {
                let _ = rustls::crypto::ring::default_provider().install_default();
                reqwest::Client::builder()
                    .timeout(PROBE_TIMEOUT)
                    .user_agent("Vanta")
                    .build()
                    .map_err(|e| e.to_string())
            })
            .as_ref()
            .map_err(Clone::clone)?,
    };
    let mut response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, "Vanta")
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())?;
    let data: serde_json::Value = if exit.is_some() {
        const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;
        if !response.status().is_success()
            || response.content_length().is_some_and(|len| len > MAX_METADATA_BYTES as u64)
        {
            return Err(unavailable());
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
            if chunk.len() > MAX_METADATA_BYTES.saturating_sub(body.len()) {
                return Err(unavailable());
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| unavailable())?
    } else {
        response.json().await.map_err(|e| e.to_string())?
    };
    data.pointer(field)
        .and_then(|v| v.as_str())
        .and_then(read_version)
        .ok_or_else(unavailable)
}

pub(crate) async fn quota_output(command: &str) -> Result<std::process::Output, String> {
    let _permit = PROBING.acquire().await.map_err(|_| unavailable())?;
    run_output(shell(command), Duration::from_secs(30)).await
}

#[tauri::command]
pub async fn pi_test_connection(model: String, env: HashMap<String, String>) -> Result<(), String> {
    let Some((provider, id)) = model.trim().split_once('/').filter(|(provider, id)| {
        !provider.is_empty() && !id.is_empty() && !provider.starts_with('-') && !id.starts_with('-')
    }) else {
        return Err(tr("Isi model Pi dengan format provider/model.", "Enter a Pi model in provider/model format.").into());
    };
    let executable = env.get("PI_ACP_PI_COMMAND").cloned()
        .or_else(|| std::env::var("PI_ACP_PI_COMMAND").ok())
        .unwrap_or_else(|| if cfg!(windows) { "pi.cmd" } else { "pi" }.into());
    let args = [
        "--mode", "json", "--no-session", "--no-tools", "--no-extensions", "--no-mcp",
        "--no-skills", "--no-context-files", "--no-prompt-templates", "--no-approve",
        "--system-prompt", "This is a connection test.", "--thinking", "off",
        "--provider", provider, "--model", id, "--", "Reply with OK.",
    ];
    #[cfg(unix)]
    let mut process = {
        use crate::acp::quote_shell_word;
        let command = std::iter::once(executable.as_str()).chain(args)
            .map(quote_shell_word).collect::<Vec<_>>().join(" ");
        shell(&command)
    };
    #[cfg(windows)]
    let mut process = {
        let mut cmd = crate::platform::command(&executable);
        crate::acp::agent_windows_path::refresh(&mut cmd);
        cmd.args(args);
        cmd
    };
    process.envs(env);
    if let Some(home) = dirs::home_dir() {
        process.current_dir(home);
    }
    let output = run_output(process, Duration::from_secs(45)).await.map_err(|error| {
        // Keep the localized timeout message, but don't return command or environment details.
        if error == agent_command_timeout() { error } else {
            tr("Pi gagal dijalankan. Periksa instalasi CLI Pi.", "Could not start Pi. Check the Pi CLI installation.").into()
        }
    })?;
    pi_connection_result(&output, provider, id)
}

fn pi_connection_result(output: &std::process::Output, provider: &str, model: &str) -> Result<(), String> {
    let message = String::from_utf8_lossy(&output.stdout).lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|event| event["type"] == "message_end" && event["message"]["role"] == "assistant")
        .last().map(|mut event| event["message"].take()).unwrap_or_default();
    if output.status.success() && matches!(message["stopReason"].as_str(), Some("stop" | "length")) {
        return if message["provider"] == provider && message["model"] == model {
            Ok(())
        } else {
            Err(tr("Pi merespons dengan model lain. Periksa ID model.", "Pi responded with a different model. Check the model ID.").into())
        };
    }
    // Providers can echo credentials in errors. Classify locally and return fixed messages.
    let detail = format!("{}\n{}", message["errorMessage"].as_str().unwrap_or_default(),
        String::from_utf8_lossy(&output.stderr)).to_ascii_lowercase();
    let error = if detail.contains("command not found") {
        tr("CLI Pi tidak ditemukan.", "The Pi CLI was not found.")
    } else if ["unknown provider", "model not found", "no models available", "unknown model"]
        .iter().any(|pattern| detail.contains(pattern)) {
        tr("Provider atau model tidak ditemukan di Pi.", "Pi could not find the provider or model.")
    } else if ["401", "403", "api key", "unauthorized", "authentication", "not logged in", "invalid_api_key"]
        .iter().any(|pattern| detail.contains(pattern)) {
        tr("Autentikasi gagal. Periksa API key atau login Pi.", "Authentication failed. Check the API key or Pi sign-in.")
    } else if ["429", "rate limit", "quota"].iter().any(|pattern| detail.contains(pattern)) {
        tr("Provider membatasi permintaan atau kuota habis.", "The provider rate-limited the request or quota was exhausted.")
    } else {
        tr("Pi gagal mendapat respons model. Periksa koneksi dan konfigurasi provider.", "Pi did not get a model response. Check the connection and provider configuration.")
    };
    Err(error.into())
}

fn agent_command_timeout() -> &'static str {
    tr("Waktu tunggu perintah agent habis.", "The agent command timed out.")
}

async fn run_output(process: std::process::Command, limit: Duration) -> Result<std::process::Output, String> {
    let child = Command::from(process)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    let pid = child.id();
    match timeout(limit, child.wait_with_output()).await {
        Ok(result) => result.map_err(|e| e.to_string()),
        Err(_) => {
            // acp::shell makes a process group for the shell and its subprocesses on Unix.
            #[cfg(unix)]
            if let Some(pid) = pid {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
            Err(agent_command_timeout().into())
        }
    }
}

async fn run(command: &str, limit: Duration) -> Result<String, String> {
    let mut process = shell(command);
    if let Some(home) = dirs::home_dir() {
        process.current_dir(home);
    }
    let out = run_output(process, limit).await?;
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

async fn run_probe(command: &str) -> Result<String, String> {
    let _permit = PROBING.acquire().await.map_err(|_| unavailable())?;
    run(command, PROBE_TIMEOUT).await
}

async fn run_install(command: &str) -> Result<String, String> {
    #[cfg(windows)]
    if let Some(prerequisite) = command.split_ascii_whitespace().next() {
        match prerequisite {
            "npm" if run_probe("node --version && npm --version").await.is_err() => {
                return Err(tr(
                    "Node.js atau npm belum bisa dijalankan. Pasang Node.js LTS dari https://nodejs.org/en/download dan pastikan npm dapat dijalankan di Command Prompt, lalu coba lagi.",
                    "Node.js or npm could not start. Install Node.js LTS from https://nodejs.org/en/download and confirm npm runs in Command Prompt, then try again.",
                ).into());
            }
            "uv" if run_probe("uv --version").await.is_err() => {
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
    let output = run_probe(command).await.ok()?;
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
pub async fn agent_version(app: AppHandle, command: String) -> Option<VersionInfo> {
    let agent = Agent::from_command(&command)?;
    let installed = agent.installed().await;
    let latest = match &installed {
        Some(installation) => match app.state::<ProxyExit>().client_for_metadata() {
            Ok(exit) => agent.latest(&installation.version, exit.as_ref()).await.ok(),
            Err(_) => None, // no direct fallback when the selection cannot be read
        },
        None => None,
    };
    let installable = installed.is_none() && agent.install_command().is_some();
    Some(VersionInfo {
        installable,
        ..VersionInfo::from_versions(installed, latest)
    })
}

#[tauri::command]
pub async fn agent_install_update(app: AppHandle, command: String) -> Result<VersionInfo, String> {
    let _guard = INSTALLING.try_lock().map_err(|_| {
        tr(
            "Agent lain sedang diperbarui.",
            "Another agent is being updated.",
        )
    })?;
    let agent = Agent::from_command(&command).ok_or_else(unavailable)?;
    let exit = app.state::<ProxyExit>().client_for_metadata()?;
    let Some(installation) = agent.installed().await else {
        run_install(&agent.install_command().ok_or_else(unavailable)?).await?;
        let installed = agent.installed().await.ok_or_else(|| {
            tr(
                "Agent belum terdeteksi setelah dipasang.",
                "The agent was not detected after installing.",
            )
            .to_string()
        })?;
        let latest = agent.latest(&installed.version, exit.as_ref()).await.ok();
        return Ok(VersionInfo::from_versions(Some(installed), latest));
    };
    let latest = agent.latest(&installation.version, exit.as_ref()).await?;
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

    #[cfg(unix)]
    #[test]
    fn pi_connection_requires_a_successful_response_from_the_requested_model() {
        use std::os::unix::process::ExitStatusExt;

        let output = |reason, error| std::process::Output {
            status: std::process::ExitStatus::from_raw(0),
            stdout: serde_json::json!({
                "type": "message_end",
                "message": {
                    "role": "assistant", "provider": "custom", "model": "vendor/model",
                    "stopReason": reason, "errorMessage": error,
                }
            }).to_string().into_bytes(),
            stderr: Vec::new(),
        };
        let success = output("stop", "");
        assert!(pi_connection_result(&success, "custom", "vendor/model").is_ok());
        assert!(pi_connection_result(&success, "custom", "other-model").is_err());
        let failure = output("error", "401 Unauthorized: fake-secret");
        let error = pi_connection_result(&failure, "custom", "vendor/model").unwrap_err();
        assert!(error.contains("API key"));
        assert!(!error.contains("fake-secret"));
    }

    #[test]
    fn active_exit_does_not_launch_qoder_cli_for_metadata() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let result = runtime.block_on(Agent::Qoder("never-launch-this-test-command")
            .latest(&Version::new(1, 0, 0), Some(&client)));
        assert!(result.unwrap_err().contains("Qoder"));
    }

    #[test]
    fn failed_proxy_metadata_never_reaches_direct_listener() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let direct = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        let direct_url = format!("http://{}/version", direct.local_addr().unwrap());
        let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .no_proxy()
            .proxy(reqwest::Proxy::all(proxy_url).unwrap())
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        direct.set_nonblocking(true).unwrap();
        proxy.set_nonblocking(true).unwrap();
        let worker = thread::spawn(move || {
            let start = std::time::Instant::now();
            while start.elapsed() < Duration::from_secs(3) {
                match proxy.accept() {
                    Ok((mut request, _)) => {
                        // macOS inherits nonblocking mode from the listener.
                        request.set_nonblocking(false).unwrap();
                        request.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                        let mut bytes = [0; 2048];
                        assert!(request.read(&mut bytes).unwrap() > 0);
                        request.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                        return;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(5)),
                    Err(e) => panic!("proxy test listener: {e}"),
                }
            }
            panic!("the fixed client did not use the configured proxy");
        });
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert!(runtime.block_on(remote_version(&direct_url, "/version", Some(&client))).is_err());
        worker.join().unwrap();
        assert_eq!(direct.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
    }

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
        assert_eq!(profile_executable("PATH=/opt/tools provider acp"), None);
        assert_eq!(profile_executable("env -i provider acp"), None);
        assert_eq!(profile_executable("'prefix'provider acp"), None);
    }

    #[test]
    fn matches_windows_npm_cmd_candidates() {
        assert_eq!(windows_candidates("agent tool", ".EXE;.CMD"), [PathBuf::from("agent tool.EXE"), PathBuf::from("agent tool.CMD")]);
        assert_eq!(windows_candidates("entry.cmd", ".EXE;.CMD"), [PathBuf::from("entry.cmd")]);
    }

    #[cfg(windows)]
    #[test]
    fn finds_windows_cmd_in_path_with_spaces_without_running_it() {
        let dir = std::env::temp_dir().join(format!("vanta probe {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("agent tool.cmd"), "@exit /b 99\r\n").unwrap();
        let search_path = std::env::join_paths([&dir]).unwrap();
        let name = "agent tool";
        assert_eq!(search_executable(Path::new(name), &windows_candidates(name, ".EXE;.CMD"), Some(&search_path)), Some(true));
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(search_executable(Path::new(name), &windows_candidates(name, ".EXE;.CMD"), Some(&search_path)), Some(false));
    }

    #[cfg(unix)]
    #[test]
    fn detects_executable_without_running_it_and_ignores_startup_noise() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("vanta probe {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let executable = dir.join("test tool");
        std::fs::write(&executable, "#!/bin/sh\nexit 99\n").unwrap();
        let bytes = format!("startup noise\0VANTA_AGENT_LOGIN_PATH:{}\0trailing noise", dir.display());
        let env_path = parse_login_path(bytes.as_bytes());
        let name = PathBuf::from("test tool");
        assert_eq!(search_executable(&name, std::slice::from_ref(&name), env_path), Some(false));
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(search_executable(&name, std::slice::from_ref(&name), env_path), Some(true));
        assert_eq!(parse_login_path(b"login banner only"), None);
        assert_eq!(search_executable(Path::new("./test tool"), &[PathBuf::from("./test tool")], env_path), None);
        std::fs::remove_dir_all(dir).unwrap();

        let output = std::process::Command::new("/bin/sh").args(["-ilc", LOGIN_PATH_SCRIPT]).output().unwrap();
        assert!(output.status.success());
        assert!(parse_login_path(&output.stdout).is_some_and(|path| !path.is_empty()));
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
