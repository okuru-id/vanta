<script setup lang="ts">
import { computed, ref } from "vue";
import { Hash, RotateCcw } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { useDb } from "@/lib/db";
import { agentProfiles, type AgentThread } from "@/lib/agentThreads";
import { formatContext, formatTokens, fullTokens, resetTokenUsage, threadTokens, tokenTotals, total } from "@/lib/tokenUsage";
import { lang, t } from "@/lib/i18n";

const open = ref(false);
const threads = useDb<AgentThread[]>("vanta-agent-threads", []);
const totals = tokenTotals;
const compact = computed(() => formatTokens(totals.value.tokens, lang.value));
const hasData = computed(() => totals.value.threads > 0);
const profileName = (id: string) => agentProfiles.value.find(p => p.id === id)?.name ?? id;
const profileOf = (id: string) => agentProfiles.value.find(p => p.id === id);

/** Satu baris per thread, urut pemakaian terbesar; judul diambil dari daftar thread. */
const rows = computed(() => Object.entries(threadTokens.value)
  .map(([id, usage]) => ({
    id,
    usage,
    tokens: total(usage),
    title: threads.value.find(thread => thread.id === id)?.title?.trim() || t("Thread tanpa judul", "Untitled thread"),
  }))
  .filter(row => row.tokens > 0 || row.usage.cost > 0)
  .sort((a, b) => b.tokens - a.tokens));

const widest = computed(() => rows.value[0]?.tokens ?? 0);
const share = (tokens: number) => (totals.value.tokens > 0 ? (tokens / totals.value.tokens) * 100 : 0);
const bar = (tokens: number) => (widest.value > 0 ? (tokens / widest.value) * 100 : 0);

/** Context window hanya bermakna untuk satu thread yang sedang berjalan. */
const contexts = computed(() => rows.value.filter(({ usage }) => usage.contextSize > 0).slice(0, 3));

function reset() {
  resetTokenUsage();
  open.value = false;
}
const full = (value: number) => fullTokens(value, lang.value);
/** Biaya kecil tetap terlihat: $0,0042 bukan $0,00. */
const money = (value: number) => `$${value.toFixed(value < 0.01 ? 4 : 2)}`;
</script>

<template>
  <Dialog v-model:open="open">
    <DialogTrigger as-child>
      <Button
        variant="ghost"
        size="xs"
        class="h-5 gap-1 px-1.5 text-xs font-normal text-muted-foreground tabular-nums hover:text-foreground"
        :aria-label="t('Pemakaian token semua agent', 'Token usage across all agents')"
        :title="hasData
          ? t(`${full(totals.tokens)} token dari ${totals.threads} thread — klik untuk rincian`, `${full(totals.tokens)} tokens across ${totals.threads} threads — click for details`)
          : t('Belum ada agent yang melaporkan pemakaian token', 'No agent has reported token usage yet')"
      >
        <Hash aria-hidden="true" class="size-3 shrink-0" />
        <span class="font-medium">{{ hasData ? compact : "—" }}</span>
      </Button>
    </DialogTrigger>
    <DialogContent class="max-h-[85vh] overflow-auto sm:max-w-lg">
      <DialogHeader>
        <DialogTitle>{{ t("Pemakaian token", "Token usage") }}</DialogTitle>
        <DialogDescription>
          {{ t("Dijumlahkan dari laporan tiap agent. Agent yang tidak melaporkan pemakaian tidak dihitung.", "Summed from each agent's own reports. Agents that report no usage are not counted.") }}
        </DialogDescription>
      </DialogHeader>

      <div class="flex flex-wrap items-end gap-x-6 gap-y-2 border-b pb-4">
        <div>
          <p class="text-2xl font-semibold tabular-nums">{{ full(totals.tokens) }}</p>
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
        <section v-if="totals.agents.length" class="grid gap-2">
          <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Per agent", "Per agent") }}</h3>
          <div v-for="agent in totals.agents" :key="agent.agent" class="flex items-center gap-2 text-sm">
            <AgentLogo :name="profileName(agent.agent)" :command="profileOf(agent.agent)?.command ?? ''" class="size-4 shrink-0" />
            <span class="min-w-0 flex-1 truncate">{{ profileName(agent.agent) }}</span>
            <span class="shrink-0 text-xs text-muted-foreground tabular-nums">{{ share(agent.tokens).toFixed(1) }}%</span>
            <span class="w-16 shrink-0 text-right font-medium tabular-nums">{{ formatTokens(agent.tokens, lang) }}</span>
          </div>
        </section>

        <section class="grid gap-2">
          <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Per thread", "Per thread") }}</h3>
          <div v-for="row in rows.slice(0, 12)" :key="row.id" class="grid gap-1 text-sm">
            <div class="flex items-baseline gap-2">
              <span class="min-w-0 flex-1 truncate" :title="row.title">{{ row.title }}</span>
              <Badge variant="secondary" class="shrink-0 font-normal">{{ profileName(row.usage.agent) }}</Badge>
              <span class="w-16 shrink-0 text-right font-medium tabular-nums">{{ formatTokens(row.tokens, lang) }}</span>
            </div>
            <div class="h-1 w-full overflow-hidden rounded-full bg-muted">
              <div class="h-full rounded-full bg-primary" :style="{ width: `${bar(row.tokens)}%` }" />
            </div>
          </div>
          <p v-if="rows.length > 12" class="text-xs text-muted-foreground">
            {{ t(`dan ${rows.length - 12} thread lain`, `and ${rows.length - 12} more threads`) }}
          </p>
        </section>

        <section v-if="contexts.length" class="grid gap-1">
          <h3 class="text-xs font-semibold text-muted-foreground uppercase">{{ t("Context window terakhir", "Last context window") }}</h3>
          <div v-for="row in contexts" :key="row.id" class="flex items-baseline gap-2 text-xs">
            <span class="min-w-0 flex-1 truncate">{{ row.title }}</span>
            <span class="shrink-0 tabular-nums text-muted-foreground">{{ formatContext(row.usage.contextUsed, row.usage.contextSize, lang) }}</span>
          </div>
        </section>
      </template>

      <div class="flex justify-end border-t pt-3">
        <Button variant="outline" size="sm" :disabled="!hasData" @click="reset">
          <RotateCcw />{{ t("Nolkan hitungan", "Reset counters") }}
        </Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
