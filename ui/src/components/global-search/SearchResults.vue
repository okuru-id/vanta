<script setup lang="ts">
import { computed, watch, nextTick } from "vue";
import { ComboboxVirtualizer, injectComboboxRootContext, injectListboxRootContext } from "reka-ui";
import { ComboboxList, ComboboxViewport } from "@/components/ui/combobox";
import SearchResultItem from "./SearchResultItem.vue";
import type { SearchResult } from "@/lib/global-search/types";
const props = defineProps<{
  rows: { key: string; row: SearchResult; heading?: string }[];
  query: string;
  active: string;
  labels: Record<string, string>;
}>();
const emit = defineEmits<{ select: [row: SearchResult]; menu: [row: SearchResult]; escape: [event: KeyboardEvent] }>();
const options = computed(() => props.rows.map(r => r.key));
const items = computed(() => new Map(props.rows.map(r => [r.key, r])));
const size = (i: number) => props.rows[i]?.heading ? 80 : 52;
const list = injectListboxRootContext();
const combo = injectComboboxRootContext();
const virtual = computed(() => props.rows.length > 100);
// Reka sets these on virtualizer mount. Reset both when switching to the compact list.
watch(virtual, value => {
  if (!value) list.isVirtual.value = combo.isVirtual.value = false;
});
function restoreHighlight() {
  const el = list.highlightedElement.value;
  if (!props.active || (el?.isConnected && el.dataset.result === props.active)) return;
  const active = document.querySelector<HTMLElement>(`[data-global-search] [data-result="${CSS.escape(props.active)}"]`);
  if (active) list.changeHighlight(active, true, false);
  else list.virtualHighlightHook.trigger({ value: props.active, focus: false });
}
defineExpose({ restoreHighlight });
watch([() => props.active, virtual], async ([key]) => {
  if (!key) return;
  await nextTick();
  if (key === props.active) restoreHighlight();
}, { immediate: true, flush: "post" });
</script>

<template>
  <ComboboxList @escape-key-down="emit('escape', $event)" inline position="inline" class="z-auto h-full min-w-0 w-full rounded-none border-0 bg-transparent shadow-none">
    <ComboboxViewport class="h-full max-h-none overscroll-contain px-2 pb-2">
      <template v-if="!virtual">
        <SearchResultItem v-for="{ key, row, heading } in rows" :key="key" :option="key" :row="row" :heading="heading"
          :active="key === active" :query="query" :labels="labels" @select="emit('select', $event)" @menu="emit('menu', $event)" />
      </template>
      <ComboboxVirtualizer v-else v-slot="{ option }" :options="options" :estimate-size="size" :overscan="6">
        <SearchResultItem :option="option" :row="items.get(option)!.row" :heading="items.get(option)?.heading"
          :active="option === active" :query="query" :labels="labels" @select="emit('select', $event)" @menu="emit('menu', $event)" />
      </ComboboxVirtualizer>
    </ComboboxViewport>
  </ComboboxList>
</template>
