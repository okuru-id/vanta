<script setup lang="ts">
// Daftar langkah kerja AI: yang selesai, yang sedang berjalan beserta isinya, dan yang menunggu.
import { ref } from "vue";
import { useIntervalFn } from "@vueuse/core";
import { Check, Circle, LoaderCircle, X } from "@lucide/vue";
import { t } from "@/lib/i18n";
import type { Step } from "@/lib/video/progress";

defineProps<{ steps: Step[] }>();
const now = ref(Date.now());
useIntervalFn(() => { now.value = Date.now(); }, 1000);
function length(step: Step) {
  const s = Math.max(0, Math.round((step.state === "run" ? now.value - step.from : step.took) / 1000));
  return s < 60 ? t(`${s} dtk`, `${s}s`) : t(`${Math.floor(s / 60)} mnt ${s % 60} dtk`, `${Math.floor(s / 60)}m ${s % 60}s`);
}
const STATES = { wait: t("menunggu", "waiting"), run: t("sedang berjalan", "in progress"), done: t("selesai", "done"), fail: t("gagal", "failed") };
</script>

<template>
  <ol class="grid grid-cols-1 gap-2 rounded-md border p-3 text-sm" :aria-label="t('Proses AI', 'AI progress')">
    <li v-for="step in steps" :key="step.id" class="flex min-w-0 gap-2" :class="{ 'text-muted-foreground': step.state === 'wait' || step.state === 'done' }" :aria-current="step.state === 'run' ? 'step' : undefined">
      <span class="flex h-5 shrink-0 items-center [&_svg]:size-4" aria-hidden="true">
        <LoaderCircle v-if="step.state === 'run'" class="animate-spin text-primary" /><Check v-else-if="step.state === 'done'" />
        <X v-else-if="step.state === 'fail'" class="text-destructive" /><Circle v-else class="opacity-50" />
      </span>
      <div class="min-w-0 flex-1">
        <div class="flex justify-between gap-2">
          <span :class="{ 'font-medium': step.state === 'run' }">{{ step.label }}<span class="sr-only">, {{ STATES[step.state] }}</span></span>
          <span v-if="step.state !== 'wait'" class="shrink-0 text-xs leading-5 text-muted-foreground tabular-nums">{{ length(step) }}</span>
        </div>
        <p v-if="step.detail || step.state === 'run'" class="text-xs wrap-anywhere" :class="step.state === 'fail' ? 'text-destructive' : 'line-clamp-3 min-h-8 text-muted-foreground'">{{ step.detail }}</p>
      </div>
    </li>
  </ol>
</template>
