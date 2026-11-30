<script setup lang="ts">
import { FieldDescription, FieldLabel } from "@/components/ui/field";

defineProps<{ id: string; label: string; description?: string }>();
</script>

<!-- Dua kolom: label di kiri, isian di kanan. -->
<template>
  <div class="grid grid-cols-[minmax(0,2fr)_minmax(0,3fr)] items-center gap-6">
    <div class="grid gap-1">
      <FieldLabel :for="id">{{ label }}</FieldLabel>
      <FieldDescription v-if="description" class="text-xs">{{ description }}</FieldDescription>
    </div>
    <div class="grid grid-cols-1"><slot /></div>
  </div>
</template>
