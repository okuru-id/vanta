# Vanta

**English** | [Bahasa Indonesia](README.id.md)

GUI client for FortiGate SSL VPN on Ubuntu, built with Tauri 2 + Rust. The app runs `openfortivpn` through `pkexec`, so there is no need for `sudo` in a terminal. The full specification is in [docs/PRD.md](docs/PRD.md).

## Install

```bash
sudo apt install ./src-tauri/target/release/bundle/deb/vanta_0.1.0_amd64.deb
```

The `openfortivpn` and `pkexec` dependencies are installed automatically by apt.

## Usage

All connections are listed in the sidebar. Click **+ Add connection**, pick a type, fill in the form, then **Save** or **Connect** right away. Several connections may be active at the same time; active ones appear in the "Active" bar at the top.

| Type | Fields | Secret in keyring |
|---|---|---|
| **FortiGate** | Host, port, username. "Route all traffic through the VPN" = `--half-internet-routes=1` (the server must allow it). Other openfortivpn options live under "Advanced". | VPN password |
| **Exit via SSH** | Host, SSH user, SSH port. All internet traffic goes through the SSH server (sshuttle); localhost and the LAN do not. Log in with a password or a private key file (empty = default key in `~/.ssh`). Requires `sshuttle`. | SSH password, or key passphrase (empty = key without a passphrase) |
| **WireGuard** | Contents of a `.conf` file (paste, or **Import config**). Runs `wg-quick` as root; PreUp/PostUp and SaveConfig are rejected. Requires `wireguard-tools` (and `resolvconf` if the config uses DNS). | Private key (kept out of the config, stored in the keyring) |
| **OpenVPN** | Contents of a `.ovpn` file (paste, or **Import config**; referenced `ca`/`cert`/`key`/`tls-auth` files and an `auth-user-pass` file are inlined on import) and a username when the config uses `auth-user-pass`. Runs `openvpn` as root; directives that run programs or read files (`up`, `script-security`, `plugin`, file paths, …) are rejected. Requires `openvpn`. | Password (`auth-user-pass`) |
| **NetBird** | Management URL (defaults to NetBird Cloud), NetBird profile (one profile = one account, created automatically on Connect). Log in through the browser, or use a setup key under "Advanced". Requires `netbird` to be installed. | Setup key (optional) |
| **Tailscale** | Account (from `tailscale switch --list`), exit node, subnet access, DNS. Connect = switch to that account and run `tailscale up --reset`. **+ Account** logs in a new account (login server under "Advanced", change it for Headscale). | Auth key (optional) |

The **SSH menu** stores regular SSH servers (not sshuttle). **Open terminal** runs `ssh` in the default terminal (`xdg-terminal-exec`, or `x-terminal-emulator`). Log in with a password or a private key; the password/passphrase is read from the keyring through `SSH_ASKPASS`, or asked in the terminal when left empty. Settings in `~/.ssh/config` are not used. Host keys of new servers are accepted automatically; changed host keys are rejected.

For exit via SSH, the app reads the key file as the regular user. The root helper only receives its contents and keeps them temporarily in `/var/lib/vanta` (readable by root only) while the session runs.

Existing FortiGate configuration can be imported with **Import openfortivpn config…** (e.g. `/etc/openfortivpn/config`).

Data is stored in `~/.config/vanta/profiles.json` (version 2, mode 600, no secrets). Older data is migrated automatically when the app opens; the old files are kept as `profiles.v1.json` and `tailscale.v1.json`.

**System tray:** the icon shows the combined status (grey = disconnected, yellow = in progress, green = at least one active connection). Menu: Connect (last connection), Disconnect all, Show window, Quit. Closing the window only hides it to the tray.

**Automatic reconnect** (per FortiGate/SSH connection, on by default): if the tunnel drops after it has connected once, it is retried after 2, 5, 10, 20, then 30 seconds, up to 5 attempts. Requires a secret stored in the keyring.

**Dock/taskbar icon** is taken by GNOME from `vanta.desktop`, so it only appears once the `.deb` package is installed (this also applies to `cargo tauri dev`).

## How it works

```
UI (Vue) ──IPC──> vanta (user) ──> vanta --via-daemon ──/run/vanta.sock──> vanta --daemon (root, systemd)
                                                                                            └─> vanta --helper ──> openfortivpn
```

The `.deb` package installs the `vanta.service` systemd service. Every connection to the socket is authorized through polkit (action `id.okuru.vanta.daemon`): users in the active local session are allowed without a password, just like VPNs in NetworkManager. Status: `systemctl status vanta`.

Without the daemon (e.g. AppImage, or `VANTA_NO_DAEMON=1`), the app uses `pkexec vanta --helper` and asks for the admin password as before.

The helper receives the profile and password over stdin, validates the input, then runs openfortivpn with `-c /dev/null` so that only that profile is used. A `stop` line, or the pipe being closed (e.g. the app quits), stops the tunnel.

## Development

Frontend: Vue 3 + Vite + Tailwind v4 + shadcn-vue (components in `ui/src/components/ui`). Install the dependencies once:

```bash
cd ui && npm install && cd ..
```

Then from `src-tauri/`:

```bash
cargo tauri dev              # starts the Vite dev server automatically
cargo test
cargo tauri build --bundles deb   # runs `npm run build` in ui/ first
```

Add a new shadcn-vue component from `ui/`: `npx shadcn-vue@latest add <name>`.

During `cargo tauri dev`, if the daemon from the installed package is running, the helper that gets executed is the package's `/usr/bin/vanta`, not the dev build. To test helper changes, run with `VANTA_NO_DAEMON=1`. The daemon can also be tested without root in a debug build:

```bash
VANTA_SOCKET=/tmp/of.sock VANTA_SKIP_POLKIT=1 ./target/debug/vanta --daemon
```

Requires `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libdbus-1-dev`, `libayatana-appindicator3-dev`, and `tauri-cli` 2.
