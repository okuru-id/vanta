<script setup lang="ts">
// Tulis ulang satu adegan dengan AI menurut catatan pengguna.
import { ImagePlus, LoaderCircle, RefreshCw, X } from "@lucide/vue";
import VideoProgress from "@/components/VideoProgress.vue";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import { t } from "@/lib/i18n";
import type { Step } from "@/lib/video/progress";

const note = defineModel<string>({ required: true });
defineProps<{ scene: number; steps: Step[]; running: boolean; disabled: boolean; canCancel: boolean }>();
const emit = defineEmits<{ rewrite: []; redraw: []; cancel: [] }>();
</script>

<template>
  <div class="grid max-h-[60%] shrink-0 grid-cols-1 gap-2 overflow-y-auto border-t p-3">
    <Field class="gap-1.5">
      <FieldLabel for="video-scene-note">{{ t("Catatan untuk AI", "Note for the AI") }}</FieldLabel>
      <Textarea id="video-scene-note" v-model="note" rows="2" maxlength="500" class="max-h-32 min-h-0" :placeholder="t('Contoh: lebih tegang, ganti rumahnya dengan kapal', 'Example: more tension, use a ship instead of the house')"
        @keydown.ctrl.enter.prevent="disabled || emit('rewrite')" @keydown.meta.enter.prevent="disabled || emit('rewrite')" />
    </Field>
    <div class="flex flex-wrap gap-2">
      <Button type="button" variant="outline" size="sm" :disabled="disabled" @click="emit('rewrite')">
        <LoaderCircle v-if="running" class="animate-spin" /><RefreshCw v-else />{{ t(`Tulis ulang adegan ${scene}`, `Rewrite scene ${scene}`) }}
      </Button>
      <Button v-if="!running" type="button" variant="outline" size="sm" :disabled="disabled" @click="emit('redraw')"><ImagePlus />{{ t("Gambar ulang", "Redraw") }}</Button>
      <Button v-if="running && canCancel" type="button" variant="ghost" size="sm" @click="emit('cancel')"><X />{{ t("Batalkan", "Cancel") }}</Button>
    </div>
    <VideoProgress v-if="steps.length" :steps="steps" />
  </div>
</template>
