<script lang="ts">
import { ref } from "vue";

// Satu listener global untuk semua SpinIcon agar hemat memori/event listener.
const docVisible = ref(typeof document === "undefined" || !document.hidden);
const reducedMotion = ref(false);
let listenersReady = false;

function ensureSpinListeners() {
  if (listenersReady || typeof window === "undefined" || typeof document === "undefined") return;
  listenersReady = true;
  docVisible.value = !document.hidden;
  document.addEventListener("visibilitychange", () => {
    docVisible.value = !document.hidden;
  });
  if (typeof window.matchMedia === "function") {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    reducedMotion.value = mq.matches;
    mq.addEventListener("change", (event) => {
      reducedMotion.value = event.matches;
    });
  }
}
</script>

<script setup lang="ts">
import { onUnmounted, ref as localRef, watch } from "vue";
import { animate, type JSAnimation } from "animejs/animation";

const props = withDefaults(
  defineProps<{
    spinning?: boolean;
    duration?: number;
  }>(),
  {
    spinning: false,
    duration: 900,
  },
);

ensureSpinListeners();

// Jalankan putaran melalui Anime.js JS engine pada <span> wrapper (bukan CSS @keyframes
// langsung pada <svg>) dengan batas 24 fps agar hemat CPU dan bebas bug ghost/layer
// compositing WebKitGTK saat state loading/disabled berubah.
const SPIN_FPS = 24;

const rootEl = localRef<HTMLElement | null>(null);
let spinAnim: JSAnimation | null = null;

function dispose() {
  if (!spinAnim) return;
  spinAnim.revert(false);
  spinAnim = null;
}

watch(
  [() => props.spinning, () => props.duration, reducedMotion, rootEl],
  ([spinning, duration, reduced, el]) => {
    dispose();
    if (!spinning || reduced || !el) return;
    spinAnim = animate(el, {
      rotate: { from: 0, to: 360 },
      duration,
      ease: "linear",
      frameRate: SPIN_FPS,
      composition: "none",
      autoplay: docVisible.value,
      loop: true,
    });
  },
  { immediate: true, flush: "post" },
);

watch(docVisible, (visible) => {
  if (!spinAnim) return;
  if (visible) spinAnim.play();
  else spinAnim.pause();
});

onUnmounted(dispose);
</script>

<template>
  <span ref="rootEl" class="inline-flex shrink-0 items-center justify-center">
    <slot />
  </span>
</template>
