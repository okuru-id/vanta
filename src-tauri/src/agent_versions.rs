//! Versi CLI/adapter yang dikenal. Perintah dari profil hanya dipakai untuk memilih preset.

use crate::{acp::shell, i18n::tr, proxy_exit::ProxyExit};
#[cfg(unix)]
use crate::acp::agent_login_shell;
use semver::Version;
use serde::{Deserialize, Serialize};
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
pub async fn pi_provider_config(cwd: String, agent_dir: Option<String>) -> Result<PiProviderConfig, String> {
    let dir = pi_agent_dir(&cwd, agent_dir).await?;
    let providers = match tokio::fs::read_to_string(dir.join("models.json")).await {
        Ok(content) => parse_pi_providers(&content).map_err(|_| invalid_pi_config())?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
        Err(_) => return Err(tr("Gagal membaca models.json Pi.", "Could not read Pi models.json.").into()),
    };
    Ok(PiProviderConfig { agent_dir: dir, providers })
}

pub(crate) async fn shell_env_var(cwd: &Path, name: &str) -> Option<String> {
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    #[cfg(unix)]
    {
        let mut process = shell(&format!("printenv {name}"));
        process.current_dir(cwd);
        run_output(process, PROBE_TIMEOUT).await.ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .and_then(|out| out.lines().last().map(str::to_owned))
            .filter(|val| !val.is_empty())
            .or_else(|| std::env::var(name).ok().filter(|val| !val.is_empty()))
    }
    #[cfg(not(unix))]
    {
        let _ = cwd;
        std::env::var(name).ok().filter(|val| !val.is_empty())
    }
}

pub(crate) async fn pi_agent_dir(cwd: &str, agent_dir: Option<String>) -> Result<PathBuf, String> {
    let cwd = PathBuf::from(crate::acp::workdir(cwd)?);
    let agent_dir = match agent_dir {
        Some(dir) => Some(dir),
        None => shell_env_var(&cwd, "PI_CODING_AGENT_DIR").await,
    };
    let home = dirs::home_dir().ok_or_else(unavailable)?;
    Ok(match agent_dir.as_deref().filter(|dir| !dir.is_empty()) {
        Some("~") => home,
        Some(dir) => match dir.strip_prefix("~/").or_else(|| dir.strip_prefix("~\\")) {
            Some(rest) => home.join(rest),
            None => cwd.join(dir),
        },
        None => home.join(".pi").join("agent"),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PiProviderConfig {
    agent_dir: PathBuf,
    providers: HashMap<String, PiConfiguredProvider>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PiModelDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Vec<String>>,
}

impl PiModelDetails {
    pub(crate) fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.context_window.is_none()
            && self.max_tokens.is_none()
            && self.reasoning.is_none()
            && self.input.is_none()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PiFetchedModel {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Vec<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PiConfiguredProvider {
    api: Option<String>,
    base_url: Option<String>,
    models: Vec<String>,
    model_details: HashMap<String, PiModelDetails>,
    has_api_key: bool,
    api_key_env: Option<String>,
    auth: String,
}

fn pi_env_var_name(key: &str) -> Option<String> {
    static ENV_NAME: OnceLock<regex::Regex> = OnceLock::new();
    let env_name = ENV_NAME.get_or_init(|| regex::Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*$").unwrap());
    key.strip_prefix("${").and_then(|name| name.strip_suffix('}'))
        .or_else(|| key.strip_prefix('$'))
        .filter(|name| env_name.is_match(name))
        .map(str::to_owned)
}

fn pi_default_env_key(id: &str) -> String {
    let suffix: String = id.chars().map(|c| {
        if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }
    }).collect();
    format!("$VANTA_PI_KEY_{suffix}")
}

pub(crate) fn mask_pi_comments(content: &str) -> std::borrow::Cow<'_, str> {
    // Pi allows JSON comments. Match quoted strings first so URLs and key values stay intact.
    static TOKENS: OnceLock<regex::Regex> = OnceLock::new();
    TOKENS.get_or_init(|| regex::Regex::new(r#""(?:[^"\\]|\\.)*"|//[^\r\n]*|(?s:/\*.*?\*/)"#).unwrap())
        .replace_all(content, |m: &regex::Captures| {
            if m[0].starts_with('/') { " ".repeat(m[0].len()) } else { m[0].to_owned() }
        })
}

fn parse_pi_providers(content: &str) -> serde_json::Result<HashMap<String, PiConfiguredProvider>> {
    let stripped = mask_pi_comments(content.trim_start_matches('\u{feff}'));
    let data: Value = serde_json::from_str(&stripped)?;
    Ok(data["providers"].as_object().into_iter().flatten().map(|(id, config)| {
        let api = config["api"].as_str().filter(|value| !value.is_empty()).map(str::to_owned);
        let base_url = config["baseUrl"].as_str().filter(|value| !value.is_empty()).map(str::to_owned);
        let key = config["apiKey"].as_str().filter(|key| !key.is_empty());
        let api_key_env = key.and_then(pi_env_var_name);
        let auth = match key {
            Some("vanta-no-auth") => "none",
            Some(_) if api_key_env.is_some() => "profile",
            None => "piLogin",
            Some(_) => "custom",
        }.to_owned();
        let mut models = Vec::new();
        let mut model_details = HashMap::new();
        for model in config["models"].as_array().into_iter().flatten() {
            let Some(model_id) = model["id"].as_str() else { continue };
            models.push(model_id.to_owned());
            let details = PiModelDetails {
                name: model["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned),
                context_window: parse_positive_u64(&model["contextWindow"]),
                max_tokens: parse_positive_u64(&model["maxTokens"]),
                reasoning: model["reasoning"].as_bool(),
                input: sanitize_pi_input_modalities(model.get("input")),
            };
            if !details.is_empty() {
                model_details.insert(model_id.to_owned(), details);
            }
        }
        (id.clone(), PiConfiguredProvider {
            api,
            base_url,
            models,
            model_details,
            has_api_key: key.is_some(),
            api_key_env,
            auth,
        })
    }).collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiNewProvider {
    id: String,
    api: PiProviderApi,
    base_url: String,
    models: Vec<String>,
    #[serde(default)]
    model_details: HashMap<String, PiModelDetails>,
    auth: PiProviderAuth,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiUpdateProvider {
    id: String,
    api: Option<String>,
    base_url: Option<String>,
    models: Vec<String>,
    #[serde(default)]
    model_details: Option<HashMap<String, PiModelDetails>>,
    auth: PiUpdateProviderAuth,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum PiProviderApi {
    OpenaiCompletions,
    AnthropicMessages,
    GoogleGenerativeAi,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum PiProviderAuth {
    Profile,
    PiLogin,
    None,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum PiUpdateProviderAuth {
    Profile,
    PiLogin,
    None,
    Keep,
}

fn invalid_pi_config() -> String {
    tr("Konfigurasi models.json Pi tidak valid.", "Pi models.json configuration is invalid.").into()
}

fn pi_provider_exists() -> String {
    tr("ID sudah digunakan oleh provider atau kredensial Pi. Pilih ID lain.", "A Pi provider or credential already uses this ID. Choose another ID.").into()
}

fn pi_provider_not_found() -> String {
    tr("Provider Pi tidak ditemukan di models.json.", "Pi provider was not found in models.json.").into()
}

pub(crate) fn parse_pi_base_url(raw: &str) -> Result<String, String> {
    let url = url::Url::parse(raw.trim()).ok().filter(|url| {
        matches!(url.scheme(), "http" | "https") && url.host().is_some() && url.username().is_empty()
            && url.password().is_none() && url.query().is_none() && url.fragment().is_none()
    }).ok_or_else(|| tr("URL dasar provider tidak valid.", "The provider base URL is invalid.").to_owned())?;
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub(crate) fn validate_pi_models(models: &[String], allow_empty: bool) -> Result<(), String> {
    if (!allow_empty && models.is_empty()) || models.iter().any(|id| {
        id.is_empty() || id.starts_with('-') || id.chars().any(|c| c.is_whitespace() || c.is_control())
    }) {
        return Err(tr("Isi ID model tanpa spasi, satu per baris.", "Enter model IDs without spaces, one per line.").into());
    }
    Ok(())
}

pub(crate) fn validate_pi_model_details(details: &HashMap<String, PiModelDetails>) -> Result<(), String> {
    for item in details.values() {
        if item.context_window == Some(0) {
            return Err(tr("Context window model harus lebih besar dari 0.", "Model context window must be greater than 0.").into());
        }
        if item.max_tokens == Some(0) {
            return Err(tr("Batas output token model harus lebih besar dari 0.", "Model max output tokens must be greater than 0.").into());
        }
    }
    Ok(())
}

pub(crate) fn parse_positive_u64(value: &Value) -> Option<u64> {
    if let Some(n) = value.as_u64() {
        return (n > 0).then_some(n);
    }
    if let Some(n) = value.as_i64() {
        return (n > 0).then_some(n as u64);
    }
    if let Some(n) = value.as_f64() {
        if n.is_finite() && n >= 1.0 && n <= u64::MAX as f64 && n.fract() == 0.0 {
            return Some(n as u64);
        }
    }
    if let Some(s) = value.as_str() {
        if let Ok(n) = s.trim().parse::<u64>() {
            return (n > 0).then_some(n);
        }
    }
    None
}

pub(crate) fn sanitize_pi_input_modalities(value: Option<&Value>) -> Option<Vec<String>> {
    let arr = value?.as_array()?;
    let mut has_text = false;
    let mut has_image = false;
    for entry in arr {
        let Some(raw) = entry.as_str() else { continue };
        match raw.trim().to_ascii_lowercase().as_str() {
            "text" => has_text = true,
            "image" => has_image = true,
            _ => {}
        }
    }
    if has_image {
        Some(vec!["text".into(), "image".into()])
    } else if has_text {
        Some(vec!["text".into()])
    } else {
        None
    }
}

pub(crate) fn sanitize_pi_input_slice(values: &[String]) -> Option<Vec<String>> {
    let mut has_text = false;
    let mut has_image = false;
    for raw in values {
        match raw.trim().to_ascii_lowercase().as_str() {
            "text" => has_text = true,
            "image" => has_image = true,
            _ => {}
        }
    }
    if has_image {
        Some(vec!["text".into(), "image".into()])
    } else if has_text {
        Some(vec!["text".into()])
    } else {
        None
    }
}

fn apply_pi_model_details(
    model_obj: &mut serde_json::Map<String, Value>,
    details: Option<&PiModelDetails>,
    sync_limits: bool,
) {
    if let Some(d) = details {
        if let Some(name) = d.name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            model_obj.insert("name".into(), Value::String(name.to_owned()));
        }
        match d.context_window {
            Some(cw) if cw > 0 => {
                model_obj.insert("contextWindow".into(), Value::from(cw));
            }
            None if sync_limits => {
                model_obj.remove("contextWindow");
            }
            _ => {}
        }
        match d.max_tokens {
            Some(mt) if mt > 0 => {
                model_obj.insert("maxTokens".into(), Value::from(mt));
            }
            None if sync_limits => {
                model_obj.remove("maxTokens");
            }
            _ => {}
        }
        if let Some(reasoning) = d.reasoning {
            model_obj.insert("reasoning".into(), Value::Bool(reasoning));
        }
        if let Some(input) = d.input.as_deref().and_then(sanitize_pi_input_slice) {
            model_obj.insert("input".into(), serde_json::json!(input));
        }
    } else if sync_limits {
        model_obj.remove("contextWindow");
        model_obj.remove("maxTokens");
    }
}

fn build_pi_model_value(model_id: &str, details: Option<&PiModelDetails>) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("id".into(), Value::String(model_id.to_owned()));
    apply_pi_model_details(&mut obj, details, false);
    Value::Object(obj)
}

fn is_google_openai_compat(api: Option<&str>, base_url: Option<&str>) -> bool {
    if api != Some("openai-completions") {
        return false;
    }
    base_url
        .and_then(|raw| url::Url::parse(raw).ok())
        .and_then(|url| url.host_str().map(|host| host.eq_ignore_ascii_case("generativelanguage.googleapis.com")))
        .unwrap_or(false)
}

fn apply_pi_provider_compat(obj: &mut serde_json::Map<String, Value>) {
    let api = obj.get("api").and_then(Value::as_str);
    let base_url = obj.get("baseUrl").and_then(Value::as_str);
    if !is_google_openai_compat(api, base_url) {
        return;
    }
    match obj.entry("compat") {
        serde_json::map::Entry::Occupied(mut entry) => {
            if let Some(compat) = entry.get_mut().as_object_mut() {
                compat.entry("supportsStore").or_insert(Value::Bool(false));
                compat.entry("supportsLongCacheRetention").or_insert(Value::Bool(false));
            }
        }
        serde_json::map::Entry::Vacant(entry) => {
            entry.insert(serde_json::json!({
                "supportsStore": false,
                "supportsLongCacheRetention": false,
            }));
        }
    }
}

/// Insert one entry without reformatting the user's JSON or removing comments.
fn insert_pi_provider(content: &mut String, id: &str, config: Value) -> Result<(), String> {
    use serde_json::value::RawValue;
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    let masked = mask_pi_comments(body);
    let root: &RawValue = serde_json::from_str(&masked).map_err(|_| invalid_pi_config())?;
    let fields: HashMap<String, &RawValue> = serde_json::from_str(root.get()).map_err(|_| invalid_pi_config())?;
    let (object, comma, entry) = match fields.get("providers") {
        Some(providers) => {
            let entries: HashMap<String, &RawValue> = serde_json::from_str(providers.get()).map_err(|_| invalid_pi_config())?;
            if entries.contains_key(id) {
                return Err(pi_provider_exists());
            }
            (providers.get(), !entries.is_empty(), format!("{}: {config}", serde_json::json!(id)))
        }
        None => (root.get(), !fields.is_empty(), format!("\"providers\": {}", serde_json::json!({ id: config }))),
    };
    let offset = content.len() - body.len() + (object.as_ptr() as usize - masked.as_ptr() as usize) + 1;
    let comma = if comma { "," } else { "" };
    content.insert_str(offset, &format!("\n  {entry}{comma}\n"));
    Ok(())
}

/// Update one entry in-place without reformatting the rest of models.json or removing comments.
fn replace_pi_provider(content: &mut String, update: &PiUpdateProvider) -> Result<(), String> {
    use serde_json::value::RawValue;
    let id = update.id.trim();
    if id.is_empty() {
        return Err(pi_provider_not_found());
    }
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    let bom_len = content.len() - body.len();
    let masked = mask_pi_comments(body);
    let root: &RawValue = serde_json::from_str(&masked).map_err(|_| invalid_pi_config())?;
    let fields: HashMap<String, &RawValue> = serde_json::from_str(root.get()).map_err(|_| invalid_pi_config())?;
    let providers = fields.get("providers").ok_or_else(pi_provider_not_found)?;
    let entries: HashMap<String, &RawValue> = serde_json::from_str(providers.get()).map_err(|_| invalid_pi_config())?;
    let existing = entries.get(id).ok_or_else(pi_provider_not_found)?;
    let mut obj = match serde_json::from_str::<Value>(existing.get()).map_err(|_| invalid_pi_config())? {
        Value::Object(map) => map,
        _ => return Err(invalid_pi_config()),
    };

    let had_base_url = obj.get("baseUrl").and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    match update.base_url.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            obj.insert("baseUrl".into(), Value::String(parse_pi_base_url(raw)?));
        }
        None if had_base_url => {
            return Err(tr("URL dasar provider tidak valid.", "The provider base URL is invalid.").into());
        }
        None => {}
    }

    if let Some(api) = update.api.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if api.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(tr("Protokol API provider tidak valid.", "The provider API protocol is invalid.").into());
        }
        obj.insert("api".into(), Value::String(api.to_owned()));
    }

    validate_pi_models(&update.models, true)?;
    if let Some(details) = update.model_details.as_ref() {
        validate_pi_model_details(details)?;
    }
    if update.models.is_empty() {
        obj.remove("models");
    } else {
        let mut existing_models: HashMap<String, Value> = obj.get("models")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("id").and_then(Value::as_str).map(|m| (m.to_owned(), item.clone())))
            .collect();
        let next_models = update.models.iter().map(|model_id| {
            let mut value = existing_models.remove(model_id).unwrap_or_else(|| serde_json::json!({ "id": model_id }));
            if let Some(details_map) = update.model_details.as_ref() {
                if let Some(map) = value.as_object_mut() {
                    apply_pi_model_details(map, details_map.get(model_id), true);
                }
            }
            value
        }).collect();
        obj.insert("models".into(), Value::Array(next_models));
    }

    match update.auth {
        PiUpdateProviderAuth::Keep => {}
        PiUpdateProviderAuth::Profile => {
            let keep_env = obj.get("apiKey")
                .and_then(Value::as_str)
                .is_some_and(|key| pi_env_var_name(key).is_some());
            if !keep_env {
                obj.insert("apiKey".into(), Value::String(pi_default_env_key(id)));
            }
        }
        PiUpdateProviderAuth::None => {
            obj.insert("apiKey".into(), Value::String("vanta-no-auth".into()));
        }
        PiUpdateProviderAuth::PiLogin => {
            obj.remove("apiKey");
        }
    }

    apply_pi_provider_compat(&mut obj);

    let start = bom_len + (existing.get().as_ptr() as usize - masked.as_ptr() as usize);
    let end = start + existing.get().len();
    content.replace_range(start..end, &Value::Object(obj).to_string());
    Ok(())
}

/// Remove one entry from providers without reformatting the rest of models.json or removing comments.
fn remove_pi_provider_entry(content: &mut String, id: &str) -> Result<(), String> {
    use serde_json::value::RawValue;
    let id = id.trim();
    if id.is_empty() {
        return Err(pi_provider_not_found());
    }
    let body = content.strip_prefix('\u{feff}').unwrap_or(content);
    let bom_len = content.len() - body.len();
    let masked = mask_pi_comments(body);
    let root: &RawValue = serde_json::from_str(&masked).map_err(|_| invalid_pi_config())?;
    let fields: HashMap<String, &RawValue> = serde_json::from_str(root.get()).map_err(|_| invalid_pi_config())?;
    let providers = fields.get("providers").ok_or_else(pi_provider_not_found)?;
    let entries: HashMap<String, &RawValue> = serde_json::from_str(providers.get()).map_err(|_| invalid_pi_config())?;
    let existing = entries.get(id).ok_or_else(pi_provider_not_found)?;
    let bytes = masked.as_bytes();
    let val_start = existing.get().as_ptr() as usize - masked.as_ptr() as usize;
    let val_end = val_start + existing.get().len();

    let mut cursor = val_start;
    while cursor > 0 && bytes[cursor - 1].is_ascii_whitespace() {
        cursor -= 1;
    }
    if cursor == 0 || bytes[cursor - 1] != b':' {
        return Err(invalid_pi_config());
    }
    cursor -= 1;
    while cursor > 0 && bytes[cursor - 1].is_ascii_whitespace() {
        cursor -= 1;
    }
    if cursor == 0 || bytes[cursor - 1] != b'"' {
        return Err(invalid_pi_config());
    }
    cursor -= 1;
    let mut key_start = None;
    while cursor > 0 {
        cursor -= 1;
        if bytes[cursor] == b'"' {
            let mut slashes = 0usize;
            let mut back = cursor;
            while back > 0 && bytes[back - 1] == b'\\' {
                slashes += 1;
                back -= 1;
            }
            if slashes % 2 == 0 {
                key_start = Some(cursor);
                break;
            }
        }
    }
    let key_start = key_start.ok_or_else(invalid_pi_config)?;

    let mut after = val_end;
    while after < bytes.len() && bytes[after].is_ascii_whitespace() {
        after += 1;
    }
    let after_comma = (after < bytes.len() && bytes[after] == b',').then_some(after);

    let before_comma = if after_comma.is_none() {
        let mut before = key_start;
        while before > 0 && bytes[before - 1].is_ascii_whitespace() {
            before -= 1;
        }
        (before > 0 && bytes[before - 1] == b',').then_some(before - 1)
    } else {
        None
    };

    if let Some(comma) = after_comma {
        content.remove(bom_len + comma);
        content.replace_range((bom_len + key_start)..(bom_len + val_end), "");
    } else if let Some(comma) = before_comma {
        content.replace_range((bom_len + key_start)..(bom_len + val_end), "");
        content.remove(bom_len + comma);
    } else {
        content.replace_range((bom_len + key_start)..(bom_len + val_end), "");
    }
    Ok(())
}

static PI_MODELS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn mutate_pi_models_file(
    dir: PathBuf,
    require_existing: bool,
    mutate: impl FnOnce(&mut String) -> Result<(), String>,
) -> Result<PiProviderConfig, String> {
    use std::{fs, io::Write};
    let write_error = |_| tr("Gagal menyimpan models.json Pi.", "Could not save Pi models.json.").to_owned();
    fs::create_dir_all(&dir).map_err(write_error)?;
    let path = dir.join("models.json");
    let resolved = match fs::symlink_metadata(&path) {
        Ok(_) => fs::canonicalize(&path).map_err(write_error)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => path,
        Err(error) => return Err(write_error(error)),
    };
    let original = match fs::read_to_string(&resolved) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(write_error(error)),
    };
    if require_existing && original.is_none() {
        return Err(pi_provider_not_found());
    }
    let mut updated = original.as_deref().unwrap_or("{}\n").to_owned();
    mutate(&mut updated)?;
    let providers = parse_pi_providers(&updated).map_err(|_| invalid_pi_config())?;
    let mut file = tempfile::NamedTempFile::new_in(resolved.parent().ok_or_else(unavailable)?).map_err(write_error)?;
    file.write_all(updated.as_bytes()).map_err(write_error)?;
    file.as_file().sync_all().map_err(write_error)?;
    if original.is_some() {
        if fs::read_to_string(&resolved).map_err(write_error).ok().as_ref() != original.as_ref() {
            return Err(tr("Konfigurasi Pi berubah. Coba simpan provider lagi.", "Pi configuration changed. Try saving the provider again.").into());
        }
        file.persist(&resolved).map_err(|error| write_error(error.error))?;
    } else {
        file.persist_noclobber(&resolved).map_err(|error| write_error(error.error))?;
    }
    Ok(PiProviderConfig { agent_dir: dir, providers })
}

#[tauri::command]
pub async fn pi_add_provider(cwd: String, agent_dir: Option<String>, pi_command: Option<String>, provider: PiNewProvider) -> Result<PiProviderConfig, String> {
    let id = provider.id.trim();
    if id.len() > 64 || !id.starts_with(|c: char| c.is_ascii_lowercase()) ||
        !id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
        return Err(tr("Gunakan huruf kecil, angka, dan tanda hubung untuk ID provider. Awali dengan huruf.", "Use lowercase letters, numbers, and hyphens for the provider ID. Start with a letter.").into());
    }
    let base_url = parse_pi_base_url(&provider.base_url)?;
    validate_pi_models(&provider.models, true)?;
    validate_pi_model_details(&provider.model_details)?;
    let dir = pi_agent_dir(&cwd, agent_dir).await?;
    let dirname = dir.to_str().ok_or_else(unavailable)?;
    let executable = pi_executable(pi_command);
    // Pi can use an existing provider's credentials even if its endpoint is overridden.
    // Ask the installed CLI whether the ID is available before defining a new endpoint.
    let mut process = pi_cli(&executable, &["--agent-dir", dirname, "auth", "check", "--provider", id, "--json", "--no-refresh"]);
    process.current_dir(crate::acp::workdir(&cwd)?);
    let check = run_output(process, PROBE_TIMEOUT).await?;
    let status = String::from_utf8_lossy(&check.stdout).lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|status| status["provider"] == id)
        .ok_or_else(|| tr(
            "Pi tidak dapat memeriksa ID provider. Periksa instalasi dan versi CLI Pi.",
            "Pi could not check the provider ID. Check your Pi CLI installation and version.",
        ).to_owned())?;
    if status["reason"] != "provider_not_found" {
        return Err(pi_provider_exists());
    }
    let mut config = serde_json::json!({
        "api": provider.api,
        "baseUrl": base_url,
    });
    if let Some(obj) = config.as_object_mut() {
        apply_pi_provider_compat(obj);
    }
    if !provider.models.is_empty() {
        config["models"] = provider.models.iter()
            .map(|model_id| build_pi_model_value(model_id, provider.model_details.get(model_id)))
            .collect::<Vec<_>>()
            .into();
    }
    match provider.auth {
        PiProviderAuth::Profile => config["apiKey"] = pi_default_env_key(id).into(),
        PiProviderAuth::None => config["apiKey"] = "vanta-no-auth".into(),
        PiProviderAuth::PiLogin => {}
    }
    let id = id.to_owned();
    tauri::async_runtime::spawn_blocking(move || save_pi_provider(dir, &id, config))
        .await.map_err(|_| unavailable())?
}

fn extract_pi_context_window(item: &Value) -> Option<u64> {
    [
        item.get("contextWindow"),
        item.get("context_window"),
        item.get("context_length"),
        item.get("contextLength"),
        item.get("inputTokenLimit"),
        item.get("input_token_limit"),
        item.get("max_input_tokens"),
        item.get("maxInputTokens"),
        item.get("max_model_len"),
        item.get("max_context_length"),
        item.get("max_context_tokens"),
        item.get("n_ctx"),
        item.get("top_provider").and_then(|v| v.get("context_length")),
        item.get("limit").and_then(|v| v.get("context")),
        item.get("limits").and_then(|v| v.get("context")),
    ]
    .into_iter()
    .flatten()
    .find_map(parse_positive_u64)
}

fn extract_pi_max_tokens(item: &Value) -> Option<u64> {
    [
        item.get("maxTokens"),
        item.get("max_tokens"),
        item.get("max_output_tokens"),
        item.get("maxOutputTokens"),
        item.get("outputTokenLimit"),
        item.get("output_token_limit"),
        item.get("max_completion_tokens"),
        item.get("maxCompletionTokens"),
        item.get("top_provider").and_then(|v| v.get("max_completion_tokens")),
        item.get("limit").and_then(|v| v.get("output")),
        item.get("limits").and_then(|v| v.get("output")),
    ]
    .into_iter()
    .flatten()
    .find_map(parse_positive_u64)
}

fn extract_pi_reasoning(item: &Value) -> Option<bool> {
    if let Some(b) = item.get("reasoning").and_then(Value::as_bool) {
        return Some(b);
    }
    if let Some(b) = item.get("thinking").and_then(Value::as_bool) {
        return Some(b);
    }
    if item.get("supported_reasoning_levels").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
        return Some(true);
    }
    None
}

fn extract_pi_input_modalities(item: &Value) -> Option<Vec<String>> {
    let raw = item.get("input")
        .or_else(|| item.get("modalities").and_then(|v| v.get("input")))
        .or_else(|| item.get("architecture").and_then(|v| v.get("input_modalities")));
    let modalities = sanitize_pi_input_modalities(raw)?;
    // Only emit when image input is supported; Pi defaults to ["text"].
    modalities.iter().any(|m| m == "image").then_some(modalities)
}

fn extract_pi_model_name(item: &Value, id: &str) -> Option<String> {
    let candidate = item.get("displayName").and_then(Value::as_str)
        .or_else(|| {
            if item.get("id").and_then(Value::as_str).is_some() {
                item.get("name").and_then(Value::as_str)
            } else {
                None
            }
        });
    candidate
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != id)
        .map(str::to_owned)
}

fn extract_pi_models(body: &Value) -> Vec<PiFetchedModel> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let items = body.get("data").and_then(Value::as_array)
        .or_else(|| body.get("models").and_then(Value::as_array))
        .or_else(|| body.as_array());
    for item in items.into_iter().flatten() {
        let raw_id = item.as_str()
            .or_else(|| item.get("id").and_then(Value::as_str))
            .or_else(|| item.get("name").and_then(Value::as_str));
        let Some(raw) = raw_id else { continue };
        let trimmed = raw.trim();
        let id = trimmed.strip_prefix("models/").unwrap_or(trimmed);
        if id.is_empty()
            || id.starts_with('-')
            || id.chars().any(|c| c.is_whitespace() || c.is_control())
            || !seen.insert(id.to_owned())
        {
            continue;
        }
        out.push(PiFetchedModel {
            id: id.to_owned(),
            name: extract_pi_model_name(item, id),
            context_window: extract_pi_context_window(item),
            max_tokens: extract_pi_max_tokens(item),
            reasoning: extract_pi_reasoning(item),
            input: extract_pi_input_modalities(item),
        });
    }
    out
}

fn append_url_segments(base: &url::Url, segments: &[&str]) -> Option<url::Url> {
    let mut url = base.clone();
    {
        let mut path = url.path_segments_mut().ok()?;
        path.pop_if_empty().extend(segments.iter().copied());
    }
    Some(url)
}

fn pi_models_endpoints(base: &url::Url, api: Option<&str>) -> Vec<url::Url> {
    let last_segment = base.path_segments()
        .and_then(|mut segments| segments.rfind(|seg| !seg.is_empty()));
    let ends_with_v1 = last_segment == Some("v1");
    let ends_with_google_version = matches!(last_segment, Some("v1" | "v1beta"));
    let paths: &[&[&str]] = match api {
        Some("anthropic-messages") => {
            if ends_with_v1 { &[&["models"]] } else { &[&["v1", "models"], &["models"]] }
        }
        Some("google-generative-ai") => {
            if ends_with_google_version { &[&["models"]] } else { &[&["v1beta", "models"], &["models"]] }
        }
        _ => {
            if ends_with_v1 { &[&["models"]] } else { &[&["models"], &["v1", "models"], &["api", "tags"]] }
        }
    };
    paths.iter().filter_map(|segments| append_url_segments(base, segments)).collect()
}

async fn resolve_stored_pi_api_key(dir: &Path, provider_id: &str) -> Option<String> {
    if let Ok(content) = tokio::fs::read_to_string(dir.join("models.json")).await {
        let stripped = mask_pi_comments(content.trim_start_matches('\u{feff}'));
        if let Ok(data) = serde_json::from_str::<Value>(&stripped) {
            if let Some(key) = data["providers"][provider_id]["apiKey"].as_str().map(str::trim).filter(|k| !k.is_empty()) {
                if key == "vanta-no-auth" || key.starts_with('!') {
                    return None;
                }
                if let Some(env_name) = pi_env_var_name(key) {
                    if let Ok(val) = std::env::var(env_name) {
                        if !val.trim().is_empty() {
                            return Some(val.trim().to_owned());
                        }
                    }
                } else {
                    return Some(key.to_owned());
                }
            }
        }
    }
    if let Ok(content) = tokio::fs::read_to_string(dir.join("auth.json")).await {
        if let Ok(auth) = serde_json::from_str::<Value>(&content) {
            for field in ["key", "access"] {
                if let Some(val) = auth[provider_id][field].as_str().map(str::trim).filter(|v| !v.is_empty()) {
                    return Some(val.to_owned());
                }
            }
        }
    }
    None
}

pub(crate) async fn fetch_pi_models_http(
    base_url: &str,
    api: Option<&str>,
    api_key: Option<&str>,
) -> Result<Vec<PiFetchedModel>, String> {
    use reqwest::{redirect::Policy, StatusCode};
    const MAX_MODELS_BYTES: usize = 4 * 1024 * 1024;
    let parsed_url = url::Url::parse(&parse_pi_base_url(base_url)?)
        .map_err(|_| tr("URL dasar provider tidak valid.", "The provider base URL is invalid.").to_owned())?;
    let is_anthropic = api == Some("anthropic-messages");
    let is_google = api == Some("google-generative-ai");
    let endpoints = pi_models_endpoints(&parsed_url, api);
    if endpoints.is_empty() {
        return Err(tr("URL dasar provider tidak valid.", "The provider base URL is invalid.").into());
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(Policy::none())
        .build()
        .map_err(|_| tr("Gagal menyiapkan koneksi HTTP ke provider.", "Could not initialize HTTP client for provider.").to_owned())?;

    let mut last_status: Option<StatusCode> = None;
    for (index, endpoint) in endpoints.iter().enumerate() {
        let mut request = client.get(endpoint.clone());
        if is_anthropic {
            request = request.header("anthropic-version", "2023-06-01");
            if let Some(key) = api_key {
                request = request.header("x-api-key", key);
            }
        } else if is_google {
            if let Some(key) = api_key {
                request = request.header("x-goog-api-key", key);
            }
        } else if let Some(key) = api_key {
            request = request.bearer_auth(key);
        }
        let mut response = request.send().await.map_err(|error| -> String {
            if error.is_timeout() {
                tr("Waktu tunggu mengambil daftar model habis.", "Timed out fetching models from provider.").into()
            } else {
                tr("Tidak dapat menghubungi provider. Periksa URL dasar dan koneksi.", "Could not reach the provider. Check the base URL and connection.").into()
            }
        })?;
        let status = response.status();
        if status.is_success() {
            if response.content_length().is_some_and(|len| len > MAX_MODELS_BYTES as u64) {
                return Err(tr("Respons daftar model terlalu besar.", "The model list response is too large.").into());
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| tr(
                "Gagal membaca respons daftar model dari provider.",
                "Could not read the model list response from the provider.",
            ).to_owned())? {
                if chunk.len() > MAX_MODELS_BYTES.saturating_sub(body.len()) {
                    return Err(tr("Respons daftar model terlalu besar.", "The model list response is too large.").into());
                }
                body.extend_from_slice(&chunk);
            }
            let json: Value = serde_json::from_slice(&body).map_err(|_| tr(
                "Format respons daftar model tidak dikenali.",
                "Unrecognized model list response format.",
            ).to_owned())?;
            let mut models = extract_pi_models(&json);
            if is_google_openai_compat(api, Some(base_url)) && models.iter().any(|m| m.context_window.is_none()) {
                let mut native_req = client.get("https://generativelanguage.googleapis.com/v1beta/models");
                if let Some(key) = api_key {
                    native_req = native_req.header("x-goog-api-key", key);
                }
                if let Ok(mut native_res) = native_req.send().await {
                    if native_res.status().is_success() {
                        let mut native_body = Vec::new();
                        let mut ok = true;
                        while let Ok(Some(chunk)) = native_res.chunk().await {
                            if chunk.len() > MAX_MODELS_BYTES.saturating_sub(native_body.len()) {
                                ok = false;
                                break;
                            }
                            native_body.extend_from_slice(&chunk);
                        }
                        if ok {
                            if let Ok(native_json) = serde_json::from_slice::<Value>(&native_body) {
                                let native_map: HashMap<String, PiFetchedModel> = extract_pi_models(&native_json)
                                    .into_iter()
                                    .map(|m| (m.id.clone(), m))
                                    .collect();
                                for model in &mut models {
                                    if let Some(native) = native_map.get(&model.id) {
                                        if model.context_window.is_none() { model.context_window = native.context_window; }
                                        if model.max_tokens.is_none() { model.max_tokens = native.max_tokens; }
                                        if model.name.is_none() { model.name = native.name.clone(); }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            return Ok(models);
        }
        last_status = Some(status);
        let can_fallback = matches!(status, StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED)
            && index + 1 < endpoints.len();
        if !can_fallback {
            break;
        }
    }

    let status = last_status.unwrap_or(StatusCode::NOT_FOUND);
    Err(match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => tr(
            "Autentikasi gagal. Periksa API key untuk mengambil daftar model.",
            "Authentication failed. Check the API key to fetch models.",
        ).into(),
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED => tr(
            "Endpoint daftar model (/models) tidak ditemukan pada URL dasar ini.",
            "The model list endpoint (/models) was not found at this base URL.",
        ).into(),
        StatusCode::TOO_MANY_REQUESTS => tr(
            "Provider membatasi permintaan atau kuota habis.",
            "The provider rate-limited the request or quota was exhausted.",
        ).into(),
        _ => trf!(
            "Provider mengembalikan HTTP {} saat mengambil daftar model.",
            "The provider returned HTTP {} while fetching models.",
            status.as_u16()
        ),
    })
}

#[tauri::command]
pub async fn pi_fetch_provider_models(
    cwd: String,
    agent_dir: Option<String>,
    provider_id: Option<String>,
    api: Option<String>,
    base_url: String,
    api_key: Option<String>,
) -> Result<Vec<PiFetchedModel>, String> {
    let provided_key = api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()).map(str::to_owned);
    let resolved_key = match provided_key {
        Some(key) => Some(key),
        None => match provider_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
            Some(id) => match pi_agent_dir(&cwd, agent_dir).await {
                Ok(dir) => resolve_stored_pi_api_key(&dir, id).await,
                Err(_) => None,
            },
            None => None,
        },
    };
    fetch_pi_models_http(&base_url, api.as_deref(), resolved_key.as_deref()).await
}

#[tauri::command]
pub async fn pi_update_provider(cwd: String, agent_dir: Option<String>, provider: PiUpdateProvider) -> Result<PiProviderConfig, String> {
    let dir = pi_agent_dir(&cwd, agent_dir).await?;
    tauri::async_runtime::spawn_blocking(move || update_pi_provider(dir, provider))
        .await.map_err(|_| unavailable())?
}

#[tauri::command]
pub async fn pi_remove_provider(cwd: String, agent_dir: Option<String>, id: String) -> Result<PiProviderConfig, String> {
    let dir = pi_agent_dir(&cwd, agent_dir).await?;
    tauri::async_runtime::spawn_blocking(move || delete_pi_provider(dir, &id))
        .await.map_err(|_| unavailable())?
}

fn save_pi_provider(dir: PathBuf, id: &str, config: Value) -> Result<PiProviderConfig, String> {
    let _guard = PI_MODELS_LOCK.lock().map_err(|_| unavailable())?;
    let write_error = |_| tr("Gagal menyimpan models.json Pi.", "Could not save Pi models.json.").to_owned();
    let auth = dir.join("auth.json");
    match std::fs::read_to_string(&auth) {
        Ok(content) => {
            let auth: Value = serde_json::from_str(&content).map_err(|_| tr(
                "Gagal membaca kredensial Pi.", "Could not read Pi credentials.",
            ).to_owned())?;
            if auth.get(id).is_some() {
                return Err(pi_provider_exists());
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(write_error(error)),
    }
    mutate_pi_models_file(dir, false, |updated| insert_pi_provider(updated, id, config))
}

fn update_pi_provider(dir: PathBuf, provider: PiUpdateProvider) -> Result<PiProviderConfig, String> {
    let _guard = PI_MODELS_LOCK.lock().map_err(|_| unavailable())?;
    mutate_pi_models_file(dir, true, |updated| replace_pi_provider(updated, &provider))
}

fn delete_pi_provider(dir: PathBuf, id: &str) -> Result<PiProviderConfig, String> {
    let _guard = PI_MODELS_LOCK.lock().map_err(|_| unavailable())?;
    mutate_pi_models_file(dir, true, |updated| remove_pi_provider_entry(updated, id))
}

#[tauri::command]
pub async fn pi_test_connection(model: String, env: HashMap<String, String>, cwd: String) -> Result<(), String> {
    let Some((provider, id)) = model.trim().split_once('/').filter(|(provider, id)| {
        !provider.is_empty() && !id.is_empty() && !provider.starts_with('-') && !id.starts_with('-')
    }) else {
        return Err(tr("Isi model Pi dengan format provider/model.", "Enter a Pi model in provider/model format.").into());
    };
    let executable = pi_executable(env.get("PI_ACP_PI_COMMAND").cloned());
    let args = [
        "--mode", "json", "--no-session", "--no-tools", "--no-extensions", "--no-mcp",
        "--no-skills", "--no-context-files", "--no-prompt-templates", "--no-approve",
        "--system-prompt", "This is a connection test.", "--thinking", "off",
        "--provider", provider, "--model", id, "--", "Reply with OK.",
    ];
    let mut process = pi_cli(&executable, &args);
    process.envs(env);
    process.current_dir(crate::acp::workdir(&cwd)?);
    let output = run_output(process, Duration::from_secs(45)).await.map_err(|error| {
        // Keep the localized timeout message, but don't return command or environment details.
        if error == agent_command_timeout() { error } else {
            tr("Pi gagal dijalankan. Periksa instalasi CLI Pi.", "Could not start Pi. Check the Pi CLI installation.").into()
        }
    })?;
    pi_connection_result(&output, provider, id)
}

fn pi_executable(configured: Option<String>) -> String {
    configured.or_else(|| std::env::var("PI_ACP_PI_COMMAND").ok())
        .unwrap_or_else(|| if cfg!(windows) { "pi.cmd" } else { "pi" }.into())
}

#[cfg(unix)]
fn pi_cli(executable: &str, args: &[&str]) -> std::process::Command {
    let command = std::iter::once(executable).chain(args.iter().copied())
        .map(crate::acp::quote_shell_word).collect::<Vec<_>>().join(" ");
    shell(&command)
}

#[cfg(windows)]
fn pi_cli(executable: &str, args: &[&str]) -> std::process::Command {
    let mut cmd = crate::platform::command(executable);
    crate::acp::agent_windows_path::refresh(&mut cmd);
    cmd.args(args);
    cmd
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

pub(crate) async fn run_output(process: std::process::Command, limit: Duration) -> Result<std::process::Output, String> {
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
    fn adding_a_pi_provider_preserves_existing_entries_and_comments() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("models.json");
        let existing = "\u{feff}{\n  \"providers\": {\n    // keep this\n    \"kenari\": {\"apiKey\":\"existing-key\",\"baseUrl\":\"http://localhost/v1\"}\n  }\n}";
        std::fs::write(&path, existing).unwrap();
        let provider = serde_json::json!({
            "api": "anthropic-messages",
            "baseUrl": "https://example.test",
            "apiKey": "$VANTA_PI_KEY_FIXTURE",
            "models": [{ "id": "vendor/model" }],
        });
        let config = save_pi_provider(root.path().to_owned(), "fixture", provider.clone()).unwrap();
        assert_eq!(config.providers["fixture"].models, ["vendor/model"]);
        assert_eq!(config.providers["fixture"].api_key_env.as_deref(), Some("VANTA_PI_KEY_FIXTURE"));
        let updated = std::fs::read_to_string(&path).unwrap();
        assert!(updated.starts_with('\u{feff}'));
        assert!(updated.contains(&existing[existing.find("// keep this").unwrap()..]));
        assert!(save_pi_provider(root.path().to_owned(), "fixture", provider.clone()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), updated);
        std::fs::write(root.path().join("auth.json"), r#"{"reserved":{"type":"api_key","key":"old-key"}}"#).unwrap();
        assert!(save_pi_provider(root.path().to_owned(), "reserved", provider.clone()).is_err());
        std::fs::remove_file(&path).unwrap();
        save_pi_provider(root.path().to_owned(), "fixture", provider).unwrap();
        assert!(parse_pi_providers(&std::fs::read_to_string(&path).unwrap()).unwrap().contains_key("fixture"));
    }

    #[test]
    fn reads_pi_provider_models_without_exposing_keys() {
        let providers = parse_pi_providers(r#"{
          // Local Pi configuration
          "providers": {
            "kenari": {
              "baseUrl": "http://localhost:8000/v1",
              "apiKey": "literal-test-secret",
              "models": [{ "id": "vendor/model" }]
            },
            "google": { "apiKey": "$GEMINI_API_KEY" },
            "custom": { "apiKey": "${TEAM_TOKEN}" },
            "command": { "apiKey": "!credential-helper" },
            "no-key": { "api": "openai-completions" }
          }
        }"#).unwrap();
        assert_eq!(providers["kenari"].models, ["vendor/model"]);
        assert_eq!(providers["kenari"].base_url.as_deref(), Some("http://localhost:8000/v1"));
        assert_eq!(providers["kenari"].auth, "custom");
        assert!(providers["kenari"].has_api_key);
        assert_eq!(providers["kenari"].api_key_env, None);
        assert_eq!(providers["google"].api_key_env.as_deref(), Some("GEMINI_API_KEY"));
        assert_eq!(providers["google"].auth, "profile");
        assert_eq!(providers["custom"].api_key_env.as_deref(), Some("TEAM_TOKEN"));
        assert_eq!(providers["command"].api_key_env, None);
        assert_eq!(providers["command"].auth, "custom");
        assert!(!providers["no-key"].has_api_key);
        assert_eq!(providers["no-key"].auth, "piLogin");
        assert_eq!(providers["no-key"].api.as_deref(), Some("openai-completions"));
        let response = serde_json::to_string(&providers).unwrap();
        assert!(!response.contains("literal-test-secret"));
        assert!(!response.contains("credential-helper"));
    }

    #[test]
    fn updating_and_removing_pi_provider_preserves_comments_and_extra_fields() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("models.json");
        let existing = "\u{feff}{\n  \"providers\": {\n    // keep top comment\n    \"kenari\": {\"api\":\"openai-completions\",\"baseUrl\":\"http://localhost/v1\",\"apiKey\":\"literal-secret\",\"headers\":{\"X-Test\":\"1\"},\"models\":[{\"id\":\"m1\",\"contextWindow\":64000}]},\n    // keep second comment\n    \"google\": {\"apiKey\":\"$GEMINI_API_KEY\",\"models\":[{\"id\":\"gemini-2.5-pro\"}]}\n  }\n}";
        std::fs::write(&path, existing).unwrap();

        let updated_cfg = update_pi_provider(root.path().to_owned(), PiUpdateProvider {
            id: "kenari".into(),
            api: Some("anthropic-messages".into()),
            base_url: Some("https://api.example.test/".into()),
            models: vec!["m1".into(), "m2".into()],
            model_details: None,
            auth: PiUpdateProviderAuth::Keep,
        }).unwrap();
        assert_eq!(updated_cfg.providers["kenari"].api.as_deref(), Some("anthropic-messages"));
        assert_eq!(updated_cfg.providers["kenari"].base_url.as_deref(), Some("https://api.example.test"));
        assert_eq!(updated_cfg.providers["kenari"].models, ["m1", "m2"]);
        assert_eq!(updated_cfg.providers["kenari"].model_details.get("m1").and_then(|d| d.context_window), Some(64000));
        assert_eq!(updated_cfg.providers["kenari"].auth, "custom");

        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.starts_with('\u{feff}'));
        assert!(raw.contains("// keep top comment"));
        assert!(raw.contains("// keep second comment"));
        assert!(raw.contains("\"literal-secret\""));
        assert!(raw.contains("\"X-Test\":\"1\""));
        assert!(raw.contains("\"contextWindow\":64000"));

        let mut google_details = HashMap::new();
        google_details.insert("gemini-2.5-pro".into(), PiModelDetails {
            context_window: Some(1_048_576),
            max_tokens: Some(65_536),
            reasoning: Some(true),
            input: Some(vec!["text".into(), "image".into(), "pdf".into()]),
            ..Default::default()
        });
        let google_cfg = update_pi_provider(root.path().to_owned(), PiUpdateProvider {
            id: "google".into(),
            api: None,
            base_url: None,
            models: vec!["gemini-2.5-pro".into(), "gemini-2.5-flash".into()],
            model_details: Some(google_details),
            auth: PiUpdateProviderAuth::Profile,
        }).unwrap();
        assert_eq!(google_cfg.providers["google"].api_key_env.as_deref(), Some("GEMINI_API_KEY"));
        assert_eq!(google_cfg.providers["google"].models, ["gemini-2.5-pro", "gemini-2.5-flash"]);
        assert_eq!(google_cfg.providers["google"].model_details["gemini-2.5-pro"].context_window, Some(1_048_576));
        assert_eq!(google_cfg.providers["google"].model_details["gemini-2.5-pro"].max_tokens, Some(65_536));
        assert_eq!(google_cfg.providers["google"].model_details["gemini-2.5-pro"].input.as_deref(), Some(&["text".to_owned(), "image".to_owned()][..]));

        let after_remove = delete_pi_provider(root.path().to_owned(), "kenari").unwrap();
        assert!(!after_remove.providers.contains_key("kenari"));
        assert!(after_remove.providers.contains_key("google"));
        let raw_after = std::fs::read_to_string(&path).unwrap();
        assert!(raw_after.contains("// keep top comment"));
        assert!(raw_after.contains("// keep second comment"));

        let after_last = delete_pi_provider(root.path().to_owned(), "google").unwrap();
        assert!(after_last.providers.is_empty());
    }

    #[test]
    fn extracts_model_ids_and_metadata_from_common_provider_formats() {
        let openai = extract_pi_models(&serde_json::json!({
            "data": [
                {
                    "id": "deepseek-v4-1-flash-1214",
                    "name": "DeepSeek V4.1 Flash 1214",
                    "context_length": 1_000_000,
                    "max_output_tokens": 384_000,
                    "reasoning": true,
                    "modalities": { "input": ["text", "image", "file"] }
                },
                { "id": "qwen2.5-coder:7b", "top_provider": { "context_length": 131_072, "max_completion_tokens": 8192 } },
                { "id": "deepseek-v4-1-flash-1214" },
                { "id": "bad id" }
            ]
        }));
        assert_eq!(openai.len(), 2);
        assert_eq!(openai[0].id, "deepseek-v4-1-flash-1214");
        assert_eq!(openai[0].name.as_deref(), Some("DeepSeek V4.1 Flash 1214"));
        assert_eq!(openai[0].context_window, Some(1_000_000));
        assert_eq!(openai[0].max_tokens, Some(384_000));
        assert_eq!(openai[0].reasoning, Some(true));
        assert_eq!(openai[0].input.as_deref(), Some(&["text".to_owned(), "image".to_owned()][..]));
        assert_eq!(openai[1].id, "qwen2.5-coder:7b");
        assert_eq!(openai[1].context_window, Some(131_072));
        assert_eq!(openai[1].max_tokens, Some(8192));

        let google = extract_pi_models(&serde_json::json!({
            "models": [
                { "name": "models/gemini-2.5-pro", "displayName": "Gemini 2.5 Pro", "inputTokenLimit": 1_048_576, "outputTokenLimit": 65_536 },
                { "name": "gemma3:4b" }
            ]
        }));
        assert_eq!(google.len(), 2);
        assert_eq!(google[0].id, "gemini-2.5-pro");
        assert_eq!(google[0].name.as_deref(), Some("Gemini 2.5 Pro"));
        assert_eq!(google[0].context_window, Some(1_048_576));
        assert_eq!(google[0].max_tokens, Some(65_536));
        assert_eq!(google[1].id, "gemma3:4b");
    }

    #[tokio::test]
    async fn fetches_models_from_openai_and_anthropic_endpoints() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for (expected_path, expected_header, body) in [
                ("/v1/models", "authorization: bearer sk-openai", r#"{"data":[{"id":"gpt-4o","context_length":128000},{"id":"llama3.2"}]}"#),
                ("/v1/models", "x-api-key: sk-anth", r#"{"data":[{"id":"claude-sonnet-4-5","max_input_tokens":200000,"max_tokens":64000}]}"#),
                ("/v1beta/models", "x-goog-api-key: sk-goog", r#"{"models":[{"name":"models/gemini-2.5-pro","inputTokenLimit":1048576,"outputTokenLimit":65536}]}"#),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&stream);
                let mut req_line = String::new();
                reader.read_line(&mut req_line).unwrap();
                assert_eq!(req_line.trim_end(), format!("GET {expected_path} HTTP/1.1"));
                let mut headers = Vec::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    headers.push(line.trim().to_ascii_lowercase());
                }
                assert!(headers.iter().any(|h| h == expected_header), "missing {expected_header} in {headers:?}");
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                ).unwrap();
            }
        });

        let openai_models = fetch_pi_models_http(
            &format!("http://{addr}/v1"),
            Some("openai-completions"),
            Some("sk-openai"),
        ).await.unwrap();
        assert_eq!(openai_models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["gpt-4o", "llama3.2"]);
        assert_eq!(openai_models[0].context_window, Some(128_000));

        let anthropic_models = fetch_pi_models_http(
            &format!("http://{addr}"),
            Some("anthropic-messages"),
            Some("sk-anth"),
        ).await.unwrap();
        assert_eq!(anthropic_models[0].id, "claude-sonnet-4-5");
        assert_eq!(anthropic_models[0].context_window, Some(200_000));
        assert_eq!(anthropic_models[0].max_tokens, Some(64_000));

        let google_models = fetch_pi_models_http(
            &format!("http://{addr}/v1beta"),
            Some("google-generative-ai"),
            Some("sk-goog"),
        ).await.unwrap();
        assert_eq!(google_models[0].id, "gemini-2.5-pro");
        assert_eq!(google_models[0].context_window, Some(1_048_576));
        assert_eq!(google_models[0].max_tokens, Some(65_536));
        server.join().unwrap();
    }

    #[test]
    fn google_openai_compat_sets_supports_store_false() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("models.json");
        std::fs::write(&path, r#"{"providers":{"google":{"api":"openai-completions","baseUrl":"https://generativelanguage.googleapis.com/v1beta/openai","apiKey":"$GEMINI_API_KEY"}}}"#).unwrap();

        update_pi_provider(root.path().to_owned(), PiUpdateProvider {
            id: "google".into(),
            api: Some("openai-completions".into()),
            base_url: Some("https://generativelanguage.googleapis.com/v1beta/openai".into()),
            models: vec!["gemini-2.5-pro".into()],
            model_details: None,
            auth: PiUpdateProviderAuth::Profile,
        }).unwrap();

        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved["providers"]["google"]["compat"]["supportsStore"], Value::Bool(false));
        assert_eq!(saved["providers"]["google"]["compat"]["supportsLongCacheRetention"], Value::Bool(false));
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
