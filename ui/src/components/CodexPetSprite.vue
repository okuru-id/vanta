<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useIntervalFn, useMediaQuery } from "@vueuse/core";
import { PET_ROWS, type CodexPose } from "@/lib/pets";

/**
 * Pet Codex: spritesheet 8 kolom × 9 baris (v2: 11 baris), sel 192×208.
 * Satu baris = satu pose; frame diganti tiap ~120 ms.
 */
const props = defineProps<{ sheet: string; pose: CodexPose; animate: boolean }>();

const COLS = 8;
const rows = ref(9);
const frame = ref(0);
const reduced = useMediaQuery("(prefers-reduced-motion: reduce)");

// Jumlah baris dari tinggi gambar (208 px per baris), agar v1 dan v2 sama-sama pas.
watch(() => props.sheet, (src) => {
  const img = new Image();
  img.onload = () => { rows.value = Math.max(9, Math.round(img.naturalHeight / (img.naturalWidth / COLS) * (192 / 208))); };
  img.src = src;
}, { immediate: true });

const moving = computed(() => props.animate && !reduced.value);
const row = computed(() => PET_ROWS[props.pose]);
// Waktu tidur dan menunggu lebih lambat.
const speed = computed(() => (props.pose === "napping" ? 260 : 120));
const timer = useIntervalFn(() => { frame.value = (frame.value + 1) % row.value.frames; }, speed, { immediate: false });
watch([moving, () => props.pose], ([on]) => {
  frame.value = 0;
  if (on) timer.resume();
  else timer.pause();
}, { immediate: true });

const style = computed(() => ({
  backgroundImage: `url("${props.sheet}")`,
  backgroundSize: `${COLS * 100}% ${rows.value * 100}%`,
  backgroundPosition: `${(frame.value / (COLS - 1)) * 100}% ${(row.value.row / (rows.value - 1)) * 100}%`,
}));
</script>

<template>
  <span aria-hidden="true" class="codex-pet h-full bg-no-repeat" :style="style" />
</template>

<style scoped>
.codex-pet {
  aspect-ratio: 192 / 208;
  image-rendering: auto;
}
</style>
