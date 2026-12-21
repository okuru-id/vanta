<script lang="ts">
export type Side = "left" | "right" | "top" | "bottom";
</script>

<script setup lang="ts">
import { computed } from "vue";
import { GripVertical, PanelBottom, PanelLeft, PanelRight, PanelTop } from "@lucide/vue";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { t } from "@/lib/i18n";

defineProps<{ grip?: boolean }>();
const side = defineModel<Side>({ required: true });
const sides = computed(() => ({
  left: [PanelLeft, t("Kiri", "Left")],
  top: [PanelTop, t("Atas", "Top")],
  right: [PanelRight, t("Kanan", "Right")],
  bottom: [PanelBottom, t("Bawah", "Bottom")],
} as const));
function dock(e: PointerEvent) {
  const grip = e.currentTarget as HTMLElement;
  if (!grip.hasPointerCapture(e.pointerId)) return;
  const rect = grip.closest("[data-dock-area]")!.getBoundingClientRect();
  const x = (e.clientX - rect.left) / rect.width - .5;
  const y = (e.clientY - rect.top) / rect.height - .5;
  side.value = Math.abs(x) > Math.abs(y) ? (x < 0 ? "left" : "right") : (y < 0 ? "top" : "bottom");
}
</script>

<template>
  <span v-if="grip" class="touch-none cursor-grab p-1 active:cursor-grabbing" :title="t('Seret ke tepi kanvas', 'Drag to canvas edge')"
    @pointerdown.prevent="($event.currentTarget as HTMLElement).setPointerCapture($event.pointerId)" @pointermove="dock">
    <GripVertical class="size-4" />
  </span>
  <ToggleGroup v-else type="single" size="sm" :model-value="side" :aria-label="t('Posisi panel', 'Panel position')"
    @update:model-value="value => { if (value) side = value as Side }">
    <ToggleGroupItem v-for="([icon, label], key) in sides" :key="key" :value="key" :title="label" :aria-label="label">
      <component :is="icon" />
    </ToggleGroupItem>
  </ToggleGroup>
</template>
