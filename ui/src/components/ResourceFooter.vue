<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { invoke } from "@tauri-apps/api/core";
import { ChevronUp, Cpu, MemoryStick } from "@lucide/vue";
import { computed, onMounted, onUnmounted, shallowRef } from "vue";
import { lang, t } from "@/lib/i18n";
import type AgentChat from "./AgentChat.vue";
import AgentQuota from "./AgentQuota.vue";
import AgentTokenUsage from "./AgentTokenUsage.vue";

defineProps<{ agent?: InstanceType<typeof AgentChat>["footer"] }>();

interface MemoryDetail {
  vanta?: { binaryBytes: number; librariesBytes: number; heapBytes: number } | null;
  webview: { name: string; bytes: number }[];
}

interface ResourceUsage {
  cpuPercent: number | null;
  memoryBytes: number;
  memoryKind: "pss" | "rss";
  memoryBreakdown: { vantaBytes: number; webviewBytes: number; detail?: MemoryDetail | null };
}

const usage = shallowRef<ResourceUsage | null>(null);
const detail = computed(() => usage.value?.memoryBreakdown.detail ?? null);
const cpuFormat = computed(() => new Intl.NumberFormat(lang.value, { maximumFractionDigits: 3 }));
const integer = computed(() => new Intl.NumberFormat(lang.value, { maximumFractionDigits: 0 }));
const cpu = computed(() => usage.value?.cpuPercent == null
  ? "—"
  : `${cpuFormat.value.format(usage.value.cpuPercent / 100)} core`);
const memory = computed(() => usage.value
  ? `${formatMemory(usage.value.memoryBytes)} ${usage.value.memoryKind.toUpperCase()}`
  : "—");
const memoryTitle = computed(() => t("Rincian RAM", "RAM breakdown"));
const memoryDescription = computed(() => usage.value?.memoryKind === "pss"
  ? t("PSS membagi RAM bersama sesuai porsi tiap proses.", "PSS counts each process's share of shared RAM.")
  : t("RSS menghitung RAM bersama di setiap proses yang memakainya.", "RSS counts shared RAM in each process that uses it."));

function formatMemory(bytes: number) {
  return `${integer.value.format(bytes / 1024 ** 2)} MiB`;
}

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
  <footer class="flex min-h-6 items-center justify-between gap-2 border-t bg-background px-3 py-0.5 text-xs leading-none md:py-0">
    <div class="flex min-w-0 items-center gap-1">
      <div class="flex shrink-0 items-center gap-1 empty:hidden">
        <slot name="left" />
      </div>
      <div
        class="flex min-w-0 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        @wheel="onQuotaWheel"
      >
        <div
          role="group"
          :aria-label="t('Kuota dan pemakaian token agent', 'Agent quota and token usage')"
          class="flex shrink-0 items-center gap-1 rounded-md bg-secondary px-0.5 py-0.5 whitespace-nowrap"
        >
          <AgentQuota v-if="agent" :profile="agent.profile" :busy="agent.busy" embedded />
          <AgentTokenUsage />
        </div>
      </div>
    </div>
    <div class="flex shrink-0 items-center gap-x-2">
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
      <div>
        <dt class="sr-only">RAM</dt>
        <dd>
          <Popover>
            <PopoverTrigger as-child>
              <Button
                type="button"
                variant="ghost"
                size="xs"
                class="group h-5 gap-0.5 px-1 text-xs"
                :aria-label="`${memoryTitle} (${memory})`"
              >
                <MemoryStick aria-hidden="true" class="size-3 shrink-0 text-muted-foreground" />
                <span class="hidden text-muted-foreground xl:inline">RAM</span>
                <span>{{ memory }}</span>
                <ChevronUp aria-hidden="true" class="size-3 shrink-0 text-muted-foreground group-data-[state=open]:rotate-180" />
              </Button>
            </PopoverTrigger>
            <PopoverContent
              side="top"
              align="end"
              :collision-padding="8"
              class="w-56 space-y-2 p-3 text-xs"
              :aria-label="memoryTitle"
            >
              <h2 class="font-semibold">{{ memoryTitle }}</h2>
              <template v-if="usage">
                <dl class="space-y-1.5 tabular-nums">
                  <div class="flex items-center justify-between gap-3">
                    <dt>{{ t("Proses Vanta", "Vanta process") }}</dt>
                    <dd>{{ formatMemory(usage.memoryBreakdown.vantaBytes) }}</dd>
                  </div>
                  <template v-if="detail?.vanta">
                    <div class="flex items-center justify-between gap-3 pl-3 text-muted-foreground">
                      <dt>{{ t("Binari", "Binary") }}</dt>
                      <dd>{{ formatMemory(detail.vanta.binaryBytes) }}</dd>
                    </div>
                    <div class="flex items-center justify-between gap-3 pl-3 text-muted-foreground">
                      <dt>{{ t("Library bersama", "Shared libraries") }}</dt>
                      <dd>{{ formatMemory(detail.vanta.librariesBytes) }}</dd>
                    </div>
                    <div class="flex items-center justify-between gap-3 pl-3 text-muted-foreground">
                      <dt>{{ t("Heap", "Heap") }}</dt>
                      <dd>{{ formatMemory(detail.vanta.heapBytes) }}</dd>
                    </div>
                  </template>
                  <div class="flex items-center justify-between gap-3">
                    <dt>WebView</dt>
                    <dd>{{ formatMemory(usage.memoryBreakdown.webviewBytes) }}</dd>
                  </div>
                  <div
                    v-for="row in detail?.webview ?? []"
                    :key="row.name"
                    class="flex items-center justify-between gap-3 pl-3 text-muted-foreground"
                  >
                    <dt>{{ row.name }}</dt>
                    <dd>{{ formatMemory(row.bytes) }}</dd>
                  </div>
                  <div class="flex items-center justify-between gap-3 border-t pt-1.5 font-medium">
                    <dt>Total</dt>
                    <dd>{{ memory }}</dd>
                  </div>
                </dl>
                <p class="leading-snug text-muted-foreground">{{ memoryDescription }}</p>
              </template>
              <p v-else class="text-muted-foreground">{{ t("Data RAM belum tersedia", "RAM data is unavailable") }}</p>
            </PopoverContent>
          </Popover>
        </dd>
      </div>
    </dl>
    <div class="flex shrink-0 items-center gap-1 border-l pl-1 empty:hidden"><slot /></div>
    </div>
  </footer>
</template>
