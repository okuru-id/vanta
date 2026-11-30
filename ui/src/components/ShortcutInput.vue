<script setup lang="ts">
import { ref } from "vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { combo } from "@/lib/terminal";

const model = defineModel<string>({ required: true });
const props = defineProps<{
  id: string;
  /** Pintasan lain yang tidak boleh sama. */
  taken: string[];
}>();

const recording = ref(false);
const error = ref("");

function start() {
  recording.value = true;
  error.value = "";
}

function onKey(e: KeyboardEvent) {
  if (!recording.value) return;
  e.preventDefault();
  const key = combo(e);
  if (!key) return;
  if (key === "Escape") {
    recording.value = false;
  } else if (key === "Backspace") {
    model.value = "";
    recording.value = false;
  } else if (!/^(Ctrl|Alt|Super)\+|^(Shift\+)?(F\d+|Insert)$/.test(key)) {
    // Huruf biasa tidak akan bisa diketik lagi di terminal.
    error.value = t("Pakai Ctrl, Alt, Super, Insert, atau F1–F12.", "Use Ctrl, Alt, Super, Insert or F1–F12.");
  } else if (props.taken.includes(key)) {
    error.value = t(`${key} sudah dipakai.`, `${key} is already in use.`);
  } else {
    model.value = key;
    recording.value = false;
  }
}
</script>

<template>
  <div class="grid gap-1.5">
    <!-- focus(): WebKit tidak memfokuskan tombol saat diklik. -->
    <Button
      :id="id"
      type="button"
      variant="outline"
      class="w-full justify-start font-mono"
      :class="recording ? 'border-primary' : ''"
      @click="(e: MouseEvent) => { (e.currentTarget as HTMLElement).focus(); start(); }"
      @keydown="onKey"
      @blur="recording = false"
    >
      {{ recording ? t("Tekan kombinasi tombol…", "Press a key combination…") : model || t("Nonaktif", "Off") }}
    </Button>
    <p v-if="recording" class="text-xs" :class="error ? 'text-destructive' : 'text-muted-foreground'">
      {{ error || t("Esc = batal, Backspace = nonaktifkan.", "Esc = cancel, Backspace = turn off.") }}
    </p>
  </div>
</template>
