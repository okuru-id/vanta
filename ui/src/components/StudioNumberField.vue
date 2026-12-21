<script setup lang="ts">
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";

const props = withDefaults(defineProps<{
  id: string;
  label: string;
  value: number;
  min?: number;
  max?: number;
  disabled?: boolean;
}>(), { min: 0, max: 100000 });
const emit = defineEmits<{ change: [value: number] }>();

function commit(event: Event) {
  const input = event.target as HTMLInputElement;
  const value = Number.isFinite(input.valueAsNumber)
    ? Math.min(props.max, Math.max(props.min, input.valueAsNumber)) : props.value;
  input.value = String(Number(value.toFixed(2)));
  if (value !== props.value) emit("change", value);
}
</script>

<template>
  <Field class="min-w-0 gap-1" :data-disabled="disabled || undefined">
    <FieldLabel :for="id">{{ label }}</FieldLabel>
    <Input :id="id" type="number" step="any" :min="min" :max="max" :disabled="disabled" class="h-8 px-2 tabular-nums"
      :model-value="Number(value.toFixed(2))" @change="commit" @keydown.enter="$event.target.blur()" />
    <slot />
  </Field>
</template>
