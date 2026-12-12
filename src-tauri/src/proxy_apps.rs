//! Launch a browser profile or an interactive CLI with its own proxy settings.

use crate::{
    i18n::tr,
    platform,
    proxy_finder::{check_proxy, ProxyCheck, ProxyEndpoint, ProxyProtocol},
    ssh::Terminals,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use tauri::{ipc::Channel, AppHandle, Manager, State};

pub(crate) const BROWSER_IP_URL: &str = "https://ifconfig.io/";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Browser {
    Chrome,
    Chromium,
    Edge,
}

impl Browser {
    fn id(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Chromium => "chromium",
            Self::Edge => "edge",
        }
    }

    #[cfg(target_os = "linux")]
    fn executable(self) -> Option<String> {
        match self {
            Self::Chrome => {
                platform::find_program("google-chrome", &["/opt/google/chrome/google-chrome"])
            }
            Self::Chromium => platform::find_program(
                "chromium",
                &["/snap/bin/chromium", "/usr/bin/chromium-browser"],
            ),
            Self::Edge => {
                platform::find_program("microsoft-edge", &["/opt/microsoft/msedge/msedge"])
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn executable(self) -> Option<String> {
        let name = match self {
            Self::Chrome => "Google Chrome",
            Self::Chromium => "Chromium",
            Self::Edge => "Microsoft Edge",
        };
        let relative = format!("Applications/{name}.app/Contents/MacOS/{name}");
        [Some(PathBuf::from("/")), dirs::home_dir()]
            .into_iter()
            .flatten()
            .map(|root| root.join(&relative))
            .find(|path| path.is_file())
            .map(|path| path.to_string_lossy().into_owned())
    }

    #[cfg(windows)]
    fn executable(self) -> Option<String> {
        let (program, relative) = match self {
            Self::Chrome => ("chrome", "Google/Chrome/Application/chrome.exe"),
            Self::Chromium => ("chromium", "Chromium/Application/chrome.exe"),
            Self::Edge => ("msedge", "Microsoft/Edge/Application/msedge.exe"),
        };
        let roots = [
            std::env::var_os("ProgramFiles"),
            std::env::var_os("ProgramFiles(x86)"),
        ];
        let installed = roots
            .into_iter()
            .flatten()
            .map(PathBuf::from)
            .chain(dirs::data_local_dir())
            .map(|root| root.join(relative))
            .find(|path| path.is_file());
        installed
            .map(|path| path.to_string_lossy().into_owned())
            .or_else(|| platform::find_program(program, &[]))
    }
}

#[tauri::command]
pub(crate) fn proxy_browsers() -> Vec<Browser> {
    [Browser::Chrome, Browser::Chromium, Browser::Edge]
        .into_iter()
        .filter(|browser| browser.executable().is_some())
        .collect()
}

fn proxy_check_error(error: &str) -> String {
    match error {
        "proxy_check_busy" => tr(
            "Pengujian proxy sedang penuh. Coba lagi.",
            "Proxy checks are busy. Try again.",
        ),
        "proxy_invalid_address" => tr("Alamat proxy tidak valid.", "The proxy address is invalid."),
        "timeout" => tr(
            "Waktu tunggu pengujian proxy habis.",
            "The proxy check timed out.",
        ),
        "unexpected_response" => tr(
            "Layanan cek IP mengembalikan respons tidak valid.",
            "The IP check returned an invalid response.",
        ),
        _ => tr("Proxy gagal terhubung.", "The proxy could not connect."),
    }
    .to_owned()
}

pub(crate) async fn check_app_proxy(
    endpoint: &ProxyEndpoint,
    progress: Channel<ProxyCheck>,
) -> Result<bool, String> {
    let check = check_proxy(endpoint)
        .await
        .map_err(|error| proxy_check_error(&error))?;
    let result = check
        .alive
        .then_some(check.supports_https == Some(true))
        .ok_or_else(|| proxy_check_error(check.reason.unwrap_or("unreachable")));
    let _ = progress.send(check);
    result
}

fn browser_profile(root: &Path, browser: Browser, proxy: &str) -> PathBuf {
    let key = format!("{:x}", Sha256::digest(proxy.as_bytes()));
    root.join("proxy-browser").join(browser.id()).join(key)
}

fn browser_command(
    program: &str,
    profile: &Path,
    proxy: &str,
    host: &str,
    supports_https: bool,
) -> Command {
    let mut user_data = OsString::from("--user-data-dir=");
    user_data.push(profile);
    let mut command = platform::command(program);
    command
        .arg(user_data)
        .arg(format!("--proxy-server={proxy}"))
        .arg(format!(
            "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE {host}, EXCLUDE localhost"
        ))
        .args([
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-mode",
            "--disable-quic",
            "--force-webrtc-ip-handling-policy=disable_non_proxied_udp",
            "--new-window",
        ])
        // Chromium can upgrade an HTTP startup URL and block it when CONNECT fails.
        .arg(if supports_https { BROWSER_IP_URL } else { "about:blank" })
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[tauri::command]
pub(crate) async fn proxy_open_browser(
    app: AppHandle,
    browser: Browser,
    endpoint: ProxyEndpoint,
    require_https: Option<bool>,
    progress: Channel<ProxyCheck>,
) -> Result<bool, String> {
    let program = browser
        .executable()
        .ok_or_else(|| tr("Browser tidak ditemukan.", "Browser not found.").to_owned())?;
    let supports_https = check_app_proxy(&endpoint, progress).await?;
    if require_https == Some(true) && !supports_https {
        return Err(tr(
            "Browser lewat Exit memerlukan koneksi HTTPS. Uji ulang proxy atau pilih proxy lain.",
            "Opening a browser through Exit requires HTTPS. Test the proxy again or choose another one.",
        ).into());
    }
    let proxy = endpoint.url()?.replacen("socks5h://", "socks5://", 1);
    let host = endpoint.validate()?.ip().to_string();
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|error| error.to_string())?;
    // Confined Chromium can read its own Snap data directory.
    #[cfg(target_os = "linux")]
    let root = if program == "/snap/bin/chromium" {
        dirs::home_dir()
            .ok_or_else(|| {
                tr(
                    "Direktori home tidak ditemukan.",
                    "Home directory not found.",
                )
                .to_owned()
            })?
            .join("snap/chromium/common")
            .join(format!(
                "{}{}",
                app.config().identifier,
                platform::dev_suffix()
            ))
    } else {
        root
    };
    let profile = browser_profile(&root, browser, &proxy);
    std::fs::create_dir_all(&profile).map_err(|error| error.to_string())?;
    let mut child = browser_command(&program, &profile, &proxy, &host, supports_https)
        .spawn()
        .map_err(|error| error.to_string())?;
    tokio::time::sleep(Duration::from_millis(400)).await;
    match child.try_wait().map_err(|error| error.to_string())? {
        Some(status) if !status.success() => Err(tr(
            "Browser gagal dibuka dengan profil proxy.",
            "The browser could not open with the proxy profile.",
        )
        .into()),
        Some(_) => Ok(supports_https),
        None => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(supports_https)
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AgentCli {
    Claude,
    Codex,
}

impl AgentCli {
    fn command(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

fn agent_proxy_env(proxy: &str) -> [(&str, &str); 6] {
    [
        ("HTTP_PROXY", proxy),
        ("HTTPS_PROXY", proxy),
        ("ALL_PROXY", proxy),
        ("WS_PROXY", proxy),
        ("WSS_PROXY", proxy),
        ("NO_PROXY", "localhost,127.0.0.1,::1"),
    ]
}

#[cfg(unix)]
fn agent_command(agent: AgentCli, proxy: &str) -> Command {
    let shell = std::env::var_os("SHELL")
        .filter(|shell| !shell.is_empty())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut command = Command::new(shell);
    let mut script = String::from("exec env");
    // Set the proxy after shell startup, which can export different proxy settings.
    // The URL has already been rebuilt from a validated scheme and IP socket address.
    for (key, value) in agent_proxy_env(proxy) {
        script.push_str(&format!(
            " '{key}={value}' '{}={value}'",
            key.to_ascii_lowercase()
        ));
    }
    script.push(' ');
    script.push_str(agent.command());
    command
        .args(["-ilc", &script])
        .env("CONDA_AUTO_ACTIVATE", "false")
        .env("CONDA_AUTO_ACTIVATE_BASE", "false");
    command
}

#[cfg(windows)]
fn agent_command(agent: AgentCli, proxy: &str) -> Command {
    // cmd also finds the npm .cmd shims on Windows.
    let program = crate::win::windows_dir().join("System32/cmd.exe");
    let mut command = Command::new(program);
    crate::acp::agent_windows_path::refresh(&mut command);
    command
        .args(["/D", "/C", agent.command()])
        .env("NoDefaultCurrentDirectoryInExePath", "1")
        .envs(agent_proxy_env(proxy));
    command
}

#[tauri::command]
pub(crate) async fn proxy_open_agent(
    terminals: State<'_, Terminals>,
    agent: AgentCli,
    endpoint: ProxyEndpoint,
    cwd: PathBuf,
    cols: u16,
    rows: u16,
    progress: Channel<ProxyCheck>,
) -> Result<u32, String> {
    if endpoint.protocol == ProxyProtocol::Socks5 {
        return Err(tr(
            "Pilih proxy HTTP atau HTTPS untuk agent CLI.",
            "Choose an HTTP or HTTPS proxy for an agent CLI.",
        )
        .into());
    }
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err(tr(
            "Folder kerja tidak ditemukan.",
            "Working directory not found.",
        )
        .into());
    }
    if !check_app_proxy(&endpoint, progress).await? {
        return Err(tr(
            "Agent CLI memerlukan proxy berstatus Lolos HTTPS.",
            "An agent CLI requires a proxy marked HTTPS passed.",
        )
        .into());
    }
    let mut command = agent_command(agent, &endpoint.url()?);
    command.current_dir(cwd);
    terminals.open(command, cols, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_profiles_keep_each_proxy_and_browser_separate() {
        let root = Path::new("app-data");
        let first = "http://1.1.1.1:8080";
        let second = "http://1.1.1.1:8081";
        let profile = browser_profile(root, Browser::Chrome, first);
        assert_ne!(profile, browser_profile(root, Browser::Chrome, second));
        assert_ne!(profile, browser_profile(root, Browser::Chromium, first));
        let command = browser_command("chrome", &profile, first, "1.1.1.1", true);
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy())
            .collect();
        assert!(args.contains(
            &format!("--user-data-dir={}", profile.display())
                .as_str()
                .into()
        ));
        assert!(args.contains(&"--proxy-server=http://1.1.1.1:8080".into()));
    }

    #[test]
    fn browser_opens_ip_check_only_when_https_passed() {
        let profile = Path::new("browser-profile");
        let proxy = "http://1.1.1.1:8080";
        for (supports_https, url) in [(true, BROWSER_IP_URL), (false, "about:blank")] {
            let command = browser_command("chrome", profile, proxy, "1.1.1.1", supports_https);
            assert_eq!(command.get_args().last(), Some(std::ffi::OsStr::new(url)));
        }
    }

    #[cfg(unix)]
    #[test]
    fn cli_proxy_overrides_shell_settings_including_lowercase_and_ipv6() {
        let command = agent_command(AgentCli::Codex, "https://[2606:4700::1]:443");
        let script = command.get_args().nth(1).unwrap().to_str().unwrap();
        for key in ["HTTPS_PROXY", "https_proxy", "WSS_PROXY", "wss_proxy"] {
            assert!(script.contains(&format!("'{key}=https://[2606:4700::1]:443'")));
        }
        assert!(script.contains("'no_proxy=localhost,127.0.0.1,::1'"));
        assert!(script.ends_with(" codex"));
    }
}
