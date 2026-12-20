<script setup lang="ts">
import { inject, type Component } from "vue";
import { ChevronDown } from "@lucide/vue";
import { compactActionsKey } from "@/lib/tableActions";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuTrigger,
  DropdownMenuSub, DropdownMenuSubContent, DropdownMenuSubTrigger,
} from "@/components/ui/dropdown-menu";

defineProps<{ label: string; icon: Component; disabled?: boolean; iconOnly?: boolean }>();
const compact = inject(compactActionsKey)!;
</script>

<template>
  <DropdownMenuSub v-if="compact">
    <DropdownMenuSubTrigger :disabled="disabled"><component :is="icon" />{{ label }}</DropdownMenuSubTrigger>
    <DropdownMenuSubContent class="max-h-80 overflow-y-auto"><slot /></DropdownMenuSubContent>
  </DropdownMenuSub>
  <DropdownMenu v-else :modal="false">
    <DropdownMenuTrigger as-child>
      <Button :variant="iconOnly ? 'ghost' : 'outline'" :size="iconOnly ? 'icon-sm' : 'sm'"
        :disabled="disabled" :title="iconOnly ? label : undefined" :aria-label="label">
        <component :is="icon" /><template v-if="!iconOnly">{{ label }}<ChevronDown /></template>
      </Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent align="end"><slot /></DropdownMenuContent>
  </DropdownMenu>
</template>
