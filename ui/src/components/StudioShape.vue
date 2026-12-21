<script setup lang="ts">
import { computed } from "vue";
import type { Layer } from "@/lib/studio";
import { backgroundStyle, shapeStroke } from "@/lib/studioStyle";

const props = defineProps<{ item: Layer; source?: string }>();
const stroke = computed(() => shapeStroke(props.item));
</script>

<template>
  <span class="absolute inset-0" :style="backgroundStyle(item, source)">
    <svg v-if="stroke" class="block" width="100%" height="100%" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
      <polygon v-bind="stroke" />
    </svg>
  </span>
</template>
