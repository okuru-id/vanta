<script setup lang="ts" generic="Item">
import { useTableRoot } from "@/lib/tableActions";
import { ArrowDown, ArrowDownUp, ArrowUp, ChevronLeft, ChevronRight } from "@lucide/vue";
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCaption, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { t } from "@/lib/i18n";

const props = defineProps<{
  items: readonly Item[];
  label: string;
  caption: string;
  columns: string[];
  filterKey?: string;
  sort?: { column: number; descending: boolean; count: number };
}>();
const emit = defineEmits<{ sort: [column: number] }>();
defineSlots<{
  default(props: { items: readonly Item[] }): unknown;
  toolbar?(): unknown;
  empty(): unknown;
}>();
const page = defineModel<number>({ required: true });
const pageSizes = [5, 10, 25, 50];
const pageSize = ref(10);
const pages = computed(() => Math.max(1, Math.ceil(props.items.length / pageSize.value)));
const start = computed(() => (page.value - 1) * pageSize.value);
const pageItems = computed(() => props.items.slice(start.value, start.value + pageSize.value));

defineExpose({ reveal(index: number) { page.value = Math.floor(index / pageSize.value) + 1; } });
watch([pageSize, () => props.filterKey, () => props.sort?.column, () => props.sort?.descending], () => { page.value = 1; });
watch(pages, (lastPage) => { page.value = Math.min(page.value, lastPage); });
const tableRoot = useTableRoot();
</script>

<template>
  <div ref="tableRoot" class="workspace-table">
    <div v-if="$slots.toolbar" class="workspace-table-toolbar"><slot name="toolbar" /></div>
    <Table>
      <TableCaption class="sr-only">{{ caption }}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead v-for="(column, index) in columns" :key="column" scope="col"
            :aria-sort="sort?.column === index ? (sort.descending ? 'descending' : 'ascending') : undefined"
            :class="index === columns.length - 1 && 'text-right'">
            <Button v-if="sort && index < sort.count" variant="ghost" size="sm" type="button"
              class="max-w-full gap-1 px-0 has-[>svg]:px-0 text-[11px] font-bold tracking-[1px] uppercase hover:bg-transparent dark:hover:bg-transparent hover:text-accent-foreground"
              :title="column" @click="emit('sort', index)">
              <span class="truncate">{{ column }}</span>
              <component :is="sort.column !== index ? ArrowDownUp : sort.descending ? ArrowDown : ArrowUp"
                class="size-3.5 shrink-0" :class="sort.column !== index && 'text-muted-foreground'" aria-hidden="true" />
            </Button>
            <template v-else>{{ column }}</template>
          </TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <slot v-if="items.length" :items="pageItems" />
        <TableEmpty v-else :colspan="columns.length" class="text-center whitespace-normal text-muted-foreground">
          <slot name="empty" />
        </TableEmpty>
      </TableBody>
    </Table>
    <nav v-if="items.length" :aria-label="label" class="workspace-pagination">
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
  </div>
</template>
