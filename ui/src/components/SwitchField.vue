<script setup lang="ts">
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";

const model = defineModel<boolean>({ required: true });
defineProps<{ id: string; label: string; description?: string }>();
</script>

<template>
  <Field orientation="horizontal" class="justify-between">
    <FieldContent>
      <FieldLabel :for="id">{{ label }}</FieldLabel>
      <FieldDescription v-if="description" class="text-xs">{{ description }}</FieldDescription>
    </FieldContent>
    <Switch :id="id" v-model="model" />
  </Field>
</template>
