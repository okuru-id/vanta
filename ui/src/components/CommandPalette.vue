<script lang="ts">
import type { Component } from "vue";

export interface PaletteAction {
  id: string;
  label: string;
  icon: Component;
  keywords?: string;
  shortcut?: string;
  run: () => void;
}
</script>

<script setup lang="ts">
import { Combobox, ComboboxEmpty, ComboboxInput, ComboboxItem, ComboboxList, ComboboxViewport } from "@/components/ui/combobox";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { t } from "@/lib/i18n";
import { shortcutAria, shortcutLabel } from "@/lib/shortcuts";

const props = defineProps<{ actions: readonly PaletteAction[] }>();
const emit = defineEmits<{ run: [action: PaletteAction] }>();
const open = defineModel<boolean>("open", { required: true });
let previousFocus: HTMLElement | null = null;
let selected: PaletteAction | undefined;

function rememberFocus() {
  const active = document.activeElement;
  previousFocus = active instanceof HTMLElement ? active : null;
}

function select(value: unknown) {
  selected = props.actions.find(action => action.id === value);
  if (selected) open.value = false;
}

function finishClose(event: Event) {
  event.preventDefault();
  previousFocus?.focus();
  previousFocus = null;
  const action = selected;
  selected = undefined;
  if (action) emit("run", action);
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent
      class="top-[18vh] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-xl"
      :show-close-button="false"
      :aria-keyshortcuts="shortcutAria('commandPalette')"
      @open-auto-focus="rememberFocus"
      @close-auto-focus="finishClose"
    >
      <div class="flex items-center justify-between gap-3 px-4 pt-3 pb-2">
        <DialogTitle class="text-sm font-semibold">{{ t("Palet perintah", "Command palette") }}</DialogTitle>
        <kbd v-if="shortcutLabel('commandPalette')" class="text-xs text-muted-foreground" aria-hidden="true">
          {{ shortcutLabel('commandPalette') }}
        </kbd>
      </div>
      <DialogDescription class="sr-only">
        {{ t("Gunakan tombol panah untuk memilih, Enter untuk menjalankan, atau Esc untuk menutup.", "Use the arrow keys to select, Enter to run, or Escape to close.") }}
      </DialogDescription>
      <Combobox
        :open="true"
        loop
        @update:open="(visible) => { if (!visible) open = false }"
        @update:model-value="select"
      >
        <ComboboxInput
          :aria-label="t('Cari aksi', 'Search actions')"
          :placeholder="t('Cari aksi…', 'Search actions…')"
        />
        <ComboboxList inline position="inline" class="z-auto w-full rounded-none border-0 bg-transparent shadow-none">
          <ComboboxViewport class="max-h-[min(40vh,20rem)] p-1.5">
            <ComboboxEmpty class="text-muted-foreground">{{ t("Aksi tidak ditemukan.", "No actions found.") }}</ComboboxEmpty>
            <ComboboxItem
              v-for="action in actions"
              :key="action.id"
              :value="action.id"
              :text-value="[action.label, action.keywords].filter(Boolean).join(' ')"
              class="min-h-9 cursor-pointer gap-2.5 px-2.5"
            >
              <component :is="action.icon" aria-hidden="true" />
              <span class="min-w-0 flex-1 truncate">{{ action.label }}</span>
              <kbd v-if="action.shortcut" class="shrink-0 text-xs text-muted-foreground">{{ action.shortcut }}</kbd>
            </ComboboxItem>
          </ComboboxViewport>
        </ComboboxList>
      </Combobox>
    </DialogContent>
  </Dialog>
</template>
