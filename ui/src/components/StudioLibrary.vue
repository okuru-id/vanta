<script setup lang="ts">
import { computed, ref } from "vue";
import { Check, Ellipsis, ImagePlus, LocateFixed, Pencil, Plus, RefreshCw, Shapes, Trash2 } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { t } from "@/lib/i18n";
import type { Layer, StudioImage, StudioStyle } from "@/lib/studio";
import { useImageSource } from "@/lib/studioAssets";
import { canApplyStyle, type MainComponent } from "@/lib/studioLibrary";
import { fillPaint } from "@/lib/studioStyle";
import { FONTS } from "@/lib/theme";
import StudioComponentPreview from "./StudioComponentPreview.vue";

const props = defineProps<{ mains: MainComponent[]; styles: StudioStyle[]; selection: Layer[]; canCreate: boolean; images: StudioImage[] }>();
const emit = defineEmits<{
  icons: [];
  browse: [];
  image: [image: StudioImage];
  create: [];
  insert: [main: MainComponent];
  locate: [main: MainComponent];
  apply: [style: StudioStyle];
  createStyle: [kind: StudioStyle["kind"]];
  edit: [style: StudioStyle, action: "rename" | "delete" | "update"];
}>();

const query = ref("");
const source = useImageSource();
const filter = computed(() => query.value.trim().toLowerCase());
const media = computed(() => props.images.filter(image => image.name.toLowerCase().includes(filter.value)));
const active = computed(() => props.selection.length === 1 ? props.selection[0] : undefined);
const components = computed(() => props.mains.filter(({ root }) =>
  (root.name + " " + root.component.variant).toLowerCase().includes(filter.value)));
const sections = computed(() => (["color", "typography"] as const).map(kind => ({
  kind,
  title: kind === "color" ? t("Gaya warna", "Color styles") : t("Gaya teks", "Text styles"),
  create: kind === "color" ? t("Buat gaya warna", "Create color style") : t("Buat gaya teks", "Create text style"),
  hint: kind === "color" ? t("Pilih layer berwarna.", "Select a layer with a fill.") : t("Pilih satu layer teks.", "Select a text layer."),
  canSave: canApplyStyle(active.value, kind) && (kind !== "color" || active.value?.fill !== "transparent"),
  canUse: props.selection.length > 0 && props.selection.every(item => canApplyStyle(item, kind)),
  items: props.styles.filter(style => style.kind === kind && style.name.toLowerCase().includes(filter.value)),
})));
function linked(style: StudioStyle) {
  return props.selection.length > 0 && props.selection.every(item =>
    (style.kind === "color" ? item.colorStyleId : item.textStyleId) === style.id);
}
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-1 overflow-y-auto px-2 pb-3 text-xs">
    <Input v-model="query" type="search" class="mb-1 h-8" :placeholder="t('Cari di pustaka', 'Search library')"
      :aria-label="t('Cari di pustaka', 'Search library')" />
    <div class="flex gap-1">
      <Button size="xs" variant="outline" class="min-w-0 flex-1" @click="emit('icons')"><Shapes data-icon="inline-start" />Lucide</Button>
      <Button size="xs" variant="outline" class="min-w-0 flex-1" @click="emit('browse')"><ImagePlus data-icon="inline-start" />{{ t("Impor", "Import") }}</Button>
    </div>
    <template v-if="media.length">
      <h3 class="mt-2 px-1 font-semibold">{{ t("Gambar proyek", "Project images") }}</h3>
      <div class="grid grid-cols-[repeat(auto-fill,minmax(40px,1fr))] gap-1">
        <Button v-for="image in media" :key="image.assetId" variant="outline" class="h-11 min-w-0 p-1" :title="image.name"
          :aria-label="t('Sisipkan ', 'Insert ') + image.name"
          @click="emit('image', { ...image, mode: image.format === 'svg' ? 'fit' : 'cover', crop: undefined })">
          <img :src="source(image)" alt="" class="size-full object-contain" draggable="false" />
        </Button>
      </div>
    </template>
    <Separator class="my-1.5" />
    <template v-if="!filter || components.length">
      <div class="flex items-center justify-between gap-1 pl-1">
        <h3 class="truncate font-semibold">{{ t("Komponen", "Components") }}</h3>
        <Button variant="ghost" size="icon-xs" :disabled="!canCreate" :title="t('Buat komponen', 'Create component')"
          :aria-label="t('Buat komponen', 'Create component')" @click="emit('create')"><Plus /></Button>
      </div>
      <p v-if="!components.length" class="px-1 leading-relaxed text-muted-foreground">
        {{ t("Pilih layer, lalu klik + untuk membuat komponen.", "Select layers and click + to create a component.") }}
      </p>
      <div v-for="main in components" :key="main.root.id" class="flex items-center gap-0.5">
        <Button variant="ghost" size="xs" class="h-12 min-w-0 flex-1 justify-start gap-2 px-1"
          :title="main.root.name + ' · ' + main.root.component.variant"
          :aria-label="t('Sisipkan instance ', 'Insert instance ') + main.root.name + ' · ' + main.root.component.variant"
          @click="emit('insert', main)">
          <StudioComponentPreview :main="main" />
          <span class="flex min-w-0 flex-col gap-0.5 text-left">
            <span class="truncate">{{ main.root.name }}</span>
            <span class="truncate text-[11px] text-muted-foreground">{{ main.root.component.variant }}</span>
          </span>
        </Button>
        <Button variant="ghost" size="icon-xs" :title="t('Ke komponen utama', 'Go to main component')"
          :aria-label="t('Temukan ', 'Locate ') + main.root.name + ' · ' + main.root.component.variant" @click="emit('locate', main)">
          <LocateFixed />
        </Button>
      </div>
    </template>
    <template v-for="section in sections" :key="section.kind">
      <template v-if="!filter || section.items.length">
        <Separator v-if="!filter" class="my-2" />
        <div class="flex items-center justify-between gap-1 pl-1">
          <h3 class="truncate font-semibold">{{ section.title }}</h3>
          <Button variant="ghost" size="icon-xs" :disabled="!section.canSave" :title="section.create" :aria-label="section.create"
            @click="emit('createStyle', section.kind)"><Plus /></Button>
        </div>
        <p v-if="!section.items.length" class="px-1 leading-relaxed text-muted-foreground">{{ section.hint }}</p>
        <div v-for="style in section.items" :key="style.id" class="flex items-center gap-0.5">
          <Button variant="ghost" size="xs" class="h-9 min-w-0 flex-1 justify-start gap-2 px-1" :disabled="!section.canUse"
            :title="style.name" :aria-label="t('Terapkan ', 'Apply ') + style.name" @click="emit('apply', style)">
            <span v-if="style.kind === 'color'" class="size-6 shrink-0 rounded-md border" :style="{ background: fillPaint(style.value) }" />
            <span v-else aria-hidden="true" class="w-6 shrink-0 text-base" :style="{
              fontFamily: style.value.fontFamily && FONTS[style.value.fontFamily]?.family, fontWeight: style.value.fontWeight ?? 400,
              fontStyle: style.value.italic ? 'italic' : 'normal',
            }">Aa</span>
            <span class="flex min-w-0 flex-1 flex-col text-left">
              <span class="truncate">{{ style.name }}</span>
              <span class="truncate text-[10px] text-muted-foreground tabular-nums">
                {{ style.kind === 'color' ? style.value.gradient?.type ?? style.value.fill.toUpperCase()
                  : style.value.fontSize + ' px · ' + (style.value.fontWeight ?? 400) }}
              </span>
            </span>
            <Check v-if="linked(style)" data-icon="inline-end" />
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="ghost" size="icon-xs" :aria-label="t('Opsi gaya ', 'Style options ') + style.name"><Ellipsis /></Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              <DropdownMenuGroup>
                <DropdownMenuItem @select="emit('edit', style, 'rename')"><Pencil />{{ t("Ubah nama", "Rename") }}</DropdownMenuItem>
                <DropdownMenuItem :disabled="!section.canSave" @select="emit('edit', style, 'update')">
                  <RefreshCw />{{ t("Perbarui dari pilihan", "Update from selection") }}
                </DropdownMenuItem>
              </DropdownMenuGroup>
              <DropdownMenuSeparator />
              <DropdownMenuGroup>
                <DropdownMenuItem variant="destructive" @select="emit('edit', style, 'delete')"><Trash2 />{{ t("Hapus gaya", "Delete style") }}</DropdownMenuItem>
              </DropdownMenuGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </template>
    </template>
    <p v-if="filter && !media.length && !components.length && !sections.some(s => s.items.length)" class="px-1 text-muted-foreground">
      {{ t("Tidak ada hasil.", "No results.") }}
    </p>
  </div>
</template>
