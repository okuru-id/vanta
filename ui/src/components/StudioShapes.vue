<script setup lang="ts">
import { computed } from "vue";
import { X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import StudioDock, { type Side } from "./StudioDock.vue";
import { t } from "@/lib/i18n";
import { drawingLabels, isPreset, type DrawingKind } from "@/lib/studioShapes";
import { shapeClip } from "@/lib/studioStyle";
import { useDb } from "@/lib/db";

defineProps<{ active?: DrawingKind }>();
defineEmits<{ choose: [kind: DrawingKind]; close: [] }>();
const labels = computed(drawingLabels);
const side = useDb<Side>("vanta-studio-shapes-side", "left");
</script>

<template>
  <div role="group" :aria-label="t('Bentuk', 'Shapes')" :data-side="side"
    class="palette pointer-events-auto absolute flex max-h-full max-w-full flex-col gap-1 rounded-xl border bg-popover p-1.5 text-popover-foreground shadow-lg">
    <div class="flex items-center justify-between gap-1">
      <StudioDock v-model="side" grip />
      <StudioDock v-model="side" />
      <Button size="icon-xs" variant="ghost" :aria-label="t('Tutup', 'Close')" @click="$emit('close')"><X /></Button>
    </div>
    <div class="choices grid grid-cols-5 gap-1 overflow-auto">
      <Button v-for="(label, kind) in labels" :key="kind" :variant="active === kind ? 'default' : 'ghost'"
        :aria-pressed="active === kind" :aria-label="label" :title="label" size="icon-sm" class="justify-self-center" @click="$emit('choose', kind)">
        <span v-if="isPreset(kind)" class="block w-5" :class="{
          button: 'h-3 rounded-xs bg-current', pill: 'h-2.5 rounded-full bg-current',
          input: 'h-3 rounded-xs border border-current', card: 'h-4 rounded-sm border border-current border-b-4',
        }[kind]" />
        <span v-else class="block bg-current" :class="kind === 'line' ? 'h-0.5 w-5' : 'size-4'"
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
.palette:is([data-side=top], [data-side=bottom]) .choices { grid-template-columns: repeat(8, minmax(2rem, 2.25rem)); }
</style>
