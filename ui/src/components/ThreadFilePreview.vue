<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

const props = defineProps<{ root: string; path: string; kind: string }>();
const loading = ref(true);
const error = ref("");
const url = ref("");
const canvas = ref<HTMLCanvasElement | null>(null);
const page = ref(1);
const pages = ref(0);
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
    <div v-else class="flex min-h-0 flex-1 items-center justify-center overflow-auto p-4" tabindex="0">
      <img :src="url" :alt="path.split(/[\\/]/).pop()" class="max-h-full max-w-full object-contain" @error="error = t('Gambar tidak dapat ditampilkan.', 'Could not display the image.')" />
    </div>
  </div>
</template>
