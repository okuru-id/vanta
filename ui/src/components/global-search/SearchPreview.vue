<script setup lang="ts">
import { Button } from "@/components/ui/button";
import type { SearchResult } from "@/lib/global-search/types";
import { safeLabel } from "@/lib/global-search/ranking";
import { t } from "@/lib/i18n";
defineProps<{ item: SearchResult; duration?: string; label: string }>();
defineEmits<{ run: [] }>();
</script>
<template>
  <aside class="min-h-0 overflow-y-auto border-l bg-muted/20 p-4 text-xs lg:w-[300px] lg:shrink-0">
    <h3 class="mb-4 text-sm font-semibold wrap-anywhere">{{ item.title }}</h3>
    <dl class="grid gap-3">
      <template v-for="(value, name) in item.preview" :key="name">
        <div v-if="value && safeLabel(value)" class="grid gap-0.5">
          <dt class="text-muted-foreground">{{ name }}</dt><dd class="wrap-anywhere">{{ value }}</dd>
        </div>
      </template>
      <div v-if="duration"><dt class="text-muted-foreground">{{ t("Durasi", "Duration") }}</dt><dd class="tabular-nums">{{ duration }}</dd></div>
    </dl>
    <Button class="mt-5" size="sm" variant="outline" :disabled="item.disabled" @click="$emit('run')">{{ label }}</Button>
  </aside>
</template>
