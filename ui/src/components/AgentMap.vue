<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ExternalLink, Layers3, Network } from "@lucide/vue";
import AgentLogo from "./AgentLogo.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { AgentThread } from "@/lib/agentThreads";
import { t } from "@/lib/i18n";
import { matchesShortcut } from "@/lib/shortcuts";

/** Peta batch orkestrator: koordinator (kiri) terhubung ke worker (kanan). Garis worker yang
 *  sedang bekerja berdenyut; klik node untuk melihat tugasnya. */
const props = defineProps<{
  lead: AgentThread;
  workers: AgentThread[];
  state: (id: string) => string;
  dot: (id: string) => string;
  working: (id: string) => boolean;
  /** Worker tanpa thread (belum pernah diberi tugas) tidak bisa dibuka. */
  openable?: (id: string) => boolean;
}>();
const emit = defineEmits<{ open: [thread: AgentThread] }>();

const ROW = 48;
const GAP = 8;
const height = computed(() => Math.max(ROW, props.workers.length * (ROW + GAP) - GAP));
const y = (i: number) => i * (ROW + GAP) + ROW / 2;
const path = (i: number) => `M0 ${height.value / 2} C50 ${height.value / 2}, 50 ${y(i)}, 100 ${y(i)}`;

const selected = ref(props.workers[0]?.id);
watch(() => props.workers.map(w => w.id), ids => { if (!ids.includes(selected.value!)) selected.value = ids[0]; });
const current = computed(() => props.workers.find(w => w.id === selected.value));

function move(step: number) {
  const i = props.workers.findIndex(w => w.id === selected.value) + step;
  const next = props.workers[(i + props.workers.length) % props.workers.length];
  if (!next) return;
  selected.value = next.id;
  document.getElementById(`agent-map-${next.id}`)?.focus();
}
function onKey(event: KeyboardEvent) {
  const next = matchesShortcut("workerNext", event);
  if (!next && !matchesShortcut("workerPrevious", event)) return;
  event.preventDefault();
  move(next ? 1 : -1);
}
</script>

<template>
  <div class="grid overflow-hidden rounded-lg border bg-card text-card-foreground">
    <div class="flex items-center gap-2.5 p-3">
      <span class="grid size-8 place-items-center rounded-md border"><Network class="size-4" /></span>
      <div class="min-w-0">
        <strong class="block text-sm">{{ t("Peta agent", "Agent map") }}</strong>
        <span class="block truncate text-xs text-muted-foreground">{{ lead.orchestrator?.name ?? lead.profile.name }} · {{ workers.length }} worker</span>
      </div>
    </div>

    <div class="grid grid-cols-[minmax(0,1fr)_minmax(2rem,0.6fr)_minmax(0,1.2fr)] px-3 pb-3 text-xs text-muted-foreground">
      <span>{{ t("Koordinator", "Lead") }}</span><span />
      <span>Worker <span class="ml-1 rounded bg-secondary px-1">{{ workers.length }}</span></span>
    </div>
    <div class="grid grid-cols-[minmax(0,1fr)_minmax(2rem,0.6fr)_minmax(0,1.2fr)] items-center px-3 pb-3">
      <div class="flex min-w-0 items-center gap-2 rounded-md border bg-background px-2 py-1.5" :style="{ height: ROW + 'px' }">
        <AgentLogo :name="lead.profile.name" :command="lead.profile.command" class="size-5 shrink-0" />
        <span class="min-w-0">
          <span class="block truncate text-[13px] font-medium">{{ lead.profile.name }}</span>
          <span class="flex items-center gap-1 truncate text-[11px] text-muted-foreground"><Layers3 class="size-3" />{{ t("Orkestrator", "Orchestrator") }}</span>
        </span>
      </div>

      <svg class="w-full" :style="{ height: height + 'px' }" :viewBox="`0 0 100 ${height}`" preserveAspectRatio="none" aria-hidden="true">
        <path v-for="(w, i) in workers" :key="w.id" :d="path(i)" fill="none" vector-effect="non-scaling-stroke"
          :class="['transition-colors', w.id === selected ? 'stroke-primary' : 'stroke-border', working(w.id) && 'agent-map-pulse']" stroke-width="1.5" />
      </svg>

      <div class="grid min-w-0" :style="{ gap: GAP + 'px' }" role="listbox" :aria-label="t('Worker', 'Workers')"
        @keydown="onKey">
        <button v-for="w in workers" :id="`agent-map-${w.id}`" :key="w.id" type="button" role="option" :aria-selected="w.id === selected"
          class="flex min-w-0 items-center gap-2 rounded-md border bg-background px-2 text-left outline-none transition-colors hover:bg-accent/50 focus-visible:ring-2 focus-visible:ring-ring/50"
          :class="w.id === selected && 'border-primary/60 bg-accent/40'" :style="{ height: ROW + 'px' }" @click="selected = w.id">
          <AgentLogo :name="w.profile.name" :command="w.profile.command" class="size-5 shrink-0" />
          <span class="min-w-0 flex-1">
            <span class="block truncate text-[13px] font-medium" :class="w.id === selected && 'text-primary'">{{ w.profile.name }}</span>
            <span class="flex items-center gap-1.5 truncate text-[11px] text-muted-foreground">
              <span class="size-1.5 shrink-0 rounded-full" :class="dot(w.id)" />{{ state(w.id) }}
            </span>
          </span>
        </button>
      </div>
    </div>

    <div v-if="current" class="grid gap-2 border-t p-3">
      <div class="flex items-center gap-2.5">
        <AgentLogo :name="current.profile.name" :command="current.profile.command" class="size-5" />
        <strong class="text-sm">{{ current.profile.name }}</strong>
        <Badge variant="secondary"><span class="size-1.5 rounded-full" :class="dot(current.id)" />{{ state(current.id) }}</Badge>
        <Button v-if="openable?.(current.id) ?? true" variant="ghost" size="sm" class="ml-auto h-7" @click="emit('open', current)"><ExternalLink />{{ t("Buka thread", "Open thread") }}</Button>
      </div>
      <p class="line-clamp-3 text-sm whitespace-pre-wrap text-muted-foreground">{{ current.title || t("Belum ada tugas.", "No task yet.") }}</p>
    </div>
  </div>
</template>

<style scoped>
.agent-map-pulse {
  stroke-dasharray: 6 10;
  animation: agent-map-flow 0.8s linear infinite;
}
@keyframes agent-map-flow {
  to { stroke-dashoffset: -16; }
}
@media (prefers-reduced-motion: reduce) {
  .agent-map-pulse { animation: none; }
}
</style>
