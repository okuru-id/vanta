<script setup lang="ts">
// Kunci API disimpan di tabel rahasia Vanta dan tidak pernah dibaca kembali ke halaman.
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import PasswordInput from "@/components/PasswordInput.vue";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { t } from "@/lib/i18n";

const props = defineProps<{ provider: string; label: string; saved: boolean }>();
const emit = defineEmits<{ changed: [] }>();
const value = ref("");
async function store(action: "write" | "delete") {
  try {
    await invoke("vault_value", { id: `video-${props.provider}`, action, value: action === "write" ? value.value.trim() : null });
    value.value = "";
    emit("changed");
  } catch (e) {
    toast.error(String(e));
  }
}
</script>

<template>
  <Field class="gap-1.5">
    <FieldLabel :for="`video-key-${provider}`">{{ label }}</FieldLabel>
    <form class="flex min-w-0 gap-2" @submit.prevent="value.trim() && store('write')">
      <PasswordInput :id="`video-key-${provider}`" v-model="value" class="min-w-0 flex-1" autocomplete="off"
        :placeholder="saved ? t('Tersimpan. Isi untuk mengganti', 'Saved. Type to replace') : ''" />
      <Button v-if="value.trim() || !saved" type="submit" variant="outline" :disabled="!value.trim()">{{ t("Simpan", "Save") }}</Button>
      <Button v-else type="button" variant="outline" @click="store('delete')">{{ t("Hapus", "Delete") }}</Button>
    </form>
  </Field>
</template>
