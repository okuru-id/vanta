<script setup lang="ts">
import TableActions from "@/components/TableActions.vue";
import TableAction from "@/components/TableAction.vue";
import TableActionGroup from "@/components/TableActionGroup.vue";
import type { SearchTarget } from "@/lib/global-search/types";
import TableSearch from "@/components/TableSearch.vue";
import { useTableSearch } from "@/lib/tableSearch";
import { compareSortValues, sortRows, useTableSort } from "@/lib/tableSort";
import { useSearchTarget } from "@/lib/global-search/target";
import AppTooltip from "@/components/AppTooltip.vue";
import PaginatedTable from "@/components/PaginatedTable.vue";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import { TableCell, TableRow } from "@/components/ui/table";
import { useDb } from "@/lib/db";
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { homeDir, join } from "@tauri-apps/api/path";
import { toast } from "vue-sonner";
import { lang, t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import { Copy, Download, FileUp, KeyRound, Plus, Server, Trash2, Upload } from "@lucide/vue";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenuItem } from "@/components/ui/dropdown-menu";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Profile } from "@/types";
const emit = defineEmits<{ handled: [] }>();
const { query, term, matches } = useTableSearch();
const props = defineProps<{ target?: SearchTarget; hosts: Profile[] }>();
interface PublicKey {
  label?: string;
  path: string;
  fingerprint: string;
  public: string;
}
const keys = useDb<PublicKey[]>("vanta-public-keys", []);
const page = ref(1);
const preferred = useDb("vanta-default-key", "");
const name = ref(""),
  server = ref(""),
  message = ref(""),
  failed = ref(false),
  busy = ref(false),
  adding = ref(false);
async function removeKey(k: PublicKey) {
  const ok = await confirm({
    title: t("Hapus kunci SSH dari Vanta?", "Remove SSH key from Vanta?"),
    description: t(
      `Kunci ${k.path} akan dihapus dari daftar Vanta. File kunci di komputer dan akses di server tetap tersedia.`,
      `Remove ${k.path} from the Vanta list. Local key files and server access will remain unchanged.`,
    ),
    action: t("Hapus dari Vanta", "Remove from Vanta"),
    destructive: true,
  });
  if (!ok) return;
  keys.value = keys.value.filter(item => item.path !== k.path);
  if (preferred.value === k.path) preferred.value = "";
  message.value = "";
  toast.success(t("Kunci SSH dihapus dari Vanta.", "SSH key removed from Vanta."));
}

/** Private key = file yang sama tanpa .pub; dibaca dari disk hanya saat diminta. */
async function copyKey(k: PublicKey, priv: boolean) {
  if (
    priv &&
    !(await confirm({
      title: t("Salin private key?", "Copy private key?"),
      description: t("Siapa pun yang memegang private key bisa masuk ke server Anda. Jangan bagikan.", "Anyone holding the private key can log in to your servers. Do not share it."),
      action: t("Salin", "Copy"),
      destructive: true,
    }))
  )
    return;
  try {
    await navigator.clipboard.writeText(priv ? await invoke<string>("key_text", { path: k.path, private: true }) : k.public);
    toast.success(priv ? t("Private key disalin.", "Private key copied.") : t("Public key disalin.", "Public key copied."));
  } catch (e) {
    toast.error(String(e));
  }
}
async function downloadKey(k: PublicKey, priv: boolean) {
  const file = k.path.split(/[\\/]/).pop()!;
  const dest = await save({ defaultPath: priv ? file.replace(/\.pub$/, "") : file });
  if (!dest) return;
  try {
    await invoke("export_key", { path: k.path, private: priv, dest });
    toast.success(t(`Disimpan ke ${dest}`, `Saved to ${dest}`));
  } catch (e) {
    toast.error(String(e));
  }
}
async function manage(mode: "generate" | "import" | "deploy", key?: PublicKey) {
  busy.value = true;
  message.value = "";
  failed.value = false;
  try {
    if (mode === "deploy") {
      if (
        !(await confirm({
          title: t("Pasang public key?", "Deploy public key?"),
          description: key!.fingerprint,
          action: t("Pasang", "Deploy"),
        }))
      )
        return;
      await invoke("deploy_key", { server: server.value, path: key!.path });
      message.value = t("Public key terpasang.", "Public key deployed.");
      return;
    }
    const path = mode === "import" ? await open({
            defaultPath: await homeDir().then((h) => join(h, ".ssh")).catch(() => undefined),
            filters: [{ name: "OpenSSH public key", extensions: ["pub"] }],
          }) : "";
    if (mode === "import" && !path) return;
    const item = await invoke<PublicKey>(mode === "generate" ? "generate_key" : "inspect_key", { name: name.value, path });
    keys.value = [item, ...keys.value.filter((k) => k.path !== item.path)];
    page.value = 1;
    name.value = "";
    adding.value = false;
  } catch (e) {
    message.value = String(e);
    failed.value = true;
  } finally {
    busy.value = false;
  }
}
const editingLabel = ref<PublicKey>();
const keyLabel = ref("");
function saveLabel() {
  if (editingLabel.value && keys.value.includes(editingLabel.value)) editingLabel.value.label = keyLabel.value.trim();
  editingLabel.value = undefined;
}
const { key: sortColumn, descending: sortDescending, toggle: toggleSort } = useTableSort<number>();
const keyDisplayName = (k: PublicKey) => (k.label || k.path.split(/[\\/]/).pop() || k.path).trim();
const filteredRows = computed(() => keys.value.filter(row => matches(row.label, row.path, row.fingerprint)));
const sortedRows = computed(() => {
  if (sortColumn.value === null) return filteredRows.value;
  const locale = lang.value;
  return sortRows(filteredRows.value, keyDisplayName, sortDescending.value, {
    locale,
    tieBreaker: (a, b) => compareSortValues(a.fingerprint || a.path, b.fingerprint || b.path, false, locale),
  });
});
const { list, highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  query.value = "";
  const index = sortedRows.value.findIndex(item => item.path === target.id);
  const row = sortedRows.value[index];
  if (row && target.operation === "edit") {
    editingLabel.value = row;
    keyLabel.value = row.label || "";
  }
  return index;
});
</script>
<template>
  <div class="grid min-w-0 gap-5">
    <WorkspacePagePanel :title="t('Kunci SSH', 'SSH keys')" :description="t('Buat, impor, dan pasang kunci SSH ke server.', 'Generate, import, and deploy SSH keys to servers.')">
      <div><KeyRound aria-hidden="true" /><dt>{{ t("Public key", "Public keys") }}</dt><dd>{{ keys.length }}</dd></div>
    </WorkspacePagePanel>
    <!-- Buat atau impor -->
    <Dialog v-model:open="adding">
      <DialogContent>
        <form class="grid gap-4" @submit.prevent="manage('generate')">
          <DialogHeader>
            <DialogTitle>{{ t("Tambah key", "Add a key") }}</DialogTitle>
            <DialogDescription>
              {{
                t(
                  "Key baru disimpan di ~/.ssh tanpa passphrase. Untuk key berpassphrase, impor file .pub dari pasangan yang sudah ada.",
                  "New keys are saved in ~/.ssh without a passphrase. For passphrase-protected keys, import the .pub file of an existing pair.",
                )
              }}
            </DialogDescription>
          </DialogHeader>
          <Field class="gap-1.5">
            <FieldLabel for="key-name">{{ t("Nama key Ed25519", "Ed25519 key name") }}</FieldLabel>
            <Input id="key-name" v-model="name" required pattern="[a-zA-Z0-9_\-]+" placeholder="id_work" spellcheck="false" />
          </Field>
          <Alert v-if="message" variant="destructive"><AlertDescription>{{ message }}</AlertDescription></Alert>
          <DialogFooter>
            <Button type="button" variant="outline" :disabled="busy" @click="manage('import')"><FileUp />{{ t("Impor .pub", "Import .pub") }}</Button>
            <Button type="submit" :disabled="busy || !name"><KeyRound />{{ t("Buat key", "Generate key") }}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>

    <Dialog :open="!!editingLabel" @update:open="(value) => { if (!value) editingLabel = undefined }">
      <DialogContent>
        <DialogTitle>{{ t("Label kunci SSH", "SSH key label") }}</DialogTitle>
        <DialogDescription>{{ editingLabel?.fingerprint }}</DialogDescription>
        <form class="grid gap-3" @submit.prevent="saveLabel">
          <Input v-model="keyLabel" :aria-label="t('Nama', 'Name')" />
          <DialogFooter><Button type="submit">{{ t("Simpan", "Save") }}</Button></DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
    <!-- Daftar key -->
    <Alert v-if="message && !adding" :variant="failed ? 'destructive' : 'default'"><AlertDescription>{{ message }}</AlertDescription></Alert>
    <PaginatedTable ref="list" v-model="page" :items="sortedRows" :filter-key="term" :label="t('Halaman SSH Keys', 'SSH key pages')" :caption="t('Daftar public key', 'Public keys list')"
      :sort="{ column: sortColumn ?? -1, descending: sortDescending, count: 1 }" @sort="toggleSort"
      :columns="[t('Public key', 'Public key'), t('Aksi', 'Actions')]">
      <template #toolbar>
        <TableSearch v-model="query" :label="t('Cari kunci SSH', 'Search SSH keys')" />
        <Select v-model="server" :disabled="!hosts.length">
          <SelectTrigger class="w-64 max-w-full" :aria-label="t('Server untuk pemasangan', 'Deployment server')">
            <Server class="text-muted-foreground" /><SelectValue class="flex-1 text-left" :placeholder="t('Pilih server tujuan', 'Choose target server')" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="p in hosts" :key="p.id" :value="p.id">{{ p.name }}</SelectItem>
          </SelectContent>
        </Select>
        <Button class="ms-auto" @click="(message = ''), (adding = true)"><Plus />{{ t("Tambah key", "Add key") }}</Button>
      </template>
      <template #default="{ items }">
        <TableRow v-for="k in items" :key="k.path" :data-search-destination="highlighted === k.path || undefined"
          tabindex="-1" :class="highlighted === k.path && 'bg-accent/50'">
          <TableCell class="w-full max-w-0">
            <div class="flex items-center gap-3">
              <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground"><KeyRound class="size-4" /></span>
              <div class="grid min-w-0 gap-0.5">
                <span class="flex items-center gap-2">
                  <strong class="min-w-0 truncate" :title="k.label || k.path.split(/[\\/]/).pop()">{{ k.label || k.path.split(/[\\/]/).pop() }}</strong>
                  <Badge v-if="preferred === k.path" variant="outline" class="bg-success/10 text-success">Default</Badge>
                </span>
                <AppTooltip :text="k.fingerprint"><code class="truncate text-xs text-muted-foreground">{{ k.fingerprint }}</code></AppTooltip>
              </div>
            </div>
          </TableCell>
          <TableCell>
            <TableActions :name="k.label || k.path" :inline-at="880">
              <TableAction :label="preferred === k.path ? t('Hapus default', 'Unset default') : t('Jadikan default', 'Set default')"
                @run="preferred = preferred === k.path ? '' : k.path" />
              <TableActionGroup v-for="act in [
                  { label: t('Salin', 'Copy'), icon: Copy, run: copyKey },
                  { label: t('Unduh', 'Download'), icon: Download, run: downloadKey },
                ]" :key="act.label" :label="act.label" :icon="act.icon">
                <DropdownMenuItem @select="act.run(k, false)">Public key</DropdownMenuItem>
                <DropdownMenuItem @select="act.run(k, true)">Private key</DropdownMenuItem>
              </TableActionGroup>
              <TableAction outline :label="t('Pasang', 'Deploy')" :disabled="busy || !server"
                :title="!server ? t('Pilih server dulu', 'Choose a server first') : undefined" @run="manage('deploy', k)">
                <Upload />
              </TableAction>
              <TableAction icon-only destructive :label="t('Hapus dari Vanta', 'Remove from Vanta')" :disabled="busy" @run="removeKey(k)">
                <Trash2 />
              </TableAction>
            </TableActions>
          </TableCell>
        </TableRow>
      </template>
      <template #empty>
        <p v-if="keys.length" class="py-8">{{ t("Tidak ditemukan", "No matches") }}</p>
        <div v-else class="grid justify-items-center gap-1.5 px-4 py-8 text-center">
          <span class="grid size-12 place-items-center rounded-xl bg-secondary text-muted-foreground"><KeyRound /></span>
          <p class="font-semibold">{{ t("Belum ada public key", "No public keys yet") }}</p>
          <p class="text-sm text-muted-foreground">{{ t("Klik Tambah key untuk membuat atau mengimpor key.", "Click Add key to generate or import a key.") }}</p>
        </div>
      </template>
    </PaginatedTable>
  </div>
</template>
