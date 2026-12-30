<script setup lang="ts">
import TableActions from "@/components/TableActions.vue";
import TableAction from "@/components/TableAction.vue";
import type { SearchTarget } from "@/lib/global-search/types";
import TableSearch from "@/components/TableSearch.vue";
import { useTableSearch } from "@/lib/tableSearch";
import { compareSortValues, sortRows, useTableSort } from "@/lib/tableSort";
import { useSearchTarget } from "@/lib/global-search/target";
import PaginatedTable from "@/components/PaginatedTable.vue";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import { TableCell, TableRow } from "@/components/ui/table";
import { useVaultEntries, type VaultEntry, type VaultRequest } from "@/lib/vault";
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
import { lang, t } from "@/lib/i18n";
import { locked } from "@/lib/master";
import { confirm, question } from "@/lib/confirm";
const emit = defineEmits<{ handled: [] }>();
const { query, term, matches } = useTableSearch();
const props = defineProps<{ target?: SearchTarget; hideSeconds: number }>();
const entries = useVaultEntries();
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
watch(shown, (id, _, cleanup) => {
  if (!id) return;
  const timer = setTimeout(() => {
    shown.value = revealed.value = "";
  }, props.hideSeconds * 1000);
  cleanup(() => clearTimeout(timer));
});
/** Buka dialog: tanpa `row` = tambah baru, dengan `row` = edit. */
function startEdit(row?: VaultEntry) {
  edit.value = row?.id || "";
  name.value = row?.name || "";
  kind.value = row?.kind || "Password";
  value.value = shown.value = revealed.value = error.value = "";
  adding.value = true;
}
function openRequest(request: VaultRequest) {
  if (busy.value || adding.value || question.value) throw new Error("Vault sedang digunakan.");
  if (request.name === "vault_add") {
    startEdit();
    name.value = request.args.name.trim();
    kind.value = request.args.kind ?? "Password";
    return;
  }
  const row = entries.value.find(item => item.id === request.args.id);
  if (!row) throw new Error("Entri Vault tidak ditemukan.");
  shown.value = revealed.value = "";
  void action("delete", row);
}
defineExpose({ openRequest });

async function action(mode: "write" | "read" | "delete", row?: VaultEntry) {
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
  if (locked.value || (mode === "delete" && !entries.value.includes(row!))) return;
  busy.value = true;
  error.value = "";
  shown.value = revealed.value = "";
  try {
    if (mode === "write" && edit.value && !value.value) {
      const existing = entries.value.find(entry => entry.id === id);
      if (existing) Object.assign(existing, { name: name.value.trim(), kind: kind.value, updated: Date.now() });
      adding.value = false;
      return;
    }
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
const { key: sortColumn, descending: sortDescending, toggle: toggleSort } = useTableSort<number>({ defaultDescending: [2] });
const filteredRows = computed(() => !term.value ? entries.value : entries.value.filter(row => matches(row.name, row.kind, new Date(row.updated).toLocaleDateString())));
const sortedRows = computed(() => {
  const column = sortColumn.value;
  if (column === null) return filteredRows.value;
  const locale = lang.value;
  return sortRows(
    filteredRows.value,
    (row) => (column === 0 ? row.name : column === 1 ? row.kind : row.updated),
    sortDescending.value,
    { locale, tieBreaker: (a, b) => compareSortValues(a.name, b.name, false, locale) },
  );
});
const { list, highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  query.value = "";
  const index = sortedRows.value.findIndex(item => item.id === target.id);
  const row = sortedRows.value[index];
  if (row && target.operation === "edit") startEdit(row);
  return index;
});
</script>
<template>
  <div class="grid min-w-0 gap-5">
    <WorkspacePagePanel :title="'Vault'" :description="t('Kelola kredensial dan token yang disimpan di Vault.', 'Manage credentials and tokens stored in Vault.')">
      <div><LockKeyhole aria-hidden="true" /><dt>{{ t("Rahasia", "Secrets") }}</dt><dd>{{ entries.length }}</dd></div>
    </WorkspacePagePanel>
    <!-- Tambah atau perbarui -->
    <Dialog v-model:open="adding">
      <DialogContent>
        <form class="grid gap-4" @submit.prevent="action('write')">
          <DialogHeader>
            <DialogTitle>{{ edit ? t("Edit rahasia", "Edit secret") : t("Tambah rahasia", "Add a secret") }}</DialogTitle>
            <DialogDescription>
              {{
                edit
                  ? t("Kosongkan nilai untuk hanya mengubah metadata.", "Leave the value blank to edit metadata only.")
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
              <Input id="vault-value" v-model="value" type="password" :required="!edit" autocomplete="new-password" />
            </Field>
          </div>
          <Alert v-if="error" variant="destructive"><AlertDescription>{{ error }}</AlertDescription></Alert>
          <DialogFooter>
            <Button type="button" variant="outline" @click="adding = false">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="busy || !name.trim() || (!edit && !value)">
              <Plus v-if="!edit" />{{ edit ? t("Perbarui", "Update") : t("Tambah", "Add") }}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>

    <!-- Daftar rahasia -->
    <Alert v-if="error && !adding" variant="destructive"><AlertDescription>{{ error }}</AlertDescription></Alert>
    <PaginatedTable ref="list" v-model="page" :items="sortedRows" :filter-key="term" :label="t('Halaman Vault', 'Vault pages')" :caption="t('Daftar rahasia', 'Secrets list')"
      :sort="{ column: sortColumn ?? -1, descending: sortDescending, count: 3 }" @sort="toggleSort"
      :columns="[t('Nama', 'Name'), t('Jenis', 'Type'), t('Diperbarui', 'Updated'), t('Aksi', 'Actions')]">
      <template #toolbar>
        <TableSearch v-model="query" :label="t('Cari rahasia', 'Search secrets')" />
        <Button class="ms-auto" @click="startEdit()"><Plus />{{ t("Tambah rahasia", "Add secret") }}</Button>
      </template>
      <template #default="{ items }">
        <TableRow v-for="row in items" :key="row.id" :data-search-destination="highlighted === row.id || undefined"
          tabindex="-1" :class="highlighted === row.id && 'bg-accent/50'">
          <TableCell class="w-full max-w-0">
            <div class="flex items-center gap-3">
              <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground"><LockKeyhole class="size-4" /></span>
              <div class="grid min-w-0 gap-0.5">
                <strong class="truncate" :title="row.name">{{ row.name }}</strong>
                <code v-if="shown === row.id" class="max-w-48 rounded-md bg-muted px-2 py-1 text-xs break-all whitespace-pre-wrap sm:max-w-64">{{ revealed }}</code>
              </div>
            </div>
          </TableCell>
          <TableCell><Badge variant="outline">{{ row.kind }}</Badge></TableCell>
          <TableCell class="text-xs text-muted-foreground">{{ new Date(row.updated).toLocaleDateString() }}</TableCell>
          <TableCell>
            <TableActions :name="row.name">
              <TableAction outline :disabled="busy" :label="shown === row.id ? t('Sembunyikan', 'Hide') : t('Tampilkan', 'Reveal')"
                @run="shown === row.id ? (shown = revealed = '') : action('read', row)">
                <component :is="shown === row.id ? EyeOff : Eye" />
              </TableAction>
              <TableAction icon-only :disabled="busy" :label="`Edit ${row.name}`" @run="startEdit(row)"><Pencil /></TableAction>
              <TableAction icon-only destructive :disabled="busy" :label="t(`Hapus ${row.name}`, `Delete ${row.name}`)" @run="action('delete', row)"><Trash2 /></TableAction>
            </TableActions>
          </TableCell>
        </TableRow>
      </template>
      <template #empty>
        <p v-if="entries.length" class="py-8">{{ t("Tidak ditemukan", "No matches") }}</p>
        <div v-else class="grid justify-items-center gap-1.5 px-4 py-8 text-center">
          <span class="grid size-12 place-items-center rounded-xl bg-secondary text-muted-foreground"><LockKeyhole /></span>
          <p class="font-semibold">{{ t("Belum ada rahasia", "No secrets yet") }}</p>
          <p class="text-sm text-muted-foreground">
            {{ t("Klik Tambah rahasia untuk menyimpan password, token API, atau webhook.", "Click Add secret to store a password, API token, or webhook.") }}
          </p>
        </div>
      </template>
    </PaginatedTable>
  </div>
</template>
