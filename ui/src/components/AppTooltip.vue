<script setup lang="ts">
import { Slot } from "reka-ui";
import { h, mergeProps, type FunctionalComponent } from "vue";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";

defineOptions({ inheritAttrs: false });
defineProps<{ text?: string | null; side?: "top" | "right" | "bottom" | "left" }>();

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
  }), slots);
};
TooltipTarget.props = ["active", "triggerAttrs"];
TooltipTarget.inheritAttrs = false;
</script>

<template>
  <Tooltip :disabled="!text" ignore-non-keyboard-focus>
    <TooltipTrigger as-child>
      <TooltipTarget :active="!!text" :trigger-attrs="$attrs"><slot /></TooltipTarget>
    </TooltipTrigger>
    <TooltipContent v-if="text" :side="side ?? 'top'" class="max-w-xs wrap-anywhere whitespace-pre-line">{{ text }}</TooltipContent>
  </Tooltip>
</template>
