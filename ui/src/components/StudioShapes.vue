<script setup lang="ts">
import { X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import StudioDock, { type Side } from "./StudioDock.vue";
import StudioShapePicker from "./StudioShapePicker.vue";
import { t } from "@/lib/i18n";
import type { DrawingKind } from "@/lib/studioShapes";
import { useDb } from "@/lib/db";

defineProps<{ active?: DrawingKind }>();
defineEmits<{ choose: [kind: DrawingKind]; close: [] }>();
const side = useDb<Side>("vanta-studio-shapes-side", "left");
</script>

<template>
  <div role="group" :aria-label="t('Bentuk', 'Shapes')" :data-side="side"
    class="palette pointer-events-auto absolute flex max-h-full max-w-full flex-col gap-2 rounded-xl border bg-popover p-2 text-popover-foreground shadow-lg">
    <div class="flex items-center gap-1">
      <StudioDock v-model="side" grip />
      <h3 class="mr-auto text-xs font-semibold">{{ t("Bentuk", "Shapes") }}</h3>
      <Button size="icon-xs" variant="ghost" :aria-label="t('Tutup', 'Close')" @click="$emit('close')"><X /></Button>
    </div>
    <StudioShapePicker :active="active" class="min-h-0 overflow-auto" @choose="$emit('choose', $event)" />
  </div>
</template>

<style scoped>
.palette[data-side=left] { left: 0; top: 50%; transform: translateY(-50%); }
.palette[data-side=right] { right: 0; top: 50%; transform: translateY(-50%); }
.palette:is([data-side=left], [data-side=right]) { width: 12.25rem; }
.palette:is([data-side=top], [data-side=bottom]) { left: 50%; transform: translateX(-50%); width: max-content; }
.palette[data-side=top] { top: 0; }
.palette[data-side=bottom] { bottom: 0; }
</style>
