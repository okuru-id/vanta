<script setup lang="ts">
import StudioPlane from "./StudioPlane.vue";
import type { Side } from "./StudioDock.vue";
import { markRaw, reactive, type ShallowRef, computed, defineComponent, useSlots, onActivated, onDeactivated, onMounted, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import { useTimeoutFn, useEventListener, useResizeObserver } from "@vueuse/core";
import { Component, Diamond, Frame, ImagePlus, Play, RotateCw, ZoomIn, ZoomOut } from "@lucide/vue";
import { Alert, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { useStudioDrop } from "@/lib/studioDrop";
import { drawingKind, drawingRadius, type DrawingKind } from "@/lib/studioShapes";
import { shapeClip } from "@/lib/studioStyle";
import { captureDesign, type PngExport } from "@/lib/studioScreenshot";
import { frameAt, type PrototypeGraph } from "@/lib/studioPrototype";
import type { CursorActivity, CursorEdit } from "@/lib/studioCursor";
import type { StudioAgentPresence, StudioRequest } from "@/lib/studioAgent";
import StudioAgentCursor from "./StudioAgentCursor.vue";
import StudioConnections from "./StudioConnections.vue";
import {
  bounds, center, drawingBox, layout, marquee, moveLayers, pick, reflow, reorderInFlow, resizeLayers, reuseItems, roots, rotateLayers, snapDelta, subtree, zoomAt, MIN_ZOOM, MAX_ZOOM,
  type Box, type CanvasOptions, type Guides, type Handle, type Layer, type MeasureText, type Point, type SceneItem, type View,
} from "@/lib/studio";

const props = defineProps<{ viewport: ShallowRef<View | null>; toolbarSide: Side; drawing?: DrawingKind; agents: StudioAgentPresence[]; layers: Layer[]; saved: SceneItem[]; measure: MeasureText; options: CanvasOptions; hand: boolean; prototype?: PrototypeGraph }>();
const emit = defineEmits<{
  // A click without a drag has no box.
  draw: [box: Box | undefined, start: Point];
  commit: [layers: Layer[]];
  editText: [id: string];
  connect: [source: string, target: string];
  dropImages: [files: File[] | string[], point: Point];
}>();
const selection = defineModel<string[]>("selection", { required: true });
// Each page owns a stable ref. Panning should only invalidate the canvas.
const viewport = props.viewport;
const view = computed(() => viewport.value ?? { x: 0, y: 0, scale: 1 });
// Keep floating controls in their own render effect, independent of pointer movement.
const slots = useSlots();
const Toolbar = defineComponent(() => () => slots.toolbar?.());
const canvas = ref<HTMLElement>();
const over = useStudioDrop(canvas, (files, point) => {
  const rect = canvas.value!.getBoundingClientRect();
  if (!drag) emit("dropImages", files, world({ x: point.x - rect.left, y: point.y - rect.top }));
});
const plane = ref<HTMLElement>();
const toolbar = ref<HTMLElement>();
// The splitter can still be at its temporary mount size before the first layout.
const fullWidth = ref(0);
const fullHeight = ref(0);
useResizeObserver(canvas, ([entry]) => {
  fullWidth.value = entry.contentRect.width;
  fullHeight.value = entry.contentRect.height;
});
// Measure only the occupied edge. On rotation the previous long axis can span
// the whole canvas until the next ResizeObserver callback.
const thickness = ref(0);
const upright = computed(() => ["left", "right"].includes(props.toolbarSide));
function measureToolbar() {
  const rect = toolbar.value?.getBoundingClientRect();
  if (rect) thickness.value = upright.value ? rect.width : rect.height;
}
useResizeObserver(toolbar, measureToolbar, { box: "border-box" });
watch(upright, measureToolbar, { flush: "post" });
const width = computed(() => Math.max(0, fullWidth.value - (upright.value ? thickness.value : 0)));
const height = computed(() => Math.max(0, fullHeight.value - (upright.value ? 0 : thickness.value)));
const cx = computed(() => width.value / 2 + (props.toolbarSide === "left" ? thickness.value : 0));
const cy = computed(() => height.value / 2 + (props.toolbarSide === "top" ? thickness.value : 0));
const inset = computed(() => ({ [props.toolbarSide]: thickness.value + "px" }));
const draft = shallowRef<Layer[]>();
const scene = computed(() => draft.value ? reuseItems(layout(reflow(draft.value, props.measure)), props.saved) : props.saved);
const visible = computed(() => scene.value.filter(l => !l.concealed));
// Keep the full scene for fit and selection, but spread initial DOM creation
// across frames. Subsequent edits always render the complete snapshot.
const batchSize = 128;
const limit = ref(visible.value.length > batchSize ? 0 : Infinity);
const rendered = computed(() => limit.value === Infinity ? visible.value : visible.value.slice(0, limit.value));
let paintFrame = 0;
function paintBatch() {
  limit.value += batchSize;
  if (limit.value >= visible.value.length) limit.value = Infinity;
  else paintFrame = requestAnimationFrame(paintBatch);
}
function resumePainting() {
  if (limit.value !== Infinity && !paintFrame) paintFrame = requestAnimationFrame(paintBatch);
}
function pausePainting() {
  cancelAnimationFrame(paintFrame);
  paintFrame = 0;
}
onMounted(resumePainting);
onActivated(resumePainting);
onDeactivated(pausePainting);
onBeforeUnmount(pausePainting);
const labels = computed(() => {
  const { showNames } = props.options;
  const start = props.prototype?.start;
  if (!showNames && !start) return [];
  return rendered.value.filter(item => {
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

// Fold high-frequency input into one Vue update per frame. Keep each wheel
// anchor and clamp in order, even when the pointer moves between events.
let pendingView: View | undefined;
let wheelRect: DOMRect | undefined;
let navigationFrame = 0;
const navigating = ref(false);
// While navigating, the page keeps its own GPU layer. Leaving that state repaints every
// layer, which can take longer than the delay itself. Hold it during a pan and count
// from the next frame, or a large page would repaint on every step.
const { start: settle, stop: keepMoving } = useTimeoutFn(() => {
  if (panning.value) settle();
  else navigating.value = false;
}, 160, { immediate: false });
// Keep layout stable during gestures. Once idle, let WebKit paint text
// and vectors at the target resolution instead of stretching a cached bitmap.
const paintZoom = ref(Math.max(1, view.value.scale));
watch([navigating, () => view.value.scale], ([moving, scale]) => {
  // Zooming out reveals more of the page. At the old resolution its textures would
  // grow with the square of the zoom, up to several GiB.
  if (!moving || paintZoom.value > 2 * scale) paintZoom.value = Math.max(1, scale);
});
function flushNavigation() {
  if (!navigationFrame) return;
  cancelAnimationFrame(navigationFrame);
  navigationFrame = 0;
  wheelRect = undefined;
  navigating.value = true;
  keepMoving();
  requestAnimationFrame(() => settle());
  viewport.value = pendingView!;
  pendingView = undefined;
}
function scheduleNavigation(next: View) {
  pendingView = next;
  if (!navigationFrame) navigationFrame = requestAnimationFrame(flushNavigation);
}
onDeactivated(flushNavigation);
onBeforeUnmount(flushNavigation);

function focus() { canvas.value?.focus({ preventScroll: true }); }
const zoomLimit = ref<number>();
const { start: hideZoomLimitLater } = useTimeoutFn(() => { zoomLimit.value = undefined; }, 1200, { immediate: false });
function userZoom(current: View, factor: number, x: number, y: number) {
  const next = zoomAt(current, factor, x, y);
  if ((factor < 1 && next.scale === MIN_ZOOM) || (factor > 1 && next.scale === MAX_ZOOM)) {
    zoomLimit.value = next.scale;
    hideZoomLimitLater();
  }
  return next.scale === current.scale ? current : next;
}
function zoom(factor: number, x = cx.value, y = cy.value) {
  flushNavigation();
  if (!drag) viewport.value = userZoom(view.value, factor, x, y);
}
let pendingFit: { box: Box; magnify: boolean } | undefined;
function fit(items: Box[] = visible.value, magnify = false) {
  flushNavigation();
  if (!items.length || !canvas.value) return;
  const box = bounds(items);
  const w = width.value, h = height.value;
  // A cached canvas can receive Studio edits while ResizeObserver reports zero.
  if (!w || !h) {
    pendingFit = { box, magnify };
    return;
  }
  const scale = Math.max(MIN_ZOOM, Math.min(magnify ? MAX_ZOOM : 1, (w - 96) / box.width, (h - 118) / box.height));
  viewport.value = { x: cx.value - center(box).x * scale, y: cy.value - center(box).y * scale, scale };
}
function fitSelection() {
  if (selected.value.length) fit(selected.value, true);
}
function world(point: Point) {
  return { x: (point.x - view.value.x) / view.value.scale, y: (point.y - view.value.y) / view.value.scale };
}
function midpoint() { return world({ x: cx.value, y: cy.value }); }
function reveal(items: Box[]) {
  if (!items.length) return;
  const box = bounds(items);
  const c = center(box);
  const offset = midpoint();
  if (Math.abs(c.x - offset.x) * view.value.scale > width.value / 2 - 30 ||
      Math.abs(c.y - offset.y) * view.value.scale > height.value / 2 - 30) fit(items);
}

// Keep the same design point in the center as the sidebar or window changes size.
watch([width, height, cx, cy], ([w, h, x, y], [oldW, oldH, oldX, oldY]) => {
  flushNavigation();
  if (pendingFit && w && h) {
    const { box, magnify } = pendingFit;
    pendingFit = undefined;
    fit([box], magnify);
    return;
  }
  if (!viewport.value || !oldW || !oldH || !w || !h || drag) return;
  viewport.value = { ...view.value, x: view.value.x + x - oldX, y: view.value.y + y - oldY };
});

function wheel(event: WheelEvent) {
  if (drag || !event.deltaY) return;
  const rect = wheelRect ??= canvas.value!.getBoundingClientRect();
  const current = pendingView ?? view.value;
  const next = userZoom(current, Math.exp(-event.deltaY * .002),
    event.clientX - rect.left, event.clientY - rect.top);
  if (next !== current) scheduleNavigation(next);
  else if (!navigationFrame) wheelRect = undefined;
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
  // Round overscan up to keep the pattern size stable during zoom. Pan
  // translates the tiles instead of repainting the entire background.
  const extra = Math.ceil(step / 128) * 128;
  const offset = (n: number) => px(n - Math.ceil(n / step) * step);
  return {
    width: `calc(100% + ${extra}px)`, height: `calc(100% + ${extra}px)`,
    backgroundSize: px(step) + " " + px(step),
    transform: `translate(${offset(x)}, ${offset(y)})`,
    willChange: navigating.value ? "transform" : undefined,
  };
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
const horizontal = computed(() => ticks(view.value.x, fullWidth.value));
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

// The only label of a button selects the button. Ctrl or double-click reaches the text.
function labelOwner(item: SceneItem) {
  if (item.kind !== "text" || !item.inFlow) return;
  const parent = props.saved.find(l => l.id === item.parent);
  return parent?.kind === "group" && !parent.blocked && props.saved.filter(l => l.parent === parent.id).length === 1 ? parent.id : undefined;
}

function start(e: PointerEvent, action?: Action, frameId?: string) {
  if (drag || e.button > 1) return;
  if (limit.value !== Infinity && e.button !== 1 && !handTool.value) return;
  flushNavigation();
  focus();
  if (e.button !== 1 && !handTool.value) agentCursors.value?.forEach(cursor => cursor?.finish());
  const hit = frameId ?? (e.target as Element).closest<HTMLElement>("[data-id]")?.dataset.id;
  const child = props.saved.find(l => l.id === hit);
  const item = child?.instanceRoot ? props.saved.find(l => l.id === child.instanceRoot) : child;
  const ids = selection.value;
  let next = ids, click = ids;
  if (e.button === 1 || handTool.value) action = "pan";
  else if (props.drawing) action = "draw";
  if (!action) {
    const direct = !item || e.ctrlKey || e.metaKey || ids.includes(item.id);
    const id = direct ? item?.id : item.outerGroup ?? labelOwner(item) ?? item.id;
    click = id ? pick(props.saved, ids, id, e.shiftKey) : e.shiftKey ? ids : [];
    if (props.prototype && id) {
      selection.value = click;
      return;
    }
    if (id && (frameId || id !== hit || item?.kind !== "frame" || item.depth > 0 || ids.includes(id))) {
      action = "move";
      next = ids.includes(id) ? ids : click;
    } else {
      action = "marquee";
      next = e.shiftKey ? ids : [];
    }
  }
  const items = props.saved.filter(l => next.includes(l.id));
  if (action !== "draw" && action !== "pan" && action !== "marquee" && !items.length) return;
  selection.value = next;
  let targets: Box[] = [];
  if (action !== "draw" && action !== "pan" && action !== "marquee") {
    const moving = subtree(props.layers, next);
    targets = props.saved.filter(l => !l.concealed && !moving.has(l.id) && l.kind !== "group").map(l => bounds([l]));
  }
  const start = action === "pan" ? { x: e.clientX, y: e.clientY } : position(e);
  drag = { pointer: e.pointerId, action, start, origin: view.value, ids, click, items, targets, moved: false };
  panning.value = action === "pan";
  canvas.value!.setPointerCapture(e.pointerId);
}

function move(e: PointerEvent) {
  if (!drag || e.pointerId !== drag.pointer) return;
  const { start, origin, action, items, targets } = drag;
  const point = action === "pan" ? e : position(e);
  const dx = point.x - start.x, dy = point.y - start.y;
  if (!drag.moved && Math.hypot(dx, dy) < 3) return;
  drag.moved = true;
  if (action === "pan") {
    scheduleNavigation({ ...origin, x: origin.x + dx, y: origin.y + dy });
    return;
  }
  const a = world(start), b = world(point);
  if (action === "connect") {
    if (props.prototype) connection.value = { point: b, target: frameAt(props.prototype, items[0].id, b) };
    return;
  }
  if (action === "draw") {
    if (props.drawing) area.value = drawingBox(drawingKind(props.drawing), a, b, e.shiftKey, origin.scale);
    return;
  }
  if (action === "marquee") {
    area.value = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), width: Math.abs(b.x - a.x), height: Math.abs(b.y - a.y) };
    const hits = marquee(props.saved, area.value);
    selection.value = e.shiftKey ? roots(props.saved, [...drag.ids, ...hits]) : hits;
    return;
  }
  if (action === "move" && items.some(item => item.inFlow)) {
    const parent = props.saved.find(item => item.id === items[0].parent);
    if (items.length === 1 && parent) draft.value = reorderInFlow(props.layers, items[0], parent, b);
    return;
  }
  const box = bounds(items);
  if (action === "rotate") {
    const pivot = center(box);
    const radians = (p: Point) => Math.atan2(p.y - pivot.y, p.x - pivot.x);
    const step = e.shiftKey ? 15 : 1;
    const degrees = Math.round((radians(b) - radians(a)) * 180 / Math.PI / step) * step;
    draft.value = rotateLayers(props.layers, props.saved, items, degrees);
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
  draft.value = action === "move" ? moveLayers(props.layers, props.saved, items, delta)
    : resizeLayers(props.layers, props.saved, items, action, delta);
}

function finish(e?: PointerEvent) {
  if (!drag || (e && e.pointerId !== drag.pointer)) return;
  flushNavigation();
  const current = drag;
  drag = undefined;
  if (e?.type === "pointerup") {
    if (current.action === "draw" && props.drawing) {
      const point = position(e);
      if (Math.hypot(point.x - current.start.x, point.y - current.start.y) >= 3) {
        const start = world(current.start);
        emit("draw", drawingBox(drawingKind(props.drawing), start, world(point), e.shiftKey, current.origin.scale), start);
      } else emit("draw", undefined, world(current.start));
    } else if (current.action === "connect" && props.prototype) {
      const point = position(e);
      const source = current.items[0].id;
      const target = frameAt(props.prototype, source, world(point));
      if (current.moved && target && point.x >= 0 && point.x <= fullWidth.value && point.y >= 0 && point.y <= fullHeight.value) {
        emit("connect", source, target.id);
      } else if (!current.moved) document.getElementById("studio-click")?.focus();
    } else if (!current.moved) selection.value = current.click;
    if (draft.value && draft.value !== props.layers) emit("commit", draft.value);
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
function prepareForTool() {
  // A hidden KeepAlive canvas may have paused midway through its first paint.
  // Screenshots await nextTick before cloning the completed layer plane.
  if (!paintFrame && limit.value !== Infinity) limit.value = Infinity;
}
function screenshot(area: Box, png?: PngExport) {
  if (!plane.value || drag) throw new Error("Studio canvas unavailable.");
  return captureDesign(plane.value, area, png);
}
// One cursor per working agent. It stays until its last edit has been drawn.
interface AgentCursor { request: StudioRequest; name: string; color: number; live: boolean; building: boolean; tool?: CursorActivity; edit?: CursorEdit }
const cursorColors = [undefined, "#0d9488", "#c2410c", "#be185d", "#7e22ce"];
const agentCursors = ref<InstanceType<typeof StudioAgentCursor>[]>();
const cursors = reactive(new Map<string, AgentCursor>());
const building = computed(() => [...cursors.values()].some(cursor => cursor.building));
watch(() => props.agents, agents => {
  const live = new Map(agents.map(agent => [agent.request.requestId, agent]));
  for (const [id, cursor] of cursors) {
    cursor.live = live.has(id);
    if (!cursor.live && !cursor.building) cursors.delete(id);
  }
  for (const [id, { request, name }] of live) {
    if (cursors.has(id)) { cursors.get(id)!.name = name; continue; }
    const used = new Set([...cursors.values()].map(cursor => cursor.color));
    const free = cursorColors.findIndex((_, index) => !used.has(index));
    cursors.set(id, { request: markRaw(request), name, color: Math.max(0, free), live: true, building: false });
  }
}, { immediate: true });
function setBuilding(id: string, value: boolean) {
  const cursor = cursors.get(id);
  if (!cursor) return;
  cursor.building = value;
  if (!value && !cursor.live) cursors.delete(id);
}
const toolTimers = new Map<string, ReturnType<typeof setTimeout>>();
onBeforeUnmount(() => toolTimers.forEach(clearTimeout));
function showAgentTool(id: string, tool: CursorActivity) {
  const cursor = cursors.get(id);
  if (!cursor) return;
  cursor.tool = tool;
  clearTimeout(toolTimers.get(id));
  toolTimers.set(id, setTimeout(() => { cursor.tool = undefined; toolTimers.delete(id); }, 1500));
}
function showAgentEdit(id: string, edit: CursorEdit) {
  const cursor = cursors.get(id);
  if (!cursor) return;
  cursor.edit = markRaw(edit);
  showAgentTool(id, edit.actions.get(edit.ids[0]) ?? "delete");
}
defineExpose({ prepareForTool, showAgentTool, showAgentEdit, zoom, fit, fitSelection, focus, midpoint, reveal, screenshot, isBusy: () => !!drag || limit.value !== Infinity });
</script>

<template>
  <div data-dock-area class="@container/canvas relative min-h-0 min-w-0">
    <div ref="canvas" tabindex="0" aria-label="Canvas" class="canvas absolute inset-0 touch-none overflow-hidden bg-muted/60 outline-none select-none"
      :class="{ drawing: !!drawing, 'hand-tool': handTool, panning }"
      @dblclick="doubleClick" @keydown="keydown" @pointerdown.prevent="start($event)" @pointermove="move" @pointerup="finish"
      @lostpointercapture="finish" @pointercancel="finish" @wheel.prevent="wheel">
      <div v-if="!options.grid" class="dots pointer-events-none absolute left-0 top-0" :style="pattern" />
      <div v-if="!layers.length && !drawing" :style="inset" class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2 p-5 text-center">
        <Frame class="mb-1 size-8 text-muted-foreground" />
        <h2 class="text-sm font-semibold">{{ t("Mulai dengan frame", "Start with a frame") }}</h2>
        <p class="max-w-56 text-xs leading-relaxed text-muted-foreground">{{ t("Tekan F lalu seret di kanvas, seret gambar ke sini, atau tempel dari papan klip.", "Press F and drag on the canvas, drop an image here, or paste from the clipboard.") }}</p>
      </div>
      <div v-if="view.scale === zoomLimit" :style="inset"
        class="pointer-events-none absolute inset-0 z-50 grid place-items-center">
        <Alert class="w-fit shadow-lg motion-safe:animate-in motion-safe:fade-in">
          <ZoomIn v-if="zoomLimit === MAX_ZOOM" />
          <ZoomOut v-else />
          <AlertTitle>
            {{ zoomLimit === MAX_ZOOM ? t("Zoom maksimum tercapai", "Maximum zoom reached") : t("Zoom minimum tercapai", "Minimum zoom reached") }}
            ({{ view.scale * 100 }}%)
          </AlertTitle>
        </Alert>
      </div>
      <div class="absolute left-0 top-0 origin-top-left"
        :style="{ transform: `translate(${view.x}px,${view.y}px) scale(${view.scale / paintZoom})`,
          willChange: navigating ? 'transform' : undefined }">
        <div ref="plane" class="absolute left-0 top-0 origin-top-left" :style="{ zoom: paintZoom }">
          <StudioPlane :items="rendered" />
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
      <template v-if="selected.length > 1 && !building">
        <div v-for="item in selected" :key="item.id" class="pointer-events-none absolute outline outline-primary/65" :style="screenBox(item)" />
      </template>
      <div v-if="prototype && selectionBox" class="pointer-events-none absolute outline-2 outline-blue-500" :style="screenBox(selectionBox)" />
      <div v-else-if="selectionBox && !building" class="selection pointer-events-none absolute outline-2 outline-primary" :style="screenBox(selectionBox)">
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
      <div v-if="area && drawing" class="pointer-events-none absolute" :class="drawing === 'frame' || drawing === 'text' ? 'border border-primary bg-primary/10' : 'bg-primary/60'"
        :style="{ ...screenBox(area), clipPath: shapeClip(drawingKind(drawing), area),
          borderRadius: drawing === 'ellipse' ? '50%' : px((drawingRadius(drawing) ?? 0) * view.scale) }" />
      <div v-else-if="area" class="pointer-events-none absolute border border-primary bg-primary/10" :style="screenBox(area)" />
      <div v-if="area && drawing" class="pointer-events-none absolute mt-2 -translate-x-1/2 rounded bg-primary px-1.5 py-0.5 text-[10px] whitespace-nowrap text-primary-foreground tabular-nums"
        :style="{ left: px(view.x + center(area).x * view.scale), top: px(view.y + (bounds([area]).y + bounds([area]).height) * view.scale) }">
        {{ Math.round(area.width) }} × {{ Math.round(area.height) }}
      </div>
      <div v-if="guides.x !== undefined" class="guide absolute inset-y-0 w-px" :style="{ left: px(view.x + guides.x * view.scale) }" />
      <div v-if="guides.y !== undefined" class="guide absolute inset-x-0 h-px" :style="{ top: px(view.y + guides.y * view.scale) }" />
      <StudioAgentCursor v-for="[id, cursor] in cursors" :key="id" ref="agentCursors" :activity="cursor.live ? cursor.request : undefined"
        :name="cursors.size > 1 ? cursor.name : undefined" :color="cursorColors[cursor.color]" :tool="cursor.tool" :edit="cursor.edit"
        :items="visible" :plane="plane" :view="view" :width="fullWidth" :height="fullHeight" @building="setBuilding(id, $event)" />
      <svg v-if="options.rulers" aria-hidden="true" class="pointer-events-none absolute inset-0 size-full text-muted-foreground" font-size="9" fill="currentColor">
        <g v-for="(ticks, axis) in [horizontal, vertical]" :key="axis" :transform="axis ? 'rotate(90) translate(0,-18)' : undefined">
          <rect :width="axis ? fullHeight : fullWidth" height="18" fill="var(--background)" />
          <path :d="`M0 ${axis ? 0 : 18} h${axis ? fullHeight : fullWidth}`" stroke="var(--border)" />
          <g v-for="tick in ticks" :key="tick.value" :transform="`translate(${tick.pos},0)`">
            <text x="3" y="12">{{ tick.value }}</text>
            <path v-for="n in 5" :key="n" stroke="currentColor" opacity=".55"
              :d="`M${(n - 1) * tick.interval} ${axis ? 0 : 18} v${(axis ? 1 : -1) * (n === 1 ? 8 : 3)}`" />
          </g>
        </g>
        <rect width="18" height="18" fill="var(--background)" stroke="var(--border)" />
      </svg>
    </div>
    <div v-if="limit !== Infinity" role="status" class="pointer-events-none absolute top-6 left-6 rounded bg-popover px-2 py-1 text-xs">
      {{ t("Memuat layer", "Loading layers") }} {{ rendered.length }} / {{ visible.length }}
    </div>
    <div v-if="over" class="pointer-events-none absolute inset-2 flex items-center justify-center rounded-xl border-2 border-dashed border-primary bg-background/75">
      <div class="flex items-center gap-2 rounded-lg bg-popover px-4 py-3 text-sm text-popover-foreground shadow">
        <ImagePlus class="size-5" />{{ t("Lepaskan untuk menambah gambar", "Drop to add images") }}
      </div>
    </div>
    <div data-dock-area class="pointer-events-none absolute inset-0 mx-3 my-5" :style="inset">
      <slot />
    </div>
    <div ref="toolbar" :class="upright ? 'inset-y-0 items-center' : 'inset-x-0 justify-center'"
      :style="{ [toolbarSide]: 0 }" class="pointer-events-none absolute flex px-3 py-5">
      <Toolbar />
    </div>
  </div>
</template>

<style scoped>
.dots {
  --dot: color-mix(in srgb, var(--foreground) 17%, transparent);
  background-image: radial-gradient(circle at 1px 1px, var(--dot) 1px, transparent 1.2px);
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
