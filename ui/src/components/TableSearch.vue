<script setup lang="ts">
import { Search } from "@lucide/vue";
import { Input } from "@/components/ui/input";

defineProps<{ label: string }>();
const query = defineModel<string>({ required: true });
</script>

<template>
  <div class="relative w-60 max-w-full">
    <Search aria-hidden="true" class="pointer-events-none absolute start-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
    <Input v-model="query" type="search" autocomplete="off" class="ps-9!" :aria-label="label" :placeholder="label + '…'" />
  </div>
</template>
