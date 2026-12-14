<script setup lang="ts">
import { computed, ref } from "vue";
import { useIntersectionObserver } from "@vueuse/core";
import type { AcpToolCall } from "@/types";
import { useToolDetails } from "@/lib/chatDetails";
import { t } from "@/lib/i18n";

const props = defineProps<{ tool: AcpToolCall }>();
const root = ref<HTMLElement>();
const visible = ref(false);
const height = ref(32);
useIntersectionObserver(root, ([entry]) => {
  if (!entry) return;
  if (!entry.isIntersecting && visible.value) height.value = entry.boundingClientRect.height;
  visible.value = entry.isIntersecting;
}, { rootMargin: "300px" });
const { details, failed } = useToolDetails(() => visible.value && !props.tool.pendingCard ? [props.tool] : []);
const current = computed(() => details.value[0]);
</script>

<template>
  <div ref="root" :style="!current ? { minHeight: height + 'px' } : undefined">
    <p v-if="failed" role="alert">{{ t("Gagal memuat gambar.", "Could not load image.") }}</p>
    <slot v-if="current" :tool="current" />
  </div>
</template>
