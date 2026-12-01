// Preview di browser (`npm run dev:ui`): backend Tauri simulasi, semua data hanya ada di memori halaman.
// Tidak aktif di dalam aplikasi (Tauri menyisipkan __TAURI_INTERNALS__ lebih dulu) dan dibuang dari build.
if (import.meta.env.DEV && !window.__TAURI_INTERNALS__) {
  const ssh = (id, name, host, user, auth, kind = "ssh") => ({ id, name, auto_reconnect: true, kind, host, user, port: 22, auth, key_path: "" });
  let profiles = [
    { id: "forti", name: "Kantor (contoh)", auto_reconnect: true, kind: "fortigate", host: "vpn.example.com", port: 443, username: "budi", trusted_certs: [], set_routes: true, set_dns: true, pppd_use_peerdns: false, exit_node: false },
    { id: "wg", name: "WireGuard contoh", auto_reconnect: true, kind: "wireguard", config: "[Interface]\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = x\nEndpoint = wg.example.com:51820\nAllowedIPs = 10.0.0.0/24\n" },
    ssh("exit", "VPS exit (contoh)", "vps.example.com", "budi", "key", "ssh_exit"),
    ssh("web", "Server web (contoh)", "web.example.com", "deploy", "key"),
    ssh("db", "Server database (contoh)", "db.example.com", "admin", "password"),
    // Cukup banyak untuk mencoba pagination tabel.
    ...Array.from({ length: 19 }, (_, i) => ssh(`srv${i + 1}`, `Server ${i + 1} (contoh)`, `srv${i + 1}.example.com`, "deploy", "key")),
    ...Array.from({ length: 8 }, (_, i) => ssh(`exit${i + 1}`, `Exit ${i + 1} (contoh)`, `exit${i + 1}.example.com`, "budi", "key", "ssh_exit")),
  ];
  const apps = [["fortigate", "openfortivpn", true], ["ssh_exit", "sshuttle", false], ["wireguard", "wireguard-tools", true],
    ["openvpn", "openvpn", false], ["tailscale", "tailscale", false], ["netbird", "netbird", false],
  ].map(([kind, pkg, installed]) => ({ kind, package: pkg, installed }));
  const phases = {}, callbacks = {}, listeners = {}, sessions = {};
  let next = 1;
  const emit = (event, payload) => (listeners[event] ?? []).forEach((h) => callbacks[h]?.({ event, id: h, payload }));
  const phase = (id, p, message = "") => {
    phases[id] = { id, phase: p, message };
    emit("conn-status", phases[id]);
    emit("conn-log", { id, kind: profiles.find((x) => x.id === id)?.kind ?? "", line: `[simulasi] ${p}` });
  };
  // Shell tiruan: output diantrekan, lalu diambil ssh_read seperti backend asli.
  const push = (s, text) => {
    s.queue.push(new TextEncoder().encode(text));
    s.wake?.();
  };
  const run = (s, line) => {
    const [cmd, ...rest] = line.trim().split(/\s+/);
    if (/^(vi|vim|nvim)$/.test(cmd)) {
      s.vim = "";
      return push(s, `\x1b[?1049h\x1b[2J\x1b[HVim simulasi. Ketik :q lalu Enter untuk keluar.\x1b[${s.rows};1H"${rest[0] ?? "contoh.txt"}" 1L, 48B\x1b[H`);
    }
    if (cmd === "exit") { push(s, "Connection closed.\r\n"); s.ended = true; return s.wake?.(); }
    const out = { "": "", help: "help  ls  warna  ukuran  echo  vim  clear  exit\r\n", ls: "\x1b[34mapp\x1b[0m  \x1b[34mlogs\x1b[0m  README.md\r\n",
      warna: [31, 32, 33, 34, 35, 36].map((c) => `\x1b[${c}mwarna-${c}\x1b[0m`).join(" ") + "\r\n", ukuran: `${s.rows} baris x ${s.cols} kolom\r\n`,
      clear: "\x1b[2J\x1b[H", echo: rest.join(" ") + "\r\n" }[cmd];
    push(s, (out ?? `${cmd}: tidak ada di simulasi, coba help\r\n`) + s.prompt);
  };
  const commands = {
    list_profiles: () => structuredClone(profiles),
    saved_secret: () => null,
    save_profile: ({ profile }) => {
      const p = { ...profile, id: profile.id || `baru-${next++}`, name: profile.name || profile.host || profile.kind };
      profiles = profiles.some((x) => x.id === p.id) ? profiles.map((x) => (x.id === p.id ? p : x)) : [...profiles, p];
      return structuredClone(p);
    },
    delete_profile: ({ id }) => void (profiles = profiles.filter((x) => x.id !== id)),
    required_apps: () => structuredClone(apps),
    install_app: async ({ kind }) => {
      emit("conn-log", { id: "", kind, line: "[simulasi] memasang…" });
      await new Promise((r) => setTimeout(r, 2000));
      apps.find((a) => a.kind === kind).installed = true;
      return true;
    },
    statuses: () => Object.values(phases),
    connect: ({ id }) => { phase(id, "connecting"); setTimeout(() => phase(id, "connected", "Simulasi"), 1200); },
    disconnect: ({ id }) => phase(id, "disconnected"),
    ts_status: () => ({ installed: false, state: "", ips: [], dns_name: "", current_exit: "", exit_nodes: [], error: "" }),
    ts_accounts: () => [],
    nb_status: () => ({ installed: false, state: "", profile: "", ip: "", fqdn: "", peers_connected: 0, peers_total: 0, error: "" }),
    nb_profiles: () => [],
    autostart_enabled: () => false,
    ssh_open: ({ id, cols, rows, transfer }) => {
      const p = profiles.find((x) => x.id === id), n = next++;
      if (transfer) {
        const s = (sessions[n] = { queue: [], line: "" });
        const name = (transfer.upload ? transfer.local[0] : transfer.remote).split("/").pop();
        for (let i = 0; i <= 10; i++) setTimeout(() => {
          push(s, `\r${name.padEnd(40)}${String(i * 10).padStart(3)}%  ${i}MB   1.0MB/s${i === 10 ? "\r\n" : ""}`);
          if (i === 10) { s.ended = true; s.wake?.(); }
        }, i * 200);
        return n;
      }
      const s = (sessions[n] = { queue: [], line: "", cols, rows, prompt: `\x1b[32m${p.user}@${p.host}\x1b[0m:~$ ` });
      push(s, `\x1b[33mTerminal simulasi, tidak tersambung ke server. Ketik help.\x1b[0m\r\n${s.prompt}`);
      return n;
    },
    shell_open: ({ cols, rows }) => {
      const n = next++;
      const s = (sessions[n] = { queue: [], line: "", cols, rows, prompt: "\x1b[32mbudi@laptop\x1b[0m:~$ " });
      push(s, `\x1b[33mTerminal simulasi, bukan shell asli. Ketik help.\x1b[0m\r\n${s.prompt}`);
      return n;
    },
    ssh_read: async ({ session }) => {
      const s = sessions[session];
      while (s && sessions[session] && !s.queue.length && !s.ended) await new Promise((r) => (s.wake = r));
      return (s?.queue.shift() ?? new Uint8Array()).buffer;
    },
    ssh_write: ({ session, data }) => {
      const s = sessions[session];
      if (!s || data.startsWith("\x1b")) return;
      for (const c of data) {
        if (s.vim !== undefined) {
          // Vim tiruan: hanya mengenali perintah yang diawali ":q" atau ":wq".
          s.vim = c === "\r" ? "" : s.vim + c;
          if (/:w?q/.test(s.vim) || c === "\x03") { delete s.vim; push(s, "\x1b[?1049l" + s.prompt); }
          continue;
        }
        if (c === "\r") { push(s, "\r\n"); run(s, s.line); s.line = ""; }
        else if (c === "\x7f") { if (s.line) { s.line = s.line.slice(0, -1); push(s, "\b \b"); } }
        else if (c === "\x03") { s.line = ""; push(s, "^C\r\n" + s.prompt); }
        else if (c >= " ") { s.line += c; push(s, c); }
      }
    },
    ssh_resize: ({ session, cols, rows }) => void Object.assign(sessions[session] ?? {}, { cols, rows }),
    ssh_wait: () => 0,
    paste: async () => {
      const clipboardData = new DataTransfer();
      clipboardData.setData("text/plain", await navigator.clipboard.readText());
      document.activeElement.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true }));
    },
    mono_fonts: () => ["DejaVu Sans Mono", "Fira Code", "JetBrainsMono Nerd Font", "Ubuntu Mono"],
    ssh_close: ({ session }) => { const s = sessions[session]; delete sessions[session]; s?.wake?.(); },
    "plugin:event|listen": ({ event, handler }) => { (listeners[event] ??= []).push(handler); return handler; },
    "plugin:path|resolve_directory": () => "/home/contoh/Downloads",
    "plugin:dialog|open": ({ options: o }) =>
      o.directory ? (o.multiple ? ["/home/contoh/situs"] : "/home/contoh/Dokumen") : o.multiple ? ["/home/contoh/laporan.pdf", "/home/contoh/foto.jpg"] : null,
    import_config: () => { throw "Impor tidak tersedia di preview"; },
    // Agent ACP tiruan: jawaban dikirim bertahap seperti agent sungguhan.
    acp_start: async ({ command }) => {
      emit("acp-event", { kind: "log", line: `[simulasi] ${command}` });
      return { sessionId: "simulasi", agent: {} };
    },
    acp_prompt: async ({ text }) => {
      const reply = `Jawaban simulasi untuk: ${text}`;
      for (const ch of reply) {
        emit("acp-event", { kind: "update", params: { update: { sessionUpdate: "agent_message_chunk", messageId: "m1", content: { type: "text", text: ch } } } });
        await new Promise((r) => setTimeout(r, 12));
      }
      return { stopReason: "end_turn" };
    },
    acp_cancel: () => {},
    acp_permission: () => {},
    acp_stop: () => emit("acp-event", { kind: "exit" }),
  };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback: (cb) => { const id = next++; callbacks[id] = cb; return id; },
    unregisterCallback: (id) => delete callbacks[id],
    invoke: async (cmd, args = {}) => commands[cmd]?.(args) ?? null,
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
}
