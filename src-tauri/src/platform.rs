//! Hal-hal yang berbeda per OS, dikumpulkan di satu tempat.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// Build debug (`npm run dev`) adalah app terpisah dari yang terinstall: direktori config,
/// socket daemon, layanan keyring, dan direktori sementara root memakai akhiran `-dev`
/// supaya kedua instance tidak berbagi state maupun saling menimpa data.
pub fn is_dev() -> bool {
    cfg!(debug_assertions)
}

pub fn dev_suffix() -> &'static str {
    if is_dev() { "-dev" } else { "" }
}

pub fn app_name() -> &'static str {
    if is_dev() { "Vanta Dev" } else { "Vanta" }
}

/// Cari program di PATH, lalu di lokasi instalasi umum per OS.
pub fn find_program(name: &str, fallbacks: &[&str]) -> Option<String> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|d| d.join(&exe))
        .chain(fallbacks.iter().map(|f| Path::new(f).to_path_buf()))
        .find(|p| p.is_file())
        .map(|p| p.display().to_string())
}

/// Jalankan program CLI. Windows: tanpa jendela konsol yang muncul sekilas.
pub fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Program yang dijalankan helper admin. Environment milik user tidak dipakai: user tanpa hak
/// admin bisa mengubahnya, mis. `SystemRoot` yang dipakai openvpn untuk mencari netsh.exe.
pub fn trusted_command(exe: &Path) -> Command {
    let mut cmd = command(&exe.display().to_string());
    cmd.env_clear();
    #[cfg(windows)]
    {
        let root = crate::win::windows_dir();
        cmd.env("SystemRoot", &root)
            .env("windir", &root)
            .env("PATH", root.join("System32"))
            .env("TEMP", root.join("Temp"))
            .env("TMP", root.join("Temp"));
    }
    cmd
}

/// Minta proses berhenti baik-baik (SIGTERM, atau Ctrl+C di Windows).
pub fn interrupt(child: &Child) {
    #[cfg(unix)]
    unsafe {
        libc::kill(child.id() as i32, libc::SIGTERM);
    }
    #[cfg(windows)]
    crate::win::ctrl_c(child.id());
}

/// Path binary ini untuk dijalankan lagi.
///
/// App yang diinstall ulang saat masih berjalan memegang file lama yang sudah dihapus:
/// current_exe() berakhir " (deleted)" dan spawn-nya ENOENT. Pakai path tanpa akhiran
/// itu — file di path yang sama adalah versi barunya.
pub fn self_exe() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(s) => PathBuf::from(s),
        None => exe,
    })
}

/// Buka URL di browser default.
pub fn open_url(app: &AppHandle, url: &str) {
    let _ = app.opener().open_url(url, None::<&str>);
}

/// Tulis file yang hanya bisa dibaca pemiliknya.
pub fn write_private(path: &Path, content: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
        f.write_all(content.as_bytes())
    }
    #[cfg(not(unix))]
    std::fs::write(path, content)
}
