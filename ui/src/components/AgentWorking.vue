<script setup lang="ts">
import { computed, onUnmounted, ref } from "vue";
import { LoaderCircle } from "@lucide/vue";
import { t } from "@/lib/i18n";

// Dipasang saat agent mulai bekerja, jadi hitungan waktunya mulai dari nol tiap giliran.
const start = Date.now();
const secs = ref(0);
const timer = setInterval(() => (secs.value = Math.floor((Date.now() - start) / 1000)), 1000);
onUnmounted(() => clearInterval(timer));
const elapsed = computed(() => (secs.value < 60 ? `${secs.value}s` : `${Math.floor(secs.value / 60)}m ${String(secs.value % 60).padStart(2, "0")}s`));
</script>

<template>
  <div role="status" class="inline-flex w-fit items-center gap-2.5 rounded-full border bg-card py-1.5 pr-3.5 pl-2.5 text-sm shadow-sm">
    <LoaderCircle class="size-4 shrink-0 text-primary motion-safe:animate-spin" aria-hidden="true" />
    <span class="font-medium text-muted-foreground">{{ t("Agent sedang bekerja", "The agent is working") }}</span>
    <span class="text-xs text-muted-foreground tabular-nums">{{ elapsed }}</span>
  </div>
</template>
