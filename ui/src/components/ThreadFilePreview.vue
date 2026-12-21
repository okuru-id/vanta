<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { ZoomIn, ZoomOut } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { IMAGE_MAX_ZOOM, IMAGE_MIN_ZOOM, useImageZoom } from "@/lib/imageZoom";
import { t } from "@/lib/i18n";

const props = defineProps<{ root: string; path: string; kind: string }>();
const loading = ref(true);
const error = ref("");
const url = ref("");
const canvas = ref<HTMLCanvasElement | null>(null);
const page = ref(1);
const pages = ref(0);
const {
  zoom,
  pan,
  panning,
  stage,
  image: imageEl,
  reset: resetZoom,
  step: stepZoom,
  onWheel,
  toggle: toggleZoom,
  startPan,
  movePan,
  endPan,
  cancelPan,
  onKeydown,
} = useImageZoom();
let disposed = false;
let pdf: import("pdfjs-dist").PDFDocumentProxy | undefined;
let loadingTask: import("pdfjs-dist").PDFDocumentLoadingTask | undefined;
let renderTask: import("pdfjs-dist").RenderTask | undefined;
let renderVersion = 0;

async function renderPage() {
  if (!pdf || !canvas.value) return;
  const version = ++renderVersion;
  renderTask?.cancel();
  try {
    const pdfPage = await pdf.getPage(page.value);
    if (disposed || version !== renderVersion || !canvas.value) return;
    const viewport = pdfPage.getViewport({ scale: 1.5 });
    const target = canvas.value;
    target.width = viewport.width;
    target.height = viewport.height;
    renderTask = pdfPage.render({ canvas: target, viewport });
    await renderTask.promise;
  } catch (e) {
    if (!disposed && (e as Error).name !== "RenderingCancelledException") error.value = t("Halaman PDF tidak dapat ditampilkan.", "Could not display the PDF page.");
  }
}
watch(page, () => void renderPage());
onMounted(async () => {
  try {
    const bytes = await invoke<ArrayBuffer>("read_thread_preview", { root: props.root, path: props.path });
    if (disposed) return;
    if (props.kind === "application/pdf") {
      const pdfjs = await import("pdfjs-dist");
      const worker = await import("pdfjs-dist/build/pdf.worker.min.mjs?url");
      pdfjs.GlobalWorkerOptions.workerSrc = worker.default;
      if (disposed) return;
      loadingTask = pdfjs.getDocument({ data: new Uint8Array(bytes) });
      const document = await loadingTask.promise;
      if (disposed) { void loadingTask.destroy(); return; }
      pdf = document;
      pages.value = document.numPages;
      loading.value = false;
      await nextTick();
      await renderPage();
    } else {
      url.value = URL.createObjectURL(new Blob([bytes], { type: props.kind }));
      loading.value = false;
    }
  } catch (e) {
    if (!disposed) error.value = String(e) === "too_large"
      ? t("Pratinjau mendukung file hingga 20 MiB.", "Preview supports files up to 20 MiB.")
      : t("File tidak dapat ditampilkan. Pastikan file dapat diakses dan formatnya valid.", "Could not display the file. Check that it is accessible and valid.");
    loading.value = false;
  }
});
onUnmounted(() => {
  disposed = true;
  renderTask?.cancel();
  if (loadingTask) void loadingTask.destroy();
  if (url.value) URL.revokeObjectURL(url.value);
});
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <p v-if="loading" role="status" class="p-4 text-xs text-muted-foreground">{{ t('Memuat pratinjau…', 'Loading preview…') }}</p>
    <p v-else-if="error" role="alert" class="p-4 text-xs text-destructive">{{ error }}</p>
    <template v-else-if="kind === 'application/pdf'">
      <div class="flex shrink-0 items-center justify-center gap-3 border-b p-2 text-xs">
        <Button variant="outline" size="xs" :disabled="page <= 1" @click="page--">{{ t('Sebelumnya', 'Previous') }}</Button>
        <span>{{ page }} / {{ pages }}</span>
        <Button variant="outline" size="xs" :disabled="page >= pages" @click="page++">{{ t('Berikutnya', 'Next') }}</Button>
      </div>
      <div class="min-h-0 flex-1 overflow-auto bg-muted/30 p-4" tabindex="0"><canvas ref="canvas" class="mx-auto h-auto max-w-full bg-white" :aria-label="t('Halaman PDF', 'PDF page') + ' ' + page" /></div>
    </template>
    <template v-else>
      <div class="flex shrink-0 items-center justify-center gap-0.5 border-b p-1.5 text-xs" role="group" :aria-label="t('Zoom gambar', 'Image zoom')">
        <AppTooltip :text="t('Perkecil', 'Zoom out')">
          <Button type="button" variant="ghost" size="icon-xs" :disabled="zoom <= IMAGE_MIN_ZOOM" :aria-label="t('Perkecil gambar', 'Zoom out')" @click="stepZoom(-1)">
            <ZoomOut />
          </Button>
        </AppTooltip>
        <AppTooltip :text="t('Kembali ke 100%', 'Reset to 100%')">
          <Button type="button" variant="ghost" size="xs" class="min-w-12 tabular-nums" :aria-label="t(`Zoom ${zoom}%, kembali ke 100%`, `Zoom ${zoom}%, reset to 100%`)" @click="resetZoom">
            {{ zoom }}%
          </Button>
        </AppTooltip>
        <AppTooltip :text="t('Perbesar', 'Zoom in')">
          <Button type="button" variant="ghost" size="icon-xs" :disabled="zoom >= IMAGE_MAX_ZOOM" :aria-label="t('Perbesar gambar', 'Zoom in')" @click="stepZoom(1)">
            <ZoomIn />
          </Button>
        </AppTooltip>
        <output class="sr-only" aria-live="polite">{{ t(`Zoom gambar ${zoom}%`, `Image zoom ${zoom}%`) }}</output>
      </div>
      <div
        ref="stage"
        class="flex min-h-0 flex-1 items-center justify-center overflow-hidden p-4 select-none"
        tabindex="0"
        @wheel.prevent="onWheel"
        @pointerdown="startPan"
        @pointermove="movePan"
        @pointerup="endPan"
        @pointercancel="cancelPan"
        @lostpointercapture="cancelPan"
        @keydown="onKeydown"
      >
        <img
          ref="imageEl"
          :src="url"
          :alt="path.split(/[\\/]/).pop()"
          draggable="false"
          class="max-h-full max-w-full object-contain select-none"
          :class="zoom > 100 ? (panning ? 'cursor-grabbing' : 'cursor-grab') : 'cursor-zoom-in'"
          :style="{ transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom / 100})` }"
          @dblclick.stop="toggleZoom"
          @error="error = t('Gambar tidak dapat ditampilkan.', 'Could not display the image.')"
        />
      </div>
    </template>
  </div>
</template>
