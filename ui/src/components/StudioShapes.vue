<script setup lang="ts">
import { computed, ref } from "vue";
import { GripVertical, PanelBottom, PanelLeft, PanelRight, PanelTop, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { t } from "@/lib/i18n";
import { drawingLabels, type DrawingKind } from "@/lib/studioShapes";
import { shapeClip } from "@/lib/studioStyle";
import { useDb } from "@/lib/db";

defineProps<{ active?: DrawingKind }>();
defineEmits<{ choose: [kind: DrawingKind]; close: [] }>();
const labels = computed(drawingLabels);
const sides = computed(() => ({
  left: [PanelLeft, t("Kiri", "Left")],
  top: [PanelTop, t("Atas", "Top")],
  right: [PanelRight, t("Kanan", "Right")],
  bottom: [PanelBottom, t("Bawah", "Bottom")],
} as const));
type Side = keyof typeof sides.value;
const side = useDb<Side>("vanta-studio-shapes-side", "left");
const panel = ref<HTMLElement>();
function dock(e: PointerEvent) {
  const grip = e.currentTarget as HTMLElement;
  if (!grip.hasPointerCapture(e.pointerId)) return;
  const rect = panel.value!.parentElement!.getBoundingClientRect();
  const x = (e.clientX - rect.left) / rect.width - .5;
  const y = (e.clientY - rect.top) / rect.height - .5;
  side.value = Math.abs(x) > Math.abs(y) ? (x < 0 ? "left" : "right") : (y < 0 ? "top" : "bottom");
}
</script>

<template>
  <div ref="panel" role="group" :aria-label="t('Bentuk', 'Shapes')" :data-side="side"
    class="palette pointer-events-auto absolute flex max-h-full max-w-full flex-col gap-1 rounded-xl border bg-popover p-1.5 text-popover-foreground shadow-lg">
    <div class="flex items-center justify-between gap-1">
      <span class="touch-none cursor-grab p-1 active:cursor-grabbing" :title="t('Seret ke tepi kanvas', 'Drag to canvas edge')"
        @pointerdown.prevent="($event.currentTarget as HTMLElement).setPointerCapture($event.pointerId)" @pointermove="dock">
        <GripVertical class="size-4" />
      </span>
      <ToggleGroup type="single" size="sm" :model-value="side" :aria-label="t('Posisi panel', 'Panel position')"
        @update:model-value="value => { if (value) side = value as Side }">
        <ToggleGroupItem v-for="([icon, label], key) in sides" :key="key" :value="key" :title="label" :aria-label="label">
          <component :is="icon" />
        </ToggleGroupItem>
      </ToggleGroup>
      <Button size="icon-xs" variant="ghost" :aria-label="t('Tutup', 'Close')" @click="$emit('close')"><X /></Button>
    </div>
    <div class="choices grid grid-cols-5 gap-1 overflow-auto">
      <Button v-for="(label, kind) in labels" :key="kind" :variant="active === kind ? 'default' : 'ghost'"
        :aria-pressed="active === kind" :aria-label="label" :title="label" size="icon-sm" class="justify-self-center" @click="$emit('choose', kind)">
        <span class="block bg-current" :class="kind === 'line' ? 'h-0.5 w-5' : 'size-4'"
          :style="{ clipPath: shapeClip(kind), borderRadius: kind === 'ellipse' ? '50%' : undefined }" />
      </Button>
    </div>
    <p class="text-center text-xs text-muted-foreground">{{ t("Seret di kanvas untuk menggambar", "Drag on canvas to draw") }}</p>
  </div>
</template>

<style scoped>
.palette[data-side=left] { left: 0; top: 50%; transform: translateY(-50%); }
.palette[data-side=right] { right: 0; top: 50%; transform: translateY(-50%); }
.palette:is([data-side=top], [data-side=bottom]) { left: 50%; transform: translateX(-50%); }
.palette[data-side=top] { top: 0; }
.palette[data-side=bottom] { bottom: 0; }
.palette:is([data-side=top], [data-side=bottom]) .choices { grid-template-columns: repeat(7, 2.25rem); }
</style>
