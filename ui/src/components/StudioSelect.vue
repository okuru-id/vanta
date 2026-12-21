<script setup lang="ts" generic="T extends string">
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

const props = defineProps<{
  id: string;
  label: string;
  value: T;
  options: ReadonlyArray<readonly [T, string]>;
}>();
const emit = defineEmits<{ change: [value: T] }>();

function choose(value: unknown) {
  const option = props.options.find(([key]) => key === value);
  if (option && option[0] !== props.value) emit("change", option[0]);
}
</script>

<template>
  <Select :model-value="value" @update:model-value="choose">
    <SelectTrigger :id="id" :aria-label="label" size="sm" class="w-full min-w-0 gap-1 px-2">
      <SelectValue class="min-w-0 truncate" />
    </SelectTrigger>
    <SelectContent>
      <SelectGroup>
        <SelectItem v-for="[key, text] in options" :key="key" :value="key">{{ text }}</SelectItem>
      </SelectGroup>
    </SelectContent>
  </Select>
</template>
