<script setup lang="ts">
import { computed, ref } from "vue";
import type { SplitterPanel } from "reka-ui";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { matchesShortcut } from "@/lib/shortcuts";

const props = defineProps<{ width: number; stacked: boolean; focused: boolean }>();
type Side = "chat" | "sidebar";
const chatPanel = ref<InstanceType<typeof SplitterPanel>>();
const sidebar = ref<InstanceType<typeof SplitterPanel>>();
const defaults = { width: 360, heightPercent: 55, chatWidth: 380 };
const sizes = useDb<{ width: number; heightPercent: number; chatWidth?: number }>("vanta-studio-panel", { ...defaults });
// Splitter percentages exclude the two 1px handles.
const available = computed(() => Math.max(1, props.width - 2));
const px = (value: number) => 100 * value / available.value;
const sidebarMin = computed(() => props.stacked ? 40 : px(304));
const chatMin = computed(() => px(280));
const sidebarMax = computed(() => props.stacked ? 70
  : Math.max(sidebarMin.value, px(Math.min(760, available.value - 320 - 280))));
const chatMax = computed(() => Math.max(chatMin.value, px(Math.min(640, available.value - 320 - 304))));
function sidebarSize({ width, heightPercent }: { width: number; heightPercent: number }) {
  const percent = props.stacked ? heightPercent : px(width);
  return Math.min(sidebarMax.value, Math.max(sidebarMin.value, percent));
}
const chatSize = (width = defaults.chatWidth) => Math.min(chatMax.value, Math.max(chatMin.value, px(width)));

// Only persist deliberate changes. A smaller window may temporarily constrain the panel.
function rememberSize() {
  const percent = sidebar.value?.getSize();
  if (percent) {
    if (props.stacked) sizes.value.heightPercent = Math.round(percent);
    else sizes.value.width = Math.round(percent * available.value / 100);
  }
  const chat = !props.stacked && chatPanel.value?.getSize();
  if (chat) sizes.value.chatWidth = Math.round(chat * available.value / 100);
}
function reset(side: Side) {
  if (side === "chat") {
    sizes.value.chatWidth = defaults.chatWidth;
    chatPanel.value?.resize(chatSize());
  } else {
    if (props.stacked) sizes.value.heightPercent = defaults.heightPercent;
    else sizes.value.width = defaults.width;
    sidebar.value?.resize(sidebarSize(defaults));
  }
}
function resizeKey(side: Side, event: KeyboardEvent) {
  if (matchesShortcut("panelReset", event)) {
    event.preventDefault();
    reset(side);
  }
}
// Focus mode only hides the panels. Their sizes, chat draft and tabs stay mounted.
const handleClass = "z-10 shrink-0 data-[state=drag]:bg-primary data-[state=hover]:bg-primary";
const handleTitle = computed(() => t("Geser untuk ubah ukuran · Klik 2x untuk reset", "Drag to resize · Double-click to reset"));
</script>

<template>
  <ResizablePanelGroup :key="String(stacked)" :direction="stacked ? 'vertical' : 'horizontal'" :keyboard-resize-by="2" class="min-h-0 flex-1">
    <template v-if="!stacked">
      <ResizablePanel id="studio-chat" ref="chatPanel" :order="1" :min-size="chatMin" :max-size="chatMax"
        :default-size="chatSize(sizes.chatWidth)" :class="{ hidden: focused }" class="flex min-h-0 min-w-0 flex-col bg-card">
        <slot name="chat" />
      </ResizablePanel>
      <ResizableHandle v-show="!focused" id="studio-chat-handle" with-handle :class="handleClass"
        :aria-label="t('Ubah lebar panel Agent', 'Resize Agent panel width')" :title="handleTitle"
        @dragging="!$event && rememberSize()" @keydown.stop="resizeKey('chat', $event)"
        @keyup.left.right.up.down.home.end="rememberSize" @dblclick="reset('chat')" />
    </template>
    <ResizablePanel id="studio-canvas" :order="2" :min-size="stacked ? 30 : px(320)" class="flex min-h-0 min-w-0">
      <slot />
    </ResizablePanel>
    <ResizableHandle v-show="!focused" id="studio-sidebar-handle" with-handle :class="handleClass"
      :aria-label="stacked ? t('Ubah tinggi panel Studio', 'Resize Studio panel height') : t('Ubah lebar panel Studio', 'Resize Studio panel width')"
      :title="handleTitle"
      @dragging="!$event && rememberSize()" @keydown.stop="resizeKey('sidebar', $event)"
      @keyup.left.right.up.down.home.end="rememberSize" @dblclick="reset('sidebar')" />
    <ResizablePanel id="studio-sidebar" ref="sidebar" :order="3" :min-size="sidebarMin" :max-size="sidebarMax"
      :default-size="sidebarSize(sizes)" :class="{ hidden: focused }" class="flex min-h-0 min-w-0 flex-col bg-card">
      <slot name="panel" :stacked="stacked" />
    </ResizablePanel>
  </ResizablePanelGroup>
</template>
