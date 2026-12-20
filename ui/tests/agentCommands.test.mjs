import test from "node:test";
import assert from "node:assert/strict";
import {
  buildAgentLaunchSpec,
  buildAgyDefaultLoginCommand,
  buildClaudeLoginCommand,
  buildCodexLoginCommand,
  buildMcodeLoginCommand,
  buildVibeLoginCommand,
  psQuote,
} from "../src/lib/agentCommands.ts";

test("psQuote doubles single quotes for PowerShell single-quoted strings", () => {
  assert.equal(
    psQuote(String.raw`C:\Users\O'Brien\AppData\Roaming\id.okuru.vanta\codex-accounts\akun-2`),
    `'C:\\Users\\O''Brien\\AppData\\Roaming\\id.okuru.vanta\\codex-accounts\\akun-2'`,
  );
});

test("Windows Codex login uses PowerShell syntax without POSIX env prefix or sh -c", () => {
  const dir = String.raw`C:\Users\VMUser\AppData\Roaming\id.okuru.vanta\codex-accounts\akun-2`;
  const cmd = buildCodexLoginCommand(dir, true);
  assert.ok(cmd.startsWith("& {"), cmd);
  assert.ok(!cmd.includes("CODEX_HOME='"), "must not use POSIX VAR=val prefix");
  assert.ok(!cmd.includes("sh -c"), "must not invoke POSIX sh");
  assert.ok(cmd.includes(`$env:CODEX_HOME = '${dir}'`), cmd);
  assert.ok(cmd.includes("Get-Command codex.exe,codex.cmd,codex"), cmd);
  assert.ok(cmd.includes("Get-Command npx.cmd,npx"), cmd);
  assert.ok(cmd.includes("'@openai/codex'"), "must quote @openai/codex to avoid PowerShell splatting");
  assert.ok(cmd.includes("Remove-Item Env:CODEX_HOME"), "must restore unset CODEX_HOME in finally");

  const defaultCmd = buildCodexLoginCommand(null, true);
  assert.ok(defaultCmd.startsWith("& {"), defaultCmd);
  assert.ok(!defaultCmd.includes("CODEX_HOME"), defaultCmd);
  assert.ok(defaultCmd.includes("'@openai/codex'"), defaultCmd);
});

test("Unix Codex login keeps POSIX sh wrapper for named accounts and avoids creating akun dir for default", () => {
  const named = buildCodexLoginCommand("/home/u/.local/share/vanta/codex-accounts/akun-2", false);
  assert.ok(named.startsWith("CODEX_HOME='/home/u/.local/share/vanta/codex-accounts/akun-2' sh -c '"), named);
  assert.ok(named.includes("ln -s"));

  const def = buildCodexLoginCommand(null, false);
  assert.ok(!def.includes("CODEX_HOME"), def);
  assert.ok(def.startsWith("sh -c 'exec "), def);
});

test("MiniMax Code signs in with the default CLI account on Unix and Windows", () => {
  assert.equal(buildMcodeLoginCommand(false), "mcode login");
  const windows = buildMcodeLoginCommand(true);
  assert.ok(windows.includes("Get-Command mcode.exe,mcode.cmd,mcode"));
  assert.ok(windows.includes("& $c login"));
  assert.ok(windows.includes("else { mcode login }"));
  assert.ok(!windows.includes("--profile"));
});

test("Windows Vibe, Claude, and Agy default login commands use PowerShell-safe lookup", () => {
  const dir = String.raw`C:\Users\VMUser\AppData\Roaming\id.okuru.vanta\vibe-accounts\akun-2`;
  const vibeNamed = buildVibeLoginCommand(dir, true);
  assert.ok(vibeNamed.includes(`$env:VIBE_HOME = '${dir}'`), vibeNamed);
  assert.ok(vibeNamed.includes(`$env:VIBE_TEST_DISABLE_KEYRING = '1'`), vibeNamed);
  assert.ok(vibeNamed.includes("Get-Command vibe.exe,vibe.cmd,vibe"), vibeNamed);
  assert.ok(!vibeNamed.includes("sh -c"));

  const vibeDefault = buildVibeLoginCommand(null, true);
  assert.ok(vibeDefault.includes("vibe --setup"));
  assert.ok(!vibeDefault.includes("VIBE_HOME"));

  assert.ok(buildClaudeLoginCommand(true).includes("Get-Command claude.exe,claude.cmd,claude"));
  assert.equal(buildClaudeLoginCommand(false), "claude auth login");

  assert.ok(buildAgyDefaultLoginCommand({ mac: false, windows: true }).includes("Get-Command agy.exe,agy.cmd,agy"));
  assert.ok(buildAgyDefaultLoginCommand({ mac: true, windows: false }).includes('env PATH="$PATH:'));
  assert.equal(buildAgyDefaultLoginCommand({ mac: false, windows: false }), "agy acp --login");
});

test("launchSpec preserves npm adapter commands and passes named account settings", () => {
  const win = { mac: false, windows: true, linux: false };
  const linux = { mac: false, windows: false, linux: true };

  const codexWin = buildAgentLaunchSpec(
    {
      command: "npx -y @agentclientprotocol/codex-acp",
      account: "akun-2",
      accountDir: String.raw`C:\Users\VMUser\AppData\Roaming\id.okuru.vanta\codex-accounts\akun-2`,
      isCodex: true,
      isVibe: false,
      isAgy: false,
      agyUnsupportedMessage: "linux only",
    },
    win,
  );
  assert.deepEqual(codexWin, {
    command: "npx -y @agentclientprotocol/codex-acp",
    env: { CODEX_HOME: String.raw`C:\Users\VMUser\AppData\Roaming\id.okuru.vanta\codex-accounts\akun-2` },
  });

  const codexLinux = buildAgentLaunchSpec(
    {
      command: "npx -y @agentclientprotocol/codex-acp",
      account: "akun-2",
      accountDir: "/home/u/.local/share/vanta/codex-accounts/akun-2",
      isCodex: true,
      isVibe: false,
      isAgy: false,
      agyUnsupportedMessage: "linux only",
    },
    linux,
  );
  assert.deepEqual(codexLinux, {
    command: "npx -y @agentclientprotocol/codex-acp",
    env: { CODEX_HOME: "/home/u/.local/share/vanta/codex-accounts/akun-2" },
  });

  const vibeWin = buildAgentLaunchSpec(
    {
      command: "vibe-acp",
      account: "akun-2",
      accountDir: String.raw`C:\Users\VMUser\AppData\Roaming\id.okuru.vanta\vibe-accounts\akun-2`,
      isCodex: false,
      isVibe: true,
      isAgy: false,
      agyUnsupportedMessage: "linux only",
    },
    win,
  );
  assert.deepEqual(vibeWin, {
    command: "vibe-acp",
    env: {
      VIBE_HOME: String.raw`C:\Users\VMUser\AppData\Roaming\id.okuru.vanta\vibe-accounts\akun-2`,
      VIBE_TEST_DISABLE_KEYRING: "1",
    },
  });

  const claudeWin = buildAgentLaunchSpec(
    {
      command: "npx -y @agentclientprotocol/claude-agent-acp",
      isCodex: false,
      isVibe: false,
      isAgy: false,
      agyUnsupportedMessage: "linux only",
    },
    win,
  );
  assert.deepEqual(claudeWin, { command: "npx -y @agentclientprotocol/claude-agent-acp", env: {} });

  const claudeLinux = buildAgentLaunchSpec(
    {
      command: "npx -y @agentclientprotocol/claude-agent-acp",
      isCodex: false,
      isVibe: false,
      isAgy: false,
      agyUnsupportedMessage: "linux only",
    },
    linux,
  );
  assert.deepEqual(claudeLinux, { command: "npx -y @agentclientprotocol/claude-agent-acp", env: {} });

  const agyLinux = buildAgentLaunchSpec(
    {
      command: "agy acp",
      account: "akun-2",
      accountDir: "/home/u/.local/share/vanta/agy-accounts/akun-2",
      isCodex: false,
      isVibe: false,
      isAgy: true,
      agyUnsupportedMessage: "linux only",
    },
    linux,
  );
  assert.ok(agyLinux.command.includes("--gemini-dir '\\''/home/u/.local/share/vanta/agy-accounts/akun-2/.gemini'\\''"), agyLinux.command);
  assert.ok(agyLinux.command.includes('for f in skills.json mcp_config.json;'), agyLinux.command);
  assert.ok(agyLinux.command.includes('ln -sf "$HOME/.gemini/config/$f" "$XDG_DATA_HOME/.gemini/config/$f"'), agyLinux.command);

  assert.throws(
    () =>
      buildAgentLaunchSpec(
        {
          command: "agy acp",
          account: "akun-2",
          accountDir: String.raw`C:\Users\VMUser\AppData\Roaming\id.okuru.vanta\agy-accounts\akun-2`,
          isCodex: false,
          isVibe: false,
          isAgy: true,
          agyUnsupportedMessage: "linux only",
        },
        win,
      ),
    /linux only/,
  );
});
