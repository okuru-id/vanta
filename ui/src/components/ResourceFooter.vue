<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { Cpu, MemoryStick } from "@lucide/vue";
import { computed, onMounted, onUnmounted, shallowRef } from "vue";
import { lang, t } from "@/lib/i18n";
import type AgentChat from "./AgentChat.vue";
import AgentQuota from "./AgentQuota.vue";
import AgentTasks from "./AgentTasks.vue";

defineProps<{ agent?: InstanceType<typeof AgentChat>["footer"] }>();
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
</script>

<template>
  <footer class="grid min-h-6 grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-x-2 border-t bg-background px-3 text-xs leading-none sm:grid-cols-[minmax(0,1fr)_minmax(0,2fr)_auto_auto]">
    <div class="col-start-1 row-start-1 justify-self-start">
      <AgentTasks
        v-model:open="tasksOpen"
        :scope="agent?.scope ?? ''"
        :queued="agent?.queued"
        :running="agent?.running"
        :can-send="agent?.canSend"
        @loaded="(tasks, queued) => agent?.syncQueue(tasks, queued)"
        @send="id => agent?.send(id)"
        @rename="(id, text) => agent?.rename(id, text)"
        @remove="id => agent?.remove(id)"
        @stop="agent?.stop()"
      />
    </div>
    <div v-if="agent" class="col-span-3 row-start-2 flex max-w-full items-center justify-self-center overflow-x-auto empty:hidden sm:col-span-1 sm:col-start-2 sm:row-start-1">
      <AgentQuota :profile="agent.profile" :busy="agent.busy" />
    </div>
    <dl
      :aria-label="t('Pemakaian CPU dan RAM Vanta', 'Vanta CPU and RAM usage')"
      class="col-start-2 row-start-1 flex min-w-0 items-center justify-end gap-x-2.5 justify-self-end whitespace-nowrap tabular-nums sm:col-start-3"
    >
      <div
        :title="t('Penggunaan CPU Vanta dan WebView dalam satuan core logis.', 'Vanta and WebView CPU usage in logical cores.')"
        class="flex items-center gap-0.5"
      >
        <dt class="flex items-center gap-0.5 text-muted-foreground">
          <Cpu aria-hidden="true" class="size-3" />
          CPU
        </dt>
        <dd class="font-medium">{{ cpu }}</dd>
      </div>
      <div
        :title="usage ? memoryDescription : t('Data RAM belum tersedia', 'RAM data is unavailable')"
        class="flex items-center gap-0.5"
      >
        <dt class="flex items-center gap-0.5 text-muted-foreground">
          <MemoryStick aria-hidden="true" class="size-3" />
          RAM
        </dt>
        <dd class="font-medium">{{ memory }}</dd>
      </div>
    </dl>
    <div class="col-start-3 row-start-1 flex items-center gap-1 justify-self-end border-l pl-2 empty:hidden sm:col-start-4"><slot /></div>
  </footer>
</template>
