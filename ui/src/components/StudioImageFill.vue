<script setup lang="ts">
import { computed, ref } from "vue";
import { ImagePlus, RefreshCw, RotateCcw, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { t } from "@/lib/i18n";
import type { Layer, StudioImage } from "@/lib/studio";
import { useImageSource } from "@/lib/studioAssets";
import { shapeClip, defaultCrop, imagePosition, imageSize } from "@/lib/studioStyle";
import StudioNumberField from "./StudioNumberField.vue";

const props = defineProps<{ item: Layer }>();
const emit = defineEmits<{ browse: []; icon: []; change: [image?: StudioImage] }>();
const image = computed(() => props.item.image);
const source = useImageSource();
const url = computed(() => source(image.value));
const modes = ["fit", "cover", "crop"] as const;
const crop = computed(() => image.value?.crop ?? defaultCrop);
const draft = ref<typeof defaultCrop>();
const preview = computed(() => {
  const { width, height } = props.item;
  const img = image.value!;
  return {
    aspectRatio: width + " / " + height, width: Math.min(100, width / height * 72) + "%",
    background: `url("${url.value}") ${imagePosition(props.item, { ...img, crop: draft.value ?? crop.value })} no-repeat`,
    clipPath: shapeClip(props.item.kind, props.item),
    borderRadius: props.item.kind === "ellipse" ? "50%" : undefined,
  };
});
function setMode(mode: unknown) {
  if (image.value && (mode === "fit" || mode === "cover" || mode === "crop")) emit("change", { ...image.value, mode });
}
function setCrop(change: Partial<typeof defaultCrop>) {
  if (image.value) emit("change", { ...image.value, crop: { ...crop.value, ...change } });
}

let start: { id: number; x: number; y: number; dx: number; dy: number } | undefined;
function begin(e: PointerEvent) {
  if (e.button || !e.isPrimary || !image.value) return;
  const button = e.currentTarget as HTMLElement;
  const rect = button.getBoundingClientRect();
  const size = imageSize(rect, image.value);
  start = { id: e.pointerId, x: e.clientX, y: e.clientY, dx: size.width - rect.width, dy: size.height - rect.height };
  button.setPointerCapture(e.pointerId);
}
function move(e: PointerEvent) {
  if (!start || e.pointerId !== start.id) return;
  const shift = (value: number, delta: number, span: number) => span < 1 ? value :
    Math.round(Math.max(0, Math.min(100, value - 100 * delta / span)) * 100) / 100;
  draft.value = { zoom: crop.value.zoom, x: shift(crop.value.x, e.clientX - start.x, start.dx),
    y: shift(crop.value.y, e.clientY - start.y, start.dy) };
}
function finish(e: PointerEvent) {
  if (start?.id !== e.pointerId) return;
  if (draft.value && e.type === "pointerup") setCrop(draft.value);
  draft.value = start = undefined;
}
</script>

<template>
  <Separator />
  <Button v-if="!image" size="sm" variant="outline" @click="emit('browse')">
    <ImagePlus data-icon="inline-start" />{{ t("Isi dengan gambar", "Add image fill") }}
  </Button>
  <template v-else>
    <div class="flex min-w-0 items-center gap-1">
      <div class="mr-auto min-w-0">
        <h4 class="truncate text-xs font-semibold" :title="image.name">{{ image.name }}</h4>
        <span class="text-[11px] text-muted-foreground tabular-nums">
          {{ image.format === "lucide" ? "Lucide" : image.format.toUpperCase() }} · {{ image.width }} × {{ image.height }}
        </span>
      </div>
      <Button v-if="image.format === 'lucide'" size="icon-xs" variant="ghost" :title="t('Ganti ikon', 'Replace icon')" :aria-label="t('Ganti ikon', 'Replace icon')"
        @click="emit('icon')"><RefreshCw /></Button>
      <Button v-else size="icon-xs" variant="ghost" :title="t('Ganti gambar', 'Replace image')" :aria-label="t('Ganti gambar', 'Replace image')"
        @click="emit('browse')"><RefreshCw /></Button>
      <Button size="icon-xs" variant="ghost" :title="t('Lepas gambar', 'Remove fill image')" :aria-label="t('Lepas gambar', 'Remove fill image')"
        @click="emit('change')"><X /></Button>
    </div>
    <template v-if="image.format !== 'lucide'">
      <ToggleGroup type="single" variant="outline" size="sm" class="w-full" :aria-label="t('Mode gambar', 'Image mode')"
        :model-value="image.mode" @update:model-value="setMode">
        <ToggleGroupItem v-for="mode in modes" :key="mode" :value="mode" class="flex-1 px-1 text-xs capitalize">{{ mode }}</ToggleGroupItem>
      </ToggleGroup>
      <template v-if="image.mode === 'crop'">
        <div v-if="url" class="flex justify-center overflow-hidden rounded-md border bg-muted py-1.5">
          <Button variant="ghost" class="h-auto min-h-1 cursor-grab touch-none rounded-none p-0 ring-1 ring-border active:cursor-grabbing"
            :aria-label="t('Geser gambar untuk memotong', 'Drag to crop image')" :style="preview"
            @pointerdown.prevent="begin" @pointermove="move" @pointerup="finish" @pointercancel="finish" @lostpointercapture="finish" />
        </div>
        <div class="flex items-end gap-2">
          <StudioNumberField id="studio-image-zoom" label="Zoom %" :min="100" :max="800" :value="crop.zoom" @change="setCrop({ zoom: $event })" />
          <Button size="icon-sm" variant="outline" :aria-label="t('Atur ulang potongan', 'Reset crop')" :title="t('Atur ulang potongan', 'Reset crop')"
            @click="setCrop(defaultCrop)"><RotateCcw /></Button>
        </div>
        <div class="grid grid-cols-2 gap-2">
          <StudioNumberField v-for="axis in (['x', 'y'] as const)" :id="'studio-image-' + axis" :key="axis"
            :label="axis.toUpperCase() + ' %'" :max="100" :value="(draft ?? crop)[axis]" @change="setCrop({ [axis]: $event })" />
        </div>
        <p class="text-xs text-muted-foreground">{{ t("Seret pratinjau untuk menggeser gambar.", "Drag the preview to reposition the image.") }}</p>
      </template>
    </template>
  </template>
</template>
