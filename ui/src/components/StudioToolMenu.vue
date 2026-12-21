<script setup lang="ts">
import type { Component } from "vue";
import { createReusableTemplate } from "@vueuse/core";
import { Check, ChevronDown } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuTrigger, DropdownMenuContent, DropdownMenuGroup,
  DropdownMenuSub, DropdownMenuSubTrigger, DropdownMenuSubContent, DropdownMenuItem, DropdownMenuShortcut, DropdownMenuSeparator } from "@/components/ui/dropdown-menu";
import type { Side } from "./StudioDock.vue";

type Tool = {
  label: string; icon: Component; shortcut?: string; checked?: boolean;
  disabled?: boolean; divider?: boolean; run: () => void;
};
const [DefineItem, Item] = createReusableTemplate<{ item: Tool }>();
const emit = defineEmits<{ closeAutoFocus: [event: Event] }>();
defineProps<{ label: string; side: Side; items: Tool[]; groups?: { label: string; icon: Component; items: Tool[] }[] }>();
</script>

<template>
  <DefineItem v-slot="{ item }">
    <DropdownMenuItem :disabled="item.disabled" class="gap-2 py-1 text-xs focus:bg-primary focus:text-primary-foreground focus:[&_svg]:text-current focus:[&_span]:text-current"
      @select="item.run()">
      <Check class="size-3" :class="{ invisible: !item.checked }" />
      <component :is="item.icon" class="size-4" />
      {{ item.label }}
      <DropdownMenuShortcut v-if="item.shortcut">{{ item.shortcut }}</DropdownMenuShortcut>
    </DropdownMenuItem>
  </DefineItem>
  <div class="flex shrink-0 items-center">
    <slot />
    <DropdownMenu :modal="false">
      <DropdownMenuTrigger as-child>
        <Button variant="ghost" size="icon-xs" class="h-8 w-4 data-[state=open]:bg-accent"
          :title="label" :aria-label="label">
          <ChevronDown />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent :side="side" align="start" :side-offset="10" :collision-padding="8"
        class="w-56 rounded-xl p-1.5 shadow-lg" @close-auto-focus="emit('closeAutoFocus', $event)">
        <DropdownMenuGroup>
          <template v-for="item in items" :key="item.label">
            <DropdownMenuSeparator v-if="item.divider" />
            <Item :item="item" />
          </template>
          <DropdownMenuSeparator v-if="groups?.length" />
          <DropdownMenuSub v-for="group in groups" :key="group.label">
            <DropdownMenuSubTrigger class="gap-2 py-1 text-xs">
              <Check class="size-3" :class="{ invisible: !group.items.some(item => item.checked) }" />
              <component :is="group.icon" class="size-4" />{{ group.label }}
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent class="max-h-[80vh] w-48 overflow-y-auto rounded-xl p-1.5">
              <DropdownMenuGroup>
                <Item v-for="entry in group.items" :key="entry.label" :item="entry" />
              </DropdownMenuGroup>
            </DropdownMenuSubContent>
          </DropdownMenuSub>
        </DropdownMenuGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  </div>
</template>
