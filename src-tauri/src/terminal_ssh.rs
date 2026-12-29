//! Inspect only the foreground job of this PTY. Never forward raw argv (keys,
//! proxy commands and remote commands can all contain sensitive values).
use std::fs;

fn token(value: &str) -> Option<&str> {
    (!value.is_empty()
        && value.len() <= 320
        && !value.starts_with('-')
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-:@%[]+".contains(&b)))
    .then_some(value)
}

fn gcloud(args: &[&str]) -> Option<String> {
    let index = args
        .iter()
        .take(5)
        .position(|s| matches!(s.rsplit('/').next(), Some("gcloud" | "gcloud.py")))?;
    let args = &args[index + 1..];
    let end = args.iter().position(|s| *s == "--").unwrap_or(args.len());
    let args = &args[..end];
    let pos = args.windows(2).position(|w| w == ["compute", "ssh"])?;
    let mut parts = vec![];
    let mut vm = None;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i];
        i += 1;
        let (key, inline) = arg
            .split_once('=')
            .map_or((arg, None), |(k, v)| (k, Some(v)));
        if matches!(
            key,
            "--project"
                | "--zone"
                | "--configuration"
                | "--region"
                | "--account"
                | "--ssh-flag"
                | "--command"
                | "--ssh-key-file"
        ) {
            let value = if let Some(v) = inline {
                v
            } else {
                i += 1;
                *args.get(i - 1)?
            };
            if matches!(key, "--project" | "--zone" | "--configuration" | "--region") {
                parts.push(format!("{}={}", &key[2..], token(value)?));
            }
        } else if i > pos + 2 && !arg.starts_with('-') && vm.is_none() {
            vm = token(arg);
        }
    }
    parts.sort();
    parts.insert(0, format!("gcloud {}", vm?));
    Some(parts.join(" "))
}

fn openssh(args: &[&str]) -> Option<String> {
    let mut args = args.iter().copied().skip(1);
    let (mut user, mut port, mut alias) = (None, None, None);
    while let Some(arg) = args.next() {
        let dest = if arg == "--" {
            args.next()?
        } else if let Some(flags) = arg.strip_prefix('-') {
            for (i, flag) in flags.char_indices() {
                if "BbcDEeFIiJLlmOoPpQRSWw".contains(flag) {
                    let value = if i + 1 == flags.len() {
                        args.next()?
                    } else {
                        &flags[i + 1..]
                    };
                    let (key, v) = match flag {
                        'p' => ("port", value),
                        'l' => ("user", value),
                        'o' => value.split_once(['=', ' ']).unwrap_or(("", "")),
                        _ => ("", ""),
                    };
                    match key.to_ascii_lowercase().as_str() {
                        "port" => port = Some(token(v)?),
                        "user" => user = Some(token(v)?),
                        "hostkeyalias" | "hostname" => alias = token(v),
                        _ => {}
                    }
                    break;
                }
            }
            continue;
        } else {
            arg
        };
        let dest = token(dest.strip_prefix("ssh://").unwrap_or(dest))?;
        let mut target = format!("ssh {dest}");
        if let Some(u) = user {
            target.push_str(&format!(" user={u}"));
        }
        if let Some(p) = port {
            target.push_str(&format!(" port={p}"));
        }
        if let Some(a) = alias {
            target.push_str(&format!(" alias={a}"));
        }
        return Some(target);
    }
    None
}

/// Tujuan `ssh` di job depan PTY: (user, host, port, HostName/HostKeyAlias), atau None bila bukan ssh.
pub struct Endpoint {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub alias: Option<String>,
}

pub fn endpoint(shell: u32) -> Option<Endpoint> {
    parse_endpoint(&target(shell)?)
}

fn parse_endpoint(target: &str) -> Option<Endpoint> {
    let mut parts = target.split_whitespace();
    if parts.next()? != "ssh" {
        return None;
    }
    let dest = parts.next()?;
    let (mut user, host) = dest.rsplit_once('@').map_or((None, dest), |(u, h)| (Some(u.to_string()), h));
    let (mut port, mut alias) = (None, None);
    for part in parts {
        match part.split_once('=') {
            Some(("user", v)) => user = Some(v.to_string()),
            Some(("port", v)) => port = Some(v.parse().ok()?),
            Some(("alias", v)) => alias = Some(v.to_string()),
            _ => {}
        }
    }
    let host = host.trim_start_matches('[').trim_end_matches(']').to_string();
    (!host.is_empty()).then_some(Endpoint { user, host, port, alias })
}

// /proc/<pid>/stat fields after comm: state, ppid, pgrp, session, tty_nr, tpgid.
fn groups(pid: u32) -> Option<(u32, u32, u32)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace().skip(2);
    Some((
        fields.next()?.parse().ok()?,
        fields.next()?.parse().ok()?,
        fields.nth(1)?.parse().ok()?,
    ))
}

pub fn target(shell: u32) -> Option<String> {
    let (_, session, fg) = groups(shell)?;
    let mut jobs = vec![fg];
    let mut cloud: Option<String> = None;
    for _ in 0..32 {
        let Some(pid) = jobs.pop() else { break };
        let Some((group, sid, _)) = groups(pid) else {
            continue;
        };
        if group != fg || sid != session {
            continue;
        }
        let comm = fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
        let name = comm.trim();
        if name == "ssh" || name.starts_with("python") || matches!(name, "gcloud" | "bash" | "sh") {
            let bytes = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
            let args: Vec<_> = bytes
                .split(|b| *b == 0)
                .map(|s| std::str::from_utf8(s).unwrap_or(""))
                .collect();
            if name == "ssh" {
                let endpoint = openssh(&args).unwrap_or_else(|| format!("ssh session-{pid}"));
                return Some(match cloud {
                    Some(vm) => cloud_endpoint(&vm, &endpoint),
                    None => endpoint,
                });
            }
            if let Some(vm) = gcloud(&args) {
                cloud = Some(vm);
            }
        }
        if pid == shell && fg == shell {
            break;
        }
        if let Ok(children) = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")) {
            jobs.extend(
                children
                    .split_whitespace()
                    .filter_map(|v| v.parse::<u32>().ok())
                    .take(32),
            );
        }
    }
    cloud
}

// Defaults from the active gcloud configuration are absent from argv. Use
// OpenSSH's instance alias (or endpoint) to distinguish same-named VMs.
fn cloud_endpoint(vm: &str, endpoint: &str) -> String {
    let identity = endpoint
        .split_whitespace()
        .find(|s| s.starts_with("alias=compute."))
        .unwrap_or(endpoint);
    format!("{vm} {identity}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vm_identity() {
        let a = gcloud(&[
            "python3",
            "/sdk/gcloud.py",
            "--project=p",
            "compute",
            "ssh",
            "--zone",
            "asia",
            "vm",
            "--",
            "-L",
            "secret",
        ]);
        assert_eq!(a.as_deref(), Some("gcloud vm project=p zone=asia"));
        assert_eq!(
            a,
            gcloud(&[
                "gcloud",
                "compute",
                "ssh",
                "vm",
                "--zone=asia",
                "--project",
                "p"
            ])
        );
        assert_ne!(
            a,
            gcloud(&[
                "gcloud",
                "compute",
                "ssh",
                "vm",
                "--zone=asia",
                "--project",
                "q"
            ])
        );
        assert_eq!(
            gcloud(&["python", "script.py", "compute", "ssh", "vm"]),
            None
        );
    }
    #[test]
    fn implicit_cloud_defaults() {
        let key = |ssh| cloud_endpoint("gcloud vm", ssh);
        assert_ne!(
            key("ssh user@host alias=compute.1"),
            key("ssh user@host alias=compute.2")
        );
        assert_eq!(
            key("ssh user@old alias=compute.1"),
            key("ssh user@new alias=compute.1")
        );
        assert_ne!(key("ssh user@a"), key("ssh user@b"));
    }
    #[test]
    fn ssh_options() {
        assert_eq!(
            openssh(&[
                "ssh",
                "-i",
                "secret",
                "-oProxyCommand=private",
                "-vp2222",
                "user@vm",
                "secret"
            ])
            .as_deref(),
            Some("ssh user@vm port=2222")
        );
        assert_eq!(
            openssh(&["ssh", "-J", "jump", "-l", "alice", "--", "host"]).as_deref(),
            Some("ssh host user=alice")
        );
        assert_eq!(openssh(&["ssh", "../bad"]), None);
    }
    #[test]
    fn endpoint_fields() {
        let e = parse_endpoint("ssh root@vm port=2222").unwrap();
        assert_eq!((e.user.as_deref(), e.host.as_str(), e.port), (Some("root"), "vm", Some(2222)));
        let e = parse_endpoint("ssh host user=alice alias=10.0.0.1").unwrap();
        assert_eq!((e.user.as_deref(), e.alias.as_deref()), (Some("alice"), Some("10.0.0.1")));
        assert!(parse_endpoint("gcloud vm ssh u@vm").is_none());
    }
}
