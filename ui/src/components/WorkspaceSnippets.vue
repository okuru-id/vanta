<script setup lang="ts">
import type { SearchTarget } from "@/lib/global-search/types";
import { useSearchTarget } from "@/lib/global-search/target";
import AppTooltip from "@/components/AppTooltip.vue";
import PaginatedTable from "@/components/PaginatedTable.vue";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import { TableCell, TableRow } from "@/components/ui/table";
import { useSnippets, type Snippet } from "@/lib/snippets";
import { computed, ref, useTemplateRef, watch } from "vue";
import { Braces, Pencil, Play, Plus, Star, Trash2, X } from "@lucide/vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/lib/i18n";
import { locked } from "@/lib/master";
import { confirm } from "@/lib/confirm";
import { tabTitle, type TermTab } from "@/lib/split";
const props = defineProps<{ target?: SearchTarget; tabs: TermTab[] }>();
const emit = defineEmits<{ handled: []; run: [tab: number, command: string] }>();
const snippets = useSnippets();
const page = ref(1);
const empty = () => ({ id: "", name: "", tag: "", command: "", favorite: false });
const editorOpen = ref(false);
const newSnippetButton = useTemplateRef<InstanceType<typeof Button>>("newSnippetButton");
let editorOpener: HTMLElement | null = null;
const draft = ref(empty()),
  tag = ref(""),
  stars = ref(false),
  selected = ref<Snippet>(),
  target = ref(0);
// Bila agent mengganti atau menghapus item, pertahankan draf tanpa menimpa versi baru.
const editing = ref<Snippet>();
const stale = computed(() => !!editing.value && !snippets.value.includes(editing.value));
watch(snippets, items => {
  if (selected.value && !items.includes(selected.value)) selected.value = undefined;
});
const card = "rounded-[15px] border bg-card";
/** Pilihan dropdown tidak boleh kosong, jadi "semua tag" diberi nilai sendiri. */
const ALL = "\u0000all";
const tagFilter = computed({ get: () => tag.value || ALL, set: (v: string) => (tag.value = v === ALL ? "" : v) });
const filterKey = computed(() => JSON.stringify([tag.value, stars.value]));
const values = ref<Record<string, string>>({});
const variables = computed(() => [
  ...new Set([...(selected.value?.command.matchAll(/\{\{(\w+)\}\}/g) || [])].map((m) => m[1])),
]);
const command = computed(() => selected.value?.command.replace(/\{\{(\w+)\}\}/g, (_, v) => values.value[v] || "") || "");
watch(selected, () => (values.value = {}));
const rows = computed(() =>
  snippets.value.filter(
    (s) =>
      (!stars.value || s.favorite) &&
      (!tag.value || tag.value === s.tag),
  ),
);
function openEditor(event: MouseEvent | undefined, snippet?: Snippet) {
  editorOpener = event?.currentTarget as HTMLElement || null;
  editing.value = snippet;
  draft.value = snippet ? { ...snippet } : empty();
  editorOpen.value = true;
}
function restoreEditorFocus(event: Event) {
  const target = editorOpener?.isConnected ? editorOpener : newSnippetButton.value?.$el;
  editorOpener = null;
  if (!(target instanceof HTMLElement)) return;
  event.preventDefault();
  target.focus();
}
function save() {
  if (stale.value || !draft.value.name.trim() || !draft.value.command.trim()) return;
  const item = { ...draft.value, id: draft.value.id || crypto.randomUUID() };
  snippets.value = [item, ...snippets.value.filter((s) => s.id !== item.id)];
  page.value = 1;
  editorOpen.value = false;
  selected.value = undefined;
}
async function remove(s: Snippet) {
  if (
    !(await confirm({
      title: t("Hapus snippet?", "Delete snippet?"),
      description: s.name,
      action: t("Hapus", "Delete"),
      destructive: true,
    }))
  )
    return;
  snippets.value = snippets.value.filter((x) => x !== s);
  selected.value = undefined;
}
async function confirmRun() {
  const snippet = selected.value, text = command.value, key = target.value;
  if (!snippet || !text || !(await confirm({
    title: t("Jalankan snippet?", "Run snippet?"), description: snippet.name,
    action: t("Jalankan", "Run"),
  }))) return;
  if (!locked.value && selected.value === snippet && text === command.value && key === target.value) emit("run", key, text);
}
const { list, highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  const row = snippets.value.find(item => item.id === target.id);
  if (!row) return -1;
  if (tag.value && tag.value !== row.tag) tag.value = "";
  if (stars.value && !row.favorite) stars.value = false;
  selected.value = target.operation === "run" ? row : undefined;
  if (row && target.operation === "edit") openEditor(undefined, row);
  return rows.value.indexOf(row);
});
</script>
<template>
  <div class="grid min-w-0 gap-5">
    <WorkspacePagePanel :title="'Snippets'" :description="t('Simpan perintah yang sering dipakai dan jalankan dari terminal.', 'Save frequently used commands and run them in a terminal.')">
      <div><Braces aria-hidden="true" /><dt>{{ t("Tersimpan", "Saved") }}</dt><dd>{{ snippets.length }}</dd></div>
    </WorkspacePagePanel>
    <Dialog v-model:open="editorOpen">
      <DialogContent class="max-h-[calc(100dvh-2rem)] overflow-y-auto" @close-auto-focus="restoreEditorFocus">
        <form class="grid gap-4" @submit.prevent="save">
          <DialogHeader>
            <DialogTitle>{{ draft.id ? t("Edit snippet", "Edit snippet") : t("Tambah snippet", "New snippet") }}</DialogTitle>
            <DialogDescription>
              {{ t("Tulis", "Write") }} <code v-pre class="rounded bg-muted px-1 font-mono">{{var}}</code>
              {{ t("di perintah untuk variabel yang diisi saat dijalankan.", "in the command for a variable filled in at run time.") }}
            </DialogDescription>
          </DialogHeader>
          <div class="grid gap-3 sm:grid-cols-2">
            <Field class="gap-1.5">
              <FieldLabel for="snippet-name">{{ t("Nama", "Name") }}</FieldLabel>
              <Input id="snippet-name" v-model="draft.name" required :placeholder="t('mis. Cek disk', 'e.g. Check disk')" />
            </Field>
            <Field class="gap-1.5">
              <FieldLabel for="snippet-tag">Tag</FieldLabel>
              <Input id="snippet-tag" v-model="draft.tag" placeholder="ops" />
            </Field>
            <Field class="gap-1.5 sm:col-span-2">
              <FieldLabel for="snippet-command">{{ t("Perintah", "Command") }}</FieldLabel>
              <Textarea id="snippet-command" v-model="draft.command" required class="font-mono" spellcheck="false" placeholder="df -h {{path}}" />
            </Field>
          </div>
          <p v-if="stale" role="alert" class="text-sm text-destructive">{{ t("Snippet sudah berubah. Buka lagi dari daftar.", "Snippet changed. Reopen it from the list.") }}</p>
          <DialogFooter>
            <Button type="button" variant="outline" @click="editorOpen = false">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="stale || !draft.name.trim() || !draft.command.trim()">
              {{ draft.id ? t("Simpan", "Save") : t("Tambah", "Add") }}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>

    <!-- Jalankan snippet terpilih -->
    <section v-if="selected" :class="card" class="p-4">
      <div class="flex items-center gap-2">
        <h2 class="mr-auto text-sm font-semibold">{{ t("Jalankan", "Run") }} · {{ selected.name }}</h2>
        <Button variant="ghost" size="icon-sm" :aria-label="t('Tutup', 'Close')" @click="selected = undefined"><X /></Button>
      </div>
      <form class="mt-3 grid gap-3 sm:grid-cols-2" @submit.prevent="confirmRun">
        <Field v-for="v in variables" :key="v" class="gap-1.5">
          <FieldLabel :for="'var-' + v">{{ v }}</FieldLabel>
          <Input :id="'var-' + v" v-model="values[v]" required />
        </Field>
        <Field class="gap-1.5">
          <FieldLabel for="snippet-target">Terminal</FieldLabel>
          <Select v-model="target">
            <SelectTrigger id="snippet-target" class="w-full"><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem :value="0">{{ t("Terminal lokal baru", "New local terminal") }}</SelectItem>
              <SelectItem v-for="tab in tabs.filter((x) => !x.transfer && !x.proxyAgent)" :key="tab.key" :value="tab.key">{{ tabTitle(tab) }}</SelectItem>
            </SelectContent>
          </Select>
        </Field>
        <pre class="rounded-md bg-muted px-3 py-2 font-mono text-sm whitespace-pre-wrap sm:col-span-2">{{ command }}</pre>
        <div class="sm:col-span-2"><Button type="submit"><Play />{{ t("Jalankan", "Run") }}</Button></div>
      </form>
    </section>

    <!-- Daftar snippet -->
    <div class="workspace-actions">
      <Select v-model="tagFilter">
        <SelectTrigger class="w-36" aria-label="Tag"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem :value="ALL">{{ t("Semua tag", "All tags") }}</SelectItem>
          <SelectItem v-for="v in new Set(snippets.map((s) => s.tag).filter(Boolean))" :key="v" :value="v">{{ v }}</SelectItem>
        </SelectContent>
      </Select>
      <Button variant="outline" :aria-pressed="stars" @click="stars = !stars">
        <Star :class="stars && 'fill-current text-warning'" />{{ t("Favorit", "Favorites") }}
      </Button>
      <Button ref="newSnippetButton" class="ms-auto" type="button" @click="openEditor($event)">
        <Plus />{{ t("Tambah snippet", "New snippet") }}
      </Button>
    </div>
    <PaginatedTable ref="list" v-model="page" :items="rows" :filter-key="filterKey" :label="t('Halaman snippet', 'Snippet pages')" caption="Snippets"
      :columns="[t('Snippet', 'Snippet'), 'Tag', t('Aksi', 'Actions')]">
      <template #default="{ items }">
        <TableRow v-for="s in items" :key="s.id" :data-search-destination="highlighted === s.id || undefined"
          tabindex="-1" :class="highlighted === s.id && 'bg-accent/50'">
          <TableCell>
            <div class="flex items-center gap-3">
              <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground"><Braces class="size-4" /></span>
              <div class="grid min-w-0 gap-0.5">
                <strong class="max-w-48 truncate sm:max-w-64">{{ s.name }}</strong>
                <AppTooltip :text="s.command"><code class="max-w-48 truncate text-xs text-muted-foreground sm:max-w-72">{{ s.command }}</code></AppTooltip>
              </div>
            </div>
          </TableCell>
          <TableCell><Badge v-if="s.tag" variant="outline" class="max-w-32 truncate">{{ s.tag }}</Badge><span v-else class="text-muted-foreground">—</span></TableCell>
          <TableCell>
            <div class="flex justify-end gap-1.5">
              <Button variant="outline" size="sm" @click="selected = s"><Play />{{ t("Siapkan", "Prepare") }}</Button>
              <Button variant="ghost" size="icon-sm" :aria-label="t('Favorit', 'Favorite')" :aria-pressed="s.favorite" @click="s.favorite = !s.favorite">
                <Star :class="s.favorite && 'fill-current text-warning'" />
              </Button>
              <Button variant="ghost" size="icon-sm" :aria-label="`Edit ${s.name}`" @click="openEditor($event, s)"><Pencil /></Button>
              <Button variant="ghost" size="icon-sm" :aria-label="t(`Hapus ${s.name}`, `Delete ${s.name}`)" @click="remove(s)"><Trash2 /></Button>
            </div>
          </TableCell>
        </TableRow>
      </template>
      <template #empty>
        <div class="grid justify-items-center gap-1.5 px-4 py-8 text-center">
          <span class="grid size-12 place-items-center rounded-xl bg-secondary text-muted-foreground"><Braces /></span>
          <p class="font-semibold">{{ snippets.length ? t("Tidak ditemukan", "No matches") : t("Belum ada snippet", "No snippets yet") }}</p>
          <p class="text-sm text-muted-foreground">
            {{ snippets.length ? t("Ubah filter.", "Change the filters.") : t("Simpan perintah yang sering dipakai di sini.", "Save frequently used commands here.") }}
          </p>
        </div>
      </template>
    </PaginatedTable>
  </div>
</template>
