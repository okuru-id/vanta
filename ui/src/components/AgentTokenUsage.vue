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
    return { ...row, title };
  }).sort((a, b) => b.tokens - a.tokens);
});

const widest = computed(() => rows.value[0]?.tokens ?? 0);
const share = (tokens: number) => (totals.value.tokens > 0 ? (tokens / totals.value.tokens) * 100 : 0);
const bar = (tokens: number) => (widest.value > 0 ? (tokens / widest.value) * 100 : 0);

/** Snapshot terakhir per profil dan thread. */
const contexts = computed(() => rows.value.flatMap(row => row.agents
  .filter(usage => usage.contextSize > 0)
  .map(usage => ({ id: row.id, title: row.title, ...usage })))
  .sort((a, b) => b.contextUpdated - a.contextUpdated));

function reset() {
  void resetTokenUsage();
  open.value = false;
}
const full = (value: number) => fullTokens(value, lang.value);
/** Biaya kecil tetap terlihat: $0,0042 bukan $0,00. */
const money = (value: number) => `$${value.toFixed(value < 0.01 ? 4 : 2)}`;
</script>

<template>
  <Dialog v-model:open="open">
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
    <DialogContent class="flex max-h-[85dvh] min-w-0 flex-col gap-0 overflow-hidden p-0">
      <DialogHeader class="shrink-0 border-b px-5 py-4 text-left sm:px-6">
        <DialogTitle>{{ t("Pemakaian token", "Token usage") }}</DialogTitle>
        <DialogDescription>
          {{ t("Pemakaian yang tercatat untuk semua profil dan thread, termasuk yang diarsipkan. Tanda — berarti agent belum melaporkan jumlah token.", "Recorded usage across all profiles and threads, including archived threads. A dash means the agent has not reported a token count.") }}
        </DialogDescription>
      </DialogHeader>

      <div
        role="region"
        :aria-label="t('Rincian pemakaian token', 'Token usage details')"
        tabindex="0"
        class="min-h-0 min-w-0 space-y-4 overflow-x-hidden overflow-y-auto overscroll-contain px-5 py-4 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring sm:px-6"
      >
        <div class="flex flex-wrap items-end gap-x-6 gap-y-2 border-b pb-4">
          <div class="min-w-0">
            <p class="text-2xl font-semibold wrap-anywhere tabular-nums">{{ hasTokens ? full(totals.tokens) : "—" }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Total token", "Total tokens") }}</p>
          </div>
          <div>
            <p class="text-sm font-medium tabular-nums">{{ full(totals.turns) }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Giliran melapor", "Reporting turns") }}</p>
          </div>
          <div>
            <p class="text-sm font-medium tabular-nums">{{ full(totals.threads) }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Thread", "Threads") }}</p>
          </div>
          <div v-if="totals.cost > 0">
            <p class="text-sm font-medium tabular-nums">{{ money(totals.cost) }}</p>
            <p class="text-xs text-muted-foreground">{{ t("Biaya dilaporkan", "Reported cost") }}</p>
          </div>
        </div>

        <p v-if="!hasData" class="py-6 text-center text-sm text-muted-foreground">
          {{ t("Belum ada agent yang melaporkan pemakaian token. Jalankan satu giliran dulu.", "No agent has reported token usage yet. Run a turn first.") }}
        </p>

        <template v-else>
          <section v-if="totals.agents.length" class="space-y-2">
            <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Per agent", "Per agent") }}</h3>
            <div v-for="agent in totals.agents" :key="agent.agent" class="flex items-center gap-2 text-sm">
              <AgentLogo :name="profileName(agent.agent)" :command="profileOf(agent.agent)?.command ?? ''" class="size-4 shrink-0" />
              <AppTooltip :text="profileName(agent.agent)"><span class="min-w-0 flex-1 truncate">{{ profileName(agent.agent) }}</span></AppTooltip>
              <span v-if="agent.tokens" class="shrink-0 text-xs text-muted-foreground tabular-nums">{{ share(agent.tokens).toFixed(1) }}%</span>
              <span class="w-16 shrink-0 text-right font-medium wrap-anywhere tabular-nums">{{ agent.tokens ? formatTokens(agent.tokens, lang) : "—" }}</span>
            </div>
          </section>

          <section class="space-y-2">
            <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Per thread", "Per thread") }}</h3>
            <div v-for="row in rows" :key="row.id" class="space-y-1 text-sm">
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
                <span class="w-16 shrink-0 text-right font-medium wrap-anywhere tabular-nums">{{ row.tokens ? formatTokens(row.tokens, lang) : "—" }}</span>
              </div>
              <div v-if="row.tokens" class="h-1 overflow-hidden rounded-full bg-muted">
                <div class="h-full rounded-full bg-primary" :style="{ width: `${bar(row.tokens)}%` }" />
              </div>
            </div>
          </section>

          <section v-if="contexts.length" class="space-y-1">
            <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Context window terakhir", "Last context window") }}</h3>
            <div v-for="row in contexts" :key="`${row.id}:${row.agent}`" class="flex flex-wrap items-baseline gap-x-2 gap-y-0.5 text-xs">
              <AppTooltip :text="`${row.title} · ${profileName(row.agent)}`">
                <span class="min-w-0 grow basis-36 truncate">{{ row.title }} <span class="text-muted-foreground">· {{ profileName(row.agent) }}</span></span>
              </AppTooltip>
              <span class="ml-auto max-w-full text-right wrap-anywhere text-muted-foreground tabular-nums">{{ formatContext(row.contextUsed, row.contextSize, lang) }}</span>
            </div>
          </section>
        </template>
      </div>

      <div class="flex shrink-0 justify-end border-t px-5 py-3 sm:px-6">
        <Button variant="outline" size="sm" :disabled="!hasData" @click="reset">
          <RotateCcw />{{ t("Nolkan hitungan", "Reset counters") }}
        </Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
