<script setup lang="ts">
import { computed } from "vue";
import { Check, ChevronDown } from "@lucide/vue";
import {
  ComboboxAnchor, ComboboxContent, ComboboxEmpty, ComboboxGroup, ComboboxInput, ComboboxItem, ComboboxItemIndicator,
  ComboboxLabel, ComboboxPortal, ComboboxRoot, ComboboxTrigger, ComboboxViewport,
} from "reka-ui";
import { t } from "@/lib/i18n";
import type { AcpOption } from "@/types";

// Satu pengaturan sesi dari agent (model, effort, mode, …). Bisa dicari: daftar model bisa puluhan.
const props = defineProps<{ option: AcpOption; disabled: boolean }>();
const emit = defineEmits<{ change: [value: string] }>();

/** Daftar dari agent bisa rata atau berkelompok. */
const groups = computed(() => {
  const list = props.option.options ?? [];
  const flat = list.flatMap((x) => ("options" in x ? [] : [x]));
  return [...(flat.length ? [{ name: "", options: flat }] : []), ...list.flatMap((x) => ("options" in x ? [x] : []))];
});
const values = computed(() => groups.value.flatMap((g) => g.options));
const current = computed(() => values.value.find((x) => x.value === props.option.currentValue)?.name ?? props.option.currentValue);

function pick(value: unknown) {
  if (typeof value === "string" && value && value !== props.option.currentValue) emit("change", value);
}
</script>

<template>
  <ComboboxRoot :model-value="option.currentValue" :disabled="disabled" @update:model-value="pick">
    <ComboboxAnchor as-child>
      <ComboboxTrigger
        class="flex h-7 max-w-52 min-w-0 items-center gap-1 rounded-md px-2 text-xs text-muted-foreground transition-colors outline-none hover:bg-accent hover:text-accent-foreground focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 data-[state=open]:bg-accent"
        :aria-label="`${option.name}: ${current}`"
        :title="option.description || option.name"
      >
        <!-- Nama model sudah jelas sendiri; nilai lain ("Default", "Off") butuh namanya. -->
        <span v-if="(option.category ?? option.id) !== 'model'" class="shrink-0 text-label">{{ option.name }}</span>
        <span class="truncate font-medium text-foreground">{{ current }}</span>
        <ChevronDown class="size-3 shrink-0 opacity-60" />
      </ComboboxTrigger>
    </ComboboxAnchor>
    <ComboboxPortal>
      <ComboboxContent
        position="popper"
        side="top"
        align="start"
        :side-offset="6"
        class="z-50 w-72 overflow-hidden rounded-lg border bg-popover text-popover-foreground shadow-md"
      >
        <!-- Daftar pendek: kotak cari disembunyikan, tetapi tetap memegang fokus untuk tombol panah. -->
        <ComboboxInput
          auto-focus
          :display-value="() => ''"
          :placeholder="t('Cari…', 'Search…')"
          :aria-label="`${t('Cari', 'Search')}: ${option.name}`"
          spellcheck="false"
          :class="values.length > 8 ? 'h-9 w-full border-b bg-transparent px-3 text-sm outline-none placeholder:text-muted-foreground' : 'sr-only'"
        />
        <ComboboxViewport class="max-h-72 overflow-y-auto p-1">
          <ComboboxEmpty class="px-2.5 py-4 text-center text-sm text-muted-foreground">{{ t("Tidak ditemukan.", "No results.") }}</ComboboxEmpty>
          <ComboboxGroup v-for="g in groups" :key="g.name">
            <ComboboxLabel v-if="g.name" class="px-2.5 py-1.5 text-xs font-semibold text-muted-foreground">{{ g.name }}</ComboboxLabel>
            <ComboboxItem
              v-for="x in g.options"
              :key="x.value"
              :value="x.value"
              :text-value="`${x.name} ${x.value}`"
              :title="x.description || x.value"
              class="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-1.5 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground"
            >
              <span class="min-w-0 flex-1 truncate">{{ x.name }}</span>
              <ComboboxItemIndicator><Check class="size-4 text-success" /></ComboboxItemIndicator>
            </ComboboxItem>
          </ComboboxGroup>
        </ComboboxViewport>
      </ComboboxContent>
    </ComboboxPortal>
  </ComboboxRoot>
</template>
