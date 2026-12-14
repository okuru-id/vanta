<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { CaseSensitive, ChevronDown, ChevronRight, Search } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import WorkspaceFileIcon from "@/components/WorkspaceFileIcon.vue";
import { t } from "@/lib/i18n";
import type { ThreadSearchFile, ThreadSearchMatch, ThreadSearchResults } from "@/lib/threadFileTabs";

const props = defineProps<{ root: string; mode: "files" | "text"; includeHidden: boolean; refresh?: number }>();
const emit = defineEmits<{ open: [file: ThreadSearchFile, match?: ThreadSearchMatch] }>();
const id = useId();
const query = ref("");
const caseSensitive = ref(false);
const files = ref<ThreadSearchFile[]>([]);
const matches = ref<ThreadSearchMatch[]>([]);
const collapsed = ref(new Set<string>());
const selected = ref(-1);
const busy = ref(false);
const failed = ref(false);
const truncated = ref(false);
const input = ref<InstanceType<typeof InputGroupInput>>();
const groups = computed(() => {
  const files = new Map<string, { file: ThreadSearchFile; matches: ThreadSearchMatch[] }>();
  for (const match of matches.value) {
    let group = files.get(match.file.path);
    if (!group) {
      group = { file: match.file, matches: [] };
      files.set(match.file.path, group);
    }
    group.matches.push(match);
  }
  return [...files.values()];
});
const label = computed(() => props.mode === "files"
  ? t("Cari nama atau path file", "Find by file name or path")
  : t("Cari isi file di proyek", "Search file contents in the project"));

watch([query, caseSensitive, () => props.root, () => props.includeHidden, () => props.refresh], (_, __, onCleanup) => {
  const term = props.mode === "files" ? query.value.trim() : query.value;
  files.value = [];
  matches.value = [];
  collapsed.value.clear();
  selected.value = -1;
  failed.value = false;
  truncated.value = false;
  busy.value = props.mode === "files" || !!term;
  if (!busy.value) return;
  let stale = false;
  const args = { root: props.root, query: term, includeHidden: props.includeHidden };
  const timer = setTimeout(async () => {
    try {
      if (props.mode === "files") {
        const result = await invoke<ThreadSearchResults<ThreadSearchFile>>("thread_search_files", args);
        if (stale) return;
        files.value = result.items;
        selected.value = files.value.length ? 0 : -1;
        truncated.value = result.truncated;
      } else {
        const result = await invoke<ThreadSearchResults<ThreadSearchMatch>>("thread_search_text", { ...args, caseSensitive: caseSensitive.value });
        if (stale) return;
        matches.value = result.items;
        truncated.value = result.truncated;
      }
    } catch {
      if (!stale) failed.value = true;
    } finally {
      if (!stale) busy.value = false;
    }
  }, query.value ? 220 : 0);
  onCleanup(() => { stale = true; clearTimeout(timer); });
}, { immediate: true });

function optionId(index: number) { return `${id}-file-${index}`; }
function quickKeys(event: KeyboardEvent) {
  if (event.isComposing || props.mode !== "files" || !files.value.length) return;
  if (event.key === "Enter") {
    const file = files.value[selected.value];
    if (file) {
      event.preventDefault();
      emit("open", file);
    }
  } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    const step = event.key === "ArrowDown" ? 1 : -1;
    selected.value = (selected.value + step + files.value.length) % files.value.length;
    void nextTick(() => document.getElementById(optionId(selected.value))?.scrollIntoView({ block: "nearest" }));
  }
}
function focus() {
  const field = input.value?.$el as HTMLInputElement | undefined;
  field?.focus();
  field?.select();
}
function toggle(path: string) {
  if (collapsed.value.has(path)) collapsed.value.delete(path);
  else collapsed.value.add(path);
}
defineExpose({ focus });
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="flex min-w-0 items-center gap-1.5 p-2">
      <InputGroup class="h-8 min-w-0 flex-1">
        <InputGroupAddon><Search class="size-3.5" /></InputGroupAddon>
        <InputGroupInput
          ref="input" v-model="query" class="text-xs" type="text" autocomplete="off" spellcheck="false" maxlength="512"
          :aria-label="label" :placeholder="label" :role="mode === 'files' ? 'combobox' : undefined"
          :aria-autocomplete="mode === 'files' ? 'list' : undefined" :aria-controls="mode === 'files' ? id : undefined"
          :aria-expanded="mode === 'files' ? files.length > 0 : undefined"
          :aria-activedescendant="mode === 'files' && selected >= 0 ? optionId(selected) : undefined"
          @keydown="quickKeys"
        />
      </InputGroup>
      <Button v-if="mode === 'text'" variant="ghost" size="icon-xs"
        :aria-pressed="caseSensitive" :aria-label="t('Cocokkan huruf besar/kecil', 'Match case')"
        :title="t('Cocokkan huruf besar/kecil', 'Match case')" @click="caseSensitive = !caseSensitive">
        <CaseSensitive />
      </Button>
    </div>
    <p v-if="busy" role="status" class="px-3 pb-2 text-xs text-muted-foreground">{{ t("Mencari…", "Searching…") }}</p>
    <p v-else-if="failed" role="alert" class="px-3 pb-2 text-xs text-destructive">{{ t("Pencarian proyek gagal.", "Project search failed.") }}</p>
    <p v-else-if="!(files.length || matches.length) && (query || mode === 'files')" role="status" class="px-3 pb-2 text-xs text-muted-foreground">
      {{ truncated ? t("Tidak ada hasil dalam cakupan pencarian.", "No results within the search limit.") : t("Tidak ada hasil.", "No results.") }}
    </p>
    <p v-if="truncated && (files.length || matches.length)" role="status" class="px-3 pb-2 text-xs text-muted-foreground">
      {{ t("Hasil dibatasi. Persempit pencarian untuk melihat lebih banyak.", "Results are limited. Narrow the search to see more.") }}
    </p>
    <div v-if="mode === 'files'" :id="id" role="listbox" :aria-label="t('File proyek', 'Project files')"
      class="overlay-scroll max-h-[min(22rem,55vh)] overflow-y-auto px-2 pb-2">
      <Button v-for="(file, index) in files" :id="optionId(index)" :key="file.path" type="button" role="option" tabindex="-1"
        :aria-selected="index === selected" variant="ghost" size="sm"
        class="flex w-full min-w-0 justify-start text-left font-normal" :class="index === selected && 'bg-accent text-accent-foreground'"
        @mousedown.prevent @click="emit('open', file)">
        <WorkspaceFileIcon :name="file.name" />
        <span class="shrink-0 max-w-[55%] truncate">{{ file.name }}</span>
        <span class="min-w-0 truncate text-xs text-muted-foreground">{{ file.relativePath }}</span>
      </Button>
    </div>
    <div v-else class="overlay-scroll min-h-0 flex-1 overflow-y-auto px-2 pb-2">
      <div v-for="group in groups" :key="group.file.path" class="mb-1">
        <Button variant="ghost" size="xs" class="w-full min-w-0 justify-start text-left"
          :aria-expanded="!collapsed.has(group.file.path)" :title="group.file.relativePath" @click="toggle(group.file.path)">
          <ChevronRight v-if="collapsed.has(group.file.path)" /><ChevronDown v-else />
          <WorkspaceFileIcon :name="group.file.name" />
          <span class="min-w-0 flex-1 truncate">{{ group.file.relativePath }}</span>
          <span class="text-muted-foreground">{{ group.matches.length }}</span>
        </Button>
        <div v-if="!collapsed.has(group.file.path)">
          <Button v-for="match in group.matches" :key="`${match.line}:${match.column}`" variant="ghost" size="xs"
            class="w-full min-w-0 justify-start pl-6 text-left font-mono font-normal"
            :title="`${match.line}:${match.column} ${match.preview}`" @click="emit('open', match.file, match)">
            <span class="shrink-0 text-muted-foreground">{{ match.line }}:{{ match.column }}</span>
            <span class="min-w-0 truncate whitespace-pre">{{ match.preview }}</span>
          </Button>
        </div>
      </div>
    </div>
  </div>
</template>
