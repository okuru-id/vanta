<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { matchesShortcut, shortcutLabel, withShortcut } from "@/lib/shortcuts";
import { computed, defineAsyncComponent, nextTick, reactive, ref, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronRight,
  CornerLeftUp,
  Eye,
  EyeOff,
  FolderSearch,
  HardDrive,
  LoaderCircle,
  Pencil,
  Plug,
  RefreshCw,
  Search,
  Server,
  Unplug,
  X,
} from "@lucide/vue";
import { Button } from "@/components/ui/button";
import WorkspaceFileIcon from "@/components/WorkspaceFileIcon.vue";
import { Checkbox } from "@/components/ui/checkbox";
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { confirm } from "@/lib/confirm";
import { lang, t } from "@/lib/i18n";
import type { Profile } from "@/types";

import type { FileContext, FileItem } from "@/lib/global-search/types";
import { fileRevision } from "@/lib/global-search/useGlobalSearch";
import { locked } from "@/lib/master";
const props = defineProps<{ hosts: Profile[]; target?: { file: FileItem; reveal: boolean } }>();
const emit = defineEmits<{ handled: [] }>();
type Side = "local" | "remote";
type SortKey = "name" | "size" | "modified";
interface Item {
  path: string;
  name: string;
  directory: boolean;
  size: number;
  /** Detik Unix; 0 = tidak diketahui. */
  modified: number;
}
interface Listing {
  path: string;
  parent: string | null;
  items: Item[];
}
/** Keadaan satu panel. `results` terisi = sedang menampilkan hasil cari di subfolder. */
interface Pane {
  listing: Listing | null;
  loading: boolean;
  error: string;
  /** Path item yang dipilih; bisa lebih dari satu. */
  selected: string[];
  /** Jangkar untuk rentang Shift. */
  anchor: string;
  filter: string;
  hidden: boolean;
  results: Item[] | null;
  searching: boolean;
  sort: { key: SortKey; desc: boolean };
}
const pane = (): Pane => ({ listing: null, loading: false, error: "", selected: [], anchor: "", filter: "", hidden: false, results: null, searching: false, sort: { key: "name", desc: false } });
const sides: Side[] = ["local", "remote"];
const panes = reactive<Record<Side, Pane>>({ local: pane(), remote: pane() });
const version = { local: 0, remote: 0 };
const server = ref("");
const host = computed(() => props.hosts.find((p) => p.id === server.value));
/** Transfer yang sedang berjalan: "upload" atau "download"; kosong = tidak ada. */
const busy = ref<"" | "upload" | "download">("");
const dropTarget = ref<Side | "">("");
const searchBox = reactive<Partial<Record<Side, { $el?: HTMLElement }>>>({});

/** Kosongkan panel; permintaan yang masih berjalan diabaikan hasilnya. */
function reset(side: Side) {
  ++version[side];
  Object.assign(panes[side], { listing: null, loading: false, error: "", selected: [], anchor: "", results: null, searching: false });
}
async function browse(side: Side, path = "", select: string[] = []) {
  const p = panes[side];
  const request = ++version[side];
  if (side === "remote" && !server.value) return reset(side);
  Object.assign(p, { loading: true, error: "", results: null, searching: false, filter: select.length ? "" : p.filter });
  try {
    const listing = await invoke<Listing>("browse_folder", { path, server: side === "remote" ? server.value : null });
    if (request !== version[side]) return;
    // Pindah folder = filter dikosongkan; muat ulang folder yang sama = filter tetap.
    if (listing.path !== p.listing?.path) p.filter = "";
    if (side === "local" && p.listing?.path === listing.path) fileRevision.value++;
    p.listing = listing;
    // Pilihan lama dibuang: hanya item yang masih ada di folder ini yang dipakai.
    p.selected = select.filter((path) => listing.items.some((i) => i.path === path));
    p.anchor = p.selected[0] ?? "";
  } catch (e) {
    if (request === version[side]) p.error = String(e);
  } finally {
    if (request === version[side]) p.loading = false;
  }
}
// SFTP baru dibuka saat Sambungkan diklik, bukan saat halaman dibuka atau server dipilih.
watch(
  () => props.hosts.map((p) => p.id),
  (ids) => {
    if (!ids.includes(server.value)) server.value = "";
  },
);
watch(server, () => reset("remote"));
if (!props.target) browse("local");

const searchContext = computed<FileContext>(() => ({
  local: panes.local.listing?.path,
  remote: panes.remote.listing?.path,
  server: server.value,
  items: sides.flatMap(side => (panes[side].listing?.items || []).filter(i => panes[side].hidden || !i.name.startsWith(".")).map(item => ({
    ...item, server: side === "remote" ? server.value : undefined,
  }))),
}));
defineExpose({ searchContext });

/** Cari nama di folder ini dan semua subfolder (backend, maks. 300 hasil). */
async function deepSearch(side: Side) {
  const p = panes[side];
  const query = p.filter.trim();
  if (!query || !p.listing) return;
  const request = ++version[side];
  Object.assign(p, { searching: true, error: "", selected: [], anchor: "" });
  try {
    const results = await invoke<Item[]>("search_files", { server: side === "remote" ? server.value : null, path: p.listing.path, query });
    if (request === version[side]) p.results = results;
  } catch (e) {
    if (request === version[side]) p.error = String(e);
  } finally {
    if (request === version[side]) p.searching = false;
  }
}
function clearSearch(side: Side) {
  ++version[side];
  Object.assign(panes[side], { filter: "", results: null, searching: false });
}
/** Mengetik mengubah kata kunci, jadi hasil subfolder yang lama tidak berlaku lagi. */
watch(
  () => [panes.local.filter, panes.remote.filter],
  () => {
    for (const side of sides) if (panes[side].results && !panes[side].searching) panes[side].results = null;
  },
);

const collator = computed(() => new Intl.Collator(lang.value, { numeric: true, sensitivity: "base" }));
function rows(side: Side) {
  const p = panes[side];
  const query = p.filter.trim().toLowerCase();
  let items = p.results ?? p.listing?.items ?? [];
  if (!p.hidden) items = items.filter((i) => !i.name.startsWith("."));
  if (!p.results && query) items = items.filter((i) => i.name.toLowerCase().includes(query));
  const { key, desc } = p.sort;
  const dir = desc ? -1 : 1;
  return [...items].sort(
    (a, b) =>
      Number(b.directory) - Number(a.directory) ||
      (key === "name" ? collator.value.compare(a.name, b.name) : (a[key] - b[key]) || collator.value.compare(a.name, b.name)) * dir,
  );
}
const view = computed(() => ({ local: rows("local"), remote: rows("remote") }));
function sortBy(side: Side, key: SortKey) {
  const s = panes[side].sort;
  panes[side].sort = { key, desc: s.key === key ? !s.desc : key !== "name" };
}
const selectedItems = (side: Side) => view.value[side].filter((i) => panes[side].selected.includes(i.path));
const isSelected = (side: Side, path: string) => panes[side].selected.includes(path);
const allSelected = (side: Side) => view.value[side].length > 0 && selectedItems(side).length === view.value[side].length;
function toggle(side: Side, item: Item) {
  const p = panes[side];
  p.selected = p.selected.includes(item.path) ? p.selected.filter((x) => x !== item.path) : [...p.selected, item.path];
  p.anchor = item.path;
}
function toggleAll(side: Side) {
  panes[side].selected = allSelected(side) ? [] : view.value[side].map((i) => i.path);
  panes[side].anchor = "";
}
/** Rentang dari jangkar sampai item; jangkar tidak ada di daftar = pilih item itu saja. */
function rangeTo(side: Side, item: Item) {
  const list = view.value[side];
  const a = list.findIndex((i) => i.path === panes[side].anchor);
  const b = list.findIndex((i) => i.path === item.path);
  panes[side].selected = a < 0 || b < 0 ? [item.path] : list.slice(Math.min(a, b), Math.max(a, b) + 1).map((i) => i.path);
}
/** Klik = pilih satu. Ctrl/Cmd+klik = tambah atau hapus. Shift+klik = rentang. */
function pick(side: Side, item: Item, e: MouseEvent) {
  const p = panes[side];
  if (e.shiftKey && p.anchor) rangeTo(side, item);
  else if (e.ctrlKey || e.metaKey) toggle(side, item);
  else {
    p.selected = [item.path];
    p.anchor = item.path;
  }
}
/** Teks footer: nama item, atau jumlah dan ukuran total pilihan. */
function selectionInfo(side: Side) {
  const items = selectedItems(side);
  if (!items.length) return "";
  if (items.length === 1) return items[0].name;
  const bytes = items.reduce((sum, i) => sum + (i.directory ? 0 : i.size), 0);
  return `${t(`${items.length} dipilih`, `${items.length} selected`)}${bytes ? ` · ${size(bytes)}` : ""}`;
}

/** Remah roti: tiap bagian path bisa diklik. Mendukung `/` (Unix/SFTP) dan `\` (Windows). */
function crumbs(path = "") {
  const sep = path.includes("\\") && !path.startsWith("/") ? "\\" : "/";
  const parts = path.split(sep).filter(Boolean);
  const root = path.startsWith(sep) ? sep : "";
  const list = parts.map((name, i) => ({ name, path: root + parts.slice(0, i + 1).join(sep) + (i === 0 && !root ? sep : "") }));
  return root ? [{ name: sep, path: sep }, ...list] : list;
}
/** Path relatif dari folder panel; dipakai untuk hasil cari di subfolder. */
function relative(side: Side, item: Item) {
  const base = panes[side].listing?.path ?? "";
  const rest = item.path.startsWith(base) ? item.path.slice(base.length).replace(/^[\\/]/, "") : item.path;
  const cut = Math.max(rest.lastIndexOf("/"), rest.lastIndexOf("\\"));
  return cut > 0 ? rest.slice(0, cut) : "";
}
function parentOf(path: string) {
  const at = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return path.slice(0, at === 2 && path[1] === ":" ? 3 : at) || "/";
}

const WorkspaceFileEditor = defineAsyncComponent(() => import("@/components/WorkspaceFileEditor.vue"));
const editor = shallowRef<Item | null>(null);
const localEditItem = computed(() => {
  const items = selectedItems("local");
  return items.length === 1 && !items[0].directory ? items[0] : null;
});
let returnFocus: HTMLElement | null = null;
function edit(item: Item | null) {
  if (!item || item.directory || editor.value) return;
  returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  editor.value = item;
}
function closeEditor() {
  editor.value = null;
  void nextTick(() => returnFocus?.focus());
}
function fileSaved() {
  fileRevision.value++;
  // Keep recursive search results and selection; otherwise refresh size and modified time.
  const p = panes.local;
  if (!p.results && p.listing) void browse("local", p.listing.path, p.selected);
}

function open(side: Side, item: Item) {
  if (item.directory) browse(side, item.path);
  else if (side === "local") edit(item);
  // Hasil cari SFTP: buka folder tempat file itu berada dan pilih filenya.
  else if (panes[side].results) browse(side, parentOf(item.path), [item.path]);
  else {
    panes[side].selected = [item.path];
    panes[side].anchor = item.path;
  }
}
watch(() => props.target, async target => {
  if (!target || locked.value) return;
  emit("handled");
  const { file, reveal } = target;
  const side = file.server ? "remote" : "local";
  if (file.server && server.value !== file.server) return;
  if (file.directory && !reveal) return browse(side, file.path);
  await browse(side, parentOf(file.path), [file.path]);
  const item = panes[side].listing?.items.find(entry => entry.path === file.path);
  if (locked.value || !item || !panes[side].selected.includes(file.path)) return;
  if (side === "local" && !reveal) edit(item);
  else {
    await nextTick();
    document.querySelector(`[data-path="${CSS.escape(file.path)}"][aria-selected="true"]`)?.scrollIntoView({ block: "nearest" });
  }
}, { immediate: true });

function onKey(side: Side, e: KeyboardEvent) {
  const list = view.value[side];
  const p = panes[side];
  const at = list.findIndex((i) => i.path === p.anchor);
  const scrollTo = (path: string) => (e.currentTarget as HTMLElement).querySelector(`[data-path="${CSS.escape(path)}"]`)?.scrollIntoView({ block: "nearest" });
  const extendDown = matchesShortcut("filesExtendDown", e);
  const extendUp = matchesShortcut("filesExtendUp", e);
  const down = extendDown || matchesShortcut("filesDown", e);
  if (down || extendUp || matchesShortcut("filesUp", e)) {
    e.preventDefault();
    const step = down ? 1 : -1;
    // Tanpa jangkar: mulai dari item pertama (bawah) atau terakhir (atas).
    const from = at < 0 ? (step > 0 ? -1 : list.length) : at;
    const next = list[Math.min(list.length - 1, Math.max(0, from + step))];
    if (!next) return;
    if ((extendDown || extendUp) && p.anchor) rangeTo(side, next);
    else {
      p.selected = [next.path];
      p.anchor = next.path;
    }
    scrollTo(next.path);
  } else if (matchesShortcut("filesOpen", e) && list[at]) {
    e.preventDefault();
    open(side, list[at]);
  } else if (matchesShortcut("filesToggle", e) && list[at]) {
    e.preventDefault();
    toggle(side, list[at]);
  } else if (matchesShortcut("filesClear", e)) {
    e.preventDefault();
    p.selected = [];
    p.anchor = "";
  } else if (matchesShortcut("filesSelectAll", e)) {
    e.preventDefault();
    toggleAll(side);
  } else if (matchesShortcut("filesParent", e) && p.listing?.parent) {
    e.preventDefault();
    browse(side, p.listing.parent);
  } else if (matchesShortcut("filesFind", e)) {
    e.preventDefault();
    searchBox[side]?.$el?.querySelector("input")?.focus();
  }
}

function searchKey(side: Side, event: KeyboardEvent) {
  if (matchesShortcut("fileSearchSubmit", event)) {
    event.preventDefault();
    void deepSearch(side);
  } else if (matchesShortcut("fileSearchClear", event)) {
    event.preventDefault();
    clearSearch(side);
  }
}

function size(n: number) {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let i = -1;
  do n /= 1024, i++;
  while (n >= 1024 && i < units.length - 1);
  return `${n.toLocaleString(lang.value, { maximumFractionDigits: n < 10 ? 1 : 0 })} ${units[i]}`;
}
function when(secs: number) {
  if (!secs) return "—";
  const d = new Date(secs * 1000);
  const sameYear = d.getFullYear() === new Date().getFullYear();
  return d.toLocaleString(lang.value, sameYear ? { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" } : { day: "numeric", month: "short", year: "numeric" });
}
function summary(side: Side) {
  const list = view.value[side];
  const folders = list.filter((i) => i.directory).length;
  const files = list.length - folders;
  const bytes = list.reduce((sum, i) => sum + (i.directory ? 0 : i.size), 0);
  if (panes[side].results) return t(`${list.length} hasil di subfolder`, `${list.length} result${list.length === 1 ? "" : "s"} in subfolders`) + (list.length >= 300 ? t(" (dibatasi)", " (limited)") : "");
  return `${t(`${folders} folder`, `${folders} folder${folders === 1 ? "" : "s"}`)} · ${t(`${files} file`, `${files} file${files === 1 ? "" : "s"}`)}${files ? ` · ${size(bytes)}` : ""}`;
}

async function transfer(upload: boolean, items = selectedItems(upload ? "local" : "remote")) {
  const local = panes.local.listing;
  const remote = panes.remote.listing;
  if (!host.value || !local || !remote || !items.length || busy.value) return;
  const destSide = upload ? "remote" : "local";
  const serverProfile = host.value;
  const names = new Set(panes[destSide].listing?.items.map((dest) => dest.name));
  const clash = items.filter((i) => names.has(i.name));
  if (
    clash.length &&
    !(await confirm({
      title: t("Timpa file tujuan?", "Overwrite destination?"),
      description: clash.length === 1 ? clash[0].name : t(`${clash.length} item sudah ada di tujuan`, `${clash.length} items already exist in the destination`),
      action: t("Transfer", "Transfer"),
      destructive: true,
    }))
  )
    return;
  // Berjalan di latar belakang, tanpa membuka terminal; login sama seperti SFTP-nya.
  busy.value = upload ? "upload" : "download";
  let done = 0;
  try {
    if (upload) {
      // scp dapat mengirim banyak path lokal dalam satu panggilan.
      await invoke("scp_run", { id: serverProfile.id, transfer: { upload: true, literal: true, local: items.map((i) => i.path), remote: remote.path } });
      done = items.length;
    } else {
      // scp hanya mengambil satu path server per panggilan, jadi unduh berurutan.
      for (const item of items) {
        await invoke("scp_run", { id: serverProfile.id, transfer: { upload: false, literal: true, local: [local.path], remote: item.path } });
        done++;
      }
    }
    const what = items.length === 1 ? items[0].name : t(`${items.length} item`, `${items.length} items`);
    toast.success(upload ? t(`${what} diunggah`, `${what} uploaded`) : t(`${what} diunduh`, `${what} downloaded`));
    if (server.value === serverProfile.id || !upload) browse(destSide, panes[destSide].listing?.path, panes[destSide].selected);
  } catch (e) {
    toast.error(t("Transfer gagal", "Transfer failed"), { description: `${done}/${items.length} · ${String(e)}` });
  } finally {
    busy.value = "";
  }
}

/** Seret baris ke panel seberang = transfer semua item yang dipilih. */
const DRAG = "application/x-vanta-file";
function dragStart(side: Side, item: Item, e: DragEvent) {
  const p = panes[side];
  // Menyeret baris yang tidak terpilih = hanya baris itu yang ikut.
  if (!p.selected.includes(item.path)) {
    p.selected = [item.path];
    p.anchor = item.path;
  }
  e.dataTransfer?.setData(DRAG, JSON.stringify({ side, paths: p.selected }));
  if (e.dataTransfer) e.dataTransfer.effectAllowed = "copy";
}
const dragFrom = ref<Side | "">("");
function canDrop(side: Side, e: DragEvent) {
  return !!e.dataTransfer?.types.includes(DRAG) && !!dragFrom.value && dragFrom.value !== side && !!panes.local.listing && !!panes.remote.listing && !busy.value;
}
function drop(side: Side, e: DragEvent) {
  dropTarget.value = "";
  const data = e.dataTransfer?.getData(DRAG);
  if (!data) return;
  const { side: from, paths } = JSON.parse(data) as { side: Side; paths: string[] };
  if (from === side) return;
  const items = view.value[from].filter((i) => paths.includes(i.path));
  if (items.length) transfer(side === "remote", items);
}
const label = (side: Side) => (side === "local" ? t("Komputer ini", "This computer") : host.value?.name ?? "SFTP");
const ready = (side: Side) => side === "local" || !!panes.remote.listing;
/** Judul tombol transfer: jumlah item dipilih muncul saat lebih dari satu. */
const transferTitle = (side: Side, up: boolean) => {
  const n = selectedItems(side).length;
  const base = up ? t("Unggah ke server", "Upload to server") : t("Unduh ke komputer", "Download to computer");
  return n > 1 ? `${base} (${n})` : base;
};
const uploadTitle = computed(() => transferTitle("local", true));
const downloadTitle = computed(() => transferTitle("remote", false));
</script>

<template>
  <!-- Tanpa .workspace-tool: gaya input globalnya merusak InputGroup. -->
  <div class="flex flex-col gap-4">
    <WorkspaceFileEditor v-if="editor" :path="editor.path" :name="editor.name" @close="closeEditor" @saved="fileSaved" />
    <div class="flex flex-wrap items-center gap-2">
      <Select v-model="server" :disabled="!hosts.length">
        <SelectTrigger class="w-72" :aria-label="t('Server tujuan', 'Server')">
          <SelectValue :placeholder="t('Pilih server SSH', 'Choose an SSH server')" />
        </SelectTrigger>
        <SelectContent>
          <SelectItem v-for="p in hosts" :key="p.id" :value="p.id">{{ p.name }}</SelectItem>
        </SelectContent>
      </Select>
      <Button v-if="panes.remote.listing || panes.remote.loading" variant="outline" @click="reset('remote')">
        <Unplug /> {{ t("Putuskan", "Disconnect") }}
      </Button>
      <Button v-else :disabled="!server" @click="browse('remote')"><Plug /> {{ t("Sambungkan", "Connect") }}</Button>
    </div>
    <p v-if="!hosts.length" class="text-sm text-muted-foreground">
      {{ t("Tambahkan profil SSH untuk membuka file server.", "Add an SSH profile to browse server files.") }}
    </p>

    <div class="grid grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] gap-2">
      <template v-for="(side, n) in sides" :key="side">
        <!-- Rel tengah: tombol transfer di antara dua panel. -->
        <div v-if="n === 1" class="flex flex-col items-center justify-center gap-2">
          <AppTooltip :text="uploadTitle">
            <Button
              size="icon"
              class="rounded-full"
              :disabled="!!busy || !selectedItems('local').length || !panes.remote.listing"
              :aria-label="t('Unggah ke server', 'Upload to server')"
              @click="transfer(true)"
            >
              <LoaderCircle v-if="busy === 'upload'" class="animate-spin" /><ArrowRight v-else />
            </Button>
          </AppTooltip>
          <AppTooltip :text="downloadTitle">
            <Button
              size="icon"
              variant="outline"
              class="rounded-full"
              :disabled="!!busy || !selectedItems('remote').length || !panes.local.listing"
              :aria-label="t('Unduh ke komputer', 'Download to computer')"
              @click="transfer(false)"
            >
              <LoaderCircle v-if="busy === 'download'" class="animate-spin" /><ArrowLeft v-else />
            </Button>
          </AppTooltip>
        </div>

        <section
          class="files-pane flex min-w-0 flex-col overflow-hidden rounded-xl border bg-card transition-[box-shadow,border-color]"
          :class="dropTarget === side && 'border-primary ring-3 ring-primary/25'"
          @dragover="canDrop(side, $event) && ($event.preventDefault(), (dropTarget = side))"
          @dragleave="dropTarget === side && !($event.currentTarget as HTMLElement).contains($event.relatedTarget as Node) && (dropTarget = '')"
          @drop.prevent="drop(side, $event)"
        >
          <header class="flex items-center gap-2 border-b px-3 py-2">
            <span class="grid size-7 shrink-0 place-items-center rounded-md bg-primary/10 text-primary">
              <component :is="side === 'local' ? HardDrive : Server" class="size-3.5" />
            </span>
            <div class="min-w-0 flex-1 leading-tight">
              <div class="text-[10px] font-semibold tracking-[.14em] text-muted-foreground uppercase">{{ side === "local" ? t("Lokal", "Local") : "SFTP" }}</div>
              <div class="truncate text-sm font-semibold">{{ label(side) }}</div>
            </div>
            <AppTooltip v-if="side === 'local'" :text="withShortcut(t('Edit file teks lokal', 'Edit local text file'), 'filesOpen')">
              <Button
                size="xs"
                variant="outline"
                :disabled="!localEditItem"
                @click="edit(localEditItem)"
              >
                <Pencil />{{ t("Edit", "Edit") }}
              </Button>
            </AppTooltip>
            <AppTooltip :text="t('Tampilkan file tersembunyi', 'Show hidden files')">
              <Button
                size="icon-xs"
                variant="ghost"
                :class="panes[side].hidden && 'text-primary'"
                :disabled="!ready(side)"
                :aria-pressed="panes[side].hidden"
                :aria-label="t('Tampilkan file tersembunyi', 'Show hidden files')"
                @click="panes[side].hidden = !panes[side].hidden"
              >
                <component :is="panes[side].hidden ? Eye : EyeOff" />
              </Button>
            </AppTooltip>
            <AppTooltip :text="t('Muat ulang', 'Refresh')">
              <Button
                size="icon-xs"
                variant="ghost"
                :disabled="!ready(side)"
                :aria-label="t('Muat ulang', 'Refresh')"
                @click="browse(side, panes[side].listing?.path, panes[side].selected)"
              >
                <RefreshCw :class="panes[side].loading && 'animate-spin'" />
              </Button>
            </AppTooltip>
          </header>

          <!-- Remah roti path + naik satu folder. -->
          <nav class="flex min-h-9 items-center gap-0.5 border-b px-2 font-mono text-xs" :aria-label="t('Lokasi', 'Location')">
            <AppTooltip :text="withShortcut(t('Folder induk', 'Parent folder'), 'filesParent')">
              <Button
                size="icon-xs"
                variant="ghost"
                class="shrink-0"
                :disabled="!panes[side].listing?.parent"
                :aria-label="t('Folder induk', 'Parent folder')"
                @click="browse(side, panes[side].listing?.parent || '')"
              >
                <CornerLeftUp />
              </Button>
            </AppTooltip>
            <AppTooltip :text="panes[side].listing?.path">
              <div class="flex min-w-0 flex-1 items-center overflow-x-auto [scrollbar-width:none]">
                <template v-for="(c, i) in crumbs(panes[side].listing?.path)" :key="c.path">
                  <ChevronRight v-if="i > 0 && crumbs(panes[side].listing?.path)[i - 1].name !== '/'" class="size-3 shrink-0 text-muted-foreground/60" />
                  <button
                    type="button"
                    class="shrink-0 rounded px-1 py-0.5 hover:bg-accent hover:text-foreground"
                    :class="i === crumbs(panes[side].listing?.path).length - 1 ? 'font-semibold text-foreground' : 'text-muted-foreground'"
                    @click="browse(side, c.path)"
                  >
                    {{ c.name }}
                  </button>
                </template>
              </div>
            </AppTooltip>
          </nav>

          <div class="border-b p-2">
            <InputGroup :ref="(el) => (searchBox[side] = el as { $el?: HTMLElement })" class="h-8" :data-disabled="!ready(side) || undefined">
              <InputGroupAddon><Search /></InputGroupAddon>
              <InputGroupInput
                v-model="panes[side].filter"
                :disabled="!ready(side)"
                :placeholder="t('Cari di folder ini…', 'Search this folder…')"
                :aria-label="t('Cari file', 'Search files')"
                @keydown="searchKey(side, $event)"
              />
              <InputGroupAddon align="inline-end">
                <InputGroupButton
                  v-if="panes[side].filter"
                  size="icon-xs"
                  :aria-label="t('Hapus pencarian', 'Clear search')"
                  @click="clearSearch(side)"
                >
                  <X />
                </InputGroupButton>
                <AppTooltip :text="withShortcut(t('Cari di semua subfolder', 'Search all subfolders'), 'fileSearchSubmit')">
                  <InputGroupButton
                    size="xs"
                    :variant="panes[side].results ? 'default' : 'ghost'"
                    :disabled="!panes[side].filter.trim() || panes[side].searching"
                    @click="deepSearch(side)"
                  >
                    <LoaderCircle v-if="panes[side].searching" class="animate-spin" /><FolderSearch v-else />
                    {{ t("Subfolder", "Subfolders") }}
                  </InputGroupButton>
                </AppTooltip>
              </InputGroupAddon>
            </InputGroup>
          </div>

          <div
            class="files-list relative min-h-0 flex-1 overflow-auto outline-none"
            tabindex="0"
            :aria-label="label(side)"
            @keydown="onKey(side, $event)"
          >
            <div v-if="panes[side].error" role="alert" class="m-3 rounded-lg border border-destructive/30 bg-destructive/10 p-3 text-sm text-destructive">{{ panes[side].error }}</div>
            <div v-else-if="(panes[side].loading && !panes[side].listing) || panes[side].searching" class="flex h-full flex-col items-center justify-center gap-2 text-sm text-muted-foreground">
              <LoaderCircle class="size-5 animate-spin" />
              {{
                panes[side].searching
                  ? t(`Mencari “${panes[side].filter.trim()}” di subfolder…`, `Searching subfolders for “${panes[side].filter.trim()}”…`)
                  : side === "remote"
                    ? t("Menyambung ke SFTP…", "Connecting to SFTP…")
                    : t("Memuat…", "Loading…")
              }}
            </div>
            <div v-else-if="side === 'remote' && !panes.remote.listing" class="flex h-full flex-col items-center justify-center gap-3 p-6 text-center text-sm text-muted-foreground">
              <span class="grid size-12 place-items-center rounded-2xl border border-dashed"><Server class="size-5" /></span>
              {{ server ? t("Klik Sambungkan untuk membuka file server.", "Click Connect to browse server files.") : t("Pilih server SSH, lalu klik Sambungkan.", "Choose an SSH server, then click Connect.") }}
            </div>
            <Table v-else class="table-fixed">
              <TableHeader class="sticky top-0 z-10 bg-card shadow-[0_1px_0_var(--border)]">
                <TableRow class="border-0 hover:bg-transparent">
                  <TableHead v-for="col in (['name', 'size', 'modified'] as SortKey[])" :key="col" class="h-8 px-0" :class="col === 'name' ? 'w-auto' : col === 'size' ? 'w-20 text-right' : 'w-32'">
                    <div class="flex h-8 items-center" :class="col === 'size' && 'justify-end'">
                      <AppTooltip v-if="col === 'name'" :text="withShortcut(t('Pilih semua', 'Select all'), 'filesSelectAll')">
                        <Checkbox
                          :model-value="allSelected(side)"
                          :disabled="!view[side].length"
                          class="ml-3 size-3.5 shrink-0"
                          :aria-label="t('Pilih semua', 'Select all')"
                          @update:model-value="toggleAll(side)"
                        />
                      </AppTooltip>
                      <button
                        type="button"
                        class="inline-flex h-8 min-w-0 flex-1 items-center gap-1 px-3 text-[11px] font-semibold tracking-wide text-muted-foreground uppercase hover:text-foreground"
                        :class="[col === 'size' && 'justify-end', panes[side].sort.key === col && 'text-foreground']"
                        @click="sortBy(side, col)"
                      >
                        {{ col === "name" ? t("Nama", "Name") : col === "size" ? t("Ukuran", "Size") : t("Diubah", "Modified") }}
                        <component :is="panes[side].sort.desc ? ArrowDown : ArrowUp" v-if="panes[side].sort.key === col" class="size-3" />
                      </button>
                    </div>
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                <AppTooltip v-for="item in view[side]" :key="item.path" :text="item.path">
                  <TableRow
                    :data-path="item.path"
                    :data-state="isSelected(side, item.path) ? 'selected' : undefined"
                    :aria-selected="isSelected(side, item.path)"
                    class="files-row group cursor-default border-0 select-none data-[state=selected]:bg-primary/12 data-[state=selected]:text-foreground"
                    draggable="true"
                    @click="pick(side, item, $event)"
                    @dblclick="open(side, item)"
                    @dragstart="(dragFrom = side), dragStart(side, item, $event)"
                    @dragend="(dragFrom = ''), (dropTarget = '')"
                  >
                    <TableCell class="py-1.5 pl-3">
                      <div class="flex min-w-0 items-center gap-2">
                        <Checkbox
                          :model-value="isSelected(side, item.path)"
                          class="size-3.5 shrink-0 opacity-0 transition-opacity focus-visible:opacity-100 group-hover:opacity-100 data-[state=checked]:opacity-100"
                          :aria-label="`${t('Pilih', 'Select')} ${item.name}`"
                          @click.stop
                          @mousedown.stop
                          @dblclick.stop
                          @update:model-value="toggle(side, item)"
                        />
                        <WorkspaceFileIcon :name="item.name" :directory="item.directory" />
                        <div class="min-w-0">
                          <div class="truncate" :class="item.name.startsWith('.') && 'text-muted-foreground'">{{ item.name }}</div>
                          <div v-if="panes[side].results && relative(side, item)" class="truncate font-mono text-[10px] text-muted-foreground">{{ relative(side, item) }}</div>
                        </div>
                      </div>
                    </TableCell>
                    <TableCell class="py-1.5 text-right font-mono text-xs text-muted-foreground tabular-nums">{{ item.directory ? "" : size(item.size) }}</TableCell>
                    <TableCell class="truncate py-1.5 pr-3 text-xs text-muted-foreground tabular-nums">{{ when(item.modified) }}</TableCell>
                  </TableRow>
                </AppTooltip>
              </TableBody>
            </Table>
            <div
              v-if="ready(side) && panes[side].listing && !panes[side].error && !panes[side].searching && !view[side].length"
              class="absolute inset-x-0 top-20 flex flex-col items-center gap-2 text-sm text-muted-foreground"
            >
              <Search class="size-5" />
              {{ panes[side].filter ? t("Tidak ada yang cocok.", "Nothing matches.") : t("Folder kosong.", "Empty folder.") }}
              <Button v-if="panes[side].filter && !panes[side].results" size="sm" variant="outline" @click="deepSearch(side)">
                <FolderSearch /> {{ t("Cari di subfolder", "Search subfolders") }}
              </Button>
            </div>
          </div>

          <footer class="flex items-center gap-2 border-t px-3 py-1.5 text-[11px] text-muted-foreground">
            <span class="truncate">{{ ready(side) && panes[side].listing ? summary(side) : "" }}</span>
            <button v-if="panes[side].results" type="button" class="ml-auto shrink-0 text-primary hover:underline" @click="clearSearch(side)">
              {{ t("Kembali ke folder", "Back to folder") }}
            </button>
            <span v-else-if="selectionInfo(side)" class="ml-auto truncate font-mono">{{ selectionInfo(side) }}</span>
          </footer>
        </section>
      </template>
    </div>
    <p class="text-xs text-muted-foreground">
      {{ t("Klik = pilih · Ctrl+klik = tambah · Shift+klik = rentang · Seret ke panel seberang untuk transfer", "Click = select · Ctrl+click = add · Shift+click = range · Drag to the other pane to transfer") }}
      <template v-if="shortcutLabel('filesSelectAll')"> · {{ t('Pilih semua', 'Select all') }} ({{ shortcutLabel('filesSelectAll') }})</template>
    </p>
  </div>
</template>

<style scoped>
.files-pane { height: min(68vh, 640px); min-height: 360px; }
.files-row { transition: background-color .12s; }
.files-row:nth-child(even):not([data-state=selected]) { background: color-mix(in oklab, var(--muted) 35%, transparent); }
.files-row:hover:not([data-state=selected]) { background: var(--accent); }
.files-row[data-state=selected] { box-shadow: inset 2px 0 0 var(--primary); }
.files-list:focus-visible { box-shadow: inset 0 0 0 2px color-mix(in oklab, var(--ring) 50%, transparent); }
</style>
