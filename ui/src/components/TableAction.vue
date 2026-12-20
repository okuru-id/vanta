<script setup lang="ts">
import { inject } from "vue";
import { compactActionsKey } from "@/lib/tableActions";
import { Button } from "@/components/ui/button";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";

defineProps<{ label: string; disabled?: boolean; destructive?: boolean; iconOnly?: boolean; outline?: boolean }>();
const emit = defineEmits<{ run: [event: MouseEvent | undefined] }>();
const compact = inject(compactActionsKey)!;
</script>

<template>
  <DropdownMenuItem v-if="compact" :disabled="disabled" :variant="destructive ? 'destructive' : 'default'" @select="emit('run', undefined)">
    <slot />{{ label }}
  </DropdownMenuItem>
  <Button v-else :variant="outline ? 'outline' : 'ghost'" :size="iconOnly ? 'icon-sm' : 'sm'"
    :disabled="disabled" :aria-label="label" :title="iconOnly ? label : undefined"
    :class="destructive && 'hover:text-destructive'" @click="emit('run', $event)">
    <slot /><template v-if="!iconOnly">{{ label }}</template>
  </Button>
</template>
