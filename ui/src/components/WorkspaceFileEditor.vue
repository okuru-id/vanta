<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { matchesShortcut, shortcutLabel, withShortcut } from "@/lib/shortcuts";
import { computed, defineAsyncComponent, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Check, CircleAlert, LoaderCircle, Save, X } from "@lucide/vue";
import WorkspaceFileIcon from "@/components/WorkspaceFileIcon.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { fileEditorError as errorText } from "@/lib/fileEditorErrors";
import { dartSource, dartProjectConfig } from "@/lib/dartFiles";
import { newThreadFileTab } from "@/lib/threadFileTabs";
import { t } from "@/lib/i18n";

const props = defineProps<{ path: string; name: string }>();
const emit = defineEmits<{ close: []; saved: [] }>();
const MAX_BYTES = 1024 * 1024;
const CodeEditor = defineAsyncComponent(() => import("@/components/ThreadCodeEditor.vue"));
const codeFile = dartSource.test(props.name) || dartProjectConfig.test(props.name)
  ? newThreadFileTab(props.path, props.name)
  : null;
const language = ref("");
const text = ref("");
let baseline = "";
let revision = "";
let bom = false;
let crlf = false;
let alive = true;
const loading = ref(true);
const loaded = ref(false);
const saving = ref(false);
const error = ref("");
const notice = ref("");
const readonly = ref("");
const mixedEndings = ref(false);
const discard = ref(false);
const dirty = ref(false);
const hasChanges = computed(() => codeFile?.dirty ?? dirty.value);
const keyboardSave = computed(() => shortcutLabel("fileSave"));


async function load() {
  try {
    const data = await invoke<{ text: string; revision: string; readOnly: boolean }>("read_local_text", { path: props.path });
    if (!alive) return;
    bom = data.text.startsWith("\uFEFF");
    const raw = bom ? data.text.slice(1) : data.text;
    crlf = raw.includes("\r\n");
    const withoutCrLf = raw.replace(/\r\n/g, "");
    mixedEndings.value = withoutCrLf.includes("\r") || (crlf && withoutCrLf.includes("\n"));
    if (mixedEndings.value) {
      readonly.value = t("Akhir baris campuran. File ditampilkan dalam mode baca saja.", "Mixed line endings. This file is displayed read-only.");
    } else if (data.readOnly) {
      readonly.value = t("File ini dilindungi dan hanya bisa dibaca.", "This file is protected and can only be read.");
    }
    text.value = baseline = raw.replace(/\r\n?/g, "\n");
    revision = data.revision;
    if (codeFile) {
      codeFile.initial = baseline;
      codeFile.readonly = readonly.value;
    }
    loaded.value = true;
  } catch (e) {
    if (alive) error.value = errorText(e);
  } finally {
    if (alive) loading.value = false;
  }
}

function onInput(event: Event) {
  text.value = (event.target as HTMLTextAreaElement).value;
  dirty.value = text.value !== baseline;
  discard.value = false;
  notice.value = "";
}

async function save() {
  if (!hasChanges.value || readonly.value || loading.value || saving.value) return;
  const doc = codeFile?.editorState?.doc;
  const content = doc?.toString() ?? text.value;
  const output = (bom ? "\uFEFF" : "") + (crlf ? content.replace(/\n/g, "\r\n") : content);
  if (new TextEncoder().encode(output).byteLength > MAX_BYTES) {
    error.value = errorText("too_large");
    return;
  }
  error.value = "";
  discard.value = false;
  saving.value = true;
  if (codeFile) codeFile.saving = true;
  try {
    revision = await invoke<string>("write_local_text", { path: props.path, text: output, expectedRevision: revision });
    if (!alive) return;
    baseline = content;
    if (codeFile && doc) {
      codeFile.baseline = doc;
      codeFile.dirty = !codeFile.editorState?.doc.eq(doc);
    } else {
      dirty.value = text.value !== baseline;
    }
    const saved = t("Tersimpan", "Saved");
    if (codeFile) codeFile.notice = saved;
    else notice.value = saved;
    emit("saved");
  } catch (e) {
    if (alive) error.value = errorText(e);
  } finally {
    if (alive) saving.value = false;
    if (codeFile) codeFile.saving = false;
  }
}

function close() {
  if (saving.value) return;
  if (hasChanges.value) discard.value = true;
  else emit("close");
}

function keyboard(event: KeyboardEvent) {
  const closing = matchesShortcut("localEditorClose", event);
  if (!closing && !matchesShortcut("fileSave", event)) return;
  event.preventDefault();
  event.stopPropagation();
  if (closing) close();
  else void save();
}

function escapeEditor(event: KeyboardEvent) {
  const closing = matchesShortcut("localEditorClose", event);
  event.preventDefault();
  if (closing) close();
}

function beforeUnload(event: BeforeUnloadEvent) {
  if (!hasChanges.value) return;
  event.preventDefault();
  event.returnValue = "";
}

onMounted(() => {
  window.addEventListener("beforeunload", beforeUnload);
  void load();
});
onUnmounted(() => {
  alive = false;
  window.removeEventListener("beforeunload", beforeUnload);
});
</script>

<template>
  <Dialog :open="true" @update:open="(open) => !open && close()">
    <DialogContent
      data-vanta-file-editor
      :show-close-button="false"
      class="flex h-[min(80dvh,calc(100dvh-var(--app-header-height)-2rem),46rem)] w-[calc(100%-2rem)] max-w-4xl flex-col overflow-hidden p-0 sm:max-w-4xl"
      @escape-key-down="escapeEditor"
      @pointer-down-outside.prevent
      @keydown="keyboard"
    >
      <header class="flex min-w-0 items-center gap-3 border-b bg-card px-4 py-3">
        <span class="grid size-9 shrink-0 place-items-center rounded-lg border bg-muted">
          <WorkspaceFileIcon :name="name" class="size-5" />
        </span>
        <div class="min-w-0 flex-1">
          <DialogTitle class="truncate text-sm font-semibold">
            {{ name }}
            <span v-if="hasChanges" class="ml-1 inline-block size-2 rounded-full bg-amber-500" :aria-label="t('Belum disimpan', 'Unsaved')" />
          </DialogTitle>
          <AppTooltip :text="path"><DialogDescription class="truncate font-mono text-[11px] text-muted-foreground">{{ path }}</DialogDescription></AppTooltip>
        </div>
        <AppTooltip :text="withShortcut(t('Simpan', 'Save'), 'fileSave')">
          <Button
            size="sm"
            :disabled="!loaded || !hasChanges || saving || !!readonly"
            @click="save"
          >
            <LoaderCircle v-if="saving" class="animate-spin" /><Save v-else />{{ t("Simpan", "Save") }}
          </Button>
        </AppTooltip>
        <Button size="icon-sm" variant="ghost" :disabled="saving" :aria-label="t('Tutup editor', 'Close editor')" @click="close"><X /></Button>
      </header>

      <div v-if="discard" class="mx-4 flex flex-wrap items-center gap-2 rounded-md border border-amber-500/40 bg-amber-500/10 px-3 py-2" role="alert">
        <span class="min-w-40 flex-1 text-sm">{{ t("Tutup dan buang perubahan yang belum disimpan?", "Close and discard unsaved changes?") }}</span>
        <Button size="sm" variant="outline" @click="discard = false">{{ t("Lanjutkan edit", "Keep editing") }}</Button>
        <Button size="sm" variant="destructive" @click="emit('close')">{{ t("Buang perubahan", "Discard changes") }}</Button>
      </div>
      <p v-if="error" role="alert" class="mx-4 flex items-center gap-2 rounded-md border border-destructive/30 bg-destructive/10 px-3 py-2 text-sm text-destructive">
        <CircleAlert class="size-4 shrink-0" />{{ error }}
      </p>
      <p v-if="readonly" class="mx-4 text-xs text-muted-foreground">{{ readonly }}</p>

      <div v-if="loading" class="grid flex-1 place-content-center gap-2 text-center text-sm text-muted-foreground" role="status">
        <LoaderCircle class="mx-auto size-5 animate-spin" />{{ t("Membuka file…", "Opening file…") }}
      </div>
      <CodeEditor
        v-else-if="loaded && codeFile"
        :file="codeFile" :input-limit="MAX_BYTES" hide-blame
        class="mx-4 overflow-hidden rounded-lg border bg-card"
        @language="language = $event" @save="save"
      />
      <textarea
        v-else-if="loaded"
        :value="text"
        :readonly="!!readonly || saving"
        :maxlength="MAX_BYTES"
        :aria-label="t('Isi file', 'File contents')"
        class="mx-4 min-h-0 flex-1 resize-none overflow-auto whitespace-pre rounded-lg border bg-card px-4 py-3 font-mono text-[13px] leading-6 text-foreground outline-none [tab-size:4] focus-visible:ring-2 focus-visible:ring-ring"
        spellcheck="false"
        wrap="off"
        autocomplete="off"
        @input="onInput"
      />
      <div v-else class="min-h-0 flex-1" />

      <footer class="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t bg-card px-4 py-2 font-mono text-[11px] text-muted-foreground">
        <span>{{ t("File lokal", "Local file") }}<template v-if="language"> · {{ language }}</template><template v-if="loaded"> · UTF-8<template v-if="bom"> BOM</template> · {{ mixedEndings ? t("Campuran", "Mixed EOL") : crlf ? "CRLF" : "LF" }}</template></span>
        <span class="flex items-center gap-1.5" role="status">
          <Check v-if="codeFile?.notice ?? notice" class="size-3.5 text-emerald-500" />
          {{ (codeFile?.notice ?? notice) || (hasChanges ? t("Belum disimpan", "Unsaved changes") : readonly ? t("Baca saja", "Read-only") : keyboardSave) }}
        </span>
      </footer>
    </DialogContent>
  </Dialog>
</template>
