<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Star } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { t } from "@/lib/i18n";
import { useSnippets } from "@/lib/snippets";

const open = defineModel<boolean>("open", { required: true });
const emit = defineEmits<{ select: [command: string]; closeAutoFocus: [event: Event] }>();
const snippets = useSnippets();
const search = ref("");
watch(open, (value) => {
  if (value) search.value = "";
});

const results = computed(() => {
  const query = search.value.trim().toLowerCase();
  return snippets.value
    .filter((snippet) => [snippet.name, snippet.tag, snippet.command]
      .some((value) => value?.toLowerCase().includes(query)))
    .sort((a, b) => Number(b.favorite) - Number(a.favorite));
});
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="max-h-[calc(100dvh-2rem)] grid-rows-[auto_auto_minmax(0,1fr)] sm:max-w-xl"
      @close-auto-focus="emit('closeAutoFocus', $event)">
      <DialogHeader>
        <DialogTitle>Snippets</DialogTitle>
        <DialogDescription>{{ t("Pilih snippet untuk dijalankan di terminal.", "Select a snippet to run in the terminal.") }}</DialogDescription>
      </DialogHeader>
      <Input v-model="search" type="search" :aria-label="t('Cari snippet', 'Search snippets')"
        :placeholder="t('Cari nama, tag, atau perintah…', 'Search name, tag, or command…')" />
      <div class="-m-1 max-h-80 space-y-1 overflow-y-auto p-1">
        <p v-if="!results.length" role="status" class="py-4 text-center text-sm text-muted-foreground">
          {{ snippets.length ? t("Tidak ada snippet yang cocok.", "No matching snippets.") : t("Belum ada snippet.", "No snippets yet.") }}
        </p>
        <Button v-for="snippet in results" :key="snippet.id" type="button" variant="ghost"
          class="h-auto w-full min-w-0 justify-start gap-2 px-2 py-2 text-left"
          @click="emit('select', snippet.command)">
          <Star v-if="snippet.favorite" class="text-primary" :aria-label="t('Favorit', 'Favorite')" />
          <span class="grid min-w-0 flex-1 gap-1">
            <span v-if="snippet.name" class="truncate">{{ snippet.name }}</span>
            <code class="truncate text-xs text-muted-foreground" :title="snippet.command">{{ snippet.command }}</code>
          </span>
          <span v-if="snippet.tag" class="max-w-24 truncate text-xs text-muted-foreground">{{ snippet.tag }}</span>
        </Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
