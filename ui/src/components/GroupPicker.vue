<script setup lang="ts">
import { computed, ref } from "vue";
import { Check, ChevronDown, Folder, Plus } from "@lucide/vue";
import {
  Combobox, ComboboxAnchor, ComboboxEmpty, ComboboxGroup, ComboboxInput, ComboboxItem, ComboboxItemIndicator,
  ComboboxList, ComboboxSeparator, ComboboxTrigger, ComboboxViewport,
} from "@/components/ui/combobox";
import { t } from "@/lib/i18n";

// Grup koneksi: pilih yang sudah ada, atau ketik nama baru. Kosong = tanpa grup.
const model = defineModel<string>({ required: true });
const props = defineProps<{ groups: string[]; id?: string }>();

/** Nilai item "tanpa grup"; nilai kosong tidak dipakai sebagai item. */
const NONE = "\u0000none";
const query = ref("");
const typed = computed(() => query.value.trim());
/** Grup yang ada, ditambah pilihan saat ini yang belum tersimpan. */
const options = computed(() => (model.value && !props.groups.includes(model.value) ? [model.value, ...props.groups] : props.groups));
const isNew = computed(() => !!typed.value && !options.value.some((g) => g.toLowerCase() === typed.value.toLowerCase()));

function pick(v: unknown) {
  if (typeof v === "string") model.value = v === NONE ? "" : v;
}
</script>

<template>
  <Combobox :model-value="model || NONE" @update:model-value="pick" @update:open="query = ''">
    <ComboboxAnchor as-child>
      <ComboboxTrigger
        :id="id"
        class="flex h-9 w-full items-center gap-2 rounded-md border border-input bg-transparent px-3 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 dark:bg-input/30"
      >
        <Folder class="size-4 shrink-0 text-muted-foreground" />
        <span class="truncate" :class="!model && 'text-muted-foreground'">{{ model || t("Tanpa grup", "No group") }}</span>
        <ChevronDown class="ml-auto size-4 shrink-0 opacity-50" />
      </ComboboxTrigger>
    </ComboboxAnchor>
    <ComboboxList align="start" class="w-(--reka-combobox-trigger-width) min-w-56">
      <ComboboxInput v-model="query" auto-focus :display-value="() => ''" :placeholder="t('Cari atau buat grup…', 'Search or create a group…')" spellcheck="false" />
      <ComboboxViewport class="max-h-64">
        <ComboboxEmpty v-if="!isNew" class="text-muted-foreground">{{ t("Tidak ditemukan.", "No results.") }}</ComboboxEmpty>
        <ComboboxGroup>
          <!-- key: filter Combobox mencatat teks item saat dipasang, jadi pasang ulang tiap ketikan berubah. -->
          <ComboboxItem v-if="isNew" :key="typed" :value="typed" :text-value="typed" class="cursor-pointer">
            <Plus />{{ t(`Buat grup "${typed}"`, `Create group "${typed}"`) }}
          </ComboboxItem>
          <ComboboxItem v-for="g in options" :key="g" :value="g" class="cursor-pointer">
            <Folder /><span class="min-w-0 flex-1 truncate">{{ g }}</span>
            <ComboboxItemIndicator><Check /></ComboboxItemIndicator>
          </ComboboxItem>
        </ComboboxGroup>
        <ComboboxSeparator />
        <ComboboxGroup>
          <ComboboxItem :value="NONE" :text-value="t('Tanpa grup', 'No group')" class="cursor-pointer text-muted-foreground">
            <span class="flex-1">{{ t("Tanpa grup", "No group") }}</span>
            <ComboboxItemIndicator><Check /></ComboboxItemIndicator>
          </ComboboxItem>
        </ComboboxGroup>
      </ComboboxViewport>
    </ComboboxList>
  </Combobox>
</template>
