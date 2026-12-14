<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Trash2 } from "@lucide/vue";
import { toast } from "vue-sonner";
import { invoke, type ActivityLogRow, type ConnectionLogLine, type LogLevel } from "@/lib/activityIpc";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { activityLogEntries, sourceName } from "@/lib/activityLogEntries";
import type { Profile } from "@/types";

const props = defineProps<{ profileId?: string; query: string; profiles: Profile[]; connectionLogs: ConnectionLogLine[] }>();
const emit = defineEmits<{ clear: [] }>();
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
  info: "text-zinc-300",
  warning: "text-amber-300",
  error: "text-red-300",
  anomaly: "text-violet-300",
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
