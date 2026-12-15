<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { AlertTriangle, ArrowDownToLine, Check, Copy, ScrollText, Search, Trash2 } from "@lucide/vue";
import { toast } from "vue-sonner";
import { invoke, type ActivityLogRow, type ConnectionLogLine, type LogLevel } from "@/lib/activityIpc";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { activityLogEntries, sourceName } from "@/lib/activityLogEntries";
import { useSearchTarget } from "@/lib/global-search/target";
import type { SearchTarget } from "@/lib/global-search/types";
import type { Profile } from "@/types";

const props = defineProps<{ profileId?: string; query?: string; target?: SearchTarget; profiles: Profile[]; connectionLogs: ConnectionLogLine[] }>();
const emit = defineEmits<{ clear: []; handled: [] }>();
const events = ref<ActivityLogRow[]>([]);
const loading = ref(true);
const storageError = ref(false);
const filterText = ref("");
const level = ref<"all" | LogLevel>("all");
const source = ref("all");
const connection = ref("all");
const logEl = ref<HTMLElement | null>(null);
const atBottom = ref(true);
const copied = ref(false);
let copyTimer: number | undefined;

const levels = {
  info: () => t("Info", "Info"),
  warning: () => t("Peringatan", "Warning"),
  error: () => t("Error", "Error"),
  anomaly: () => t("Anomali", "Anomaly"),
};
const levelTag: Record<LogLevel, string> = {
  info: "INFO",
  warning: "WARN",
  error: "ERROR",
  anomaly: "ANOMALY",
};
const levelTone: Record<LogLevel, string> = {
  info: "text-sky-600 dark:text-sky-400",
  warning: "text-warning",
  error: "text-destructive",
  anomaly: "text-violet-700 dark:text-violet-300",
};
const rowTone: Record<LogLevel, string> = {
  info: "border-l-transparent",
  warning: "border-l-warning bg-warning/[0.07]",
  error: "border-l-destructive bg-destructive/[0.07]",
  anomaly: "border-l-violet-500 bg-violet-500/[0.08]",
};

const entries = computed(() => activityLogEntries(events.value, props.connectionLogs, props.profiles)
  .filter(row => !props.profileId || row.profileId === props.profileId));
const errorCount = computed(() => entries.value.filter(row => row.level === "error" || row.level === "anomaly").length);
const sources = computed(() => [...new Set(entries.value.map(row => row.source))].sort());
const connections = computed(() => {
  const ids = new Set(entries.value.map(row => row.profileId));
  return props.profiles.filter(profile => ids.has(profile.id));
});
const activeSearch = computed(() => (filterText.value || props.query || "").trim().toLocaleLowerCase());
const matchesSearch = (row: { label: string; text: string }, q: string) =>
  !q || `${row.label} ${row.text}`.toLocaleLowerCase().includes(q);

const visible = computed(() => {
  const search = activeSearch.value;
  return entries.value.filter(row =>
    (level.value === "all" || level.value === row.level)
    && (source.value === "all" || source.value === row.source)
    && (connection.value === "all" || connection.value === row.profileId)
    && matchesSearch(row, search)
  );
});

const { highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  if (storageError.value) return;
  const row = entries.value.find(entry => entry.key === target.id);
  if (!row) return -1;
  if (level.value !== "all" && level.value !== row.level) level.value = "all";
  if (source.value !== "all" && source.value !== row.source) source.value = "all";
  if (connection.value !== "all" && connection.value !== row.profileId) connection.value = "all";
  if (filterText.value && !matchesSearch(row, filterText.value.trim().toLocaleLowerCase())) filterText.value = "";
  return visible.value.indexOf(row);
}, { root: () => logEl.value, ready: () => !loading.value });

watch(sources, current => {
  if (source.value !== "all" && !current.includes(source.value)) source.value = "all";
});
watch(connections, current => {
  if (connection.value !== "all" && !current.some(profile => profile.id === connection.value)) connection.value = "all";
});

function formatTimestamp(ms: number) {
  const d = new Date(ms);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function updateScrollState() {
  const el = logEl.value;
  if (!el) return;
  atBottom.value = el.scrollHeight - el.scrollTop - el.clientHeight <= 36;
}

function scrollToBottom() {
  const el = logEl.value;
  if (!el) return;
  el.scrollTop = el.scrollHeight;
  atBottom.value = true;
}

watch(visible, async () => {
  if (props.target || !atBottom.value) return;
  await nextTick();
  scrollToBottom();
});

async function copyLogs() {
  if (!visible.value.length) return;
  const lines = visible.value.map(row => {
    const repeat = row.count > 1 ? ` (×${row.count})` : "";
    return `${formatTimestamp(row.time)} ${levelTag[row.level].padEnd(7)} [${row.label}] ${row.text}${repeat}`;
  }).join("\n");
  try {
    await navigator.clipboard.writeText(lines);
    copied.value = true;
    clearTimeout(copyTimer);
    copyTimer = window.setTimeout(() => { copied.value = false; }, 1600);
  } catch {
    toast.error(t("Gagal menyalin log.", "Could not copy logs."));
  }
}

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
  clearTimeout(copyTimer);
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
  <section class="grid min-w-0 gap-4">
    <WorkspacePagePanel v-if="!profileId" :title="t('Log aktivitas', 'Activity log')"
      :description="t('Periksa aktivitas Vanta dan riwayat koneksi.', 'Review Vanta activity and connection history.')">
      <div><ScrollText aria-hidden="true" /><dt>{{ t("Entri", "Entries") }}</dt><dd>{{ entries.length }}</dd></div>
      <div v-if="errorCount"><AlertTriangle aria-hidden="true" /><dt>Error</dt><dd>{{ errorCount }}</dd></div>
    </WorkspacePagePanel>

    <div class="overflow-hidden rounded-[15px] border bg-card">
      <div class="flex flex-wrap items-center gap-2 border-b bg-muted/25 px-3 py-2">
        <h3 v-if="profileId" class="mr-1 text-sm font-semibold">{{ t("Log koneksi", "Connection log") }}</h3>
        <div class="relative min-w-44 flex-1 sm:max-w-64">
          <Search aria-hidden="true" class="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <Input
            v-model="filterText"
            type="search"
            class="h-8 pl-8 font-mono text-xs"
            :aria-label="t('Filter log', 'Filter logs')"
            :placeholder="t('Filter log…', 'Filter logs…')"
          />
        </div>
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

        <div class="ms-auto flex items-center gap-1.5">
          <span v-if="visible.length !== entries.length" class="px-1 font-mono text-[11px] text-muted-foreground tabular-nums">
            {{ visible.length }}/{{ entries.length }}
          </span>
          <Button v-if="!atBottom && visible.length" type="button" size="sm" variant="ghost" class="h-8 px-2 text-xs" @click="scrollToBottom">
            <ArrowDownToLine class="size-3.5" />{{ t("Terbaru", "Latest") }}
          </Button>
          <Button type="button" size="sm" variant="outline" class="h-8" :disabled="!visible.length" @click="copyLogs">
            <Check v-if="copied" class="size-3.5 text-success" />
            <Copy v-else class="size-3.5" />
            {{ copied ? t("Tersalin", "Copied") : t("Salin", "Copy") }}
          </Button>
          <Button type="button" size="sm" variant="outline" class="h-8" :disabled="!entries.length" @click="clearLogs">
            <Trash2 class="size-3.5" />{{ t("Bersihkan", "Clear") }}
          </Button>
        </div>
      </div>

      <p v-if="storageError" role="status" class="border-b bg-destructive/5 px-3.5 py-2 text-xs text-destructive">
        {{ t("Penyimpanan riwayat log tidak dapat diakses.", "Log history storage is unavailable.") }}
      </p>

      <div
        ref="logEl"
        role="log"
        aria-live="off"
        tabindex="0"
        :aria-label="profileId ? t('Log koneksi', 'Connection log') : t('Log aktivitas', 'Activity log')"
        class="select-text overflow-auto bg-background/55 py-2 font-mono text-xs leading-5 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset focus-visible:outline-none dark:bg-black/30"
        :class="profileId ? 'h-72' : 'h-[clamp(18rem,calc(100dvh-15rem),54rem)]'"
        @scroll.passive="updateScrollState"
      >
        <p v-if="!visible.length" role="status" class="px-3.5 py-8 text-center font-sans text-xs text-muted-foreground">
          {{ loading ? t("Memuat log…", "Loading logs…") : entries.length ? t("Tidak ada log yang cocok.", "No matching logs.") : t("Belum ada log.", "No logs yet.") }}
        </p>
        <div
          v-for="row in visible"
          :key="row.key"
          :data-search-destination="highlighted === row.key || undefined"
          :tabindex="highlighted === row.key ? -1 : undefined"
          class="flex flex-wrap items-baseline gap-x-2.5 border-l-2 px-3.5 py-0.5 transition-colors hover:bg-accent/35 focus-visible:outline-none sm:flex-nowrap"
          :class="[
            rowTone[row.level],
            highlighted === row.key && 'bg-accent/60 ring-1 ring-ring/50 ring-inset',
          ]"
        >
          <time class="shrink-0 text-[11px] text-muted-foreground tabular-nums" :datetime="new Date(row.time).toISOString()">{{ formatTimestamp(row.time) }} </time>
          <span class="w-[7ch] shrink-0 text-[11px] font-semibold" :class="levelTone[row.level]" :title="levels[row.level]()">{{ levelTag[row.level] }} </span>
          <span class="shrink-0 font-medium text-primary/90 dark:text-accent-foreground">[{{ row.label }}] </span>
          <span class="min-w-0 flex-1 break-words whitespace-pre-wrap text-foreground">{{ row.text }}<span v-if="row.count > 1" class="ml-1.5 rounded bg-muted px-1 py-px text-[10px] text-muted-foreground tabular-nums"> ×{{ row.count }}</span></span>
        </div>
      </div>
    </div>
  </section>
</template>
