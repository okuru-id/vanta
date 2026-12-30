<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { onMounted, onUnmounted, ref, watch } from "vue";
import { CircleAlert, Globe, LoaderCircle, RefreshCw } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { liveHtmlDraft } from "@/lib/htmlPreview";
import { t } from "@/lib/i18n";

interface HtmlPreviewHandle {
  token: string;
  url: string;
}

const props = defineProps<{
  root: string;
  path: string;
  name: string;
  dirty: boolean;
  docText: string;
  reloadSignal: number;
}>();

const token = ref("");
const url = ref("");
const loading = ref(true);
const error = ref("");
const frameKey = ref(0);
const showingDraft = ref(false);

let disposed = false;
let openVersion = 0;
let syncVersion = 0;
let lastRenderedText: string | null = null;
let debounceTimer: ReturnType<typeof setTimeout> | null = null;

function clearTimer() {
  if (debounceTimer !== null) {
    clearTimeout(debounceTimer);
    debounceTimer = null;
  }
}

function errorMessage(cause: unknown) {
  const code = String(cause).replace(/^Error: /, "");
  if (code === "outside_workspace") {
    return t("File HTML berada di luar folder kerja thread.", "This HTML file is outside the thread workspace.");
  }
  if (code === "too_large") {
    return t("Pratinjau HTML mendukung file hingga 1 MiB.", "HTML preview supports files up to 1 MiB.");
  }
  return t("Pratinjau HTML tidak dapat dimuat. Pastikan file masih ada dan dapat diakses.", "Could not load HTML preview. Check that the file exists and is accessible.");
}

async function syncBuffer(forceReload = false) {
  const activeToken = token.value;
  if (!activeToken || disposed) return;
  const version = ++syncVersion;
  const draft = liveHtmlDraft(props.dirty, props.docText);
  const currentText = props.docText;
  try {
    await invoke("update_thread_html_preview", { token: activeToken, html: draft });
    if (disposed || version !== syncVersion || token.value !== activeToken) return;
    showingDraft.value = draft !== null;
    if (forceReload || currentText !== lastRenderedText) {
      lastRenderedText = currentText;
      frameKey.value++;
    }
  } catch (cause) {
    if (disposed || version !== syncVersion || token.value !== activeToken) return;
    if (String(cause).includes("missing_session")) {
      void openSession();
      return;
    }
    error.value = errorMessage(cause);
  }
}

async function openSession() {
  clearTimer();
  const prevToken = token.value;
  token.value = "";
  url.value = "";
  if (prevToken) void invoke("close_thread_html_preview", { token: prevToken }).catch(() => {});

  const version = ++openVersion;
  loading.value = true;
  error.value = "";
  const initialDraft = liveHtmlDraft(props.dirty, props.docText);
  const initialText = props.docText;
  try {
    const handle = await invoke<HtmlPreviewHandle>("open_thread_html_preview", {
      root: props.root,
      path: props.path,
      html: initialDraft,
    });
    if (disposed || version !== openVersion) {
      void invoke("close_thread_html_preview", { token: handle.token }).catch(() => {});
      return;
    }
    token.value = handle.token;
    url.value = handle.url;
    showingDraft.value = initialDraft !== null;
    lastRenderedText = initialText;
    frameKey.value++;
    loading.value = false;
    if (liveHtmlDraft(props.dirty, props.docText) !== initialDraft || props.docText !== initialText) {
      void syncBuffer();
    }
  } catch (cause) {
    if (disposed || version !== openVersion) return;
    error.value = errorMessage(cause);
    loading.value = false;
  }
}

function reload() {
  clearTimer();
  if (!token.value) {
    void openSession();
    return;
  }
  error.value = "";
  void syncBuffer(true);
}

watch(
  () => [props.dirty, props.docText] as const,
  ([dirty]) => {
    if (!token.value || disposed) return;
    clearTimer();
    if (!dirty) {
      void syncBuffer(false);
      return;
    }
    debounceTimer = setTimeout(() => {
      debounceTimer = null;
      void syncBuffer(false);
    }, 350);
  },
);

watch(
  () => props.reloadSignal,
  () => {
    if (!token.value || disposed) return;
    reload();
  },
);

onMounted(() => void openSession());
onUnmounted(() => {
  disposed = true;
  openVersion++;
  syncVersion++;
  clearTimer();
  if (token.value) void invoke("close_thread_html_preview", { token: token.value }).catch(() => {});
});
</script>

<template>
  <section class="flex min-h-0 min-w-0 flex-1 flex-col bg-background" :aria-label="t('Pratinjau HTML', 'HTML preview')">
    <div class="flex h-8 shrink-0 items-center justify-between gap-2 border-b bg-muted/30 px-2.5 text-xs">
      <div class="flex min-w-0 items-center gap-2 text-muted-foreground">
        <Globe class="size-3.5 shrink-0" aria-hidden="true" />
        <span class="truncate">{{ t("Pratinjau HTML", "HTML preview") }}</span>
        <Badge v-if="showingDraft" variant="secondary" class="h-4 px-1.5 text-[10px] font-normal">
          {{ t("Draf", "Draft") }}
        </Badge>
      </div>
      <AppTooltip :text="t('Muat ulang pratinjau', 'Reload preview')">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          :disabled="loading"
          :aria-label="t('Muat ulang pratinjau', 'Reload preview')"
          @click="reload"
        >
          <RefreshCw />
        </Button>
      </AppTooltip>
    </div>
    <div v-if="loading" role="status" class="grid flex-1 place-content-center gap-2 text-center text-xs text-muted-foreground">
      <LoaderCircle class="mx-auto size-5 animate-spin" />
      {{ t("Memuat pratinjau…", "Loading preview…") }}
    </div>
    <div v-else-if="error" role="alert" class="flex flex-wrap items-center gap-2 p-4 text-xs text-destructive">
      <CircleAlert class="size-4 shrink-0" />
      <span class="flex-1">{{ error }}</span>
      <Button type="button" variant="outline" size="xs" @click="openSession">{{ t("Coba lagi", "Retry") }}</Button>
    </div>
    <div v-else class="relative flex min-h-0 flex-1 bg-white">
      <iframe
        :key="frameKey"
        :src="url"
        sandbox="allow-scripts allow-same-origin allow-forms allow-modals"
        referrerpolicy="no-referrer"
        class="h-full w-full flex-1 border-0 bg-white"
        :title="t('Pratinjau ' + name, 'Preview ' + name)"
      />
    </div>
  </section>
</template>
