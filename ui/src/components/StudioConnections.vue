<script setup lang="ts">
import { computed } from "vue";
import { ArrowRight } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { bounds, center, type Point, type SceneItem, type View } from "@/lib/studio";
import { port, type PrototypeGraph } from "@/lib/studioPrototype";

const props = defineProps<{
  graph: PrototypeGraph;
  view: View;
  selected?: SceneItem;
  dragging?: { point: Point; target?: SceneItem };
  hand: boolean;
}>();
const emit = defineEmits<{ start: [event: PointerEvent] }>();
const active = computed(() => props.selected && props.graph.sources.get(props.selected.id));
function screen(point: Point) {
  const { x, y, scale } = props.view;
  return { x: x + point.x * scale, y: y + point.y * scale };
}
const boxes = computed(() => [...props.graph.screens.values()].map(frame => ({ ...bounds([frame]), id: frame.id })));
function side(source: SceneItem) {
  const link = props.graph.links.get(source.id);
  const target = link && "target" in link && props.graph.screens.get(link.target);
  return target && center(target).x < center(source).x ? -1 : 1;
}
function path(source: SceneItem, target: SceneItem | undefined, cursor?: Point) {
  const direction = target ? center(target).x < center(source).x ? -1 : 1 : side(source);
  const from = port(source, direction);
  const to = target ? port(target, direction === 1 ? -1 : 1) : cursor!;
  const a = screen(from), b = screen(to);
  // Route long return links below intervening screens so their content stays readable.
  const owner = props.graph.owners.get(source.id);
  const obstacles = target && boxes.value.filter(box => box.id !== owner && box.id !== target.id &&
    box.x < Math.max(from.x, to.x) && box.x + box.width > Math.min(from.x, to.x) &&
    box.y < Math.max(from.y, to.y) && box.y + box.height > Math.min(from.y, to.y));
  if (target && owner && !target.rotation && obstacles?.length) {
    const parent = props.graph.screens.get(owner)!;
    const end = screen({ x: center(target).x, y: target.y + target.height });
    const box = bounds([...obstacles, parent, target]);
    const y = screen({ x: 0, y: box.y + box.height }).y + 24;
    const x = screen(port(parent, direction)).x + direction * 14;
    const r = direction * 10;
    const d = `M${a.x},${a.y} H${x - r} q${r},0 ${r},10 V${y - 10} q0,10 ${r},10 H${end.x - r} q${r},0 ${r},-10 V${end.y}`;
    return { a, d, arrow: `M${end.x - 4},${end.y + 8} l4,-8 l4,8` };
  }
  const bend = direction * Math.max(20, Math.min(140, Math.hypot(b.x - a.x, b.y - a.y) * .42));
  const d = `M${a.x},${a.y} C${a.x + bend},${a.y} ${b.x - bend},${b.y} ${b.x},${b.y}`;
  const arrow = `M${b.x - direction * 8},${b.y - 4} L${b.x},${b.y} ${b.x - direction * 8},${b.y + 4}`;
  return { a, d, arrow };
}
const lines = computed(() => {
  const result = [];
  for (const [id, link] of props.graph.links) {
    if (!("target" in link) || props.dragging && id === active.value?.id) continue;
    const source = props.graph.sources.get(id)!;
    const target = props.graph.screens.get(link.target)!;
    result.push({ id, ...path(source, target), overlay: link.action === "overlay" });
  }
  return result;
});
const preview = computed(() => active.value && props.dragging && path(active.value, props.dragging.target, props.dragging.point));
const handle = computed(() => active.value && screen(port(active.value, side(active.value))));
function chooseAction() { document.getElementById("studio-click")?.focus(); }
</script>

<template>
  <svg class="connections pointer-events-none absolute inset-0 size-full" fill="none" stroke="currentColor"
    stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <g v-for="line in lines" :key="line.id" :opacity="!active || line.id === active.id ? 1 : .7" stroke-width="2">
      <path :d="line.d" :stroke-dasharray="line.overlay ? '5 5' : undefined" />
      <circle :cx="line.a.x" :cy="line.a.y" r="3" fill="currentColor" />
      <path :d="line.arrow" />
    </g>
    <g v-if="preview" stroke-width="2">
      <path :d="preview.d" />
      <path v-if="dragging?.target" :d="preview.arrow" />
    </g>
  </svg>
  <Button v-if="handle && !hand && graph.screens.size > 1" size="icon-xs" data-port
    :style="{ left: handle.x + 'px', top: handle.y + 'px' }"
    class="absolute size-5 -translate-1/2 cursor-crosshair touch-none rounded-full border-2 border-white bg-blue-600 text-white shadow-sm hover:bg-blue-500"
    :title="t('Seret ke frame tujuan', 'Drag to destination frame')" :aria-label="t('Hubungkan ke frame', 'Connect to frame')"
    @pointerdown.prevent.stop="emit('start', $event)" @keydown.space.stop @click="chooseAction">
    <ArrowRight class="size-3!" :class="{ 'rotate-180': active && side(active) === -1 }" />
  </Button>
</template>

<style scoped>
.connections { color: #3489ff; }
</style>
