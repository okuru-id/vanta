<script setup lang="ts">
/**
 * Pembungkus TabsList: menambahkan "pil" yang bergeser ke tab aktif.
 * Posisi pil diukur dari tab aktif, jadi daftar tab yang membungkus (flex-wrap) tetap benar.
 * File di components/ui/ tidak diubah.
 */
import type { HTMLAttributes } from "vue";
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { useMutationObserver, useResizeObserver } from "@vueuse/core";
import { cn } from "cn";
import { TabsList } from "@/components/ui/tabs";

const props = defineProps<{
  class?: HTMLAttributes["class"];
  pillClass?: HTMLAttributes["class"];
}>();

const list = ref<{ $el?: HTMLElement } | HTMLElement | null>(null);
const root = computed<HTMLElement | undefined>(() => (list.value as { $el?: HTMLElement } | null)?.$el ?? (list.value as HTMLElement | null) ?? undefined);
/** Ukuran dan posisi tab aktif relatif terhadap TabsList; w = 0 berarti belum ada tab aktif. */
const box = ref({ x: 0, y: 0, w: 0, h: 0 });

let measureFrame = 0;

function measure() {
  measureFrame = 0;
  const active = root.value?.querySelector<HTMLElement>('[role="tab"][data-state="active"]');
  if (!root.value || !active) {
    if (box.value.w) box.value = { x: 0, y: 0, w: 0, h: 0 };
    return;
  }
  const next = { x: active.offsetLeft, y: active.offsetTop, w: active.offsetWidth, h: active.offsetHeight };
  const cur = box.value;
  if (next.x === cur.x && next.y === cur.y && next.w === cur.w && next.h === cur.h) return;
  box.value = next;
}

function scheduleMeasure() {
  if (measureFrame) return;
  measureFrame = requestAnimationFrame(measure);
}

onMounted(() => nextTick(measure));
onBeforeUnmount(() => {
  if (measureFrame) cancelAnimationFrame(measureFrame);
  measureFrame = 0;
});
// Tab berubah status, tab baru muncul, atau ukuran daftar berubah.
useMutationObserver(root, scheduleMeasure, { attributes: true, attributeFilter: ["data-state"], childList: true, characterData: true, subtree: true });
useResizeObserver(root, scheduleMeasure);
</script>

<template>
  <TabsList ref="list" :class="cn('relative', props.class)">
    <!-- v-if: pil dibuat langsung di posisi yang benar, jadi tidak ada gerak dari 0 saat halaman dibuka. -->
    <span
      v-if="box.w"
      aria-hidden="true"
      :class="cn('tabs-pill pointer-events-none absolute top-0 left-0 rounded-md', props.pillClass)"
      :style="{ width: `${box.w}px`, height: `${box.h}px`, transform: `translate3d(${box.x}px, ${box.y}px, 0)` }"
    />
    <slot />
  </TabsList>
</template>

<style scoped>
.tabs-pill {
  background: var(--tabs-pill);
  box-shadow: var(--tabs-pill-shadow, 0 1px 2px 0 rgb(0 0 0 / 0.06));
  transition:
    transform 0.16s cubic-bezier(0.4, 0, 0.2, 1),
    width 0.16s cubic-bezier(0.4, 0, 0.2, 1),
    height 0.16s cubic-bezier(0.4, 0, 0.2, 1);
}
/* Tab berada di atas pil; tab aktif tidak mengecat latar sendiri. */
:deep([data-slot="tabs-trigger"]) {
  position: relative;
  z-index: 1;
}
:deep([data-slot="tabs-trigger"][data-state="active"]) {
  background: transparent;
  box-shadow: none;
}
@media (prefers-reduced-motion: reduce) {
  .tabs-pill {
    transition: none;
  }
}
</style>
