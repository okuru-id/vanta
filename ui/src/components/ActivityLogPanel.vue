<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Trash2 } from "@lucide/vue";
import { toast } from "vue-sonner";
import { invoke, type ActivityLogRow, type ConnectionLogLine, type LogLevel } from "@/lib/activityIpc";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { KINDS, type Kind, type Profile } from "@/types";

const props = defineProps<{ profileId?: string; profiles: Profile[]; connectionLogs: ConnectionLogLine[] }>();
const emit = defineEmits<{ clear: [] }>();
const events = ref<ActivityLogRow[]>([]);
const loading = ref(true);
const storageError = ref(false);
const query = ref("");
const level = ref<"all" | LogLevel>("all");
const source = ref("all");
const connection = ref("all");
const logEl = ref<HTMLElement | null>(null);

const levels = {
  info: () => t("Info", "Info"),
  warning: () => t("Peringatan", "Warning"),
  error: () => t("Error", "Error"),
  anomaly: () => t("Anomali", "Anomaly"),
};
const levelColor = {
  info: "text-zinc-300",
  warning: "text-amber-300",
  error: "text-red-300",
  anomaly: "text-violet-300",
};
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
const sourceName = (value: string) => sourceNames.value[value] ?? value;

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

const profilesById = computed(() => new Map(props.profiles.map(profile => [profile.id, profile.name])));
const entries = computed(() => [
  ...events.value.map(row => ({
    key: `event-${row.id}`,
    ...row,
    label: profilesById.value.get(row.profileId) ?? sourceName(row.source),
    text: [actionName(row.action), detailName(row.detail)].filter(Boolean).join(" · "),
  })),
  ...props.connectionLogs.map((row, i) => ({
    key: `connection-${row.time}-${i}`,
    time: row.time,
    level: rawLevel(row.line),
    profileId: row.id,
    source: row.kind === "update" ? "update" : "vpn",
    label: profilesById.value.get(row.id) ?? KINDS[row.kind as Kind]?.label ?? sourceName(row.kind),
    text: row.line,
    count: 1,
  })),
].filter(row => !props.profileId || row.profileId === props.profileId).sort((a, b) => a.time - b.time));

const sources = computed(() => [...new Set(entries.value.map(row => row.source))].sort());
const connections = computed(() => {
  const ids = new Set(entries.value.map(row => row.profileId));
  return props.profiles.filter(profile => ids.has(profile.id));
});
const visible = computed(() => {
  const search = query.value.trim().toLocaleLowerCase();
  return entries.value.filter(row =>
    (level.value === "all" || level.value === row.level)
    && (source.value === "all" || source.value === row.source)
    && (connection.value === "all" || connection.value === row.profileId)
    && (!search || `${row.label} ${row.text}`.toLocaleLowerCase().includes(search))
  );
});
watch(sources, current => {
  if (source.value !== "all" && !current.includes(source.value)) source.value = "all";
});
watch(connections, current => {
  if (connection.value !== "all" && !current.some(profile => profile.id === connection.value)) connection.value = "all";
});

const clock = new Intl.DateTimeFormat(undefined, { dateStyle: "short", timeStyle: "medium" });
watch(visible, async () => {
  const element = logEl.value;
  if (!element || element.scrollHeight - element.scrollTop - element.clientHeight > 36) return;
  await nextTick();
  element.scrollTop = element.scrollHeight;
});

let disposed = false;
let refreshing = false;
let dirty = false;
let timer: number | undefined;
async function refresh() {
  clearTimeout(timer);
  timer = undefined;
  if (disposed || refreshing) return;
  dirty = false;
  refreshing = true;
  try {
    const rows = await invoke<ActivityLogRow[]>("activity_log_list");
    if (!disposed) {
      events.value = rows;
      storageError.value = false;
    }
  } catch {
    if (!disposed) storageError.value = true;
  } finally {
    loading.value = false;
    refreshing = false;
    if (dirty) scheduleRefresh();
  }
}

function scheduleRefresh() {
  dirty = true;
  if (!disposed && !refreshing && timer === undefined) timer = window.setTimeout(refresh, 180);
}

const listeners = Promise.allSettled([
  listen("activity-log-changed", scheduleRefresh),
  listen("activity-log-storage-error", () => { storageError.value = true; }),
]);
void listeners.then(refresh);
onUnmounted(() => {
  disposed = true;
  clearTimeout(timer);
  void listeners.then(results => results.forEach(result => {
    if (result.status === "fulfilled") result.value();
  }));
});

async function clearLogs() {
  if (!await confirm({
    title: t("Hapus semua log?", "Clear all logs?"),
    description: t("Riwayat log yang tersimpan dan log koneksi pada sesi ini akan dihapus.", "Saved log history and connection logs from this session will be deleted."),
    action: t("Hapus log", "Clear logs"),
    destructive: true,
  })) return;
  try {
    await invoke("activity_log_clear");
    events.value = [];
    emit("clear");
    scheduleRefresh();
  } catch {
    toast.error(t("Gagal menghapus log.", "Could not clear logs."));
  }
}
</script>

<template>
  <section class="overflow-hidden rounded-[15px] border bg-card">
    <div class="flex flex-wrap items-center gap-2 border-b p-3">
      <h3 class="mr-auto text-sm font-semibold">{{ profileId ? t("Log koneksi", "Connection log") : t("Log aktivitas", "Activity log") }}</h3>
      <Input v-model="query" type="search" :aria-label="t('Cari log', 'Search logs')" :placeholder="t('Cari log…', 'Search logs…')" class="h-8 w-full sm:w-44" />
      <Select v-model="level">
        <SelectTrigger size="sm" :aria-label="t('Filter level log', 'Filter log level')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("Semua level", "All levels") }}</SelectItem>
          <SelectItem v-for="(label, value) in levels" :key="value" :value="value">{{ label() }}</SelectItem>
        </SelectContent>
      </Select>
      <Select v-if="!profileId" v-model="source">
        <SelectTrigger size="sm" :aria-label="t('Filter sumber log', 'Filter log source')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("Semua sumber", "All sources") }}</SelectItem>
          <SelectItem v-for="item in sources" :key="item" :value="item">{{ sourceName(item) }}</SelectItem>
        </SelectContent>
      </Select>
      <Select v-if="!profileId && connections.length" v-model="connection">
        <SelectTrigger size="sm" :aria-label="t('Filter koneksi log', 'Filter logs by connection')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("Semua koneksi", "All connections") }}</SelectItem>
          <SelectItem v-for="item in connections" :key="item.id" :value="item.id">{{ item.name }}</SelectItem>
        </SelectContent>
      </Select>
      <Button size="sm" variant="ghost" :disabled="!entries.length" @click="clearLogs">
        <Trash2 />{{ t("Bersihkan", "Clear") }}
      </Button>
    </div>
    <p v-if="storageError" role="status" class="border-b px-4 py-2 text-sm text-destructive">
      {{ t("Penyimpanan riwayat log tidak dapat diakses.", "Log history storage is unavailable.") }}
    </p>
    <div ref="logEl" class="overflow-auto bg-[#080d18] p-4 font-mono text-xs leading-relaxed text-zinc-200" :class="profileId ? 'h-72' : 'h-[clamp(18rem,60dvh,48rem)]'">
      <p v-if="!visible.length" class="italic text-zinc-400">
        {{ loading ? t("Memuat log…", "Loading logs…") : entries.length ? t("Tidak ada log yang cocok.", "No matching logs.") : t("Belum ada log.", "No logs yet.") }}
      </p>
      <div v-for="row in visible" :key="row.key" class="flex flex-wrap gap-x-2 border-b border-white/5 py-1.5 sm:flex-nowrap">
        <time class="shrink-0 text-zinc-400">{{ clock.format(row.time) }}</time>
        <span class="shrink-0" :class="levelColor[row.level]">{{ levels[row.level]() }}</span>
        <span class="shrink-0 text-[#baf47f]">[{{ row.label }}]</span>
        <span class="min-w-0 break-words whitespace-pre-wrap">{{ row.text }}</span>
        <span v-if="row.count > 1" class="shrink-0 text-zinc-400">×{{ row.count }}</span>
      </div>
    </div>
  </section>
</template>
