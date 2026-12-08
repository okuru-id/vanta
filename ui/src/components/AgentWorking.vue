<script setup lang="ts">
import { computed, onUnmounted, ref } from "vue";
import { t } from "@/lib/i18n";

// Dipasang saat agent mulai bekerja, jadi hitungan waktunya mulai dari nol tiap giliran.
const start = Date.now();
const secs = ref(0);
// Gelombang digerakkan JS 5 langkah/detik, bukan animasi CSS 60 fps: di WebKitGTK tiap frame
// animasi digambar CPU, jadi 9 kotak beranimasi terus membuat CPU tinggi selama agent bekerja.
const frame = ref(0);
const timer = setInterval(() => {
  frame.value++;
  secs.value = Math.floor((Date.now() - start) / 1000);
}, 200);
onUnmounted(() => clearInterval(timer));
const elapsed = computed(() => (secs.value < 60 ? `${secs.value}s` : `${Math.floor(secs.value / 60)}m ${String(secs.value % 60).padStart(2, "0")}s`));
/** Kotak 3×3 menyala bergelombang diagonal dari kiri-atas ke kanan-bawah. */
const TILES = Array.from({ length: 9 }, (_, i) => Math.floor(i / 3) + (i % 3));
const PERIOD = 8; // langkah per putaran (1,6 detik)
const level = (step: number) => ["on", "mid"][(frame.value - step + PERIOD * 9) % PERIOD] ?? "";
</script>

<template>
  <div role="status" class="inline-flex w-fit items-center gap-2.5 rounded-full border bg-card py-1.5 pr-3.5 pl-2.5 text-sm shadow-sm">
    <span class="grid grid-cols-3 gap-px" aria-hidden="true">
      <span v-for="(step, i) in TILES" :key="i" class="tile size-[5px] rounded-[1px] bg-primary" :class="level(step)" />
    </span>
    <span class="font-medium">{{ t("Agent sedang bekerja", "The agent is working") }}</span>
    <span class="text-xs text-muted-foreground tabular-nums">{{ elapsed }}</span>
  </div>
</template>

<style scoped>
.tile { opacity: 0.25; transform: scale(0.7); }
.tile.mid { opacity: 0.6; transform: scale(0.9); }
.tile.on { opacity: 1; transform: translateY(-1.5px) scale(1.1); }
</style>
