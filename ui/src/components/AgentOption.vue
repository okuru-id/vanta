<script setup lang="ts">
import { computed } from "vue";
import { Check, ChevronDown } from "@lucide/vue";
import {
  Combobox, ComboboxAnchor, ComboboxEmpty, ComboboxGroup, ComboboxInput, ComboboxItem, ComboboxItemIndicator,
  ComboboxList, ComboboxTrigger, ComboboxViewport,
} from "@/components/ui/combobox";
import { t } from "@/lib/i18n";
import type { AcpInfo, AcpOption } from "@/types";

// Satu pengaturan sesi dari agent (model, effort, mode, …). Bisa dicari: daftar model bisa puluhan.
// `siblings`: opsi sesi lain yang ikut tampil di panel kanan popup (mis. Thinking), seperti pemilih model dua panel.
const props = defineProps<{ option: AcpOption; disabled: boolean; modelProviders?: AcpInfo["modelProviders"]; siblings?: AcpOption[] }>();
const emit = defineEmits<{ change: [value: string]; changeSibling: [option: AcpOption, value: string] }>();

/** Daftar dari agent bisa rata atau berkelompok. */
const groups = computed(() => {
  const list = props.option.options ?? [];
  const flat = list.flatMap((x) => ("options" in x ? [] : [x]));
  const groups = [...(flat.length ? [{ name: "", options: flat }] : []), ...list.flatMap((x) => ("options" in x ? [x] : []))];
  const providers = new Map(Object.entries(props.modelProviders ?? {}));
  return groups.map((group) => ({
    ...group,
    options: group.options.map((option) => ({ ...option, providerLabel: providers.get(option.value)?.join(", ") })),
  }));
});
const values = computed(() => groups.value.flatMap((g) => g.options));
const current = computed(() => values.value.find((x) => x.value === props.option.currentValue)?.name ?? props.option.currentValue);

/** Opsi sesi lain untuk panel kanan: diratakan, nilai saat ini disertakan. */
const siblingGroups = computed(() =>
  (props.siblings ?? []).map((o) => ({
    option: o,
    name: o.name,
    current: o.currentValue,
    options: (o.options ?? []).flatMap((x) => ("options" in x ? [] : [x])),
  })),
);

function pick(value: unknown) {
  if (typeof value === "string" && value && value !== props.option.currentValue) emit("change", value);
}
</script>

<template>
  <Combobox :model-value="option.currentValue" :disabled="disabled" @update:model-value="pick">
    <ComboboxAnchor as-child class="w-auto">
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
    <ComboboxList side="top" align="start" :side-offset="6" :class="siblingGroups.length ? 'flex w-[27rem] rounded-lg' : 'w-72 rounded-lg'">
      <div class="min-w-0 flex-1">
        <!-- Daftar pendek: kotak cari disembunyikan, tetapi tetap memegang fokus untuk tombol panah. -->
        <div :class="values.length > 8 ? '' : 'sr-only'">
          <ComboboxInput
            auto-focus
            :display-value="() => ''"
            :placeholder="t('Cari…', 'Search…')"
            :aria-label="`${t('Cari', 'Search')}: ${option.name}`"
            spellcheck="false"
          />
        </div>
        <ComboboxViewport class="max-h-72">
          <ComboboxEmpty class="text-muted-foreground">{{ t("Tidak ditemukan.", "No results.") }}</ComboboxEmpty>
          <ComboboxGroup v-for="g in groups" :key="g.name" :heading="g.name || undefined">
            <ComboboxItem
              v-for="x in g.options"
              :key="x.value"
              :value="x.value"
              :text-value="`${x.name} ${x.value} ${x.providerLabel ?? ''}`"
              :title="[x.description || x.value, x.providerLabel].filter(Boolean).join('\n')"
              class="cursor-pointer"
            >
              <span class="min-w-0 flex-1">
                <span class="block truncate">{{ x.name }}</span>
                <span v-if="x.providerLabel" class="block truncate text-xs text-muted-foreground">{{ x.providerLabel }}</span>
              </span>
              <ComboboxItemIndicator><Check class="text-success" /></ComboboxItemIndicator>
            </ComboboxItem>
          </ComboboxGroup>
        </ComboboxViewport>
      </div>
      <!-- Panel kanan: opsi sesi lain (mis. Thinking) sebagai daftar vertikal. -->
      <div v-if="siblingGroups.length" class="w-40 shrink-0 space-y-1 overflow-y-auto border-l p-1">
        <div v-for="g in siblingGroups" :key="g.option.id + g.name">
          <div class="truncate px-2 py-1 text-xs text-muted-foreground">{{ g.name }}</div>
          <button
            v-for="x in g.options"
            :key="x.value"
            type="button"
            class="flex w-full items-center gap-1 rounded-md px-2 py-1 text-left text-sm transition-colors hover:bg-accent"
            :disabled="disabled"
            :title="x.description || x.value"
            @click="x.value !== g.current && emit('changeSibling', g.option, x.value)"
          >
            <span class="min-w-0 flex-1 truncate">{{ x.name }}</span>
            <Check v-if="x.value === g.current" class="size-4 shrink-0 text-success" />
          </button>
        </div>
      </div>
    </ComboboxList>
  </Combobox>
</template>
