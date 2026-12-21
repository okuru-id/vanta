<script setup lang="ts">
import { onDeactivated, onUnmounted, ref, shallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import { Input } from "@/components/ui/input";
import { t } from "@/lib/i18n";
import type { Point, StudioImage } from "@/lib/studio";
import { imageBatchLimit, imageTypes, readImage, type ImportedImage } from "@/lib/studioMedia";
import { transferFiles } from "@/lib/studioDrop";

const props = defineProps<{
  store: (images: ImportedImage[], current: () => boolean) => Promise<StudioImage[] | undefined>;
  canEdit: () => boolean;
  selection: string[];
}>();
const emit = defineEmits<{ insert: [images: StudioImage[], point?: Point]; fill: [image: StudioImage]; paste: [] }>();
const input = shallowRef<InstanceType<typeof Input>>();
const inputKey = ref(0);
const replace = ref(false);
const busy = ref(false);
let pickerSelection: string[] | undefined;
let generation = 0;
onDeactivated(() => generation++);
onUnmounted(() => generation++);

function browse(fill = false) {
  if (busy.value || !props.canEdit()) return;
  pickerSelection = props.selection;
  replace.value = fill;
  const field = input.value!.$el as HTMLInputElement;
  field.multiple = !fill;
  field.click();
}
function picked(event: Event) {
  const files = [...((event.target as HTMLInputElement).files ?? [])];
  // The shared Input uses v-model. Recreate the file field so it never tries
  // to assign a previous file path and choosing the same file fires change.
  inputKey.value++;
  if (files.length && (!pickerSelection || pickerSelection === props.selection)) void add(files, undefined, replace.value);
  pickerSelection = undefined;
}

// Only native drag/drop supplies paths. Clipboard text never grants file access.
async function readPath(path: string) {
  const name = path.split(/[\\/]/).pop()!;
  if (!/\.(png|jpe?g|webp|svg)$/i.test(name)) throw new Error("invalid");
  const bytes = await invoke<ArrayBuffer>("agent_read_file", { path });
  return new File([bytes], name);
}
async function add(files: (File | string)[], point?: Point, fill = false, icon = false) {
  if (busy.value || !props.canEdit() || !files.length) return;
  if (files.length > imageBatchLimit) {
    toast.error(t(`Maksimal ${imageBatchLimit} gambar sekaligus.`, `Limit: ${imageBatchLimit} images at a time.`));
    return;
  }
  const selection = props.selection, ticket = generation;
  const current = () => ticket === generation && props.canEdit() && (point != null || props.selection === selection);
  busy.value = true;
  let saving = false;
  try {
    const batch: ImportedImage[] = [];
    for (const file of files) {
      batch.push(await readImage(typeof file === "string" ? await readPath(file) : file, icon));
      if (!current()) return;
    }
    saving = true;
    const images = await props.store(batch, current);
    if (!images) return;
    if (fill) emit("fill", images[0]);
    else emit("insert", images, point);
  } catch (error) {
    if (ticket !== generation) return;
    const reason = error instanceof Error ? error.message : error;
    if (saving) toast.error(t("Gagal menyimpan aset gambar.", "Could not save image assets."));
    else if (reason === "too_large" || reason === "file too large") toast.error(t("Maksimal 10 MiB per gambar.", "Maximum 10 MiB per image."));
    else if (reason === "dimensions") toast.error(t("Gambar melebihi 40 MP atau 16.384 px per sisi.", "Image exceeds 40 MP or 16,384 px per side."));
    else toast.error(t("Gambar tidak dapat dibaca. Pilih PNG, JPG, WebP, atau SVG.", "Cannot read image. Choose PNG, JPG, WebP, or SVG."));
  } finally {
    busy.value = false;
  }
}

async function paste(event: ClipboardEvent) {
  const data = event.clipboardData;
  const files = transferFiles(data);
  const text = data?.getData("text/plain")?.trim();
  const svg = data?.getData("image/svg+xml") || (text && /^(?:<\?xml[^>]*>\s*)?<svg[\s>]/i.test(text) ? text : "");
  event.preventDefault();
  if (svg) return add([new File([svg], "Clipboard.svg")]);
  if (files.length) return add(files);
  if (!text && navigator.clipboard?.read) {
    const ticket = generation, selection = props.selection;
    const current = () => ticket === generation && selection === props.selection && props.canEdit();
    try {
      for (const item of await navigator.clipboard.read()) {
        const type = item.types.find(type => type.startsWith("image/"));
        if (!type) continue;
        const blob = await item.getType(type);
        if (current()) return add([new File([blob], "Clipboard", { type })]);
        return;
      }
    } catch { /* Fall back to Studio's local clipboard. */ }
    if (!current()) return;
  }
  emit("paste");
}
defineExpose({ browse, add, paste, busy });
</script>

<template>
  <Input :key="inputKey" ref="input" type="file" class="hidden" :accept="imageTypes" :multiple="!replace" tabindex="-1"
    :aria-label="t('Pilih gambar', 'Choose images')" @change="picked" />
</template>
