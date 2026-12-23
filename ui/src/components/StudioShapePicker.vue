<script setup lang="ts">
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { drawingLabels, shapeKeys, type DrawingKind } from "@/lib/studioShapes";
import StudioShapeIcon from "./StudioShapeIcon.vue";

defineProps<{ active?: DrawingKind }>();
const emit = defineEmits<{ choose: [kind: DrawingKind] }>();
const labels = computed(drawingLabels);
const groups = computed<{ label: string; named?: boolean; kinds: DrawingKind[] }[]>(() => [
  { label: t("Dasar", "Basic"), kinds: ["rectangle", "ellipse", "triangle", "diamond", "star", "pentagon", "hexagon", "octagon", "cross", "chevron"] },
  { label: t("Garis", "Lines"), kinds: ["line", "arrow", "doubleArrow"] },
  { label: t("Penanda", "Callouts"), kinds: ["callout", "tooltip", "tag", "bookmark", "ribbon"] },
  { label: t("Elemen UI", "UI elements"), named: true, kinds: ["button", "badge", "input", "card"] },
]);
const title = (kind: DrawingKind) => labels.value[kind] + (shapeKeys[kind] ? ` (${shapeKeys[kind]})` : "");
</script>

<template>
  <div class="flex flex-wrap gap-x-4 gap-y-2">
    <section v-for="group in groups" :key="group.label" class="group-section w-44">
      <h4 class="mb-1 text-[11px] font-medium text-muted-foreground">{{ group.label }}</h4>
      <div class="grid gap-1" :class="group.named ? 'grid-cols-2' : 'grid-cols-5'">
        <Button v-for="kind in group.kinds" :key="kind" :variant="active === kind ? 'default' : 'ghost'" size="sm"
          class="min-w-0 text-xs" :class="group.named ? 'justify-start gap-1.5 px-1.5' : 'px-0'"
          :aria-pressed="active === kind" :aria-label="labels[kind]" :title="title(kind)" @click="emit('choose', kind)">
          <StudioShapeIcon :kind="kind" /><span v-if="group.named" class="truncate">{{ labels[kind] }}</span>
        </Button>
      </div>
    </section>
  </div>
</template>
