<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, nextTick, ref, shallowRef, useId } from "vue";
import { useElementSize } from "@vueuse/core";
import { GitBranch, Grip, Minus, Plus, Workflow } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { t } from "@/lib/i18n";
import { matchesShortcut } from "@/lib/shortcuts";

interface DiagramNode {
  id: string;
  name: string;
  role?: string;
  x?: number;
  y?: number;
  dependsOn?: string[];
}

const props = defineProps<{ nodes: readonly DiagramNode[] }>();
const emit = defineEmits<{
  move: [id: string, x: number, y: number];
  dependency: [workerId: string, prerequisiteId: string, enabled: boolean];
}>();

const id = useId();
const arrowId = `${id}-arrow`;
const activeArrowId = `${id}-arrow-active`;
const instructionsId = `${id}-instructions`;
const stage = ref<HTMLElement | null>(null);
const scroller = ref<HTMLElement | null>(null);
const { width: viewportWidth } = useElementSize(scroller);
const MIN_ZOOM = 50;
const MAX_ZOOM = 200;
const ZOOM_STEP = 25;
const zoom = ref(100);
const scale = computed(() => zoom.value / 100);
const selectedId = ref("");
const draftPosition = shallowRef<{ id: string; x: number; y: number } | null>(null);
const WIDTH = 166;
const HEIGHT = 62;
const MARGIN = 18;
const MAX_COORDINATE = 10_000;

let gesture: {
  id: string;
  pointerId: number;
  originX: number;
  originY: number;
  offsetX: number;
  offsetY: number;
  stageWidth: number;
  stageHeight: number;
} | null = null;

const coordinate = (value: number | undefined, fallback: number) =>
  Number.isFinite(value) ? Math.max(0, Math.min(MAX_COORDINATE, Math.round(value!))) : fallback;

const positioned = computed(() => props.nodes.map((node, index) => {
  const pos = draftPosition.value?.id === node.id ? draftPosition.value : node;
  return {
    ...node,
    x: coordinate(pos.x, MARGIN + (index % 2) * (WIDTH + 31)),
    y: coordinate(pos.y, MARGIN + Math.floor(index / 2) * (HEIGHT + 26)),
  };
}));
type PositionedNode = (typeof positioned.value)[number];

const width = computed(() => Math.max(390, ...positioned.value.map(node => node.x + WIDTH + MARGIN)));
const height = computed(() => Math.max(194, ...positioned.value.map(node => node.y + HEIGHT + MARGIN)));
const stageWidth = computed(() => Math.max(viewportWidth.value, width.value));

async function setZoom(value: number) {
  const next = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, value));
  if (gesture || next === zoom.value) return;
  const viewport = scroller.value;
  const centerX = viewport ? (viewport.scrollLeft + viewport.clientWidth / 2) / scale.value : 0;
  const centerY = viewport ? (viewport.scrollTop + viewport.clientHeight / 2) / scale.value : 0;
  zoom.value = next;
  await nextTick();
  if (viewport) {
    viewport.scrollLeft = centerX * scale.value - viewport.clientWidth / 2;
    viewport.scrollTop = centerY * scale.value - viewport.clientHeight / 2;
  }
}
const selected = computed(() => props.nodes.find(node => node.id === selectedId.value) ?? props.nodes[0]);
const otherNodes = computed(() => props.nodes.filter(node => node.id !== selected.value?.id));
const edges = computed(() => {
  const byId = new Map(positioned.value.map(node => [node.id, node]));
  return positioned.value.flatMap(node => (node.dependsOn ?? []).flatMap(prerequisiteId => {
    const prerequisite = byId.get(prerequisiteId);
    if (!prerequisite || prerequisite.id === node.id) return [];
    return [{
      key: JSON.stringify([prerequisiteId, node.id]),
      path: edgePath(prerequisite, node),
      active: prerequisiteId === selected.value?.id || node.id === selected.value?.id,
    }];
  }));
});

/** Segments end just before the receiving card so the arrowhead is visible. */
function edgePath(from: PositionedNode, to: PositionedNode) {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (Math.abs(dx) > WIDTH && (Math.abs(dy) < HEIGHT || Math.abs(dx) > Math.abs(dy))) {
    const dir = Math.sign(dx);
    const x1 = from.x + (dir > 0 ? WIDTH : 0) + dir * 3;
    const x2 = to.x + (dir > 0 ? 0 : WIDTH) - dir * 7;
    const y1 = from.y + HEIGHT / 2;
    const y2 = to.y + HEIGHT / 2;
    const curve = dir * Math.min(100, Math.max(12, Math.abs(x2 - x1) / 2));
    return `M ${x1} ${y1} C ${x1 + curve} ${y1}, ${x2 - curve} ${y2}, ${x2} ${y2}`;
  }
  const dir = dy < 0 ? -1 : 1;
  const x1 = from.x + WIDTH / 2;
  const x2 = to.x + WIDTH / 2;
  const y1 = from.y + (dir > 0 ? HEIGHT : 0) + dir * 3;
  const y2 = to.y + (dir > 0 ? 0 : HEIGHT) - dir * 7;
  const curve = dir * Math.min(100, Math.max(12, Math.abs(y2 - y1) / 2));
  return `M ${x1} ${y1} C ${x1} ${y1 + curve}, ${x2} ${y2 - curve}, ${x2} ${y2}`;
}

function bound(value: number, size: number, cardSize: number) {
  return coordinate(Math.min(value, Math.max(0, size - cardSize - 4)), 0);
}
function startDrag(node: PositionedNode, event: PointerEvent) {
  if (!event.isPrimary || event.button !== 0 || gesture || !stage.value) return;
  selectedId.value = node.id;
  const rect = stage.value.getBoundingClientRect();
  gesture = {
    id: node.id,
    pointerId: event.pointerId,
    originX: node.x,
    originY: node.y,
    offsetX: (event.clientX - rect.left) / scale.value - node.x,
    offsetY: (event.clientY - rect.top) / scale.value - node.y,
    stageWidth: stage.value.clientWidth,
    stageHeight: stage.value.clientHeight,
  };
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
}
function drag(event: PointerEvent) {
  if (!gesture || gesture.pointerId !== event.pointerId || !stage.value) return;
  const rect = stage.value.getBoundingClientRect();
  const x = bound((event.clientX - rect.left) / scale.value - gesture.offsetX, gesture.stageWidth, WIDTH);
  const y = bound((event.clientY - rect.top) / scale.value - gesture.offsetY, gesture.stageHeight, HEIGHT);
  if (draftPosition.value || Math.abs(x - gesture.originX) + Math.abs(y - gesture.originY) >= 4) {
    draftPosition.value = { id: gesture.id, x, y };
  }
}
function endDrag(event: PointerEvent) {
  if (!gesture || gesture.pointerId !== event.pointerId) return;
  if (event.type === "pointerup") {
    drag(event);
    const value = draftPosition.value;
    if (value && (value.x !== gesture.originX || value.y !== gesture.originY)) emit("move", value.id, value.x, value.y);
  }
  gesture = null;
  draftPosition.value = null;
}
const moves = [
  ["diagramLeft", "diagramFineLeft", -1, 0], ["diagramRight", "diagramFineRight", 1, 0],
  ["diagramUp", "diagramFineUp", 0, -1], ["diagramDown", "diagramFineDown", 0, 1],
] as const;
function moveWithKeys(node: PositionedNode, event: KeyboardEvent) {
  if (!stage.value) return;
  const direction = moves.find(([normal, fine]) => matchesShortcut(normal, event) || matchesShortcut(fine, event));
  if (!direction) return;
  const [, fine, dx, dy] = direction;
  const step = matchesShortcut(fine, event) ? 4 : 16;
  event.preventDefault();
  event.stopPropagation();
  selectedId.value = node.id;
  const x = bound(node.x + dx * step, stage.value.clientWidth, WIDTH);
  const y = bound(node.y + dy * step, stage.value.clientHeight, HEIGHT);
  if (x === node.x && y === node.y) return;
  emit("move", node.id, x, y);
  // Keep the moved item visible in long workflows without scrolling the editor itself.
  const area = scroller.value;
  if (area) {
    const x1 = x * scale.value, y1 = y * scale.value;
    const x2 = (x + WIDTH) * scale.value, y2 = (y + HEIGHT) * scale.value;
    if (x1 < area.scrollLeft) area.scrollLeft = x1;
    else if (x2 > area.scrollLeft + area.clientWidth) area.scrollLeft = x2 - area.clientWidth;
    if (y1 < area.scrollTop) area.scrollTop = y1;
    else if (y2 > area.scrollTop + area.clientHeight) area.scrollTop = y2 - area.clientHeight;
  }
}
function setPrerequisite(prerequisiteId: string, enabled: boolean) {
  if (selected.value && selected.value.id !== prerequisiteId) emit("dependency", selected.value.id, prerequisiteId, enabled);
}
</script>

<template>
  <section class="workflow grid min-w-0 gap-2.5" :aria-labelledby="`${id}-title`">
    <div class="flex min-w-0 flex-wrap items-center justify-between gap-2">
      <div class="flex min-w-0 items-center gap-2">
        <Workflow class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <h3 :id="`${id}-title`" class="text-sm font-semibold">{{ t("Diagram kerja", "Workflow diagram") }}</h3>
      </div>
      <div v-if="nodes.length" class="flex items-center gap-2.5">
        <span class="text-[11px] text-muted-foreground">{{ t(`${edges.length} dependensi`, `${edges.length} dependencies`) }}</span>
        <div class="flex shrink-0 items-center rounded-md border bg-card p-0.5" role="group" :aria-label="t('Zoom diagram', 'Diagram zoom')">
          <AppTooltip :text="t('Perkecil diagram', 'Zoom out')"><Button type="button" variant="ghost" size="icon-xs" :disabled="zoom <= MIN_ZOOM" :aria-label="t('Perkecil diagram', 'Zoom out')" @click="setZoom(zoom - ZOOM_STEP)"><Minus /></Button></AppTooltip>
          <AppTooltip :text="t('Kembali ke 100%', 'Reset to 100%')"><Button type="button" variant="ghost" size="xs" class="min-w-12 tabular-nums" :aria-label="t(`Zoom ${zoom}%, kembali ke 100%`, `Zoom ${zoom}%, reset to 100%`)" @click="setZoom(100)">{{ zoom }}%</Button></AppTooltip>
          <AppTooltip :text="t('Perbesar diagram', 'Zoom in')"><Button type="button" variant="ghost" size="icon-xs" :disabled="zoom >= MAX_ZOOM" :aria-label="t('Perbesar diagram', 'Zoom in')" @click="setZoom(zoom + ZOOM_STEP)"><Plus /></Button></AppTooltip>
          <output class="sr-only" aria-live="polite">{{ t(`Zoom diagram ${zoom}%`, `Diagram zoom ${zoom}%`) }}</output>
        </div>
      </div>
    </div>

    <p v-if="!nodes.length" class="rounded-lg border border-dashed px-3 py-4 text-xs text-muted-foreground">
      {{ t("Pilih worker untuk menyusun alur kerja.", "Select workers to lay out the workflow.") }}
    </p>
    <template v-else>
      <p :id="instructionsId" class="text-xs text-muted-foreground">
        {{ t("Seret kartu atau gunakan tombol panah. Pilih worker untuk mengatur prasyaratnya.", "Drag cards or use the arrow keys. Select a worker to set its prerequisites.") }}
      </p>
      <div class="workflow-main grid min-w-0 items-start gap-2.5">
        <div ref="scroller" class="workflow-scroll max-h-60 min-w-0 overflow-auto overscroll-contain rounded-lg border [scrollbar-width:thin]">
          <div class="relative min-w-full overflow-hidden bg-background" :style="{ width: stageWidth * scale + 'px', height: Math.max(194, height * scale) + 'px' }">
            <div
              ref="stage"
              class="workflow-stage absolute top-0 left-0 isolate origin-top-left"
              :style="{ width: stageWidth + 'px', height: height + 'px', transform: `scale(${scale})` }"
            >
              <svg class="pointer-events-none absolute inset-0 size-full overflow-visible" aria-hidden="true">
                <defs>
                  <marker :id="arrowId" markerWidth="7" markerHeight="7" viewBox="0 0 8 8" refX="7" refY="4" orient="auto">
                    <path d="M 0 0 L 8 4 L 0 8 Z" class="fill-muted-foreground" />
                  </marker>
                  <marker :id="activeArrowId" markerWidth="7" markerHeight="7" viewBox="0 0 8 8" refX="7" refY="4" orient="auto">
                    <path d="M 0 0 L 8 4 L 0 8 Z" class="fill-accent-foreground" />
                  </marker>
                </defs>
                <path
                  v-for="edge in edges"
                  :key="edge.key"
                  :d="edge.path"
                  :class="edge.active ? 'stroke-accent-foreground' : 'stroke-muted-foreground/75'"
                  :marker-end="`url(#${edge.active ? activeArrowId : arrowId})`"
                  fill="none"
                  stroke-width="1.5"
                />
              </svg>
              <AppTooltip v-for="node in positioned" :key="node.id" :text="[node.name, node.role].filter(Boolean).join(' · ')">
                <button
                  type="button"
                  class="workflow-node absolute flex touch-none cursor-grab items-center gap-2 rounded-lg border px-2.5 text-left outline-none select-none hover:border-ring/65 focus-visible:z-30 focus-visible:ring-2 focus-visible:ring-ring active:cursor-grabbing"
                  :class="node.id === selected?.id ? 'z-20 border-ring bg-accent text-accent-foreground' : 'z-10 bg-card text-card-foreground'"
                  :style="{ left: node.x + 'px', top: node.y + 'px', width: WIDTH + 'px', height: HEIGHT + 'px' }"
                  :aria-pressed="node.id === selected?.id"
                  :aria-describedby="instructionsId"
                  @click="selectedId = node.id"
                  @pointerdown="startDrag(node, $event)"
                  @pointermove="drag"
                  @pointerup="endDrag"
                  @pointercancel="endDrag"
                  @lostpointercapture="endDrag"
                  @keydown="moveWithKeys(node, $event)"
                >
                  <Grip class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-xs font-semibold">{{ node.name }}</span>
                    <span class="block truncate text-[11px] text-muted-foreground">{{ node.role || t("Worker", "Worker") }}</span>
                  </span>
                </button>
              </AppTooltip>
            </div>
          </div>
        </div>

        <fieldset class="min-w-0 rounded-lg border bg-card px-2.5 pb-2">
          <legend class="flex items-center gap-1.5 px-1 text-xs font-medium">
            <GitBranch class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
            {{ t("Prasyarat", "Prerequisites") }}
          </legend>
          <div v-if="selected" class="grid gap-1.5">
            <AppTooltip :text="selected.name">
              <p class="truncate px-0.5 text-xs text-muted-foreground">
                {{ t(`${selected.name} menunggu:`, `${selected.name} waits for:`) }}
              </p>
            </AppTooltip>
            <div v-if="otherNodes.length" class="grid max-h-32 gap-0.5 overflow-auto [scrollbar-width:thin]">
              <AppTooltip v-for="node in otherNodes" :key="node.id" :text="node.name">
                <label
                  class="flex min-w-0 cursor-pointer items-center gap-2 rounded px-1 py-1 text-xs hover:bg-muted"
                >
                  <Checkbox
                    :model-value="selected.dependsOn?.includes(node.id) ?? false"
                    :aria-label="t(`${selected.name} menunggu ${node.name}`, `${selected.name} waits for ${node.name}`)"
                    @update:model-value="checked => setPrerequisite(node.id, checked === true)"
                  />
                  <span class="truncate">{{ node.name }}</span>
                </label>
              </AppTooltip>
            </div>
            <p v-else class="px-0.5 text-xs text-muted-foreground">{{ t("Tambahkan worker lain untuk membuat dependensi.", "Add another worker to create a dependency.") }}</p>
          </div>
        </fieldset>
      </div>
    </template>
  </section>
</template>

<style scoped>
.workflow {
  container: workflow / inline-size;
}

.workflow-stage {
  background-color: var(--background);
  background-image: radial-gradient(var(--border) 1px, transparent 1px);
  background-size: 16px 16px;
}

@container workflow (min-width: 39rem) {
  .workflow-main {
    grid-template-columns: minmax(0, 1fr) 13rem;
  }
}
</style>
