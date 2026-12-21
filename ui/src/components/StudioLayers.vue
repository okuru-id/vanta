<script setup lang="ts">
import { shapeIcons } from "@/lib/studioShapes";
import { useElementSize } from "@vueuse/core";
import { computed, onDeactivated, ref } from "vue";
import { Circle, Columns3, Component, Diamond, Eye, EyeOff, Frame, GripVertical, Group, Image, Lock, LockOpen, Rows3, Shapes, Square, Type } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { layout, reorderAt, type Layer, type SceneItem } from "@/lib/studio";
import { t } from "@/lib/i18n";

const props = defineProps<{ layers: Layer[]; selection: string[] }>();
const emit = defineEmits<{
  select: [id: string, extend: boolean];
  fit: [item: SceneItem];
  commit: [layers: Layer[]];
}>();
const icons = { ...shapeIcons, frame: Frame, group: Group, rectangle: Square, ellipse: Circle, text: Type };
const rows = computed(() => layout(props.layers, true).filter(l => !l.instanceRoot));
function icon(item: SceneItem) {
  if (item.component) return Component;
  if (item.instance) return Diamond;
  if (item.image && item.kind === "rectangle") return item.image.format === "lucide" ? Shapes : Image;
  return item.autoLayout ? (item.autoLayout.direction === "x" ? Columns3 : Rows3) : icons[item.kind];
}
const drag = ref<{ pointer: number; item: SceneItem; target?: string; above?: boolean }>();
const list = ref<HTMLElement>();
// Measure the same h-7 as a row so changing the app font size keeps offsets accurate.
const sample = ref<HTMLElement>();
const { height } = useElementSize(list);
const { height: rowHeight } = useElementSize(sample);
const scrollTop = ref(0);
const windowRows = computed(() => {
  const size = rowHeight.value || 28;
  const count = rows.value.length;
  const first = Math.min(Math.floor(scrollTop.value / size), Math.max(0, count - Math.ceil(height.value / size)));
  const start = Math.max(0, first - 5);
  const end = Math.min(count, first + Math.ceil(height.value / size) + 6);
  return { before: start * size, after: (count - end) * size, items: rows.value.slice(start, end) };
});

function toggle(item: SceneItem, key: "hidden" | "locked") {
  emit("commit", props.layers.map(l => l.id === item.id ? { ...l, [key]: !l[key] } : l));
}
function start(e: PointerEvent, item: SceneItem) {
  if (e.button || item.blocked) return;
  // The originating grip may scroll out of the rendered window during a drag.
  list.value!.setPointerCapture(e.pointerId);
  drag.value = { pointer: e.pointerId, item };
}
function move(e: PointerEvent) {
  const state = drag.value;
  if (!state || state.pointer !== e.pointerId) return;
  state.target = undefined;
  const container = list.value!;
  const rect = container.getBoundingClientRect();
  if (e.clientY < rect.top + 16) container.scrollTop -= 8;
  if (e.clientY > rect.bottom - 16) container.scrollTop += 8;
  const row = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-row]");
  if (!row || !container.contains(row)) return;
  const target = rows.value.find(item => item.id === row.dataset.row);
  if (!target || state.item.parent !== target.parent || target.id === state.item.id) return;
  state.target = target.id;
  state.above = e.clientY < row.getBoundingClientRect().top + row.offsetHeight / 2;
}
function finish(e: PointerEvent) {
  const state = drag.value;
  if (!state || state.pointer !== e.pointerId) return;
  drag.value = undefined;
  if (e.type === "pointerup" && state.target) {
    const after = state.item.inFlow ? !state.above : !!state.above;
    emit("commit", reorderAt(props.layers, state.item.id, state.target, after));
  }
}
onDeactivated(() => { drag.value = undefined; });
</script>

<template>
  <div ref="list" class="relative min-h-0 flex-1 overflow-auto px-1.5 pb-2 select-none [overflow-anchor:none]"
    @scroll.passive="scrollTop = ($event.target as HTMLElement).scrollTop"
    @pointermove="move" @pointerup="finish" @lostpointercapture="finish" @pointercancel="finish">
    <div ref="sample" aria-hidden="true" class="pointer-events-none invisible absolute top-0 h-7" />
    <div aria-hidden="true" :style="{ height: windowRows.before + 'px' }" />
    <div v-for="item in windowRows.items" :key="item.id" :data-row="item.id"
      class="group/row flex h-7 items-center rounded-md"
      :class="{
        'bg-accent text-accent-foreground': selection.includes(item.id),
        'hover:bg-muted': !selection.includes(item.id),
        'border-t-2 border-primary': drag?.target === item.id && drag.above,
        'border-b-2 border-primary': drag?.target === item.id && !drag.above,
        'opacity-50': drag?.item.id === item.id,
      }">
      <Button variant="ghost" size="icon-xs" class="w-4 cursor-grab touch-none text-muted-foreground active:cursor-grabbing"
        :disabled="item.blocked" :aria-label="t('Geser layer ', 'Reorder layer ') + item.name" @pointerdown.prevent="start($event, item)">
        <GripVertical />
      </Button>
      <Button variant="ghost" size="sm" class="h-6 min-w-0 flex-1 justify-start gap-1.5 text-xs" :style="{ paddingLeft: (2 + item.depth * 10) + 'px' }"
        :disabled="item.blocked || item.concealed" :aria-pressed="selection.includes(item.id)" :title="item.name"
        @click="emit('select', item.id, $event.shiftKey)" @dblclick="emit('fit', item)">
        <component :is="icon(item)" :stroke-width="1.5" non-scaling-stroke data-icon="inline-start" />
        <span class="truncate">{{ item.name }}<template v-if="item.component"> · {{ item.component.variant }}</template></span>
      </Button>
      <div class="flex group-hover/row:opacity-100 focus-within:opacity-100" :class="{ 'opacity-0': !item.locked && !item.hidden }">
        <Button variant="ghost" size="icon-xs" class="w-5" :aria-pressed="!!item.locked"
          :aria-label="(item.locked ? t('Buka kunci ', 'Unlock ') : t('Kunci ', 'Lock ')) + item.name"
          @click="toggle(item, 'locked')">
          <Lock v-if="item.locked" /><LockOpen v-else />
        </Button>
        <Button variant="ghost" size="icon-xs" class="w-5" :aria-pressed="!!item.hidden"
          :aria-label="(item.hidden ? t('Tampilkan ', 'Show ') : t('Sembunyikan ', 'Hide ')) + item.name"
          @click="toggle(item, 'hidden')">
          <EyeOff v-if="item.hidden" /><Eye v-else />
        </Button>
      </div>
    </div>
    <div aria-hidden="true" :style="{ height: windowRows.after + 'px' }" />
    <p v-if="!rows.length" class="px-2 py-1 text-xs text-muted-foreground">{{ t("Belum ada layer", "No layers yet") }}</p>
  </div>
</template>
