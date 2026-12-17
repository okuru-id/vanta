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
  return h(Slot, mergeProps(tooltipAttrs, triggerAttrs, {
    "data-app-tooltip": active ? "" : undefined,
    onPointermove: pointerMove && ((event: PointerEvent) => {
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
    <TooltipContent v-if="used && text" :side="side ?? 'top'" :class="['max-w-xs wrap-anywhere whitespace-pre-line', contentClass]"
      @pointerenter="contentHovered = true" @pointerleave="contentHovered = false; checkAfterLeave($event)">
      <slot name="content">{{ text }}</slot>
    </TooltipContent>
  </Tooltip>
</template>
