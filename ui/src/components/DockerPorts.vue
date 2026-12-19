<script setup lang="ts">
import { computed } from "vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { dockerPorts } from "@/lib/dockerPorts";

const props = defineProps<{ value: string }>();
const ports = computed(() => dockerPorts(props.value));
const details = computed(() => props.value.replace(/,\s*/g, "\n").replace(/->/g, " → "));
</script>

<template>
  <AppTooltip v-if="ports.length" :text="details" content-class="font-mono text-xs">
    <span tabindex="0" class="flex min-w-0 items-center gap-1.5 text-xs">
      <span class="grid min-w-0 gap-1">
        <span v-for="(port, i) in ports.slice(0, 2)" :key="i" class="flex min-w-0 items-center gap-1.5">
          <span class="truncate font-mono" :class="!port.published && 'text-muted-foreground'">{{ port.mapping }}</span>
          <span class="shrink-0 text-[10px] font-medium text-muted-foreground">{{ port.protocol }}</span>
        </span>
      </span>
      <span v-if="ports.length > 2" class="shrink-0 rounded bg-muted px-1 text-[11px] font-medium">+{{ ports.length - 2 }}</span>
    </span>
  </AppTooltip>
  <span v-else class="text-muted-foreground">—</span>
</template>
