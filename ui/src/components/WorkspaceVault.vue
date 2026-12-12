<script setup lang="ts">
import PaginatedList from "@/components/PaginatedList.vue";
import { useDb } from "@/lib/db";
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Eye, EyeOff, LockKeyhole, Pencil, Plus, Trash2 } from "@lucide/vue";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
const props = defineProps<{ hideSeconds: number; query: string }>();
interface RecordInfo {
  id: string;
  name: string;
  kind: string;
  updated: number;
}
const entries = useDb<RecordInfo[]>("vanta-vault-index", []);
const page = ref(1);
const name = ref(""),
  kind = ref("Password"),
  value = ref(""),
  edit = ref("");
const shown = ref(""),
  revealed = ref(""),
  error = ref(""),
  busy = ref(false),
  adding = ref(false);
const card = "rounded-[15px] border bg-card";
const rows = computed(() =>
  entries.value.filter((x) => (x.name + " " + x.kind).toLowerCase().includes(props.query.trim().toLowerCase())),
);
watch(shown, (id, _, cleanup) => {
  if (!id) return;
  const timer = setTimeout(() => {
    shown.value = revealed.value = "";
  }, props.hideSeconds * 1000);
  cleanup(() => clearTimeout(timer));
});
/** Buka dialog: tanpa `row` = tambah baru, dengan `row` = edit. */
function startEdit(row?: RecordInfo) {
  edit.value = row?.id || "";
  name.value = row?.name || "";
  kind.value = row?.kind || "Password";
  value.value = shown.value = revealed.value = error.value = "";
  adding.value = true;
}
async function action(mode: "write" | "read" | "delete", row?: RecordInfo) {
  if (busy.value) return;
  const id = row?.id || edit.value || crypto.randomUUID();
  if (
    mode === "delete" &&
    !(await confirm({
      title: t("Hapus rahasia?", "Delete secret?"),
      description: row!.name,
      action: t("Hapus", "Delete"),
      destructive: true,
    }))
  )
    return;
  busy.value = true;
  error.value = "";
  shown.value = revealed.value = "";
  try {
    const result = await invoke<string>("vault_value", { id, action: mode, value: mode === "write" ? value.value : null });
    if (mode === "read") {
      shown.value = id;
      revealed.value = result;
    } else {
      const others = entries.value.filter((x) => x.id !== id);
      entries.value =
        mode === "write" ? [{ id, name: name.value.trim(), kind: kind.value, updated: Date.now() }, ...others] : others;
      if (mode === "write") page.value = 1;
      name.value = value.value = edit.value = "";
      adding.value = false;
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>
<template>
  <div class="grid gap-4">
    <!-- Tambah atau perbarui -->
    <Dialog v-model:open="adding">
      <DialogContent>
        <form class="grid gap-4" @submit.prevent="action('write')">
          <DialogHeader>
            <DialogTitle>{{ edit ? t("Edit rahasia", "Edit secret") : t("Tambah rahasia", "Add a secret") }}</DialogTitle>
            <DialogDescription>
              {{
                edit
                  ? t("Isi nilai baru untuk menggantikan nilai lama.", "Enter a new value to replace the old one.")
                  : t("Nilai disimpan di database aplikasi (vanta.db, hanya bisa dibaca akun Anda).", "Values are stored in the app database (vanta.db, readable only by your account).")
              }}
            </DialogDescription>
          </DialogHeader>
          <div class="grid gap-3 sm:grid-cols-[1fr_10rem]">
            <Field class="gap-1.5">
              <FieldLabel for="vault-name">{{ t("Nama", "Name") }}</FieldLabel>
              <Input id="vault-name" v-model="name" required :placeholder="t('mis. Token GitHub', 'e.g. GitHub token')" />
            </Field>
            <Field class="gap-1.5">
              <FieldLabel for="vault-kind">{{ t("Tipe", "Type") }}</FieldLabel>
              <Select v-model="kind">
                <SelectTrigger id="vault-kind" class="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem v-for="k in ['Password', 'API Token', 'Webhook']" :key="k" :value="k">{{ k }}</SelectItem>
                </SelectContent>
              </Select>
            </Field>
            <Field class="gap-1.5 sm:col-span-2">
              <FieldLabel for="vault-value">{{ t("Nilai rahasia", "Secret value") }}</FieldLabel>
              <Input id="vault-value" v-model="value" type="password" required autocomplete="new-password" />
            </Field>
          </div>
          <Alert v-if="error" variant="destructive"><AlertDescription>{{ error }}</AlertDescription></Alert>
          <DialogFooter>
            <Button type="button" variant="outline" @click="adding = false">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="busy || !name.trim() || !value">
              <Plus v-if="!edit" />{{ edit ? t("Perbarui", "Update") : t("Tambah", "Add") }}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>

    <!-- Daftar rahasia -->
    <section :class="card" class="overflow-hidden">
      <div class="flex flex-wrap items-center gap-3 border-b py-2 pr-2 pl-4">
        <h2 class="mr-auto text-sm font-semibold">
          {{ t("Rahasia", "Secrets") }} <span class="font-normal text-muted-foreground">· {{ entries.length }}</span>
        </h2>
        <Button @click="startEdit()"><Plus />{{ t("Tambah rahasia", "Add secret") }}</Button>
      </div>
      <Alert v-if="error && !adding" variant="destructive" class="m-4 w-auto"><AlertDescription>{{ error }}</AlertDescription></Alert>
      <PaginatedList v-model="page" :items="rows" :filter-key="query" :label="t('Halaman Vault', 'Vault pages')">
        <template #default="{ items }">
          <li v-for="row in items" :key="row.id" class="flex flex-wrap items-center gap-3 border-b px-4 py-2.5 last:border-0">
            <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground"><LockKeyhole class="size-4" /></span>
            <div class="grid min-w-0 flex-1 gap-0.5">
              <span class="flex items-center gap-2">
                <strong class="truncate">{{ row.name }}</strong>
                <Badge variant="outline">{{ row.kind }}</Badge>
              </span>
              <small class="text-xs text-muted-foreground">{{ t("Diperbarui", "Updated") }} {{ new Date(row.updated).toLocaleDateString() }}</small>
              <code v-if="shown === row.id" class="mt-1 rounded-md bg-muted px-2 py-1 text-xs break-all">{{ revealed }}</code>
            </div>
            <div class="flex items-center gap-1.5">
              <Button variant="outline" size="sm" :disabled="busy" @click="shown === row.id ? (shown = revealed = '') : action('read', row)">
                <component :is="shown === row.id ? EyeOff : Eye" />{{ shown === row.id ? t("Sembunyikan", "Hide") : t("Tampilkan", "Reveal") }}
              </Button>
              <Button variant="ghost" size="icon-sm" :disabled="busy" :aria-label="`Edit ${row.name}`" @click="startEdit(row)"><Pencil /></Button>
              <Button variant="ghost" size="icon-sm" :disabled="busy" :aria-label="t(`Hapus ${row.name}`, `Delete ${row.name}`)" @click="action('delete', row)"><Trash2 /></Button>
            </div>
          </li>
        </template>
        <template #empty>
          <div class="grid justify-items-center gap-1.5 px-4 py-8 text-center">
            <span class="grid size-12 place-items-center rounded-xl bg-secondary text-muted-foreground"><LockKeyhole /></span>
            <p class="font-semibold">{{ query ? t("Tidak ditemukan", "No matches") : t("Belum ada rahasia", "No secrets yet") }}</p>
            <p class="text-sm text-muted-foreground">
              {{ query ? t("Coba kata kunci lain.", "Try another keyword.") : t("Klik Tambah rahasia untuk menyimpan password, token API, atau webhook.", "Click Add secret to store a password, API token, or webhook.") }}
            </p>
          </div>
        </template>
      </PaginatedList>
    </section>
  </div>
</template>
