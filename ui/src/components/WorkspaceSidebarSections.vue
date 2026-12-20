<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useEventListener, useResizeObserver, useTimeoutFn } from "@vueuse/core";
import { LayoutGrid, Sparkles, Terminal } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsTrigger } from "@/components/ui/tabs";
import AnimatedTabsList from "@/components/AnimatedTabsList.vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { t } from "@/lib/i18n";

const props = defineProps<{ mini: boolean }>();
const emit = defineEmits<{ open: [section: string] }>();
const section = defineModel<string>({ required: true });
const sections = computed(() => [
  { value: "agent", icon: Sparkles, label: "Agent", title: "Agent" },
  { value: "tools", icon: LayoutGrid, label: "Tools", title: t("Alat ruang kerja", "Workspace tools") },
  { value: "local", icon: Terminal, label: "Terminal", title: "Terminal" },
]);

const MINI_BAR_HEIGHT = 16;
const SECTION_ORDER: Record<string, number> = { agent: 0, tools: 1, local: 2 };

const panel = ref("");
const pinned = ref(false);
const panelDir = ref<"" | "forward" | "backward">("");
const { start: leave, stop: keep } = useTimeoutFn(() => {
  if (!pinned.value) close();
}, 180, { immediate: false });

let openFrame = 0;
let openFollowFrame = 0;
function cancelScheduledOpen() {
  cancelAnimationFrame(openFrame);
  cancelAnimationFrame(openFollowFrame);
  openFrame = 0;
  openFollowFrame = 0;
}
/** Biarkan animasi pil dan panel sidebar mulai lebih dulu sebelum halaman utama yang berat dimuat. */
function scheduleOpen(value: string) {
  cancelScheduledOpen();
  openFrame = requestAnimationFrame(() => {
    openFrame = 0;
    openFollowFrame = requestAnimationFrame(() => {
      openFollowFrame = 0;
      emit("open", value);
    });
  });
}

const miniNavEl = ref<HTMLElement | null>(null);
const miniPillBox = ref({ x: 0, y: 0, w: 0, h: 0 });
const miniBarBox = ref({ x: 0, y: 0, visible: false });
const miniHighlight = computed(() => panel.value || section.value);

function measureMini() {
  const nav = miniNavEl.value;
  if (!props.mini || !nav) {
    miniPillBox.value.w = 0;
    miniBarBox.value.visible = false;
    return;
  }
  const pillTarget = nav.querySelector<HTMLElement>(`#group-${miniHighlight.value}`);
  miniPillBox.value = pillTarget && pillTarget.offsetWidth && pillTarget.offsetHeight
    ? { x: pillTarget.offsetLeft, y: pillTarget.offsetTop, w: pillTarget.offsetWidth, h: pillTarget.offsetHeight }
    : { x: 0, y: 0, w: 0, h: 0 };

  const barTarget = nav.querySelector<HTMLElement>(`#group-${section.value}`);
  miniBarBox.value = barTarget && barTarget.offsetHeight
    ? { x: barTarget.offsetLeft, y: barTarget.offsetTop + (barTarget.offsetHeight - MINI_BAR_HEIGHT) / 2, visible: true }
    : { x: 0, y: 0, visible: false };
}

function close() {
  keep();
  panel.value = "";
  pinned.value = false;
}
function preview(value: string) {
  if (value === "local") return leave();
  keep();
  if (panel.value !== value) pinned.value = false;
  panel.value = value;
}
function select(value: string) {
  section.value = value;
  scheduleOpen(value);
}
function activate(value: string) {
  if (value === "local") {
    section.value = value;
    close();
    scheduleOpen(value);
  } else if (panel.value === value && pinned.value) {
    close();
  } else {
    section.value = value;
    preview(value);
    pinned.value = true;
    scheduleOpen(value);
  }
}

defineExpose({ close });

onMounted(() => nextTick(measureMini));
onBeforeUnmount(cancelScheduledOpen);
useResizeObserver(miniNavEl, measureMini);

const activeTab = computed(() => (props.mini ? panel.value : section.value));
watch(activeTab, (next, prev) => {
  if (!next || !prev || next === prev) return;
  const from = SECTION_ORDER[prev];
  const to = SECTION_ORDER[next];
  if (from !== undefined && to !== undefined) {
    panelDir.value = to > from ? "forward" : "backward";
  }
});

watch(() => props.mini, (mini) => {
  panelDir.value = "";
  close();
  if (!mini) {
    miniPillBox.value.w = 0;
    miniBarBox.value.visible = false;
    return;
  }
  nextTick(measureMini);
});

watch([section, miniHighlight], () => {
  if (props.mini) nextTick(measureMini);
});

useEventListener(window, "pointerdown", event => {
  if (panel.value && event.target instanceof Element &&
    !event.target.closest("#workspace-groups, #workspace-panel, .agent-thread-list-menu, [role=dialog]")) close();
}, { capture: true });
useEventListener(window, "keydown", event => {
  if (event.key !== "Escape" || !panel.value || event.defaultPrevented || document.querySelector('[role=dialog], [role=menu]')) return;
  document.getElementById("group-" + panel.value)?.focus();
  close();
});
useEventListener(window, "blur", () => {
  setTimeout(() => { if (document.activeElement instanceof HTMLIFrameElement) close(); });
});
</script>

<template>
  <Tabs :model-value="mini ? panel : section" :unmount-on-hide="false"
    class="flex min-h-0 flex-1 flex-col" @update:model-value="select(String($event))">
    <nav v-if="mini" id="workspace-groups" ref="miniNavEl" :aria-label="t('Panel sidebar', 'Sidebar panels')"
      class="relative flex flex-col items-center gap-1 py-1">
      <span
        v-if="miniPillBox.w"
        aria-hidden="true"
        class="mini-pill pointer-events-none absolute top-0 left-0 z-0 rounded-[9px] bg-accent"
        :style="{ width: `${miniPillBox.w}px`, height: `${miniPillBox.h}px`, transform: `translate3d(${miniPillBox.x}px, ${miniPillBox.y}px, 0)` }"
      />
      <span
        v-if="miniBarBox.visible"
        aria-hidden="true"
        class="mini-bar pointer-events-none absolute top-0 left-0 z-20 h-4 w-1 rounded-r-full bg-primary"
        :style="{ transform: `translate3d(${miniBarBox.x}px, ${miniBarBox.y}px, 0)` }"
      />
      <Button v-for="item in sections" :id="'group-' + item.value" :key="item.value"
        variant="ghost" size="icon" class="relative z-10 size-9 rounded-[9px]"
        :class="[
          (panel || section) === item.value && 'text-accent-foreground hover:bg-transparent dark:hover:bg-transparent',
          !miniPillBox.w && (panel || section) === item.value && 'bg-accent',
          !miniBarBox.visible && section === item.value && 'before:pointer-events-none before:absolute before:left-0 before:top-1/2 before:h-4 before:w-1 before:-translate-y-1/2 before:rounded-r-full before:bg-primary',
        ]"
        :aria-current="section === item.value ? 'true' : undefined"
        :aria-label="item.title" :aria-expanded="item.value !== 'local' ? panel === item.value : undefined"
        :aria-controls="item.value !== 'local' ? 'workspace-panel' : undefined"
        @mouseenter="preview(item.value)" @mouseleave="leave()" @click="activate(item.value)">
        <component :is="item.icon" class="size-[18px]" />
      </Button>
    </nav>
    <AnimatedTabsList v-else :aria-label="t('Panel sidebar', 'Sidebar panels')"
      class="mb-2 h-auto w-full shrink-0 gap-0.5 rounded-none border-b bg-transparent px-1 py-1 [--tabs-pill:var(--accent)] [--tabs-pill-shadow:none]"
      pill-class="rounded">
      <AppTooltip v-for="item in sections" :key="item.value" :text="item.title" side="bottom">
        <TabsTrigger :value="item.value" :aria-label="item.title"
          class="h-5 flex-auto gap-1 rounded px-0.5 py-0 text-[11px] leading-4">
          <component :is="item.icon" class="size-3" aria-hidden="true" />
          {{ item.label }}
        </TabsTrigger>
      </AppTooltip>
    </AnimatedTabsList>
    <!-- Keep the thread Teleport target mounted across mode changes. -->
    <div v-show="!mini || panel" id="workspace-panel" :data-vanta-overlay="mini ? '' : undefined" :data-dir="panelDir || undefined" :data-mini="mini ? 'true' : undefined"
      class="flex min-h-0 flex-1 flex-col overflow-hidden"
      :class="mini && 'mini-floating-panel absolute top-11 bottom-0 left-full z-30 w-[min(max(280px,var(--thread-panel-width)),calc(100vw-76px))] rounded-r-xl border bg-sidebar py-2 shadow-lg'"
      @mouseenter="keep()" @mouseleave="leave()" @pointerdown="mini && (pinned = true)">
      <TabsContent value="agent" class="flex min-h-0 flex-col overflow-hidden hidden:hidden">
        <slot name="agent" :close="close" />
      </TabsContent>
      <TabsContent value="tools" class="flex min-h-0 flex-col hidden:hidden">
        <slot name="tools" :close="close" />
      </TabsContent>
      <TabsContent value="local" class="overlay-scroll flex min-h-0 flex-col gap-1 overflow-y-auto px-2 hidden:hidden">
        <slot name="terminal" />
      </TabsContent>
    </div>
  </Tabs>
</template>

<style scoped>
.mini-pill,
.mini-bar {
  will-change: transform;
  transition:
    transform 0.28s cubic-bezier(0.4, 0, 0.2, 1),
    width 0.28s cubic-bezier(0.4, 0, 0.2, 1),
    height 0.28s cubic-bezier(0.4, 0, 0.2, 1);
}
.mini-floating-panel {
  animation: mini-panel-in 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}
#workspace-panel :deep([data-slot="tabs-content"]) {
  animation: none;
}
#workspace-panel[data-dir="forward"] :deep([data-slot="tabs-content"][data-state="active"]) {
  animation: sidebar-tab-from-right 0.26s cubic-bezier(0.22, 1, 0.36, 1);
}
#workspace-panel[data-dir="backward"] :deep([data-slot="tabs-content"][data-state="active"]) {
  animation: sidebar-tab-from-left 0.26s cubic-bezier(0.22, 1, 0.36, 1);
}
#workspace-panel[data-mini="true"][data-dir="forward"] :deep([data-slot="tabs-content"][data-state="active"]) {
  animation: sidebar-tab-from-bottom 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}
#workspace-panel[data-mini="true"][data-dir="backward"] :deep([data-slot="tabs-content"][data-state="active"]) {
  animation: sidebar-tab-from-top 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}
@keyframes mini-panel-in {
  from {
    opacity: 0;
    transform: translate3d(-6px, 0, 0);
  }
  to {
    opacity: 1;
    transform: none;
  }
}
@keyframes sidebar-tab-from-right {
  from {
    opacity: 0;
    transform: translate3d(16px, 0, 0);
  }
  to {
    opacity: 1;
    transform: none;
  }
}
@keyframes sidebar-tab-from-left {
  from {
    opacity: 0;
    transform: translate3d(-16px, 0, 0);
  }
  to {
    opacity: 1;
    transform: none;
  }
}
@keyframes sidebar-tab-from-bottom {
  from {
    opacity: 0;
    transform: translate3d(0, 12px, 0);
  }
  to {
    opacity: 1;
    transform: none;
  }
}
@keyframes sidebar-tab-from-top {
  from {
    opacity: 0;
    transform: translate3d(0, -12px, 0);
  }
  to {
    opacity: 1;
    transform: none;
  }
}
@media (prefers-reduced-motion: reduce) {
  .mini-pill,
  .mini-bar {
    transition: none;
  }
  .mini-floating-panel,
  #workspace-panel :deep([data-slot="tabs-content"][data-state="active"]) {
    animation: none;
  }
}
</style>
