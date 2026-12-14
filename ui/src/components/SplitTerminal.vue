<script setup lang="ts">
import { computed, ref } from "vue";
import SshTerminal from "@/components/SshTerminal.vue";
import { closePane, focusPane, nextPane, place, splitPane, type Bar, type TermTab } from "@/lib/split";
import { combo, termConfig } from "@/lib/terminal";

const props = defineProps<{
  tab: TermTab;
  /** Tab ini sedang tampil. */
  active: boolean;
}>();
const emit = defineEmits<{ close: []; activate: [] }>();

const el = ref<HTMLElement | null>(null);
const layout = computed(() => place(props.tab.root));
const multi = computed(() => layout.value.panes.length > 1);

/** Teruskan garis pembatas melalui padding hingga ke bingkai terminal. */
function span(start: number, size: number) {
  const before = start <= 0 ? "var(--terminal-padding)" : "0px";
  const after = start + size >= 99.9 ? "var(--terminal-padding)" : "0px";
  return { start: `calc(${start}% - ${before})`, size: `calc(${size}% + ${before} + ${after})` };
}

function barStyle({ split, box }: Bar) {
  if (split.row) {
    const y = span(box.y, box.h);
    return { left: `calc(${box.x + box.w * split.ratio}% - 4px)`, top: y.start, width: "8px", height: y.size };
  }
  const x = span(box.x, box.w);
  return { left: x.start, top: `calc(${box.y + box.h * split.ratio}% - 4px)`, width: x.size, height: "8px" };
}

/** Tombol tutup panel masih ditahan setelah menutup panel. */
let closing = false;
/**
 * Pintasan yang hanya berlaku saat terminal dibagi. Ditangani di sini, bukan di panelnya: selama
 * tombol tutup ditahan, jangan sampai terkirim ke panel berikutnya.
 */
function onKey(e: KeyboardEvent) {
  const key = combo(e);
  if (!key) return;
  const c = termConfig;
  if (key === c.closePaneKey) {
    if (!e.repeat) closing = multi.value;
    if (!closing) return;
    if (!e.repeat) closePane(props.tab, props.tab.pane);
  } else {
    const dir = {
      [c.focusLeftKey]: [-1, 0],
      [c.focusRightKey]: [1, 0],
      [c.focusUpKey]: [0, -1],
      [c.focusDownKey]: [0, 1],
    }[key];
    if (!dir || !multi.value) return;
    focusPane(props.tab, dir[0], dir[1]);
  }
  e.preventDefault();
  e.stopPropagation();
}

function grab(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
}
function drag(e: PointerEvent, { split, box }: Bar) {
  if (!(e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) return;
  const r = el.value!.getBoundingClientRect();
  const at = split.row
    ? (((e.clientX - r.left) / r.width) * 100 - box.x) / box.w
    : (((e.clientY - r.top) / r.height) * 100 - box.y) / box.h;
  split.ratio = Math.min(0.9, Math.max(0.1, at));
}
</script>

<template>
  <div ref="el" class="relative h-full" @keydown.capture="onKey">
    <div
      v-for="{ key, box } in layout.panes"
      :key="key"
      class="absolute transition-opacity"
      :class="multi && ['p-1', tab.pane !== key && 'opacity-60']"
      :style="{ left: `${box.x}%`, top: `${box.y}%`, width: `${box.w}%`, height: `${box.h}%` }"
      @focusin="tab.pane = key"
    >
      <SshTerminal
        :id="tab.id"
        :background="tab.background"
        :terminal-name="multi ? tab.name + ' · #' + key : tab.name"
        @activate="tab.pane = key; emit('activate')"
        :pane="key"
        :snippet="tab.snippet?.pane === key ? tab.snippet : undefined"
        @consumed="delete tab.snippet"
        :transfer="tab.transfer"
        :proxy-agent="tab.proxyAgent"
        :ubuntu-upgrade="Boolean(tab.ubuntuUpgrade)"
        :active="active"
        :focused="tab.pane === key"
        @close="closePane(tab, key) || emit('close')"
        @split="(row) => splitPane(tab, row)"
        @next="nextPane(tab)"
        @app="(name) => (tab.apps[key] = name)"
        @ubuntu-upgrade-status="(status) => (tab.ubuntuUpgrade = status)"
      />
    </div>
    <!-- Garis pembatas: geser untuk mengubah ukuran, klik dua kali untuk membagi rata. -->
    <div
      v-for="(bar, i) in layout.bars"
      :key="i"
      class="absolute touch-none rounded-full transition-colors before:absolute before:bg-border hover:bg-primary/50 active:bg-primary/50"
      :class="bar.split.row ? 'cursor-col-resize before:inset-y-0 before:left-1/2 before:w-px' : 'cursor-row-resize before:inset-x-0 before:top-1/2 before:h-px'"
      :style="barStyle(bar)"
      @mousedown.prevent
      @pointerdown="grab"
      @pointermove="drag($event, bar)"
      @dblclick="bar.split.ratio = 0.5"
    />
  </div>
</template>
