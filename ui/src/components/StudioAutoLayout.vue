<script setup lang="ts">
import { computed } from "vue";
import {
  AlignHorizontalJustifyCenter, AlignHorizontalJustifyEnd, AlignHorizontalJustifyStart, AlignHorizontalSpaceBetween,
  AlignVerticalJustifyCenter, AlignVerticalJustifyEnd, AlignVerticalJustifyStart, AlignVerticalSpaceBetween,
  ArrowDown, ArrowRight,
} from "@lucide/vue";
import { Field, FieldLabel } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { t } from "@/lib/i18n";
import type { AutoLayout, Layer } from "@/lib/studio";
import StudioNumberField from "./StudioNumberField.vue";

const props = defineProps<{ item: Layer; flow: AutoLayout }>();
const emit = defineEmits<{ patch: [change: Partial<Layer>] }>();
const row = computed(() => props.flow.direction === "x");
const hugsMain = computed(() => (row.value ? props.item.widthMode : props.item.heightMode) === "hug");
const horizontal = computed(() => [
  ["start", AlignHorizontalJustifyStart, t("Kiri", "Left")],
  ["center", AlignHorizontalJustifyCenter, t("Tengah horizontal", "Center horizontally")],
  ["end", AlignHorizontalJustifyEnd, t("Kanan", "Right")],
] as const);
const vertical = computed(() => [
  ["start", AlignVerticalJustifyStart, t("Atas", "Top")],
  ["center", AlignVerticalJustifyCenter, t("Tengah vertikal", "Center vertically")],
  ["end", AlignVerticalJustifyEnd, t("Bawah", "Bottom")],
] as const);

function update(change: Partial<AutoLayout>) {
  const flow = { ...props.flow, ...change };
  if (flow.wrap && (flow.direction === "x" ? props.item.widthMode : props.item.heightMode) === "hug") flow.wrap = false;
  emit("patch", { autoLayout: flow });
}
</script>

<template>
  <div class="grid grid-cols-2 items-center gap-2">
    <ToggleGroup type="single" variant="outline" size="sm" class="w-full" :aria-label="t('Arah', 'Direction')"
      :model-value="flow.direction" @update:model-value="v => (v === 'x' || v === 'y') && update({ direction: v })">
      <ToggleGroupItem value="x" class="flex-1" title="Horizontal" aria-label="Horizontal"><ArrowRight /></ToggleGroupItem>
      <ToggleGroupItem value="y" class="flex-1" :title="t('Vertikal', 'Vertical')" :aria-label="t('Vertikal', 'Vertical')"><ArrowDown /></ToggleGroupItem>
    </ToggleGroup>
    <Field orientation="horizontal" class="min-w-0 justify-between gap-1" :data-disabled="hugsMain || undefined"
      :title="hugsMain ? t('Pilih ukuran Fixed atau Fill searah susunan untuk mengaktifkan Wrap.', 'Set the main axis to Fixed or Fill to enable Wrap.') : undefined">
      <FieldLabel for="studio-wrap">Wrap</FieldLabel>
      <Switch id="studio-wrap" :model-value="flow.wrap" :disabled="hugsMain" @update:model-value="update({ wrap: $event })" />
    </Field>
  </div>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <span class="text-xs font-medium">{{ t("Susunan", "Packing") }}</span>
    <ToggleGroup type="single" variant="outline" size="sm" :aria-label="t('Susunan', 'Packing')" :model-value="flow.justify"
      @update:model-value="v => (v === 'start' || v === 'center' || v === 'end' || v === 'space-between') && update({ justify: v })">
      <ToggleGroupItem v-for="[val, icon, label] in (row ? horizontal : vertical)" :key="val" :value="val" class="px-1.5"
        :title="label" :aria-label="label"><component :is="icon" /></ToggleGroupItem>
      <ToggleGroupItem value="space-between" class="px-1.5" :title="t('Jarak merata', 'Space between')" :aria-label="t('Jarak merata', 'Space between')">
        <AlignHorizontalSpaceBetween v-if="row" /><AlignVerticalSpaceBetween v-else />
      </ToggleGroupItem>
    </ToggleGroup>
  </div>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <span class="text-xs font-medium">{{ t("Perataan", "Alignment") }}</span>
    <ToggleGroup type="single" variant="outline" size="sm" :aria-label="t('Perataan', 'Alignment')" :model-value="flow.align"
      @update:model-value="v => (v === 'start' || v === 'center' || v === 'end') && update({ align: v })">
      <ToggleGroupItem v-for="[val, icon, label] in (row ? vertical : horizontal)" :key="val" :value="val"
        :title="label" :aria-label="label"><component :is="icon" /></ToggleGroupItem>
    </ToggleGroup>
  </div>
  <div class="grid grid-cols-3 gap-2">
    <StudioNumberField id="studio-gap" :label="t('Jarak', 'Gap')" :value="flow.gap" @change="update({ gap: $event })" />
    <StudioNumberField id="studio-padding-x" label="Pad X" :title="t('Padding horizontal', 'Horizontal padding')"
      :value="flow.paddingX" @change="update({ paddingX: $event })" />
    <StudioNumberField id="studio-padding-y" label="Pad Y" :title="t('Padding vertikal', 'Vertical padding')"
      :value="flow.paddingY" @change="update({ paddingY: $event })" />
  </div>
</template>
