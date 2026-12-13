<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { matchesShortcut, shortcutLabel, withShortcut } from "@/lib/shortcuts";
import { computed, defineAsyncComponent, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Check, ChevronDown, ChevronRight, CircleAlert, Eye, EyeOff, FileCode, FolderOpen, GitCompareArrows, LoaderCircle, MessageSquare, RefreshCw, Save, Search, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger } from "@/components/ui/context-menu";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import AgentGit from "@/components/AgentGit.vue";
import WorkspaceFileIcon from "@/components/WorkspaceFileIcon.vue";
import { t } from "@/lib/i18n";

import { fileEditorError } from "@/lib/fileEditorErrors";
import { newThreadFileTab, type ThreadFileTab, type ThreadFileTabs } from "@/lib/threadFileTabs";

const props = defineProps<{ cwd: string; workspace: ThreadFileTabs; focusOnMount?: boolean }>();
// Keep one root for the lifetime of this panel, even if ACP reports a new cwd while editing.
const root = props.cwd;
const emit = defineEmits<{ close: []; saved: [] }>();
/** Isi sidebar: explorer file atau perubahan Git. */
const side = defineModel<"files" | "git">("side", { default: "files" });
const Editor = defineAsyncComponent(() => import("@/components/ThreadCodeEditor.vue"));
const Preview = defineAsyncComponent(() => import("@/components/ThreadFilePreview.vue"));
const WorkbookPreview = defineAsyncComponent(() => import("@/components/ThreadWorkbookPreview.vue"));
function previewKind(name: string): string {
  const ext = name.split(".").pop()?.toLowerCase();
  if (name.includes(".") && (ext === "xlsx" || ext === "xls")) return "workbook";
  return ({ pdf: "application/pdf", png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", avif: "image/avif", bmp: "image/bmp" } as Record<string, string>)[ext ?? ""] ?? "";
}

interface Item { path: string; name: string; directory: boolean }
interface Listing { path: string; parent: string | null; items: Item[] }
interface GitEntry { name: string; code: string; directory: boolean }
interface GitStatus { inRepo: boolean; entries: GitEntry[]; truncated: boolean }
interface GitDiff { patch: string; truncated: boolean }
const listing = shallowRef<Listing | null>(null);
const git = shallowRef<GitStatus | null>(null);
const gitError = ref("");
const children = ref<Record<string, Item[]>>({});
const expanded = ref(new Set<string>());
const folderLoading = ref(new Set<string>());
const folderErrors = ref<Record<string, string>>({});
const folderGit = ref<Record<string, GitStatus>>({});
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
let closeQueue: string[] = [];
const draggedTab = ref("");
const dropTarget = ref("");
function startTabDrag(file: ThreadFileTab, event: DragEvent) {
  draggedTab.value = file.path;
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", file.path);
  }
}
function moveTab(file: ThreadFileTab, targetIndex: number) {
  const from = tabs.value.indexOf(file);
  if (from < 0 || targetIndex < 0 || targetIndex >= tabs.value.length || from === targetIndex) return;
  tabs.value.splice(from, 1);
  tabs.value.splice(targetIndex, 0, file);
}
function dropTab(target: ThreadFileTab, event: DragEvent) {
  const source = tabs.value.find(file => file.path === draggedTab.value);
  if (source) {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    let index = tabs.value.indexOf(target) + (event.clientX >= rect.left + rect.width / 2 ? 1 : 0);
    if (tabs.value.indexOf(source) < index) index--;
    moveTab(source, index);
  }
  draggedTab.value = "";
  dropTarget.value = "";
}
function closeOthers(file: ThreadFileTab) {
  closeQueue = tabs.value.filter(tab => tab !== file && !tab.saving).map(tab => tab.path);
  closeNext();
}
function closeNext() {
  const path = closeQueue.shift();
  if (!path) return;
  const file = tabs.value.find(tab => tab.path === path);
  if (!file || file.saving) { closeNext(); return; }
  if (file.dirty) {
    selectTab(file, true);
    pendingClose.value = file.path;
    void nextTick(() => document.getElementById("thread-file-keep")?.focus());
  } else void closeFile(file);
}
const cursor = ref({ line: 1, column: 1 });
const language = ref("");
const codeEditor = ref<{ focus: () => void; revealLine: (line: number, endLine?: number) => void } | null>(null);
const maxBytes = 1024 * 1024;
const shortcut = computed(() => shortcutLabel("fileSave"));
const query = ref("");
const showHidden = ref(false);
const filePanel = ref<HTMLElement | null>(null);
const fileSidebar = ref<HTMLElement | null>(null);
const sidebarWidth = ref<number | null>(null);
const resizingSidebar = ref(false);
function setSidebarWidth(width: number) {
  const available = filePanel.value?.clientWidth ?? 0;
  sidebarWidth.value = Math.max(120, Math.min(width, Math.max(120, available - 160)));
}
function resizeSidebar(event: PointerEvent) {
  if (!resizingSidebar.value || !filePanel.value) return;
  setSidebarWidth(filePanel.value.getBoundingClientRect().right - event.clientX);
}
function sidebarKey(event: KeyboardEvent) {
  if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
  event.preventDefault();
  event.stopPropagation();
  setSidebarWidth((fileSidebar.value?.offsetWidth ?? 160) + (event.key === "ArrowLeft" ? 16 : -16));
}
const limit = ref(120);
const loading = ref(false);
const error = ref("");
const resultButton = new Map<string, HTMLElement>();
let requestId = 0;
let focusFromExplorer = "";
let pendingReveal: { path: string; line: number; endLine?: number } | null = null;

const filtered = computed(() => {
  const term = query.value.trim().toLowerCase();
  const rows: { item: Item; depth: number; parent: string }[] = [];
  function visit(items: Item[], depth: number, parent: string) {
    for (const item of items) {
      if (!showHidden.value && item.name.startsWith(".")) continue;
      if (!term || item.directory || item.name.toLowerCase().includes(term)) rows.push({ item, depth, parent });
      if (item.directory && expanded.value.has(item.path)) visit(children.value[item.path] ?? [], depth + 1, item.path);
    }
  }
  if (listing.value) visit(listing.value.items, 0, listing.value.path);
  return rows;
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
    folderGit.value[path] = result;
    const folder = folderKey(path);
    if (result.inRepo) repoFolders.value.add(folder);
    else repoFolders.value.delete(folder);
  } catch (e) {
    if (id !== requestId) return;
    git.value = null;
    gitError.value = gitMessage(e);
  }
}

async function loadFolder(path: string) {
  if (folderLoading.value.has(path)) return;
  folderLoading.value.add(path);
  delete folderErrors.value[path];
  try {
    const [listingResult, gitResult] = await Promise.allSettled([
      invoke<Listing>("browse_thread_folder", { root, path }),
      invoke<GitStatus>("thread_git_status", { root, path }),
    ]);
    if (!alive) return;
    if (listingResult.status === "rejected") throw listingResult.reason;
    children.value[path] = listingResult.value.items;
    if (gitResult.status === "fulfilled") {
      folderGit.value[path] = gitResult.value;
      if (gitResult.value.inRepo) repoFolders.value.add(folderKey(path));
      else repoFolders.value.delete(folderKey(path));
    }
  } catch {
    folderErrors.value[path] = t("Folder tidak bisa dibuka. Klik untuk mencoba lagi.", "Could not open folder. Click to retry.");
  } finally {
    folderLoading.value.delete(path);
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
  for (const path of expanded.value) void loadFolder(path);
  if (diffVisible.value && editing.value) void loadDiff(editing.value);
}

function diffClass(line: string) {
  if (line.startsWith("@@")) return "bg-accent text-accent-foreground";
  if (line.startsWith("+++ ") || line.startsWith("--- ")) return "text-muted-foreground";
  if (line.startsWith("+")) return "bg-emerald-500/10 text-emerald-800 dark:text-emerald-300";
  if (line.startsWith("-")) return "bg-destructive/10 text-destructive";
  return "text-foreground";
}
function selectTab(file: ThreadFileTab, preserveCloseQueue = false) {
  if (!preserveCloseQueue) closeQueue = [];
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
  if (item.directory) {
    if (expanded.value.has(item.path) && !folderErrors.value[item.path]) expanded.value.delete(item.path);
    else { expanded.value.add(item.path); if (!children.value[item.path] || folderErrors.value[item.path]) void loadFolder(item.path); }
    return;
  }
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
function openFile(path: string, name: string, line?: number, endLine?: number) {
  const existing = tabs.value.find(file => file.path === path);
  const file = existing ?? newThreadFileTab(path, name);
  if (!existing) tabs.value.push(file);
  selectTab(file);
  closeDiff();
  pendingReveal = line ? { path: file.path, line, endLine } : null;
  focusFromExplorer = file.path;
  void nextTick(() => {
    if (pendingReveal?.path === file.path && codeEditor.value && file.loaded) {
      applyPendingReveal();
      return;
    }
    if (focusFromExplorer !== file.path) return;
    if (codeEditor.value && file.loaded) focusCodeEditor();
    else tabButton(file.path)?.focus();
  });
  if (!existing && !previewKind(file.name)) void loadFile(file);
  return file;
}
function applyPendingReveal() {
  const target = pendingReveal;
  if (!target || editing.value?.path !== target.path || !codeEditor.value) return false;
  pendingReveal = null;
  focusFromExplorer = "";
  codeEditor.value.revealLine(target.line, target.endLine);
  return true;
}
function focusCodeEditor() {
  if (applyPendingReveal()) return;
  const path = focusFromExplorer;
  if (!path || editing.value?.path !== path) return;
  void nextTick(() => {
    if (applyPendingReveal()) return;
    if (focusFromExplorer !== path) return;
    focusFromExplorer = "";
    if ([tabButton(path), resultButton.get(path)].includes(document.activeElement as HTMLElement)) codeEditor.value?.focus();
  });
}
function revealFolder(targetPath: string) {
  side.value = "files";
  const base = folderKey(listing.value?.path || root);
  const clean = folderKey(targetPath);
  if (!base || !clean) return;
  const sep = base.includes("\\") ? "\\" : "/";
  const normBase = base.replace(/\\/g, "/");
  const normClean = clean.replace(/\\/g, "/");
  const same = windowsPaths ? normClean.toLowerCase() === normBase.toLowerCase() : normClean === normBase;
  if (same) return;
  const prefix = `${normBase}/`;
  const inside = windowsPaths ? normClean.toLowerCase().startsWith(prefix.toLowerCase()) : normClean.startsWith(prefix);
  if (!inside) return;
  const segments = normClean.slice(prefix.length).split("/").filter(Boolean);
  let cur = base;
  for (const seg of segments) {
    cur = `${cur}${sep}${seg}`;
    expanded.value.add(cur);
    if (!children.value[cur] || folderErrors.value[cur]) void loadFolder(cur);
  }
}
watch(
  () => props.workspace.pendingOpen,
  (req) => {
    if (!req) return;
    props.workspace.pendingOpen = null;
    if (req.isDir) {
      revealFolder(req.path);
      return;
    }
    const name = req.path.split(/[\\/]/).filter(Boolean).pop() || req.path;
    openFile(req.path, name, req.line, req.endLine);
  },
  { immediate: true },
);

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
      refresh();
    }
  } catch (error) {
    file.error = fileEditorError(error);
  } finally {
    file.saving = false;
  }
}
function requestClose(file: ThreadFileTab) {
  closeQueue = [];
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
  if (closeQueue.length) {
    if (wasActive) {
      closeDiff();
      props.workspace.active = tabs.value[Math.min(index, tabs.value.length - 1)]?.path ?? "";
    }
    closeNext();
    return;
  }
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
const closeButton = ref<InstanceType<typeof Button> | null>(null);
onMounted(() => {
  if (props.focusOnMount) void nextTick(() => (closeButton.value?.$el as HTMLButtonElement | undefined)?.focus());
  void browse();
});
onUnmounted(() => { alive = false; requestId++; diffRequest++; resultButton.clear(); });
</script>

<template>
  <div id="agent-thread-files" ref="filePanel" class="flex min-h-0 min-w-0 flex-1 overflow-hidden" @keydown="keyboard">
    <section class="flex min-h-0 min-w-0 flex-1 flex-col bg-background" :aria-label="t('Editor kode', 'Code editor')">
      <div v-if="tabs.length" role="tablist" :aria-label="t('File terbuka', 'Open files')" class="flex h-9 shrink-0 overflow-x-auto border-b bg-muted/40 [scrollbar-width:none]">
        <ContextMenu v-for="(file, index) in tabs" :key="file.path" :modal="false">
        <ContextMenuTrigger as-child>
        <div class="group flex shrink-0 items-stretch border-r" draggable="true"
          :class="[editing === file ? 'bg-background shadow-[inset_0_2px_var(--primary)]' : 'text-muted-foreground hover:bg-muted', dropTarget === file.path && 'bg-accent', draggedTab === file.path && 'opacity-50']"
          @dragstart="startTabDrag(file, $event)"
          @dragover.prevent="dropTarget = draggedTab ? file.path : ''" @drop.prevent="dropTab(file, $event)"
          @dragend="draggedTab = ''; dropTarget = ''">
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
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem :disabled="index === 0" @select="moveTab(file, index - 1); selectTab(file)">{{ t('Pindah ke kiri', 'Move left') }}</ContextMenuItem>
          <ContextMenuItem :disabled="index === tabs.length - 1" @select="moveTab(file, index + 1); selectTab(file)">{{ t('Pindah ke kanan', 'Move right') }}</ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem :disabled="file.saving" @select="requestClose(file)">{{ t('Tutup tab', 'Close tab') }}</ContextMenuItem>
          <ContextMenuItem :disabled="!tabs.some(tab => tab !== file && !tab.saving)" @select="closeOthers(file)">{{ t('Tutup tab lain', 'Close other tabs') }}</ContextMenuItem>
        </ContextMenuContent>
        </ContextMenu>
      </div>
      <div v-if="editing" id="thread-file-document" role="tabpanel" :aria-labelledby="'thread-file-tab-' + tabs.indexOf(editing)" class="flex min-h-0 flex-1 flex-col">
        <header class="flex h-9 shrink-0 items-center gap-2 border-b px-3">
          <AppTooltip :text="editing.path"><span class="min-w-0 flex-1 truncate font-mono text-xs text-muted-foreground">{{ editing.path.split(/[\\/]/).filter(Boolean).join(" › ") }}</span></AppTooltip>
          <Button v-if="!previewKind(editing.name) && (editingInRepo || diffVisible)" variant="ghost" size="xs" class="shrink-0"
            :aria-pressed="diffVisible" :disabled="!editing.loaded" @click="toggleDiff(editing)">
            <GitCompareArrows />{{ diffVisible ? t("Kembali ke editor", "Back to editor") : t("Diff Git", "Git diff") }}
          </Button>
          <AppTooltip v-if="!previewKind(editing.name)" :text="withShortcut(t('Simpan', 'Save'), 'fileSave')">
            <Button variant="ghost" size="xs" class="shrink-0" :disabled="!editing.dirty || editing.saving || !!editing.readonly" @click="save">
              <LoaderCircle v-if="editing.saving" class="animate-spin" /><Save v-else />{{ t("Simpan", "Save") }}
            </Button>
          </AppTooltip>
        </header>
        <div v-if="pendingClose === editing.path" role="alert" class="flex flex-wrap items-center gap-2 border-b border-amber-500/25 bg-amber-500/10 px-3 py-2 text-xs">
          <span class="flex-1">{{ t("Tutup tab tanpa menyimpan perubahan?", "Close the tab without saving changes?") }}</span>
          <Button id="thread-file-keep" variant="outline" size="xs" @click="closeQueue = []; pendingClose = ''; codeEditor?.focus()">{{ t("Lanjutkan edit", "Keep editing") }}</Button>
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
        <WorkbookPreview v-else-if="previewKind(editing.name) === 'workbook'" :key="editing.path" :root="root" :path="editing.path" />
        <Preview v-else-if="previewKind(editing.name)" :key="editing.path" :root="root" :path="editing.path" :kind="previewKind(editing.name)" />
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
        <footer v-if="!previewKind(editing.name)" class="flex shrink-0 flex-wrap items-center justify-between gap-x-3 gap-y-1 border-t bg-card px-3 py-1.5 font-mono text-[10px] text-muted-foreground">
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
          <p class="mt-1 text-xs">{{ t("Pilih file dari panel di kanan untuk membuka tab.", "Select a file on the right to open it in a tab.") }}</p>
        </div>
        <Button variant="outline" size="sm" class="mx-auto" @click="emit('close')"><MessageSquare />{{ t("Kembali ke chat", "Back to chat") }}</Button>
      </div>
    </section>

    <div role="separator" aria-orientation="vertical" aria-controls="thread-file-sidebar" tabindex="0"
      :aria-label="t('Ubah lebar daftar file', 'Resize file list')"
      :aria-valuenow="fileSidebar?.offsetWidth" :aria-valuemin="120" :aria-valuemax="Math.max(120, (filePanel?.clientWidth ?? 280) - 160)"
      class="relative z-10 -mx-1 w-2 shrink-0 cursor-col-resize touch-none select-none outline-none before:absolute before:inset-y-0 before:left-1/2 before:w-px hover:before:bg-primary focus-visible:before:w-0.5 focus-visible:before:bg-ring"
      @pointerdown="resizingSidebar = true; ($event.currentTarget as HTMLElement).setPointerCapture($event.pointerId)"
      @pointermove="resizeSidebar" @pointerup="resizingSidebar = false" @pointercancel="resizingSidebar = false"
      @dblclick="sidebarWidth = null" @keydown="sidebarKey"
    />

    <aside
      id="thread-file-sidebar" ref="fileSidebar"
      :aria-label="t('File thread', 'Thread files')"
      :style="sidebarWidth === null ? undefined : { width: `${sidebarWidth}px`, maxWidth: 'calc(100% - 160px)' }"
      class="flex min-h-0 w-[clamp(12rem,30%,21rem)] max-w-[max(120px,calc(100%_-_160px))] shrink-0 flex-col overflow-hidden border-l bg-card"
    >
      <header class="flex shrink-0 items-center gap-1.5 border-b px-2.5 py-1.5">
        <span class="grid size-7 shrink-0 place-items-center rounded-md bg-accent text-accent-foreground">
          <FolderOpen aria-hidden="true" class="size-4" />
        </span>
        <div class="min-w-0 flex-1">
          <h2 class="text-xs font-semibold">{{ t("File thread", "Thread files") }}</h2>
          <AppTooltip :text="listing?.path || cwd"><p class="truncate font-mono text-[10px] text-muted-foreground">{{ folderName }}</p></AppTooltip>
        </div>
        <AppTooltip :text="t('Segarkan file', 'Refresh files')">
          <Button
            variant="ghost" size="icon-xs" :disabled="loading"
            :aria-label="t('Segarkan file', 'Refresh files')"
            @click="refresh"
          ><RefreshCw /></Button>
        </AppTooltip>
        <AppTooltip :text="t('Tutup panel file', 'Close files panel')">
          <Button
            ref="closeButton"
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
            :aria-label="t('Filter file yang dimuat', 'Filter loaded files')"
            :placeholder="t('Filter file yang dimuat…', 'Filter loaded files…')"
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
      <div class="overlay-scroll min-h-0 flex-1 overflow-y-auto pb-2 ps-2">
        <ul class="space-y-px" :aria-busy="loading">
          <li v-for="{ item, depth, parent } in shown" :key="item.path">
            <AppTooltip :text="item.path">
              <Button
                :ref="(el) => storeButton(item.path, el)" variant="ghost" size="xs" type="button"
                class="group/file h-7 w-full min-w-0 justify-start gap-2 text-left font-normal"
                :style="{ paddingLeft: `${8 + depth * 16}px` }"
                :aria-expanded="item.directory ? expanded.has(item.path) : undefined"
                :aria-current="editing?.path === item.path ? 'true' : undefined"
                :class="editing?.path === item.path && 'bg-accent text-accent-foreground'"
                @click="openItem(item)"
              >
                <LoaderCircle v-if="item.directory && folderLoading.has(item.path)" class="size-3 animate-spin" />
                <ChevronDown v-else-if="item.directory && expanded.has(item.path)" class="size-3" />
                <ChevronRight v-else-if="item.directory" class="size-3" />
                <span v-else class="w-3 shrink-0" />
                <WorkspaceFileIcon :name="item.name" :directory="item.directory" class="size-4 shrink-0" />
                <span class="min-w-0 flex-1 truncate">{{ item.name }}</span>
                <span v-if="tabs.some(tab => tab.path === item.path && tab.dirty)" class="size-1.5 rounded-full bg-amber-500" :aria-label="t('Belum disimpan', 'Unsaved')" />
                <template v-for="status in [folderGit[parent]?.entries.find(entry => entry.name === item.name)]" :key="status?.code">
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
            <p v-if="folderErrors[item.path] && expanded.has(item.path)" role="alert" class="px-2 text-xs text-destructive">{{ folderErrors[item.path] }}</p>
            <p v-else-if="item.directory && expanded.has(item.path) && children[item.path]?.length === 0" class="px-4 text-xs text-muted-foreground">{{ t('Folder kosong', 'Empty folder') }}</p>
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
  </div>
</template>
