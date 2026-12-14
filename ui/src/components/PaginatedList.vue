<script setup lang="ts" generic="Item">
import { ChevronLeft, ChevronRight } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/lib/i18n";

const props = defineProps<{
  items: readonly Item[];
  label: string;
  filterKey?: string;
}>();
defineSlots<{
  default(props: { items: readonly Item[] }): unknown;
  empty(): unknown;
}>();
const page = defineModel<number>({ required: true });
const pageSizes = [5, 10, 25, 50];
const pageSize = ref(pageSizes[0]);
const pages = computed(() => Math.max(1, Math.ceil(props.items.length / pageSize.value)));
const start = computed(() => (page.value - 1) * pageSize.value);
const pageItems = computed(() => props.items.slice(start.value, start.value + pageSize.value));

defineExpose({ reveal(index: number) { page.value = Math.floor(index / pageSize.value) + 1; } });
watch([pageSize, () => props.filterKey], () => { page.value = 1; });
watch(pages, (lastPage) => { page.value = Math.min(page.value, lastPage); });
</script>

<template>
  <template v-if="items.length">
    <ul>
      <slot :items="pageItems" />
    </ul>
    <nav :aria-label="label" class="flex flex-wrap items-center gap-2 border-t px-5 py-3 text-xs text-muted-foreground tabular-nums">
      <span>{{ t("Baris per halaman", "Rows per page") }}</span>
      <Select v-model="pageSize">
        <SelectTrigger size="sm" class="text-xs" :aria-label="t('Baris per halaman', 'Rows per page')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem v-for="size in pageSizes" :key="size" :value="size">{{ size }}</SelectItem>
        </SelectContent>
      </Select>
      <span class="mr-auto ml-2">{{ start + 1 }}–{{ start + pageItems.length }} {{ t("dari", "of") }} {{ items.length }}</span>
      <Button size="icon-sm" variant="outline" :disabled="page === 1" :aria-label="t('Halaman sebelumnya', 'Previous page')" @click="page--">
        <ChevronLeft />
      </Button>
      <span aria-live="polite">{{ t("Halaman", "Page") }} {{ page }} / {{ pages }}</span>
      <Button size="icon-sm" variant="outline" :disabled="page === pages" :aria-label="t('Halaman berikutnya', 'Next page')" @click="page++">
        <ChevronRight />
      </Button>
    </nav>
  </template>
  <slot v-else name="empty" />
</template>
