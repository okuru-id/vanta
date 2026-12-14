import { computed } from "vue";
import type { ActivityLogRow, ConnectionLogLine, LogLevel } from "@/lib/activityIpc";
import { t } from "@/lib/i18n";
import { KINDS, type Kind, type Profile } from "@/types";

const sourceNames = computed<Record<string, string>>(() => ({
  app: "Vanta",
  connections: t("Koneksi", "Connections"),
  vpn: "VPN",
  ssh: "SSH",
  terminal: "Terminal",
  proxy: "Proxy",
  snippets: "Snippets",
  files: t("File", "Files"),
  agent: "Agent",
  tasks: t("Tugas", "Tasks"),
  browser: "Browser",
  vault: "Vault",
  settings: t("Pengaturan", "Settings"),
  security: t("Keamanan", "Security"),
  appearance: t("Tampilan", "Appearance"),
  update: t("Pembaruan", "Update"),
  ui: "UI",
  mcp: "MCP",
}));
export const sourceName = (value: string) => sourceNames.value[value] ?? value;

const actionNames = computed<Record<string, string>>(() => ({
  started: t("Vanta dimulai", "Vanta started"),
  stopped: t("Vanta ditutup", "Vanta closed"),
  hidden_to_tray: t("Jendela disembunyikan ke tray", "Window hidden to tray"),
  previous_session_interrupted: t("Sesi sebelumnya berakhir tanpa catatan penutupan", "Previous session ended without a shutdown record"),
  log_queue_full: t("Antrean log mencapai kapasitas", "Log queue reached capacity"),
  panic: t("Panic pada proses Vanta", "Vanta process panic"),
  webview_setup_failed: t("WebView gagal disiapkan", "WebView setup failed"),
  menu_opened: t("Menu dibuka", "Menu opened"),
  snippet_sent: t("Snippet dikirim ke terminal", "Snippet sent to terminal"),
  snippets_changed: t("Snippets diperbarui", "Snippets updated"),
  vault_changed: t("Vault diperbarui", "Vault updated"),
  settings_changed: t("Pengaturan disimpan", "Settings saved"),
  connection_state: t("Status koneksi berubah", "Connection state changed"),
  provider_message: t("Pesan penyedia koneksi", "Connection provider message"),
  exception: t("Error JavaScript", "JavaScript error"),
  unhandled_rejection: t("Promise ditolak tanpa penanganan", "Unhandled promise rejection"),
  vue_error: t("Error komponen Vue", "Vue component error"),
  asset_error: t("Aset antarmuka gagal dimuat", "UI asset failed to load"),
  agent_exited: t("Proses agent berhenti tanpa permintaan", "Agent process exited unexpectedly"),
  ssh_wait: t("Sesi SSH berakhir", "SSH session ended"),
  scp_transfer: t("Transfer SCP", "SCP transfer"),
  proxy_agent_exit: t("Agent lewat proxy berhenti", "Proxy agent exited"),
}));
const actionName = (action: string) => actionNames.value[action] ?? action;

const detailNames = computed<Record<string, string>>(() => ({
  completed: t("Berhasil", "Completed"),
  failed: t("Gagal", "Failed"),
  authentication_failed: t("Autentikasi gagal", "Authentication failed"),
  host_key_failed: t("Verifikasi host key gagal", "Host key verification failed"),
  permission_denied: t("Akses ditolak", "Permission denied"),
  not_found: t("Tidak ditemukan", "Not found"),
  timed_out: t("Waktu habis", "Timed out"),
  unavailable: t("Tidak tersedia", "Unavailable"),
  connection_refused: t("Koneksi ditolak", "Connection refused"),
  resolve_failed: t("Alamat tidak dapat ditemukan", "Could not resolve address"),
  invalid: t("Input tidak valid", "Invalid input"),
  slow: t("Operasi lokal memakan waktu ≥ 2,5 detik", "Local operation took ≥ 2.5 seconds"),
  unexpected_exit: t("Sesi berakhir dengan kode 255", "Session exited with code 255"),
  locked: t("Vanta terkunci", "Vanta locked"),
  connection_failed: t("Koneksi gagal", "Connection failed"),
  connecting: t("Menghubungkan", "Connecting"),
  connected: t("Terhubung", "Connected"),
  reconnecting: t("Menghubungkan ulang", "Reconnecting"),
  disconnecting: t("Memutus koneksi", "Disconnecting"),
  disconnected: t("Koneksi terputus", "Disconnected"),
  provider_error: t("Penyedia melaporkan error", "Provider reported an error"),
  provider_warning: t("Penyedia melaporkan peringatan", "Provider reported a warning"),
  reference_error: "ReferenceError",
  syntax_error: "SyntaxError",
  range_error: "RangeError",
  type_error: "TypeError",
}));
const detailName = (detail: string) => detailNames.value[detail] ?? detail;

function rawLevel(line: string): LogLevel {
  if (/^(error|fatal)[ :]|permission denied|host key verification failed|connection refused|could not resolve|timed out/i.test(line)) return "error";
  return /^(warn|warning)[ :]/i.test(line) ? "warning" : "info";
}

export function activityLogEntries(events: ActivityLogRow[], logs: ConnectionLogLine[], profiles: Profile[], safe = false) {
  const profilesById = new Map(profiles.map(profile => [profile.id, profile.name]));
  return [
    ...events.map(row => ({
      key: `event-${row.id}`,
      ...row,
      label: profilesById.get(row.profileId) ?? (safe ? sourceNames.value[row.source] || "Vanta" : sourceName(row.source)),
      text: (safe ? [actionNames.value[row.action], detailNames.value[row.detail]] : [actionName(row.action), detailName(row.detail)]).filter(Boolean).join(" · "),
    })),
    ...(safe ? [] : logs).map((row, i) => ({
      key: `connection-${row.time}-${i}`,
      time: row.time,
      level: rawLevel(row.line),
      profileId: row.id,
      source: row.kind === "update" ? "update" : "vpn",
      label: profilesById.get(row.id) ?? KINDS[row.kind as Kind]?.label ?? sourceName(row.kind),
      text: row.line,
      count: 1,
    })),
  ].sort((a, b) => a.time - b.time);
}
