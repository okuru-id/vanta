<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import SpinIcon from "@/components/SpinIcon.vue";
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { ChevronRight, ChevronsDownUp, ChevronsUpDown, Folder, FolderOpen, GitBranch, RotateCw } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { gitBranchHeader } from "@/lib/git";

/** Perubahan git di folder thread: branch dan file berubah. Klik file untuk membukanya di editor Thread files. */
const props = defineProps<{ cwd: string; visible: boolean }>();
const emit = defineEmits<{ open: [path: string] }>();

const status = ref("");
const error = ref("");
const loading = ref(false);
const picked = ref("");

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
  } catch (e) {
    status.value = "";
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}

function show(path: string) {
  picked.value = path;
  emit("open", path);
}

watch(() => props.cwd, () => { picked.value = ""; });
watch([() => props.visible, () => props.cwd], ([visible], _, onCleanup) => {
  if (!visible) return;
  void refresh();
  const timer = setInterval(() => !loading.value && refresh(), 5000);
  onCleanup(() => clearInterval(timer));
}, { immediate: true });

</script>

<template>
  <section class="flex min-h-0 flex-col">
    <header class="flex h-8 shrink-0 items-center gap-1.5 px-2.5 text-xs">
      <GitBranch class="size-4 shrink-0 text-accent-foreground" />
      <AppTooltip :text="branch"><span class="min-w-0 flex-1 truncate font-semibold">{{ branch || "Git" }}</span></AppTooltip>
      <AppTooltip v-if="dirKeys.length" :text="allClosed ? t('Bentangkan semua', 'Expand all') : t('Ciutkan semua', 'Collapse all')">
        <Button
          size="icon-xs"
          variant="ghost"
          :aria-label="allClosed ? t('Bentangkan semua', 'Expand all') : t('Ciutkan semua', 'Collapse all')"
          @click="toggleAll"
        >
          <component :is="allClosed ? ChevronsUpDown : ChevronsDownUp" />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Muat ulang', 'Refresh')">
        <Button size="icon-xs" variant="ghost" class="transition-colors" :aria-label="t('Muat ulang', 'Refresh')" @click="refresh">
          <SpinIcon :spinning="loading"><RotateCw /></SpinIcon>
        </Button>
      </AppTooltip>
    </header>
    <p v-if="error" class="p-3 text-xs text-muted-foreground">{{ error }}</p>
    <p v-else-if="!files.length" class="p-3 text-xs text-muted-foreground">{{ t("Tidak ada perubahan.", "No changes.") }}</p>
    <div
      v-else
      class="overlay-scroll min-h-0 flex-1 overflow-y-auto py-1 ps-1"
    >
      <template v-for="row in rows" :key="'dir' in row ? 'd:' + row.dir.key : row.file.path">
        <AppTooltip v-if="'dir' in row" :text="row.dir.key">
          <Button
            variant="ghost"
            size="sm"
            class="h-6 w-full justify-start gap-1 pr-2 text-xs text-foreground/80"
            :style="{ paddingLeft: `${0.5 + row.depth * 0.75}rem` }"
            @click="toggle(row.dir.key)"
          >
            <ChevronRight class="size-3 text-muted-foreground transition-transform" :class="!closed.has(row.dir.key) && 'rotate-90'" />
            <component :is="closed.has(row.dir.key) ? Folder : FolderOpen" class="size-3.5 text-accent-foreground" />
            <span class="min-w-0 truncate">{{ row.dir.name }}</span>
          </Button>
        </AppTooltip>
        <AppTooltip v-else :text="row.file.path">
          <Button
            variant="ghost"
            size="sm"
            class="h-6 w-full justify-start gap-1.5 pr-2 text-xs"
            :class="picked === row.file.path && 'bg-accent text-accent-foreground'"
            :style="{ paddingLeft: `${1.25 + row.depth * 0.75}rem` }"
            @click="show(row.file.path)"
          >
            <span class="min-w-0 flex-1 truncate text-left">{{ row.file.name }}</span>
            <span class="w-3 shrink-0 text-center font-mono font-bold" :class="tone(row.file.code)">{{ row.file.code === "??" ? "U" : row.file.code[0] }}</span>
          </Button>
        </AppTooltip>
      </template>
    </div>
  </section>
</template>
