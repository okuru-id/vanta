<script setup lang="ts">
import { ChevronRight } from "@lucide/vue";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
</script>

<template>
  <Collapsible v-slot="{ open }">
    <CollapsibleTrigger class="flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground">
      <ChevronRight class="size-4 transition-transform" :class="open && 'rotate-90'" />
      Lanjutan
    </CollapsibleTrigger>
    <CollapsibleContent class="mt-3 rounded-md border p-4">
      <slot />
    </CollapsibleContent>
  </Collapsible>
</template>
