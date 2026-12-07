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
const number = computed(() => new Intl.NumberFormat(lang.value, { maximumFractionDigits: 1 }));
const integer = computed(() => new Intl.NumberFormat(lang.value, { maximumFractionDigits: 0 }));
const cpu = computed(() => usage.value?.cpuPercent == null
  ? "—"
  : `${number.value.format(usage.value.cpuPercent)}%`);
const memory = computed(() => usage.value
  ? `${integer.value.format(usage.value.memoryBytes / 1024 ** 2)} MiB ${usage.value.memoryKind.toUpperCase()}`
  : "—");
const memoryDescription = computed(() => usage.value?.memoryKind === "pss"
  ? t("RAM Vanta. PSS membagi RAM bersama sesuai porsi tiap proses.", "Vanta RAM. PSS counts each process's share of shared RAM.")
  : t("RAM Vanta. RSS menghitung RAM bersama di setiap proses yang memakainya.", "Vanta RAM. RSS counts shared RAM in each process that uses it."));

let active = false;
let timer: number | undefined;

async function poll() {
  try {
    if (!document.hidden) {
      const sample = await invoke<ResourceUsage | null>("resource_usage");
      if (active) usage.value = sample;
    }
  } catch {
    if (active) usage.value = null;
  } finally {
    if (active) timer = window.setTimeout(poll, 3000);
  }
}

onMounted(() => {
  active = true;
  void poll();
});
onUnmounted(() => {
  active = false;
  window.clearTimeout(timer);
});
</script>

<template>
  <footer class="flex min-h-7 flex-wrap items-center gap-x-3 border-t bg-background px-4 text-xs leading-none">
    <dl
      :aria-label="t('Pemakaian CPU dan RAM Vanta', 'Vanta CPU and RAM usage')"
      class="flex flex-wrap items-center gap-x-3 gap-y-1 py-1 tabular-nums"
    >
      <div
        :title="t('CPU Vanta. 100% setara dengan kapasitas satu inti logis.', 'Vanta CPU. 100% equals the capacity of one logical core.')"
        class="flex items-center gap-1.5"
      >
        <dt class="flex items-center gap-1.5 text-muted-foreground">
          <Cpu aria-hidden="true" class="size-3.5" />
          CPU
        </dt>
        <dd class="min-w-[6ch] font-medium">{{ cpu }}</dd>
      </div>
      <div
        :title="usage ? memoryDescription : t('Data RAM belum tersedia', 'RAM data is unavailable')"
        class="flex items-center gap-1.5 border-l pl-3"
      >
        <dt class="flex items-center gap-1.5 text-muted-foreground">
          <MemoryStick aria-hidden="true" class="size-3.5" />
          RAM
        </dt>
        <dd class="font-medium">{{ memory }}</dd>
      </div>
    </dl>
    <div v-if="agent" class="flex max-w-full items-center overflow-x-auto border-l pl-3 empty:hidden">
      <AgentQuota :profile="agent.profile" :busy="agent.busy" />
    </div>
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
  </footer>
</template>
