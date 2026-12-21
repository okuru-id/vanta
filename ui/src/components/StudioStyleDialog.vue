<script setup lang="ts">
import { computed, onDeactivated, ref, shallowRef } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { t } from "@/lib/i18n";
import type { Layer, StudioStyle } from "@/lib/studio";
import { captureStyle, type StyleEdit } from "@/lib/studioLibrary";

const props = defineProps<{ active?: Layer; styles: StudioStyle[] }>();
const emit = defineEmits<{ save: [edit: StyleEdit, apply: boolean] }>();
type Action = "create" | "rename" | "update" | "delete";
const dialog = shallowRef<{ action: Action; kind: StudioStyle["kind"]; style?: StudioStyle }>();
const name = ref("");
const naming = computed(() => dialog.value?.action === "create" || dialog.value?.action === "rename");
const duplicate = computed(() => props.styles.some(style => style.kind === dialog.value?.kind &&
  style.id !== dialog.value.style?.id && style.name.toLowerCase() === name.value.trim().toLowerCase()));
const titles = computed(() => ({
  create: dialog.value?.kind === "color" ? t("Buat gaya warna", "Create color style") : t("Buat gaya teks", "Create text style"),
  rename: t("Ubah nama gaya", "Rename style"),
  update: t("Perbarui gaya", "Update style"),
  delete: t("Hapus gaya", "Delete style"),
}));

function show(kind: StudioStyle["kind"], action: Action = "create", style?: StudioStyle) {
  name.value = style?.name ?? props.active?.name ?? "";
  dialog.value = { action, kind, style };
}
function submit() {
  if (!dialog.value || (naming.value && (!name.value.trim() || duplicate.value))) return;
  const { kind, style, action } = dialog.value;
  const label = name.value.trim();
  let value: StudioStyle | undefined;
  if (action === "create" || action === "update") {
    if (!props.active) return;
    value = captureStyle(props.active, kind, label, style?.id);
  } else if (action === "rename") value = { ...style!, name: label };
  emit("save", { id: style?.id ?? value!.id, expected: style, value }, action === "create" || action === "update");
  dialog.value = undefined;
}
onDeactivated(() => { dialog.value = undefined; });
defineExpose({ show });
</script>

<template>
  <Dialog :open="!!dialog" @update:open="!$event && (dialog = undefined)">
    <DialogContent v-if="dialog" class="sm:max-w-sm">
      <DialogHeader>
        <DialogTitle>{{ titles[dialog.action] }}</DialogTitle>
        <DialogDescription v-if="dialog.action === 'delete'">
          {{ t(`Hapus “${name}” dari proyek ini? Tampilan layer saat ini akan dipertahankan.`,
            `Delete “${name}” from this project? Layers will keep their current appearance.`) }}
        </DialogDescription>
        <DialogDescription v-else-if="dialog.action === 'update'">
          {{ t(`Gunakan properti pilihan untuk “${name}”? Semua layer yang memakai gaya ini di proyek akan diperbarui.`,
            `Use the selection for “${name}”? This updates every layer using this style in the project.`) }}
        </DialogDescription>
        <DialogDescription v-else>
          {{ t("Gaya ini tersedia di semua file dalam proyek ini.", "Available in every design file in this project.") }}
        </DialogDescription>
      </DialogHeader>
      <form class="flex flex-col gap-4" @submit.prevent="submit">
        <Field v-if="naming" class="gap-1.5" :data-invalid="duplicate || undefined">
          <FieldLabel for="studio-style-name">{{ t("Nama gaya", "Style name") }}</FieldLabel>
          <Input id="studio-style-name" v-model="name" maxlength="100" :aria-invalid="duplicate" @focus="$event.target.select()" />
          <FieldError v-if="duplicate">{{ t("Nama gaya sudah dipakai.", "This style name is already in use.") }}</FieldError>
        </Field>
        <DialogFooter>
          <Button type="button" variant="outline" @click="dialog = undefined">{{ t("Batal", "Cancel") }}</Button>
          <Button v-if="dialog.action === 'delete'" type="submit" variant="destructive">{{ t("Hapus", "Delete") }}</Button>
          <Button v-else type="submit" :disabled="naming && (!name.trim() || duplicate)">{{ t("Simpan", "Save") }}</Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
