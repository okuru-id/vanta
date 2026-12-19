<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, watch } from "vue";
import { useMediaQuery } from "@vueuse/core";
import { ArrowLeft, Ellipsis, LoaderCircle, PanelRight, RefreshCw, X } from "@lucide/vue";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Combobox, ComboboxInput } from "@/components/ui/combobox";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { t } from "@/lib/i18n";
import { isMac } from "@/lib/os";
import { locked } from "@/lib/master";
import { fileRevision, useGlobalSearch } from "@/lib/global-search/useGlobalSearch";
import { inScope, keyOf } from "@/lib/global-search/ranking";
import type { FileSearchBatch, FileSearchFolder, Operation, Resources, Scope, SearchResult } from "@/lib/global-search/types";
import SearchFilters from "./SearchFilters.vue";
import SearchResults from "./SearchResults.vue";
import SearchPreview from "./SearchPreview.vue";

const props = defineProps<{ data: Resources; initial: Scope; initialFolder?: FileSearchFolder }>();
const emit = defineEmits<{ run: [item: SearchResult, operation: Operation, folder?: FileSearchFolder]; showFiles: [batch: FileSearchBatch] }>();
const open = defineModel<boolean>("open", { required: true });
const folder = shallowRef<FileSearchFolder>();
const { query, tab, connecting, parsed, expanded, labels, results, errors, pending, groups, record,
  scopedFolder, folderChanged, batch, canRecurse, recursiveFolder, recursiveQuery, truncated,
} = useGlobalSearch(props.data, open, folder);
const list = ref<InstanceType<typeof SearchResults>>();
const input = ref<{ $el: HTMLElement }>();
const focus = () => input.value?.$el.querySelector("input")?.focus();
const active = ref("");
const preview = ref(false);
const desktop = useMediaQuery("(min-width: 1024px)");
const menu = ref(false);
const selected = computed(() => results.value.find(r => r.key === active.value)?.row);
const withPreview = computed(() => preview.value && !!selected.value?.preview);
const primary = computed(() => selected.value?.primary ?? "open");
const previewAction = computed(() => selected.value?.actions?.find(a => ["connect","disconnect","resume","new"].includes(a)) || primary.value);
const operations = computed<Record<Operation,string>>(() => ({
  open: t("Buka", "Open"), edit: t("Edit", "Edit"), run: t("Jalankan", "Run"),
  duplicate: t("Duplikat profil", "Duplicate profile"),
  new: t("Sesi baru", "New session"), resume: t("Lanjutkan sesi", "Resume session"),
  connect: t("Sambungkan", "Connect"), disconnect: t("Putuskan", "Disconnect"),
  workspace: t("Buka ruang kerja", "Open workspace"), reveal: t("Tampilkan di File", "Reveal in Files"),
  copy: selected.value?.kind === "files" ? t("Salin lokasi", "Copy path") : selected.value?.kind === "ssh" ? t("Salin hostname", "Copy hostname") : t("Salin snippet", "Copy snippet"),
  filter: t("Cari", "Search"), more: t("Tampilkan lagi", "Show more"), clear: t("Hapus riwayat", "Clear history"),
}));
const visibleErrors = computed(() => errors.value.filter(e => inScope(parsed.value.scope, e.kind)));
const loading = computed(() => pending.value.some(kind => inScope(parsed.value.scope, kind)));
const total = computed(() => [...groups.value.values()].reduce((sum, items) => sum + items.length, 0));
const mod = isMac ? "Cmd" : "Ctrl";
let origin: HTMLElement | null = null;
let queued: { item: SearchResult; op: Operation; folder?: FileSearchFolder } | { batch: FileSearchBatch } | undefined;
let moved = false;
watch(open, value => {
  if (!value) return;
  origin = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  queued = undefined;
  preview.value = menu.value = false;
  query.value = "";
  folder.value = props.initialFolder;
  tab.value = props.initial;
  moved = false;
}, { immediate: true, flush: "sync" });
watch([query, tab], () => { moved = false; menu.value = false; }, { flush: "sync" });
watch(results, rows => {
  if (!moved || !rows.some(r => r.key === active.value && !r.row.disabled)) {
    active.value = rows.find(r => !r.row.disabled)?.key || "";
    menu.value = false;
  }
}, { immediate: true });
function change(scope: Scope) {
  query.value = query.value.trimStart().slice(parsed.value.prefix.length).trimStart();
  tab.value = scope;
  connecting.value = false;
  if (!document.activeElement?.matches('[role="tab"]:focus-visible')) nextTick(focus);
}
function choose(item: SearchResult, op: Operation = item.primary || "open") {
  if (locked.value || !open.value || item.disabled) return;
  menu.value = false;
  if (op === "more") {
    moved = true;
    const previous = expanded.value[item.id] || 5;
    expanded.value[item.id] = previous + 25;
    const row = groups.value.get(item.id)?.[previous];
    if (row) active.value = keyOf(row);
    return;
  }
  if (op === "filter") {
    connecting.value = item.id === "connect-vpn";
    tab.value = item.scope || "all";
    query.value = item.id.startsWith("history-") ? item.title.replace(/^([>@#/:?])/, "\\$1") : "";
    nextTick(focus);
    return;
  }
  if (op !== "clear") record(item);
  const source = item.file && (scopedFolder.value ?? (item.file.server ? props.data.files.remote : undefined));
  queued = { item, op, folder: source };
  open.value = false;
}
function showFiles() {
  if (!batch.value || locked.value || !open.value) return;
  queued = { batch: batch.value };
  open.value = false;
}
function afterClose(event: Event) {
  event.preventDefault();
  if (open.value) return;
  const action = queued;
  queued = undefined;
  if (!locked.value) origin?.focus({ preventScroll: true });
  origin = null;
  query.value = "";
  folder.value = undefined;
  if (!action || locked.value) return;
  if ("batch" in action) emit("showFiles", action.batch);
  else emit("run", action.item, action.op, action.folder);
}
function showMenu(item?: SearchResult) {
  if (!item || item.disabled || !item.actions?.length) return;
  moved = true;
  active.value = keyOf(item);
  menu.value = true;
}
function keydown(e: KeyboardEvent) {
  if (e.isComposing || e.keyCode === 229) { e.stopPropagation(); return; }
  if (menu.value) return;
  if (e.key === "Enter" && e.target instanceof HTMLElement && e.target.matches('[role="tab"]')) {
    e.preventDefault();
    e.stopPropagation();
    focus();
    return;
  }
  if (!(e.target instanceof HTMLInputElement)) return;
  if (["ArrowDown", "ArrowUp", "PageUp", "PageDown"].includes(e.key)) moved = true;
  if (e.key === "Backspace" && !query.value && tab.value !== "all") change("all");
  if (e.key !== "Enter" || e.altKey) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.repeat || !selected.value) return;
  if (isMac ? e.metaKey : e.ctrlKey) showMenu(selected.value);
  else if (!e.metaKey && !e.ctrlKey) choose(selected.value);
}
function escape(e: KeyboardEvent) {
  e.preventDefault();
  if (menu.value || e.isComposing || e.keyCode === 229) return;
  if (!desktop.value && withPreview.value) {
    preview.value = false;
    nextTick(focus);
  } else open.value = false;
}
function refocus() {
  focus();
  nextTick(() => list.value?.restoreHighlight());
}
function onHighlight(payload?: { value: unknown }) {
  if (payload && !menu.value && typeof payload.value === "string") active.value = payload.value;
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent :show-close-button="false" data-global-search
      class="flex min-h-0 flex-col gap-0 overflow-hidden rounded-[14px] border bg-popover p-0 text-popover-foreground shadow-lg"
      :class="desktop && withPreview ? 'sm:max-w-[960px]' : 'sm:max-w-[680px]'"
      @open-auto-focus.prevent="focus" @close-auto-focus="afterClose" @escape-key-down="escape" @keydown.capture="keydown">
      <DialogTitle class="sr-only">{{ t("Pencarian global", "Global search") }}</DialogTitle>
      <DialogDescription class="sr-only">{{ t("Pilih dengan panah, Enter untuk membuka, Esc untuk menutup.", "Use arrows to navigate, Enter to open, Escape to close.") }}</DialogDescription>
      <Combobox :open="true" ignore-filter loop :reset-search-term-on-blur="false" :reset-search-term-on-select="false"
        class="flex min-h-0 flex-1 flex-col" @highlight="onHighlight">
        <div class="flex shrink-0 items-center gap-1 border-b focus-within:border-ring/70 px-3 [&>[data-slot=command-input-wrapper]]:h-[52px] [&>[data-slot=command-input-wrapper]]:min-w-0 [&>[data-slot=command-input-wrapper]]:flex-1 [&>[data-slot=command-input-wrapper]]:gap-3 [&>[data-slot=command-input-wrapper]]:border-0 [&>[data-slot=command-input-wrapper]]:px-1">
          <ComboboxInput ref="input" v-model="query" @focus="list?.restoreHighlight()" class="min-w-0 text-[15px]" :aria-label="t('Pencarian global', 'Global search')" :placeholder="t('Cari apa saja...', 'Search anything...')" spellcheck="false" />
          <LoaderCircle v-if="loading" class="size-4 animate-spin text-muted-foreground motion-reduce:animate-none" />
          <Button v-if="query" size="icon-sm" variant="ghost" :aria-label="t('Hapus pencarian', 'Clear search')" @click="query = ''; focus()"><X /></Button>
          <Button variant="ghost" size="sm" class="px-1.5 text-xs text-muted-foreground" :aria-label="t('Tutup', 'Close')" @click="open = false"><kbd class="hidden rounded border px-1.5 text-[10px] sm:block">Esc</kbd><ArrowLeft class="sm:hidden" /></Button>
        </div>
        <SearchFilters :labels="labels" :scope="parsed.scope" @change="change">
          <Button v-if="parsed.scope === 'files' && !scopedFolder" size="icon-sm" variant="ghost" :aria-label="t('Muat ulang indeks', 'Refresh index')" @click="fileRevision++"><RefreshCw /></Button>
          <Button v-if="selected?.preview || preview" size="icon-sm" variant="ghost" :aria-pressed="preview" :aria-label="t('Pratinjau', 'Preview')" :disabled="!selected?.preview" :class="preview && 'bg-accent'" @click="preview = !preview"><PanelRight /></Button>
        </SearchFilters>
        <div v-if="connecting" class="flex shrink-0 items-center justify-between px-4 text-xs text-muted-foreground">
          {{ t("Pilih VPN untuk disambungkan", "Choose a VPN to connect") }}
          <Button size="sm" variant="link" @click="change('vpn')">{{ t("Batal", "Cancel") }}</Button>
        </div>
        <div v-for="(error,i) in visibleErrors" :key="i" class="flex shrink-0 items-center gap-2 px-4 py-1 text-xs" role="alert">
          {{ t("Gagal memuat", "Could not load") }} {{ labels[error.kind] }}
          <Button size="sm" variant="link" @click="focus(); error.retry()">{{ t("Coba lagi", "Retry") }}</Button>
        </div>
        <div v-if="scopedFolder" class="flex shrink-0 items-center gap-2 border-b px-3 text-xs text-muted-foreground">
          <span v-if="folderChanged" role="status">{{ t("Folder sudah berganti.", "The folder has changed.") }}</span>
          <span v-else class="truncate" :title="scopedFolder.path">{{ scopedFolder.path }}</span>
          <Button variant="link" size="sm" class="ml-auto shrink-0" @click="folder = undefined; focus()">{{ t("Semua lokasi", "All locations") }}</Button>
        </div>
        <div v-if="parsed.scope === 'files' && (canRecurse || truncated)" class="flex shrink-0 items-center gap-2 px-3 text-xs text-muted-foreground">
          <span v-if="truncated">{{ t("Indeks dibatasi", "Index limited") }}</span>
          <Button v-if="canRecurse" variant="link" size="sm" :disabled="!!recursiveQuery" @click="focus(); recursiveQuery = parsed.text">
            {{ recursiveFolder?.server ? t("Cari juga di subfolder SFTP", "Also search SFTP subfolders") : t("Cari juga di subfolder", "Also search subfolders") }}
          </Button>
        </div>
        <div class="relative flex min-h-0 flex-1">
          <div v-show="desktop || !withPreview" class="relative min-w-0 flex-1">
            <SearchResults ref="list" @escape="escape" @pointermove="moved = true" :rows="results" :labels="labels" :active="active" :query="parsed.text" @select="choose" @menu="showMenu" />
            <div v-if="!results.length && !loading && !visibleErrors.length" class="absolute inset-0 flex flex-col items-center justify-center gap-1 px-4 text-center">
              <p class="text-sm font-semibold">{{ t("Tidak ada hasil", "No results found") }}</p>
              <p class="text-xs text-muted-foreground">{{ t("Coba kata kunci atau kategori pencarian lain.", "Try a different keyword or search category.") }}</p>
              <div class="mt-2 flex gap-1">
                <Button variant="ghost" size="sm" @click="query = ''; focus()">{{ t("Hapus pencarian", "Clear search") }}</Button>
                <Button variant="ghost" size="sm" @click="change('all')">{{ t("Atur ulang filter", "Reset filters") }}</Button>
              </div>
            </div>
          </div>
          <SearchPreview v-if="selected && withPreview" :item="selected" :label="operations[previewAction]"
            :duration="selected.kind === 'vpn' && selected.online ? data.duration(selected.id) : undefined" class="max-lg:w-full" @run="choose(selected!, previewAction)" />
        </div>
        <div role="status" aria-live="polite" class="sr-only">{{ total }} {{ t("hasil", "results") }}</div>
      </Combobox>
      <footer class="flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1 border-t px-3 py-1.5 text-[11px] text-muted-foreground sm:gap-x-4">
        <span class="hidden sm:block">↑ ↓ &nbsp;{{ t("Navigasi", "Navigate") }}</span>
        <Button size="sm" variant="ghost" class="h-7 px-1.5 text-xs" :disabled="!selected || selected.disabled" @click="selected && choose(selected)"><kbd class="hidden sm:inline">↵</kbd>{{ operations[primary] }}</Button>
        <DropdownMenu v-if="selected?.actions?.length" v-model:open="menu">
          <DropdownMenuTrigger as-child>
            <Button variant="ghost" size="sm" class="h-7 px-1.5 text-xs"><kbd class="hidden sm:inline">{{ mod }} ↵</kbd><Ellipsis class="sm:hidden" />{{ labels.actions }}</Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" @close-auto-focus.prevent="refocus">
            <DropdownMenuItem v-for="op in selected.actions" :key="op" @select="choose(selected!, op)">{{ operations[op] }}</DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <Button v-if="batch" size="sm" variant="outline" class="ml-auto" @click="showFiles">{{ t("Tampilkan hasil di panel", "Show results in panel") }}</Button>
        <span v-else class="ml-auto hidden sm:block">Esc &nbsp;{{ t("Tutup", "Close") }}</span>
      </footer>
    </DialogContent>
  </Dialog>
</template>

<style>
[data-slot="dialog-content"][data-global-search] {
  top: calc(var(--app-header-height) + (100dvh - var(--app-header-height)) * 0.45);
  background: var(--popover);
  color: var(--popover-foreground);
  border-radius: 14px;
  box-shadow: var(--shadow-lg);
  --muted-foreground: color-mix(in oklab, var(--popover-foreground) 72%, var(--popover));
  height: min(calc((100dvh - var(--app-header-height)) * 0.7), 520px);
  max-height: calc(100dvh - var(--app-header-height) - 2rem);
  max-width: min(calc(100vw - 2rem), 680px);
}
@media (min-width: 1024px) {
  [data-slot="dialog-content"][data-global-search]:has(aside) { max-width: min(calc(100vw - 2rem), 960px); }
}
[data-slot="dialog-content"][data-global-search][data-state="open"] { animation-duration: 150ms; --tw-enter-scale: .985; }
[data-slot="dialog-content"][data-global-search][data-state="closed"] { animation-duration: 100ms; --tw-exit-scale: 1; }
@media (max-width: 639px) {
  [data-slot="dialog-content"][data-global-search] {
    top: var(--app-header-height); left: 0; translate: none; border-radius: 0; border: 0;
    width: 100vw; max-width: none; height: calc(100dvh - var(--app-header-height));
    max-height: calc(100dvh - var(--app-header-height));
    padding-block: 0 env(safe-area-inset-bottom);
  }
  [data-slot="dialog-content"][data-global-search] button { min-height: 44px; min-width: 44px; }
}
@media (prefers-reduced-motion: reduce) {
  [data-slot="dialog-content"][data-global-search][data-state] { animation: none; }
  [data-slot="dialog-content"][data-global-search] * { transition: none; }
}
</style>
