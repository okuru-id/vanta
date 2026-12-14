<script setup lang="ts">
import { computed, ref } from "vue";
import { Check, ChevronDown } from "@lucide/vue";
import { ComboboxVirtualizer, useFilter } from "reka-ui";
import { Button } from "@/components/ui/button";
import {
  Combobox, ComboboxAnchor, ComboboxEmpty, ComboboxInput, ComboboxItem,
  ComboboxItemIndicator, ComboboxList, ComboboxTrigger, ComboboxViewport,
} from "@/components/ui/combobox";
import { googleFonts, googleFontStatus } from "@/lib/googleFonts";
import { t } from "@/lib/i18n";
import { FONTS, font, retryGoogleFont, setFont } from "@/lib/theme";

defineProps<{ id: string }>();

const bundledNames = new Set<string>(Object.values(FONTS).map(({ label }) => label[1]));
bundledNames.add("DM Sans");
const options = computed(() => new Map([
  ...Object.entries(FONTS).map(([key, { label }]) => [key, t(label[0], label[1])] as const),
  ...Array.from(googleFonts, ([key, { name }]) => [key, name] as const)
    .filter(([, name]) => !bundledNames.has(name)),
]));
const query = ref("");
const { contains } = useFilter({ sensitivity: "base" });
const filteredFonts = computed(() => Array.from(options.value, ([id]) => id)
  .filter((id) => contains(fontLabel(id), query.value.trim())));

function fontLabel(id: string) {
  return options.value.get(id) ?? googleFonts.get(id)?.name ?? id;
}

function pick(value: unknown) {
  if (typeof value === "string") setFont(value);
}
</script>

<template>
  <Combobox :model-value="font" ignore-filter @update:model-value="pick" @update:open="query = ''">
    <ComboboxAnchor as-child>
      <ComboboxTrigger
        :id="id"
        class="flex h-9 w-full items-center justify-between gap-2 rounded-md border border-input bg-transparent px-3 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 dark:bg-input/30"
      >
        <span class="truncate">{{ fontLabel(font) }}</span>
        <ChevronDown class="size-4 shrink-0 opacity-50" />
      </ComboboxTrigger>
    </ComboboxAnchor>
    <ComboboxList align="start" class="w-(--reka-combobox-trigger-width) min-w-56">
      <ComboboxInput
        v-model="query" auto-focus spellcheck="false" :display-value="() => ''"
        :placeholder="t('Cari font…', 'Search fonts…')" :aria-label="t('Cari font', 'Search fonts')"
      />
      <ComboboxViewport class="max-h-64 p-1">
        <ComboboxEmpty v-if="!filteredFonts.length" class="text-muted-foreground">
          {{ t('Font tidak ditemukan.', 'No fonts found.') }}
        </ComboboxEmpty>
        <ComboboxVirtualizer :options="filteredFonts" :estimate-size="32" :text-content="fontLabel" v-slot="{ option }">
          <ComboboxItem :value="option" class="h-8 cursor-pointer">
            <span class="min-w-0 flex-1 truncate">{{ fontLabel(option) }}</span>
            <ComboboxItemIndicator><Check /></ComboboxItemIndicator>
          </ComboboxItem>
        </ComboboxVirtualizer>
      </ComboboxViewport>
    </ComboboxList>
  </Combobox>
  <p v-if="googleFontStatus === 'loading'" role="status" class="mt-1 text-xs text-muted-foreground">
    {{ t('Memuat font Google…', 'Loading Google font…') }}
  </p>
  <div v-if="googleFontStatus === 'error'" class="mt-1 flex items-center gap-2 text-xs text-muted-foreground">
    <span role="status">{{ t('Font Google gagal dimuat.', 'Could not load the Google font.') }}</span>
    <Button type="button" variant="outline" size="xs" @click="retryGoogleFont">{{ t('Coba lagi', 'Retry') }}</Button>
  </div>
</template>
