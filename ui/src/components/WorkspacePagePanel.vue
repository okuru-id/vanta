<script setup lang="ts">
import { Card } from "@/components/ui/card";

defineProps<{ title: string; description?: string; compact?: boolean }>();
</script>

<template>
  <Card class="workspace-banner shadow-none" :class="compact && 'workspace-banner-compact'">
    <div class="banner-copy min-w-0">
      <h1 class="text-lg font-bold leading-tight">{{ title }}</h1>
      <p v-if="description">{{ description }}</p>
    </div>
    <dl v-if="$slots.default" class="banner-stats">
      <slot />
    </dl>
  </Card>
</template>
