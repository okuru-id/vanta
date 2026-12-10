<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { computed, onMounted, onUnmounted, ref, shallowRef } from "vue";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { t } from "@/lib/i18n";

interface WorkbookPreview {
  sheets: string[];
  sheet: string;
  firstRow: number;
  firstColumn: number;
  rows: string[][];
  truncated: boolean;
}

const props = defineProps<{ root: string; path: string }>();
const preview = shallowRef<WorkbookPreview>();
const sheet = ref<string>();
const loading = ref(true);
const error = ref("");
let requestVersion = 0;

const columns = computed(() => {
  const data = preview.value;
  return data?.rows[0]?.map((_, index) => columnName(data.firstColumn + index)) ?? [];
});

function columnName(index: number) {
  let name = "";
  for (let column = index + 1; column > 0; column = Math.floor((column - 1) / 26)) {
    name = String.fromCharCode(65 + (column - 1) % 26) + name;
  }
  return name;
}

const errorMessage = computed(() => {
  switch (error.value) {
    case "too_large":
      return t("Pratinjau mendukung file hingga 20 MiB.", "Preview supports files up to 20 MiB.");
    case "workbook_too_large":
      return t("Isi workbook terlalu besar untuk dipratinjau.", "The workbook contents are too large to preview.");
    default:
      return t("Workbook tidak dapat dibuka. Periksa akses dan format file.", "Could not open the workbook. Check file access and format.");
  }
});

async function loadSheet(name?: string) {
  const version = ++requestVersion;
  sheet.value = name;
  loading.value = true;
  error.value = "";
  try {
    const data = await invoke<WorkbookPreview>("read_thread_workbook", {
      root: props.root, path: props.path, sheet: name ?? null,
    });
    if (version !== requestVersion) return;
    preview.value = data;
    sheet.value = data.sheet;
  } catch (cause) {
    if (version === requestVersion) error.value = String(cause);
  } finally {
    if (version === requestVersion) loading.value = false;
  }
}

onMounted(() => void loadSheet());
onUnmounted(() => { requestVersion++; });
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 flex-col">
    <div v-if="preview" class="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-2 border-b px-3 py-2">
      <Select :model-value="sheet" @update:model-value="value => typeof value === 'string' && loadSheet(value)">
        <SelectTrigger size="sm" class="max-w-full" :aria-label="t('Pilih lembar Excel', 'Select Excel worksheet')">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem v-for="name in preview.sheets" :key="name" :value="name">{{ name }}</SelectItem>
        </SelectContent>
      </Select>
      <span class="text-xs text-muted-foreground">{{ t('Baca saja', 'Read-only') }}</span>
    </div>
    <p v-if="loading" role="status" class="p-4 text-xs text-muted-foreground">{{ t('Memuat lembar Excel…', 'Loading Excel worksheet…') }}</p>
    <div v-else-if="error" class="flex flex-wrap items-center gap-2 p-4 text-xs">
      <p role="alert" class="text-destructive">{{ errorMessage }}</p>
      <Button variant="outline" size="xs" @click="loadSheet(sheet)">{{ t('Coba lagi', 'Retry') }}</Button>
    </div>
    <p v-else-if="!preview?.rows.length" class="p-4 text-xs text-muted-foreground">{{ t('Lembar ini kosong.', 'This worksheet is empty.') }}</p>
    <template v-else>
      <Table tabindex="0" role="region" :aria-label="preview.sheet" class="w-max min-w-full text-xs">
        <TableHeader class="sticky top-0 z-10 bg-card">
          <TableRow>
            <TableHead scope="col" class="sticky left-0 z-10 h-8 border-r bg-card text-right text-muted-foreground">#</TableHead>
            <TableHead v-for="column in columns" :key="column" scope="col" class="h-8 min-w-20 border-r text-center">{{ column }}</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          <TableRow v-for="(row, index) in preview.rows" :key="index">
            <TableHead scope="row" class="sticky left-0 h-auto border-r bg-card py-1 text-right tabular-nums text-muted-foreground">{{ preview.firstRow + index + 1 }}</TableHead>
            <TableCell v-for="(cell, column) in row" :key="column" class="max-w-72 truncate border-r py-1" :title="cell || undefined">{{ cell }}</TableCell>
          </TableRow>
        </TableBody>
      </Table>
      <p v-if="preview.truncated" role="status" class="shrink-0 border-t px-3 py-1.5 text-xs text-muted-foreground">
        {{ t('Sebagian isi lembar ditampilkan.', 'Showing part of this worksheet.') }}
      </p>
    </template>
  </div>
</template>
