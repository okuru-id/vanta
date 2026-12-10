<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { invoke } from "@tauri-apps/api/core";
import { Cpu, GitBranch, MemoryStick } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { computed, onMounted, onUnmounted, shallowRef } from "vue";
import { lang, t } from "@/lib/i18n";
import type AgentChat from "./AgentChat.vue";
import AgentQuota from "./AgentQuota.vue";
import AgentTasks from "./AgentTasks.vue";
import AgentTokenUsage from "./AgentTokenUsage.vue";

defineProps<{ agent?: InstanceType<typeof AgentChat>["footer"]; branch?: string }>();
const emit = defineEmits<{ git: [] }>();
const tasksOpen = defineModel<boolean>("tasksOpen", { required: true });

interface ResourceUsage {
  cpuPercent: number | null;
  memoryBytes: number;
  memoryKind: "pss" | "rss";
}

const usage = shallowRef<ResourceUsage | null>(null);
const cpuFormat = computed(() => new Intl.NumberFormat(lang.value, { maximumFractionDigits: 3 }));
const integer = computed(() => new Intl.NumberFormat(lang.value, { maximumFractionDigits: 0 }));
const cpu = computed(() => usage.value?.cpuPercent == null
  ? "—"
  : `${cpuFormat.value.format(usage.value.cpuPercent / 100)} core`);
const memory = computed(() => usage.value
  ? `${integer.value.format(usage.value.memoryBytes / 1024 ** 2)} MiB ${usage.value.memoryKind.toUpperCase()}`
  : "—");
const memoryDescription = computed(() => usage.value?.memoryKind === "pss"
  ? t("RAM Vanta. PSS membagi RAM bersama sesuai porsi tiap proses.", "Vanta RAM. PSS counts each process's share of shared RAM.")
  : t("RAM Vanta. RSS menghitung RAM bersama di setiap proses yang memakainya.", "Vanta RAM. RSS counts shared RAM in each process that uses it."));

const SAMPLE_INTERVAL_MS = 8000;
let active = false;
let sampling = false;
let timer: number | undefined;

async function poll() {
  if (!active || document.hidden || sampling) return;
  sampling = true;
  try {
    const sample = await invoke<ResourceUsage | null>("resource_usage");
    if (active && !document.hidden) usage.value = sample;
  } catch {
    if (active) usage.value = null;
  } finally {
    sampling = false;
    if (active && !document.hidden) timer = window.setTimeout(poll, SAMPLE_INTERVAL_MS);
  }
}

function onVisibilityChange() {
  window.clearTimeout(timer);
  if (!document.hidden) void poll();
}

onMounted(() => {
  active = true;
  document.addEventListener("visibilitychange", onVisibilityChange);
  void poll();
});
onUnmounted(() => {
  active = false;
  document.removeEventListener("visibilitychange", onVisibilityChange);
  window.clearTimeout(timer);
});

function onQuotaWheel(event: WheelEvent) {
  const el = event.currentTarget as HTMLElement | null;
  if (!el || el.scrollWidth <= el.clientWidth) return;
  if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) {
    el.scrollLeft += event.deltaY;
    event.preventDefault();
  }
}
</script>

<template>
  <footer class="grid min-h-6 grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2 gap-y-1 border-t bg-background px-3 py-0.5 text-xs leading-none md:grid-cols-[auto_minmax(0,1fr)_auto] md:py-0">
    <div class="col-start-1 row-start-1 flex min-w-0 items-center gap-1 justify-self-start">
      <div class="flex shrink-0 items-center gap-1 empty:hidden"><slot name="left" /></div>
      <AgentTasks
        v-model:open="tasksOpen"
        :scope="agent?.scope ?? ''"
        :queued="agent?.queued"
        :running="agent?.running"
        :busy="agent?.busy"
        :can-send="agent?.canSend"
        :sending="agent?.sendingQueued"
        @loaded="(tasks, queued) => agent?.syncQueue(tasks, queued)"
        @send="id => agent?.send(id)"
        @rename="(id, text) => agent?.rename(id, text)"
        @remove="id => agent?.remove(id)"
        @stop="agent?.stop()"
      />
      <AppTooltip v-if="branch" :text="t(`Branch ${branch} — buka perubahan git`, `Branch ${branch} — open Git changes`)">
        <Button
          variant="ghost"
          size="xs"
          class="h-5 min-w-0 max-w-28 gap-1 px-1.5 text-xs font-normal text-muted-foreground hover:text-foreground lg:max-w-40"
          :aria-label="t(`Perubahan git (${branch})`, `Git changes (${branch})`)"
          @click="emit('git')"
        >
          <GitBranch aria-hidden="true" class="size-3 shrink-0" />
          <span class="truncate">{{ branch }}</span>
        </Button>
      </AppTooltip>
    </div>
    <div
      class="col-span-2 row-start-2 flex w-full min-w-0 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden md:col-span-1 md:col-start-2 md:row-start-1"
      @wheel="onQuotaWheel"
    >
      <div
        role="group"
        :aria-label="t('Kuota dan pemakaian token agent', 'Agent quota and token usage')"
        class="mx-auto flex shrink-0 items-center gap-1 rounded-md bg-secondary px-0.5 py-0.5 whitespace-nowrap"
      >
        <AgentQuota v-if="agent" :profile="agent.profile" :busy="agent.busy" embedded />
        <AgentTokenUsage />
      </div>
    </div>
    <div class="col-start-2 row-start-1 flex shrink-0 items-center justify-end gap-x-2 justify-self-end md:col-start-3">
    <dl
      :aria-label="t('Pemakaian CPU dan RAM Vanta', 'Vanta CPU and RAM usage')"
      class="flex shrink-0 items-center justify-end gap-x-2 whitespace-nowrap tabular-nums xl:gap-x-2.5"
    >
      <AppTooltip :text="t('Penggunaan CPU Vanta dan WebView dalam satuan core logis.', 'Vanta and WebView CPU usage in logical cores.')">
        <div
          class="flex items-center gap-0.5"
        >
          <dt class="flex items-center gap-0.5 text-muted-foreground">
            <Cpu aria-hidden="true" class="size-3 shrink-0" />
            <span class="sr-only xl:not-sr-only">CPU</span>
          </dt>
          <dd class="font-medium">{{ cpu }}</dd>
        </div>
      </AppTooltip>
      <AppTooltip :text="usage ? memoryDescription : t('Data RAM belum tersedia', 'RAM data is unavailable')">
        <div
          class="flex items-center gap-0.5"
        >
          <dt class="flex items-center gap-0.5 text-muted-foreground">
            <MemoryStick aria-hidden="true" class="size-3 shrink-0" />
            <span class="sr-only xl:not-sr-only">RAM</span>
          </dt>
          <dd class="font-medium">{{ memory }}</dd>
        </div>
      </AppTooltip>
    </dl>
    <div class="flex shrink-0 items-center gap-1 border-l pl-2 empty:hidden"><slot /></div>
    </div>
  </footer>
</template>
