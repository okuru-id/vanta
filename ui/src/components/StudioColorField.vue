<script setup lang="ts">
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { normalizeHexColor } from "@/lib/theme";
const props = defineProps<{ id: string; label: string; value: string }>();
const emit = defineEmits<{ change: [value: string] }>();

function commit(event: Event) {
  const input = event.target as HTMLInputElement;
  const color = normalizeHexColor(input.value) ?? props.value;
  input.value = color;
  if (color !== props.value) emit("change", color);
}
</script>

<template>
  <Field orientation="horizontal" class="min-w-0 gap-1.5">
    <FieldLabel class="sr-only" :for="id">{{ label }}</FieldLabel>
    <Input :id="id" type="color" class="size-8 shrink-0 cursor-pointer p-0.5" :title="label" :model-value="value" @change="commit" />
    <Input :id="id + '-hex'" class="h-8 flex-1 px-2" :aria-label="label + ' HEX'" maxlength="7" spellcheck="false"
      :model-value="value" @change="commit" @keydown.enter="$event.target.blur()" />
  </Field>
</template>
