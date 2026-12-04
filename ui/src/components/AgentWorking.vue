<script setup lang="ts">
import { onUnmounted, ref } from "vue";
import { Cat } from "@lucide/vue";
import { t } from "@/lib/i18n";

// Dipasang saat agent mulai bekerja, jadi hitungan waktunya mulai dari nol tiap giliran.
const start = Date.now();
const secs = ref(0);
const timer = setInterval(() => (secs.value = Math.floor((Date.now() - start) / 1000)), 1000);
onUnmounted(() => clearInterval(timer));
</script>

<template>
  <div role="status" class="inline-flex w-fit items-center gap-2.5 rounded-full border bg-card py-1 pr-3.5 pl-1 text-sm shadow-sm">
    <span class="relative grid size-7 place-items-center">
      <span class="orbit absolute inset-0 rounded-full" />
      <span class="grid size-[22px] place-items-center rounded-full bg-accent text-accent-foreground"><Cat class="spark size-3.5" /></span>
    </span>
    <span class="shimmer-text font-medium">{{ t("Agent sedang bekerja", "The agent is working") }}</span>
    <span class="flex items-center gap-[3px]" aria-hidden="true">
      <span v-for="i in 3" :key="i" class="dot size-1 rounded-full bg-primary" :style="{ animationDelay: `${(i - 1) * 0.15}s` }" />
    </span>
    <span class="text-xs text-muted-foreground tabular-nums">{{ secs }}s</span>
  </div>
</template>

<style scoped>
/* Cincin berputar: gradasi kerucut yang hanya tampil sebagai garis tepi. */
.orbit {
  background: conic-gradient(from 0deg, transparent 0 50%, var(--primary));
  -webkit-mask: radial-gradient(farthest-side, transparent calc(100% - 2px), #000 calc(100% - 1.5px));
  mask: radial-gradient(farthest-side, transparent calc(100% - 2px), #000 calc(100% - 1.5px));
  animation: spin 1.1s linear infinite;
}
.spark { animation: twinkle 1.6s ease-in-out infinite; }
.dot { animation: hop 1s ease-in-out infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
@keyframes twinkle { 50% { transform: scale(1.2) rotate(15deg); opacity: 0.75; } }
@keyframes hop {
  0%, 80%, 100% { transform: translateY(0); opacity: 0.35; }
  40% { transform: translateY(-3px); opacity: 1; }
}
@media (prefers-reduced-motion: reduce) {
  .orbit, .spark, .dot { animation: none; }
}
</style>
