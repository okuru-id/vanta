import { delegationInstructions, fallbackPrefix, profileRequest, teamPrefix, workerPrefix } from "./lib/agentPrompt";

// Preview di browser (`npm run dev:ui`) dan di child WebView `agent-browser-*` saat dev:
// backend Tauri simulasi, semua data hanya ada di memori halaman. Tidak aktif di jendela `main`
// dan dibuang dari build produksi.
const isAgentBrowser = !!window.__TAURI_INTERNALS__?.metadata?.currentWebview?.label?.startsWith("agent-browser-");
if (import.meta.env.DEV && (!window.__TAURI_INTERNALS__ || isAgentBrowser)) {
  const dockerStates = new Map();
  let mockProxyExit = null;
  const mockProxyFetched = new Set();
  const ssh = (id, name, host, user, auth, kind = "ssh") => ({ id, name, auto_reconnect: true, group: id === "web" || id === "db" ? "Produksi" : "", kind, host, user, port: 22, auth, key_path: "" });
  let profiles = [
    { id: "forti", name: "Kantor (contoh)", auto_reconnect: true, group: "Kantor", kind: "fortigate", host: "vpn.example.com", port: 443, username: "budi", trusted_certs: [], set_routes: true, set_dns: true, pppd_use_peerdns: false, exit_node: false },
    { id: "wg", name: "WireGuard contoh", auto_reconnect: true, group: "Kantor", kind: "wireguard", config: "[Interface]\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = x\nEndpoint = wg.example.com:51820\nAllowedIPs = 10.0.0.0/24\n" },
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
  const agents = new Map();
  const studioReplies = new Map();
  function studioTool(threadId, name, args) {
    const id = next++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        studioReplies.delete(id);
        reject(new Error("Studio tidak merespons."));
      }, 4000);
      studioReplies.set(id, ({ ok, result }) => {
        clearTimeout(timer);
        studioReplies.delete(id);
        ok ? resolve(result) : reject(new Error(result));
      });
      emit("studio-tool", { id, threadId, name, args, expires: Date.now() + 4000 });
    });
  }
  const acpEmit = (acp, payload) => emit("acp-event", { run: acp.run, ...payload });
  // Effort hanya ada untuk model genap, seperti agent yang pilihannya bergantung pada model.
  const acpOptions = (acp) => {
    const option = (id, name, category, list) => ({ id, name, category, type: "select", currentValue: acp[id] ?? (list[0].options ?? list)[0].value, options: list });
    const models = (from, n) => Array.from({ length: n }, (_, i) => ({ value: `model-${from + i}`, name: `Model ${from + i}` }));
    return [
      option("model", "Model", "model", [{ group: "a", name: "Disarankan", options: models(1, 3) }, { group: "b", name: "Lainnya", options: models(4, 20) }]),
      ...(Number(acp.model.split("-")[1]) % 2 ? [] : [option("effort", "Effort", "thought_level", [{ value: "low", name: "Low" }, { value: "high", name: "High" }])]),
      option("mode", "Mode", "mode", [{ value: "default", name: "Manual" }, { value: "plan", name: "Plan" }]),
    ];
  };
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const piProviders = new Map();
  const openCodeProviders = new Map();
  const agentVersions = new Map(Object.entries({
    "npx -y @agentclientprotocol/claude-agent-acp": ["0.110.0", "0.115.0"],
    "npx -y @agentclientprotocol/codex-acp": ["2.13.0", "2.13.0"],
    "npx -y pi-acp": [null, null],
    "opencode acp": ["2.4.2", "2.4.5"],
    "gemini --acp": ["0.63.0", null],
    "agy acp": ["1.5.13", "1.5.24"],
    "mcode acp": ["0.8.2", "0.8.2"],
    "qodercli --acp": ["1.1.95", "1.1.106"],
    "copilot --acp": ["1.0.121", "1.0.121"],
  }));
  const agentVersion = (command) => {
    const versions = agentVersions.get(command);
    if (!versions) return null;
    const [installed, latest] = versions;
    return { installed, latest, updateAvailable: !!installed && !!latest && installed !== latest, checkFailed: !!installed && !latest };
  };
  const vault = new Map();
  let spokenTone;
  const tasks = new Map();
  // Contoh task di beberapa project untuk mencoba panel Task yang digrup per project.
  const mockTask = (scope, title, status, parentId = null) => {
    const id = next++;
    tasks.set(scope, [...(tasks.get(scope) ?? []), { id, parentId, title, status, note: "" }]);
    return id;
  };
  const mockLogin = mockTask("/home/contoh#thread-1", "Perbaiki login", "running");
  mockTask("/home/contoh#thread-1", "Tulis test login", "running", mockLogin);
  mockTask("/home/contoh#thread-1", "Cek build", "done", mockLogin);
  mockTask("/home/contoh#thread-1", "Laporan review", "queued");
  mockTask("/home/contoh-web#thread-2", "Rombak tray", "running");
  mockTask("/home/contoh-web#thread-2", "Rapikan menu", "queued");
  mockTask("/home/contoh-web#thread-2", "Hapus ikon lama", "cancelled");
  const orchestratorKey = "mockdb:vanta-agent-orchestrators";
  const readOrchestrators = () => JSON.parse(localStorage.getItem(orchestratorKey) ?? "[]");
  const writeOrchestrators = (items) => {
    localStorage.setItem(orchestratorKey, JSON.stringify(items));
    emit("agent-orchestrators-changed", null);
  };
  const desktopKeys = () => { throw new Error("OpenSSH key management requires the desktop app."); };
  const desktopRemote = () => { throw new Error("Remote access requires the Vanta desktop app."); };
  // GeoIP palsu: preview tidak memanggil layanan luar.
  const cities = {
    "": ["Jakarta", "Indonesia", -6.2, 106.85, "ID"],
    "203.0.113.1": ["Singapore", "Singapore", 1.35, 103.82, "SG"],
    "203.0.113.2": ["Surabaya", "Indonesia", -7.25, 112.75, "ID"],
    "203.0.113.3": ["Tokyo", "Japan", 35.68, 139.69, "JP"],
  };
  const proxyLocations = { "192.0.2.23": cities[""], "192.0.2.24": cities["203.0.113.1"] };
  const proxyExitIp = (endpoint) => {
    const host = Number(endpoint.host.split(".").at(-1));
    if ([15, 25].includes(host)) return "192.0.2.24";
    if (host === 26) return "203.0.113.3";
    return "192.0.2.23";
  };
  const mockProxyCheck = (endpoint) => {
    const checkedAt = Date.now();
    if (endpoint.host.endsWith(".11")) return { alive: false, latencyMs: 42, checkedAt, reason: "unreachable" };
    return { alive: true, latencyMs: endpoint.host.endsWith(".25") ? 23 : 42, checkedAt, exitIp: proxyExitIp(endpoint), supportsHttps: !endpoint.host.endsWith(".13") };
  };
  const checkProxyForApp = async (endpoint, progress, needsHttps) => {
    const localize = (id, en) => document.documentElement.lang === "id" ? id : en;
    await sleep(200);
    const check = mockProxyCheck(endpoint);
    callbacks[progress.id]?.({ index: 0, message: check });
    callbacks[progress.id]?.({ index: 1, end: true });
    if (!check.alive) throw localize("Proxy gagal terhubung.", "The proxy could not connect.");
    if (needsHttps === "exit" && !check.supportsHttps) throw localize(
      "Browser lewat Exit memerlukan koneksi HTTPS. Uji ulang proxy atau pilih proxy lain.",
      "Opening a browser through Exit requires HTTPS. Test the proxy again or choose another one.",
    );
    if (needsHttps === "agent" && !check.supportsHttps) throw localize(
      "Agent CLI memerlukan proxy berstatus Lolos HTTPS.",
      "An agent CLI requires a proxy marked HTTPS passed.",
    );
    return check.supportsHttps;
  };
  const realFetch = window.fetch.bind(window);
  window.fetch = async (url, init) => {
    const u = new URL(String(url), location.href);
    const reply = (body) => new Response(JSON.stringify(body), { headers: { "content-type": "application/json" } });
    if (u.host === "ipwho.is") {
      const ip = decodeURIComponent(u.pathname.slice(1));
      const c = cities[ip] ?? proxyLocations[ip];
      return reply(c ? { success: true, city: c[0], country: c[1], latitude: c[2], longitude: c[3], country_code: c[4] } : { success: false });
    }
    if (u.host === "geocoding-api.open-meteo.com") {
      const c = Object.values(cities).find((x) => x[0].toLowerCase() === u.searchParams.get("name").toLowerCase());
      return reply(c ? { results: [{ name: c[0], country: c[1], latitude: c[2], longitude: c[3] }] } : {});
    }
    return realFetch(url, init);
  };
  // Master password tiruan: password disimpan di localStorage supaya layar kunci tampil lagi setelah reload.
  let unlocked = false;
  const master = () => localStorage.getItem("mock-master");
  const checkMaster = async (pw) => { await sleep(400); if (pw !== master()) throw "Wrong master password"; };
  const editedFiles = new Map();
  const fileInitial = (path) => {
    const name = path.split("/").pop();
    if (/\.(jpg|pdf|tar\.gz)$/i.test(name)) throw "not_text";
    if (name === "main.rs") return [
      "// Entry point for the Vanta workspace.",
      "fn main() {",
      '    let workspace = Workspace::new("Vanta");',
      '    println!("Opening {}", workspace.name());',
      "    if let Err(error) = workspace.open() {",
      '        eprintln!("Could not open workspace: {error}");',
      "    }",
      "}",
      "",
    ].join("\n");
    if (name === ".env") return "# Synthetic preview configuration\nAPP_NAME=Vanta\n";
    return "# " + name + "\n\nEdit this sample and save to test the Vanta editor.\n";
  };
  let activityLog = [];
  const commands = {
    activity_log_list: () => activityLog,
    activity_log_clear: () => { activityLog = []; emit("activity-log-changed", null); },
    activity_log_report: ({ event, action = "", level = "info", detail = "" }) => {
      activityLog = [...activityLog.slice(-1999), {
        id: next++, time: Date.now(), level, source: "app", count: 1, profileId: "",
        action: event === "menu" ? "menu_opened" : action || event,
        detail: event === "menu" ? action : detail,
      }];
      emit("activity-log-changed", null);
    },
    master_status: () => ({ enabled: !!master(), unlocked: !master() || unlocked }),
    remote_status: () => ({ enabled: false, paired: false }),
    telegram_status: () => ({ enabled: false, username: null, error: null, hasToken: false, autoStart: false }),
    telegram_resume: () => false, telegram_clear_token: () => {},
    remote_start: desktopRemote, remote_pairing: desktopRemote, telegram_start: desktopRemote,
    master_unlock: async ({ password }) => { await checkMaster(password); unlocked = true; },
    master_lock: () => { unlocked = false; },
    master_enable: async ({ password }) => { await sleep(400); localStorage.setItem("mock-master", password); unlocked = true; },
    master_change: async ({ old, new: pw }) => { await checkMaster(old); localStorage.setItem("mock-master", pw); },
    master_disable: async ({ password }) => { await checkMaster(password); localStorage.removeItem("mock-master"); },
    master_reset: () => { localStorage.removeItem("mock-master"); },
    tunnel_stats: () => ({ rx: 130_600_000, tx: 33_700_000, routes: [{ dst: "10.11.0.0/16", dev: "wg0" }, { dst: "192.168.0.0/24", dev: "wg0" }, { dst: "10.96.0.0/12", dev: "wg0" }] }),
    resolve_host: ({ host }) => (host.includes("db") || host.includes("10.") ? null : ["203.0.113.1", "203.0.113.2", "203.0.113.3"][[...host].reduce((n, ch) => n + ch.charCodeAt(0), 0) % 3]),
    inspect_key: desktopKeys, generate_key: desktopKeys, deploy_key: desktopKeys, key_text: desktopKeys, export_key: desktopKeys,
    vault_value: ({id,action,value}) => {
      if (action === "write") vault.set(id,value);
      if (action === "delete") vault.delete(id);
      if (action === "read" && !vault.has(id)) throw new Error("No secret in this preview session.");
      return action === "read" ? vault.get(id) : "";
    },
    browse_folder: ({path,server}) => {
      const base = path || (server ? "/srv" : "/home/demo");
      const parent = base === "/" ? null : base.slice(0,base.lastIndexOf("/")) || "/";
      const now = Math.floor(Date.now() / 1000);
      const item = (name, directory, size = 0, age = 0) => ({ name, directory, size, modified: now - age, path: base.replace(/\/$/,"") + "/" + name });
      return {path:base,parent,items:[item("docs",true,0,3600),item("src",true,0,86400),item(".config",true,0,9e5),item("sample.txt",false,1830,120),item("photo.jpg",false,2480000,7200),item("backup.tar.gz",false,734003200,4e7),item("main.rs",false,15400,600),item("AgentChat.vue",false,8490,900),item("workspace.ts",false,4250,1800),item("package.json",false,1720,6000),item("Dockerfile",false,820,17000),item(".env",false,210,8e4)]};
    },
    global_file_index: ({root}) => ({ items: commands.browse_folder({path: root}).items.filter(f => !f.directory && !f.name.startsWith(".")), truncated: false }),
    browse_thread_folder: ({root,path}) => {
      const project = root || "/home/demo";
      const folder = path || project;
      if (folder !== project && !folder.startsWith(project.replace(/\/$/, "") + "/")) throw "outside_workspace";
      const listing = commands.browse_folder({ path: folder, server: null });
      return { ...listing, parent: folder === project ? null : listing.parent };
    },
    thread_git_status: ({ path }) => ({ inRepo: true, truncated: false, entries: [
      { name: "main.rs", code: " M", directory: false },
      { name: "workspace.ts", code: "??", directory: false },
      { name: "docs", code: " M", directory: true },
      ...(editedFiles.has(`${path}/sample.txt`) ? [{ name: "sample.txt", code: " M", directory: false }] : []),
    ] }),
    thread_git_diff: ({ path }) => {
      const name = path.split(/[\\/]/).pop();
      const saved = editedFiles.get(path)?.text;
      const original = fileInitial(path);
      const before = name === "workspace.ts" ? "" : name === "main.rs" ? '// Vanta\nfn main() {}\n' : original;
      const after = saved ?? original;
      const lines = (body) => body ? body.replace(/\n$/, "").split("\n") : [];
      const oldLines = lines(before), newLines = lines(after);
      const header = `diff --git a/${name} b/${name}\n--- ${name === "workspace.ts" ? "/dev/null" : `a/${name}`}\n+++ b/${name}\n@@ -${oldLines.length ? 1 : 0},${oldLines.length} +${newLines.length ? 1 : 0},${newLines.length} @@`;
      return { patch: before === after ? "" : [header, ...oldLines.map(line => "-" + line), ...newLines.map(line => "+" + line)].join("\n"), truncated: false };
    },
    read_local_text: ({path}) => editedFiles.get(path) ?? { text: fileInitial(path), revision: "0", readOnly: false },
    agent_line_blame: ({ path, line, expectedRevision }) => {
      const value = commands.read_local_text({ path });
      if (value.revision !== expectedRevision) throw "changed_on_disk";
      if (!value.text.trimEnd().split("\n")[line - 1]) return { kind: "no_line" };
      if (!path.endsWith("/main.rs")) return { kind: "untracked" };
      if (value.revision !== "0" || line === 5) return { kind: "uncommitted" };
      return {
        kind: "committed", author: line <= 3 ? "Nadia Putri" : "Raka Pratama",
        timestamp: 1796601600, commit: "9be7f02a48cf09d5be62a9caf81333cbc87b08d8",
        summary: "Rapikan inisialisasi workspace",
      };
    },
    write_local_text: ({path,text,expectedRevision}) => {
      const current = editedFiles.get(path)?.revision ?? "0";
      if (expectedRevision !== current) throw "changed_on_disk";
      if (new TextEncoder().encode(text).byteLength > 1024 * 1024) throw "too_large";
      const revision = String(Number(current) + 1);
      editedFiles.set(path, { text, revision, readOnly: false });
      return revision;
    },
    search_files: async ({path,query}) => {
      await new Promise((r) => setTimeout(r, 600));
      const now = Math.floor(Date.now() / 1000);
      return ["docs/notes.md","src/app/main.rs","src/lib/util.ts","docs/old/report.pdf","sample.txt"]
        .filter((f) => f.split("/").pop().toLowerCase().includes(query.toLowerCase()))
        .map((f) => ({ name: f.split("/").pop(), directory: false, size: 4096, modified: now - 5000, path: path.replace(/\/$/,"") + "/" + f }));
    },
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
    check_update: ({ channel } = {}) => channel === "nightly" ? "0.3.1-nightly.20261219.1" : "9.9.9",
    agent_quota: () => [],
    claude_usage: () => localStorage.getItem("mock-claude-logged-in") === "0" ? {} : { five_hour: { utilization: 0.25 } },
    task_list: ({ scope }) => structuredClone(tasks.get(scope) ?? []),
    task_list_all: () => [...tasks].map(([scope, list]) => ({ scope, tasks: structuredClone(list) })),
    task_footer: ({ scope }) => {
      const all = [...tasks.values()].flat();
      return {
        active: all.filter(task => ["queued", "running"].includes(task.status)).length,
        total: all.length,
        running: all.some(task => task.status === "running"),
        tasks: structuredClone(tasks.get(scope) ?? []),
      };
    },
    task_add: ({ scope, title, status, parentId = null }) => {
      const id = next++;
      tasks.set(scope, [...(tasks.get(scope) ?? []), { id, parentId, title, status, note: "" }]);
      emit("tasks-changed", scope);
      return id;
    },
    task_update: ({ scope, id, title, status, note }) => {
      const task = tasks.get(scope)?.find(task => task.id === id);
      if (!task) return;
      Object.assign(task, { title: title ?? task.title, status: status ?? task.status, note: note ?? task.note });
      emit("tasks-changed", scope);
    },
    task_delete: ({ scope, id }) => {
      const items = tasks.get(scope) ?? [];
      const unfinished = task => ["queued", "running"].includes(task.status);
      const ids = new Set(id != null ? [id] : items.filter(task => task.parentId == null && !unfinished(task) && !items.some(child => child.parentId === task.id && unfinished(child))).map(task => task.id));
      tasks.set(scope, items.filter(task => !ids.has(task.id) && !ids.has(task.parentId)));
      emit("tasks-changed", scope);
    },
    task_sync_plan: ({ scope, id, steps }) => {
      const items = tasks.get(scope) ?? [];
      if (!items.some(task => task.id === id && task.status === "running")) return;
      const previous = items.filter(task => task.parentId === id && task.plan);
      const remaining = items.filter(task => task.parentId !== id || !task.plan);
      for (const step of steps) {
        const title = step.content.trim();
        if (!title) continue;
        const index = previous.findIndex(task => task.title === title);
        const row = index < 0 ? { id: next++, parentId: id, title, note: "", plan: true } : previous.splice(index, 1)[0];
        row.status = step.status === "completed" ? "done" : step.status === "in_progress" ? "running" : "queued";
        remaining.push(row);
      }
      for (const task of previous) {
        if (["queued", "running"].includes(task.status)) task.status = "cancelled";
        remaining.push(task);
      }
      tasks.set(scope, remaining);
      emit("tasks-changed", scope);
    },
    task_finish: ({ scope, id, status, note }) => {
      for (const task of tasks.get(scope) ?? []) {
        if (task.id === id) Object.assign(task, { status, note: note ?? task.note });
        else if (task.parentId === id && ["queued", "running"].includes(task.status)) {
          task.status = task.status === "running" && status === "failed" ? "failed" : "cancelled";
        }
      }
      emit("tasks-changed", scope);
    },
    // Setel `localStorage.mock-claude-logged-in = "0"` di preview untuk meniru langganan habis.
    agent_auth_status: async () => {
      await sleep(150);
      const loggedIn = localStorage.getItem("mock-claude-logged-in") !== "0";
      return { supported: true, loggedIn, authMethod: loggedIn ? "oauth" : "none", expiresAt: null };
    },
    command_available: async ({ command }) => {
      await sleep(50);
      return !String(command ?? "").includes("definitely-missing-binary");
    },
    proxy_import: ({ text }) => {
      const entries = [], seen = new Set();
      let rejected = 0, duplicates = 0;
      for (const raw of String(text).split(/\r?\n/).map(line => line.trim()).filter(Boolean)) {
        try {
          if (raw.startsWith("#")) continue;
          const url = new URL((raw.includes("://") ? raw : `http://${raw}`).replace(/^socks5h:/i, "socks5:"));
          const protocol = url.protocol.slice(0, -1);
          const port = Number(url.port || ({ http: 80, https: 443 })[protocol]);
          if (!["http", "https", "socks5"].includes(protocol) || (!/^\d+(?:\.\d+){3}$/.test(url.hostname) && !url.hostname.startsWith("[")) || !/:\d+$/.test(raw)
            || !port || url.username || url.password || url.search || url.hash || (url.pathname && url.pathname !== "/")) {
            rejected++;
            continue;
          }
          const key = `${protocol}|${url.hostname}|${port}`;
          if (seen.has(key)) { duplicates++; continue; }
          seen.add(key);
          entries.push({ protocol, host: url.hostname, port });
        } catch { rejected++; }
      }
      return { entries, duplicates, rejected };
    },
    proxy_fetch_source: async ({ source = "proxy_lister", country, progress }) => {
      let index = 0;
      const report = message => callbacks[progress.id]?.({ index: index++, message });
      const hosts = { proxy_lister: [12, 11], proxy_scrape: [13, 12], proxifly: [15, 11] };
      const countryHosts = { ID: [12, 13, 11], SG: [15, 12, 25], JP: [26, 12] };
      const checks = (country ? countryHosts[country] ?? [] : hosts[source]).map(host => {
        const endpoint = { protocol: "http", host: `192.0.2.${host}`, port: 3128 };
        return { endpoint, check: mockProxyCheck(endpoint) };
      });
      try {
        const search = `${source}:${country ?? "all"}`;
        if (mockProxyFetched.has(search)) throw "proxy_source_cooldown";
        mockProxyFetched.add(search);
        await sleep(350);
        const unchecked = checks.length ? 1 : 0;
        report({ phase: "checking", total: checks.length + unchecked });
        for (const result of checks) {
          report({ phase: "started", endpoint: result.endpoint });
          await sleep(300);
          report({ phase: "finished", ...result });
        }
        if (unchecked) report({ phase: "started", endpoint: { protocol: "socks5", host: "192.0.2.14", port: 1080 } });
        return { checks, rejected: 0, duplicates: 0, unchecked };
      } finally {
        callbacks[progress.id]?.({ index, end: true });
      }
    },
    proxy_check: async ({ endpoint }) => {
      await sleep(80);
      return mockProxyCheck(endpoint);
    },
    proxy_exit_connect: async ({ endpoint, progress }) => {
      await sleep(80);
      const result = mockProxyCheck(endpoint);
      const { alive, reason, ...check } = result;
      callbacks[progress?.id]?.({ index: 0, message: result });
      callbacks[progress?.id]?.({ index: 1, end: true });
      if (!alive) throw reason;
      if (!check.supportsHttps) throw "proxy_exit_requires_https";
      mockProxyExit = { endpoint, ...check };
      return mockProxyExit;
    },
    proxy_exit_status: () => mockProxyExit,
    proxy_exit_disconnect: () => { mockProxyExit = null; return null; },
    proxy_browsers: () => ["chrome", "chromium"],
    proxy_browser_available: () => true,
    proxy_open_vanta_browser: async ({ progress }) => {
      if (!mockProxyExit) throw "Activate Proxy Exit first.";
      await checkProxyForApp(mockProxyExit.endpoint, progress, "exit");
    },
    proxy_open_browser: ({ endpoint, progress, requireHttps }) => checkProxyForApp(endpoint, progress, requireHttps ? "exit" : undefined),
    proxy_open_agent: async ({ agent, endpoint, cwd, cols, rows, progress }) => {
      await checkProxyForApp(endpoint, progress, "agent");
      const n = next++;
      const s = (sessions[n] = { queue: [], line: "", cols, rows, prompt: `${agent}> ` });
      push(s, `Agent simulasi · ${endpoint.protocol}://${endpoint.host}:${endpoint.port}\r\n${cwd}\r\n${s.prompt}`);
      return n;
    },
    agent_version: async ({ command }) => {
      await sleep(200);
      return agentVersion(command);
    },
    pi_test_connection: async () => { await sleep(400); },
    pi_provider_config: ({ agentDir }) => ({
      agentDir: agentDir || "/home/user/.pi/agent",
      providers: Object.fromEntries(piProviders.get(agentDir) ?? []),
    }),
    pi_add_provider: ({ agentDir, provider }) => {
      const providers = piProviders.get(agentDir) ?? new Map();
      if (providers.has(provider.id)) throw new Error("A Pi provider already uses this ID.");
      providers.set(provider.id, {
        api: provider.api || "openai-completions",
        baseUrl: provider.baseUrl,
        models: provider.models,
        modelDetails: provider.modelDetails || {},
        hasApiKey: provider.auth !== "piLogin",
        apiKeyEnv: provider.auth === "profile" ? `VANTA_PI_KEY_${provider.id.toUpperCase().replaceAll("-", "_")}` : null,
        auth: provider.auth,
      });
      piProviders.set(agentDir, providers);
      return { agentDir: agentDir || "/home/user/.pi/agent", providers: Object.fromEntries(providers) };
    },
    pi_update_provider: ({ agentDir, provider }) => {
      const providers = piProviders.get(agentDir) ?? new Map();
      const existing = providers.get(provider.id);
      if (!existing) throw new Error("Pi provider was not found in models.json.");
      const nextAuth = provider.auth === "keep" ? existing.auth : provider.auth;
      const nextEnv = nextAuth === "profile"
        ? (existing.apiKeyEnv || `VANTA_PI_KEY_${provider.id.toUpperCase().replaceAll("-", "_")}`)
        : null;
      providers.set(provider.id, {
        api: provider.api || existing.api || "openai-completions",
        baseUrl: provider.baseUrl || existing.baseUrl || null,
        models: provider.models.length ? provider.models : existing.models,
        modelDetails: provider.modelDetails ?? existing.modelDetails ?? {},
        hasApiKey: nextAuth !== "piLogin",
        apiKeyEnv: nextEnv,
        auth: nextAuth,
      });
      piProviders.set(agentDir, providers);
      return { agentDir: agentDir || "/home/user/.pi/agent", providers: Object.fromEntries(providers) };
    },
    pi_remove_provider: ({ agentDir, id }) => {
      const providers = piProviders.get(agentDir) ?? new Map();
      if (!providers.delete(id)) throw new Error("Pi provider was not found in models.json.");
      piProviders.set(agentDir, providers);
      return { agentDir: agentDir || "/home/user/.pi/agent", providers: Object.fromEntries(providers) };
    },
    pi_fetch_provider_models: async ({ api }) => {
      await sleep(350);
      return api === "anthropic-messages"
        ? [
          { id: "claude-sonnet-4-5", contextWindow: 200000, maxTokens: 64000, reasoning: true },
          { id: "claude-haiku-4-5", contextWindow: 200000, maxTokens: 64000 },
        ]
        : [
          { id: "llama3.2:latest", contextWindow: 131072, maxTokens: 8192 },
          { id: "qwen2.5-coder:7b", contextWindow: 131072, maxTokens: 8192 },
          { id: "deepseek-r1:8b", contextWindow: 131072, maxTokens: 16384, reasoning: true },
        ];
    },
    opencode_provider_config: ({ configPath, configDir }) => {
      const path = configPath || (configDir ? `${configDir}/opencode.json` : "/home/user/.config/opencode/opencode.json");
      return {
        configPath: path,
        providers: Object.fromEntries(openCodeProviders.get(path) ?? []),
        discoveredProviders: {
          opencode: {
            models: ["big-pickle", "hy4-flash-free"],
            authStored: true,
            authType: "api",
          },
        },
      };
    },
    opencode_add_provider: ({ configPath, configDir, provider }) => {
      const path = configPath || (configDir ? `${configDir}/opencode.json` : "/home/user/.config/opencode/opencode.json");
      const providers = openCodeProviders.get(path) ?? new Map();
      if (providers.has(provider.id)) throw new Error("Another OpenCode provider already uses this ID.");
      providers.set(provider.id, {
        name: provider.name || provider.id,
        npm: provider.npm || "@ai-sdk/openai-compatible",
        baseUrl: provider.baseUrl,
        models: provider.models || [],
        modelDetails: provider.modelDetails || {},
        hasApiKey: provider.auth !== "opencodeAuth",
        apiKeyEnv: provider.auth === "profile" ? `VANTA_OPENCODE_KEY_${provider.id.toUpperCase().replace(/[^A-Z0-9]/g, "_")}` : null,
        auth: provider.auth,
      });
      openCodeProviders.set(path, providers);
      return { configPath: path, providers: Object.fromEntries(providers) };
    },
    opencode_update_provider: ({ configPath, configDir, provider }) => {
      const path = configPath || (configDir ? `${configDir}/opencode.json` : "/home/user/.config/opencode/opencode.json");
      const providers = openCodeProviders.get(path) ?? new Map();
      const existing = providers.get(provider.id);
      if (!existing) throw new Error("OpenCode provider was not found in opencode.json.");
      const nextAuth = provider.auth === "keep" ? existing.auth : provider.auth;
      const nextEnv = nextAuth === "profile"
        ? (existing.apiKeyEnv || `VANTA_OPENCODE_KEY_${provider.id.toUpperCase().replace(/[^A-Z0-9]/g, "_")}`)
        : null;
      providers.set(provider.id, {
        name: provider.name !== undefined ? (provider.name || null) : existing.name,
        npm: provider.npm || existing.npm || "@ai-sdk/openai-compatible",
        baseUrl: provider.baseUrl || existing.baseUrl || null,
        models: provider.models || [],
        modelDetails: provider.modelDetails ?? existing.modelDetails ?? {},
        hasApiKey: nextAuth !== "opencodeAuth",
        apiKeyEnv: nextEnv,
        auth: nextAuth,
      });
      openCodeProviders.set(path, providers);
      return { configPath: path, providers: Object.fromEntries(providers) };
    },
    opencode_remove_provider: ({ configPath, configDir, id }) => {
      const path = configPath || (configDir ? `${configDir}/opencode.json` : "/home/user/.config/opencode/opencode.json");
      const providers = openCodeProviders.get(path) ?? new Map();
      if (!providers.delete(id)) throw new Error("OpenCode provider was not found in opencode.json.");
      openCodeProviders.set(path, providers);
      return { configPath: path, providers: Object.fromEntries(providers) };
    },
    opencode_fetch_provider_models: async ({ npm }) => {
      await sleep(350);
      return npm === "@ai-sdk/anthropic"
        ? [
          { id: "claude-sonnet-4-5", contextWindow: 200000, maxTokens: 64000, reasoning: true },
          { id: "claude-haiku-4-5", contextWindow: 200000, maxTokens: 64000 },
        ]
        : [
          { id: "llama3.2:latest", contextWindow: 131072, maxTokens: 8192 },
          { id: "qwen2.5-coder:7b", contextWindow: 131072, maxTokens: 8192 },
          { id: "deepseek-r1:8b", contextWindow: 131072, maxTokens: 16384, reasoning: true },
        ];
    },
    agent_provider_test_connection: async () => { await sleep(400); },
    agent_install_update: async ({ command }) => {
      await sleep(700);
      const version = agentVersion(command);
      if (version?.updateAvailable) agentVersions.set(command, [version.latest, version.latest]);
      return agentVersion(command);
    },
    install_update: async ({ progress }) => {
      for (let i = 0; i <= 100; i += 5) {
        callbacks[progress.id]?.({ index: i / 5, message: i });
        await sleep(100);
      }
      await sleep(1000);
      throw "Simulasi: pembaruan tidak dipasang";
    },
    video_status: () => ({ workspace: "/home/contoh/.local/share/vanta-video/agent", ffmpeg: true, supertonic: true, keys: ["claude", "openai", "gemini", "custom", "elevenlabs"].filter(id => vault.has(`video-${id}`)) }),
    video_models: () => ["model-contoh-a", "model-contoh-b"],
    video_voices: () => [{ id: "contoh1", name: "Suara contoh 1" }, { id: "contoh2", name: "Suara contoh 2" }],
    video_ask: () => { throw "AI hanya tersedia di aplikasi desktop."; },
    // Nada 2 detik sebagai pengganti suara; ElevenLabs 24 kHz, Supertonic 44,1 kHz.
    video_speak: ({ engine }) => (spokenTone ??= Int16Array.from({ length: 2 * 44100 }, (_, i) => Math.sin(i / 25) * 6000)).slice(0, 2 * (engine === "elevenlabs" ? 24000 : 44100)).buffer,
    video_convert: (pcm, { headers }) => pcm.buffer.slice(0, Math.floor(pcm.byteLength / headers["x-tempo"] / 2) * 2),
    // Enam belas "kalimat" nada dengan jeda 0,7 detik.
    video_recording_import: () => crypto.randomUUID(),
    video_recording: () => Int16Array.from({ length: 16 * 3.2 * 44100 }, (_, i) => (i / 44100 % 3.2 < 2.5 ? Math.sin(i / 25) * 9000 * (.6 + .4 * Math.sin(i / 3000)) : 0)).buffer,
    video_recording_delete: () => null,
    video_render_start: () => ["contoh", "Contoh"],
    // Nada satu detik yang diulang, sebagai pengganti musik dari Rust.
    video_music: ({ total }) => {
      const second = Int16Array.from({ length: 44100 }, (_, i) => Math.sin(i / 60) * 800 * (1 - i / 44100)), out = new Int16Array(Math.ceil(total) * 44100);
      for (let i = 0; i < out.length; i += 44100) out.set(second, i);
      return out.buffer;
    },
    video_results: () => [],
    docker_run: ({ host, action, id }) => {
      const name = (host || "local") + "-demo";
      if (!dockerStates.has(host)) dockerStates.set(host, {
        state: "running",
        images: [{ ID: "sha256:" + "b".repeat(64), Repository: "nginx", Tag: "alpine", Size: "55 MB", CreatedSince: "3 days ago" }],
        volumes: [{ Name: name + "-data", Driver: "local", Scope: "local", Mountpoint: "/var/lib/docker/volumes/demo" }],
        networks: [{ ID: "c".repeat(64), Name: "bridge", Driver: "bridge", Scope: "local" }],
      });
      const data = dockerStates.get(host);
      const State = data.state;
      const lines = rows => rows.map(row => JSON.stringify(row)).join("\n");
      switch (action) {
        case "list": return State === "removed" ? "" : JSON.stringify({ ID: "a".repeat(64), Names: name, Image: "nginx:alpine",
          Ports: "127.0.0.1:8080->80/tcp, 0.0.0.0:8443->443/tcp, [::]:8443->443/tcp, 443/udp", State, Status: { running: "Up 2 minutes", paused: "Paused", exited: "Exited (0)" }[State] });
        case "stats": return State === "running" ? JSON.stringify({ Name: name, CPUPerc: "1.2%", MemUsage: "8 MiB / 2 GiB", MemPerc: "0.39%", NetIO: "1 kB / 2 kB", BlockIO: "0 B / 0 B", PIDs: "2" }) : "";
        case "logs": return name + " ready";
        case "images": case "volumes": case "networks": return lines(data[action]);
        case "pull": data.images.push({ ID: crypto.randomUUID(), Repository: id, CreatedSince: "now" }); break;
        case "createVolume": data.volumes.push({ Name: id, Scope: "local", Driver: "local" }); break;
        case "createNetwork": data.networks.push({ Name: id, ID: crypto.randomUUID(), Scope: "local", Driver: "bridge" }); break;
        case "removeImage": data.images = data.images.filter(r => r.ID !== id); break;
        case "removeNetwork": data.networks = data.networks.filter(r => r.ID !== id); break;
        case "removeVolume": data.volumes = data.volumes.filter(r => r.Name !== id); break;
        default: data.state = ({ remove: "removed", pause: "paused", stop: "exited" })[action] || "running";
      }
      return "";
    },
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
    shell_cwd: () => "/home/contoh",
    shell_ssh_target: () => null,
    agent_ssh_dir: ({ target }) => "/home/contoh/.local/share/id.okuru.vanta/SSH/" + encodeURIComponent(target),
    scp_run: () => new Promise((r) => setTimeout(r, 800)),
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
    resource_usage: () => {
      const vantaBytes = 96 * 1024 ** 2;
      const webviewBytes = 246 * 1024 ** 2;
      const mainBytes = 42 * 1024 ** 2;
      const walBytes = 512 * 1024;
      const shmBytes = 32 * 1024;
      return {
        cpuPercent: 2.4,
        memoryBytes: vantaBytes + webviewBytes,
        swapBytes: 64 * 1024 ** 2,
        memoryKind: "pss",
        memoryBreakdown: { vantaBytes, webviewBytes },
        dbSize: {
          totalBytes: mainBytes + walBytes + shmBytes,
          mainBytes,
          walBytes,
          shmBytes,
        },
      };
    },
    ssh_close: ({ session }) => { const s = sessions[session]; delete sessions[session]; s?.wake?.(); },
    "plugin:app|version": () => "0.0.0",
    "plugin:app|identifier": () => "id.okuru.vanta.dev",
    "plugin:event|listen": ({ event, handler }) => { (listeners[event] ??= []).push(handler); return handler; },
    "plugin:path|resolve_directory": () => "/home/contoh/Downloads",
    "plugin:dialog|open": ({ options: o }) =>
      o.directory ? (o.multiple ? ["/home/contoh/situs"] : "/home/contoh/Dokumen") : o.multiple ? ["/home/contoh/laporan.pdf", "/home/contoh/foto.jpg"] : null,
    import_config: () => { throw "Impor tidak tersedia di preview"; },
    // Pet Codex: tidak ada folder ~/.codex/pets di preview.
    pets_list: () => [],
    pet_sheet: () => { throw "Tidak ada pet di preview"; },
    pet_import: () => { throw "Impor pet tidak tersedia di preview"; },
    pet_install: async () => { await sleep(600); throw "Tidak bisa menghubungi codex-pets.net dari preview"; },
    // Agent ACP tiruan: pikiran, rencana, tool call dengan izin, lalu jawaban bertahap.
    save_context_stats: ({ data }) => commands.save_studio_code({ filename: "vanta-context.json", code: data }),
    save_studio_code: ({ filename, code }) => {
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([code], { type: "text/plain;charset=utf-8" }));
      link.download = filename;
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 1000);
      return true;
    },
    browser_tool_result: (reply) => studioReplies.get(reply.id)?.(reply),
    acp_start: async ({ run, command, cwd, thread }) => {
      const acp = { run, thread, turn: 0 };
      agents.set(run, acp);
      acpEmit(acp, { kind: "log", line: `[simulasi] ${command}` });
      await sleep(600);
      if (agents.get(run) !== acp) throw "Agent berhenti";
      if (command.includes("gagal")) {
        agents.delete(run);
        throw `${command}: simulasi gagal`;
      }
      // Seperti agent asli: dikirim sebelum jawaban acp_start, lalu diperbarui sesudahnya.
      const commands = [
        ["review", "Periksa perubahan git", "cabang atau commit"], ["review-branch", "Bandingkan dengan cabang lain", "nama cabang"],
        ["memory", "Kelola memori"], ["memory show", "Tampilkan isi memori"], ["memory list", "Daftar file memori"],
        ["$skill-contoh", "Skill contoh. ".repeat(60)], ["logout", "Keluar dari akun"],
        ...Array.from({ length: 100 }, (_, i) => [`tugas-${i + 1}`, `Jalankan tugas nomor ${i + 1}`]),
      ].map(([name, description, hint]) => ({ name, description, input: hint ? { hint } : null }));
      const sendCommands = (availableCommands) => acpEmit(acp, { kind: "update", params: { update: { sessionUpdate: "available_commands_update", availableCommands } } });
      sendCommands(commands.slice(0, -1));
      setTimeout(() => agents.get(run) === acp && sendCommands(commands), 300);
      const info = { protocolVersion: 1, sessionId: String(run), agent: { name: "simulasi", title: "Agent simulasi", version: "1.0" }, cwd: cwd || "/home/contoh", taskScope: `${cwd || "/home/contoh"}#${thread ?? "thread-1"}` };
      // Gemini CLI memakai cara lama; agent lain configOptions.
      if (command.startsWith("gemini")) {
        return { ...info, models: { currentModelId: "auto", availableModels: ["auto", "pro", "flash"].map((modelId) => ({ modelId, name: `Gemini ${modelId}` })) } };
      }
      acp.model = "model-1";
      // seperti agent jcode: katalog rute memberi nama provider untuk setiap model.
      const providers = ["Anthropic", "OpenAI", "Google", "OpenRouter"];
      const modelProviders = Object.fromEntries(Array.from({ length: 20 }, (_, i) => [`model-${i + 1}`, [providers[i % 4], ...(i % 5 === 0 ? [providers[(i + 1) % 4]] : [])]]));
      return { ...info, configOptions: acpOptions(acp), modelProviders };
    },
    acp_set_option: async ({ run, id, value }) => {
      const acp = agents.get(run);
      await sleep(200);
      if (value === "model-13") throw "Model tidak tersedia di akun ini (simulasi)";
      if (!id) return null;
      acp[id] = value;
      return acpOptions(acp);
    },
    kv_load_settings: async () => Object.fromEntries(Object.keys(localStorage)
      .filter((k) => k.startsWith("mockdb:vanta-") && !/^mockdb:vanta-agent-(history|proposal)-/.test(k))
      .map((k) => [k.slice(7), localStorage.getItem(k)])),
    kv_get: async ({ key }) => localStorage.getItem("mockdb:" + key),
    chat_history_load: async ({ thread }) => new TextEncoder()
      .encode(localStorage.getItem("mockdb:vanta-agent-history-" + thread) ?? "[]").buffer,
    chat_history_page: async ({ thread, before, visibleFrom }) => {
      const all = JSON.parse(localStorage.getItem("mockdb:vanta-agent-history-" + thread) ?? "[]");
      const start = before == null ? 0 : Math.max(0, before - 128, Math.min(visibleFrom ?? 0, before));
      return new TextEncoder().encode(JSON.stringify({ start, entries: before == null ? all : all.slice(start, before) })).buffer;
    },
    chat_history_detail: async ({ thread, index }) => new TextEncoder()
      .encode(JSON.stringify(JSON.parse(localStorage.getItem("mockdb:vanta-agent-history-" + thread) ?? "[]")[index])).buffer,
    chat_history_save: async ({ thread, updates }) => {
      const key = "mockdb:vanta-agent-history-" + thread;
      const history = JSON.parse(localStorage.getItem(key) ?? "[]");
      for (const [index, value] of updates) history[index] = JSON.parse(value);
      localStorage.setItem(key, JSON.stringify(history));
    },
    kv_set: async ({ key, value }) => {
      if (value != null) return localStorage.setItem("mockdb:" + key, value);
      localStorage.removeItem("mockdb:" + key);
      if (key.startsWith("vanta-agent-history-")) {
        const prefix = "mockdb:acp-events/" + key.slice("vanta-agent-history-".length) + "/";
        for (const batch of Object.keys(localStorage)) if (batch.startsWith(prefix)) localStorage.removeItem(batch);
      }
    },
    orchestrator_list: readOrchestrators,
    orchestrator_save: ({ id, changes }) => {
      const items = readOrchestrators();
      const index = id ? items.findIndex(item => item.id === id) : -1;
      if (id && index < 0) throw "Orkestrator tidak ditemukan.";
      const item = { ...items[index], ...changes, id: id ?? crypto.randomUUID() };
      if (index < 0) items.push(item);
      else items[index] = item;
      writeOrchestrators(items);
      return item;
    },
    orchestrator_delete: ({ id }) => writeOrchestrators(readOrchestrators().filter(item => item.id !== id)),
    agent_skills: () => [
      { name: "brainstorming", description: "Explore user intent, requirements and design before implementation.", path: "/home/contoh/.agents/skills/brainstorming/SKILL.md" },
      { name: "shadcn-vue", description: "UI components from shadcn-vue.", path: "/home/contoh/.agents/skills/shadcn-vue/SKILL.md" },
      { name: "skill-contoh", description: "Skill contoh.", path: "/home/contoh/.agents/skills/skill-contoh/SKILL.md" },
    ],
    agent_git: ({ path } = {}) => {
      if (!path) return "## main...origin/main\n M config.toml\n";
      if (path === "config.toml") {
        return "--- a/config.toml\n+++ b/config.toml\n@@ -1,3 +1,3 @@\n [server]\n host = \"0.0.0.0\"\n-port = 80\n+port = 8080\n";
      }
      return "";
    },
    agent_upload: async (_bytes, options) => `/tmp/vanta-uploads/${next++}-${options?.headers?.["x-name"] || "paste.bin"}`,
    acp_prompt: async ({ run: runId, text }) => {
      const acp = agents.get(runId);
      const me = acp, n = ++me.turn;
      const update = (u) => agents.has(runId) && acpEmit(acp, { kind: "update", params: { update: u } });
      const plan = (...status) => update({ sessionUpdate: "plan", entries: ["Periksa folder", "Ubah konfigurasi", "Tulis ringkasan"].map((content, i) => ({ content, status: status[i] })) });
      const stream = async (kind, full) => {
        for (const part of full.match(/[^]{1,6}/g)) {
          if (!agents.has(runId) || me.cancelled) return;
          update({ sessionUpdate: kind, messageId: `${kind}-${n}`, content: { type: "text", text: part } });
          await sleep(12);
        }
      };
      me.cancelled = false;
      if (text.includes("Susun musik latar untuk video ini")) {
        const { musikBawaan } = await import("./lib/video/musik.js"), { CONTOH, rapikan } = await import("./lib/video/skema.js");
        update({ sessionUpdate: "agent_message_chunk", content: { type: "text", text: JSON.stringify({ ...musikBawaan(rapikan(CONTOH.isi, "penjelasan").naskah), suasana: "Musik dari agent", tempo: 90 }) } });
        return { stopReason: "end_turn" };
      }
      if (text.includes("viewBox 0 0 2400 1920") || text.includes("viewBox 0 0 400 400")) {
        // Menu Video: ilustrasi contoh yang berbeda di tiap adegan.
        await sleep(400);
        const number = Number(text.match(/Gambar adegan (\d+)/)[1]), hue = number * 47 % 360, blobs = (n, w, y, h) => Array.from({ length: n }, (_, i) => `<ellipse cx='${(i + .5) * w / n}' cy='${y + (i * 53 % 90)}' rx='${w / n}' ry='${h + (i * 31 % 80)}' fill='hsl(${hue + i * 6},45%,${22 + i % 5 * 5}%)'/>`).join("");
        const parts = { jauh: `<rect width='2400' height='1920' fill='hsl(${hue},55%,62%)'/>${blobs(9, 2400, 1150, 200)}`, dekat: `${blobs(14, 2400, 1560, 180)}<rect y='1560' width='2400' height='360' fill='hsl(${hue},45%,16%)'/>` };
        const answer = Object.fromEntries([...text.matchAll(/^  (jauh|dekat|benda\d):/gm)].map(([, k]) => [k, parts[k] ?? `<circle cx='200' cy='210' r='160' fill='hsl(${hue + 160},60%,55%)'/>${blobs(7, 400, 330, 20)}`]));
        update({ sessionUpdate: "agent_message_chunk", content: { type: "text", text: JSON.stringify(answer) } });
        return { stopReason: "end_turn" };
      }
      if (/^  (latar|benda\d+): .*baris/m.test(text)) {
        // Menu Video, gaya Three.js: model 3D contoh dengan warna yang berbeda di tiap adegan.
        await sleep(400);
        const number = Number(text.match(/Buat model adegan (\d+)/)[1]), color = ["#d1495b", "#edae49", "#00798c", "#66a182", "#8d6cab"][number % 5];
        const parts = { latar: `langit #1b4f8f,#6fb4e8,#ffe2b8; kabut #ffe2b8 28,110; cahaya #fff1d6 -6,10,8 3; medan p=0,0,-22 u=110,4,72 w=${color}; ${[0, 1, 2, 3, 4].map(i => `kotak p=${i * 4 - 8},1.5,${-7 - i} u=2,${2 + i},2 w=${color}; bola p=${i * 4 - 8},${4 + i},${-7 - i} u=1.6 w=#ffffff g=apung;`).join(" ")}` };
        const answer = Object.fromEntries([...text.matchAll(/^  (latar|benda\d+):/gm)].map(([, k]) => [k, parts[k] ?? `kapsul p=0,1.2,0 u=1.6,2.4,1.4 w=${color}; bola p=0,2.6,0 u=1.4 w=#ffd6a5; mata p=0,2.7,.62 u=.3; pipa t=-.25,2.35,.66|0,2.25,.72|.25,2.35,.66 tebal=.07 w=#141c33;`]));
        update({ sessionUpdate: "agent_message_chunk", content: { type: "text", text: JSON.stringify(answer) } });
        return { stopReason: "end_turn" };
      }
      if (/naskah video edukasi|skenario (?:film|duel) pendek|Sekarang tulis naskahnya/.test(text)) {
        // Menu Video: agent mencoba memakai tool (harus ditolak), lalu menjawab JSON.
        const answer = await new Promise((done) => {
          (me.asks ??= new Map()).set(n, done);
          acpEmit(acp, { kind: "permission", requestId: n, params: { toolCall: { toolCallId: "video", title: "ls" }, options: [{ optionId: "once", kind: "allow_once", name: "Allow" }, { optionId: "reject", kind: "reject_once", name: "Reject" }] } });
        });
        if (answer !== "reject") throw "Izin tool seharusnya ditolak";
        const { CONTOH, CONTOH_FILM, DURASI, JENIS, jenisAdegan, jumlahAdegan } = await import("./lib/video/skema.js");
        let example;
        const count = text.match(/adegan(\d+) selalu penutup/);
        if (count) {
          // Kerangka otomatis meminta rencana dulu, lalu daftar kolom seperti kerangka lain.
          const kinds = jenisAdegan("penjelasan", DURASI.find(d => jumlahAdegan(d) === Number(count[1])));
          example = { sudut: "Contoh", tema: "galaksi", latar: "angkasa", ...Object.fromEntries(kinds.slice(1, -1).map((j, i) => [`adegan${i + 2}`, j])) };
        } else {
          const sample = text.includes("skenario film pendek") ? CONTOH_FILM : CONTOH;
          const order = jenisAdegan(sample.kerangka);
          const filler = { ikon: "✨", angka: 2, teks: "Contoh teks", narasi: "Ini kalimat contoh untuk adegan tambahan." };
          example = { tema: sample.isi.tema, latar: sample.isi.latar };
          // Menulis ulang satu adegan hanya menyebut jenisnya, tanpa nomor.
          const one = text.match(/Tulis ulang hanya (adegan\d+)/)?.[1];
          for (const [, key = one, name] of text.matchAll(/^  (?:(adegan\d+) )?\[([^\]]+)\]/gm)) {
            const kind = Object.keys(JENIS).find(j => JENIS[j].nama === name);
            example[key] = sample.isi[`adegan${order.indexOf(kind) + 1}`] ?? Object.fromEntries(Object.entries(JENIS[kind].kolom).map(([k, d]) => [k, d.daftar ? Object.keys(d.daftar)[0] : filler[d.jenis]]));
          }
          if (example.adegan1?.judul1) example.adegan1 = { ...example.adegan1, judul1: "Naskah dari agent," };
        }
        update({ sessionUpdate: "agent_message_chunk", content: { type: "text", text: JSON.stringify(example) } });
        return { stopReason: "end_turn" };
      }
      const studio = text.match(/Vanta Studio AI, this turn only\. Use Vanta MCP studio_read with requestId "([\da-f-]+)"/);
      if (studio) {
        // Demo only. Exercise the same tool listener, schema, canvas and history as desktop.
        const { revision, selection, components } = await studioTool(me.thread, "studio_read", { requestId: studio[1] });
        await sleep(250);
        if (me.cancelled || !agents.has(runId)) return { stopReason: "cancelled" };
        const handoff = text.match(/Studio implementation, format "(vue|html)"/);
        if (handoff) {
          const { filename } = await studioTool(me.thread, "studio_export", { revision, format: handoff[1] });
          await stream("agent_message_chunk", `Simulasi Studio AI. Kode ${filename} terbaca. Gunakan aplikasi desktop dengan profil Agent untuk mengubah file proyek.`);
          return { stopReason: "end_turn" };
        }
        if (text.includes("Visual review only.")) {
          const { __mcp_image } = await studioTool(me.thread, "studio_screenshot", { revision });
          await stream("agent_message_chunk", `Simulasi Studio AI. Gambar tersedia (${__mcp_image.caption}) Gunakan profil Agent dengan dukungan gambar di aplikasi desktop untuk tinjauan visual.`);
          return { stopReason: "end_turn" };
        }
        const title = text.split("\n\n").at(-1).slice(0, 100);
        if (selection.length === 1 && /^(Buat varian baru dari komponen ini|Create a new variant of this component)/.test(title)) {
          await studioTool(me.thread, "studio_apply", { revision, operations: [
            { op: "variant", id: selection[0], variant: "Demo " + (components.length + 1), props: { fill: "#164e63" } },
          ] });
          await stream("agent_message_chunk", "Simulasi Studio AI. Varian contoh dibuat.");
          return { stopReason: "end_turn" };
        }
        await studioTool(me.thread, "studio_apply", { revision, operations: [
          { op: "create", ref: "demo", kind: "frame", props: { name: "Studio AI · Demo", fill: "#111827", width: 420, height: 248, radius: 20 } },
          { op: "create", kind: "ellipse", parent: "demo", props: { x: 28, y: 32, width: 12, height: 12, fill: "#5eead4" } },
          { op: "create", kind: "text", parent: "demo", props: { x: 52, y: 28, text: "VANTA STUDIO  /  DEMO", fontSize: 14, fontWeight: 700, fill: "#5eead4" } },
          { op: "create", kind: "text", parent: "demo", props: { x: 28, y: 76, width: 364, height: 142, text: title, fontSize: 25, fontWeight: 600, fill: "#ffffff" } },
        ] });
        await stream("agent_message_chunk", "Simulasi Studio AI. Kartu contoh dibuat dari prompt. Gunakan aplikasi desktop dengan profil Agent untuk menghasilkan desain.");
        return { stopReason: me.cancelled ? "cancelled" : "end_turn" };
      }
      const parallel = text.startsWith(delegationInstructions(true));
      const team = parallel && text.slice(delegationInstructions(true).length).split("\n", 1)[0];
      if (team && team.startsWith(teamPrefix)) me.workers = JSON.parse(team.slice(teamPrefix.length)).workers;
      if (text.startsWith(workerPrefix)) me.worker = true;
      const fallback = me.pendingPrompt && text.startsWith(fallbackPrefix);
      const prompt = fallback ? me.pendingPrompt : text.split("\n\n").pop() || text;
      me.pendingPrompt = undefined;
      if (parallel && text.includes("Delegated task result. Use this result")) {
        await stream("agent_message_chunk", "Laporan worker sudah diterima dan dirangkum oleh koordinator.");
        return { stopReason: me.cancelled ? "cancelled" : "end_turn" };
      }
      const delegate = /delegat|delegasi/i.test(prompt);
      if (delegate && text.startsWith(delegationInstructions(false))) {
        me.pendingPrompt = prompt;
        await stream("agent_message_chunk", profileRequest);
        return { stopReason: me.cancelled ? "cancelled" : "end_turn" };
      }
      const profiles = parallel ? me.workers ?? [] : fallback ? JSON.parse(text.slice(fallbackPrefix.length)) : [];
      const targets = delegate ? profiles.filter(p => prompt.toLowerCase().includes(p.name.toLowerCase())) : [];
      if (targets.length) {
        const tasks = targets.map(target => ({ profileId: target.id, task: parallel ? `Tugas untuk ${target.name}: ${prompt}` : prompt }));
        const block = JSON.stringify(parallel ? tasks : tasks[0]);
        await stream("agent_message_chunk", "```vanta-delegate\n" + block + "\n```");
        return { stopReason: me.cancelled ? "cancelled" : "end_turn" };
      }
      if (me.worker) {
        await stream("agent_message_chunk", "Review selesai. Saya tidak mengubah file dan mengirim catatan ke koordinator.");
        return { stopReason: me.cancelled ? "cancelled" : "end_turn" };
      }
      await stream("agent_thought_chunk", `Permintaannya: "${prompt.slice(0, 220)}". Saya periksa foldernya dulu.`);
      if (!agents.has(runId) || me.cancelled) return { stopReason: "cancelled" };
      plan("in_progress", "pending", "pending");
      const run = { toolCallId: `run-${n}`, title: "git status --short", kind: "execute", rawInput: { command: "git status --short", cwd: "/home/contoh" } };
      const edit = { toolCallId: `edit-${n}`, title: "config.toml", kind: "edit", content: [{ type: "diff", path: "/home/contoh/config.toml", oldText: "[server]\nhost = \"0.0.0.0\"\nport = 80\nlog = true", newText: "[server]\nhost = \"0.0.0.0\"\nport = 8080\nlog = true" }] };
      for (const tool of [run, edit]) update({ sessionUpdate: "tool_call", ...tool, status: "pending" });
      // Dua izin sekaligus; id-nya teks dan angka, seperti agent sungguhan.
      const options = [["once", "allow_once", "Allow once"], ["always", "allow_always", "Always allow"], ["reject", "reject_once", "Reject"]].map(([optionId, kind, name]) => ({ optionId, kind, name }));
      const ask = (toolCall, requestId) => new Promise((done) => {
        (me.asks ??= new Map()).set(requestId, done);
        acpEmit(acp, { kind: "permission", requestId, params: { toolCall, options } });
      });
      const [first, second] = await Promise.all([ask(run, `izin-${n}`), ask(edit, n)]);
      if (!agents.has(runId)) throw "Agent berhenti";
      if (me.cancelled) return { stopReason: "cancelled" };
      const ok = (id) => (id && id !== "reject" ? "completed" : "failed");
      update({ sessionUpdate: "tool_call_update", toolCallId: run.toolCallId, status: ok(first), content: [{ type: "content", content: { type: "text", text: " M config.toml\n" } }] });
      update({ sessionUpdate: "tool_call_update", toolCallId: edit.toolCallId, status: ok(second) });
      plan("completed", "completed", "in_progress");
      // Laporan pemakaian token seperti agent sungguhan: snapshot context window plus angka per permintaan.
      update({
        sessionUpdate: "usage_update",
        used: 12000 + n * 2600,
        size: 200000,
        cost: { amount: 0.0042 * n, currency: "USD" },
        _meta: { usage: { inputTokens: 1400 + n * 180, outputTokens: 260 + n * 30, cacheReadTokens: 3200, cacheWriteTokens: 150 } },
      });
      await stream("agent_message_chunk", "## Ringkasan\n\nPort di `config.toml` **diubah** ke 8080:\n\n- Perubahan lain tidak ada\n- Lihat [dokumentasi](https://example.com/docs)\n\n```toml\n[server]\nport = 8080\n```\n\n| Kunci | Nilai |\n| --- | --- |\n| port | 8080 |");
      if (me.cancelled) return { stopReason: "cancelled" };
      plan("completed", "completed", "completed");
      return { stopReason: "end_turn" };
    },
    acp_cancel: ({ run }) => { const acp = agents.get(run); acp.cancelled = true; acp.asks?.forEach((done) => done(null)); },
    acp_permission: ({ run, requestId, optionId }) => agents.get(run).asks.get(requestId)(optionId),
    acp_stop: ({ run }) => {
      const old = agents.get(run);
      if (!old) return;
      acpEmit(old, { kind: "exit" });
      agents.delete(run);
      old.asks?.forEach((done) => done(null));
    },
  };
  const mockInternals = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback: (cb) => { const id = next++; callbacks[id] = cb; return id; },
    unregisterCallback: (id) => delete callbacks[id],
    invoke: async (cmd, args = {}, options) => commands[cmd]?.(args, options) ?? null,
    convertFileSrc: window.__TAURI_INTERNALS__?.convertFileSrc ?? ((filePath) => filePath),
  };
  const mockEventInternals = { unregisterListener() {} };
  if (isAgentBrowser) {
    // Tauri mengunci window.__TAURI_INTERNALS__ (non-writable) di child WebView agent-browser-*.
    // Plugin Vite dev mengarahkan @tauri-apps/api/{core,event}.js ke bridge mock ini saat dev.
    window.__VANTA_MOCK_INTERNALS__ = mockInternals;
    window.__VANTA_MOCK_EVENT_INTERNALS__ = mockEventInternals;
    window.addEventListener("unhandledrejection", (event) => {
      const msg = typeof event.reason === "string" ? event.reason : event.reason?.message ?? "";
      if (msg.includes("plugin:notification|is_permission_granted") && msg.includes("ACL")) {
        event.preventDefault();
        event.stopImmediatePropagation();
      }
    });
  } else {
    window.__TAURI_INTERNALS__ = mockInternals;
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = mockEventInternals;
  }
}
