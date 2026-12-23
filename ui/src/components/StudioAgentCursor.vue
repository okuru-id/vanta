<script setup lang="ts">
import { shapeIcons } from "@/lib/studioShapes";
import { computed, onBeforeUnmount, onDeactivated, ref, shallowRef, watch } from "vue";
import { usePreferredReducedMotion } from "@vueuse/core";
import { planSteps, typing, type CursorActivity, type CursorEdit } from "@/lib/studioCursor";
import { fillPaint, isShape } from "@/lib/studioStyle";
import { t } from "@/lib/i18n";
import {
  Brain, Camera, Circle, CodeXml, Component, Frame, Group, LayoutGrid, Maximize2, MousePointer2,
  Move, Palette, Pencil, RotateCw, ScanSearch, Square, Trash2, Type,
} from "@lucide/vue";
import { animate, type JSAnimation } from "animejs/animation";
import { center, rotate, type Box, type Point, type SceneItem, type View } from "@/lib/studio";
import type { StudioRequest } from "@/lib/studioAgent";

const props = defineProps<{
  activity?: StudioRequest;
  // Shown when several agents share the page.
  name?: string;
  color?: string;
  tool?: CursorActivity;
  edit?: CursorEdit;
  items: SceneItem[];
  plane?: HTMLElement;
  view: View;
  width: number;
  height: number;
}>();
const emit = defineEmits<{ building: [value: boolean] }>();
const reduced = usePreferredReducedMotion();
const pointer = ref<HTMLElement>();
// World position of the tip once the agent has touched the design.
const spot = shallowRef<Point>();
const current = shallowRef<{ item: SceneItem; box: Box; action?: CursorActivity }>();
const building = ref(false);
watch(building, value => emit("building", value), { flush: "sync" });
const shown = computed(() => !!props.activity || building.value);
const icons = { ...shapeIcons,
  working: Brain, read: ScanSearch, capture: Camera, code: CodeXml, delete: Trash2,
  text: Type, frame: Frame, rectangle: Square, ellipse: Circle, group: Group, component: Component,
  move: Move, resize: Maximize2, rotate: RotateCw, layout: LayoutGrid, paint: Palette, edit: Pencil,
};
const status = computed(() => {
  const action = props.activity?.action;
  return current.value?.action ?? props.tool ?? (action === "review" ? "read" : action ? "code" : "working");
});
const task = computed(() => current.value?.item.name || ({
  read: t("Membaca desain", "Reading design"), capture: t("Memeriksa hasil", "Checking result"),
  code: t("Menulis kode", "Writing code"), working: t("Merancang", "Designing"),
} as Partial<Record<CursorActivity, string>>)[status.value] || "Agent");
const label = computed(() => props.name ? `${props.name} · ${task.value}` : task.value);
const theme = computed(() => props.color ? { "--primary": props.color, "--primary-foreground": "#ffffff" } : {});
const layers = computed(() => new Map(props.items.map(item => [item.id, item])));
const position = computed(() => {
  if (!shown.value) return { x: 0, y: 0 };
  const id = props.activity?.selection[0]?.id;
  const item = id && layers.value.get(id);
  const { view, width, height } = props;
  const point = spot.value ?? (item ? center(item) : undefined);
  return {
    x: Math.max(20, Math.min(width - 98, point ? view.x + point.x * view.scale : width * .58)),
    y: Math.max(20, Math.min(height - 46, point ? view.y + point.y * view.scale : height * .36)),
  };
});
const outline = computed(() => {
  if (!current.value) return;
  const { box } = current.value, { x, y, scale } = props.view;
  return { left: x + box.x * scale + "px", top: y + box.y * scale + "px", width: box.width * scale + "px",
    height: box.height * scale + "px", transform: `rotate(${box.rotation ?? 0}deg)` };
});

let motion: JSAnimation | undefined;
let frame = 0;
let run = 0;
interface Task { ids: string[]; effects: Map<string, Animation>; actions: CursorEdit["actions"]; before: CursorEdit["before"] }
let queue: Task[] = [];
let playing: Task | undefined;
function release(task: Task) { for (const effect of task.effects.values()) effect.cancel(); }
// Also called when the user touches the canvas, which must show the real design.
function finish() {
  run++;
  cancelAnimationFrame(frame);
  if (playing) release(playing);
  queue.forEach(release);
  queue = [];
  playing = undefined;
  current.value = undefined;
  building.value = false;
}
function stop() {
  finish();
  motion?.cancel();
  motion = undefined;
}
defineExpose({ finish });
onBeforeUnmount(stop);
onDeactivated(stop);
watch(reduced, stop);
watch(() => props.activity?.requestId, id => {
  if (!id) return;
  finish();
  spot.value = undefined;
});

const lineCount = (item: SceneItem) => Math.max(1, Math.round(item.height / (item.fontSize * (item.lineHeight ?? 125) / 100)));
// Paused effects hold each layer in its earlier state until the cursor reaches it.
// They stay on live nodes, so a cloned screenshot always sees the final design.
function hold(node: HTMLElement, item: SceneItem, before: SceneItem | undefined, action: CursorActivity | undefined) {
  const px = (n: number) => n + "px";
  let frames: Keyframe[] | undefined;
  if (item.kind === "text" && (!before || action === "text")) {
    const count = Math.max(2, Math.min(48, item.text.length));
    frames = Array.from({ length: count + 1 }, (_, i) => ({ clipPath: typing(i / count, lineCount(item)).clip, easing: "step-end" }));
  } else if (!before) {
    frames = [{ width: "0px", height: "0px", opacity: 0, offset: 0 }, { opacity: 1, offset: .02 },
      { width: px(item.width), height: px(item.height), opacity: 1, offset: 1 }];
  } else {
    const box = (b: Box) => ({ left: px(b.x), top: px(b.y), width: px(b.width), height: px(b.height), transform: `rotate(${b.rotation ?? 0}deg)` });
    const plain = !before.gradient && !item.gradient && !item.image && !isShape(item.kind);
    const paint = (b: SceneItem) => plain ? { [item.kind === "text" ? "color" : "backgroundColor"]: fillPaint(b) } : {};
    frames = [{ ...box(before), ...paint(before) }, { ...box(item), ...paint(item) }];
  }
  const animation = node.animate(frames, { duration: 1000, fill: "both" });
  animation.pause();
  return animation;
}
// Position inside a rotated box, given as fractions of its size.
function at(box: Box, x: number, y: number) {
  const c = center(box);
  const d = rotate({ x: (x - .5) * box.width, y: (y - .5) * box.height }, box.rotation ?? 0);
  return { x: c.x + d.x, y: c.y + d.y };
}
const mix = (a: number, b: number, p: number) => a + (b - a) * p;
const ease = (p: number) => p < .5 ? 2 * p * p : 1 - (2 - 2 * p) ** 2 / 2;
function tween(duration: number, id: number, update: (progress: number) => void) {
  return new Promise<boolean>(resolve => {
    let start = 0;
    function tick(now: number) {
      if (id !== run) return resolve(false);
      start ||= now;
      const progress = Math.min(1, (now - start) / duration);
      update(progress);
      if (progress < 1) frame = requestAnimationFrame(tick);
      else resolve(true);
    }
    frame = requestAnimationFrame(tick);
  });
}
async function play() {
  const id = run;
  building.value = true;
  while (queue.length) {
    // Keep up with the agent. Few layers are drawn calmly, long queues speed up.
    const duration = Math.max(180, Math.min(900, 9000 / queue.length));
    const task = playing = queue.shift()!;
    const item = layers.value.get(task.ids[0]);
    if (!item) { release(task); continue; }
    const before = task.before.get(item.id), action = task.actions.get(item.id);
    const typed = item.kind === "text" && (!before || action === "text");
    const drawn = !before && !typed;
    const lines = lineCount(item);
    const old = before ?? item;
    const resized = !!before && (before.width !== item.width || before.height !== item.height);
    const grip = resized ? 1 : .5;
    const path = (p: number): { box: Box; tip: Point } => {
      if (typed) { const caret = typing(p, lines); return { box: item, tip: at(item, caret.x, caret.y) }; }
      if (drawn) {
        // The layer grows from its corner. Rotated layers grow along their own axes.
        const box = { ...item, width: item.width * p, height: item.height * p };
        const corner = at(item, 0, 0), half = rotate({ x: box.width / 2, y: box.height / 2 }, item.rotation ?? 0);
        const shift = { x: item.rotation ? corner.x + half.x - box.width / 2 : item.x, y: item.rotation ? corner.y + half.y - box.height / 2 : item.y };
        return { box: { ...box, ...shift }, tip: at(item, p, p) };
      }
      const turn = (item.rotation ?? 0) - (old.rotation ?? 0);
      const box = { x: mix(old.x, item.x, p), y: mix(old.y, item.y, p), width: mix(old.width, item.width, p),
        height: mix(old.height, item.height, p), rotation: (old.rotation ?? 0) + turn * p };
      return { box, tip: at(box, grip, grip) };
    };
    const from = spot.value ?? { x: (props.width * .58 - props.view.x) / props.view.scale, y: (props.height * .36 - props.view.y) / props.view.scale };
    const first = path(0);
    if (before) current.value = { item, box: first.box, action };
    if (!await tween(duration * .35, id, p => {
      spot.value = { x: mix(from.x, first.tip.x, ease(p)), y: mix(from.y, first.tip.y, ease(p)) };
    })) return;
    if (!await tween(duration * .65, id, raw => {
      const p = typed ? raw : ease(raw);
      const { box, tip } = path(p);
      spot.value = tip;
      current.value = { item, box, action };
      for (const effect of task.effects.values()) effect.currentTime = p * 1000;
    })) return;
    release(task);
    playing = undefined;
  }
  current.value = undefined;
  building.value = false;
}

// Visual only. Tools never wait and each batch remains one undo step.
watch(() => props.edit, edit => {
  if (!edit || !props.plane?.isConnected || reduced.value === "reduce" || document.hidden) return finish();
  const nodes = new Map(Array.from(props.plane.querySelectorAll<HTMLElement>("[data-id]"), el => [el.dataset.id, el]));
  const added = new Set(edit.added);
  // A new batch may touch layers that are still waiting for their turn.
  if (queue.some(task => edit.ids.some(id => task.effects.has(id)))) finish();
  for (const { ids, members } of planSteps(edit, props.items)) {
    const effects: Task["effects"] = new Map();
    for (const id of members) {
      const node = nodes.get(id), item = layers.value.get(id), before = edit.before.get(id);
      if (node && item && (before || added.has(id))) effects.set(id, hold(node, item, before, edit.actions.get(id)));
    }
    queue.push({ ids, effects, actions: edit.actions, before: edit.before });
  }
  if (queue.length && !building.value) void play();
}, { flush: "post" });

watch([pointer, position, reduced], ([el, { x, y }, preference], [previous]) => {
  motion?.cancel();
  if (!el) return;
  if (preference === "reduce" || !previous || building.value) {
    el.style.transform = `translateX(${x}px) translateY(${y}px)`;
    return;
  }
  motion = animate(el, { x, y, duration: 230, ease: "outCubic" });
}, { flush: "post" });
</script>

<template>
  <div v-if="outline" aria-hidden="true" class="pointer-events-none absolute outline-2 outline-primary" :style="[theme, outline]" />
  <div v-if="shown" ref="pointer" aria-hidden="true" :style="theme" class="agent-pointer pointer-events-none absolute top-0 left-0 text-primary">
    <div class="tip drop-shadow-sm" :class="{ building }">
      <MousePointer2 class="size-6 -translate-x-1 -translate-y-1 fill-primary stroke-background" :stroke-width="1.5" />
      <span class="absolute top-4 left-4 flex items-center gap-1.5 rounded-lg rounded-tl-sm bg-primary px-2 py-1 text-[11px] font-semibold text-primary-foreground">
        <component :is="icons[status]" class="size-3.5 shrink-0" :stroke-width="2.25" />
        <span class="max-w-48 truncate whitespace-nowrap">{{ label }}</span>
      </span>
    </div>
  </div>
</template>

<style scoped>
@media (prefers-reduced-motion: no-preference) {
  .tip:not(.building) { animation: hover-agent 2.4s ease-in-out infinite alternate; }
  @keyframes hover-agent {
    40% { transform: translate(9px, -6px); }
    75% { transform: translate(5px, 2px); }
    100% { transform: translate(-3px, 3px); }
  }
}
</style>
