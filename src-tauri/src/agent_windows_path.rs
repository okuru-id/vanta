//! Refresh the agent child's PATH without changing Vanta's process environment.

use std::path::PathBuf;

fn merge_paths(
    inherited: impl IntoIterator<Item = PathBuf>,
    discovered: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let mut paths: Vec<_> = inherited.into_iter().collect();
    for path in discovered {
        // Never introduce a current-directory or relative PATH entry.
        if path.is_absolute()
            && !paths.iter().any(|old| {
                old.to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
            })
        {
            paths.push(path);
        }
    }
    paths
}

#[cfg(windows)]
pub(super) fn refresh(cmd: &mut std::process::Command) {
    use std::env;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    // An already-open desktop app does not inherit PATH changes made by an installer.
    let machine = registry_path(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
    );
    let user = registry_path(HKEY_CURRENT_USER, "Environment");
    let inherited = env::var_os("PATH");
    let npm_prefix = env::var_os("NPM_CONFIG_PREFIX")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("npm")));
    let uv_bin = env::var_os("UV_TOOL_BIN_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("USERPROFILE").map(|dir| PathBuf::from(dir).join(".local").join("bin"))
        });
    let registry = [machine, user];
    let discovered = registry
        .iter()
        .flatten()
        .flat_map(env::split_paths)
        .chain(npm_prefix)
        .chain(uv_bin);
    let paths = merge_paths(inherited.iter().flat_map(env::split_paths), discovered);
    if let Ok(path) = env::join_paths(paths) {
        cmd.env("PATH", path);
    }
}

#[cfg(windows)]
fn registry_path(
    hive: windows_sys::Win32::System::Registry::HKEY,
    key: &str,
) -> Option<std::ffi::OsString> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{RegGetValueW, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ},
    };

    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<_>>();
    let key = wide(key);
    let value = wide("Path");
    // Windows limits the PATH variable to 32,767 UTF-16 code units.
    let mut data = vec![0_u16; 32_768];
    let mut bytes = (data.len() * std::mem::size_of::<u16>()) as u32;
    let status = unsafe {
        RegGetValueW(
            hive,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = data.iter().position(|&c| c == 0).unwrap_or(data.len());
    Some(OsString::from_wide(&data[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_session_path_order_and_adds_only_new_absolute_locations() {
        let absolute = |tail: &str| {
            #[cfg(windows)]
            let root = PathBuf::from(r"C:\");
            #[cfg(not(windows))]
            let root = PathBuf::from("/");
            root.join(tail)
        };
        let original = absolute("Node");
        let new = absolute("Users/Test/AppData/Roaming/npm");
        assert_eq!(
            merge_paths(
                [original.clone()],
                [
                    absolute("NODE"),
                    PathBuf::from("relative"),
                    PathBuf::new(),
                    new.clone(),
                ]
            ),
            [original, new],
        );
    }

    #[cfg(windows)]
    #[test]
    fn agent_shell_can_run_a_cmd_wrapper_in_a_path_with_spaces() {
        let dir = std::env::temp_dir().join(format!("vanta cmd shim {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("vanta-agent-test.cmd"),
            "@echo off\r\necho VANTA_AGENT_SHIM_OK\r\n",
        )
        .unwrap();
        let mut cmd = super::super::shell("vanta-agent-test.cmd");
        let path = cmd
            .get_envs()
            .find_map(|(key, value)| (key == "PATH").then_some(value).flatten())
            .unwrap();
        let path = std::env::join_paths(
            std::iter::once(dir.clone()).chain(std::env::split_paths(path)),
        )
        .unwrap();
        let out = cmd.env("PATH", path).output();
        let _ = std::fs::remove_dir_all(dir);
        let out = out.unwrap();
        assert!(out.status.success(), "{:?}", out);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            "VANTA_AGENT_SHIM_OK",
        );
    }
}
