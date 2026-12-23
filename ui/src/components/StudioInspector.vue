<script setup lang="ts">
import { isShape } from '@/lib/studioStyle';
import { computed } from "vue";
import { createReusableTemplate } from "@vueuse/core";
import {
  AlignCenterHorizontal, AlignCenterVertical, AlignEndHorizontal, AlignEndVertical, AlignHorizontalSpaceBetween,
  AlignStartHorizontal, AlignStartVertical, AlignVerticalSpaceBetween, ArrowDown, ArrowUp, CodeXml, Copy, Group, ImageDown, RotateCw, SquareRoundCorner,
  Rows3, Trash2, Ungroup,
} from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuShortcut, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { angle, canFill, type Axis, type Box, type Layer, type SizeMode, type StudioStyle } from "@/lib/studio";
import { framePresets as presets } from "@/lib/studioShapes";
import type { ImageFormat } from "@/lib/studioExport";
import { pngSize } from "@/lib/studioScreenshot";
import { t } from "@/lib/i18n";
import StudioAppearance from "./StudioAppearance.vue";
import StudioAutoLayout from "./StudioAutoLayout.vue";
import StudioImageFill from "./StudioImageFill.vue";
import StudioNumberField from "./StudioNumberField.vue";
import StudioSelect from "./StudioSelect.vue";

const props = defineProps<{ active?: Layer; parent?: Layer; count: number; canGroup: boolean; inFlow: boolean; styles: StudioStyle[]; exportArea?: Box; exporting: boolean }>();
const emit = defineEmits<{
  patch: [change: Partial<Layer>, merge?: boolean];
  createStyle: [kind: StudioStyle["kind"]];
  toggleLayout: [];
  frame: [name: string, width: number, height: number];
  arrange: [axis: Axis, mode: 0 | .5 | 1 | "space"];
  reorder: [step: 1 | -1];
  group: [];
  ungroup: [];
  duplicate: [];
  code: [];
  export: [format: ImageFormat, scale?: number];
  image: [];
  icon: [];
  remove: [];
}>();
const pngScales = computed(() => props.exportArea ? [1, 2, 3, 4].map(scale => ({ scale, ...pngSize(props.exportArea!, scale) })) : []);
const [DefineAlign, AlignTools] = createReusableTemplate();
const tools = computed(() => [
  ["x", 0, AlignStartVertical, t("Rata kiri", "Align left")],
  ["x", .5, AlignCenterVertical, t("Tengah horizontal", "Align horizontal centers")],
  ["x", 1, AlignEndVertical, t("Rata kanan", "Align right")],
  ["x", "space", AlignHorizontalSpaceBetween, t("Jarak horizontal merata", "Distribute horizontal spacing")],
  ["y", 0, AlignStartHorizontal, t("Rata atas", "Align top")],
  ["y", .5, AlignCenterHorizontal, t("Tengah vertikal", "Align vertical centers")],
  ["y", 1, AlignEndHorizontal, t("Rata bawah", "Align bottom")],
  ["y", "space", AlignVerticalSpaceBetween, t("Jarak vertikal merata", "Distribute vertical spacing")],
] as const);
const dimensions = computed(() => (["x", "y"] as const).map(axis => {
  const options: [SizeMode, string][] = [["fixed", "Fixed"]];
  if (props.active?.autoLayout || props.active?.kind === "text") options.push(["hug", "Hug"]);
  if (canFill(props.parent, axis) && (props.active?.kind !== "group" || props.active.autoLayout)) options.push(["fill", "Fill"]);
  return {
    axis, options, size: axis === "x" ? "width" as const : "height" as const,
    mode: axis === "x" ? "widthMode" as const : "heightMode" as const,
    label: axis === "x" ? t("Lebar", "Width") : t("Tinggi", "Height"),
  };
}));
function setMode(axis: Axis, mode: SizeMode) {
  const flow = props.active?.autoLayout;
  const change: Partial<Layer> = axis === "x" ? { widthMode: mode } : { heightMode: mode };
  if (mode === "hug" && flow?.direction === axis && flow.wrap) change.autoLayout = { ...flow, wrap: false };
  emit("patch", change);
}
</script>

<template>
  <DefineAlign>
    <div role="group" :aria-label="active ? t('Ratakan ke wadah', 'Align to container') : t('Perataan dan jarak', 'Alignment and spacing')"
      class="flex flex-wrap justify-between gap-1">
      <Button v-for="[axis, mode, icon, label] in tools.filter(tool => count > 1 || tool[1] !== 'space')" :key="label" variant="ghost" size="icon-sm"
        :title="label" :aria-label="label" :disabled="mode === 'space' && count < 3" @click="emit('arrange', axis, mode)"><component :is="icon" /></Button>
    </div>
  </DefineAlign>
  <aside :key="active?.id" class="inspector min-h-0 min-w-0 overflow-y-auto">
    <div v-if="!count" class="flex flex-col gap-2 p-3">
      <h3 class="mb-1 text-xs font-semibold">{{ t("Tambah frame", "Add frame") }}</h3>
      <Button v-for="[name, w, h, icon] in presets" :key="name" variant="outline" size="sm"
        class="w-full justify-start" @click="emit('frame', name, w, h)">
        <component :is="icon" data-icon="inline-start" />{{ name }}
        <span class="ml-auto text-[11px] text-muted-foreground tabular-nums">{{ w }} × {{ h }}</span>
      </Button>
      <Separator class="my-2" />
      <p class="text-xs leading-relaxed text-muted-foreground">
        {{ t("Seret untuk memilih. Tahan Shift untuk menambah pilihan. Tahan Spasi sambil menyeret untuk menggeser kanvas.",
          "Drag to select. Shift-click to extend the selection. Hold Space and drag to pan.") }}
      </p>
    </div>
    <div v-else class="flex flex-col gap-3 p-3">
      <div class="flex items-center justify-between gap-1">
        <h3 class="truncate text-xs font-semibold">{{ active ? t("Properti", "Properties") : t(`${count} dipilih`, `${count} selected`) }}</h3>
        <div class="flex">
          <Button v-if="active" variant="ghost" size="xs" :aria-label="t('Ekspor kode', 'Export code')" @click="emit('code')">
            <CodeXml data-icon="inline-start" />{{ t("Kode", "Code") }}
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="ghost" size="xs" :aria-label="t('Ekspor gambar', 'Export image')" :disabled="!exportArea || exporting">
                <ImageDown data-icon="inline-start" />{{ t("Ekspor", "Export") }}
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem v-for="{ scale, width, height, valid } in pngScales" :key="scale" :disabled="!valid" @select="emit('export', 'png', scale)">
                PNG {{ scale }}× <DropdownMenuShortcut class="tabular-nums tracking-normal">{{ width }} × {{ height }}</DropdownMenuShortcut>
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem @select="emit('export', 'svg')">SVG <DropdownMenuShortcut class="tracking-normal">{{ t("Vektor", "Vector") }}</DropdownMenuShortcut></DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
          <Button variant="ghost" size="icon-xs" :title="t('Duplikat', 'Duplicate')" @click="emit('duplicate')"><Copy /></Button>
          <Button variant="ghost" size="icon-xs" :title="t('Hapus', 'Delete')" @click="emit('remove')"><Trash2 /></Button>
        </div>
      </div>
      <slot />
      <template v-if="count > 1">
        <template v-if="!inFlow">
          <Separator />
          <h4 class="text-xs font-medium">{{ t("Perataan dan jarak", "Alignment and spacing") }}</h4>
          <AlignTools />
        </template>
        <Button size="sm" variant="outline" :disabled="!canGroup" aria-keyshortcuts="Shift+A" @click="emit('toggleLayout')">
          <Rows3 data-icon="inline-start" />Auto Layout <kbd class="ml-auto text-xs">⇧ A</kbd>
        </Button>
        <Button size="sm" variant="outline" :disabled="!canGroup" @click="emit('group')"><Group data-icon="inline-start" />{{ t("Kelompokkan", "Group") }}</Button>
        <p v-if="!canGroup" class="text-xs text-muted-foreground">{{ t("Pilih layer dalam wadah yang sama.", "Select layers with the same parent.") }}</p>
      </template>
      <AlignTools v-if="active && parent && !inFlow" />
      <FieldGroup v-if="active" class="gap-2.5">
        <Field class="gap-1">
          <FieldLabel for="studio-name">{{ t("Nama layer", "Layer name") }}</FieldLabel>
          <Input id="studio-name" class="h-8" :model-value="active.name" @keydown.enter="$event.target.blur()" @change="emit('patch', { name: $event.target.value.trim() || active.name })" />
        </Field>
        <div class="grid grid-cols-2 gap-2">
          <StudioNumberField v-for="{ axis } in dimensions" :id="'studio-' + axis" :key="axis" :label="axis.toUpperCase()" :symbol="axis.toUpperCase()"
            :disabled="inFlow" :min="-100000" :value="active[axis]" @change="emit('patch', { [axis]: $event })" />
          <StudioNumberField v-for="{ axis, size, mode, label, options } in dimensions" :id="'studio-' + size" :key="size"
            :label="label" :symbol="axis === 'x' ? 'W' : 'H'" :min="1" :value="active[size]" @change="emit('patch', { [size]: $event })">
            <StudioSelect v-if="options.length > 1" :id="'studio-' + size + '-mode'" :label="label + t(' otomatis', ' sizing')"
              :value="active[mode] ?? 'fixed'" :options="options" @change="setMode(axis, $event)" />
          </StudioNumberField>
          <StudioNumberField id="studio-rotation" :label="t('Rotasi °', 'Rotation °')" :symbol="RotateCw" :min="-100000" :value="active.rotation ?? 0"
            @change="emit('patch', { rotation: angle($event) })" />
          <StudioNumberField v-if="active.kind !== 'text' && active.kind !== 'ellipse' && !isShape(active.kind)" id="studio-radius" label="Radius" :symbol="SquareRoundCorner"
            :value="active.radius" @change="emit('patch', { radius: $event })" />
        </div>
        <p v-if="inFlow" class="text-xs leading-relaxed text-muted-foreground">
          {{ t("Auto Layout mengatur X dan Y. Seret layer untuk mengubah urutan.", "Auto Layout sets X and Y. Drag a layer to reorder it.") }}
        </p>
        <StudioImageFill v-if="active.kind !== 'text' && active.kind !== 'group'" :item="active"
          @browse="emit('image')" @icon="emit('icon')" @change="emit('patch', { image: $event })" />
        <template v-if="active.kind === 'frame' || active.kind === 'group'">
          <Separator />
          <Field orientation="horizontal" class="justify-between">
            <FieldLabel for="studio-layout">Auto Layout</FieldLabel>
            <kbd class="text-xs text-muted-foreground">⇧ A</kbd>
            <Switch id="studio-layout" :model-value="!!active.autoLayout" aria-keyshortcuts="Shift+A" @update:model-value="emit('toggleLayout')" />
          </Field>
          <StudioAutoLayout v-if="active.autoLayout" :item="active" :flow="active.autoLayout" @patch="emit('patch', $event)" />
        </template>
        <Button v-if="active.kind === 'group' && !active.instance && !active.component" size="sm" variant="outline" @click="emit('ungroup')">
          <Ungroup data-icon="inline-start" />{{ t("Pisahkan grup", "Ungroup") }}
        </Button>
        <StudioAppearance :item="active" :styles="styles" @create-style="emit('createStyle', $event)" @patch="(change, merge) => emit('patch', change, merge)" />
        <Separator />
        <div class="flex items-center gap-1">
          <span class="mr-auto text-xs font-medium">{{ inFlow ? t("Urutan", "Order") : t("Urutan", "Stacking") }}</span>
          <Button variant="outline" size="icon-sm" :title="inFlow ? t('Lebih awal', 'Move earlier') : t('Majukan', 'Bring forward')"
            @click="emit('reorder', inFlow ? -1 : 1)"><ArrowUp /></Button>
          <Button variant="outline" size="icon-sm" :title="inFlow ? t('Lebih akhir', 'Move later') : t('Mundurkan', 'Send backward')"
            @click="emit('reorder', inFlow ? 1 : -1)"><ArrowDown /></Button>
        </div>
      </FieldGroup>
    </div>
  </aside>
</template>
