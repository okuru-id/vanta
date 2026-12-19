//! Pembaruan aplikasi dari GitHub Releases.
//!
//! Plugin updater mengecek `latest.json`, mengunduh paket, lalu memeriksa tanda tangannya. Nomor
//! versi ikut ditandatangani, jadi paket lama tidak bisa ditawarkan sebagai versi baru.

use crate::i18n::tr;
use crate::{acp, profile, session, ssh};
use semver::Version;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use url::Url;

const STABLE_ENDPOINT: &str = "https://github.com/okuru-id/vanta/releases/latest/download/latest.json";
const NIGHTLY_ENDPOINT: &str = "https://github.com/okuru-id/vanta/releases/download/nightly/latest.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpdateChannel {
    Stable,
    Nightly,
}

impl UpdateChannel {
    fn from_opt(value: Option<&str>) -> Self {
        match value.map(str::trim) {
            Some("nightly") => Self::Nightly,
            _ => Self::Stable,
        }
    }

    fn endpoint(self) -> &'static str {
        match self {
            Self::Stable => STABLE_ENDPOINT,
            Self::Nightly => NIGHTLY_ENDPOINT,
        }
    }
}

fn should_install(channel: UpdateChannel, current: &Version, remote: &Version) -> bool {
    match channel {
        UpdateChannel::Nightly => remote > current,
        UpdateChannel::Stable => {
            if !current.pre.is_empty() && remote.pre.is_empty() {
                // Izinkan kembali dari build nightly ke rilis stabil saat pengguna memilih saluran Stabil.
                remote != current
            } else {
                remote > current
            }
        }
    }
}

async fn find(app: &AppHandle, channel: UpdateChannel) -> Result<Option<Update>, String> {
    let endpoint = Url::parse(channel.endpoint()).map_err(|e| e.to_string())?;
    app.updater_builder()
        .endpoints(vec![endpoint])
        .map_err(|e| e.to_string())?
        .version_comparator(move |current, remote| should_install(channel, &current, &remote.version))
        // Tanpa batas ini, koneksi yang macet membuat tombolnya menunggu selamanya.
        .configure_client(|c| c.connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(30)))
        .build()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())
}

/// Versi baru yang tersedia, atau None.
#[tauri::command]
pub async fn check_update(app: AppHandle, channel: Option<String>) -> Result<Option<String>, String> {
    // Build dev tidak menawarkan update: paket rilis akan menimpa binary dev.
    if crate::platform::is_dev() {
        return Ok(None);
    }
    Ok(find(&app, UpdateChannel::from_opt(channel.as_deref())).await?.map(|u| u.version))
}

/// Unduh, pasang, lalu buka ulang aplikasi. `progress` berisi persen unduhan. Hanya kembali bila
/// gagal, atau bila sudah tidak ada versi baru.
#[tauri::command]
pub async fn install_update(app: AppHandle, channel: Option<String>, progress: Channel<u64>) -> Result<(), String> {
    if crate::platform::is_dev() {
        return Err(tr("Build dev tidak memperbarui diri. Jalankan ulang npm run dev.", "Dev builds don't self-update. Re-run npm run dev.").into());
    }
    let Some(update) = find(&app, UpdateChannel::from_opt(channel.as_deref())).await? else { return Ok(()) };
    let (mut received, mut percent) = (0, 0);
    let on_chunk = |len: usize, total: Option<u64>| {
        received += len as u64;
        let now = total.filter(|t| *t > 0).map_or(0, |t| received * 100 / t);
        if now != percent {
            percent = now;
            let _ = progress.send(now);
        }
    };
    let package = update.download(on_chunk, || {}).await.map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || apply(&app, &update, package)).await.map_err(|e| e.to_string())?
}

fn apply(app: &AppHandle, update: &Update, package: Vec<u8>) -> Result<(), String> {
    // VPN yang masih aktif mengunci programnya di Windows, dan akan disambung ulang di tengah
    // pemasangan.
    session::disconnect_all(app);
    let begin = Instant::now();
    while !session::all_stopped(app) {
        if begin.elapsed() > Duration::from_secs(20) {
            return Err(tr("Koneksi VPN belum terputus. Coba lagi", "VPN connections are still active. Try again").into());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // Di Windows, install() langsung mengakhiri proses ini tanpa RunEvent::Exit.
    #[cfg(windows)]
    close_children(app);

    let _ = std::fs::create_dir_all(profile::config_dir());
    let _ = std::fs::write(marker(), "");
    #[cfg(target_os = "linux")]
    let result = {
        let _ = update; // Paketnya sudah diperiksa download().
        install_deb(app, package)
    };
    #[cfg(not(target_os = "linux"))]
    let result = update.install(package).map_err(|e| e.to_string());
    if let Err(e) = result {
        let _ = std::fs::remove_file(marker());
        return Err(e);
    }
    close_children(app);
    app.restart()
}

fn close_children(app: &AppHandle) {
    app.state::<ssh::Terminals>().close_all();
    acp::stop_all(app);
}

/// Ada bila aplikasi baru saja diperbarui.
fn marker() -> PathBuf {
    profile::config_dir().join("updated")
}

/// Sekali setelah pembaruan. Argumen `--hidden` dari autostart ikut saat aplikasi dibuka ulang,
/// padahal jendelanya harus tampil lagi.
pub fn just_updated() -> bool {
    std::fs::remove_file(marker()).is_ok()
}

/// Paketnya dibaca dari stdin ke folder milik root, jadi program lain milik user tidak bisa
/// menukarnya setelah tanda tangannya diperiksa. `$1` = ukurannya: stdin yang terputus tidak
/// boleh memasang paket yang terpotong.
#[cfg(target_os = "linux")]
const INSTALL: &str = r#"set -e
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
chmod 755 "$d"
cat > "$d/vanta.deb"
[ "$(wc -c < "$d/vanta.deb")" -eq "$1" ]
export DEBIAN_FRONTEND=noninteractive
apt-get -o DPkg::Lock::Timeout=120 install -y --allow-downgrades "$d/vanta.deb""#;

/// Bukan `Update::install`: itu memakai `dpkg -i` (dependency baru tidak ikut terpasang), dan
/// meminta password lagi lewat zenity dan sudo setelah dialog pertama dibatalkan.
#[cfg(target_os = "linux")]
fn install_deb(app: &AppHandle, package: Vec<u8>) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("pkexec")
        .args(["sh", "-c", INSTALL, "vanta-update", &package.len().to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| trf!("Gagal menjalankan pkexec: {e}", "Failed to run pkexec: {e}"))?;
    let mut stdin = child.stdin.take().unwrap();
    // Gagal menulis = dialog dibatalkan; penyebabnya ada di status dan stderr.
    std::thread::spawn(move || stdin.write_all(&package));
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    for line in stdout.lines().chain(stderr.lines()).filter(|l| !l.trim().is_empty()) {
        session::log(app, "", "update", line);
    }
    if out.status.success() {
        return Ok(());
    }
    let last = stderr.lines().rfind(|l| !l.trim().is_empty()).unwrap_or_default();
    Err(match crate::tailscale::explain_auth(stderr.to_string()) {
        e if e != stderr => e,
        _ => trf!("Pemasangan gagal; lihat menu Log. {last}", "Installation failed; see the Log menu. {last}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_stable_and_nightly_channels() {
        let v030 = Version::parse("0.3.0").unwrap();
        let v031 = Version::parse("0.3.1").unwrap();
        let n1 = Version::parse("0.3.1-nightly.20261219.1").unwrap();
        let n2 = Version::parse("0.3.1-nightly.20261220.2").unwrap();

        assert!(should_install(UpdateChannel::Nightly, &v030, &n1));
        assert!(should_install(UpdateChannel::Nightly, &n1, &n2));
        assert!(!should_install(UpdateChannel::Nightly, &n2, &n2));
        assert!(should_install(UpdateChannel::Stable, &n1, &v030));
        assert!(should_install(UpdateChannel::Stable, &n1, &v031));
        assert!(should_install(UpdateChannel::Stable, &v030, &v031));
        assert!(!should_install(UpdateChannel::Stable, &v031, &v030));
        assert!(!should_install(UpdateChannel::Stable, &v030, &v030));
    }
}
