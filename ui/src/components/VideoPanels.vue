<script setup lang="ts">
// Susunan panel editor video. Di jendela sempit (< 42rem) panel ditumpuk dan halaman digulir biasa.
import { useTemplateRef } from "vue";
import type { SplitterPanel } from "reka-ui";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { matchesShortcut } from "@/lib/shortcuts";

type Side = "left" | "right" | "bottom";
type Panel = InstanceType<typeof SplitterPanel>;
const defaults = { left: 320, right: 304, bottom: 250 };
const sizes = useDb("vanta-video-panels", { ...defaults });
// Salinan awal: default-size yang berubah membuat Splitter menyusun ulang semua panel.
const initial = { ...defaults, ...sizes.value };
const current = { ...initial };
const panels = { left: useTemplateRef<Panel>("left"), right: useTemplateRef<Panel>("right"), bottom: useTemplateRef<Panel>("bottom") };

// Hanya geseran pengguna yang disimpan; jendela kecil boleh menyempitkan panel sementara.
const remember = (side: Side) => { sizes.value[side] = Math.round(current[side]); };
function reset(side: Side) {
  panels[side].value?.resize(defaults[side]);
  sizes.value[side] = defaults[side];
}
const handle = (side: Side, label: string) => ({
  id: `video-${side}-handle`,
  withHandle: true,
  class: "z-30 shrink-0 data-[state=drag]:bg-primary data-[state=hover]:bg-primary @max-2xl:hidden",
  "aria-label": label,
  title: t("Geser untuk ubah ukuran · Klik 2x untuk reset", "Drag to resize · Double-click to reset"),
  onDragging: (active: boolean) => { if (!active) remember(side); },
  onDblclick: () => reset(side),
  onKeydown: (event: KeyboardEvent) => {
    event.stopPropagation();
    if (matchesShortcut("panelReset", event)) { event.preventDefault(); reset(side); }
  },
  onKeyup: (event: KeyboardEvent) => { if (/^(Arrow|Home|End)/.test(event.key)) remember(side); },
});
const stack = "@max-2xl:h-auto! @max-2xl:flex-col! @max-2xl:overflow-visible!";
const panel = "min-h-0 min-w-0 @max-2xl:flex-none!";
</script>

<template>
  <ResizablePanelGroup direction="vertical" :keyboard-resize-by="2" class="min-h-0 flex-1" :class="stack" @layout="current.bottom = $event[1]">
    <ResizablePanel id="video-top" :order="1" :min-size="30" :class="panel">
      <ResizablePanelGroup direction="horizontal" :keyboard-resize-by="2" :class="stack" @layout="current.left = $event[0]; current.right = $event[2]">
        <ResizablePanel id="video-left" ref="left" :order="1" size-unit="px" :min-size="224" :default-size="initial.left" :class="panel" class="@max-2xl:order-3"><slot name="left" /></ResizablePanel>
        <ResizableHandle v-bind="handle('left', t('Ubah lebar panel alat', 'Resize the tools panel'))" />
        <ResizablePanel id="video-center" :order="2" :min-size="35" :class="panel"><slot /></ResizablePanel>
        <ResizableHandle v-bind="handle('right', t('Ubah lebar panel adegan', 'Resize the scene panel'))" />
        <ResizablePanel id="video-right" ref="right" :order="3" size-unit="px" :min-size="192" :default-size="initial.right" :class="panel" class="@max-2xl:order-4"><slot name="right" /></ResizablePanel>
      </ResizablePanelGroup>
    </ResizablePanel>
    <ResizableHandle v-bind="handle('bottom', t('Ubah tinggi timeline', 'Resize the timeline'))" />
    <ResizablePanel id="video-bottom" ref="bottom" :order="2" size-unit="px" :min-size="140" :default-size="initial.bottom" :class="panel"><slot name="bottom" /></ResizablePanel>
  </ResizablePanelGroup>
</template>
