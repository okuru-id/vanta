<script setup lang="ts">
import { shapeIcons } from "@/lib/studioShapes";
import { computed, onBeforeUnmount, onDeactivated, ref, watch } from "vue";
import { usePreferredReducedMotion } from "@vueuse/core";
import type { CursorActivity, CursorEdit } from "@/lib/studioCursor";
import {
  Brain, Camera, Circle, CodeXml, Component, Frame, Group, LayoutGrid, Maximize2, MousePointer2,
  Move, Palette, Pencil, RotateCw, ScanSearch, Square, Trash2, Type,
} from "@lucide/vue";
import { animate, type JSAnimation } from "animejs/animation";
import { center, type SceneItem, type View } from "@/lib/studio";
import type { StudioRequest } from "@/lib/studioAgent";

const props = defineProps<{
  activity?: StudioRequest;
  tool?: CursorActivity;
  edit?: CursorEdit;
  items: SceneItem[];
  plane?: HTMLElement;
  view: View;
  width: number;
  height: number;
}>();
const reduced = usePreferredReducedMotion();
const pointer = ref<HTMLElement>();
const target = ref<string>();
const drawing = ref(false);
const shown = computed(() => !!props.activity || drawing.value);
const icons = { ...shapeIcons,
  working: Brain, read: ScanSearch, capture: Camera, code: CodeXml, delete: Trash2,
  text: Type, frame: Frame, rectangle: Square, ellipse: Circle, group: Group, component: Component,
  move: Move, resize: Maximize2, rotate: RotateCw, layout: LayoutGrid, paint: Palette, edit: Pencil,
};
const activityIcon = computed(() => {
  const step = drawing.value && target.value ? props.edit?.actions.get(target.value) : undefined;
  const action = props.activity?.action;
  return icons[step ?? props.tool ?? (action === "review" ? "read" : action ? "code" : "working")];
});
const layers = computed(() => new Map(props.items.map(item => [item.id, item])));
const position = computed(() => {
  if (!shown.value) return { x: 0, y: 0 };
  const id = target.value ?? props.activity?.selection[0]?.id;
  const item = id && layers.value.get(id);
  const { view, width, height } = props;
  const point = item && center(item);
  return {
    x: Math.max(20, Math.min(width - 98, point ? view.x + point.x * view.scale : width * .58)),
    y: Math.max(20, Math.min(height - 46, point ? view.y + point.y * view.scale : height * .36)),
  };
});

let motion: JSAnimation | undefined;
let timer: ReturnType<typeof setTimeout> | undefined;
let effects: Animation[] = [];
function clearEdit() {
  clearTimeout(timer);
  for (const effect of effects) effect.cancel();
  effects = [];
  drawing.value = false;
  target.value = undefined;
}
function stop() {
  clearEdit();
  motion?.cancel();
  motion = undefined;
}
onBeforeUnmount(stop);
onDeactivated(stop);
watch(reduced, stop);
watch(() => props.activity?.requestId, id => {
  if (id || !drawing.value) clearEdit();
});

// Play the committed batch in a few steps without delaying tools or splitting undo.
// Web Animations stay on live nodes, so a cloned screenshot sees the final design.
watch(() => props.edit, edit => {
  clearEdit();
  if (!edit || !props.plane?.isConnected || reduced.value === "reduce") return;
  const ids = edit.ids.filter(id => layers.value.has(id));
  if (!ids.length) return;
  const nodes = new Map(Array.from(props.plane.querySelectorAll<HTMLElement>("[data-id]"), el => [el.dataset.id, el]));
  const added = new Set(edit.added);
  const stride = Math.ceil(ids.length / 6);
  drawing.value = true;
  function step(start: number) {
    if (start >= ids.length) {
      const last = target.value;
      clearEdit();
      if (props.activity) target.value = last;
      return;
    }
    target.value = ids[start];
    timer = setTimeout(() => step(start + stride), 300);
  }
  step(0);
  ids.forEach((id, index) => {
    const node = nodes.get(id);
    if (!node) return;
    const frames = added.has(id)
      ? [{ opacity: 0 }, { opacity: getComputedStyle(node).opacity }]
      : [{ outline: "2px solid var(--primary)" }, { outline: "2px solid transparent" }];
    effects.push(node.animate(frames, {
      delay: Math.floor(index / stride) * 300 + 100, duration: 190,
      fill: added.has(id) ? "backwards" : "none", easing: "ease-out",
    }));
  });
}, { flush: "post" });

watch([pointer, position, reduced], ([el, { x, y }, preference], [previous]) => {
  motion?.cancel();
  if (!el) return;
  if (preference === "reduce" || !previous) {
    el.style.transform = `translateX(${x}px) translateY(${y}px)`;
    return;
  }
  motion = animate(el, { x, y, duration: 230, ease: "outCubic" });
}, { flush: "post" });
</script>

<template>
  <div v-if="shown" ref="pointer" aria-hidden="true" class="agent-pointer pointer-events-none absolute top-0 left-0 text-primary">
    <div class="tip drop-shadow-sm">
      <MousePointer2 class="size-6 -translate-x-1 -translate-y-1 fill-primary stroke-background" :stroke-width="1.5" />
      <span class="absolute top-4 left-4 flex items-center gap-1.5 rounded-lg rounded-tl-sm bg-primary px-2 py-1 text-[11px] font-semibold text-primary-foreground">
        <component :is="activityIcon" class="size-3.5 shrink-0" :stroke-width="2.25" />
        Agent
      </span>
    </div>
  </div>
</template>

<style scoped>
@media (prefers-reduced-motion: no-preference) {
  .tip { animation: hover-agent 2.4s ease-in-out infinite alternate; }
  @keyframes hover-agent {
    40% { transform: translate(9px, -6px); }
    75% { transform: translate(5px, 2px); }
    100% { transform: translate(-3px, 3px); }
  }
}
</style>
