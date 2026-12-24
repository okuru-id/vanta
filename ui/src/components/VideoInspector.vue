<script setup lang="ts">
// Properti satu adegan. Objek proyek yang sama disunting langsung; perubahan tersimpan lewat useDb.
import { computed } from "vue";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { t } from "@/lib/i18n";
import { BATAS, JENIS, jumlahKata, type Hasil, type Naskah } from "@/lib/video/skema.js";

const props = defineProps<{ script: Naskah; selected: number; checked: Hasil; blank: boolean }>();
const emit = defineEmits<{ edit: [key: string] }>();
const NAMES: Record<string, string> = {
  judul: "Judul", judul1: "Judul baris 1", judul2: "Judul baris 2", narasi1: "Narasi 1", narasi2: "Narasi 2",
  istilah: "Istilah kunci", ringkas: "Kesimpulan", mitos: "Mitos", fakta: "Fakta", ikon: "Ikon",
  besar: "Teks besar", arti: "Artinya", sebab: "Sebab", pertanyaan: "Pertanyaan", jawaban: "Nomor jawaban benar",
  lokasi: "Keterangan lokasi", tempat: "Tempat", cahaya: "Cahaya", cuaca: "Cuaca",
};
const label = (key: string) => NAMES[key] || key.replace(/^(\w)(\D*)(.)$/, (_, a, b, n) => `${a.toUpperCase()}${b} ${n}`);
const scene = computed(() => props.script.adegan[props.selected]);
const fields = computed(() => JENIS[scene.value.jenis].kolom);
// Naskah yang belum diisi bukan kesalahan.
const notes = computed(() => props.blank ? [] : [...props.checked.fatal, ...props.checked.masalah].flatMap(note => {
  const [, at, key, rest] = /^adegan(\d+)\.(\w+) (.*)$/.exec(note) ?? [];
  if (at) return Number(at) === props.selected + 1 ? [`${label(key)} ${rest}`] : [];
  return [note];
}));
function limit(key: string) {
  const field = fields.value[key], value = String(scene.value[key]);
  if (field.jenis === "teks") return { text: `${value.length}/${field.maks}`, bad: !props.blank && !value || value.length > field.maks! };
  if (field.jenis !== "narasi") return;
  const words = jumlahKata(value);
  return { text: t(`${words}/${BATAS.kataKalimatMaks} kata`, `${words}/${BATAS.kataKalimatMaks} words`), bad: !props.blank && words < BATAS.kataKalimatMin || words > BATAS.kataKalimatMaks };
}
function edit(key: string, value: string | number) {
  const field = fields.value[key];
  scene.value[key] = field.jenis === "angka" ? Math.max(field.min!, Math.min(field.maks!, Number(value) || 0)) : String(value).replace(/\n/g, " ");
}
</script>

<template>
  <div class="grid grid-cols-1 gap-3">
    <ul v-if="notes.length" class="list-disc space-y-0.5 pl-5 text-xs text-destructive"><li v-for="n in notes" :key="n">{{ n }}</li></ul>
    <Field v-for="(field, key) in fields" :key="`${selected}-${key}`" class="gap-1.5" @focusin="emit('edit', String(key))">
      <FieldLabel :for="`video-field-${key}`" class="justify-between">
        {{ label(String(key)) }}
        <span v-if="limit(String(key))" class="text-xs font-normal tabular-nums" :class="limit(String(key))!.bad ? 'text-destructive' : 'text-muted-foreground'">{{ limit(String(key))!.text }}</span>
      </FieldLabel>
      <Textarea v-if="field.jenis === 'narasi'" :id="`video-field-${key}`" rows="2" class="min-h-0 resize-none"
        :model-value="String(scene[key])" @update:model-value="edit(String(key), $event)" />
      <Select v-else-if="field.jenis === 'pilih'" :model-value="String(scene[key])" @update:model-value="edit(String(key), String($event))">
        <SelectTrigger :id="`video-field-${key}`" class="w-full"><SelectValue /></SelectTrigger>
        <SelectContent><SelectItem v-for="(option, id) in field.daftar" :key="id" :value="String(id)">{{ option.nama }}</SelectItem></SelectContent>
      </Select>
      <Input v-else :id="`video-field-${key}`" :type="field.jenis === 'angka' ? 'number' : 'text'" :min="field.min" :max="field.jenis === 'angka' ? field.maks : undefined"
        :model-value="scene[key]" @update:model-value="edit(String(key), $event)" />
    </Field>
    <p class="text-xs text-muted-foreground">
      {{ t(`Seluruh naskah ${checked.kata} kata. Periksa faktanya sebelum merender.`, `The whole script has ${checked.kata} words. Check the facts before rendering.`) }}
    </p>
  </div>
</template>
