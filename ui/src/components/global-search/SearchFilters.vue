<script setup lang="ts">
import { Ellipsis } from "@lucide/vue";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { t } from "@/lib/i18n";
import type { Scope } from "@/lib/global-search/types";
defineProps<{ scope: Scope; labels: Record<string,string> }>();
const emit = defineEmits<{ change: [value: Scope] }>();
const main: Scope[] = ["all","ssh","vpn","agent","files","actions"];
const others: Scope[] = ["local","threads","snippets","vault","keys","preferences","pages","orchestrators","proxy","logs","help"];
</script>

<template>
  <div class="flex min-w-0 items-center gap-1 border-b px-2 py-1.5">
    <Tabs :model-value="scope" class="min-w-0 overflow-x-auto" @update:model-value="emit('change', $event as Scope)">
      <TabsList :aria-label="t('Kategori pencarian', 'Search categories')" class="h-8 gap-0.5 bg-transparent p-0 max-sm:h-11">
        <TabsTrigger v-for="id in main" :key="id" :value="id"
          class="px-2.5 text-xs hover:text-foreground focus-visible:ring-inset data-[state=active]:bg-accent data-[state=active]:text-accent-foreground data-[state=active]:shadow-none dark:data-[state=active]:bg-accent dark:data-[state=active]:text-accent-foreground"
        >{{ labels[id] }}</TabsTrigger>
      </TabsList>
    </Tabs>
    <DropdownMenu>
      <DropdownMenuTrigger as-child>
        <Button size="sm" variant="ghost" class="shrink-0 gap-1 px-2 text-xs" :class="!main.includes(scope) && 'bg-accent text-accent-foreground'" :aria-label="t('Kategori lain', 'More categories')">
          <span v-if="!main.includes(scope)">{{ labels[scope] }}</span><Ellipsis />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem v-for="id in others" :key="id" :class="scope === id && 'bg-accent'" @select="emit('change', id)">{{ labels[id] }}</DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
    <div class="ml-auto flex shrink-0 items-center"><slot /></div>
  </div>
</template>
