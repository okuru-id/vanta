<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, ref } from "vue";
import { Coins, RotateCcw } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { useDb } from "@/lib/db";
import { agentProfiles, type AgentThread } from "@/lib/agentThreads";
import { formatContext, formatTokens, fullTokens, resetTokenUsage, tokenTotals, usageByThread } from "@/lib/tokenUsage";
import { lang, t } from "@/lib/i18n";

const open = ref(false);
const confirmingReset = ref(false);
const threads = useDb<AgentThread[]>("vanta-agent-threads", []);
const totals = tokenTotals;
const compact = computed(() => formatTokens(totals.value.tokens, lang.value));
const hasData = computed(() => totals.value.threads > 0);
const hasTokens = computed(() => totals.value.tokens > 0);
const profileName = (id: string) => agentProfiles.value.find(p => p.id === id)?.name ?? id;
const profileOf = (id: string) => agentProfiles.value.find(p => p.id === id);

/** Satu baris per thread, urut pemakaian terbesar; judul diambil dari daftar thread. */
const rows = computed(() => {
  const byId = new Map(threads.value.map(thread => [thread.id, thread]));
  return usageByThread.value.map(row => {
    const thread = byId.get(row.id);
    const title = thread ? thread.title?.trim() || t("Thread tanpa judul", "Untitled thread") : t("Thread tidak tersedia", "Thread unavailable");
    const projectPath = thread?.repo || thread?.cwd || "";
    const project = projectPath.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || t("Project tidak tersedia", "Project unavailable");
    return { ...row, title, project, projectPath, active: !!thread && !thread.archivedAt };
  }).sort((a, b) => b.tokens - a.tokens);
});

const projects = computed(() => {
  const groups = new Map<string, { key: string; name: string; rows: typeof rows.value; tokens: number }>();
  for (const row of rows.value.filter(row => row.active)) {
    const key = row.projectPath || row.project;
    let group = groups.get(key);
    if (!group) {
      group = { key, name: row.project, rows: [], tokens: 0 };
      groups.set(key, group);
    }
    group.rows.push(row);
    group.tokens += row.tokens;
  }
  return [...groups.values()].sort((a, b) => b.tokens - a.tokens);
});

const share = (tokens: number) => totals.value.tokens ? tokens / totals.value.tokens : 0;
const percent = computed(() => new Intl.NumberFormat(lang.value, { style: "percent", maximumFractionDigits: 1 }));

/** Snapshot terakhir per profil dan thread. */
const contexts = computed(() => rows.value.flatMap(row => row.agents
  .filter(usage => usage.contextSize > 0)
  .map(usage => ({ id: row.id, title: row.title, project: row.project, ...usage })))
  .sort((a, b) => b.contextUpdated - a.contextUpdated).slice(0, 10));

function reset() {
  void resetTokenUsage();
  open.value = false;
}
const full = (value: number) => fullTokens(value, lang.value);
/** Biaya kecil tetap terlihat: $0,0042 bukan $0,00. */
const money = (value: number) => new Intl.NumberFormat(lang.value, {
  style: "currency", currency: "USD", maximumFractionDigits: value < 0.01 ? 4 : 2,
}).format(value);
</script>

<template>
  <Dialog v-model:open="open" @update:open="confirmingReset = false">
    <DialogTrigger as-child>
      <AppTooltip :text="hasTokens
          ? t(`${full(totals.tokens)} token tercatat — klik untuk rincian`, `${full(totals.tokens)} recorded tokens — click for details`)
          : t('Belum ada agent yang melaporkan pemakaian token', 'No agent has reported token usage yet')">
        <Button
          variant="ghost"
          size="xs"
          class="h-5 gap-1 px-1.5 text-xs font-normal text-muted-foreground tabular-nums hover:text-foreground"
          :aria-label="t('Pemakaian token semua agent', 'Token usage across all agents')"
        >
          <Coins aria-hidden="true" class="size-3 shrink-0" />
          <span class="font-medium">{{ hasTokens ? compact : "—" }}</span>
        </Button>
      </AppTooltip>
    </DialogTrigger>
    <DialogContent class="flex max-h-[min(85dvh,calc(100dvh-var(--app-header-height)-2rem))] min-w-0 flex-col gap-0 overflow-hidden p-0 sm:max-w-2xl">
      <DialogHeader class="shrink-0 border-b px-5 py-4 text-left sm:px-6">
        <DialogTitle>{{ t("Pemakaian token", "Token usage") }}</DialogTitle>
        <DialogDescription>
          {{ t("Total semua profil sejak hitungan terakhir dinolkan, termasuk thread arsip. Tanda — berarti jumlah token tidak tersedia.", "Usage across all profiles since the last reset, including archived threads. A dash means the token count is unavailable.") }}
        </DialogDescription>
      </DialogHeader>

      <div
        role="region"
        :aria-label="t('Rincian pemakaian token', 'Token usage details')"
        tabindex="0"
        class="min-h-0 min-w-0 space-y-4 overflow-x-hidden overflow-y-auto overscroll-contain px-5 py-4 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring sm:px-6"
      >
        <div class="grid grid-cols-2 gap-3 rounded-lg bg-muted/50 p-3 sm:grid-cols-[2fr_1fr_1fr_auto] sm:items-baseline">
          <div class="min-w-0">
            <p class="text-2xl font-semibold wrap-anywhere tabular-nums">{{ hasTokens ? full(totals.tokens) : "—" }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Total token", "Total tokens") }}</p>
          </div>
          <div>
            <p class="text-lg font-semibold wrap-anywhere tabular-nums">{{ full(totals.turns) }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Prompt tercatat", "Recorded prompts") }}</p>
          </div>
          <div>
            <p class="text-lg font-semibold wrap-anywhere tabular-nums">{{ full(totals.threads) }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Thread", "Threads") }}</p>
          </div>
          <div v-if="totals.cost > 0">
            <p class="text-lg font-semibold wrap-anywhere tabular-nums">{{ money(totals.cost) }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Biaya tercatat", "Reported cost") }}</p>
          </div>
        </div>

        <p v-if="!hasData" class="py-6 text-center text-sm text-muted-foreground">
          {{ t("Belum ada agent yang melaporkan pemakaian token. Kirim prompt untuk memulai.", "No agent has reported token usage yet. Send a prompt to get started.") }}
        </p>

        <template v-else>
          <section v-if="totals.agents.length" class="space-y-2">
            <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Per agent", "Per agent") }}</h3>
            <div v-for="agent in totals.agents" :key="agent.agent" class="flex items-center gap-2 text-sm">
              <AgentLogo :name="profileName(agent.agent)" :command="profileOf(agent.agent)?.command ?? ''" class="size-4 shrink-0" />
              <AppTooltip :text="profileName(agent.agent)"><span class="min-w-0 flex-1 truncate">{{ profileName(agent.agent) }}</span></AppTooltip>
              <span v-if="agent.tokens" class="shrink-0 text-xs text-muted-foreground tabular-nums">{{ percent.format(share(agent.tokens)) }}</span>
              <span class="w-28 max-w-[40%] shrink-0 text-right font-medium wrap-anywhere tabular-nums">{{ agent.tokens ? full(agent.tokens) : "—" }}</span>
            </div>
          </section>

          <section class="space-y-2">
            <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Per project · thread aktif", "Per project · active threads") }}</h3>
            <p v-if="!projects.length" class="text-xs text-muted-foreground">{{ t("Tidak ada thread aktif dengan pemakaian tercatat.", "No active threads with recorded usage.") }}</p>
            <div v-for="project in projects" :key="project.key" class="space-y-1 border-t pt-2">
              <div class="flex items-baseline gap-2 text-sm font-semibold">
                <AppTooltip :text="project.key"><span class="min-w-0 flex-1 truncate">{{ project.name }}</span></AppTooltip>
                <span class="tabular-nums">{{ project.tokens ? full(project.tokens) : "—" }}</span>
              </div>
            <div v-for="row in project.rows" :key="row.id" class="space-y-1.5 py-1 text-sm">
              <div class="flex items-baseline gap-2">
                <div class="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-2 gap-y-1">
                  <AppTooltip :text="row.title"><span class="min-w-0 grow basis-36 truncate">{{ row.title }}</span></AppTooltip>
                  <AppTooltip
                    v-for="usage in row.agents"
                    :key="usage.agent"
                    :text="usage.tokens ? `${profileName(usage.agent)} · ${full(usage.tokens)} token` : profileName(usage.agent)"
                  >
                    <Badge variant="secondary" class="min-w-0 max-w-full font-normal">
                      <span class="truncate">{{ profileName(usage.agent) }}</span>
                    </Badge>
                  </AppTooltip>
                </div>
                <span class="w-28 max-w-[40%] shrink-0 text-right font-medium wrap-anywhere tabular-nums">{{ row.tokens ? full(row.tokens) : "—" }}</span>
              </div>
              <div v-if="row.tokens" class="h-1 overflow-hidden rounded-full bg-muted">
                <div class="h-full rounded-full bg-primary" :style="{ width: `${share(row.tokens) * 100}%` }" />
              </div>
            </div>
            </div>
          </section>

          <section v-if="contexts.length" class="space-y-2 border-t pt-4">
            <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Context window terakhir", "Last context window") }}</h3>
            <p class="text-xs text-muted-foreground">{{ t("Konteks terpakai dibanding kapasitas model. Angka ini tidak ditambahkan ke total token.", "Used context versus model capacity. These values are excluded from the token total.") }}</p>
            <div v-for="row in contexts" :key="`${row.id}:${row.agent}`" class="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-xs">
              <AppTooltip :text="`${row.project} · ${row.title} · ${profileName(row.agent)}`">
                <span class="min-w-0 grow basis-36 truncate">{{ row.project }} · {{ row.title }} <span class="text-muted-foreground">· {{ profileName(row.agent) }}</span></span>
              </AppTooltip>
              <span class="ml-auto max-w-full text-right wrap-anywhere text-muted-foreground tabular-nums">{{ formatContext(row.contextUsed, row.contextSize, lang) }}</span>
            </div>
          </section>
        </template>
      </div>

      <div class="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t px-5 py-3 sm:px-6">
        <template v-if="confirmingReset">
          <p role="status" class="mr-auto text-xs text-muted-foreground">
            {{ t("Nolkan semua hitungan? Angka di riwayat chat tetap tersimpan.", "Reset all counters? Counts in chat history will be preserved.") }}
          </p>
          <Button variant="outline" size="sm" @click="confirmingReset = false">{{ t("Batal", "Cancel") }}</Button>
          <Button variant="destructive" size="sm" @click="reset">{{ t("Nolkan", "Reset") }}</Button>
        </template>
        <Button v-else variant="outline" size="sm" :disabled="!hasData" @click="confirmingReset = true">
          <RotateCcw />{{ t("Nolkan hitungan", "Reset counters") }}
        </Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
