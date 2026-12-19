<script setup lang="ts">
import { computed, ref } from "vue";
import { SlidersHorizontal } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { t } from "@/lib/i18n";
import type { TableFilter } from "@/lib/tableFilters";

const props = defineProps<{ filters: TableFilter[]; sorted?: boolean; extraCount?: number }>();
const emit = defineEmits<{ reset: [] }>();
const search = ref("");
const count = computed(() => props.filters.reduce((sum, f) => sum + f.selected.length, Number(!!props.sorted) + (props.extraCount ?? 0)));
const searchable = computed(() => props.filters.some(f => f.options.length > 10));
const sections = computed(() => {
  const term = searchable.value ? search.value.trim().toLowerCase() : "";
  return props.filters.map(filter => ({
    filter,
    items: filter.options.filter(o => !term || (o.label + " " + o.value).toLowerCase().includes(term)),
  })).filter(section => section.items.length);
});

function reset() {
  search.value = "";
  props.filters.forEach(f => f.reset());
  emit("reset");
}
</script>

<template>
  <Popover v-if="$slots.default || filters.some(f => f.options.length)" @update:open="search = ''">
    <PopoverTrigger as-child>
      <Button variant="outline"><SlidersHorizontal />{{ t("Filter", "Filters") }}<span v-if="count">({{ count }})</span></Button>
    </PopoverTrigger>
    <PopoverContent align="start" class="flex max-h-[min(28rem,var(--reka-popover-content-available-height))] w-64 flex-col gap-2 p-3">
      <div class="flex items-center justify-between">
        <span class="text-sm font-medium">{{ t("Filter", "Filters") }}</span>
        <Button size="sm" variant="ghost" :disabled="!count && !search" @click="reset">{{ t("Atur ulang", "Reset") }}</Button>
      </div>
      <Input v-if="searchable" v-model="search" :aria-label="t('Cari pilihan', 'Search options')" :placeholder="t('Cari pilihan…', 'Search options…')" />
      <div class="divide-y overflow-y-auto">
        <slot v-if="!search.trim()" />
        <fieldset v-for="{ filter, items } in sections" :key="filter.label" class="min-w-0 py-1">
          <legend v-if="filter.label" class="pt-2 text-xs font-medium text-muted-foreground">{{ filter.label }}</legend>
          <label v-for="item in items" :key="item.value" class="flex cursor-pointer items-center gap-2 rounded-sm px-1 py-1.5 text-sm hover:bg-accent">
            <Checkbox :model-value="filter.selected.includes(item.value)"
              @update:model-value="checked => filter.selected = checked ? [...filter.selected, item.value] : filter.selected.filter(v => v !== item.value)" />
            <span v-if="item.flag" :class="'flag:' + item.flag" class="shrink-0 rounded-xs" />
            <span class="wrap-anywhere">{{ item.label }}</span>
          </label>
        </fieldset>
        <p v-if="!sections.length && (!$slots.default || search.trim())" class="text-sm text-muted-foreground">{{ t("Tidak ada hasil", "No results") }}</p>
      </div>
    </PopoverContent>
  </Popover>
</template>
