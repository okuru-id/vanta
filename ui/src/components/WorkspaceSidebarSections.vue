<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useEventListener, useTimeoutFn } from "@vueuse/core";
import { LayoutGrid, Sparkles, Terminal } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import AppTooltip from "@/components/AppTooltip.vue";
import { t } from "@/lib/i18n";

const props = defineProps<{ mini: boolean }>();
const emit = defineEmits<{ terminal: [] }>();
const section = defineModel<string>({ required: true });
const sections = computed(() => [
  { value: "agent", icon: Sparkles, label: "Agent", title: "Agent" },
  { value: "tools", icon: LayoutGrid, label: "Tools", title: t("Alat ruang kerja", "Workspace tools") },
  { value: "local", icon: Terminal, label: "Terminal", title: "Terminal" },
]);

const panel = ref("");
const pinned = ref(false);
const { start: leave, stop: keep } = useTimeoutFn(() => {
  if (!pinned.value) close();
}, 180, { immediate: false });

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
function activate(value: string) {
  if (value === "local") {
    close();
    emit("terminal");
  } else if (panel.value === value && pinned.value) {
    close();
  } else {
    preview(value);
    pinned.value = true;
  }
}

defineExpose({ close });
watch(() => props.mini, close);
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
    class="flex min-h-0 flex-1 flex-col" @update:model-value="section = String($event)">
    <nav v-if="mini" id="workspace-groups" :aria-label="t('Panel sidebar', 'Sidebar panels')"
      class="flex flex-col items-center gap-1 py-1">
      <Button v-for="item in sections" :id="'group-' + item.value" :key="item.value"
        variant="ghost" size="icon" class="size-9 rounded-[9px]"
        :class="[
          (panel || section) === item.value && 'bg-accent text-accent-foreground',
          section === item.value && 'relative before:pointer-events-none before:absolute before:left-0 before:top-1/2 before:h-4 before:w-1 before:-translate-y-1/2 before:rounded-r-full before:bg-primary',
        ]"
        :aria-current="section === item.value ? 'true' : undefined"
        :aria-label="item.title" :aria-expanded="item.value !== 'local' ? panel === item.value : undefined"
        :aria-controls="item.value !== 'local' ? 'workspace-panel' : undefined"
        @mouseenter="preview(item.value)" @mouseleave="leave()" @click="activate(item.value)">
        <component :is="item.icon" class="size-[18px]" />
      </Button>
    </nav>
    <TabsList v-else :aria-label="t('Panel sidebar', 'Sidebar panels')"
      class="mb-2 h-auto w-full shrink-0 gap-0.5 rounded-none border-b bg-transparent px-1 py-1">
      <AppTooltip v-for="item in sections" :key="item.value" :text="item.title" side="bottom">
        <TabsTrigger :value="item.value" :aria-label="item.title"
          class="h-5 flex-auto gap-1 rounded px-0.5 py-0 text-[11px] leading-4 data-[state=active]:bg-accent data-[state=active]:shadow-none">
          <component :is="item.icon" class="size-3" aria-hidden="true" />
          {{ item.label }}
        </TabsTrigger>
      </AppTooltip>
    </TabsList>
    <!-- Keep the thread Teleport target mounted across mode changes. -->
    <div v-show="!mini || panel" id="workspace-panel" class="flex min-h-0 flex-1 flex-col"
      :class="mini && 'absolute top-11 bottom-0 left-full z-30 w-[min(max(280px,var(--thread-panel-width)),calc(100vw-76px))] rounded-r-xl border bg-sidebar py-2 shadow-lg'"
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
