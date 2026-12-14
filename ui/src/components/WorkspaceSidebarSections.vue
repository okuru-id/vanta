<script setup lang="ts">
import { computed } from "vue";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { useDb } from "@/lib/db";

const props = defineProps<{
  mini: boolean;
  toolsOpen: boolean;
  threadsOpen: boolean;
  resizeLabel: string;
}>();

const minSize = 18;
const savedSize = useDb("vanta-workspace-tools-size", 50);
const initialSize = Number.isFinite(savedSize.value)
  ? Math.max(minSize, Math.min(100 - minSize, savedSize.value))
  : 50;
const resizable = computed(() => !props.mini && props.toolsOpen && props.threadsOpen);

function saveLayout([toolsSize, threadsSize]: number[]) {
  if (resizable.value && Number.isFinite(toolsSize) && Number.isFinite(threadsSize)) {
    savedSize.value = toolsSize;
  }
}
</script>

<template>
  <ResizablePanelGroup
    direction="vertical"
    class="mt-2 min-h-0 flex-1"
    :class="mini && 'overflow-visible!'"
    :keyboard-resize-by="5"
    @layout="saveLayout"
  >
    <ResizablePanel
      id="vanta-workspace-tools-panel"
      :min-size="minSize"
      :default-size="initialSize"
      class="flex min-h-0 flex-col"
      :class="mini ? 'flex-1!' : !toolsOpen ? 'flex-none!' : !threadsOpen && 'flex-initial!'"
    >
      <slot name="tools" />
    </ResizablePanel>

    <ResizableHandle
      v-show="!mini"
      :disabled="!resizable"
      :tabindex="resizable ? 0 : -1"
      :aria-label="resizeLabel"
      :aria-hidden="!resizable || undefined"
      :with-handle="resizable"
      class="shrink-0 bg-transparent before:pointer-events-none before:absolute before:inset-x-0 before:top-1/2 before:h-0.5 before:-translate-y-1/2 before:bg-foreground/45 data-[orientation=vertical]:h-2"
      :class="resizable && 'z-10 cursor-row-resize hover:before:bg-primary focus-visible:before:bg-primary data-[state=drag]:before:bg-primary [&>div]:border-foreground/45 [&>div]:bg-sidebar [&>div]:text-foreground'"
    />

    <ResizablePanel
      id="vanta-agent-threads-panel"
      :min-size="minSize"
      :default-size="100 - initialSize"
      class="flex min-h-0 flex-col"
      :class="mini ? 'flex-none! overflow-visible!' : !threadsOpen ? 'flex-none!' : !toolsOpen && 'flex-1!'"
    >
      <slot name="threads" />
    </ResizablePanel>
  </ResizablePanelGroup>
</template>
