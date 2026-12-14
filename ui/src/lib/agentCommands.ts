export interface PlatformFlags {
  mac: boolean;
  windows: boolean;
  linux: boolean;
}

export interface AgentLaunchSpec {
  command: string;
  env: Record<string, string>;
}

export const posixQuote = (s: string) => `'${s.replace(/'/g, "'\\''")}'`;
export const psQuote = (s: string) => `'${s.replace(/'/g, "''")}'`;

// Finder-launched apps may not inherit the installer's CLI path.
export const withMacAgyPath = (command: string, mac: boolean) => mac
  ? `env PATH="$PATH:$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin" ${command}`
  : command;

/** Jalankan `command` dengan CODEX_HOME akun di `dir` (POSIX). Diawali `CODEX_HOME=… sh -c` karena
 *  agent dijalankan dengan `exec env <perintah>` (lihat `shell` di acp.rs). */
export function inCodexAccountPosix(dir: string, command: string) {
  const inner = `mkdir -p "$CODEX_HOME" && { [ -e "$CODEX_HOME/config.toml" ] || [ ! -e "$HOME/.codex/config.toml" ] || ln -s "$HOME/.codex/config.toml" "$CODEX_HOME/config.toml"; }; exec ${command}`;
  return `CODEX_HOME=${posixQuote(dir)} sh -c ${posixQuote(inner)}`;
}

export function inVibeAccountPosix(dir: string, command: string) {
  const inner = `mkdir -p "$VIBE_HOME" && { [ -e "$VIBE_HOME/config.toml" ] || [ ! -e "$HOME/.vibe/config.toml" ] || ln -s "$HOME/.vibe/config.toml" "$VIBE_HOME/config.toml"; }; exec ${command}`;
  return `VIBE_HOME=${posixQuote(dir)} VIBE_TEST_DISABLE_KEYRING=1 sh -c ${posixQuote(inner)}`;
}

/** Jalankan `command` dengan keyring akun agy di `dir` (Linux). */
export function inAgyAccountLinux(dir: string, command: string, browser = false) {
  // Login: `gio`/`xdg-open` dibungkus agar membuka browser lewat D-Bus desktop asli
  // (VANTA_HOST_BUS); D-Bus sesi ini hanya untuk keyring akun.
  const open = browser
    ? `b="$XDG_DATA_HOME/bin"; mkdir -p "$b"; for c in gio xdg-open; do p=$(command -v $c) && printf '#!/bin/sh\\nDBUS_SESSION_BUS_ADDRESS="%s" exec %s "$@"\\n' "$VANTA_HOST_BUS" "$p" > "$b/$c" && chmod +x "$b/$c"; done; export PATH="$b:$PATH"; `
    : "";
  const inner = `mkdir -p "$XDG_DATA_HOME" && printf '' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1; ${open}exec ${command}`;
  return `${browser ? 'VANTA_HOST_BUS="$DBUS_SESSION_BUS_ADDRESS" ' : ""}XDG_DATA_HOME=${posixQuote(dir)} dbus-run-session -- sh -c ${posixQuote(inner)}`;
}

function psRunBody(name: string, args: string[]) {
  const argText = args.length ? ` ${args.join(" ")}` : "";
  return `$c = Get-Command ${name}.exe,${name}.cmd,${name} -EA 0 | Select-Object -First 1; if ($c) { & $c${argText} } else { ${name}${argText} }`;
}

function psCodexLoginBody() {
  return `$c = Get-Command codex.exe,codex.cmd,codex -EA 0 | Select-Object -First 1; if ($c) { & $c login } else { $n = Get-Command npx.cmd,npx -EA 0 | Select-Object -First 1; if ($n) { & $n -y '@openai/codex' login } else { npx -y '@openai/codex' login } }`;
}

/** Jalankan blok PowerShell dengan env sementara dan pastikan env dikembalikan di `finally`. */
export function inPowerShellEnv(env: Record<string, string>, body: string, ensureDirEnvKey?: string) {
  const entries = Object.entries(env);
  const save = entries.map(([k], i) => `$p${i} = $env:${k}`).join("; ");
  const set = entries.map(([k, v]) => `$env:${k} = ${psQuote(v)}`).join("; ");
  const mkdir = ensureDirEnvKey ? `; New-Item -ItemType Directory -Force -Path $env:${ensureDirEnvKey} | Out-Null` : "";
  const restore = entries
    .map(([k], i) => `if ($null -eq $p${i}) { Remove-Item Env:${k} -EA 0 } else { $env:${k} = $p${i} }`)
    .join("; ");
  return `& { ${save}; ${set}${mkdir}; try { ${body} } finally { ${restore} } }`;
}

export function buildCodexLoginCommand(dir: string | null, windows: boolean) {
  if (windows) {
    const body = psCodexLoginBody();
    return dir ? inPowerShellEnv({ CODEX_HOME: dir }, body, "CODEX_HOME") : `& { ${body} }`;
  }
  const run = `$(command -v codex >/dev/null && echo codex || echo "npx -y @openai/codex") login`;
  return dir ? inCodexAccountPosix(dir, run) : `sh -c ${posixQuote(`exec ${run}`)}`;
}

export function buildVibeLoginCommand(dir: string | null, windows: boolean) {
  if (windows) {
    const body = psRunBody("vibe", ["--setup"]);
    return dir
      ? inPowerShellEnv({ VIBE_HOME: dir, VIBE_TEST_DISABLE_KEYRING: "1" }, body, "VIBE_HOME")
      : `& { ${body} }`;
  }
  return dir ? inVibeAccountPosix(dir, "vibe --setup") : "vibe --setup";
}

export function buildClaudeLoginCommand(windows: boolean) {
  return windows ? `& { ${psRunBody("claude", ["auth", "login"])} }` : "claude auth login";
}

export function buildAgyDefaultLoginCommand(platform: Pick<PlatformFlags, "mac" | "windows">) {
  if (platform.windows) return `& { ${psRunBody("agy", ["acp", "--login"])} }`;
  return withMacAgyPath("agy acp --login", platform.mac);
}

export function buildAgentLaunchSpec(
  opts: {
    command: string;
    account?: string;
    bypass?: boolean;
    accountDir?: string | null;
    isCodex: boolean;
    isVibe: boolean;
    isAgy: boolean;
    agyUnsupportedMessage: string;
  },
  platform: PlatformFlags,
): AgentLaunchSpec {
  let command = opts.command.trim();
  // Adapter Claude dari npx sering tanpa binary bawaan (dependensi opsional) dan gagal dengan
  // "Claude native binary not found"; pakai `claude` yang terpasang bila variabelnya belum diisi.
  if (!platform.windows && /claude-(agent|code)-acp/.test(command) && !command.includes("CLAUDE_CODE_EXECUTABLE=")) {
    return { command: `CLAUDE_CODE_EXECUTABLE="\${CLAUDE_CODE_EXECUTABLE:-$(command -v claude)}" ${command}`, env: {} };
  }
  const hasNamedAccount = !!opts.account?.trim();
  if (opts.isCodex && hasNamedAccount && opts.accountDir) {
    if (platform.windows) return { command, env: { CODEX_HOME: opts.accountDir } };
    return { command: inCodexAccountPosix(opts.accountDir, command), env: {} };
  }
  if (opts.isVibe && hasNamedAccount && opts.accountDir) {
    if (platform.windows) return { command, env: { VIBE_HOME: opts.accountDir, VIBE_TEST_DISABLE_KEYRING: "1" } };
    return { command: inVibeAccountPosix(opts.accountDir, command), env: {} };
  }
  if (!opts.isAgy) return { command, env: {} };
  if (opts.bypass && !command.includes("--dangerously-skip-permissions")) command += " --dangerously-skip-permissions";
  if (!hasNamedAccount) return { command: withMacAgyPath(command, platform.mac), env: {} };
  if (!platform.linux) throw new Error(opts.agyUnsupportedMessage);
  if (!opts.accountDir) return { command, env: {} };
  return { command: inAgyAccountLinux(opts.accountDir, `${command} --gemini-dir ${posixQuote(`${opts.accountDir}/.gemini`)}`), env: {} };
}
