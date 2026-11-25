<script setup lang="ts">
import {
  NumberField,
  NumberFieldContent,
  NumberFieldDecrement,
  NumberFieldIncrement,
  NumberFieldInput,
} from "@/components/ui/number-field";

const model = defineModel<number>({ required: true });
defineProps<{ id?: string }>();
</script>

<template>
  <NumberField
    :id="id"
    v-model="model"
    :min="1"
    :max="65535"
    locale="en-US"
    :format-options="{ useGrouping: false, maximumFractionDigits: 0 }"
  >
    <NumberFieldContent>
      <NumberFieldDecrement />
      <NumberFieldInput />
      <NumberFieldIncrement />
    </NumberFieldContent>
  </NumberField>
</template>
