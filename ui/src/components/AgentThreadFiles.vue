<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { matchesShortcut, shortcutLabel, withShortcut } from "@/lib/shortcuts";
import { computed, defineAsyncComponent, nextTick, onMounted, onUnmounted, ref, shallowRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { ArrowUp, Check, CircleAlert, Eye, EyeOff, FileCode, FolderOpen, GitCompareArrows, LoaderCircle, MessageSquare, RefreshCw, Save, Search, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import AgentGit from "@/components/AgentGit.vue";
import WorkspaceFileIcon from "@/components/WorkspaceFileIcon.vue";
import { t } from "@/lib/i18n";

import { fileEditorError } from "@/lib/fileEditorErrors";
import { newThreadFileTab, type ThreadFileTab, type ThreadFileTabs } from "@/lib/threadFileTabs";

const props = defineProps<{ cwd: string; workspace: ThreadFileTabs }>();
// Keep one root for the lifetime of this panel, even if ACP reports a new cwd while editing.
const root = props.cwd;
const emit = defineEmits<{ close: []; saved: [] }>();
/** Isi sidebar: explorer file atau perubahan Git. */
const side = defineModel<"files" | "git">("side", { default: "files" });
const Editor = defineAsyncComponent(() => import("@/components/ThreadCodeEditor.vue"));

interface Item { path: string; name: string; directory: boolean }
interface Listing { path: string; parent: string | null; items: Item[] }
interface GitEntry { name: string; code: string; directory: boolean }
interface GitStatus { inRepo: boolean; entries: GitEntry[]; truncated: boolean }
interface GitDiff { patch: string; truncated: boolean }
const listing = shallowRef<Listing | null>(null);
const git = shallowRef<GitStatus | null>(null);
const gitError = ref("");
const gitEntries = computed(() => new Map(git.value?.entries.map(item => [item.name, item])));
const repoFolders = ref(new Set<string>());
const diffVisible = ref(false);
const diffLoading = ref(false);
const diffError = ref("");
const diff = shallowRef<GitDiff | null>(null);
const maxDiffLines = 1600;
const diffLines = computed(() => diff.value?.patch.split("\n", maxDiffLines + 1) ?? []);
let diffRequest = 0;
const tabs = computed(() => props.workspace.tabs);
const editing = computed(() => tabs.value.find(file => file.path === props.workspace.active));
const windowsPaths = navigator.userAgent.includes("Windows");
const folderKey = (path: string) => path.replace(windowsPaths ? /[\\/]+$/ : /\/+$/, "");
const editingInRepo = computed(() => {
  const path = editing.value?.path;
  if (!path) return false;
  const separator = windowsPaths ? Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/")) : path.lastIndexOf("/");
  return separator >= 0 && repoFolders.value.has(folderKey(path.slice(0, separator + 1)));
});
const pendingClose = ref("");
const cursor = ref({ line: 1, column: 1 });
const language = ref("");
const codeEditor = ref<{ focus: () => void } | null>(null);
const maxBytes = 1024 * 1024;
const shortcut = computed(() => shortcutLabel("fileSave"));
const query = ref("");
const showHidden = ref(false);
const limit = ref(120);
const loading = ref(false);
const error = ref("");
const resultButton = new Map<string, HTMLElement>();
let requestId = 0;
let focusFromExplorer = "";

const filtered = computed(() => {
  const term = query.value.trim().toLowerCase();
  return (listing.value?.items ?? []).filter(item =>
    (showHidden.value || !item.name.startsWith(".")) && (!term || item.name.toLowerCase().includes(term))
  );
});
const shown = computed(() => filtered.value.slice(0, limit.value));
const folderName = computed(() => listing.value?.path.split(/[\\/]/).filter(Boolean).pop() || listing.value?.path || props.cwd || "~");

async function browse(path: string | null = null) {
  const id = ++requestId;
  loading.value = true;
  error.value = "";
  gitError.value = "";
  try {
    const next = await invoke<Listing>("browse_thread_folder", { root, path });
    if (id !== requestId) return;
    if (listing.value?.path !== next.path) {
      query.value = "";
      limit.value = 120;
      git.value = null;
    }
    listing.value = next;
    void loadGitStatus(id, next.path);
  } catch (e) {
    if (id !== requestId) return;
    error.value = String(e) === "outside_workspace"
      ? t("Folder itu berada di luar folder kerja thread.", "That folder is outside this thread's working folder.")
      : t("Folder tidak bisa dibuka. Periksa apakah lokasinya masih ada dan bisa diakses.", "Could not open this folder. Check that it exists and can be accessed.");
  } finally {
    if (id === requestId) loading.value = false;
  }
}

function gitMessage(error: unknown) {
  const reason = String(error).replace(/^Error: /, "");
  if (reason === "git_missing") return t("Git belum terpasang atau tidak ada di PATH.", "Git is not installed or is not on PATH.");
  if (reason === "git_symlink") return t("Diff Git tidak tersedia untuk tautan simbolik.", "Git diff is not available for symbolic links.");
  return t("Git tidak bisa membaca perubahan ini.", "Git could not read these changes.");
}

async function loadGitStatus(id: number, path: string) {
  try {
    const result = await invoke<GitStatus>("thread_git_status", { root, path });
    if (id !== requestId) return;
    git.value = result;
    const folder = folderKey(path);
    if (result.inRepo) repoFolders.value.add(folder);
    else repoFolders.value.delete(folder);
  } catch (e) {
    if (id !== requestId) return;
    git.value = null;
    gitError.value = gitMessage(e);
  }
}

function gitLabel(code: string) {
  if (code === "??") return t("Tidak terlacak", "Untracked");
  if (["DD", "AU", "UD", "UA", "DU", "AA", "UU"].includes(code)) return t("Konflik Git", "Git conflict");
  const labels = {
    M: t("Diubah", "Modified"), A: t("Ditambahkan", "Added"), D: t("Dihapus", "Deleted"),
    R: t("Diganti nama", "Renamed"), C: t("Disalin", "Copied"), T: t("Tipe berubah", "Type changed"),
  } as Record<string, string>;
  return [
    code[0] !== " " && `${labels[code[0]] || code[0]} (${t("staged", "staged")})`,
    code[1] !== " " && `${labels[code[1]] || code[1]} (${t("working tree", "working tree")})`,
  ].filter(Boolean).join(" · ");
}

function closeDiff() {
  diffVisible.value = false;
  diffRequest++;
  diff.value = null;
  diffError.value = "";
  diffLoading.value = false;
}

async function loadDiff(file: ThreadFileTab) {
  const id = ++diffRequest;
  diffLoading.value = true;
  diffError.value = "";
  try {
    const result = await invoke<GitDiff>("thread_git_diff", { root, path: file.path });
    if (id === diffRequest) diff.value = result;
  } catch (e) {
    if (id !== diffRequest) return;
    diff.value = null;
    diffError.value = gitMessage(e);
  } finally {
    if (id === diffRequest) diffLoading.value = false;
  }
}

function toggleDiff(file: ThreadFileTab) {
  if (diffVisible.value) {
    closeDiff();
    void nextTick(() => codeEditor.value?.focus());
  } else {
    focusFromExplorer = "";
    diffVisible.value = true;
    void loadDiff(file);
  }
}

function refresh() {
  void browse(listing.value?.path ?? null);
  if (diffVisible.value && editing.value) void loadDiff(editing.value);
}

function diffClass(line: string) {
  if (line.startsWith("@@")) return "bg-accent text-accent-foreground";
  if (line.startsWith("+++ ") || line.startsWith("--- ")) return "text-muted-foreground";
  if (line.startsWith("+")) return "bg-emerald-500/10 text-emerald-800 dark:text-emerald-300";
  if (line.startsWith("-")) return "bg-destructive/10 text-destructive";
  return "text-foreground";
}
function selectTab(file: ThreadFileTab) {
  focusFromExplorer = "";
  if (props.workspace.active !== file.path) closeDiff();
  props.workspace.active = file.path;
  pendingClose.value = "";
  void nextTick(() => tabButton(file.path)?.scrollIntoView({ block: "nearest", inline: "nearest" }));
}
function tabButton(path: string) {
  return Array.from(document.querySelectorAll<HTMLElement>("#agent-thread-files [role=tab]")).find(el => el.dataset.path === path);
}
function tabKeys(event: KeyboardEvent, file: ThreadFileTab) {
  const close = matchesShortcut("editorTabClose", event);
  const first = matchesShortcut("editorTabFirst", event);
  const last = matchesShortcut("editorTabLast", event);
  const previous = matchesShortcut("editorTabPrevious", event);
  if (!close && !first && !last && !previous && !matchesShortcut("editorTabNext", event)) return;
  event.preventDefault();
  if (close) return requestClose(file);
  const index = tabs.value.indexOf(file);
  const dest = first ? 0 : last ? tabs.value.length - 1
    : (index + (previous ? -1 : 1) + tabs.value.length) % tabs.value.length;
  const next = tabs.value[dest];
  if (next) {
    selectTab(next);
    void nextTick(() => tabButton(next.path)?.focus());
  }
}
function openItem(item: Item) {
  if (loading.value) return;
  if (item.directory) { void browse(item.path); return; }
  openFile(item.path, item.name);
}
/** Buka file berubah dari tab Git (path relatif ke root repo) dan langsung tampilkan diff-nya. */
function openChanged(rel: string) {
  const sep = root.includes("\\") ? "\\" : "/";
  const file = openFile(root.replace(/[\\/]+$/, "") + sep + rel.split("/").join(sep), rel.split("/").pop() || rel);
  focusFromExplorer = "";
  diffVisible.value = true;
  void loadDiff(file);
}
function openFile(path: string, name: string) {
  const existing = tabs.value.find(file => file.path === path);
  const file = existing ?? newThreadFileTab(path, name);
  if (!existing) tabs.value.push(file);
  selectTab(file);
  focusFromExplorer = file.path;
  void nextTick(() => {
    if (focusFromExplorer !== file.path) return;
    if (codeEditor.value && file.loaded) focusCodeEditor();
    else tabButton(file.path)?.focus();
  });
  if (!existing) void loadFile(file);
  return file;
}
function focusCodeEditor() {
  const path = focusFromExplorer;
  if (!path || editing.value?.path !== path) return;
  void nextTick(() => {
    if (focusFromExplorer !== path) return;
    focusFromExplorer = "";
    if ([tabButton(path), resultButton.get(path)].includes(document.activeElement as HTMLElement)) codeEditor.value?.focus();
  });
}

async function loadFile(file: ThreadFileTab) {
  file.loading = true;
  file.error = "";
  try {
    const data = await invoke<{ text: string; readOnly: boolean; revision: string }>("read_local_text", { path: file.path });
    file.bom = data.text.startsWith("\uFEFF");
    const raw = file.bom ? data.text.slice(1) : data.text;
    file.crlf = raw.includes("\r\n");
    const withoutCrLf = raw.replace(/\r\n/g, "");
    file.mixed = withoutCrLf.includes("\r") || (file.crlf && withoutCrLf.includes("\n"));
    if (file.mixed) file.readonly = t("Akhir baris campuran. File ditampilkan dalam mode baca saja.", "Mixed line endings. This file is displayed read-only.");
    else if (data.readOnly) file.readonly = t("File ini dilindungi dan hanya bisa dibaca.", "This file is protected and can only be read.");
    file.initial = raw.replace(/\r\n?/g, "\n");
    file.revision = data.revision;
    file.loaded = true;
  } catch (error) {
    file.error = fileEditorError(error);
  } finally {
    file.loading = false;
  }
}
async function save() {
  const file = editing.value;
  if (!file?.editorState || !file.dirty || file.readonly || file.saving) return;
  const content = file.editorState.doc;
  const body = content.toString();
  const text = (file.bom ? "\uFEFF" : "") + (file.crlf ? body.replace(/\n/g, "\r\n") : body);
  if (new TextEncoder().encode(text).byteLength > maxBytes) {
    file.error = fileEditorError("too_large");
    return;
  }
  file.error = "";
  pendingClose.value = "";
  file.saving = true;
  try {
    file.revision = await invoke<string>("write_local_text", { path: file.path, text, expectedRevision: file.revision });
    file.baseline = content;
    file.dirty = !file.editorState.doc.eq(content);
    file.notice = t("Tersimpan", "Saved");
    if (alive) {
      emit("saved");
      void browse(listing.value?.path ?? null);
      if (diffVisible.value && editing.value === file) void loadDiff(file);
    }
  } catch (error) {
    file.error = fileEditorError(error);
  } finally {
    file.saving = false;
  }
}
function requestClose(file: ThreadFileTab) {
  if (file.saving) return;
  if (file.dirty) {
    selectTab(file);
    pendingClose.value = file.path;
    void nextTick(() => document.getElementById("thread-file-keep")?.focus());
  } else closeFile(file);
}
function keyboard(event: KeyboardEvent) {
  if (!matchesShortcut("fileSave", event)) return;
  event.preventDefault();
  event.stopPropagation();
  void save();
}
function storeButton(path: string, component: unknown) {
  const el = (component as { $el?: unknown } | null)?.$el;
  if (el instanceof HTMLElement) resultButton.set(path, el);
  else resultButton.delete(path);
}
let alive = true;
async function closeFile(file: ThreadFileTab) {
  const index = tabs.value.indexOf(file);
  if (index < 0 || file.saving) return;
  const wasActive = editing.value === file;
  tabs.value.splice(index, 1);
  pendingClose.value = "";
  if (!wasActive) {
    await nextTick();
    if (editing.value) tabButton(editing.value.path)?.focus();
    return;
  }
  closeDiff();
  props.workspace.active = tabs.value[Math.min(index, tabs.value.length - 1)]?.path ?? "";
  await nextTick();
  if (editing.value) tabButton(editing.value.path)?.focus();
  else resultButton.get(file.path)?.focus();
}
onMounted(() => void browse());
onUnmounted(() => { alive = false; requestId++; diffRequest++; resultButton.clear(); });
</script>

<template>
  <div id="agent-thread-files" class="flex min-h-0 min-w-0 flex-1 overflow-hidden" @keydown="keyboard">
    <aside
      :aria-label="t('File thread', 'Thread files')"
      class="flex min-h-0 w-[clamp(10rem,23%,17rem)] shrink-0 flex-col overflow-hidden border-r bg-card"
    >
      <header class="flex shrink-0 items-center gap-1.5 border-b px-2.5 py-1.5">
        <span class="grid size-7 shrink-0 place-items-center rounded-md bg-accent text-accent-foreground">
          <FolderOpen aria-hidden="true" class="size-4" />
        </span>
        <div class="min-w-0 flex-1">
          <h2 class="text-xs font-semibold">{{ t("File thread", "Thread files") }}</h2>
          <AppTooltip :text="listing?.path || cwd"><p class="truncate font-mono text-[10px] text-muted-foreground">{{ folderName }}</p></AppTooltip>
        </div>
        <AppTooltip :text="t('Folder induk', 'Parent folder')">
          <Button
            variant="ghost" size="icon-xs" :disabled="loading || !listing?.parent"
            :aria-label="t('Folder induk', 'Parent folder')"
            @click="listing?.parent && browse(listing.parent)"
          ><ArrowUp /></Button>
        </AppTooltip>
        <AppTooltip :text="t('Segarkan file', 'Refresh files')">
          <Button
            variant="ghost" size="icon-xs" :disabled="loading"
            :aria-label="t('Segarkan file', 'Refresh files')"
            @click="refresh"
          ><RefreshCw /></Button>
        </AppTooltip>
        <AppTooltip :text="t('Tutup panel file', 'Close files panel')">
          <Button
            variant="ghost" size="icon-xs"
            :aria-label="t('Tutup panel file', 'Close files panel')"
            @click="emit('close')"
          ><MessageSquare /></Button>
        </AppTooltip>
      </header>
      <Tabs v-model="side" class="shrink-0 px-2 pt-2">
        <TabsList class="h-7 w-full">
          <TabsTrigger value="files" class="text-xs"><FolderOpen />{{ t("File", "Files") }}</TabsTrigger>
          <TabsTrigger value="git" class="text-xs"><GitCompareArrows />Git</TabsTrigger>
        </TabsList>
      </Tabs>
      <AgentGit v-if="side === 'git'" :cwd="root" class="min-h-0 flex-1" @open="openChanged" />
      <template v-else>
      <div class="flex shrink-0 items-center gap-1.5 p-2">
        <InputGroup class="h-7 min-w-0 flex-1">
          <InputGroupAddon><Search class="size-3" /></InputGroupAddon>
          <InputGroupInput
            v-model="query" type="search" class="text-xs"
            :aria-label="t('Filter nama file', 'Filter filenames')"
            :placeholder="t('Filter nama file…', 'Filter filenames…')"
            @input="limit = 120"
          />
        </InputGroup>
        <AppTooltip :text="t('File tersembunyi', 'Hidden files')">
          <Button
            variant="ghost" size="icon-xs" :aria-pressed="showHidden"
            :aria-label="t('File tersembunyi', 'Hidden files')"
            @click="showHidden = !showHidden; limit = 120"
          ><Eye v-if="showHidden" /><EyeOff v-else /></Button>
        </AppTooltip>
      </div>
      <p v-if="error" role="alert" class="mx-2 mb-2 rounded-md border border-destructive/30 px-2 py-1.5 text-xs text-destructive">{{ error }}</p>
      <p v-if="loading && !listing" role="status" class="px-3 py-3 text-xs text-muted-foreground">{{ t("Membuka folder…", "Opening folder…") }}</p>
      <p v-if="gitError || git?.truncated" class="px-3 pb-2 text-[10px] text-muted-foreground" role="status">
        {{ gitError || t("Status Git ditampilkan sebagian.", "Git status is partially shown.") }}
      </p>
      <div class="min-h-0 flex-1 overflow-y-auto px-2 pb-2 [scrollbar-width:thin]">
        <ul class="space-y-px" :aria-busy="loading">
          <li v-for="item in shown" :key="item.path">
            <AppTooltip :text="item.path">
              <Button
                :ref="(el) => storeButton(item.path, el)" variant="ghost" size="xs" type="button"
                class="group/file h-7 w-full min-w-0 justify-start gap-2 text-left font-normal"
                :aria-current="editing?.path === item.path ? 'true' : undefined"
                :class="editing?.path === item.path && 'bg-accent text-accent-foreground'"
                @click="openItem(item)"
              >
                <WorkspaceFileIcon :name="item.name" :directory="item.directory" class="size-4 shrink-0" />
                <span class="min-w-0 flex-1 truncate">{{ item.name }}</span>
                <span v-if="tabs.some(tab => tab.path === item.path && tab.dirty)" class="size-1.5 rounded-full bg-amber-500" :aria-label="t('Belum disimpan', 'Unsaved')" />
                <template v-for="status in [gitEntries.get(item.name)]" :key="status?.code">
                  <AppTooltip v-if="status" :text="status.directory ? t('Berisi perubahan Git', 'Contains Git changes') : gitLabel(status.code)">
                    <span
                      class="shrink-0 font-mono text-[10px] font-semibold tracking-tight"
                      :class="status.code === '??' ? 'text-emerald-800 dark:text-emerald-300' : 'text-amber-800 dark:text-amber-300'"
                      :aria-label="status.directory ? t('Berisi perubahan Git', 'Contains Git changes') : gitLabel(status.code)">
                      {{ status.directory ? '•' : status.code.replace(/ /g, '') }}
                    </span>
                  </AppTooltip>
                </template>
              </Button>
            </AppTooltip>
          </li>
        </ul>
        <p v-if="!loading && listing && !filtered.length" class="px-1 py-2 text-xs text-muted-foreground">
          {{ query ? t("Tidak ada file yang cocok.", "No matching files.") : t("Tidak ada file untuk ditampilkan.", "No files to display.") }}
        </p>
        <Button v-if="filtered.length > limit" variant="ghost" size="xs" class="mt-1 w-full" @click="limit += 120">
          {{ t("Tampilkan lebih banyak", "Show more") }}
        </Button>
      </div>
      </template>
    </aside>

    <section class="flex min-h-0 min-w-0 flex-1 flex-col bg-background" :aria-label="t('Editor kode', 'Code editor')">
      <div v-if="tabs.length" role="tablist" :aria-label="t('File terbuka', 'Open files')" class="flex h-9 shrink-0 overflow-x-auto border-b bg-muted/40 [scrollbar-width:none]">
        <div v-for="(file, index) in tabs" :key="file.path" class="group flex shrink-0 items-stretch border-r"
          :class="editing === file ? 'bg-background shadow-[inset_0_2px_var(--primary)]' : 'text-muted-foreground hover:bg-muted'">
          <AppTooltip :text="file.path">
            <button
              :id="'thread-file-tab-' + index" type="button" role="tab" :aria-selected="editing === file"
              :aria-controls="editing === file ? 'thread-file-document' : undefined"
              :tabindex="editing === file ? 0 : -1" :data-path="file.path"
              class="flex max-w-48 min-w-0 items-center gap-2 px-3 text-xs focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
              @click="selectTab(file)" @keydown="tabKeys($event, file)"
            >
              <WorkspaceFileIcon :name="file.name" class="size-3.5" />
              <span class="truncate">{{ file.name }}</span>
              <span v-if="file.dirty" class="size-1.5 shrink-0 rounded-full bg-amber-500" :aria-label="t('Belum disimpan', 'Unsaved')" />
            </button>
          </AppTooltip>
          <Button variant="ghost" size="icon-xs" class="self-center mr-1" :disabled="file.saving"
            :aria-label="t('Tutup tab ' + file.name, 'Close tab ' + file.name)" @click="requestClose(file)"><X /></Button>
        </div>
      </div>
      <div v-if="editing" id="thread-file-document" role="tabpanel" :aria-labelledby="'thread-file-tab-' + tabs.indexOf(editing)" class="flex min-h-0 flex-1 flex-col">
        <header class="flex h-9 shrink-0 items-center gap-2 border-b px-3">
          <AppTooltip :text="editing.path"><span class="min-w-0 flex-1 truncate font-mono text-xs text-muted-foreground">{{ editing.path.split(/[\\/]/).filter(Boolean).join(" › ") }}</span></AppTooltip>
          <Button v-if="editingInRepo || diffVisible" variant="ghost" size="xs" class="shrink-0"
            :aria-pressed="diffVisible" :disabled="!editing.loaded" @click="toggleDiff(editing)">
            <GitCompareArrows />{{ diffVisible ? t("Kembali ke editor", "Back to editor") : t("Diff Git", "Git diff") }}
          </Button>
          <AppTooltip :text="withShortcut(t('Simpan', 'Save'), 'fileSave')">
            <Button variant="ghost" size="xs" class="shrink-0" :disabled="!editing.dirty || editing.saving || !!editing.readonly" @click="save">
              <LoaderCircle v-if="editing.saving" class="animate-spin" /><Save v-else />{{ t("Simpan", "Save") }}
            </Button>
          </AppTooltip>
        </header>
        <div v-if="pendingClose === editing.path" role="alert" class="flex flex-wrap items-center gap-2 border-b border-amber-500/25 bg-amber-500/10 px-3 py-2 text-xs">
          <span class="flex-1">{{ t("Tutup tab tanpa menyimpan perubahan?", "Close the tab without saving changes?") }}</span>
          <Button id="thread-file-keep" variant="outline" size="xs" @click="pendingClose = ''; codeEditor?.focus()">{{ t("Lanjutkan edit", "Keep editing") }}</Button>
          <Button variant="destructive" size="xs" @click="closeFile(editing)">{{ t("Buang perubahan", "Discard changes") }}</Button>
        </div>
        <div v-if="editing.error" role="alert" class="flex shrink-0 items-center gap-2 border-b bg-destructive/10 px-3 py-2 text-xs text-destructive">
          <CircleAlert class="size-4 shrink-0" /><span class="flex-1">{{ editing.error }}</span>
          <Button v-if="!editing.loaded" variant="outline" size="xs" @click="loadFile(editing)">{{ t("Coba lagi", "Retry") }}</Button>
        </div>
        <p v-if="editing.readonly" class="border-b px-3 py-2 text-xs text-muted-foreground">{{ editing.readonly }}</p>
        <div v-if="editing.loading" role="status" class="grid flex-1 place-content-center gap-2 text-center text-xs text-muted-foreground">
          <LoaderCircle class="mx-auto size-5 animate-spin" />{{ t("Membuka file…", "Opening file…") }}
        </div>
        <Editor v-else-if="editing.loaded" v-show="!diffVisible" :key="editing.path" ref="codeEditor" :file="editing"
          @save="save" @ready="focusCodeEditor" @cursor="(line, column) => cursor = { line, column }" @language="language = $event" />
        <div v-else class="flex-1" />
        <section v-if="diffVisible" class="flex min-h-0 flex-1 flex-col" :aria-label="t('Perubahan Git', 'Git changes')">
          <p class="shrink-0 border-b bg-muted/40 px-3 py-2 text-xs text-muted-foreground">
            {{ t("Versi tersimpan dibandingkan dengan HEAD. Perubahan yang belum disimpan tidak ikut tampil.", "Saved file compared with HEAD. Unsaved edits are not included.") }}
          </p>
          <p v-if="diffLoading" role="status" class="flex items-center gap-2 px-3 py-3 text-xs text-muted-foreground"><LoaderCircle class="size-4 animate-spin" />{{ t("Memuat diff…", "Loading diff…") }}</p>
          <p v-else-if="diffError" role="alert" class="px-3 py-3 text-xs text-destructive">{{ diffError }}</p>
          <p v-else-if="!diff?.patch" class="px-3 py-3 text-xs text-muted-foreground">{{ t("Tidak ada perubahan yang ditampilkan Git untuk file ini.", "Git shows no changes for this file.") }}</p>
          <div v-else class="min-h-0 flex-1 overflow-auto" tabindex="0" :aria-label="t('Isi diff Git', 'Git diff contents')">
            <pre class="w-max min-w-full py-2 font-mono text-xs leading-relaxed"><code><span v-for="(line, index) in diffLines.slice(0, maxDiffLines)" :key="index" class="block min-h-[1.625em] px-3" :class="diffClass(line)">{{ line }}</span></code></pre>
            <p v-if="diff.truncated || diffLines.length > maxDiffLines" class="border-t px-3 py-2 text-xs text-muted-foreground">{{ t("Diff terlalu besar. Hanya bagian awal yang ditampilkan.", "The diff is too large. Only the beginning is shown.") }}</p>
          </div>
        </section>
        <footer class="flex shrink-0 flex-wrap items-center justify-between gap-x-3 gap-y-1 border-t bg-card px-3 py-1.5 font-mono text-[10px] text-muted-foreground">
          <span class="flex items-center gap-1.5" role="status">
            <Check v-if="editing.notice && !editing.dirty" class="size-3 text-emerald-500" />
            {{ editing.dirty ? t("Belum disimpan", "Unsaved changes") : editing.notice || shortcut }}
          </span>
          <span v-if="editing.loaded" class="flex flex-wrap items-center gap-x-3 gap-y-1">
            <span>{{ t("Baris", "Ln") }} {{ cursor.line }}, {{ t("Kol", "Col") }} {{ cursor.column }}</span>
            <span>UTF-8{{ editing.bom ? " BOM" : "" }}</span>
            <span>{{ editing.mixed ? t("Campuran", "Mixed EOL") : editing.crlf ? "CRLF" : "LF" }}</span>
            <span>{{ language }}</span>
          </span>
        </footer>
      </div>
      <div v-else class="grid min-h-0 flex-1 place-content-center gap-3 px-8 text-center text-muted-foreground">
        <FileCode class="mx-auto size-8 opacity-65" aria-hidden="true" />
        <div>
          <h2 class="text-sm font-semibold text-foreground">{{ t("Editor kode", "Code editor") }}</h2>
          <p class="mt-1 text-xs">{{ t("Pilih file dari panel di kiri untuk membuka tab.", "Select a file on the left to open it in a tab.") }}</p>
        </div>
        <Button variant="outline" size="sm" class="mx-auto" @click="emit('close')"><MessageSquare />{{ t("Kembali ke chat", "Back to chat") }}</Button>
      </div>
    </section>
  </div>
</template>
