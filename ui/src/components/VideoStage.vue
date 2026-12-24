<script setup lang="ts">
// Panggung pratinjau: 100% = pas dengan panel, lalu bisa diperbesar dan digeser.
import { computed, ref, useTemplateRef } from "vue";
import { useElementSize } from "@vueuse/core";
import { ZoomIn, ZoomOut } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

/** `ratio` = lebar / tinggi. `wheel` mati saat halaman digulir; Ctrl+scroll tetap memperbesar. */
const props = defineProps<{ ratio: number; wheel: boolean }>();
const MAX = 8;
const stage = useTemplateRef<HTMLElement>("stage");
const { width, height } = useElementSize(stage);
const zoom = ref(1);
const pan = ref({ x: 0, y: 0 });
const size = computed(() => {
  const w = Math.min(width.value, height.value * props.ratio) * zoom.value;
  return { w, h: w / props.ratio };
});
const clamp = (value: number, limit: number) => Math.max(-limit, Math.min(limit, value));
/** Gambar tidak bisa digeser melewati tepinya, juga setelah panel berubah ukuran. */
const offset = computed(() => ({
  x: clamp(pan.value.x, Math.max(0, (size.value.w - width.value) / 2)),
  y: clamp(pan.value.y, Math.max(0, (size.value.h - height.value) / 2)),
}));
const box = computed(() => ({
  width: `${size.value.w}px`, height: `${size.value.h}px`,
  left: `${(width.value - size.value.w) / 2 + offset.value.x}px`, top: `${(height.value - size.value.h) / 2 + offset.value.y}px`,
}));
/** Titik (x, y) dari tengah panggung tetap di tempatnya. */
function zoomBy(factor: number, x = 0, y = 0) {
  const next = Math.max(1, Math.min(MAX, zoom.value * factor)), scale = next / zoom.value, from = offset.value;
  zoom.value = next;
  pan.value = { x: x - (x - from.x) * scale, y: y - (y - from.y) * scale };
}
function onWheel(event: WheelEvent) {
  if (!props.wheel && !event.ctrlKey) return;
  event.preventDefault();
  const rect = stage.value!.getBoundingClientRect();
  zoomBy(Math.exp(-event.deltaY * .002), event.clientX - rect.left - rect.width / 2, event.clientY - rect.top - rect.height / 2);
}
let grab: { x: number; y: number } | undefined;
const dragging = ref(false);
function down(event: PointerEvent) {
  if (zoom.value === 1 || event.button > 1) return;
  event.preventDefault();
  stage.value!.setPointerCapture(event.pointerId);
  grab = { x: event.clientX - offset.value.x, y: event.clientY - offset.value.y };
  dragging.value = true;
}
function move(event: PointerEvent) {
  if (grab) pan.value = { x: event.clientX - grab.x, y: event.clientY - grab.y };
}
function up() {
  grab = undefined;
  dragging.value = false;
}
</script>

<template>
  <section class="flex h-full min-w-0 flex-col gap-3 bg-muted/40 p-3" :aria-label="t('Pratinjau', 'Preview')">
    <div ref="stage" class="relative min-h-0 flex-1 overflow-hidden" :class="zoom > 1 && ['touch-none', dragging ? 'cursor-grabbing' : 'cursor-grab']"
      @wheel="onWheel" @pointerdown="down" @pointermove="move" @lostpointercapture="up" @dblclick="zoom = 1">
      <div class="absolute" :style="box"><slot /></div>
    </div>
    <div class="@container flex flex-wrap items-center justify-center gap-x-3 gap-y-2">
      <slot name="controls" />
      <div class="flex items-center">
        <AppTooltip :text="t('Perkecil pratinjau', 'Zoom the preview out')">
          <Button type="button" variant="ghost" size="icon-sm" :disabled="zoom === 1" :aria-label="t('Perkecil pratinjau', 'Zoom the preview out')" @click="zoomBy(1 / 1.25)"><ZoomOut /></Button>
        </AppTooltip>
        <AppTooltip :text="t('Paskan ke panel', 'Fit to the panel')">
          <Button type="button" variant="ghost" size="sm" class="w-14 px-0 tabular-nums" @click="zoom = 1">{{ Math.round(zoom * 100) }}%</Button>
        </AppTooltip>
        <AppTooltip :text="t('Perbesar pratinjau', 'Zoom the preview in')">
          <Button type="button" variant="ghost" size="icon-sm" :disabled="zoom === MAX" :aria-label="t('Perbesar pratinjau', 'Zoom the preview in')" @click="zoomBy(1.25)"><ZoomIn /></Button>
        </AppTooltip>
      </div>
    </div>
  </section>
</template>
