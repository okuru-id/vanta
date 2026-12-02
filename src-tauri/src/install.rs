//! Pemasangan program yang dibutuhkan tiap tipe koneksi. Di macOS dan Windows, hanya membuka
//! halaman unduhannya.
//!
//! Lewat pkexec, bukan daemon Vanta: daemon mengizinkan user aktif tanpa password,
//! sedangkan memasang paket harus selalu meminta password admin.

use crate::i18n::tr;
use crate::{helper, netbird, openvpn, platform, tailscale, wireguard};
use serde::Serialize;
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tauri::AppHandle;

/// (tipe koneksi, paket, script resmi). Tanpa script = dari repo distro.
const APPS: [(&str, &str, Option<&str>); 6] = [
    ("fortigate", "openfortivpn", None),
    ("ssh_exit", "sshuttle", None),
    ("wireguard", "wireguard-tools", None),
    ("openvpn", "openvpn", None),
    ("tailscale", "tailscale", Some("https://tailscale.com/install.sh")),
    ("netbird", "netbird", Some("https://pkgs.netbird.io/install.sh")),
];

/// Halaman unduhan untuk macOS dan Windows, sekaligus tipe yang didukung di sana.
#[cfg(not(windows))]
const DOWNLOADS: &[(&str, &str)] =
    &[("tailscale", "https://tailscale.com/download"), ("netbird", "https://docs.netbird.io/get-started/install")];
/// sing-box (FortiGate dan exit lewat SSH) ikut dalam installer Vanta.
#[cfg(windows)]
const DOWNLOADS: &[(&str, &str)] = &[
    ("fortigate", "https://github.com/okuru-id/vpn-manager/releases/latest"),
    ("ssh_exit", "https://github.com/okuru-id/vpn-manager/releases/latest"),
    ("wireguard", "https://www.wireguard.com/install/"),
    ("openvpn", "https://openvpn.net/community/"),
    ("tailscale", "https://tailscale.com/download"),
    ("netbird", "https://docs.netbird.io/get-started/install"),
];

/// Nama program untuk ditampilkan.
fn program_name(kind: &str, package: &'static str) -> &'static str {
    match kind {
        "fortigate" | "ssh_exit" if cfg!(windows) => "sing-box",
        "wireguard" if cfg!(windows) => "WireGuard",
        _ => package,
    }
}

/// Cek lokasi yang benar-benar dipakai saat Connect.
fn installed(kind: &str) -> bool {
    match kind {
        "tailscale" => tailscale::cli().is_some(),
        "netbird" => netbird::cli().is_ok(),
        _ => helper_program(kind).is_file(),
    }
}

#[cfg(not(windows))]
fn helper_program(kind: &str) -> &'static Path {
    Path::new(match kind {
        "fortigate" => helper::OPENFORTIVPN,
        "ssh_exit" => helper::SSHUTTLE,
        "wireguard" => wireguard::WG_QUICK,
        _ => openvpn::OPENVPN,
    })
}

#[cfg(windows)]
fn helper_program(kind: &str) -> std::path::PathBuf {
    match kind {
        "wireguard" => crate::daemon::wireguard_exe(),
        "openvpn" => crate::daemon::openvpn_exe(),
        _ => crate::daemon::sing_box(),
    }
}

#[derive(Serialize)]
pub struct RequiredApp {
    kind: &'static str,
    package: &'static str,
    installed: bool,
}

#[tauri::command]
pub fn required_apps() -> Vec<RequiredApp> {
    APPS.iter()
        .filter(|a| cfg!(target_os = "linux") || DOWNLOADS.iter().any(|d| d.0 == a.0))
        .map(|&(kind, package, _)| RequiredApp { kind, package: program_name(kind, package), installed: installed(kind) })
        .collect()
}

/// Perintah root. Isinya hanya dari APPS, tidak ada input user.
fn script(package: &str, url: Option<&str>) -> String {
    let apt = "apt-get -o DPkg::Lock::Timeout=120";
    let run = match url {
        // `update` boleh gagal: satu repo pihak ketiga yang rusak tidak perlu menggagalkan pemasangan.
        None => format!("{apt} update; exec {apt} install -y {package}"),
        // Diunduh sampai selesai dulu, jadi script yang terpotong tidak pernah dijalankan.
        Some(url) => format!(
            "command -v curl >/dev/null || {{ {apt} update; {apt} install -y curl; }}; \
             s=$(curl -fsSL --proto '=https' {url}) && exec sh -c \"$s\""
        ),
    };
    format!("export DEBIAN_FRONTEND=noninteractive; {run}")
}

fn install(app: &AppHandle, kind: &str) -> Result<(), String> {
    let &(kind, package, url) =
        APPS.iter().find(|a| a.0 == kind).ok_or_else(|| tr("Tipe koneksi tidak dikenal", "Unknown connection type"))?;
    if platform::find_program("apt-get", &[]).is_none() {
        return Err(trf!(
            "Pemasangan otomatis hanya untuk distro berbasis Debian/Ubuntu. Pasang paket {package} lewat package manager Anda.",
            "Automatic installation only works on Debian/Ubuntu-based distros. Install the {package} package with your package manager."
        ));
    }
    let mut cmd = Command::new("pkexec");
    cmd.args(["sh", "-c", &script(package, url)]);
    // Tanpa batas waktu: apt yang dihentikan di tengah jalan bisa merusak status paket.
    // Output apt penuh URL, jadi jangan dibuka di browser.
    tailscale::exec(app, kind, cmd, Duration::MAX, false).map_err(tailscale::explain_auth)?;
    if !installed(kind) {
        return Err(trf!("{package} belum terpasang; lihat menu Log", "{package} is still not installed; see the Log menu"));
    }
    Ok(())
}

/// Hasilnya false bila hanya halaman unduhannya yang dibuka.
#[tauri::command]
pub async fn install_app(app: AppHandle, kind: String) -> Result<bool, String> {
    if !cfg!(target_os = "linux") {
        let (_, url) = DOWNLOADS.iter().find(|d| d.0 == kind).ok_or_else(|| tr("Tipe koneksi tidak dikenal", "Unknown connection type"))?;
        platform::open_url(&app, url);
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || install(&app, &kind)).await.map_err(|e| e.to_string())??;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Semua script harus valid untuk sh, dan script resmi hanya lewat HTTPS.
    #[test]
    #[cfg(unix)]
    fn scripts_are_valid_shell() {
        for (kind, package, url) in APPS {
            let s = script(package, url);
            assert!(Command::new("sh").args(["-n", "-c", &s]).status().unwrap().success(), "{kind}: {s}");
            assert!(url.is_none_or(|u| u.starts_with("https://")), "{kind}");
        }
    }
}
