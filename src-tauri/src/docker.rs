use std::{
    process::{Command, Stdio},
    time::Duration,
};
use tokio::io::{AsyncRead, AsyncReadExt};

fn arguments<'a>(action: &str, id: &'a str) -> Result<Vec<&'a str>, String> {
    let mut args = vec!["--context", "default"];
    // SSH joins arguments into a shell command. Never pass arbitrary text or options.
    let hex = |value: &str| value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit());
    let valid_name = |extra: &[u8]| {
        id.len() <= 255
            && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b) || extra.contains(&b))
    };
    match action {
        "list" => args.extend(["ps", "-a", "--no-trunc"]),
        "stats" => args.extend(["stats", "--no-stream", "--no-trunc"]),
        "images" => args.extend(["image", "ls", "--no-trunc"]),
        "networks" => args.extend(["network", "ls", "--no-trunc"]),
        "volumes" => args.extend(["volume", "ls"]),
        _ => {
            match action {
                "pull" if valid_name(b"/:@") => args.push("pull"),
                "removeImage" if id.strip_prefix("sha256:").is_some_and(hex) => {
                    args.extend(["image", "rm"])
                }
                "createNetwork" if valid_name(b"") => args.extend(["network", "create"]),
                "removeNetwork" if hex(id) => args.extend(["network", "rm"]),
                "createVolume" if valid_name(b"") => args.extend(["volume", "create"]),
                "removeVolume" if valid_name(b"") => args.extend(["volume", "rm"]),
                "logs" if hex(id) => args.extend(["logs", "--tail", "200"]),
                "start" if hex(id) => args.push("start"),
                "pause" if hex(id) => args.push("pause"),
                "unpause" if hex(id) => args.push("unpause"),
                "stop" if hex(id) => args.push("stop"),
                "restart" if hex(id) => args.push("restart"),
                "remove" if hex(id) => args.push("rm"),
                _ => return Err("Aksi, nama, atau ID Docker tidak valid".into()),
            }
            args.push(id);
            return Ok(args);
        }
    }
    args.extend(["--format", "json"]);
    Ok(args)
}

async fn read(stream: impl AsyncRead + Unpin) -> std::io::Result<String> {
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut data = Vec::new();
    stream.take(LIMIT + 1).read_to_end(&mut data).await?;
    if data.len() as u64 > LIMIT {
        return Err(std::io::Error::other("Output Docker melebihi 8 MiB"));
    }
    Ok(String::from_utf8_lossy(&data).into_owned())
}

#[tauri::command]
pub async fn docker_run(
    app: tauri::AppHandle,
    host: Option<String>,
    action: String,
    id: String,
) -> Result<String, String> {
    docker_run_with(Some(app), host, action, id).await
}

async fn docker_run_with(
    app: Option<tauri::AppHandle>,
    host: Option<String>,
    action: String,
    id: String,
) -> Result<String, String> {
    let args = arguments(&action, &id)?;
    let mut cmd = if let Some(host) = host {
        let app = app.ok_or("AppHandle diperlukan untuk koneksi SSH.")?;
        let mut ssh = tauri::async_runtime::spawn_blocking(move || {
            crate::ssh::profile_command(&app, &host, false, &["-o", "ClearAllForwardings=yes"])
        })
        .await
        .map_err(|e| format!("Docker / SSH: {e}"))??;
        ssh.arg("docker");
        ssh
    } else {
        Command::new("docker")
    };
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);
    let mut child = tokio::process::Command::from(cmd)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Docker / SSH: {e}"))?;
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (status, output, error) = tokio::time::timeout(
        Duration::from_secs(if action == "pull" { 600 } else { 60 }),
        async { tokio::try_join!(child.wait(), read(stdout), read(stderr)) },
    )
    .await
    .map_err(|_| "Docker timeout")?
    .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("Docker ({status}): {}", error.trim()));
    }
    if action == "logs" && !error.is_empty() {
        return Ok(format!("{output}\n[stderr]\n{error}"));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricted_actions() {
        let id = "a".repeat(64);
        assert!(arguments("start", &format!("{};ls", &id[..61])).is_err());
        assert!(arguments("exec", &id).is_err());
        assert!(arguments("remove", "--force").is_err());
        assert_eq!(
            arguments("remove", &id).unwrap(),
            ["--context", "default", "rm", &id]
        );
    }

    #[test]
    fn resource_arguments() {
        for name in ["--help", "app;id", "a b", "a$(id)", "a\nb", ""] {
            for action in ["createNetwork", "removeVolume", "pull"] {
                assert!(arguments(action, name).is_err());
            }
        }
        assert!(arguments("pull", "registry.example:5000/team/api:v2").is_ok());
        assert!(arguments("createNetwork", "app_net").is_ok());
        assert!(arguments("removeVolume", "data/app").is_err());
        assert!(arguments("removeImage", "sha256:ab").is_err());
    }

    #[tokio::test]
    #[ignore = "Requires a local Docker daemon"]
    async fn local_list() {
        for action in ["images", "networks", "stats", "volumes"] {
            let result = docker_run_with(None, None, action.into(), String::new())
                .await
                .unwrap();
            for line in result.lines() {
                let row: serde_json::Value = serde_json::from_str(line).unwrap();
                let (remove, key) = match action {
                    "images" => ("removeImage", "ID"),
                    "networks" => ("removeNetwork", "ID"),
                    "volumes" => ("removeVolume", "Name"),
                    _ => {
                        assert!(row["CPUPerc"].is_string());
                        continue;
                    }
                };
                assert!(arguments(remove, row[key].as_str().unwrap()).is_ok());
            }
        }
        let output = docker_run_with(None, None, "list".into(), String::new())
            .await
            .unwrap();
        for line in output.lines() {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            assert!(arguments("logs", row["ID"].as_str().unwrap()).is_ok());
        }
    }
}
