<script setup lang="ts">
import { computed } from "vue";
import { isUi, shapeIcons, shapeSize, type DrawingKind } from "@/lib/studioShapes";
import { isShape, shapePoints } from "@/lib/studioStyle";

const props = defineProps<{ kind: DrawingKind }>();
// Thin shapes are unreadable at icon size. Draw the rest from their real geometry.
const symbol = computed(() => props.kind === "line" || props.kind === "arrow" || props.kind === "doubleArrow" ? shapeIcons[props.kind] : undefined);
const box = computed(() => {
  const { width, height } = shapeSize(props.kind);
  const scale = 18 / Math.max(width, height);
  const w = width * scale, h = Math.max(props.kind === "badge" ? 9 : 12, height * scale);
  return { x: 12 - w / 2, y: 12 - h / 2, w, h };
});
const points = computed(() => {
  const { x, y, w, h } = box.value;
  return isShape(props.kind as "line") ? shapePoints(props.kind as "line").split(" ").map(pair => {
    const [px, py] = pair.split(",").map(Number);
    return `${x + px * w / 100},${y + py * h / 100}`;
  }).join(" ") : undefined;
});
const radius = computed(() => props.kind === "ellipse" || props.kind === "badge" ? box.value.h / 2 : isUi(props.kind) ? 2.5 : 1);
</script>

<template>
  <component :is="symbol" v-if="symbol" class="size-5" />
  <svg v-else viewBox="0 0 24 24" class="size-5" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true">
    <polygon v-if="points" :points="points" />
    <rect v-else :x="box.x" :y="box.y" :width="box.w" :height="box.h" :rx="radius" />
    <path v-if="kind === 'button' || kind === 'badge'" d="M8.5 12h7" />
    <path v-else-if="kind === 'input'" d="M6.5 10.5v3" />
    <path v-else-if="kind === 'card'" d="M7 10h5M7 13h10" />
  </svg>
</template>
