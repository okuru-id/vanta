import { reactive, ref } from "vue";

export const IMAGE_MIN_ZOOM = 25;
export const IMAGE_MAX_ZOOM = 400;
export const IMAGE_ZOOM_STEP = 25;

export function clampImageZoom(value: number): number {
  return Math.max(IMAGE_MIN_ZOOM, Math.min(IMAGE_MAX_ZOOM, Math.round(value)));
}

export function stepZoomLevel(current: number, dir: 1 | -1): number {
  const raw = dir > 0
    ? (Math.floor(current / IMAGE_ZOOM_STEP) + 1) * IMAGE_ZOOM_STEP
    : (Math.ceil(current / IMAGE_ZOOM_STEP) - 1) * IMAGE_ZOOM_STEP;
  return clampImageZoom(raw);
}

export function wheelZoomLevel(current: number, deltaY: number, ctrlKey = false): number {
  if (!deltaY) return current;
  if (Math.abs(deltaY) < 40) {
    const factor = Math.exp(-deltaY * (ctrlKey ? 0.01 : 0.004));
    let next = Math.round(current * factor);
    if (next === current) next += deltaY < 0 ? 1 : -1;
    return clampImageZoom(next);
  }
  return stepZoomLevel(current, deltaY < 0 ? 1 : -1);
}

export function zoomPanFor(
  prevZoom: number,
  nextZoom: number,
  pan: { x: number; y: number },
  anchor?: { x: number; y: number },
  rect?: { left: number; top: number; width: number; height: number },
): { x: number; y: number } {
  if (nextZoom <= 100) return { x: 0, y: 0 };
  const ratio = nextZoom / prevZoom;
  if (anchor && rect) {
    const cx0 = rect.left + rect.width / 2 - pan.x;
    const cy0 = rect.top + rect.height / 2 - pan.y;
    const dx = anchor.x - cx0;
    const dy = anchor.y - cy0;
    return {
      x: dx - (dx - pan.x) * ratio,
      y: dy - (dy - pan.y) * ratio,
    };
  }
  return { x: pan.x * ratio, y: pan.y * ratio };
}

export function useImageZoom() {
  const zoom = ref(100);
  const pan = reactive({ x: 0, y: 0 });
  const panning = ref(false);
  const stage = ref<HTMLElement | null>(null);
  const image = ref<HTMLImageElement | null>(null);
  let drag: { pointerId: number; startX: number; startY: number; originX: number; originY: number; moved: boolean } | null = null;

  function reset() {
    zoom.value = 100;
    pan.x = 0;
    pan.y = 0;
    panning.value = false;
    drag = null;
  }

  function apply(target: number, anchor?: { x: number; y: number }) {
    const next = clampImageZoom(target);
    const prev = zoom.value;
    if (next === prev) return;
    const nextPan = zoomPanFor(prev, next, pan, anchor, image.value?.getBoundingClientRect());
    pan.x = nextPan.x;
    pan.y = nextPan.y;
    zoom.value = next;
  }

  function step(dir: 1 | -1) {
    apply(stepZoomLevel(zoom.value, dir));
  }

  function onWheel(event: WheelEvent) {
    if (!event.deltaY) return;
    apply(wheelZoomLevel(zoom.value, event.deltaY, event.ctrlKey), { x: event.clientX, y: event.clientY });
  }

  function toggle(event: MouseEvent) {
    if (zoom.value !== 100) reset();
    else apply(200, { x: event.clientX, y: event.clientY });
  }

  function startPan(event: PointerEvent) {
    if (!event.isPrimary || event.button !== 0 || zoom.value <= 100) return;
    drag = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: pan.x,
      originY: pan.y,
      moved: false,
    };
  }

  function movePan(event: PointerEvent) {
    if (!drag || drag.pointerId !== event.pointerId) return;
    const dx = event.clientX - drag.startX;
    const dy = event.clientY - drag.startY;
    if (!drag.moved) {
      if (Math.hypot(dx, dy) <= 3) return;
      drag.moved = true;
      panning.value = true;
      stage.value?.setPointerCapture(event.pointerId);
    }
    pan.x = drag.originX + dx;
    pan.y = drag.originY + dy;
  }

  function endPan(event: PointerEvent) {
    if (!drag || drag.pointerId !== event.pointerId) return;
    panning.value = false;
    drag = null;
  }

  function cancelPan(event: PointerEvent) {
    if (!drag || drag.pointerId !== event.pointerId) return;
    panning.value = false;
    drag = null;
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.altKey) return;
    if (event.key === "+" || event.key === "=") {
      event.preventDefault();
      step(1);
    } else if (event.key === "-" || event.key === "_") {
      event.preventDefault();
      step(-1);
    } else if (event.key === "0") {
      event.preventDefault();
      reset();
    }
  }

  return {
    zoom,
    pan,
    panning,
    stage,
    image,
    reset,
    step,
    onWheel,
    toggle,
    startPan,
    movePan,
    endPan,
    cancelPan,
    onKeydown,
  };
}
