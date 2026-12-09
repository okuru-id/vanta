<script setup lang="ts">
import { computed, ref } from "vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { formatShortcut } from "@/lib/shortcuts";
import { combo } from "@/lib/terminal";

const model = defineModel<string>({ required: true });
const props = defineProps<{
  id: string;
  label?: string;
  allowUnmodified?: boolean;
  /** Pintasan lain yang tidak boleh sama. */
  taken: string[];
}>();

const recording = ref(false);
const error = ref("");
const display = computed(() => recording.value ? t("Tekan kombinasi tombol…", "Press a key combination…") : formatShortcut(model.value) || t("Nonaktif", "Off"));

function start(event: MouseEvent) {
  const button = event.currentTarget as HTMLElement;
  // WebKit may leave focus on the previous control when a button is clicked.
  button.focus();
  button.setAttribute("data-shortcut-recording", "");
  recording.value = true;
  error.value = "";
}

function onKey(e: KeyboardEvent) {
  if (!recording.value) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.repeat || e.isComposing || e.getModifierState("AltGraph")) return;
  const key = combo(e);
  if (!key) return;
  if (key === "Escape") {
    recording.value = false;
  } else if (key === "Backspace") {
    model.value = "";
    recording.value = false;
  } else if (!/^(Ctrl|Alt|Super)\+|^Shift\+Super\+|^(Shift\+)?(F(?:[1-9]|1[0-2])|Insert)$/.test(key)
    && !(props.allowUnmodified && /^(Shift\+)?(Arrow(?:Up|Down|Left|Right)|Home|End|PageUp|PageDown|Enter|Tab|Space|Delete)$/.test(key))) {
    // Huruf biasa tidak akan bisa diketik lagi di terminal.
    error.value = props.allowUnmodified
      ? t("Pakai tombol navigasi atau kombinasi dengan Ctrl, Alt, atau Super.", "Use a navigation key or a combination with Ctrl, Alt, or Super.")
      : t("Pakai Ctrl, Alt, Super, Insert, atau F1–F12.", "Use Ctrl, Alt, Super, Insert or F1–F12.");
  } else if (key !== model.value && props.taken.includes(key)) {
    error.value = t(`${key} sudah dipakai.`, `${key} is already in use.`);
  } else {
    model.value = key;
    recording.value = false;
  }
}
</script>

<template>
  <div class="grid gap-1.5">
    <Button
      :id="id"
      :aria-label="label ? `${label}: ${display}` : undefined"
      :data-shortcut-recording="recording ? '' : undefined"
      type="button"
      variant="outline"
      class="h-auto min-h-9 w-full justify-start text-left font-mono wrap-anywhere whitespace-normal"
      :class="recording ? 'border-primary' : ''"
      @click="start"
      @keydown="onKey"
      @blur="recording = false"
    >
      {{ display }}
    </Button>
    <p v-if="recording" aria-live="polite" class="text-xs" :class="error ? 'text-destructive' : 'text-muted-foreground'">
      {{ error || t("Esc = batal, Backspace = nonaktifkan.", "Esc = cancel, Backspace = turn off.") }}
    </p>
  </div>
</template>
