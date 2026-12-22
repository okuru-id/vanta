<script setup lang="ts">
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import {
  Archive, Brain, Braces, ChartNoAxesColumn, Download, FileCode, Files, Layers,
  MessageSquare, Minimize2, Puzzle, SlidersHorizontal, SquareTerminal, Wrench,
} from "@lucide/vue";
import AppTooltip from "./AppTooltip.vue";
import AgentCodeBlock from "./AgentCodeBlock.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Table, TableBody, TableCell, TableRow } from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { lang, t } from "@/lib/i18n";
import { contextBreakdown, type ContextKind, type ContextPoint, type SessionContext } from "@/lib/sessionContext";
import { formatTokens, fullTokens, type ContextUsage } from "@/lib/tokenUsage";

const props = defineProps<{
  agent: string;
  model?: string;
  usage?: ContextUsage;
  stats: SessionContext;
  busy: boolean;
  compactAvailable: boolean;
  compactDisabled: boolean;
}>();
defineEmits<{ close: []; compact: [] }>();

const raw = ref(false);
const saving = ref(false);
const full = (n: number) => fullTokens(n, lang.value);
const short = (n: number) => formatTokens(n, lang.value);
const percentage = (ratio: number, digits = 1) => new Intl.NumberFormat(lang.value, {
  style: "percent", maximumFractionDigits: digits,
}).format(ratio);
const used = computed(() => props.usage?.used);
const size = computed(() => props.usage?.size || undefined);
const ratio = computed(() => used.value != null && size.value ? used.value / size.value : null);
const kinds = computed(() => ({
  shell: { label: "Shell", icon: SquareTerminal, color: "var(--success)" },
  files: { label: t("Berkas", "Files"), icon: Files, color: "var(--context-blue)" },
  thinking: { label: t("Penalaran", "Thinking"), icon: Brain, color: "var(--warning)" },
  history: { label: t("Riwayat sebelumnya", "Prior history"), icon: Archive, color: "var(--context-teal)" },
  messages: { label: t("Pesan", "Messages"), icon: MessageSquare, color: "var(--context-violet)" },
  tools: { label: t("Alat lain", "Other tools"), icon: Wrench, color: "var(--context-orange)" },
  instructions: { label: t("Instruksi Vanta", "Vanta instructions"), icon: SlidersHorizontal, color: "var(--context-pink)" },
  skills: { label: "Skills", icon: Puzzle, color: "var(--context-teal)" },
  rules: { label: "AGENTS.md", icon: FileCode, color: "var(--context-orange)" },
  unknown: { label: t("Tidak terperinci", "Unattributed"), icon: Layers, color: "var(--muted-foreground)" },
}));
const breakdown = computed(() => contextBreakdown(props.stats.characters, used.value));
const rows = computed(() => {
  const total = breakdown.value.reduce((sum, row) => sum + row.tokens, 0);
  return breakdown.value.map(({ kind, tokens }) => {
    const share = tokens / total;
    return {
      kind, tokens, share, ...kinds.value[kind],
      percent: share < 0.001 ? "<" + percentage(0.001) : percentage(share),
    };
  });
});
const setup = new Set<ContextKind>(["instructions", "skills", "rules"]);
const groups = computed(() => [
  { label: t("Sesi", "Session"), rows: rows.value.filter(row => !setup.has(row.kind) && row.kind !== "unknown") },
  { label: t("Konfigurasi & aturan", "Setup & rules"), rows: rows.value.filter(row => setup.has(row.kind)) },
].filter(group => group.rows.length).map(group => ({
  ...group, total: group.rows.reduce((sum, row) => sum + row.tokens, 0),
})));
const unknown = computed(() => rows.value.find(row => row.kind === "unknown"));
const tiles = computed(() => rows.value.filter(row => row.kind !== "unknown").slice(0, 5));
const columns = computed(() => tiles.value.slice(0, 4).map((row, i) => {
  const share = row.share + (i === 3 ? tiles.value[4]?.share ?? 0 : 0);
  return `minmax(7rem, ${1 + share * 12}fr)`;
}).join(" "));
function turnLabel(p: ContextPoint) {
  const usage = p.usage;
  return [
    t(`Giliran #${p.turn}`, `Turn #${p.turn}`),
    p.used != null && `${t("Konteks", "Context")}  ${full(p.used)}`,
    p.added != null && `${t("Perubahan", "Change")}  ${p.added > 0 ? "+" : ""}${full(p.added)}`,
    usage?.input != null && `Input  ${full(usage.input)}`,
    usage?.output != null && `Output  ${full(usage.output)}`,
    usage?.thought != null && `${t("Penalaran", "Thinking")}  ${full(usage.thought)}`,
    usage?.cacheRead != null && `${t("Baca cache", "Cache read")}  ${full(usage.cacheRead)}`,
    usage?.cacheWrite != null && `${t("Tulis cache", "Cache write")}  ${full(usage.cacheWrite)}`,
  ].filter(Boolean).join("\n");
}
const metrics = computed(() => [
  { key: "added", label: t("Perubahan", "Added"), value: (p: ContextPoint) => p.added },
  { key: "total", label: "Total", value: (p: ContextPoint) => p.used },
  { key: "cache", label: "Cache", value: (p: ContextPoint) => p.usage?.cacheRead },
].map(metric => {
  const points = props.stats.points.slice(-40).map(point => {
    const value = metric.value(point);
    const label = value == null ? "—" : (metric.key === "added" && value > 0 ? "+" : "") + full(value);
    const color = value != null && value < 0 ? "var(--destructive)"
      : metric.key === "cache" ? "var(--context-teal)" : kinds.value[point.dominant ?? "unknown"].color;
    return { turn: point.turn, label, value, color, point };
  });
  const values = points.flatMap(p => p.value == null ? [] : [p.value]);
  return { ...metric, points, peak: Math.max(...values), max: Math.max(1, ...values.map(Math.abs)), available: values.length > 0 };
}));
const selectedMetric = ref("added");
const activeMetric = computed(() => metrics.value.find(m => m.available && m.key === selectedMetric.value)
  ?? metrics.value.find(m => m.available));
const json = computed(() => JSON.stringify({
  context: props.usage ?? null,
  turns: props.stats.turns,
  cacheHitRate: props.stats.cacheInput ? props.stats.cacheRead / props.stats.cacheInput : null,
  estimatedTokens: Object.fromEntries(breakdown.value.map(row => [row.kind, row.tokens])),
  recentTurns: props.stats.points,
}, null, 2));

async function download() {
  if (saving.value) return;
  saving.value = true;
  try {
    if (await invoke<boolean>("save_context_stats", { data: json.value })) {
      toast.success(t("Statistik konteks disimpan.", "Context statistics saved."));
    }
  } catch (e) {
    toast.error(e === "already_exists" ? t("Berkas sudah ada. Pilih nama lain.", "File exists. Choose a new name.")
      : t("Gagal menyimpan statistik konteks.", "Could not save context statistics."));
  } finally { saving.value = false; }
}
</script>

<template>
  <DialogHeader class="shrink-0 flex-row items-center justify-between gap-2 border-b px-4 py-3 pr-12 text-left sm:pl-6">
    <div class="min-w-0">
      <DialogTitle class="pr-0!">{{ t("Konteks sesi", "Session context") }}</DialogTitle>
      <DialogDescription class="mt-1 truncate">{{ agent }}<template v-if="model"> · {{ model }}</template></DialogDescription>
    </div>
    <div class="flex shrink-0 items-center gap-1">
      <Button variant="ghost" size="sm" :aria-pressed="raw" @click="raw = !raw">
        <component :is="raw ? ChartNoAxesColumn : Braces" data-icon="inline-start" />
        {{ raw ? t("Grafik", "Charts") : "Raw" }}
      </Button>
      <AppTooltip :text="t('Simpan statistik JSON', 'Save JSON statistics')">
        <Button size="icon-sm" variant="ghost" :aria-label="t('Simpan statistik JSON', 'Save JSON statistics')" :disabled="saving" @click="download">
          <Download />
        </Button>
      </AppTooltip>
    </div>
  </DialogHeader>

  <div :key="String(raw)" class="session-context min-h-0 overflow-y-auto overscroll-contain px-4 py-4 text-xs tabular-nums select-text sm:px-6">
    <AgentCodeBlock v-if="raw" lang="json" :code="json" :copy-text="json" />
    <div v-else class="flex flex-col gap-4">
      <section class="flex flex-col gap-2">
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
          <strong v-if="ratio !== null" class="flex items-center gap-2 text-xl" :class="{ 'text-warning': ratio >= .8 }">
            <span class="context-ring" :style="{ '--fill': Math.min(100, ratio * 100) + '%' }" aria-hidden="true" />
            {{ Math.floor(ratio * 100) }}%
          </strong>
          <span v-if="used != null || size" class="text-sm">
            {{ used != null ? full(used) : "—" }}<span v-if="size" class="text-muted-foreground"> / {{ full(size) }}</span> {{ t("token", "tokens") }}
          </span>
          <span v-else class="text-muted-foreground">{{ t("Agent belum melaporkan penggunaan konteks.", "The agent has not reported context usage yet.") }}</span>
          <span v-if="stats.cacheInput" class="text-muted-foreground">
            {{ t("Rasio cache", "Cache hit") }} <strong class="font-medium text-foreground">{{ percentage(stats.cacheRead / stats.cacheInput, 2) }}</strong>
          </span>
          <span v-if="used != null && size" class="text-muted-foreground sm:ml-auto">
            {{ t("Tersisa", "Remaining") }} <strong class="font-medium text-foreground">{{ full(Math.max(0, size - used)) }}</strong>
          </span>
        </div>
        <div v-if="ratio !== null" class="relative flex h-1.5 rounded-full bg-muted" aria-hidden="true">
          <div class="flex overflow-hidden rounded-full" :style="{ width: Math.min(100, ratio * 100) + '%' }">
            <span v-for="row in rows" :key="row.kind" :style="{ width: row.share * 100 + '%', background: row.color }" />
          </div>
          <span class="absolute -top-0.5 left-[80%] h-2.5 w-px bg-foreground/60" />
        </div>
      </section>

      <section v-if="tiles.length" class="flex flex-col gap-2">
        <div class="flex flex-wrap items-center gap-2">
          <h3 class="text-sm font-semibold">{{ t("Komposisi konteks", "Context used") }}</h3>
          <Badge variant="secondary">{{ t("Perkiraan", "Estimated") }}</Badge>
        </div>
        <div class="context-tiles grid gap-1" :style="{ '--columns': columns }" aria-hidden="true">
          <div v-for="row in tiles" :key="row.kind" class="context-tile" :style="{ '--tone': row.color }">
            <span class="flex min-w-0 items-center gap-1.5 font-medium">
              <component :is="row.icon" class="size-3.5 shrink-0" />
              <span class="truncate">{{ row.label }}</span>
            </span>
            <span class="flex flex-wrap items-baseline gap-x-1.5">
              <strong class="text-base">{{ row.percent }}</strong>
              <span class="text-muted-foreground">{{ short(row.tokens) }}</span>
            </span>
          </div>
        </div>
      </section>

      <Tabs v-if="activeMetric" :model-value="activeMetric.key" @update:model-value="selectedMetric = String($event)" class="flex flex-col gap-1.5">
        <div class="flex flex-wrap items-center justify-between gap-1">
          <h3 class="text-sm font-semibold">{{ t("Riwayat per giliran", "Usage over time") }}</h3>
          <TabsList class="h-8" :aria-label="t('Metrik per giliran', 'Metric per turn')">
            <TabsTrigger v-for="metric in metrics" :key="metric.key" :value="metric.key" :disabled="!metric.available">
              {{ metric.label }}
            </TabsTrigger>
          </TabsList>
        </div>
        <TabsContent v-for="metric in metrics" :key="metric.key" :value="metric.key">
          <div class="context-chart rounded-lg border px-3 pt-3 pb-2">
            <div class="flex h-14 items-end gap-0.5">
              <AppTooltip v-for="p in metric.points" :key="p.turn" :text="turnLabel(p.point)">
                <span class="flex h-full max-w-10 flex-1 items-end rounded-sm hover:bg-muted" :aria-label="'#' + p.turn + ' · ' + p.label" role="img">
                  <span class="w-full rounded-sm" :style="{ background: p.value == null ? 'var(--border)' : p.color,
                    height: 'max(2px,' + Math.abs(p.value ?? 0) / metric.max * 100 + '%)' }" />
                </span>
              </AppTooltip>
            </div>
            <div class="mt-1.5 flex justify-between gap-2 text-[11px] text-muted-foreground">
              <span>#{{ metric.points[0].turn }} · {{ metric.points[0].label }}</span>
              <span v-if="metric.points.length > 1">{{ t("Puncak", "Peak") }} {{ full(metric.peak) }}</span>
              <span v-if="metric.points.length > 1">#{{ metric.points.at(-1)?.turn }} · {{ metric.points.at(-1)?.label }}</span>
            </div>
          </div>
        </TabsContent>
      </Tabs>

      <section v-for="group in groups" :key="group.label" class="flex flex-col gap-1.5">
        <div class="flex items-baseline justify-between gap-2">
          <h3 class="text-sm font-semibold">{{ group.label }}</h3>
          <span class="text-muted-foreground">~{{ full(group.total) }}</span>
        </div>
        <div class="overflow-hidden rounded-lg border">
          <Table class="text-xs" :aria-label="group.label">
            <TableBody>
              <TableRow v-for="row in group.rows" :key="row.kind">
                <TableCell class="px-3 py-1.5 whitespace-normal">
                  <span class="flex items-center gap-2">
                    <component :is="row.icon" class="size-3.5 shrink-0" :style="{ color: row.color }" />{{ row.label }}
                  </span>
                </TableCell>
                <TableCell class="hidden w-36 sm:table-cell">
                  <div class="h-1 overflow-hidden rounded-full bg-muted" aria-hidden="true">
                    <div class="h-full min-w-px rounded-full" :style="{ width: row.share * 100 + '%', background: row.color }" />
                  </div>
                </TableCell>
                <TableCell class="w-20 py-1.5 text-right font-medium">{{ full(row.tokens) }}</TableCell>
                <TableCell class="w-16 py-1.5 pr-3 text-right text-muted-foreground">{{ row.percent }}</TableCell>
              </TableRow>
            </TableBody>
          </Table>
        </div>
      </section>
      <div v-if="unknown" class="flex items-center gap-2 px-3">
        <Layers class="size-3.5 text-muted-foreground" />{{ unknown.label }}
        <span class="ml-auto font-medium">{{ full(unknown.tokens) }}</span>
        <span class="w-14 text-right text-muted-foreground">{{ unknown.percent }}</span>
      </div>
      <p v-if="rows.length" class="leading-relaxed text-muted-foreground">
        {{ t("Perkiraan kategori memakai teks yang dikirim dan diterima Vanta, sekitar 4 karakter per token.", "Category estimates use text sent and received by Vanta, at about 4 characters per token.") }}
        {{ used == null ? t("Persentase dihitung dari perkiraan total teks.", "Percentages use the estimated text total.") : t("Persentase mengacu pada konteks yang terpakai.", "Percentages are relative to used context.") }}
      </p>
    </div>
  </div>

  <DialogFooter class="m-0! shrink-0 flex-row! flex-wrap items-center gap-2 px-4! py-3! sm:px-6!">
    <p v-if="compactAvailable" class="mr-auto min-w-0 basis-full text-xs leading-relaxed text-muted-foreground sm:flex-1">
      {{ busy ? t("Tunggu respons selesai untuk meringkas konteks.", "Wait for the response to finish before compacting.")
        : t("Kirim /compact untuk merangkum pesan lama. Riwayat chat tetap tersimpan.", "Send /compact to summarize older messages. Your visible chat history stays intact.") }}
    </p>
    <Button variant="outline" size="sm" @click="$emit('close')">{{ t("Tutup", "Close") }}</Button>
    <Button v-if="compactAvailable" size="sm" :disabled="compactDisabled" @click="$emit('compact')">
      <Minimize2 data-icon="inline-start" />{{ t("Ringkas konteks", "Compact context") }}
    </Button>
  </DialogFooter>
</template>

<style scoped>
.session-context {
  container-type: inline-size;
  --context-blue: color-mix(in oklch, var(--primary) 66%, var(--foreground));
  --context-teal: color-mix(in oklab, var(--success), var(--context-blue));
  --context-violet: color-mix(in oklab, #9673eb 78%, var(--foreground));
  --context-pink: color-mix(in oklab, #dd7dba 74%, var(--foreground));
  --context-orange: color-mix(in oklab, var(--warning), var(--destructive));
}
.context-ring {
  width: 1.1rem;
  aspect-ratio: 1;
  border-radius: 50%;
  background: conic-gradient(var(--primary) var(--fill), var(--muted) 0);
  mask: radial-gradient(closest-side, transparent 70%, black 74%);
}
.context-tiles {
  grid-template-columns: var(--columns);
}
.context-tile {
  display: flex;
  min-width: 0;
  flex-direction: column;
  justify-content: space-between;
  gap: 1rem;
  border: 1px solid color-mix(in oklab, var(--tone) 34%, var(--border));
  border-radius: .5rem;
  padding: .65rem .75rem;
  background: linear-gradient(to bottom, color-mix(in oklab, var(--tone) 19%, var(--card)), color-mix(in oklab, var(--tone) 9%, var(--card)));
}
.context-tiles:has(:nth-child(5)) .context-tile:nth-child(-n+3) { grid-row: span 2; }
.context-tiles:has(:nth-child(5)) .context-tile:nth-child(n+4) { gap: 0; padding-block: .25rem; }
@container (max-width: 34rem) {
  .context-tiles { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .context-tiles:has(:nth-child(5)) .context-tile:nth-child(-n+3) { grid-row: auto; }
  .context-tiles .context-tile:last-child:nth-child(odd) { grid-column: 1 / -1; }
  .context-tiles .context-tile { gap: .125rem; padding-block: .375rem; }
}
.context-chart {
  background-image: radial-gradient(circle, color-mix(in oklab, var(--muted-foreground) 12%, transparent) 1px, transparent 1px);
  background-size: 9px 9px;
}
</style>
