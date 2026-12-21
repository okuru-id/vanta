<script setup lang="ts">
import { computed } from "vue";
import { Component, Diamond, DiamondPlus, LocateFixed, Plus, RotateCcw, Unlink } from "@lucide/vue";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { Textarea } from "@/components/ui/textarea";
import { t } from "@/lib/i18n";
import type { Layer } from "@/lib/studio";
import type { MainComponent } from "@/lib/studioLibrary";
import StudioSelect from "./StudioSelect.vue";

const props = defineProps<{ item: Layer; mains: MainComponent[]; texts: Layer[] }>();
const emit = defineEmits<{
  addVariant: [];
  insert: [main: MainComponent];
  detach: [];
  locate: [main: MainComponent];
  patch: [change: Partial<Layer>, merge?: boolean];
}>();
const main = computed(() => props.mains.find(m => m.root.id === (props.item.instance?.mainId ?? props.item.id)));
const variants = computed(() => props.mains
  .filter(m => m.root.component.family === (main.value?.root ?? props.item).component?.family)
  .map(m => [m.root.id, m.root.component.variant] as const));
const overridden = computed(() => !!(props.item.instance?.overrides?.length || props.item.instance?.texts));

function rename(event: Event) {
  const field = event.target as HTMLInputElement;
  const name = field.value.trim();
  const component = props.item.component!;
  if (!name || variants.value.some(([id, label]) => id !== props.item.id && label.toLowerCase() === name.toLowerCase())) {
    if (name) toast.error(t("Nama varian sudah dipakai.", "Variant name already in use."));
    field.value = component.variant;
    return;
  }
  if (name !== component.variant) emit("patch", { component: { ...component, variant: name } });
}

let editing = false;
function overrideText(item: Layer, event: Event) {
  const instance = props.item.instance!;
  const texts = { ...instance.texts, [item.slot!]: (event.target as HTMLTextAreaElement).value };
  emit("patch", { instance: { ...instance, texts } }, editing);
  editing = true;
}
</script>

<template>
  <FieldGroup v-if="item.component" class="gap-2">
    <div class="flex items-center gap-1 text-xs font-semibold">
      <Component class="size-3.5 shrink-0" /><span class="mr-auto truncate">{{ t("Komponen utama", "Main component") }}</span>
      <Button v-if="main" size="icon-xs" variant="ghost" :aria-label="t('Buat instance', 'Create instance')"
        :title="t('Buat instance', 'Create instance')" @click="emit('insert', main)"><DiamondPlus /></Button>
      <Button size="icon-xs" variant="outline" :title="t('Tambah varian', 'Add variant')"
        :aria-label="t('Tambah varian', 'Add variant')" @click="emit('addVariant')"><Plus /></Button>
    </div>
    <Field class="gap-1">
      <FieldLabel for="studio-variant-name">{{ t("Varian", "Variant") }}</FieldLabel>
      <Input id="studio-variant-name" class="h-8" maxlength="80" :model-value="item.component.variant"
        @change="rename" @keydown.enter="$event.target.blur()" />
    </Field>
    <Separator />
  </FieldGroup>
  <FieldGroup v-else-if="item.instance" class="gap-2">
    <div class="flex items-center gap-1 text-xs">
      <Diamond class="size-3.5 shrink-0" />
      <strong class="mr-auto truncate" :title="main?.root.name">{{ main?.root.name ?? t("Sumber hilang", "Missing main") }}</strong>
      <Button v-if="main" size="icon-xs" variant="ghost" :title="t('Ke komponen utama', 'Go to main component')"
        :aria-label="t('Ke komponen utama', 'Go to main component')" @click="emit('locate', main)"><LocateFixed /></Button>
      <Button v-if="main" size="icon-xs" variant="ghost" :disabled="!overridden" :title="t('Reset perubahan lokal', 'Reset overrides')"
        :aria-label="t('Reset perubahan lokal', 'Reset overrides')" @click="emit('patch', { instance: { mainId: main.root.id } })"><RotateCcw /></Button>
      <Button size="icon-xs" variant="ghost" :title="t('Lepas instance', 'Detach instance')" :aria-label="t('Lepas instance', 'Detach instance')"
        @click="emit('detach')"><Unlink /></Button>
    </div>
    <template v-if="main">
      <Field class="gap-1">
        <FieldLabel for="studio-variant">{{ t("Varian", "Variant") }}</FieldLabel>
        <StudioSelect id="studio-variant" :label="t('Varian', 'Variant')" :value="main.root.id" :options="variants"
          @change="emit('patch', { instance: { ...item.instance, mainId: $event } })" />
      </Field>
      <Field v-for="(child, index) in texts" :key="child.id" class="min-w-0 gap-1">
        <FieldLabel :for="'studio-override-' + child.id">
          <span class="truncate">{{ child.name }}</span>
          <span v-if="texts.length > 1" class="ml-auto text-xs text-muted-foreground tabular-nums">{{ index + 1 }}/{{ texts.length }}</span>
        </FieldLabel>
        <Textarea :id="'studio-override-' + child.id" :model-value="child.text" class="min-h-12"
          @focus="editing = false" @input="overrideText(child, $event)" />
      </Field>
    </template>
    <p v-else class="text-xs leading-relaxed text-muted-foreground">
      {{ t("Lepas instance untuk mengedit layer yang tersimpan.", "Detach to edit the preserved layers.") }}
    </p>
    <Separator />
  </FieldGroup>
</template>
