<script setup lang="ts">
import { Slot } from "reka-ui";
import { h, mergeProps, onDeactivated, onUnmounted, ref, watch, type FunctionalComponent, type HTMLAttributes } from "vue";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

defineOptions({ inheritAttrs: false });
const props = defineProps<{
  text?: string | null;
  side?: "top" | "right" | "bottom" | "left";
  contentClass?: HTMLAttributes["class"];
}>();
const open = ref(false);
// Keep the portal after first use so Reka can finish its close animation.
const used = ref(false);
let trigger: HTMLElement | null = null;
let contentHovered = false;
let closeTimer: ReturnType<typeof setTimeout> | undefined;
type CollisionPadding = number | { top?: number; right?: number; bottom?: number; left?: number };
const collisionPadding = ref<CollisionPadding>(0);
const fallbackAxis = ref<"none" | "start" | "end">("none");

/** Hindari area native child WebView (Tauri) yang dirender OS di atas DOM utama. */
function updateNativeAvoidance() {
  const nativeEl = document.querySelector<HTMLElement>("[data-native-browser-viewport]");
  if (!nativeEl || !trigger) {
    collisionPadding.value = 0;
    fallbackAxis.value = "none";
    return;
  }
  const b = nativeEl.getBoundingClientRect();
  if (b.width < 8 || b.height < 8) {
    collisionPadding.value = 0;
    fallbackAxis.value = "none";
    return;
  }
  const t = trigger.getBoundingClientRect();
  const M = 6;
  const W = window.innerWidth;
  const H = window.innerHeight;
  const pad = { top: 4, right: 4, bottom: 4, left: 4 };
  let avoid = false;
  if (t.bottom <= b.top + 4 && t.right > b.left - 200 && t.left < b.right + 200) {
    pad.bottom = Math.max(pad.bottom, Math.ceil(H - b.top) + M);
    avoid = true;
  } else if (t.bottom > b.top - 4 && t.top < b.bottom + 4 && t.left < b.left + 8 && t.right <= b.left + 16) {
    pad.right = Math.max(pad.right, Math.ceil(W - b.left) + M);
    avoid = true;
  } else if (t.bottom > b.top - 4 && t.top < b.bottom + 4 && t.left >= b.right - 16) {
    pad.left = Math.max(pad.left, Math.ceil(b.right) + M);
    avoid = true;
  } else if (t.top >= b.bottom - 4 && t.right > b.left - 200 && t.left < b.right + 200) {
    pad.top = Math.max(pad.top, Math.ceil(b.bottom) + M);
    avoid = true;
  }
  collisionPadding.value = avoid ? pad : 0;
  fallbackAxis.value = avoid ? "start" : "none";
}

function captureTrigger(event: Event) {
  if (event.currentTarget instanceof HTMLElement && event.currentTarget.hasAttribute("data-app-tooltip")) {
    trigger = event.currentTarget;
    updateNativeAvoidance();
  }
}

function close() {
  clearTimeout(closeTimer);
  open.value = false;
}
function checkAfterLeave(event: PointerEvent) {
  if (event.currentTarget instanceof HTMLElement && event.currentTarget.hasAttribute("data-app-tooltip")) trigger = event.currentTarget;
  clearTimeout(closeTimer);
  closeTimer = setTimeout(() => {
    const keyboardFocused = trigger === document.activeElement && trigger?.matches(":focus-visible");
    if (!trigger?.matches(":hover") && !contentHovered && !keyboardFocused) close();
  }, 400);
}
function documentExit(event: PointerEvent) {
  if (!event.relatedTarget) close();
}
watch(open, (value) => {
  if (value) {
    updateNativeAvoidance();
    used.value = true;
    window.addEventListener("blur", close);
    document.addEventListener("pointerout", documentExit);
  } else {
    contentHovered = false;
    window.removeEventListener("blur", close);
    document.removeEventListener("pointerout", documentExit);
  }
});
watch(() => props.text, (text) => { if (!text) close(); });
onDeactivated(close);
onUnmounted(() => {
  close();
  window.removeEventListener("blur", close);
  document.removeEventListener("pointerout", documentExit);
});

const TooltipTarget: FunctionalComponent<{ active: boolean; triggerAttrs: Record<string, unknown> }> = (
  { active, triggerAttrs }, { attrs, slots },
) => {
  // Keep the underlying control's own data-state and data-slot (e.g. open comboboxes).
  const { "data-state": _state, "data-slot": _slot, onPointermove, ...tooltipAttrs } = attrs;
  const pointerMove = onPointermove as ((event: PointerEvent) => void) | undefined;
  return h(Slot, mergeProps({
    "data-app-tooltip": active ? "" : undefined,
    onPointerenter: captureTrigger,
    onFocus: captureTrigger,
  }, tooltipAttrs, triggerAttrs, {
    onPointermove: pointerMove && ((event: PointerEvent) => {
      captureTrigger(event);
      // A child control's tooltip takes precedence over a tooltip on its row.
      if (event.target instanceof Element && event.target.closest("[data-app-tooltip]") === event.currentTarget) {
        pointerMove(event);
      }
    }),
    onPointerleave: checkAfterLeave,
  }), slots);
};
TooltipTarget.props = ["active", "triggerAttrs"];
TooltipTarget.inheritAttrs = false;
</script>

<template>
  <Tooltip v-model:open="open" :disabled="!text" ignore-non-keyboard-focus>
    <TooltipTrigger as-child>
      <TooltipTarget :active="!!text" :trigger-attrs="$attrs"><slot /></TooltipTarget>
    </TooltipTrigger>
    <TooltipContent
      v-if="used && text"
      :side="side ?? 'top'"
      :collision-padding="collisionPadding"
      :fallback-axis-side-direction="fallbackAxis"
      :class="['max-w-xs wrap-anywhere whitespace-pre-line', contentClass]"
      @pointerenter="contentHovered = true"
      @pointerleave="contentHovered = false; checkAfterLeave($event)"
    >
      <slot name="content">{{ text }}</slot>
    </TooltipContent>
  </Tooltip>
</template>
