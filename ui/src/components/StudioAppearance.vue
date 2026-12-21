<script setup lang="ts">
import { computed } from "vue";
import { ArrowLeftRight, Italic, Plus, TextAlignCenter, TextAlignEnd, TextAlignJustify, TextAlignStart, Underline } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { Toggle } from "@/components/ui/toggle";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { t } from "@/lib/i18n";
import { angle, type Layer, type Shadow, type Stroke, type StudioStyle } from "@/lib/studio";
import { fillPaint } from "@/lib/studioStyle";
import { FONTS } from "@/lib/theme";
import StudioColorField from "./StudioColorField.vue";
import StudioNumberField from "./StudioNumberField.vue";
import StudioSelect from "./StudioSelect.vue";
import StudioStylePicker from "./StudioStylePicker.vue";

const props = defineProps<{ item: Layer; styles: StudioStyle[] }>();
const emit = defineEmits<{ patch: [change: Partial<Layer>, merge?: boolean]; createStyle: [kind: StudioStyle["kind"]] }>();
const fontOptions = computed(() => [
  ["app", t("Font aplikasi", "App font")] as const,
  ...(Object.keys(FONTS) as (keyof typeof FONTS)[]).map(key => {
    const [id, en] = FONTS[key].label;
    return [key, key === "default" ? "DM Sans" : t(id, en)] as const;
  }),
]);
const weights = [
  ["300", "Light"], ["400", "Regular"], ["500", "Medium"], ["600", "SemiBold"],
  ["700", "Bold"], ["800", "ExtraBold"], ["900", "Black"],
] as const;
const textAlign = computed(() => [
  ["left", TextAlignStart, t("Rata kiri", "Align left")],
  ["center", TextAlignCenter, t("Rata tengah", "Align center")],
  ["right", TextAlignEnd, t("Rata kanan", "Align right")],
  ["justify", TextAlignJustify, t("Rata kiri kanan", "Justify")],
] as const);
const fillTypes = [["solid", "Solid"], ["linear", "Linear"], ["radial", "Radial"]] as const;
const strokeTypes = computed(() => [
  ["solid", "Solid"], ["dashed", t("Putus", "Dashed")], ["dotted", t("Titik", "Dotted")],
] as const);
const hasStroke = computed(() => !!props.item.stroke && props.item.stroke.enabled !== false);
const hasShadow = computed(() => !!props.item.shadow && props.item.shadow.enabled !== false);

let editingText = false;
function editText(event: Event) {
  emit("patch", { text: (event.target as HTMLTextAreaElement).value }, editingText);
  editingText = true;
}
function setFill(type: "solid" | "linear" | "radial") {
  emit("patch", { gradient: type === "solid" ? undefined : {
    end: props.item.fill === "#14b8a6" ? "#0369a1" : "#14b8a6", angle: 135, ...props.item.gradient, type,
  } });
}
function setStroke(change: Partial<Stroke>) {
  emit("patch", { stroke: { color: "#0f172a", width: 1, style: "solid", ...props.item.stroke, ...change } });
}
function setShadow(change: Partial<Shadow>) {
  emit("patch", { shadow: { x: 0, y: 4, blur: 12, opacity: 25, color: "#000000", ...props.item.shadow, ...change } });
}
</script>

<template>
  <template v-if="item.kind === 'text'">
    <Separator />
    <div class="flex items-center gap-1">
      <h4 class="mr-auto text-xs font-semibold">{{ t("Tipografi", "Typography") }}</h4>
      <StudioStylePicker :item="item" :styles="styles" kind="typography" @create="emit('createStyle', $event)" @patch="emit('patch', $event)" />
    </div>
    <Textarea id="studio-text" :aria-label="t('Teks', 'Text')" :model-value="item.text" @focus="editingText = false" @input="editText" />
    <StudioSelect id="studio-font" :label="t('Jenis font', 'Font family')" :value="item.fontFamily ?? 'app'" :options="fontOptions"
      @change="emit('patch', { fontFamily: $event === 'app' ? undefined : $event })" />
    <div class="grid grid-cols-2 gap-2">
      <Field class="min-w-0 gap-1">
        <FieldLabel for="studio-weight">{{ t("Ketebalan", "Weight") }}</FieldLabel>
        <StudioSelect id="studio-weight" :label="t('Ketebalan', 'Weight')" :value="String(item.fontWeight ?? 400)" :options="weights"
          @change="emit('patch', { fontWeight: Number($event) })" />
      </Field>
      <StudioNumberField id="studio-fontSize" :label="t('Ukuran', 'Font size')" :value="item.fontSize" :min="1"
        @change="emit('patch', { fontSize: $event })" />
      <StudioNumberField id="studio-line-height" :label="t('Baris %', 'Line height %')" :value="item.lineHeight ?? 125" :min="1"
        @change="emit('patch', { lineHeight: $event })" />
      <StudioNumberField id="studio-letter-spacing" :label="t('Jarak huruf', 'Tracking')" :value="item.letterSpacing ?? 0" :min="-1000"
        @change="emit('patch', { letterSpacing: $event })" />
    </div>
    <div class="flex flex-wrap items-center justify-between gap-1">
      <ToggleGroup type="single" variant="outline" size="sm" :aria-label="t('Perataan teks', 'Text alignment')" :model-value="item.textAlign ?? 'left'"
        @update:model-value="v => (v === 'left' || v === 'center' || v === 'right' || v === 'justify') && emit('patch', { textAlign: v })">
        <ToggleGroupItem v-for="[value, icon, label] in textAlign" :key="value" :value="value" class="px-1.5"
          :title="label" :aria-label="label"><component :is="icon" /></ToggleGroupItem>
      </ToggleGroup>
      <div class="flex gap-1">
        <Toggle size="sm" variant="outline" :model-value="!!item.italic" :aria-label="t('Miring', 'Italic')" :title="t('Miring', 'Italic')"
          @update:model-value="emit('patch', { italic: $event })"><Italic /></Toggle>
        <Toggle size="sm" variant="outline" :model-value="!!item.underline" :aria-label="t('Garis bawah', 'Underline')" :title="t('Garis bawah', 'Underline')"
          @update:model-value="emit('patch', { underline: $event })"><Underline /></Toggle>
      </div>
    </div>
  </template>
  <Separator />
  <div class="flex items-center gap-1">
    <h4 class="mr-auto text-xs font-semibold">{{ t("Warna", "Fill") }}</h4>
    <Button v-if="item.fill === 'transparent'" variant="outline" size="sm" @click="emit('patch', { fill: '#ffffff' })">
      <Plus data-icon="inline-start" />{{ t("Tambah warna", "Add fill") }}
    </Button>
    <div v-else class="w-28">
      <StudioSelect id="studio-fill-type" :label="t('Jenis warna', 'Fill type')" :value="item.gradient?.type ?? 'solid'" :options="fillTypes" @change="setFill" />
    </div>
    <StudioStylePicker :item="item" :styles="styles" kind="color" @create="emit('createStyle', $event)" @patch="emit('patch', $event)" />
  </div>
  <template v-if="item.fill !== 'transparent'">
    <div v-if="item.gradient" class="h-4 rounded-sm border" :style="{ background: fillPaint(item) }" />
    <StudioColorField id="studio-fill" :label="item.gradient ? t('Warna awal', 'Start color') : t('Warna', 'Fill')" :value="item.fill"
      @change="emit('patch', { fill: $event })" />
    <div v-if="item.gradient" class="flex items-center gap-1">
      <StudioColorField id="studio-fill-end" :label="t('Warna akhir', 'End color')" :value="item.gradient.end"
        @change="emit('patch', { gradient: { ...item.gradient, end: $event } })" />
      <Button variant="ghost" size="icon-sm" :title="t('Tukar warna', 'Swap colors')" :aria-label="t('Tukar warna', 'Swap colors')"
        @click="emit('patch', { fill: item.gradient.end, gradient: { ...item.gradient, end: item.fill } })"><ArrowLeftRight /></Button>
    </div>
    <div class="grid grid-cols-2 gap-2">
      <StudioNumberField id="studio-fill-opacity" :label="t('Opasitas %', 'Opacity %')" :value="item.fillOpacity ?? 100" :max="100"
        @change="emit('patch', { fillOpacity: $event })" />
      <StudioNumberField v-if="item.gradient?.type === 'linear'" id="studio-gradient-angle" :label="t('Sudut °', 'Angle °')"
        :value="item.gradient.angle" :min="-100000" @change="emit('patch', { gradient: { ...item.gradient, angle: angle($event) } })" />
    </div>
  </template>
  <Separator />
  <Field orientation="horizontal" class="justify-between">
    <FieldLabel for="studio-stroke">{{ t("Garis tepi", "Stroke") }}</FieldLabel>
    <Switch id="studio-stroke" :model-value="hasStroke" @update:model-value="setStroke({ enabled: $event })" />
  </Field>
  <template v-if="hasStroke && item.stroke">
    <StudioColorField id="studio-stroke-color" :label="t('Warna garis', 'Stroke color')" :value="item.stroke.color" @change="setStroke({ color: $event })" />
    <div class="grid grid-cols-2 gap-2">
      <StudioNumberField id="studio-stroke-width" :label="t('Tebal', 'Weight')" :min="0.1" :value="item.stroke.width" @change="setStroke({ width: $event })" />
      <Field v-if="item.kind !== 'text'" class="min-w-0 gap-1">
        <FieldLabel for="studio-stroke-style">{{ t("Gaya", "Style") }}</FieldLabel>
        <StudioSelect id="studio-stroke-style" :label="t('Gaya garis', 'Stroke style')" :value="item.stroke.style" :options="strokeTypes"
          @change="setStroke({ style: $event })" />
      </Field>
    </div>
  </template>
  <Separator />
  <Field orientation="horizontal" class="justify-between">
    <FieldLabel for="studio-shadow">{{ t("Bayangan", "Drop shadow") }}</FieldLabel>
    <Switch id="studio-shadow" :model-value="hasShadow" @update:model-value="setShadow({ enabled: $event })" />
  </Field>
  <template v-if="hasShadow && item.shadow">
    <StudioColorField id="studio-shadow-color" :label="t('Warna bayangan', 'Shadow color')" :value="item.shadow.color" @change="setShadow({ color: $event })" />
    <div class="grid grid-cols-2 gap-2">
      <StudioNumberField id="studio-shadow-x" label="X" :value="item.shadow.x" :min="-100000" @change="setShadow({ x: $event })" />
      <StudioNumberField id="studio-shadow-y" label="Y" :value="item.shadow.y" :min="-100000" @change="setShadow({ y: $event })" />
      <StudioNumberField id="studio-shadow-blur" label="Blur" :value="item.shadow.blur" @change="setShadow({ blur: $event })" />
      <StudioNumberField id="studio-shadow-opacity" :label="t('Opasitas %', 'Opacity %')" :value="item.shadow.opacity" :max="100"
        @change="setShadow({ opacity: $event })" />
    </div>
  </template>
</template>
