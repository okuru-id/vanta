# Vanta

**English** | [Bahasa Indonesia](README.id.md)

Desktop app for VPNs, SSH and coding agents, built with Tauri 2 + Rust, for Linux, Windows and macOS. One window holds FortiGate, SSH exit, WireGuard, OpenVPN, NetBird and Tailscale connections, SSH and local terminals, SFTP file transfer, snippets, a secret vault, SSH keys, and ACP coding agents (Claude, Codex, Gemini CLI, …). VPNs run through a root daemon or `pkexec`, so there is no need for `sudo` in a terminal. The full specification is in [docs/PRD.md](docs/PRD.md).

![Vanta demo: connecting a VPN, the overview, an SSH terminal and light mode](docs/images/demo.gif)

## Install

**Linux:** download the `.deb` from [GitHub Releases](https://github.com/okuru-id/vanta/releases) (or [build it yourself](#development); the result is in `src-tauri/target/release/bundle/deb/`), then run this in its folder:

```bash
sudo apt install ./vanta_*_amd64.deb
```

The `openfortivpn` and `pkexec` dependencies are installed automatically by apt.

Get the **macOS** (`.dmg`, Apple Silicon and Intel) and **Windows** (`.exe`, 64-bit) builds from [GitHub Releases](https://github.com/okuru-id/vanta/releases). Windows supports every connection type (see [Windows](#windows)). macOS only offers SSH, file transfer, the local terminal, Tailscale and NetBird, because it has no root helper yet. On Windows, SSH needs the **OpenSSH Client** feature, and the local terminal opens PowerShell.

Neither package is signed with a developer certificate, so the OS shows a warning the first time you open it. On Windows, click **More info > Run anyway**. On macOS, open **System Settings > Privacy & Security** and click **Open Anyway**.

**Updates:** Vanta checks GitHub for a new version when it starts and every hour. The installed version and a **Check for updates** button are at the bottom of the sidebar. When there is a new version, a notification appears in the corner of the window. Click **Update** there, or **Update to …** in the header, then confirm: the package is downloaded from GitHub Releases, its signature is verified, then it is installed and Vanta reopens. FortiGate, SSH Exit, WireGuard and OpenVPN connections are disconnected first. Linux and Windows ask for admin permission. On Linux, this only works if Vanta was installed from the `.deb`. Versions 0.1.3 and older do not have this feature, so update those manually once.

### Windows

Connecting or reconnecting FortiGate, SSH exit, WireGuard and OpenVPN always asks for admin permission (UAC).

| Type | Program | Notes |
|---|---|---|
| FortiGate | [sing-box](https://github.com/SagerNet/sing-box), included in the installer | OTP codes and SAML login are not supported yet. Turn on "Install routes from server" or "Route all traffic through VPN". |
| SSH exit | sing-box and the OpenSSH Client | Only TCP and DNS go through SSH. QUIC and IPv6 are blocked; other UDP goes out directly. DNS goes to 1.1.1.1 through the SSH server. Keyboard-interactive login is not supported yet. Host keys are checked against `~/.ssh/known_hosts`, and new servers are added automatically. |
| WireGuard | [WireGuard](https://www.wireguard.com/install/) | `FwMark` is ignored. |
| OpenVPN | [OpenVPN Community](https://openvpn.net/community/) 2.6 or newer, not OpenVPN Connect | An adapter is created automatically if there is none or all of them are in use. |

Only one FortiGate or SSH exit connection can be active, because both take over the main route. WireGuard and OpenVPN must be installed in `C:\Program Files`.

The installer puts Vanta in `C:\Program Files` so regular users cannot replace the programs that run as admin. **If you have Vanta 0.1.2 or older, uninstall it first**: it lives in your user folder and the new installer does not overwrite it.

sing-box is a separate program under the GPLv3. The version in use is listed in `scripts/fetch-sing-box.mjs`, its license is installed as `sing-box-LICENSE.txt`, and the source code is in [its repository](https://github.com/SagerNet/sing-box).

## Usage

Vanta opens **Agent** by default. The sidebar puts **New thread** and a collapsible list of direct **Workspace tools** shortcuts above the project thread list. Click the section heading to expand or collapse it inline. To view connections, open **Workspace tools → Connections** and click **+ Add connection**. Pick a type, fill in the form, then **Save** or **Connect** right away. Several connections may be active at the same time; active ones appear in the "Active" bar at the top.

To hide a conversation, choose **⋯ → Archive thread**. Open **Archived threads** in the sidebar to search and restore it. Archiving keeps its history and worktree. Wait for work in progress before archiving.

**Thread files:** click the folder icon in the Agent toolbar to open the inline explorer and code editor without a dialog. Open multiple local UTF-8 files (up to 1 MiB per file) in tabs with Material Icon Theme, line numbers, and syntax highlighting for supported languages. Save with Ctrl+S or ⌘S. Tabs and drafts survive chat and thread switches for the current app session; save before quitting from the tray. The editor loads on demand and the explorer does not poll.

**Git in the editor:** the explorer marks changed files. Open **Git diff** to compare the saved file with HEAD without changing the index or losing your draft. Click a line number or use **Git Blame** to see the author, date, and last commit for that line. Uncommitted lines are not attributed to a person. Git checks run on demand, not on a timer.

| Type | Fields | Saved secret |
|---|---|---|
| **FortiGate** | Host, port, username. "Route all traffic through the VPN" = `--half-internet-routes=1` (the server must allow it). Other openfortivpn options live under "Advanced". | VPN password |
| **Exit via SSH** | Host, SSH user, SSH port. All internet traffic goes through the SSH server (sshuttle); localhost and the LAN do not. Log in with a password or a private key file (empty = default key in `~/.ssh`). Requires `sshuttle`. | SSH password, or key passphrase (empty = key without a passphrase) |
| **WireGuard** | Contents of a `.conf` file (paste, or **Import config**). Runs `wg-quick` as root; PreUp/PostUp and SaveConfig are rejected. Requires `wireguard-tools` (and `resolvconf` if the config uses DNS). | Private key (kept out of the config, stored separately) |
| **OpenVPN** | Contents of a `.ovpn` file (paste, or **Import config**; referenced `ca`/`cert`/`key`/`tls-auth` files and an `auth-user-pass` file are inlined on import) and a username when the config uses `auth-user-pass`. Runs `openvpn` as root; directives that run programs or read files (`up`, `script-security`, `plugin`, file paths, …) are rejected. Requires `openvpn`. | Password (`auth-user-pass`) |
| **NetBird** | Management URL (defaults to NetBird Cloud), NetBird profile (one profile = one account, created automatically on Connect). Log in through the browser, or use a setup key under "Advanced". Requires `netbird` to be installed. | Setup key (optional) |
| **Tailscale** | Account (from `tailscale switch --list`), exit node, subnet access, DNS. Connect = switch to that account and run `tailscale up --reset`. **+ Account** logs in a new account (login server under "Advanced", change it for Headscale). | Auth key (optional) |

**Installing the required programs:** the type cards in **Add connection** show whether the program they need is installed. If not, click **Install** on the card. The admin password is always required (`pkexec`, not the daemon), and progress is shown in the Log. `openfortivpn`, `sshuttle`, `wireguard-tools` and `openvpn` are installed with `apt`; Tailscale and NetBird use their official scripts (`tailscale.com/install.sh`, `pkgs.netbird.io/install.sh`), which run as root. Only for distros with `apt`. Do not quit Vanta while an install is running.

The **SSH menu** lists regular SSH servers (not sshuttle), without the terminal tab strip. Use **Open terminal** on a server or pick a saved server from the **Choose SSH server** icon on the right of the Terminal tab bar. Search by name, address, or group. SSH sessions open in **Terminal** alongside local tabs; several tabs can be open at once, and they keep running when you switch menus or close the window to the tray. If the tabs do not fit in one row, scroll them with the < and > buttons or the mouse wheel. A tab can be split to the right or down (Ctrl+Shift+→ / Ctrl+Shift+↓ by default, or the buttons next to the tabs), and each pane can be split again; every pane is a separate SSH session to the same server. Ctrl+←/→/↑/↓ goes to the pane in that direction, Ctrl+Shift+N goes to the next pane, and Ctrl+W closes the active pane and its session. When the terminal is not split, Ctrl+arrow and Ctrl+W still go to the terminal. Drag the divider to resize, double-click it to even it out. A pane closes by itself after `exit` (the last one closes the tab), but stays open if login fails or the connection drops. SSH servers are also listed on the Overview. **Terminal settings** covers the color theme, font, size, line spacing, cursor, copy/paste shortcuts (Ctrl+Shift+C / Ctrl+Shift+V by default), pane shortcuts, copy on select, right-click to paste, closing the pane or tab after exit, and scrollback. Log in with a password or a private key; the password/passphrase is handed to `ssh` through `SSH_ASKPASS` (the askpass process asks the running app for it over a local socket, with a one-time token), or asked in the terminal when left empty. Settings in `~/.ssh/config` are not used. Host keys of new servers are accepted automatically; changed host keys are rejected.

The **Local terminal menu** opens your default shell (`$SHELL`) in the home folder of this computer as soon as you click it. The **+** button adds a tab. Splitting, shortcuts and **Terminal settings** work the same as in the SSH terminal. Closing a pane or tab, or quitting Vanta, stops the shell and the program running in it.

**Tab titles** follow the app running in the active pane: `top` in a local terminal, or `top · server name` over SSH. The title goes back to normal when the app closes, and commands that finish within half a second do not change it. The app name is read from the prompt line on the screen, without its arguments and with nothing to install on the server. The prompt must end with a space after a common symbol such as `$`, `#`, `%`, `>`, `❯` or `λ`; the Oh My Zsh `robbyrussell` theme also works. With other prompts the title stays the same, unless Vim is recognized from its screen. Apps inside `tmux` or `screen` are not recognized.

**Vim help:** when vi, Vim or Neovim is open in an SSH or local terminal, a list of keys and commands for editing files appears below its pane. Click the arrow to see them all. The help disappears when Vim closes, and you can turn it off with the × button or in **Terminal settings**. The app recognizes Vim from what is on the screen, with nothing to install on the server. Vim inside `tmux` or `screen`, and Neovim opened through an alias, may not be recognized.

**File transfer (SCP):** click the ↑↓ button on an SSH server or next to the terminal tabs, then choose **Upload** (one or more files or folders) or **Download** (a path on the server; wildcards such as `logs/*.gz` work). Folders are copied with their contents, and files with the same name are overwritten. The transfer runs `scp` in its own tab with the same login and host key rules as the terminal: the tab shows the progress, Ctrl+C or closing the tab cancels it, and a partly copied file may be left behind. When uploading a single file or folder, the destination folder must already exist on the server; with several items, `scp` creates it. The server needs SFTP, which OpenSSH enables by default.

For exit via SSH, the app reads the key file as the regular user. The root helper only receives its contents and keeps them temporarily in `/var/lib/vanta` (readable by root only) while the session runs.

Existing FortiGate configuration can be imported with **Import openfortivpn config…** (e.g. `/etc/openfortivpn/config`).

Connections are stored in the `profiles` table of `~/.config/vanta/vanta.db` (SQLite, mode 600); passwords and keys go in the `secrets` table of the same file, and secrets still in the system keyring are moved there the first time they are read. An existing `profiles.json` is moved into the table on first launch and renamed to `profiles.json.migrated`. Older data is migrated automatically when the app opens; the old files are kept as `profiles.v1.json` and `tailscale.v1.json` (they are deleted when a master password is set).

**Master password** (optional, **Preferences > Security**): encrypts connections, passwords and keys, Vault entries, agent environment variables, snippets, agent threads and the other settings in `vanta.db`. Vanta then shows a lock screen every time it starts, and **Lock now** locks it while it runs. Only the appearance settings (language, theme, accent, font, window corners) stay unencrypted so the lock screen uses them. Each value is encrypted with XChaCha20-Poly1305 under a random data key; that key is stored wrapped with a key derived from the master password (Argon2id, 64 MiB, 3 passes), so changing the password does not re-encrypt the data. The data key only lives in memory while Vanta is unlocked. **Remove** stores everything unencrypted again. The password cannot be recovered: if it is forgotten, the lock screen can only delete the encrypted data. While Vanta is locked, running VPNs and terminals keep going, but anything that needs a saved secret (auto-reconnect, an `ssh` password prompt) fails until it is unlocked.

![Agent demo: a longer request, approving a command and a file edit, then a full answer with next steps](docs/images/demo-agent.gif)

**Agent (ACP):** the **Agent** menu runs a coding agent harness that speaks ACP (Agent Client Protocol) inside the app, with presets for Claude, Codex, Pi, OpenCode and Gemini CLI. Claude, Codex and Pi run through adapters from the [ACP registry](https://agentclientprotocol.com): `npx` downloads the latest version on first use (this can take a few minutes), so Node.js 22+ is required. The Pi adapter is community-made and needs `pi` to be installed. Sign in to the agent from a terminal first. Add agents under **Preferences > Agent** (from a preset or your own ACP command, with a default working folder and environment variables). In the **Agent** menu, click **Create thread**, pick an agent and the project folder (`~` works), optionally write a first message, then **Start thread** and chat. Threads are grouped by project in the list on the left. On Linux and macOS the command runs through your login shell, so programs from nvm or Homebrew and API keys exported in your shell's rc files are picked up; `KEY=value agent` works too. Messages, reasoning and tool calls stream into the pane; when the agent asks for permission, the command or file change it sent appears above the message box along with its options (the agent's own configuration decides which tools need approval). The model and the agent's other settings (such as effort or mode) can be changed below the message box; the lists are searchable, and what they contain depends on the agent. Vanta does not save these choices for the next chat. Type `/` at the start of a message to search the agent's own commands (the agent provides the list): pick one with ↑↓, then Enter or Tab fills it into the message box without sending it. Press Enter again to send it. The square button in the message box cancels the current turn; **Stop** ends the agent and its child processes. The agent runs as your regular user with its own tools and its own configuration; Vanta hands it neither the filesystem nor a terminal (the client advertises no `fs`/`terminal` capabilities). Reloading the page or quitting the app stops it.

**Manage VPNs from Agent**

New ACP sessions receive the `vanta-vpn` MCP server. Try “List VPNs in the Office group with their status” or “Connect to HQ in the Office group”. The agent keeps your current Vanta view open.

- `vpn_list` returns the ID, name, type, group, auto-reconnect setting, and status. It includes SSH exits and excludes SSH terminals.
- `vpn_add` creates a profile. `vpn_edit` updates the fields you supply. Enter credentials directly in Vanta to keep them out of chat history.
- `vpn_connect` and `vpn_disconnect` take a profile ID. Check the final status with `vpn_list`. Your provider may require sign-in or administrator approval.
- `vpn_delete` removes a disconnected profile and its saved secret.

Vanta must be unlocked for all of these operations.

**Jcode**

1. Install Jcode. Make sure that `jcode` is in your `PATH`.
2. Run `jcode login` in a terminal to sign in to your model provider.
3. When you create a thread, select **Jcode** and the project folder. Vanta runs `jcode acp --quiet` in that folder.

![Browser demo: pointing the agent at a button in a local frontend, the agent restyles it, then a reload shows the result](docs/images/demo-browser.gif)

**Agent workspace:** the globe button opens a built-in browser for a local frontend (e.g. `http://localhost:5173`); click an element on the page to point the agent at it, and the agent can also open and read pages through Vanta's browser tools. The chat then floats above the browser; drag or resize it, or collapse it into its own button, whose dot shows when the agent is working or needs approval. The footer shows the thread folder's branch. Click it to open the **Git** tab in Thread files, which lists the changed files; click a file to open its diff in the editor. Where the agent supports it, its remaining quota and reset time are shown below the message box and in **Preferences > Agent**.

Open **Preferences** from the gear icon in the footer. Use the top bar sidebar button to switch between full and mini modes. The mini sidebar keeps the workspace icons and saves your preference. Drag the divider to resize the full sidebar, or focus it and use the arrow keys. The sidebar has page search (Ctrl+K or ⌘K), or thread search when Agent is open.

**Dot-style orchestration:** in **Workspace tools → Orchestrators**, use the Dot team template or start with a blank team. Pick the coordinator and worker profiles, then edit and save their role instructions. Choose the team when creating a project thread. The coordinator proposes tasks, you approve each batch, and the worker reports return to the main thread. Saving a team does not start a job or schedule any background work. Existing threads keep their own copy of the team configuration. In **Team and permissions**, enter a role to generate an editable brief from local templates, then choose **Ask first** or **Deny requests** per agent. This controls ACP permission requests Vanta receives, not the provider’s own sandbox. Each worker card lets you keep the profile’s default model, pick a model previously announced by that provider, or enter its exact ACP model ID. An optional backup must be a different profile outside the team. The backup uses its own default model and the same worker role and permission policy. Vanta attempts it once, only for a clear provider quota error before any output or tool activity and when the backup was shown in the approved proposal. In **Workflow**, drag worker cards and select the prerequisites for each worker. A dependent runs only after all prerequisites in the same approved batch succeed; other workers can run in parallel. Use **Delegation history** in the parent thread’s **⋯** menu to search and browse worker transcripts in the main pane. The sidebar shows only top-level threads.

**Workspace tools:**
- **Overview:** connection status, network topology, active routes, traffic, connections on a world map, and recent activity.
- **Search** (Ctrl+K): searches the current page: connections, SSH servers, snippets, secrets or agent threads.
- **Connections:** every VPN and SSH server in one table, filtered by type, group or favorites.
- **Files:** two panes for this computer and an SSH server over SFTP. Edit local UTF-8 files up to 1 MiB with **Edit** and **Save** (Ctrl+S or ⌘S). The editor loads on demand; the SFTP pane still handles transfers.
- **Snippets:** saved commands with tags and favorites. Write `{{var}}` for a value filled in when it runs; a snippet runs in an open terminal tab.
- **Vault:** passwords, API tokens and webhooks, stored in `vanta.db` (encrypted with a [master password](#usage) if one is set). Values are hidden again after a set number of seconds (**Preferences > Security**).
- **SSH keys:** generate an Ed25519 key or import a `.pub`, set the default key, copy or download it, and deploy the public key to a server's `~/.ssh/authorized_keys`.
- **Preferences:** start page, terminal, VPN defaults, agents, appearance (light/dark/system mode, theme, background, font, window corners), security and shortcuts.

**Pet:** off by default; turn it on under **Preferences > Appearance**. The cat in the bottom corner types along with you, thinks while a VPN or agent works, and naps when idle. Drag it anywhere; its position is remembered. Right-click it to change its size, turn its animation off, send it back to the corner or hide it. **Preferences > Appearance** also sets how long it waits before napping (or never) and whether it turns into a robot while an agent runs. Hidden, it comes back from the same page.

**Codex pets:** instead of the cat, pick a pet made for Codex from [codex-pets.net](https://codex-pets.net/) under **Preferences > Appearance > Pet character**. Type a pet's name there (e.g. `holo`), or paste its link or its `npx codex-pets add holo` command, and Vanta downloads it into `~/.codex/pets`, the same place the `codex-pets` CLI uses, so Codex sees it too. Pets installed in `~/.codex/pets` (or `$CODEX_HOME/pets`) show up automatically; a downloaded zip, folder or `pet.json` can be imported with **Import pet…** and is copied to Vanta's own `pets` folder. Vanta reads the standard 8-column spritesheet (192×208 cells, 9 or 11 rows) and maps its rows to the pet's moods: running while you type, review while an agent runs, waiting while it naps, and a wave when you click it.

**System tray:** the icon shows the combined status (grey = disconnected, yellow = in progress, green = at least one active connection). Menu: Connect (last connection), Disconnect all, Show window, Quit. Closing the window only hides it to the tray.

**Automatic reconnect** (per FortiGate/SSH connection, on by default): if the tunnel drops after it has connected once, it is retried after 2, 5, 10, 20, then 30 seconds, up to 5 attempts. Requires a saved secret.

**Dock/taskbar icon** is taken by GNOME from `vanta.desktop`, so it only appears once the `.deb` package is installed (this also applies to `npm run dev`).

**Antigravity on macOS:** open **Preferences → Agent → Login** on the default Antigravity profile. Separate named Antigravity accounts are only supported on Linux.

**Resource usage** in the footer updates every 8 seconds while the window is visible. Click the RAM reading to see memory use by Vanta and its WebViews. On Linux, the panel also shows swap (SwapPss) and the sum of RAM and swap. A dash (—) means the reading is unavailable. Vanta polls Tailscale or NetBird only when a profile of that type exists or its form is open.

### Agent in the terminal

Run `vanta agent` from your project directory to open a full-screen TUI without the desktop app. A new thread uses the profile of the top thread in this directory. If there is no history and multiple profiles exist, choose one with ↑/↓ and Enter. A short name such as `codex` opens an account picker when multiple named profiles match and there is no exact match.

```sh
vanta agent
vanta agent codex
vanta agent resume
vanta agent threads
vanta agent list
vanta agent quota
vanta agent quota Codex
vanta agent chat Pi "Explain this project"
```

The TUI uses the terminal's working directory and saves each completed text exchange to Vanta history. Close the desktop app while using the TUI to avoid conflicting writes to the thread list. Resume opens a new ACP session and includes excerpts of recent messages (up to 12,000 characters) with the first regular prompt. Attachments, tool results and internal provider session state are excluded.

Run `vanta agent quota` for all profiles or add a profile name or ID. Codex reads account session logs, Antigravity runs `agy usage --json`, and Claude uses the last data saved by the desktop app. In the TUI, live Claude session reports update those figures.

The line below the message box shows the agent, model, and working directory. When space allows, it also shows remaining quota and context usage. Type `/quota` to refresh the figures and see the time until reset.

Each response ends with the token count for that prompt and reply. The TUI shows `— token` when the agent omits usage. The context window shown below the message box is a separate measurement.

| Key or command | Action |
| --- | --- |
| Ctrl+A or `/agent` | Pick a profile for a new thread |
| Ctrl+R or `/resume` | Search active threads in this directory by title or profile |
| Type `/` | Filter TUI and agent commands as you type. Select with ↑/↓, complete with Tab, or dismiss with Esc to keep your draft |
| `/` or `/help` then Enter | Search TUI and agent commands. Enter inserts the command into the editor so you can add arguments before sending |
| `/model` | Search and switch models for this session when supported by the agent. The profile stays unchanged |
| Ctrl+T or `/activity` | View the plan, status of the last 50 tool calls and context usage reported by the agent. Ctrl+T also works during a response |
| Tab in the activity panel or `/timeline` | Switch between the summary and the last 500 events in this session. Times are relative to the start of each turn |
| Enter during a response | Queue a message. Messages are sent in order after each successful response |
| Ctrl+G or `/queue` | Select with ↑/↓. Enter prioritizes the message after the active response or resumes a paused queue. Del removes it. Press e to move it to an empty draft for editing and resubmission |
| `/new` | Start a new thread with the same profile |
| Enter | Send a message |
| Ctrl+J or Alt+Enter | Insert a newline. Shift+Enter also works when the terminal distinguishes it from Enter |
| `/skills` | Search skills from `~/.agents/skills`. You can also type `/skill-name`, press Tab or Enter to complete it, add a task, and press Enter to send |
| `@` or `$` | Insert a project file or skill within a message. If a skill name matches a TUI or agent command, use `$skill-name` or select it from `/skills` |
| `/image <path>` | Attach an image before typing a message. Use Tab to complete a project path and Enter to attach it. Repeat for multiple images. `/detach` removes the last image |
| Click and drag | Select text in the conversation. Releasing the mouse copies it automatically. Use F2 if the terminal blocks clipboard access |
| F2 | Drag to select text and use the terminal’s copy shortcut (usually Ctrl+Shift+C). The view stays still while the agent continues working. Use PgUp/PgDn to change pages. Press F2 or Esc to return. Many terminals also support Shift+drag directly |
| Mouse wheel or PgUp / PgDn | Scroll through messages, including streaming responses. Use ↑/↓ for one line at a time when the editor is empty |
| Ctrl+End | Jump to the latest reply and follow new output. End also works when the editor is empty |
| Esc | Cancel a selection, permission request or running response |
| Ctrl+Q or `/exit` | Quit |

Agent responses render as Markdown while streaming and after resume. Image attachments require a compatible agent and support PNG, JPEG, GIF and WebP up to 10 MiB each. Images are read from disk at send time. History keeps only the file names.

Elapsed time, tool count and current activity appear above the composer. Cancellation or failure pauses the queue. The queue and timeline last only for the current TUI session. Finish or clear the queue before switching threads.

Use `vanta agent resume <id>` to open a specific thread. An initial message or piped input uses the plain text interface without history, honoring the profile working directory if set. Desktop MCP tools are unavailable. Named accounts are supported for Codex and Vibe.

On Linux, an interactive terminal prompts for the master password if the database is locked. To supply it from a password manager, pipe the password as the first line to `vanta agent --password-stdin chat Codex "message"`. Choose a numbered permission option interactively. With piped input, Vanta cancels permission requests.

## How it works

```
UI (Vue) ──IPC──> vanta (user) ──> vanta --via-daemon ──/run/vanta.sock──> vanta --daemon (root, systemd)
                                                                                            └─> vanta --helper ──> openfortivpn
```

The `.deb` package installs the `vanta.service` systemd service. Every connection to the socket is authorized through polkit (action `id.okuru.vanta.daemon`): users in the active local session are allowed without a password, just like VPNs in NetworkManager. Status: `systemctl status vanta`.

Without the daemon (e.g. AppImage, or `VANTA_NO_DAEMON=1`), the app uses `pkexec vanta --helper` and asks for the admin password as before.

The helper receives the profile and password over stdin, validates the input, then runs openfortivpn with `-c /dev/null` so that only that profile is used. A `stop` line, or the pipe being closed (e.g. the app quits), stops the tunnel.

Windows has no daemon: `vanta --via-uac <mode>` (user) asks for UAC permission, then `vanta <mode> --pipe …` (admin) runs the VPN program. They talk over named pipes that only their owner and Administrators can open. Configs and passwords are sent over stdin. Only the WireGuard config is written to a file, in an admin-only folder, and it is deleted on Disconnect. If the helper dies, the program it started dies with it. A WireGuard tunnel does not, because it runs as a service; a leftover tunnel is cleaned up the next time the same profile connects.

## Development

Frontend: Vue 3 + Vite + Tailwind v4 + shadcn-vue (components in `ui/src/components/ui`). Install the dependencies once:

```bash
cd ui && npm install && cd ..
```

Then from the project root (its `package.json` only holds scripts, so it needs no `npm install`):

```bash
npm run dev                        # the app; starts the Vite dev server automatically
npm run dev:light                  # test the native app using built UI assets
npm run dev:ui                     # UI only, in a browser: http://localhost:1420
npm run build:ui                   # type check + UI build into ui/dist
npm run build:linux                # .deb package (same as `npm run build`)
npm run build:linux -- --install   # also installs it (sudo); restarts the daemon, so active VPNs drop
npm run build:mac                  # universal .app and .dmg; macOS only, with both Rust targets installed
npm run build:windows              # downloads sing-box, then builds the .exe installer; Windows only
cd src-tauri && cargo test
```

`dev:ui` replaces the Tauri backend with sample data (`ui/src/preview-mock.js`): nothing is really connected or saved, and the terminals (SSH and local) use a fake shell. The mock is inactive inside the app and left out of builds.

When developing Vanta from the installed app, use `dev:light` for native testing with a lower-overhead UI server. It builds the UI at startup, limits Cargo to two jobs, and uses the same development data profile as `dev`. Restart the command to load changes. Both modes use port 1420, so run them one at a time.

GitHub Actions (`.github/workflows/build.yml`) runs the tests, then builds the `.deb`, the `.dmg` and the Windows installer on every push to `main`, on pull requests, and manually from the Actions tab. Download the packages from the run's **Artifacts** (this needs a GitHub login, and they expire). If the build for one OS fails, the others keep going.

**Releasing:** set the same `version` in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` (run `cargo check` in `src-tauri` so `Cargo.lock` is updated too), commit and push, then push a tag with that version:

```sh
VERSION=x.y.z # use the version you just set
git tag "v$VERSION" && git push origin "v$VERSION"
```

Each OS is published on [Releases](https://github.com/okuru-id/vanta/releases) as soon as its own package is built. The first OS that finishes creates the release with generated release notes, and the other OSes add their packages to it later. The build stops if the tag does not match the version in `tauri.conf.json`. If one OS fails, the other OSes are still published; if the cause was temporary, use **Re-run failed jobs**.

**Update key:** before a release is published, `scripts/sign-release.mjs` signs the packages and creates the `latest.json` the app reads. The public key is in `tauri.conf.json`. The private key is stored as the `TAURI_SIGNING_PRIVATE_KEY` secret in the `release` GitHub environment, which should only be available to `v*` tags. **Keep a backup.** If it is lost or replaced, installed apps reject every update and must be reinstalled manually. Anyone who has it can create updates that the app accepts.

**Updating sing-box:** its config format changes often. Change `VERSION` and `SHA256` in `scripts/fetch-sing-box.mjs`, then check Vanta's configs with the same version: `SING_BOX=/path/sing-box cargo test -- --ignored sing_box` (in `src-tauri`). When using `npm run dev` on Windows, put `sing-box.exe` in the same folder as `vanta.exe` (`src-tauri\target\debug`).

Add a new shadcn-vue component from `ui/`: `npx shadcn-vue@latest add <name>`.

During `npm run dev`, if the daemon from the installed package is running, the helper that gets executed is the package's `/usr/bin/vanta`, not the dev build. To test helper changes, run with `VANTA_NO_DAEMON=1`. The daemon can also be tested without root in a debug build, from `src-tauri/`:

```bash
VANTA_SOCKET=/tmp/of.sock VANTA_SKIP_POLKIT=1 ./target/debug/vanta --daemon
```

On Linux, requires `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libdbus-1-dev`, `libayatana-appindicator3-dev`, and `tauri-cli` 2.
