use super::*;
use serde::Deserialize;
use std::io::IsTerminal;

#[path = "agent_quota.rs"]
mod quota;
#[path = "agent_tui.rs"]
mod tui;

const HELP: &str = "vanta agent [profile]          New project thread (interactive TUI)
vanta agent resume [thread-id]
vanta agent threads
vanta agent list
vanta agent quota [profile]    Show remaining quota and reset times
vanta agent chat <profile> [message]\n\nOmit message for interactive chat. Use /exit to quit.\nFor a locked database, pass --password-stdin immediately after agent and pipe the master password as the first line.";

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Profile {
    id: String,
    name: String,
    command: String,
    cwd: String,
    env_keys: Vec<String>,
    account: String,
    default_model: String,
    default_options: HashMap<String, String>,
    open_code_providers: Vec<crate::agent_providers::Provider>,
    jcode_providers: Vec<crate::agent_providers::Provider>,
    jcode_default_provider: String,
}

impl Profile {
    fn jcode_launch(&self, env: &mut HashMap<String, String>) -> Result<(String, Option<crate::jcode::Runtime>), String> {
        crate::jcode::Providers {
            providers: self.jcode_providers.clone(),
            default_provider: self.jcode_default_provider.clone(),
            default_model: self.default_model.clone(),
        }.prepare(&self.command, env)
    }
}

#[derive(Clone)]
struct Terminal;

#[cfg(unix)]
fn terminal_shell(command: &str, env: &HashMap<String, String>) -> Command {
    // The CLI inherits the user's PATH. An interactive login shell has no tty on ACP pipes.
    agent_shell_with(command, env, |launch| {
        unix_shell("-c", &format!("exec env {launch}"))
    })
}

impl Notify for Terminal {
    #[cfg(unix)]
    fn launch(command: &str, env: &HashMap<String, String>) -> Command {
        terminal_shell(command, env)
    }
    fn notify(&self, payload: Value) {
        let update = &payload["params"]["update"];
        if update["sessionUpdate"] == "agent_message_chunk" {
            if let Some(text) = update["content"]["text"].as_str() {
                print!("{text}");
                let _ = io::stdout().flush();
            }
        } else if let Some(line) = payload["line"].as_str() {
            eprintln!("{line}");
        }
    }

    fn permission(&self, agent: &Agent, id: &Value, params: &Value) {
        let mut outcome = json!({"outcome":"cancelled"});
        if io::stdin().is_terminal() {
            eprintln!("Permission: {}", params["toolCall"]);
            if let Some(options) = params["options"].as_array() {
                for (i, option) in options.iter().enumerate() {
                    eprintln!("{}  {}", i + 1, option["name"]);
                }
                eprint!("Choose a number (Enter cancels): ");
                let mut line = String::new();
                let _ = io::stdin().read_line(&mut line);
                if let Some(option) = line
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| i.checked_sub(1))
                    .and_then(|i| options.get(i))
                {
                    outcome = json!({"outcome":"selected", "optionId":option["optionId"]});
                }
            }
        }
        let _ = agent.send(json!({"jsonrpc":"2.0","id":id,"result":{"outcome":outcome}}));
    }
}

pub(super) fn execute(args: &[String]) -> Result<(), String> {
    let password_stdin = args.first().is_some_and(|arg| arg == "--password-stdin");
    let args = &args[usize::from(password_stdin)..];
    match args {
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{HELP}");
            return Ok(());
        }
        [] | [_] => {}
        [verb, _] if verb == "resume" || verb == "quota" => {}
        [verb, _, ..] if verb == "chat" => {}
        _ => return Err(HELP.into()),
    }
    if password_stdin {
        if io::stdin().is_terminal() {
            return Err("Pipe the password from a password manager.".into());
        }
        let mut password = zeroize::Zeroizing::new(String::new());
        io::stdin()
            .read_line(&mut password)
            .map_err(|e| e.to_string())?;
        crate::db::unlock_with(password.trim_end_matches(['\r', '\n']))?;
    }
    #[cfg(target_os = "linux")]
    if !password_stdin && io::stdin().is_terminal() && !crate::db::master_status()?.unlocked {
        let password = Command::new("systemd-ask-password")
            .arg("Vanta master password:")
            .stdin(Stdio::inherit())
            .stderr(Stdio::inherit())
            .output()
            .map_err(|e| format!("{e}. Use --password-stdin."))?;
        let bytes = zeroize::Zeroizing::new(password.stdout);
        if !password.status.success() {
            return Err("Unlock cancelled.".into());
        }
        let value = std::str::from_utf8(&bytes).map_err(|_| "Invalid password encoding")?;
        crate::db::unlock_with(value.trim_end_matches(['\r', '\n']))?;
    }
    crate::db::require_unlocked().map_err(|e| format!("{e}. Use --password-stdin."))?;
    let profiles: Vec<Profile> = match crate::db::kv_get("vanta-agent-profiles".into())? {
        Some(raw) => serde_json::from_str(&raw).map_err(|e| format!("Agent profiles: {e}"))?,
        None => {
            let presets: Vec<(String, String)> =
                serde_json::from_str(include_str!("../../ui/src/lib/agentPresets.json"))
                    .map_err(|e| e.to_string())?;
            presets
                .into_iter()
                .map(|(name, command)| Profile {
                    id: name.clone(),
                    name,
                    command,
                    ..Default::default()
                })
                .collect()
        }
    };
    let verb = args.first().map(String::as_str).unwrap_or("");
    if verb == "list" {
        for profile in profiles {
            println!("{}\t{}", profile.id, profile.name)
        }
        return Ok(());
    }
    if verb == "quota" {
        let selected = if let Some(key) = args.get(1) {
            std::slice::from_ref(find_profile(&profiles, key)?)
        } else {
            profiles.as_slice()
        };
        for profile in selected {
            let mut source = quota::Source::new(profile, &HashMap::new());
            if let quota::Source::Codex(home) = &mut source {
                if !profile.account.trim().is_empty() {
                    *home = Some(account_path(profile, "codex")?);
                } else if profile.env_keys.iter().any(|key| key == "CODEX_HOME") {
                    *home = environment(profile)?.remove("CODEX_HOME");
                }
            }
            let mut reading = quota::Reading::default();
            reading.refresh(source.read());
            println!("{} · {}", profile.name, reading.lines.join("\n  "));
        }
        return Ok(());
    }
    if verb == "threads" {
        for t in tui::threads(&std::env::current_dir().map_err(|e| e.to_string())?)? {
            println!("{}", tui::thread_label(&t))
        }
        return Ok(());
    }
    if args.len() <= 2 && io::stdin().is_terminal() && io::stdout().is_terminal() {
        return tui::run(profiles, args);
    }
    if verb != "chat" || args.len() < 2 {
        return Err(format!("Interactive terminal required.\n{HELP}"));
    }
    let profile = find_profile(&profiles, &args[1])?;
    let mut env = environment(profile)?;
    let (command, jcode_runtime) = profile.jcode_launch(&mut env)?;
    let dir = if profile.cwd.trim().is_empty() {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .into_owned()
    } else {
        workdir(&profile.cwd)?
    };
    let agent = Agent::spawn(Terminal, &command, &dir, &env, jcode_runtime)?;
    // Ctrl+C can wake the prompt loop as soon as the child closes stdout.
    // Serialize both exit paths until the child is reaped and exit 130 is issued.
    let shutdown = Arc::new(Mutex::new(()));
    let signal_shutdown = shutdown.clone();
    let cleanup = agent.clone();
    std::thread::spawn(move || {
        if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
            .enable_io()
            .build()
        {
            if runtime.block_on(tokio::signal::ctrl_c()).is_ok() {
                let _guard = signal_shutdown.lock().unwrap();
                cleanup.stop();
                std::process::exit(130);
            }
        }
    });
    let result = (|| {
        let session = connect(&agent, &dir, profile)?["sessionId"].clone();
        let prompt = |message: &str| -> Result<(), String> {
            agent.request(
                "session/prompt",
                json!({"sessionId":session,"prompt":[{"type":"text","text":message}]}),
                PROMPT_TIMEOUT,
            )?;
            println!();
            Ok(())
        };
        if args.len() > 2 {
            return prompt(&args[2..].join(" "));
        }
        loop {
            if io::stdin().is_terminal() {
                eprint!("> ");
            }
            let mut line = String::new();
            if io::stdin()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?
                == 0
                || line.trim() == "/exit"
            {
                break;
            }
            if !line.trim().is_empty() {
                prompt(line.trim_end())?;
            }
        }
        Ok(())
    })();
    let _guard = shutdown.lock().unwrap();
    agent.stop();
    result
}

pub(crate) fn run(args: &[String]) -> i32 {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    match execute(args) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

fn find_profile<'a>(profiles: &'a [Profile], key: &str) -> Result<&'a Profile, String> {
    profiles
        .iter()
        .find(|p| p.id == key)
        .or_else(|| profiles.iter().find(|p| p.name.eq_ignore_ascii_case(key)))
        .ok_or_else(|| "Unknown Agent profile. Run vanta agent list.".into())
}

fn account_path(profile: &Profile, kind: &str) -> Result<String, String> {
    let account = profile.account.trim().to_lowercase();
    let slug = regex::Regex::new("[^a-z0-9]+")
        .unwrap()
        .replace_all(&account, "-");
    let slug = slug.trim_matches('-');
    let identifier = if platform::is_dev() {
        "id.okuru.vanta.dev"
    } else {
        "id.okuru.vanta"
    };
    let path = dirs::data_dir()
        .ok_or("Application data directory unavailable")?
        .join(identifier)
        .join(format!("{kind}-accounts"))
        .join(if slug.is_empty() { "akun" } else { slug });
    let path = path.to_string_lossy().into_owned();
    Ok(path)
}

fn environment(profile: &Profile) -> Result<HashMap<String, String>, String> {
    let mut env: HashMap<String, String> = if profile.env_keys.is_empty() {
        HashMap::new()
    } else {
        let id = format!("agent-env:{}", profile.id)
            .chars()
            .take(80)
            .collect();
        let raw = crate::workspace::vault_value(id, "read".into(), None)?;
        serde_json::from_str(&raw).map_err(|_| "Invalid Agent environment")?
    };
    if !profile.account.trim().is_empty() {
        let kind = if profile.command.contains("codex") {
            "codex"
        } else if profile.command.contains("vibe-acp") {
            "vibe"
        } else {
            return Err("CLI supports named accounts for Codex and Vibe only.".into());
        };
        let path = account_path(profile, kind)?;
        prepare_agent_account(kind.into(), path.clone())?;
        env.insert(format!("{}_HOME", kind.to_uppercase()), path);
        if kind == "vibe" {
            env.insert("VIBE_TEST_DISABLE_KEYRING".into(), "1".into());
        }
    }
    crate::opencode::apply_providers(&mut env, &profile.open_code_providers)?;
    Ok(env)
}

fn connect(agent: &Agent, dir: &str, profile: &Profile) -> Result<Value, String> {
    let mut info = handshake(agent, dir, dir, None)?;

    if !profile.default_model.is_empty() {
        let option_id = info["configOptions"]
            .as_array()
            .and_then(|options| {
                options
                    .iter()
                    .find(|opt| opt["category"] == "model" || opt["id"] == "model")
            })
            .and_then(|opt| opt["id"].as_str())
            .unwrap_or("");
        let legacy = option_id.is_empty();
        let options = set_option(agent, option_id, &profile.default_model)?;
        if options.is_array() {
            info["configOptions"] = options;
        }
        if legacy && info["models"].is_object() {
            info["models"]["currentModelId"] = json!(profile.default_model);
        }
    }
    for (key, value) in &profile.default_options {
        let options = set_option(agent, key, value)?;
        if options.is_array() {
            info["configOptions"] = options;
        }
    }
    Ok(info)
}
