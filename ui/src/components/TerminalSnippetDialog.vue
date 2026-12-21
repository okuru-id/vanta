<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Search, Star, Terminal } from "@lucide/vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { t } from "@/lib/i18n";
import { useSnippets } from "@/lib/snippets";

const open = defineModel<boolean>("open", { required: true });
const emit = defineEmits<{ select: [command: string]; closeAutoFocus: [event: Event] }>();
const snippets = useSnippets();
const search = ref("");
/** Indeks snippet yang disorot keyboard; -1 berarti belum ada. */
const activeIndex = ref(-1);
const searchArea = ref<HTMLElement | null>(null);
const resultList = ref<HTMLElement | null>(null);
watch(open, (value) => {
  if (value) {
    search.value = "";
    activeIndex.value = -1;
  }
});
watch(search, () => {
  activeIndex.value = -1;
  if (resultList.value) resultList.value.scrollTop = 0;
});

const USED_KEY = "vanta-snippets-last-used";
const lastUsed = ref<Record<string, number>>(readUsed());
function readUsed(): Record<string, number> {
  try { return JSON.parse(localStorage.getItem(USED_KEY) || "{}") || {}; } catch { return {}; }
}
function select(id: string, command: string) {
  lastUsed.value = { ...lastUsed.value, [id]: Date.now() };
  try { localStorage.setItem(USED_KEY, JSON.stringify(lastUsed.value)); } catch { /* ignore */ }
  emit("select", command);
}

const results = computed(() => {
  const query = search.value.trim().toLowerCase();
  return snippets.value
    .filter((snippet) => [snippet.name, snippet.tag, snippet.command]
      .some((value) => value?.toLowerCase().includes(query)))
    .sort((a, b) => (lastUsed.value[b.id] ?? 0) - (lastUsed.value[a.id] ?? 0) || Number(b.favorite) - Number(a.favorite));
});
watch(() => results.value.length, (length) => {
  if (activeIndex.value >= length) activeIndex.value = length - 1;
});

function selectAt(index: number) {
  const snippet = results.value[index];
  if (snippet) select(snippet.id, snippet.command);
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const items = Array.from(resultList.value?.querySelectorAll<HTMLElement>("button") ?? []);
  if (!items.length) return;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    const focused = items.findIndex((item) => item === event.target);
    const current = focused >= 0 ? focused : activeIndex.value;
    activeIndex.value = event.key === "ArrowDown"
      ? (current < 0 ? 0 : Math.min(current + 1, items.length - 1))
      : (current < 0 ? items.length - 1 : Math.max(current - 1, 0));
    items[activeIndex.value]?.scrollIntoView({ block: "nearest" });
  } else if (event.key === "Enter" && activeIndex.value >= 0 && event.target instanceof HTMLInputElement) {
    // Enter dari kolom cari menjalankan snippet yang disorot, bukan yang sedang fokus.
    event.preventDefault();
    selectAt(activeIndex.value);
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent
      class="max-h-[calc(100dvh-var(--app-header-height)-2rem)] grid-rows-[auto_auto_minmax(0,1fr)_auto] gap-0 overflow-hidden p-0 sm:max-w-2xl"
      @close-auto-focus="emit('closeAutoFocus', $event)"
    >
      <DialogHeader class="gap-1 px-5 pt-5 pr-14 pb-4 text-left">
        <DialogTitle>Snippets</DialogTitle>
        <DialogDescription>{{ t("Pilih snippet untuk dijalankan di terminal aktif.", "Choose a snippet to run in the active terminal.") }}</DialogDescription>
      </DialogHeader>

      <div ref="searchArea" class="border-b px-5 pb-3" @keydown="handleKey">
        <InputGroup class="h-10 bg-background/50">
          <InputGroupAddon><Search aria-hidden="true" /></InputGroupAddon>
          <InputGroupInput v-model="search" type="search" :aria-label="t('Cari snippet', 'Search snippets')"
            :placeholder="t('Cari nama, tag, atau perintah…', 'Search name, tag, or command…')" />
        </InputGroup>
      </div>

      <div ref="resultList" class="max-h-96 min-w-0 overflow-x-hidden overflow-y-auto overscroll-contain px-3 py-2" @keydown="handleKey">
        <div v-if="!results.length" role="status" class="grid justify-items-center gap-2 px-4 py-8 text-center">
          <Search v-if="snippets.length" class="size-5 text-muted-foreground" aria-hidden="true" />
          <Terminal v-else class="size-5 text-muted-foreground" aria-hidden="true" />
          <p class="text-sm font-medium">
            {{ snippets.length ? t("Tidak ada snippet yang cocok.", "No matching snippets.") : t("Belum ada snippet.", "No snippets yet.") }}
          </p>
          <Button v-if="snippets.length" variant="outline" size="sm" @click="search = ''; searchArea?.querySelector('input')?.focus()">
            {{ t("Hapus pencarian", "Clear search") }}
          </Button>
        </div>
        <Button v-for="(snippet, index) in results" :key="snippet.id" type="button" variant="ghost"
          :data-active="index === activeIndex ? 'true' : undefined"
          :aria-current="index === activeIndex ? 'true' : undefined"
          class="grid h-auto w-full min-w-0 grid-cols-[auto_minmax(0,1fr)] gap-x-3 rounded-md px-2 py-2 text-left hover:bg-accent focus:bg-accent focus:text-accent-foreground focus-visible:bg-accent focus-visible:ring-inset data-[active=true]:bg-accent data-[active=true]:text-accent-foreground"
          @click="select(snippet.id, snippet.command)"
        >
          <span class="grid size-8 place-items-center rounded-md bg-muted">
            <Star v-if="snippet.favorite" class="fill-current text-primary" role="img" :aria-label="t('Favorit', 'Favorite')" />
            <Terminal v-else class="text-muted-foreground" aria-hidden="true" />
          </span>
          <span class="grid min-w-0 gap-0.5">
            <span class="flex min-w-0 items-center justify-between gap-2">
              <span class="truncate font-medium">{{ snippet.name || snippet.command }}</span>
              <Badge v-if="snippet.tag" variant="secondary" class="max-w-[40%] shrink-0 px-1.5 py-0 text-[11px] font-normal">
                <span class="truncate">{{ snippet.tag }}</span>
              </Badge>
            </span>
            <code v-if="snippet.name" class="truncate text-xs font-normal text-muted-foreground" :title="snippet.command">{{ snippet.command }}</code>
          </span>
        </Button>
      </div>

      <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 border-t bg-muted/30 px-5 py-2 text-xs text-muted-foreground">
        <span role="status">{{ results.length }} / {{ snippets.length }} snippet</span>
        <span v-if="results.length">
          <kbd class="rounded border bg-background px-1">↑</kbd>
          <kbd class="ml-0.5 rounded border bg-background px-1">↓</kbd>
          {{ t("Pilih", "Select") }}
          <kbd class="ml-2 rounded border bg-background px-1">Enter</kbd>
          {{ t("Jalankan", "Run") }}
        </span>
      </div>
    </DialogContent>
  </Dialog>
</template>
