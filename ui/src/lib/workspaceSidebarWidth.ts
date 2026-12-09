import { computed, onMounted, onUnmounted, ref } from "vue";
import { useDb } from "@/lib/db";
import { matchesShortcut } from "@/lib/shortcuts";

const MIN_WIDTH = 206;
const MAX_WIDTH = 440;
const MIN_CONTENT_WIDTH = 360;
const KEY_STEP = 12;

export function useWorkspaceSidebarWidth() {
  const saved = useDb<number | null>("vanta-workspace-sidebar-width", null);
  const viewport = ref(window.innerWidth);
  const maxWidth = computed(() => Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, viewport.value - MIN_CONTENT_WIDTH)));
  const clampWidth = (width: number) => Math.max(MIN_WIDTH, Math.min(maxWidth.value, Math.round(width)));
  const draft = ref<number | null>(null);
  const dragging = computed(() => draft.value !== null);
  const width = computed(() => {
    const preferred = saved.value;
    return clampWidth(draft.value ?? (typeof preferred === "number" && Number.isFinite(preferred)
      ? preferred : Math.min(228, viewport.value * 0.22)));
  });
  let pointer: { id: number; x: number; width: number } | null = null;

  function updateViewport() { viewport.value = window.innerWidth; }
  onMounted(() => {
    updateViewport();
    window.addEventListener("resize", updateViewport);
  });
  onUnmounted(() => window.removeEventListener("resize", updateViewport));

  function start(event: PointerEvent) {
    if (event.button !== 0 || pointer || !(event.currentTarget instanceof HTMLElement)) return;
    const handle = event.currentTarget;
    const left = handle.parentElement?.getBoundingClientRect().left ?? 0;
    const actual = handle.getBoundingClientRect().left - left;
    pointer = { id: event.pointerId, x: event.clientX, width: actual };
    draft.value = clampWidth(actual);
    handle.setPointerCapture(event.pointerId);
    event.preventDefault();
  }

  function move(event: PointerEvent) {
    if (pointer?.id === event.pointerId) draft.value = clampWidth(pointer.width + event.clientX - pointer.x);
  }

  function finish(event: PointerEvent) {
    if (pointer?.id !== event.pointerId) return;
    if (event.type === "pointerup" && event.clientX !== pointer.x) {
      move(event);
      saved.value = draft.value;
    }
    pointer = null;
    draft.value = null;
  }

  function keydown(event: KeyboardEvent) {
    if (dragging.value) return;
    const next = matchesShortcut("sidebarNarrower", event) ? width.value - KEY_STEP
      : matchesShortcut("sidebarWider", event) ? width.value + KEY_STEP
      : matchesShortcut("sidebarNarrowerFast", event) ? width.value - KEY_STEP * 3
      : matchesShortcut("sidebarWiderFast", event) ? width.value + KEY_STEP * 3
      : matchesShortcut("sidebarMinimum", event) ? MIN_WIDTH
      : matchesShortcut("sidebarMaximum", event) ? maxWidth.value : null;
    if (next === null) return;
    event.preventDefault();
    saved.value = clampWidth(next);
  }

  return { minWidth: MIN_WIDTH, maxWidth, width, dragging, start, move, finish, keydown };
}
