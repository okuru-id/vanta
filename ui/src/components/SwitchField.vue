<script setup lang="ts">
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";

const model = defineModel<boolean>({ required: true });
defineProps<{ id: string; label: string; description?: string; disabled?: boolean }>();
</script>

<template>
  <Field orientation="horizontal" class="justify-between" :data-disabled="disabled || undefined">
    <FieldContent>
      <FieldLabel :for="id">{{ label }}</FieldLabel>
      <FieldDescription v-if="description" class="text-xs">{{ description }}</FieldDescription>
    </FieldContent>
    <Switch :id="id" v-model="model" :disabled="disabled" />
  </Field>
</template>
