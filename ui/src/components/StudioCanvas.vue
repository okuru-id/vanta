<script setup lang="ts">
import StudioShape from "./StudioShape.vue";
import { computed, onActivated, onDeactivated, onMounted, ref, shallowRef, watch } from "vue";
import { refAutoReset, useElementSize, useEventListener } from "@vueuse/core";
import { Component, Diamond, Frame, ImagePlus, Play, RotateCw } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { useImageSource } from "@/lib/studioAssets";
import { useStudioDrop } from "@/lib/studioDrop";
import { FONTS } from "@/lib/theme";
import type { DrawingKind } from "@/lib/studioShapes";
import { isShape, layerStyle, shapeClip } from "@/lib/studioStyle";
import { captureDesign } from "@/lib/studioScreenshot";
import { frameAt, type PrototypeGraph } from "@/lib/studioPrototype";
import type { CursorActivity, CursorEdit } from "@/lib/studioCursor";
import type { StudioRequest } from "@/lib/studioAgent";
import StudioAgentCursor from "./StudioAgentCursor.vue";
import StudioConnections from "./StudioConnections.vue";
import {
  bounds, center, drawingBox, layout, marquee, moveLayers, pick, reflow, reorderInFlow, resizeLayers, roots, rotateLayers, snapDelta, subtree, zoomAt,
  type Box, type CanvasOptions, type Guides, type Handle, type Layer, type MeasureText, type Point, type SceneItem, type View,
} from "@/lib/studio";

const source = useImageSource();
const props = defineProps<{ drawing?: DrawingKind; activity?: StudioRequest; layers: Layer[]; measure: MeasureText; options: CanvasOptions; hand: boolean; prototype?: PrototypeGraph }>();
const emit = defineEmits<{
  draw: [box: Box, start: Point];
  commit: [layers: Layer[]];
  editText: [id: string];
  connect: [source: string, target: string];
  dropImages: [files: File[] | string[], point: Point];
}>();
const selection = defineModel<string[]>("selection", { required: true });
const viewport = defineModel<View | null>("view", { required: true });
const view = computed(() => viewport.value ?? { x: 0, y: 0, scale: 1 });
const canvas = ref<HTMLElement>();
const over = useStudioDrop(canvas, (files, point) => {
  const rect = canvas.value!.getBoundingClientRect();
  if (!drag) emit("dropImages", files, world({ x: point.x - rect.left, y: point.y - rect.top }));
});
const plane = ref<HTMLElement>();
const toolbar = ref<HTMLElement>();
const { width, height: fullHeight } = useElementSize(canvas);
const { height: toolbarHeight } = useElementSize(toolbar, undefined, { box: "border-box" });
// Pan and draw across the whole canvas, but center and fit objects above the toolbar.
const height = computed(() => Math.max(0, fullHeight.value - toolbarHeight.value));
const saved = computed(() => layout(props.layers));
const draft = shallowRef<Layer[]>();
const scene = computed(() => draft.value ? layout(reflow(draft.value, props.measure)) : saved.value);
const visible = computed(() => scene.value.filter(l => !l.concealed));
const labels = computed(() => {
  const { showNames } = props.options;
  const start = props.prototype?.start;
  if (!showNames && !start) return [];
  return visible.value.filter(item => {
    if (item.rotation || item.outerGroup || item.instanceRoot) return false;
    if (!showNames) return item.id === start;
    return item.kind === "frame" || (!item.parent && (item.component || item.instance));
  });
});
const selected = computed(() => visible.value.filter(l => selection.value.includes(l.id)));
const selectionBox = computed(() => selected.value.length > 1 ? bounds(selected.value) : selected.value[0]);
const padding = computed(() => selected.value.length === 1 ? selected.value[0].autoLayout : undefined);
const handles: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];
const guides = shallowRef<Guides>({});
const area = shallowRef<Box>();
const connection = shallowRef<{ point: Point; target?: SceneItem }>();
const panning = ref(false);
const space = ref(false);
const handTool = computed(() => props.hand || space.value || panning.value);

function focus() { canvas.value?.focus({ preventScroll: true }); }
function zoom(factor: number, x = width.value / 2, y = height.value / 2) {
  if (!drag) viewport.value = zoomAt(view.value, factor, x, y);
}
let pendingFit: { box: Box; magnify: boolean } | undefined;
function fit(items: Box[] = visible.value, magnify = false) {
  if (!items.length || !canvas.value) return;
  const box = bounds(items);
  const w = width.value, h = height.value;
  // A cached canvas can receive Studio edits while ResizeObserver reports zero.
  if (!w || !h) {
    pendingFit = { box, magnify };
    return;
  }
  const scale = Math.max(.05, Math.min(magnify ? 6 : 1, (w - 96) / box.width, (h - 118) / box.height));
  viewport.value = { x: w / 2 - center(box).x * scale, y: h / 2 - center(box).y * scale, scale };
}
function fitSelection() {
  if (selected.value.length) fit(selected.value, true);
}
function world(point: Point) {
  return { x: (point.x - view.value.x) / view.value.scale, y: (point.y - view.value.y) / view.value.scale };
}
function midpoint() { return world({ x: width.value / 2, y: height.value / 2 }); }
function reveal(items: Box[]) {
  if (!items.length) return;
  const box = bounds(items);
  const c = center(box);
  const offset = midpoint();
  if (Math.abs(c.x - offset.x) * view.value.scale > width.value / 2 - 30 ||
      Math.abs(c.y - offset.y) * view.value.scale > height.value / 2 - 30) fit(items);
}

// Keep the same design point in the center as the sidebar or window changes size.
watch([width, height], ([w, h], [oldW, oldH]) => {
  if (pendingFit && w && h) {
    const { box, magnify } = pendingFit;
    pendingFit = undefined;
    fit([box], magnify);
    return;
  }
  if (!viewport.value || !oldW || !oldH || !w || !h || drag) return;
  viewport.value = { ...view.value, x: view.value.x + (w - oldW) / 2, y: view.value.y + (h - oldH) / 2 };
});

function wheel(event: WheelEvent) {
  const rect = canvas.value!.getBoundingClientRect();
  zoom(Math.exp(-event.deltaY * .002), event.clientX - rect.left, event.clientY - rect.top);
}
const px = (n: number) => n + "px";
function screenBox(box: Box) {
  const { x, y, scale } = view.value;
  return {
    left: px(x + box.x * scale), top: px(y + box.y * scale),
    width: px(box.width * scale), height: px(box.height * scale), transform: `rotate(${box.rotation ?? 0}deg)`,
  };
}
function handleStyle(handle: Handle, rotation = 0) {
  const index = (handles.indexOf(handle) + Math.round(rotation / 45)) % 4;
  return {
    left: handle.includes("w") ? "0" : handle.includes("e") ? "100%" : "50%",
    top: handle.includes("n") ? "0" : handle.includes("s") ? "100%" : "50%",
    cursor: ["nwse-resize", "ns-resize", "nesw-resize", "ew-resize"][(index + 4) % 4],
  };
}

const pattern = computed(() => {
  const { scale, x, y } = view.value;
  let step = (props.options.grid ? Math.max(1, props.options.spacing) : 20) * scale;
  while (step < (props.options.grid ? 4 : 10)) step *= 2;
  return { backgroundPosition: px(x) + " " + px(y), backgroundSize: px(step) + " " + px(step) };
});
function ticks(origin: number, length: number) {
  const raw = 60 / view.value.scale;
  const base = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 5, 10].find(n => base * n >= raw)! * base;
  const result = [];
  for (let i = Math.floor(-origin / view.value.scale / step); ; i++) {
    const pos = origin + i * step * view.value.scale;
    if (pos > length) break;
    result.push({ value: i * step, pos, interval: step * view.value.scale / 5 });
  }
  return result;
}
const horizontal = computed(() => ticks(view.value.x, width.value));
const vertical = computed(() => ticks(view.value.y, fullHeight.value));

type Action = "draw" | "move" | "pan" | "marquee" | "rotate" | "connect" | Handle;
interface Drag {
  pointer: number;
  action: Action;
  start: Point;
  origin: View;
  ids: string[];
  click: string[];
  items: SceneItem[];
  targets: Box[];
  moved: boolean;
}
let drag: Drag | undefined;
function position(e: PointerEvent) {
  const rect = canvas.value!.getBoundingClientRect();
  return { x: e.clientX - rect.left, y: e.clientY - rect.top };
}

function doubleClick(e: MouseEvent) {
  if (props.prototype || props.drawing) return;
  // Pointer capture routes the click to the canvas even when it began on a text layer.
  const hit = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-layer="text"]');
  if (hit?.dataset.id && !handTool.value) emit("editText", hit.dataset.id);
}

function start(e: PointerEvent, action?: Action, frameId?: string) {
  if (drag || e.button > 1) return;
  focus();
  const hit = frameId ?? (e.target as Element).closest<HTMLElement>("[data-id]")?.dataset.id;
  const child = saved.value.find(l => l.id === hit);
  const item = child?.instanceRoot ? saved.value.find(l => l.id === child.instanceRoot) : child;
  const ids = selection.value;
  let next = ids, click = ids;
  if (e.button === 1 || handTool.value) action = "pan";
  else if (props.drawing) action = "draw";
  if (!action) {
    const id = item && !(e.ctrlKey || e.metaKey || ids.includes(item.id)) ? item.outerGroup ?? item.id : item?.id;
    click = id ? pick(saved.value, ids, id, e.shiftKey) : e.shiftKey ? ids : [];
    if (props.prototype && id) {
      selection.value = click;
      return;
    }
    if (id && (frameId || id !== hit || (item?.kind !== "frame" && !item?.autoLayout) || ids.includes(id))) {
      action = "move";
      next = ids.includes(id) ? ids : click;
    } else {
      action = "marquee";
      next = e.shiftKey ? ids : [];
    }
  }
  const items = saved.value.filter(l => next.includes(l.id));
  if (action !== "draw" && action !== "pan" && action !== "marquee" && !items.length) return;
  selection.value = next;
  let targets: Box[] = [];
  if (action !== "draw" && action !== "pan" && action !== "marquee") {
    const moving = subtree(props.layers, next);
    targets = saved.value.filter(l => !l.concealed && !moving.has(l.id) && l.kind !== "group").map(l => bounds([l]));
  }
  drag = { pointer: e.pointerId, action, start: position(e), origin: view.value, ids, click, items, targets, moved: false };
  panning.value = action === "pan";
  canvas.value!.setPointerCapture(e.pointerId);
}

function move(e: PointerEvent) {
  if (!drag || e.pointerId !== drag.pointer) return;
  const { start, origin, action, items, targets } = drag;
  const point = position(e);
  const dx = point.x - start.x, dy = point.y - start.y;
  if (!drag.moved && Math.hypot(dx, dy) < 3) return;
  drag.moved = true;
  if (action === "pan") {
    viewport.value = { ...origin, x: origin.x + dx, y: origin.y + dy };
    return;
  }
  const a = world(start), b = world(point);
  if (action === "connect") {
    if (props.prototype) connection.value = { point: b, target: frameAt(props.prototype, items[0].id, b) };
    return;
  }
  if (action === "draw") {
    if (props.drawing) area.value = drawingBox(props.drawing, a, b);
    return;
  }
  if (action === "marquee") {
    area.value = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(b.x - a.x), height: Math.abs(b.y - a.y) };
    const hits = marquee(saved.value, area.value);
    selection.value = e.shiftKey ? roots(saved.value, [...drag.ids, ...hits]) : hits;
    return;
  }
  if (action === "move" && items.some(item => item.inFlow)) {
    const parent = saved.value.find(item => item.id === items[0].parent);
    if (items.length === 1 && parent) draft.value = reorderInFlow(props.layers, items[0], parent, b);
    return;
  }
  const box = bounds(items);
  if (action === "rotate") {
    const pivot = center(box);
    const radians = (p: Point) => Math.atan2(p.y - pivot.y, p.x - pivot.x);
    const step = e.shiftKey ? 15 : 1;
    const degrees = Math.round((radians(b) - radians(a)) * 180 / Math.PI / step) * step;
    draft.value = rotateLayers(props.layers, saved.value, items, degrees);
    return;
  }
  let delta = { x: Math.round(dx / origin.scale), y: Math.round(dy / origin.scale) };
  guides.value = {};
  if (!e.altKey && (action === "move" || items.length > 1 || !items[0].rotation)) {
    const snap = snapDelta(box, delta, props.options.snapObjects ? targets : [], 5 / origin.scale,
      props.options.snapGrid ? props.options.spacing : 0, action === "move" ? undefined : action);
    delta = snap.delta;
    guides.value = snap.guides;
  }
  draft.value = action === "move" ? moveLayers(props.layers, saved.value, items, delta)
    : resizeLayers(props.layers, saved.value, items, action, delta);
}

function finish(e?: PointerEvent) {
  if (!drag || (e && e.pointerId !== drag.pointer)) return;
  const current = drag;
  drag = undefined;
  if (e?.type === "pointerup") {
    if (current.action === "draw" && props.drawing) {
      const point = position(e);
      if (Math.hypot(point.x - current.start.x, point.y - current.start.y) >= 3) {
        const start = world(current.start);
        emit("draw", drawingBox(props.drawing, start, world(point)), start);
      }
    } else if (current.action === "connect" && props.prototype) {
      const point = position(e);
      const source = current.items[0].id;
      const target = frameAt(props.prototype, source, world(point));
      if (current.moved && target && point.x >= 0 && point.x <= width.value && point.y >= 0 && point.y <= fullHeight.value) {
        emit("connect", source, target.id);
      } else if (!current.moved) document.getElementById("studio-click")?.focus();
    } else if (!current.moved) selection.value = current.click;
    if (draft.value) emit("commit", draft.value);
  } else {
    selection.value = current.ids;
    viewport.value = current.origin;
  }
  if (canvas.value?.hasPointerCapture(current.pointer)) canvas.value.releasePointerCapture(current.pointer);
  panning.value = false;
  guides.value = {};
  area.value = undefined;
  connection.value = undefined;
  draft.value = undefined;
}
function cancel() { finish(); space.value = false; }
watch(() => !!props.prototype, cancel);
watch(() => props.drawing, cancel);
function keydown(e: KeyboardEvent) {
  if (e.code === "Space") {
    space.value = true;
    e.preventDefault();
    e.stopPropagation();
  } else if (drag) {
    if (e.key === "Escape") cancel();
    e.preventDefault();
    e.stopPropagation();
  }
}
useEventListener(window, "keyup", e => { if (e.code === "Space") space.value = false; });
useEventListener(window, "blur", cancel);
onMounted(() => { if (!viewport.value) fit(); });
onActivated(focus);
onDeactivated(cancel);
function screenshot(area: Box) {
  if (!plane.value || drag) throw new Error("Studio canvas unavailable.");
  return captureDesign(plane.value, area);
}
const agentEdit = shallowRef<CursorEdit>();
const agentTool = refAutoReset<CursorActivity | undefined>(undefined, 1500);
watch(() => props.activity?.requestId, () => { agentTool.value = undefined; });
function showAgentTool(tool: CursorActivity) {
  agentTool.value = tool;
}
function showAgentEdit(edit: CursorEdit) {
  agentEdit.value = edit;
  showAgentTool(edit.actions.get(edit.ids[0]) ?? "delete");
}
defineExpose({ showAgentTool, showAgentEdit, zoom, fit, fitSelection, focus, midpoint, reveal, screenshot, isDragging: () => !!drag });
</script>

<template>
  <div class="@container/canvas relative min-h-0 min-w-0">
    <div ref="canvas" tabindex="0" aria-label="Canvas" class="canvas absolute inset-0 touch-none overflow-hidden bg-muted/60 outline-none select-none"
      :class="{ 'with-grid': options.grid, drawing: !!drawing, 'hand-tool': handTool, panning }" :style="options.grid ? undefined : pattern"
      @dblclick="doubleClick" @keydown="keydown" @pointerdown.prevent="start($event)" @pointermove="move" @pointerup="finish"
      @lostpointercapture="finish" @pointercancel="finish" @wheel.prevent="wheel">
      <div v-if="!layers.length && !drawing" :style="{ bottom: px(toolbarHeight) }" class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2 p-5 text-center">
        <Frame class="mb-1 size-8 text-muted-foreground" />
        <h2 class="text-sm font-semibold">{{ t("Mulai dengan frame", "Start with a frame") }}</h2>
        <p class="max-w-56 text-xs leading-relaxed text-muted-foreground">{{ t("Pilih ukuran frame, seret gambar ke sini, atau tempel dari papan klip.", "Choose a frame size, drop an image here, or paste from the clipboard.") }}</p>
      </div>
      <!-- Keep pan in screen pixels. Let the WebView lay out magnified glyphs and
           vectors at display resolution without allocating a full-page bitmap. -->
      <div class="absolute left-0 top-0 origin-top-left"
        :style="{ transform: `translate(${view.x}px,${view.y}px) scale(${Math.min(1, view.scale)})` }">
        <div ref="plane" class="absolute left-0 top-0 origin-top-left" :style="{ zoom: Math.max(1, view.scale) }">
          <div v-for="item in visible" :key="item.id" :data-id="item.id" :data-layer="item.kind"
            class="absolute overflow-hidden break-words whitespace-pre-wrap"
            :class="{ 'shadow-md': item.kind === 'frame' && (!item.shadow || item.shadow.enabled === false) && item.fillOpacity !== 0,
              'pointer-events-none': item.blocked || (item.kind === 'group' && !item.autoLayout) }"
            :style="layerStyle(item, item.fontFamily && FONTS[item.fontFamily]?.family, source(item.image))">
            <StudioShape v-if="isShape(item.kind)" :item="item" :source="source(item.image)" />
            <template v-else-if="item.kind === 'text'">{{ item.text }}</template>
            </div>
        </div>
      </div>
      <div v-if="options.grid" class="grid-lines pointer-events-none absolute inset-0" :style="pattern" />
      <Button v-for="item in labels" :key="'label-' + item.id" variant="ghost" :size="options.showNames ? 'xs' : 'icon-xs'"
        :aria-label="options.showNames ? undefined : t('Frame awal', 'Starting frame')"
        class="absolute max-w-40 -translate-y-full truncate" :disabled="item.blocked"
        :style="{ left: px(view.x + item.x * view.scale), top: px(view.y + item.y * view.scale - 2) }"
        @pointerdown.stop.prevent="start($event, undefined, item.id)" @click="!$event.detail && (selection = [item.id])">
        <Play v-if="prototype?.start === item.id" class="fill-blue-500 text-blue-500" data-icon="inline-start" />
        <Component v-else-if="item.component" data-icon="inline-start" />
        <Diamond v-else-if="item.instance" data-icon="inline-start" />
        <span v-if="options.showNames" class="truncate text-muted-foreground">{{ item.name }}<template v-if="item.component"> · {{ item.component.variant }}</template></span>
      </Button>
      <template v-if="selected.length > 1">
        <div v-for="item in selected" :key="item.id" class="pointer-events-none absolute outline outline-primary/65" :style="screenBox(item)" />
      </template>
      <div v-if="prototype && selectionBox" class="pointer-events-none absolute outline-2 outline-blue-500" :style="screenBox(selectionBox)" />
      <div v-else-if="selectionBox" class="selection pointer-events-none absolute outline-2 outline-primary" :style="screenBox(selectionBox)">
        <div v-if="padding && (padding.paddingX || padding.paddingY)" class="absolute border border-dashed border-primary/60"
          :style="{ inset: px(padding.paddingY * view.scale) + ' ' + px(padding.paddingX * view.scale) }" />
        <Button v-for="handle in handles" :key="handle" variant="outline" size="icon-xs"
          class="handle pointer-events-auto absolute -translate-1/2" :data-handle="handle"
          :aria-label="t('Ubah ukuran', 'Resize') + ' ' + handle" :style="handleStyle(handle, selectionBox.rotation)"
          @pointerdown.stop.prevent="start($event, handle)" />
        <Button variant="outline" size="icon-xs" class="rotation pointer-events-auto absolute -top-9 left-1/2 -translate-x-1/2 cursor-grab rounded-full"
          :aria-label="t('Putar', 'Rotate')" data-handle="rotate" @pointerdown.stop.prevent="start($event, 'rotate')"><RotateCw /></Button>
        <div class="absolute top-full left-1/2 mt-2 -translate-x-1/2 rounded bg-primary px-1.5 py-0.5 text-[10px] whitespace-nowrap text-primary-foreground tabular-nums">
          {{ Math.round(selectionBox.width) }} × {{ Math.round(selectionBox.height) }}<template v-if="selectionBox.rotation"> · {{ Math.round(selectionBox.rotation) }}°</template>
        </div>
      </div>
      <div v-if="connection?.target" class="pointer-events-none absolute bg-blue-500/10 outline-2 outline-blue-500" :style="screenBox(connection.target)" />
      <StudioConnections v-if="prototype" :graph="prototype" :view="view" :hand="handTool"
        :selected="selected.length === 1 ? selected[0] : undefined" :dragging="connection" @start="start($event, 'connect')" />
      <div v-if="area && drawing" class="pointer-events-none absolute bg-primary/60"
        :style="{ ...screenBox(area), clipPath: shapeClip(drawing), borderRadius: drawing === 'ellipse' ? '50%' : undefined }" />
      <div v-else-if="area" class="pointer-events-none absolute border border-primary bg-primary/10" :style="screenBox(area)" />
      <div v-if="guides.x !== undefined" class="guide absolute inset-y-0 w-px" :style="{ left: px(view.x + guides.x * view.scale) }" />
      <div v-if="guides.y !== undefined" class="guide absolute inset-x-0 h-px" :style="{ top: px(view.y + guides.y * view.scale) }" />
      <StudioAgentCursor :activity="activity" :tool="agentTool" :edit="agentEdit" :items="visible" :plane="plane"
        :view="view" :width="width" :height="height" />
      <svg v-if="options.rulers" aria-hidden="true" class="pointer-events-none absolute inset-0 size-full text-muted-foreground" font-size="9" fill="currentColor">
        <g v-for="(ticks, axis) in [horizontal, vertical]" :key="axis" :transform="axis ? 'rotate(90) translate(0,-18)' : undefined">
          <rect :width="axis ? fullHeight : width" height="18" fill="var(--background)" />
          <path :d="`M0 ${axis ? 0 : 18} h${axis ? fullHeight : width}`" stroke="var(--border)" />
          <g v-for="tick in ticks" :key="tick.value" :transform="`translate(${tick.pos},0)`">
            <text x="3" y="12">{{ tick.value }}</text>
            <path v-for="n in 5" :key="n" stroke="currentColor" opacity=".55"
              :d="`M${(n - 1) * tick.interval} ${axis ? 0 : 18} v${(axis ? 1 : -1) * (n === 1 ? 8 : 3)}`" />
          </g>
        </g>
        <rect width="18" height="18" fill="var(--background)" stroke="var(--border)" />
      </svg>
    </div>
    <div v-if="over" class="pointer-events-none absolute inset-2 flex items-center justify-center rounded-xl border-2 border-dashed border-primary bg-background/75">
      <div class="flex items-center gap-2 rounded-lg bg-popover px-4 py-3 text-sm text-popover-foreground shadow">
        <ImagePlus class="size-5" />{{ t("Lepaskan untuk menambah gambar", "Drop to add images") }}
      </div>
    </div>
    <div class="pointer-events-none absolute inset-x-3 top-5" :style="{ bottom: px(toolbarHeight + 6) }">
      <slot />
    </div>
    <div ref="toolbar" class="pointer-events-none absolute inset-x-0 bottom-0 flex justify-center px-2 pb-4 @sm/canvas:px-6">
      <slot name="toolbar" />
    </div>
  </div>
</template>

<style scoped>
.canvas {
  --dot: color-mix(in srgb, var(--foreground) 17%, transparent);
  background-image: radial-gradient(circle at 1px 1px, var(--dot) 1px, transparent 1.2px);
}
.with-grid {
  background-image: none;
}
.grid-lines {
  --line: color-mix(in srgb, var(--primary) 18%, transparent);
  background-image: linear-gradient(to right, var(--line) 1px, transparent 1px), linear-gradient(to bottom, var(--line) 1px, transparent 1px);
}
.drawing, .drawing * { cursor: crosshair !important; }
.hand-tool, .hand-tool * { cursor: grab !important; }
.panning, .panning * { cursor: grabbing !important; }
.rotation { background: var(--background); color: var(--foreground); }
.handle { width: 9px; height: 9px; border-radius: 2px; border-color: var(--primary); background: var(--background); }
.handle::before { content: ""; position: absolute; inset: -3px; }
.guide { pointer-events: none; background: var(--destructive); }
</style>
