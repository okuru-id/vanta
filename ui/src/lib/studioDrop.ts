import { onDeactivated, onMounted, onUnmounted, ref, type Ref } from "vue";
import { useEventListener } from "@vueuse/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { Point } from "./studio";

export function transferFiles(data: DataTransfer | null) {
  const files = [...(data?.files ?? [])];
  // WebKitGTK sometimes only exposes clipboard images through items.
  if (files.length) return files;
  return [...(data?.items ?? [])].flatMap(item => item.kind === "file" && item.getAsFile() || []);
}

export function useStudioDrop(canvas: Ref<HTMLElement | undefined>, drop: (files: File[] | string[], point: Point) => void) {
  const over = ref(false);
  const leave = () => { over.value = false; };
  onDeactivated(leave);
  useEventListener(canvas, "dragover", event => {
    if (!event.dataTransfer?.types.includes("Files")) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    over.value = true;
  });
  useEventListener(canvas, "dragleave", event => {
    if (!canvas.value?.contains(event.relatedTarget as Node | null)) leave();
  });
  useEventListener(canvas, "drop", event => {
    event.preventDefault();
    leave();
    const files = transferFiles(event.dataTransfer);
    if (files.length) drop(files, { x: event.clientX, y: event.clientY });
  });

  // Native Tauri drops arrive on the whole WebView, in physical pixels.
  let listener: Promise<() => void> | undefined;
  onMounted(() => {
    if (!("__TAURI__" in window)) return;
    listener = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === "leave") return leave();
      const { x, y } = payload.position.toLogical(window.devicePixelRatio);
      const target = document.elementFromPoint(x, y);
      over.value = !!target && !!canvas.value?.contains(target);
      if (payload.type === "drop") {
        if (over.value && payload.paths.length) drop(payload.paths, { x, y });
        leave();
      }
    });
  });
  onUnmounted(() => { void listener?.then(stop => stop()); });
  return over;
}
