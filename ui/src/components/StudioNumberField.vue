<script setup lang="ts">
import type { Component } from "vue";
import { Field, FieldLabel } from "@/components/ui/field";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { Input } from "@/components/ui/input";

const props = withDefaults(defineProps<{
  id: string;
  label: string;
  // Replaces the label above the field with a compact prefix.
  symbol?: string | Component;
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
    <InputGroup v-if="symbol" class="h-8" :title="label">
      <InputGroupAddon class="pl-2 text-xs"><template v-if="typeof symbol === 'string'">{{ symbol }}</template><component :is="symbol" v-else class="size-3.5" /></InputGroupAddon>
      <InputGroupInput :id="id" :aria-label="label" type="number" step="any" :min="min" :max="max" :disabled="disabled" class="h-full px-2 tabular-nums"
        :model-value="Number(value.toFixed(2))" @change="commit" @keydown.enter="$event.target.blur()" />
    </InputGroup>
    <FieldLabel v-if="!symbol" :for="id">{{ label }}</FieldLabel>
    <Input v-if="!symbol" :id="id" type="number" step="any" :min="min" :max="max" :disabled="disabled" class="h-8 px-2 tabular-nums"
      :model-value="Number(value.toFixed(2))" @change="commit" @keydown.enter="$event.target.blur()" />
    <slot />
  </Field>
</template>
