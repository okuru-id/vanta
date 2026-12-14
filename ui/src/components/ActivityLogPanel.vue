<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { ScrollText, Trash2 } from "@lucide/vue";
import { toast } from "vue-sonner";
import { invoke, type ActivityLogRow, type ConnectionLogLine, type LogLevel } from "@/lib/activityIpc";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import { Badge } from "@/components/ui/badge";
import { Table, TableBody, TableCaption, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { activityLogEntries, sourceName } from "@/lib/activityLogEntries";
import { useSearchTarget } from "@/lib/global-search/target";
import type { SearchTarget } from "@/lib/global-search/types";
import type { Profile } from "@/types";

const props = defineProps<{ profileId?: string; query: string; target?: SearchTarget; profiles: Profile[]; connectionLogs: ConnectionLogLine[] }>();
const emit = defineEmits<{ clear: []; handled: [] }>();
const events = ref<ActivityLogRow[]>([]);
const loading = ref(true);
const storageError = ref(false);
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
  info: "text-muted-foreground",
  warning: "bg-warning/10 text-warning",
  error: "bg-destructive/10 text-destructive",
  anomaly: "bg-violet-500/10 text-violet-700 dark:text-violet-300",
};
const entries = computed(() => activityLogEntries(events.value, props.connectionLogs, props.profiles)
  .filter(row => !props.profileId || row.profileId === props.profileId));
const sources = computed(() => [...new Set(entries.value.map(row => row.source))].sort());
const connections = computed(() => {
  const ids = new Set(entries.value.map(row => row.profileId));
  return props.profiles.filter(profile => ids.has(profile.id));
});
const visible = computed(() => {
  const search = props.query.trim().toLocaleLowerCase();
  return entries.value.filter(row =>
    (level.value === "all" || level.value === row.level)
    && (source.value === "all" || source.value === row.source)
    && (connection.value === "all" || connection.value === row.profileId)
    && (!search || `${row.label} ${row.text}`.toLocaleLowerCase().includes(search))
  );
});
const { highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  if (storageError.value) return;
  const row = entries.value.find(entry => entry.key === target.id);
  if (!row) return -1;
  if (level.value !== "all" && level.value !== row.level) level.value = "all";
  if (source.value !== "all" && source.value !== row.source) source.value = "all";
  if (connection.value !== "all" && connection.value !== row.profileId) connection.value = "all";
  return visible.value.indexOf(row);
}, { root: () => logEl.value, ready: () => !loading.value });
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
  <section class="grid min-w-0 gap-5">
    <WorkspacePagePanel v-if="!profileId" :title="t('Log aktivitas', 'Activity log')"
      :description="t('Periksa aktivitas Vanta dan riwayat koneksi.', 'Review Vanta activity and connection history.')">
      <div><ScrollText aria-hidden="true" /><dt>{{ t("Entri", "Entries") }}</dt><dd>{{ entries.length }}</dd></div>
    </WorkspacePagePanel>
    <div class="workspace-actions">
      <h3 v-if="profileId" class="mr-auto text-sm font-semibold">{{ t("Log koneksi", "Connection log") }}</h3>
      <Select v-model="level">
        <SelectTrigger :aria-label="t('Filter level log', 'Filter log level')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("Semua level", "All levels") }}</SelectItem>
          <SelectItem v-for="(label, value) in levels" :key="value" :value="value">{{ label() }}</SelectItem>
        </SelectContent>
      </Select>
      <Select v-if="!profileId" v-model="source">
        <SelectTrigger :aria-label="t('Filter sumber log', 'Filter log source')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("Semua sumber", "All sources") }}</SelectItem>
          <SelectItem v-for="item in sources" :key="item" :value="item">{{ sourceName(item) }}</SelectItem>
        </SelectContent>
      </Select>
      <Select v-if="!profileId && connections.length" v-model="connection">
        <SelectTrigger :aria-label="t('Filter koneksi log', 'Filter logs by connection')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("Semua koneksi", "All connections") }}</SelectItem>
          <SelectItem v-for="item in connections" :key="item.id" :value="item.id">{{ item.name }}</SelectItem>
        </SelectContent>
      </Select>
      <Button variant="outline" class="ms-auto" :disabled="!entries.length" @click="clearLogs">
        <Trash2 />{{ t("Bersihkan", "Clear") }}
      </Button>
    </div>
    <p v-if="storageError" role="status" class="text-sm text-destructive">
      {{ t("Penyimpanan riwayat log tidak dapat diakses.", "Log history storage is unavailable.") }}
    </p>
    <div class="workspace-table">
      <div ref="logEl" class="log-table-scroll overflow-auto"
        :class="profileId ? 'h-72' : 'h-[clamp(18rem,60dvh,48rem)]'" tabindex="0"
        :aria-label="profileId ? t('Log koneksi', 'Connection log') : t('Log aktivitas', 'Activity log')">
        <Table>
          <TableCaption class="sr-only">{{ profileId ? t("Log koneksi", "Connection log") : t("Log aktivitas", "Activity log") }}</TableCaption>
          <TableHeader class="sticky top-0 z-10">
            <TableRow>
              <TableHead scope="col">{{ t("Waktu", "Time") }}</TableHead>
              <TableHead scope="col">Level</TableHead>
              <TableHead scope="col">{{ t("Sumber", "Source") }}</TableHead>
              <TableHead scope="col" class="w-full">{{ t("Pesan", "Message") }}</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            <TableEmpty v-if="!visible.length" :colspan="4" class="text-center whitespace-normal text-muted-foreground">
              <span role="status">{{ loading ? t("Memuat log…", "Loading logs…") : entries.length ? t("Tidak ada log yang cocok.", "No matching logs.") : t("Belum ada log.", "No logs yet.") }}</span>
            </TableEmpty>
            <TableRow v-for="row in visible" :key="row.key" :data-search-destination="highlighted === row.key || undefined"
              :tabindex="highlighted === row.key ? -1 : undefined" :class="highlighted === row.key && 'bg-accent/50'">
              <TableCell class="text-xs text-muted-foreground tabular-nums">{{ clock.format(row.time) }}</TableCell>
              <TableCell><Badge variant="outline" :class="levelColor[row.level]">{{ levels[row.level]() }}</Badge></TableCell>
              <TableCell class="max-w-40 truncate text-xs text-muted-foreground" :title="row.label">{{ row.label }}</TableCell>
              <TableCell class="min-w-48 text-xs break-words whitespace-pre-wrap">
                {{ row.text }} <span v-if="row.count > 1" class="text-muted-foreground">×{{ row.count }}</span>
              </TableCell>
            </TableRow>
          </TableBody>
        </Table>
      </div>
    </div>
  </section>
</template>

<style scoped>
.log-table-scroll :deep([data-slot=table-container]) { overflow: visible; }
</style>
