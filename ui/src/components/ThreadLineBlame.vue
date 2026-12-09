<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { GitCommitHorizontal, LoaderCircle, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

type Result =
  | { kind: "committed"; author: string; timestamp: number; commit: string; summary: string }
  | { kind: "uncommitted" | "untracked" | "not_repo" | "no_line" };
const props = defineProps<{ path: string; line: number; revision: string; dirty: boolean }>();
const result = ref<Result | null>(null);
const shown = ref(false);
const loading = ref(false);
const error = ref("");
const shownLine = ref(1);
let sequence = 0;
const formattedDate = computed(() => {
  if (result.value?.kind !== "committed") return "";
  const date = new Date(result.value.timestamp * 1000);
  return Number.isFinite(date.getTime()) ? date.toLocaleDateString() : "";
});

function clear() {
  sequence++;
  loading.value = false;
  shown.value = false;
  result.value = null;
  error.value = "";
}
async function check(line = props.line) {
  const id = ++sequence;
  shownLine.value = line;
  shown.value = true;
  error.value = "";
  result.value = null;
  loading.value = false;
  if (props.dirty) {
    error.value = t("Simpan file dulu agar nomor baris cocok dengan Git.", "Save first so line numbers match the file on disk.");
    return;
  }
  loading.value = true;
  try {
    const next = await invoke<Result>("agent_line_blame", {
      path: props.path, line, expectedRevision: props.revision,
    });
    if (id === sequence) result.value = next;
  } catch (reason) {
    if (id !== sequence) return;
    error.value = String(reason) === "changed_on_disk"
      ? t("File berubah di disk. Buka ulang tab untuk cek baris ini.", "The file changed on disk. Reopen the tab to check this line.")
      : t("Riwayat baris ini tidak dapat dibaca.", "Could not read the history for this line.");
  } finally {
    if (id === sequence) loading.value = false;
  }
}
watch(() => [props.path, props.revision, props.dirty], clear, { flush: "sync" });
onBeforeUnmount(clear);
defineExpose({ check });
</script>

<template>
  <div class="flex shrink-0 min-w-0 flex-wrap items-center gap-x-2 gap-y-1 border-t bg-card px-3 py-1 text-xs">
    <AppTooltip :text="t('Cek siapa yang terakhir mengubah baris aktif', 'See who last changed the active line')">
      <Button variant="ghost" size="xs" class="shrink-0"
        @click="check()"><GitCommitHorizontal /> Git Blame</Button>
    </AppTooltip>
    <div v-if="shown" role="status" class="flex min-w-0 flex-1 items-center gap-2 text-muted-foreground">
      <span class="shrink-0 font-mono text-[10px]">{{ t("Baris", "Line") }} {{ shownLine }}</span>
      <LoaderCircle v-if="loading" class="size-3.5 shrink-0 animate-spin" :aria-label="t('Memuat Git Blame', 'Loading Git Blame')" />
      <AppTooltip v-else-if="error" :text="error"><span class="min-w-0">{{ error }}</span></AppTooltip>
      <template v-else-if="result?.kind === 'committed'">
        <AppTooltip :text="result.author"><span class="min-w-0 truncate font-medium text-foreground">{{ result.author }}</span></AppTooltip>
        <AppTooltip :text="result.commit"><code class="shrink-0 text-[10px]">{{ result.commit.slice(0, 8) }}</code></AppTooltip>
        <span class="shrink-0">{{ formattedDate }}</span>
        <AppTooltip :text="result.summary"><span class="min-w-0 truncate">{{ result.summary }}</span></AppTooltip>
      </template>
      <span v-else-if="result?.kind === 'uncommitted'">{{ t("Belum masuk commit.", "Not committed yet.") }}</span>
      <span v-else-if="result?.kind === 'untracked'">{{ t("File belum dilacak Git.", "File is not tracked by Git.") }}</span>
      <span v-else-if="result?.kind === 'not_repo'">{{ t("File di luar repository Git.", "File is outside a Git repository.") }}</span>
      <span v-else>{{ t("Tidak ada riwayat untuk baris ini.", "No history for this line.") }}</span>
    </div>
    <Button v-if="shown" variant="ghost" size="icon-xs" :aria-label="t('Tutup Git Blame', 'Close Git Blame')" @click="clear"><X /></Button>
  </div>
</template>
