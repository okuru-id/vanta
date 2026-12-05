<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { ChevronRight, ChevronsDownUp, ChevronsUpDown, Folder, FolderOpen, GitBranch, RotateCw, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { useDb } from "@/lib/db";
import { gitBranchHeader, gitBranchName } from "@/lib/git";

/** Perubahan git di folder thread: branch, file berubah, dan diff file yang dipilih. */
const props = defineProps<{ cwd: string }>();
const emit = defineEmits<{ close: []; branch: [name: string, cwd: string] }>();

const status = ref("");
const error = ref("");
const loading = ref(false);
const picked = ref("");
const diff = ref("");

const branch = computed(() => gitBranchHeader(status.value));
const files = computed(() =>
  (status.value || "")
    .split("\n")
    .slice(1)
    .filter(Boolean)
    .map((line) => ({ code: line.slice(0, 2).trim(), path: line.slice(3).split(" -> ").pop()!.replace(/^"|"$/g, "") })),
);
/** Pohon folder dari daftar file; folder dengan satu anak folder digabung (a/b). */
interface Node { name: string; key: string; dirs: Map<string, Node>; files: { name: string; path: string; code: string }[] }
const closed = ref(new Set<string>());
const rows = computed(() => {
  const root: Node = { name: "", key: "", dirs: new Map(), files: [] };
  for (const f of files.value) {
    const parts = f.path.split("/");
    let node = root;
    for (const part of parts.slice(0, -1)) {
      const key = node.key ? `${node.key}/${part}` : part;
      if (!node.dirs.has(part)) node.dirs.set(part, { name: part, key, dirs: new Map(), files: [] });
      node = node.dirs.get(part)!;
    }
    node.files.push({ name: parts.at(-1)!, path: f.path, code: f.code });
  }
  const out: ({ depth: number } & ({ dir: Node } | { file: Node["files"][number] }))[] = [];
  const walk = (node: Node, depth: number) => {
    for (let dir of [...node.dirs.values()].sort((a, b) => a.name.localeCompare(b.name))) {
      let name = dir.name;
      while (dir.dirs.size === 1 && !dir.files.length) {
        dir = [...dir.dirs.values()][0];
        name += "/" + dir.name;
      }
      out.push({ depth, dir: { ...dir, name } });
      if (!closed.value.has(dir.key)) walk(dir, depth + 1);
    }
    for (const file of node.files.sort((a, b) => a.name.localeCompare(b.name))) out.push({ depth, file });
  };
  walk(root, 0);
  return out;
});
function toggle(key: string) {
  const next = new Set(closed.value);
  if (!next.delete(key)) next.add(key);
  closed.value = next;
}
/** Semua folder (tiap prefix path), untuk ciutkan/bentangkan semua. */
const dirKeys = computed(() => [...new Set(files.value.flatMap((f) => f.path.split("/").slice(0, -1).map((_, i, a) => a.slice(0, i + 1).join("/"))))]);
const allClosed = computed(() => dirKeys.value.length > 0 && dirKeys.value.every((k) => closed.value.has(k)));
const toggleAll = () => (closed.value = new Set(allClosed.value ? [] : dirKeys.value));
const tone = (code: string) =>
  code.includes("D") ? "text-destructive" : code === "??" || code.includes("A") ? "text-success" : "text-warning";

async function refresh() {
  const cwd = props.cwd;
  loading.value = true;
  try {
    status.value = await invoke<string>("agent_git", { cwd });
    error.value = "";
    emit("branch", gitBranchName(status.value), cwd);
    if (picked.value) await show(picked.value);
  } catch (e) {
    status.value = "";
    error.value = String(e);
    emit("branch", "", cwd);
  } finally {
    loading.value = false;
  }
}

async function show(path: string) {
  picked.value = path;
  try {
    diff.value = await invoke<string>("agent_git", { cwd: props.cwd, path });
  } catch (e) {
    diff.value = String(e);
  }
}

watch(() => props.cwd, () => { picked.value = ""; refresh(); }, { immediate: true });
// Agent bisa mengubah file kapan saja.
const timer = setInterval(() => !loading.value && refresh(), 5000);
onUnmounted(() => clearInterval(timer));

/** Tinggi daftar file (px) saat diff terbuka; 0 = 40% panel. */
const listHeight = useDb<number>("vanta-agent-git-list", 0);
const box = ref<HTMLElement>();
const dragging = ref(false);
let startY = 0;
let startH = 0;
const clampList = (h: number) => Math.round(Math.max(48, Math.min((box.value?.clientHeight ?? 400) - 120, h)));
const listStyle = computed(() => (picked.value && listHeight.value ? { height: `${listHeight.value}px` } : undefined));
function grab(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  startY = e.clientY;
  startH = (e.currentTarget as HTMLElement).previousElementSibling?.clientHeight ?? 0;
  dragging.value = true;
}
function drag(e: PointerEvent) {
  if (!dragging.value || !(e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) return;
  listHeight.value = clampList(startH + e.clientY - startY);
}
function onSeparatorKey(e: KeyboardEvent) {
  const h = (e.currentTarget as HTMLElement).previousElementSibling?.clientHeight ?? 0;
  if (e.key === "ArrowUp") listHeight.value = clampList(h - 16);
  else if (e.key === "ArrowDown") listHeight.value = clampList(h + 16);
  else if (e.key === "Enter" || e.key === " ") listHeight.value = 0;
  else return;
  e.preventDefault();
}

const lineClass = (line: string) =>
  line.startsWith("+++") || line.startsWith("---") ? "text-muted-foreground"
  : line.startsWith("+") ? "bg-success/10 text-success"
  : line.startsWith("-") ? "bg-destructive/10 text-destructive"
  : line.startsWith("@@") ? "text-primary"
  : "";
</script>

<template>
  <section ref="box" class="flex min-h-0 flex-col border-l bg-background">
    <header class="flex h-10 shrink-0 items-center gap-1.5 border-b px-2.5 text-xs">
      <GitBranch class="size-4 shrink-0 text-accent-foreground" />
      <span class="min-w-0 flex-1 truncate font-semibold" :title="branch">{{ branch || "Git" }}</span>
      <Button
        v-if="dirKeys.length"
        size="icon-xs"
        variant="ghost"
        :aria-label="allClosed ? t('Bentangkan semua', 'Expand all') : t('Ciutkan semua', 'Collapse all')"
        :title="allClosed ? t('Bentangkan semua', 'Expand all') : t('Ciutkan semua', 'Collapse all')"
        @click="toggleAll"
      >
        <component :is="allClosed ? ChevronsUpDown : ChevronsDownUp" />
      </Button>
      <Button size="icon-xs" variant="ghost" :aria-label="t('Muat ulang', 'Refresh')" :title="t('Muat ulang', 'Refresh')" @click="refresh">
        <RotateCw :class="loading && 'animate-spin'" />
      </Button>
      <Button size="icon-xs" variant="ghost" :aria-label="t('Tutup', 'Close')" :title="t('Tutup', 'Close')" @click="$emit('close')"><X /></Button>
    </header>
    <p v-if="error" class="p-3 text-xs text-muted-foreground">{{ error }}</p>
    <p v-else-if="!files.length" class="p-3 text-xs text-muted-foreground">{{ t("Tidak ada perubahan.", "No changes.") }}</p>
    <div
      v-else
      class="overflow-y-auto p-1"
      :class="!picked ? 'min-h-0 flex-1' : listHeight ? 'shrink-0' : 'max-h-[40%] shrink-0'"
      :style="listStyle"
    >
      <template v-for="row in rows" :key="'dir' in row ? 'd:' + row.dir.key : row.file.path">
        <Button
          v-if="'dir' in row"
          variant="ghost"
          size="sm"
          class="h-6 w-full justify-start gap-1 pr-2 text-xs text-foreground/80"
          :style="{ paddingLeft: `${0.5 + row.depth * 0.75}rem` }"
          :title="row.dir.key"
          @click="toggle(row.dir.key)"
        >
          <ChevronRight class="size-3 text-muted-foreground transition-transform" :class="!closed.has(row.dir.key) && 'rotate-90'" />
          <component :is="closed.has(row.dir.key) ? Folder : FolderOpen" class="size-3.5 text-accent-foreground" />
          <span class="min-w-0 truncate">{{ row.dir.name }}</span>
        </Button>
        <Button
          v-else
          variant="ghost"
          size="sm"
          class="h-6 w-full justify-start gap-1.5 pr-2 text-xs"
          :class="picked === row.file.path && 'bg-accent text-accent-foreground'"
          :style="{ paddingLeft: `${1.25 + row.depth * 0.75}rem` }"
          :title="row.file.path"
          @click="show(row.file.path)"
        >
          <span class="min-w-0 flex-1 truncate text-left">{{ row.file.name }}</span>
          <span class="w-3 shrink-0 text-center font-mono font-bold" :class="tone(row.file.code)">{{ row.file.code === "??" ? "U" : row.file.code[0] }}</span>
        </Button>
      </template>
    </div>
    <div
      v-if="picked && files.length && !error"
      role="separator"
      aria-orientation="horizontal"
      tabindex="0"
      :aria-label="t('Ubah tinggi daftar file', 'Resize file list')"
      :title="t('Geser untuk ubah tinggi · Klik 2x untuk reset', 'Drag to resize · Double-click to reset')"
      class="relative z-10 -my-1 h-2 shrink-0 cursor-row-resize touch-none select-none outline-none before:absolute before:inset-x-0 before:top-1/2 before:h-px before:-translate-y-1/2 before:transition-colors focus-visible:before:h-0.5 focus-visible:before:bg-primary"
      :class="dragging ? 'before:h-0.5 before:bg-primary' : 'before:bg-border hover:before:h-0.5 hover:before:bg-primary/70'"
      @mousedown.prevent
      @pointerdown="grab"
      @pointermove="drag"
      @pointerup="dragging = false"
      @pointercancel="dragging = false"
      @dblclick="listHeight = 0"
      @keydown="onSeparatorKey"
    />
    <pre v-if="picked" class="min-h-0 flex-1 overflow-auto py-1 font-mono text-[11px] leading-[1.6]"><div v-for="(line, i) in diff.split('\n')" :key="i" class="min-w-max px-3" :class="lineClass(line)">{{ line || " " }}</div></pre>
  </section>
</template>
