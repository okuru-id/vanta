<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useStorage } from "@vueuse/core";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
const props = defineProps<{ hideSeconds: number }>();
interface RecordInfo {
  id: string;
  name: string;
  kind: string;
  updated: number;
}
const entries = useStorage<RecordInfo[]>("vanta-vault-index", []);
const name = ref(""),
  kind = ref("Password"),
  value = ref(""),
  edit = ref(""),
  query = ref("");
const shown = ref(""),
  revealed = ref(""),
  error = ref(""),
  busy = ref(false);
const editing = ref(false);
const rows = computed(() =>
  entries.value.filter((x) => (x.name + " " + x.kind).toLowerCase().includes(query.value.toLowerCase())),
);
watch(shown, (id, _, cleanup) => {
  if (!id) return;
  const timer = setTimeout(() => {
    shown.value = revealed.value = "";
  }, props.hideSeconds * 1000);
  cleanup(() => clearTimeout(timer));
});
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
      name.value = value.value = edit.value = "";
      editing.value = false;
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>
<template>
  <section class="workspace-tool">
    <Button v-if="!editing" class="self-end" @click="editing = true">{{ t("Tambah rahasia", "Add secret") }}</Button>
    <form v-if="editing" class="tool-form" @submit.prevent="action('write')">
      <label>{{ t("Nama", "Name") }}<input v-model="name" required /></label>
      <div class="flex items-center gap-2.5 text-sm">
        {{ t("Tipe", "Type") }}
        <Select v-model="kind">
          <SelectTrigger class="w-40" :aria-label="t('Tipe', 'Type')"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="k in ['Password', 'API Token', 'Webhook']" :key="k" :value="k">{{ k }}</SelectItem>
          </SelectContent>
        </Select>
      </div>
      <label
        >{{ t("Nilai rahasia", "Secret value") }}<input v-model="value" type="password" required autocomplete="new-password"
      /></label>
      <Button :disabled="busy || !name.trim()">{{
        edit ? t("Perbarui", "Update") : t("Tambah rahasia", "Add secret")
      }}</Button>
      <Button
        type="button"
        variant="ghost"
        @click="
          edit = name = value = '';
          editing = false;
        "
        >{{ t("Batal", "Cancel") }}</Button
      >
    </form>
    <p v-if="error" role="alert">{{ error }}</p>
    <input v-model="query" type="search" :placeholder="t('Cari rahasia…', 'Search secrets…')" />
    <article v-for="row in rows" :key="row.id" class="tool-row">
      <div class="mr-auto">
        <strong>{{ row.name }}</strong
        ><small>{{ row.kind }} · {{ new Date(row.updated).toLocaleDateString() }}</small
        ><code v-if="shown === row.id">{{ revealed }}</code>
      </div>
      <Button
        variant="outline"
        size="sm"
        :disabled="busy"
        @click="shown === row.id ? (shown = revealed = '') : action('read', row)"
        >{{ shown === row.id ? t("Sembunyikan", "Hide") : t("Tampilkan", "Reveal") }}</Button
      >
      <Button
        variant="ghost"
        size="sm"
        :disabled="busy"
        @click="
          editing = true;
          edit = row.id;
          name = row.name;
          kind = row.kind;
          value = shown = revealed = '';
        "
        >Edit</Button
      >
      <Button variant="ghost" size="sm" :disabled="busy" @click="action('delete', row)">{{ t("Hapus", "Delete") }}</Button>
    </article>
    <p v-if="!rows.length">{{ t("Tidak ada rahasia yang ditampilkan.", "No secrets to display.") }}</p>
  </section>
</template>
