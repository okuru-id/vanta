<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { useDocumentVisibility, useIntervalFn, useMediaQuery } from "@vueuse/core";
import { animate, type JSAnimation } from "animejs/animation";
import { stagger } from "animejs/utils";
import { Activity, Check, ChevronRight, CircleSlash, CircleX, ShieldAlert } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleTrigger, CollapsibleContent } from "@/components/ui/collapsible";
import { Tabs, TabsList, TabsTrigger, TabsContent } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";
import { CATEGORIES, finished, type ActivityCategory, type ActivityItem, type TurnActivity } from "@/lib/acpTimeline";
import { turnDisclosure } from "@/lib/acpDisclosure";
import AgentActivityItem from "./AgentActivityItem.vue";
import AgentCategoryIcon from "./AgentCategoryIcon.vue";

/** One collapsible summary for all internal work of a turn. Collapsed it is at most three
 *  compact lines; streaming updates change its text, never its row count. */
const props = defineProps<{ turn: TurnActivity; permissions: Set<string>; startedAt: number; cwd?: string; connecting?: boolean; visible?: boolean }>();

const ui = computed(() => turnDisclosure(props.turn.key));
const PAGE = 50;
/** Kotak 3×3 menyala bergelombang diagonal dari kiri-atas ke kanan-bawah. */
const TILE_COUNT = 9;
const WAVE_FPS = 20; // Batasi 20 fps agar halus sekaligus hemat CPU di WebKitGTK.

// Animasi gelombang memakai Anime.js JS engine (subpath import agar tree-shakeable, bukan WAAPI)
// sehingga tidak terkena bug CSS keyframes stuck di WebKitGTK dan tidak memicu re-render Vue per frame.
// Engine Anime.js otomatis menghentikan rAF ketika animasi dijeda/direvert (visible=false atau document.hidden).
const visibility = useDocumentVisibility();
const reducedMotion = useMediaQuery("(prefers-reduced-motion: reduce)");
const waveEl = ref<HTMLElement | null>(null);
const timerActive = computed(() => props.turn.live && props.visible !== false && visibility.value !== "hidden");
let waveAnim: JSAnimation | null = null;

function disposeWave() {
  if (!waveAnim) return;
  waveAnim.revert(false);
  waveAnim = null;
}

watch(
  [() => props.turn.live, reducedMotion, waveEl],
  ([live, reduced, el]) => {
    disposeWave();
    if (!live || !el || reduced) return;
    const tiles = el.querySelectorAll<HTMLElement>(".tile");
    if (!tiles.length) return;
    waveAnim = animate(tiles, {
      keyframes: {
        "0%": { opacity: 0.25, y: 0, scale: 0.72 },
        "50%": { opacity: 1, y: -1.25, scale: 1.06 },
        "100%": { opacity: 0.25, y: 0, scale: 0.72 },
      },
      duration: 720,
      delay: stagger(110, { grid: [3, 3], from: "first" }),
      ease: "inOutSine",
      frameRate: WAVE_FPS,
      composition: "none",
      autoplay: timerActive.value,
      loop: true,
    });
  },
  { immediate: true, flush: "post" },
);

watch(timerActive, active => {
  if (!waveAnim) return;
  if (active) waveAnim.play();
  else waveAnim.pause();
});

const elapsedSec = ref(0);
function syncElapsed() {
  const sec = props.startedAt ? Math.max(0, Math.floor((Date.now() - props.startedAt) / 1000)) : 0;
  if (sec !== elapsedSec.value) elapsedSec.value = sec;
}
const { pause, resume } = useIntervalFn(syncElapsed, 1000, { immediate: false });
watch([timerActive, () => props.startedAt], ([active]) => {
  syncElapsed();
  if (active) resume();
  else pause();
}, { immediate: true });
onUnmounted(() => {
  disposeWave();
  categoryIconRefs.clear();
});

function duration(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m ${String(s % 60).padStart(2, "0")}s`;
  return `${Math.floor(m / 60)}h ${String(m % 60).padStart(2, "0")}m`;
}

const end = computed(() => props.turn.execution?.entry);
const header = computed(() => {
  if (props.turn.live) return { icon: undefined, label: props.connecting ? t("Menghubungkan", "Connecting") : t("Bekerja", "Working"), time: duration(elapsedSec.value * 1000), class: "" };
  const e = end.value;
  if (!e) return { icon: Activity, label: t("Aktivitas", "Activity"), time: "", class: "" };
  if (e.status === "failed") return { icon: CircleX, label: t("Gagal setelah", "Failed after"), time: duration(e.duration), class: "text-destructive" };
  if (e.status === "cancelled") return { icon: CircleSlash, label: t("Dibatalkan setelah", "Cancelled after"), time: duration(e.duration), class: "" };
  return { icon: Check, label: t("Bekerja selama", "Worked for"), time: duration(e.duration), class: "" };
});

const META = computed(() => ({
  thinking: { label: t("Berpikir", "Thinking"), count: (n: number) => t(`${n} pikiran`, `${n} thought${n === 1 ? "" : "s"}`) },
  reading: { label: t("Membaca file", "Reading files"), count: (n: number) => t(`${n} baca`, `${n} read${n === 1 ? "" : "s"}`) },
  searching: { label: t("Menelusuri kode", "Searching codebase"), count: (n: number) => t(`${n} pencarian`, `${n} search${n === 1 ? "" : "es"}`) },
  executing: { label: t("Menjalankan perintah", "Executing commands"), count: (n: number) => t(`${n} perintah`, `${n} command${n === 1 ? "" : "s"}`) },
  editing: { label: t("Menyunting file", "Editing files"), count: (n: number) => t(`${n} suntingan`, `${n} edit${n === 1 ? "" : "s"}`) },
}) satisfies Record<ActivityCategory, unknown>);

// Counter order follows the example in the brief; thinking is the least informative.
const ORDER: ActivityCategory[] = ["reading", "searching", "executing", "editing", "thinking"];
const counters = computed(() => ORDER.flatMap(c => {
  const n = props.turn.categories[c].length;
  return n ? [META.value[c].count(n)] : [];
}));
const sections = computed(() => CATEGORIES.filter(c => props.turn.categories[c].length));

const waiting = computed(() => props.turn.tools.filter(tool => props.permissions.has(tool.toolCallId)));
const itemKey = (item: ActivityItem) => item.tool ? `t:${item.tool.toolCallId}:${item.index}` : `m:${item.index}`;
const label = (item?: ActivityItem) => {
  if (!item) return "";
  if (item.tool) return item.tool.title || item.tool.name || META.value[item.category].label;
  return t("Berpikir…", "Thinking…");
};

/** Third line: the one thing that needs attention now. */
const status = computed(() => {
  const turn = props.turn;
  if (waiting.value.length) {
    const first = waiting.value[0];
    return { icon: ShieldAlert, class: "text-warning", text: t("Menunggu izin", "Waiting for permission") + (first.title ? `: ${first.title}` : "") };
  }
  if (turn.live) {
    let text = props.connecting ? t("Menghubungkan agent…", "Connecting to agent…")
      : turn.running ? label(turn.current) : turn.lastRole === "agent" ? t("Menulis jawaban…", "Writing response…")
      : turn.lastRole === "thought" ? t("Berpikir…", "Thinking…") : turn.items.length ? label(turn.current) : t("Memulai…", "Starting…");
    if (turn.running > 1) text += t(` (+${turn.running - 1} paralel)`, ` (+${turn.running - 1} in parallel)`);
    return { icon: undefined, class: "text-muted-foreground", text };
  }
  if (turn.failed.length) {
    const last = turn.failed.at(-1)!;
    return { icon: CircleX, class: "text-destructive", text: t("Gagal", "Failed") + `: ${label(last)}` };
  }
  return undefined;
});

const shown = (id: string, list: ActivityItem[]) => list.slice(0, ui.value.limits[id] ?? PAGE);
const more = (id: string, list: ActivityItem[]) => list.length - shown(id, list).length;
const sectionState = (c: ActivityCategory) => {
  const list = props.turn.categories[c];
  if (list.some(i => i.tool && props.permissions.has(i.tool.toolCallId))) return { text: t("Perlu izin", "Permission required"), class: "text-warning" };
  const failed = list.filter(i => i.tool?.status === "failed").length;
  if (failed) return { text: t(`${failed} gagal`, `${failed} failed`), class: "text-destructive" };
  const running = list.filter(i => i.tool && !finished(i.tool.status)).length;
  if (running) return { text: t("Berjalan", "Running"), class: "text-muted-foreground" };
  return undefined;
};
const streamingItem = (item: ActivityItem) => props.turn.live && item.thought !== undefined && item.index === props.turn.end - 1;
const activityVisible = computed(
  () => ui.value.open && ui.value.view === "activity" && props.visible !== false && visibility.value !== "hidden",
);
const timelineVisible = computed(
  () => ui.value.open && ui.value.view === "timeline" && props.visible !== false && visibility.value !== "hidden",
);
const sectionActive = (c: ActivityCategory) => {
  if (!props.turn.live) return false;
  const list = props.turn.categories[c];
  if (list.some(i => i.tool && !finished(i.tool.status) && !props.permissions.has(i.tool.toolCallId))) return true;
  return c === "thinking" && !props.turn.running && props.turn.lastRole === "thought";
};
const categoryIconRefs = new Map<ActivityCategory, { pulse: (delay?: number) => void }>();
function setCategoryIconRef(c: ActivityCategory, el: unknown) {
  if (el && typeof (el as { pulse?: unknown }).pulse === "function") {
    categoryIconRefs.set(c, el as { pulse: (delay?: number) => void });
  } else {
    categoryIconRefs.delete(c);
  }
}
</script>

<template>
  <Collapsible v-model:open="ui.open" class="min-w-0 text-xs" :data-turn="turn.start" :aria-busy="turn.live">
    <CollapsibleTrigger as-child>
      <Button variant="ghost" size="xs" class="-ml-1.5 h-6 max-w-full gap-1.5 px-1.5 text-[12.5px] font-normal text-muted-foreground transition-colors hover:text-foreground">
        <span v-if="turn.live" ref="waveEl" class="wave grid size-3.5 shrink-0 grid-cols-3 grid-rows-3 gap-px" aria-hidden="true">
          <span v-for="i in TILE_COUNT" :key="i" class="tile rounded-[1px] bg-primary" />
        </span>
        <component :is="header.icon" v-else class="size-3.5 shrink-0" :class="header.class" />
        <span :class="header.class" :role="turn.live ? 'status' : undefined">{{ header.label }}</span>
        <span v-if="header.time" class="tabular-nums">{{ turn.live ? "·" : "" }} {{ header.time }}</span>
        <ChevronRight class="size-3 shrink-0 transition-transform" :class="ui.open && 'rotate-90'" />
      </Button>
    </CollapsibleTrigger>
    <!-- Collapsed lines: fixed line height so streaming changes text, not layout. -->
    <p v-if="counters.length || turn.failed.length || turn.live" class="h-5 truncate pl-5 leading-5 text-muted-foreground tabular-nums">
      <template v-if="counters.length">{{ counters.join(" · ") }}</template>
      <template v-else-if="turn.live">{{ t("Belum ada aktivitas", "No activity yet") }}</template>
      <span v-if="turn.failed.length" class="text-destructive"> · {{ t(`${turn.failed.length} gagal`, `${turn.failed.length} failed`) }}</span>
    </p>
    <p v-if="status" class="flex h-5 min-w-0 items-center gap-1 pl-5 leading-5" :class="status.class" :aria-live="turn.live ? 'polite' : undefined">
      <component :is="status.icon" v-if="status.icon" class="size-3 shrink-0" />
      <span class="truncate" :title="status.text">{{ status.text }}</span>
    </p>

    <CollapsibleContent class="mt-1 min-w-0 pl-5">
      <Tabs v-model="ui.view" class="min-w-0 gap-1">
        <TabsList class="h-6 w-fit p-0.5">
          <TabsTrigger value="activity" class="h-5 px-2 text-[11.5px] font-normal">{{ t("Aktivitas", "Activity") }}</TabsTrigger>
          <TabsTrigger value="timeline" class="h-5 px-2 text-[11.5px] font-normal">{{ t("Kronologi", "Timeline") }} <span class="tabular-nums opacity-70">{{ turn.items.length }}</span></TabsTrigger>
        </TabsList>
        <TabsContent value="activity" class="grid min-w-0 gap-0.5">
          <p v-if="!sections.length" class="h-6 leading-6 text-muted-foreground">{{ t("Belum ada aktivitas", "No activity yet") }}</p>
          <Collapsible v-for="(c, idx) in sections" :key="c" v-model:open="ui.sections[c]" class="min-w-0">
            <CollapsibleTrigger as-child>
              <Button
                variant="ghost"
                size="xs"
                class="h-6 w-full min-w-0 justify-start gap-1.5 px-1.5 font-normal text-muted-foreground transition-colors hover:text-foreground"
                @mouseenter="categoryIconRefs.get(c)?.pulse()"
              >
                <AgentCategoryIcon
                  :ref="el => setCategoryIconRef(c, el)"
                  :category="c"
                  :active="sectionActive(c)"
                  :count="turn.categories[c].length"
                  :visible="activityVisible"
                  :reduced-motion="reducedMotion"
                  play-on-mount
                  :mount-delay="idx * 65"
                />
                <span class="truncate">{{ META[c].label }}</span>
                <span class="tabular-nums opacity-70">{{ turn.categories[c].length }}</span>
                <span v-if="sectionState(c)" class="truncate text-[11px]" :class="sectionState(c)!.class">{{ sectionState(c)!.text }}</span>
                <ChevronRight class="ml-auto size-3 shrink-0 transition-transform" :class="ui.sections[c] && 'rotate-90'" />
              </Button>
            </CollapsibleTrigger>
            <CollapsibleContent class="ml-2.5 grid min-w-0 border-l pl-2">
              <AgentActivityItem v-for="item in shown(c, turn.categories[c])" :key="itemKey(item)" v-model:open="ui.items[itemKey(item)]"
                :item="item" :permission="!!item.tool && permissions.has(item.tool.toolCallId)" :streaming="streamingItem(item)"
                :visible="activityVisible && !!ui.sections[c]" :reduced-motion="reducedMotion" :cwd="cwd" />
              <Button v-if="more(c, turn.categories[c])" variant="ghost" size="xs" class="h-6 w-fit px-1.5 text-[11px] text-muted-foreground"
                @click="ui.limits[c] = (ui.limits[c] ?? PAGE) + PAGE * 4">
                {{ t(`Tampilkan ${more(c, turn.categories[c])} lagi`, `Show ${more(c, turn.categories[c])} more`) }}
              </Button>
            </CollapsibleContent>
          </Collapsible>
        </TabsContent>
        <TabsContent value="timeline" class="grid min-w-0">
          <p v-if="!turn.items.length" class="h-6 leading-6 text-muted-foreground">{{ t("Belum ada aktivitas", "No activity yet") }}</p>
          <AgentActivityItem v-for="(item, n) in shown('timeline', turn.items)" :key="itemKey(item)" v-model:open="ui.items['timeline:' + itemKey(item)]"
            :item="item" :order="n + 1" show-category :permission="!!item.tool && permissions.has(item.tool.toolCallId)" :streaming="streamingItem(item)"
            :visible="timelineVisible" :reduced-motion="reducedMotion" :cwd="cwd" />
          <Button v-if="more('timeline', turn.items)" variant="ghost" size="xs" class="h-6 w-fit px-1.5 text-[11px] text-muted-foreground"
            @click="ui.limits.timeline = (ui.limits.timeline ?? PAGE) + PAGE * 4">
            {{ t(`Tampilkan ${more('timeline', turn.items)} lagi`, `Show ${more('timeline', turn.items)} more`) }}
          </Button>
        </TabsContent>
      </Tabs>
    </CollapsibleContent>
  </Collapsible>
</template>

<style scoped>
.wave {
  contain: layout style;
}
.tile {
  opacity: 0.25;
  transform: scale(0.72);
}
@media (prefers-reduced-motion: reduce) {
  .tile { opacity: 0.7; transform: none; }
}
</style>
