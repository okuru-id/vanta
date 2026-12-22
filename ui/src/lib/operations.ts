import type { Ref } from "vue";
import { answer, confirm, question } from "@/lib/confirm";
import { locked } from "@/lib/master";
import { t } from "@/lib/i18n";
import { fontSize, mode, setFontSize, setMode, type Mode, type FontSize } from "@/lib/theme";
import { termConfig, TERMINAL_FONT_SIZES } from "@/lib/terminal";
import { newTab, panes, paneSessions, splitPane, type TermTab } from "@/lib/split";

export const terminalBuffers = new Map<number, {
  directoryUri?: string;
  read: (lines: number) => string;
  send: (command: string) => Promise<void>;
}>();

type Settings = {
  mode: Mode;
  font_size: FontSize;
  terminal_font_size: number;
  task_notifications: boolean;
  task_sound: boolean;
};
type Params = Partial<Settings> & {
  tab?: number; pane?: number; name?: string; direction?: string; lines?: number; command?: string;
};
export type Operation = { tool: string; params: Params; server?: unknown; expires: number };
export type OperationContext = {
  current: Ref<number>;
  notifications: Ref<boolean>;
  sound: Ref<boolean>;
};

function operationTitle(tool: string) {
  const labels: Record<string, string> = {
    terminal_read: t("Bagikan output terminal dengan Agent?", "Share terminal output with the agent?"),
    terminal_command: t("Kirim perintah ke terminal lokal?", "Send command to the local terminal?"),
    ssh_command: t("Kirim perintah ke sesi SSH?", "Send command to the SSH session?"),
    terminal_open: t("Buka terminal lokal?", "Open local terminal?"),
    terminal_split: t("Bagi panel terminal?", "Split terminal pane?"),
    terminal_rename: t("Ganti nama terminal?", "Rename terminal?"),
    terminal_close: t("Tutup terminal dan semua panelnya?", "Close terminal and all its panes?"),
    settings_set: t("Ubah pengaturan aplikasi?", "Change application settings?"),
    database_query: t("Jalankan SQL dan bagikan hasilnya?", "Run SQL and share its results?"),
    database_connect: t("Uji koneksi SQLite?", "Test SQLite connection?"),
    tunnel_open: t("Buka tunnel SSH lokal?", "Open local SSH tunnel?"),
    tunnel_close: t("Tutup tunnel SSH?", "Close SSH tunnel?"),
    sftp_upload: t("Unggah ke server? File bisa tertimpa.", "Upload to server? Files may be overwritten."),
    sftp_download: t("Unduh dari server? File bisa tertimpa.", "Download from server? Files may be overwritten."),
    sftp_delete: t("Hapus file atau folder di server?", "Delete file or directory on server?"),
    sftp_rename: t("Pindahkan atau ubah nama di server?", "Move or rename on server?"),
    sftp_mkdir: t("Buat direktori di server?", "Create directory on server?"),
    sftp_list: t("Bagikan daftar file server dengan Agent?", "Share server file list with agent?"),
  };
  return labels[tool] ?? t("Izinkan tindakan Agent?", "Allow agent action?");
}

export async function approveOperation({ tool, params, server, expires }: Operation) {
  const remaining = Math.min(40000, expires - Date.now());
  if (locked.value || question.value || !(remaining > 0)) throw new Error("Vanta tidak siap menerima permintaan.");
  const approval = confirm({
    title: operationTitle(tool),
    description: JSON.stringify({ tool, ...params, server }, null, 2).replace(/[\u202a-\u202e\u2066-\u2069]/g, c => "\\u" + c.charCodeAt(0).toString(16)),
    action: t("Izinkan sekali", "Allow once"),
    destructive: ["terminal_command", "ssh_command", "terminal_close", "sftp_delete", "sftp_upload", "sftp_download"].includes(tool) || (tool === "database_query" && "write" in params && !!params.write),
  });
  const current = question.value;
  const timer = setTimeout(() => { if (question.value === current) answer(false); }, remaining);
  const allowed = await approval;
  clearTimeout(timer);
  if (!allowed || locked.value || Date.now() >= expires) throw new Error("Operasi dibatalkan.");
  return "approved";
}

export async function runOperation(request: Operation, tabs: TermTab[], close: (key: number) => void, context: OperationContext) {
  const { tool, params } = request;
  const settings = (): Settings => ({
    mode: mode.value, font_size: fontSize.value, terminal_font_size: termConfig.fontSize,
    task_notifications: context.notifications.value, task_sound: context.sound.value,
  });
  if (tool === "settings_get") return settings();
  if (tool === "settings_set") {
    const size = params.terminal_font_size;
    if (size !== undefined && !TERMINAL_FONT_SIZES.includes(size)) throw new Error("Ukuran valid: " + TERMINAL_FONT_SIZES.join(", "));
    await approveOperation(request);
    if (params.mode) setMode(params.mode);
    if (params.font_size) setFontSize(params.font_size);
    if (size !== undefined) termConfig.fontSize = size;
    if (params.task_notifications !== undefined) context.notifications.value = params.task_notifications;
    if (params.task_sound !== undefined) context.sound.value = params.task_sound;
    return settings();
  }
  const eligible = (tab: TermTab) => !tab.transfer && !tab.proxyAgent && !tab.ubuntuUpgrade;
  const summary = (tab: TermTab) => ({
    tab: tab.key, name: tab.name, ssh: tab.id || null, selected: tab.key === context.current.value,
    pane: tab.pane, panes: panes(tab.root).map(pane => ({ pane, session: paneSessions.get(pane) ?? null })),
  });
  if (tool === "terminal_list") return tabs.filter(eligible).map(summary);
  if (tool === "terminal_open") {
    await approveOperation(request);
    const tab = newTab("", params.name?.trim() || "Terminal");
    tabs.push(tab);
    return summary(tab);
  }
  const tab = tabs.find(item => item.key === params.tab && eligible(item));
  if (!tab) throw new Error("Tab tidak tersedia.");
  const pane = params.pane ?? tab.pane;
  if (!panes(tab.root).includes(pane)) throw new Error("Panel tidak tersedia.");
  if ((tool === "ssh_command" && !tab.id) || (tool === "terminal_command" && tab.id)) throw new Error("Jenis sesi tidak cocok.");
  const target = summary(tab);
  const buffer = terminalBuffers.get(pane);
  await approveOperation({ ...request, server: target });
  if (!tabs.includes(tab) || JSON.stringify(target) !== JSON.stringify(summary(tab))) throw new Error("Sesi sudah berubah.");
  switch (tool) {
    case "terminal_close":
      close(tab.key);
      return { closed: true };
    case "terminal_rename":
      tab.name = params.name!.trim();
      return summary(tab);
    case "terminal_split":
      await splitPane(tab, params.direction !== "down");
      return summary(tab);
    case "terminal_read":
    case "ssh_command":
    case "terminal_command":
      if (!buffer || buffer !== terminalBuffers.get(pane)) throw new Error("Sesi tidak aktif.");
      if (tool === "terminal_read") return { pane, output: buffer.read(params.lines ?? 50) };
      await buffer.send(params.command!);
      return { pane, sent: true };
    default: throw new Error("Operasi tidak dikenal.");
  }
}
