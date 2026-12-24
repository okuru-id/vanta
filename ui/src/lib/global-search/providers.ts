import { invoke, type ActivityLogRow } from "@/lib/activityIpc";
import { activityLogEntries } from "@/lib/activityLogEntries";
import { agentProfiles, catalog, isSignedOut, orchestratorRows } from "@/lib/agentThreads";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { ENDPOINTS_KEY, type ProxyRow } from "@/lib/proxy-apps";
import { useSnippets } from "@/lib/snippets";
import { useVaultEntries } from "@/lib/vault";
import { endpoint, KINDS, PHASE_TEXT, supportsConnectionKind } from "@/types";
import type { Resources, SearchProvider, SearchResult, FileItem, Operation } from "./types";

/** Kata kunci isi tiap tab Pengaturan, dalam dua bahasa. Lengkapi saat menambah pengaturan. */
const PREFERENCE_KEYWORDS: Record<string, string> = {
  general: "umum bahasa language indonesia english halaman awal startup page autostart jalankan saat login launch at login notifikasi notifications suara sound keamanan security master password kata sandi backup cadangan database restore pulihkan ringkas riwayat compact history riwayat pencarian search history vault saluran pembaruan update channel nightly stabil stable versi version tentang about",
  terminal: "font ukuran size kursor cursor jarak baris line spacing tema warna color theme riwayat scroll scrollback salin tempel copy paste klik kanan right-click vim sesi session",
  agent: "ai profil profile model provider penyedia bypass izin permission environment variables variabel lingkungan claude codex gemini opencode pi",
  appearance: "tampilan tema theme mode gelap dark terang light preset warna color accent aksen background latar catppuccin dracula nord gruvbox tokyo solarized font ligatur ligatures ukuran teks text size sudut jendela window corners border garis tepi pet animasi animation",
  remote: "akses hp phone access ponsel mobile jarak jauh browser telegram bot token tailscale serve qr pasangkan pair",
  shortcuts: "pintasan keyboard shortcut hotkey keybinding tombol",
};

export function fileResult(file: FileItem): SearchResult {
  const { name, path, server } = file;
  return {
    kind: "files", id: JSON.stringify([server ?? "", path]), title: name, subtitle: path,
    status: server ? "SFTP" : undefined, file, actions: ["reveal", "copy"],
    get preview() {
      const { size, modified, directory } = file;
      const kind = directory ? "Folder" : name.includes(".") ? name.split(".").pop()?.toUpperCase() : t("Berkas", "File");
      return {
        [t("Lokasi", "Path")]: path, [t("Jenis", "Type")]: kind,
        [t("Ukuran", "Size")]: size == null || directory ? undefined : size.toLocaleString() + " B",
        [t("Diubah", "Modified")]: modified ? new Date(modified * 1000).toLocaleString() : undefined,
      };
    },
  };
}
export function providers(data: Resources, loadLogs: () => boolean): SearchProvider[] {
  const snippets = useSnippets(), vault = useVaultEntries();
  const proxies = useDb<ProxyRow[]>(ENDPOINTS_KEY, []);
  const keys = useDb<{ path: string; fingerprint: string; label?: string }[]>("vanta-public-keys", []);
  function connections(ssh: boolean): SearchResult[] {
    return data.profiles.filter(p => (p.kind === "ssh") === ssh).map(p => {
      const phase = ssh && data.terms.some(tab => tab.id === p.id && !tab.transfer) ? "connected" : data.phase(p);
      const online = phase === "connected";
      const status = PHASE_TEXT[phase];
      const address = endpoint(p).split(/[/?#\s]/)[0].split("@").pop() || "";
      const last = data.lastUsed[p.id];
      const actions: Operation[] = [];
      if (supportsConnectionKind(p.kind)) {
        if (ssh || phase === "disconnected" || phase === "error") actions.push("connect");
        else if (phase !== "disconnecting") actions.push("disconnect");
      }
      actions.push("edit", "duplicate");
      if (ssh) actions.push("copy");
      return {
        kind: ssh ? "ssh" : "vpn", id: p.id, title: p.name, actions, last,
        subtitle: [KINDS[p.kind].label, address, p.group].filter(Boolean).join(" · "), status, online,
        keywords: [address, p.group, KINDS[p.kind].label, p.kind === "ssh" ? p.user : ""].join(" "),
        preview: {
          [t("Protokol", "Protocol")]: KINDS[p.kind].label,
          [p.kind === "ssh" ? "Host" : "Endpoint"]: p.kind === "ssh" ? p.host : address,
          ...(p.kind === "ssh" ? { Port: String(p.port), [t("Pengguna", "Username")]: p.user } : {}),
          [t("Grup", "Group")]: p.group,
          Status: status,
          [t("Terakhir dipakai", "Last used")]: last ? new Date(last).toLocaleString() : undefined,
        },
      };
    });
  }
  return [
    { kind: "pages", search: () => data.commands.map(c => ({
      kind: c.page ? "pages" : "actions", id: c.id, title: c.label, icon: c.icon, keywords: c.keywords,
      primary: c.id === "clear-history" ? "clear" : c.scope ? "filter" : "open",
      scope: c.scope, disabled: c.disabled,
    })) },
    { kind: "preferences", search: () => Object.entries(data.preferences).map(([id, label]) => ({
      kind: "preferences", id, title: label, subtitle: t("Pengaturan", "Preferences"),
      keywords: id + " " + (PREFERENCE_KEYWORDS[id] ?? ""),
    })) },
    { kind: "ssh", search: () => connections(true) },
    { kind: "vpn", search: () => connections(false) },
    { kind: "local", search: () => data.terms.map(tab => ({
      kind: "local", id: String(tab.key), title: tab.name || "Terminal", subtitle: tab.id ? "SSH" : t("Terminal lokal", "Local terminal"),
      actions: tab.transfer || tab.proxyAgent ? [] : ["new"],
    })) },
    { kind: "agent", search: () => agentProfiles.value.map(p => {
      const thread = data.threads.find(th => th.profile.id === p.id && data.running.includes(th.id)) ??
        data.threads.find(th => th.profile.id === p.id);
      const online = !!thread && data.running.includes(thread.id);
      const status = online ? t("Aktif", "Running") : isSignedOut(p) ? t("Belum masuk", "Signed out") : t("Siap", "Idle");
      const actions: Operation[] = [];
      if (thread) actions.push("resume");
      if (!isSignedOut(p)) actions.push("new");
      if (thread?.cwd || p.cwd) actions.push("workspace");
      return {
        kind: "agent", id: p.id, title: p.name, subtitle: ["AI Agent", p.defaultModel].filter(Boolean).join(" · "),
        actions, status, online, preview: {
          [t("Penyedia", "Provider")]: catalog.find(c => c.command === p.command)?.name,
          Model: p.defaultModel, Status: status, Workspace: thread?.cwd || p.cwd,
          [t("Sesi", "Session")]: thread?.title,
        },
      };
    }) },
    { kind: "threads", search: () => data.threads.map(th => ({
      kind: "threads", id: th.id, title: th.title, subtitle: [th.profile.name, th.repo || th.cwd].filter(Boolean).join(" · "),
      keywords: [th.profile.name, th.orchestrator?.name, th.delegatedTitle, th.repo, th.cwd].join(" "),
      actions: th.cwd ? ["workspace"] : [], online: data.running.includes(th.id),
      status: data.running.includes(th.id) ? t("Aktif", "Running") : undefined,
    })) },
    { kind: "snippets", search: () => snippets.value.map(s => ({
      kind: "snippets", id: s.id, title: s.name, subtitle: s.tag || "Snippet", actions: ["copy", "edit", "run"],
    })) },
    { kind: "vault", search: () => vault.value.map(v => ({
      kind: "vault", id: v.id, title: v.name, subtitle: v.kind, actions: ["edit"],
    })) },
    { kind: "keys", search: () => keys.value.map(k => ({
      kind: "keys", id: k.path, title: k.label || k.path.split(/[\\/]/).pop()!, subtitle: k.fingerprint, actions: ["edit"],
    })) },
    { kind: "orchestrators", search: () => orchestratorRows.value.map(({ orchestrator, coordinator, workers }) => ({
      kind: "orchestrators", id: orchestrator.id, title: orchestrator.name,
      subtitle: [coordinator?.name, ...workers.map(w => w.name)].filter(Boolean).join(" · "),
    })) },
    { kind: "proxy", search: () => proxies.value.map(({ url, endpoint: e }) => ({
      kind: "proxy", id: url, title: e.host + ":" + e.port, subtitle: e.protocol, keywords: url,
    })) },
    { kind: "logs", search: () => {
      if (!loadLogs()) return [];
      const profiles = data.profiles;
      return invoke<ActivityLogRow[]>("activity_log_list").then(rows =>
        activityLogEntries(rows, [], profiles, true).reverse().map(row => ({
          kind: "logs" as const, id: row.key, title: row.text || row.label, subtitle: row.label, keywords: row.level,
        })));
    } },
  ];
}
