<script lang="ts">
import { chatCache } from "@/lib/byteCache";
import { invoke } from "@tauri-apps/api/core";

const LOCAL_IMAGE_MIME: Record<string, string> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  webp: "image/webp",
  gif: "image/gif",
  bmp: "image/bmp",
  avif: "image/avif",
  svg: "image/svg+xml",
};

interface CacheEntry {
  url?: string;
  promise?: Promise<string>;
  refs: number;
  bytes?: number;
  timer?: ReturnType<typeof setTimeout>;
}

const cache = new Map<string, CacheEntry>();

export function localImageMime(path: string): string {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return LOCAL_IMAGE_MIME[ext] ?? "";
}

/** Menggabungkan path relatif terhadap `baseDir` dan menormalkan segmen `.` / `..`. */
export function joinLocalPath(baseDir: string, rel: string): string {
  const base = baseDir.replace(/\\/g, "/").replace(/\/+$/, "");
  const parts = `${base}/${rel.replace(/\\/g, "/")}`.split("/");
  const out: string[] = [];
  const leadingSlash = base.startsWith("/");
  for (const part of parts) {
    if (!part || part === ".") continue;
    if (part === "..") {
      if (out.length && !(out.length === 1 && /^[A-Za-z]:$/.test(out[0]))) out.pop();
    } else {
      out.push(part);
    }
  }
  return (leadingSlash ? "/" : "") + out.join("/");
}

const SAFE_DATA_IMAGE_RE = /^data:image\/(?:png|jpe?g|webp|gif|bmp|avif|svg\+xml);base64,[A-Za-z0-9+/=\s]+$/i;

export function isSafeDataImageUrl(raw: string): boolean {
  return SAFE_DATA_IMAGE_RE.test(raw.trim());
}

/** Hanya mengizinkan path file gambar lokal (`file:///`, path absolut, atau relatif terhadap `baseDir`) atau `data:image/*;base64`, bukan URL jaringan. */
export function resolveLocalImagePath(raw: string, baseDir?: string): string | null {
  const trimmed = raw.trim();
  if (isSafeDataImageUrl(trimmed)) return trimmed;
  let path = "";
  if (/^file:\/\//i.test(trimmed)) {
    path = trimmed.replace(/^file:\/\/(?:localhost)?/i, "");
  } else if (trimmed.startsWith("/") && !trimmed.startsWith("//")) {
    path = trimmed;
  } else if (/^[A-Za-z]:[\\/]/.test(trimmed)) {
    path = trimmed;
  } else if (baseDir && trimmed && !trimmed.startsWith("//") && !/^[a-zA-Z][a-zA-Z\d+\-.]*:/.test(trimmed)) {
    path = joinLocalPath(baseDir, trimmed);
  } else {
    return null;
  }
  path = path.replace(/[?#].*$/, "");
  try {
    path = decodeURIComponent(path);
  } catch {
    return null;
  }
  if (/^\/[A-Za-z]:\//.test(path)) path = path.slice(1);
  if (!path || !localImageMime(path)) return null;
  return path;
}

function acquireImage(path: string): Promise<string> {
  let entry = cache.get(path);
  if (!entry) {
    entry = { refs: 0 };
    cache.set(path, entry);
  }
  if (entry.timer) {
    clearTimeout(entry.timer);
    entry.timer = undefined;
  }
  chatCache.remove(entry);
  entry.refs++;
  if (entry.url) return Promise.resolve(entry.url);
  if (!entry.promise) {
    const mime = localImageMime(path);
    const current = entry;
    entry.promise = invoke<ArrayBuffer>("agent_read_file", { path })
      .then((bytes) => {
        const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
        if (cache.get(path) !== current) {
          URL.revokeObjectURL(url);
          return "";
        }
        current.url = url;
        current.bytes = bytes.byteLength;
        if (!current.refs) cacheIdle(path, current);
        return url;
      })
      .catch((err) => {
        if (cache.get(path) === current) cache.delete(path);
        throw err;
      });
  }
  return entry.promise;
}

function cacheIdle(path: string, entry: CacheEntry) {
  function dispose() {
    clearTimeout(entry.timer);
    chatCache.remove(entry);
    if (cache.get(path) !== entry || entry.refs) return;
    if (entry.url) URL.revokeObjectURL(entry.url);
    cache.delete(path);
  }
  clearTimeout(entry.timer);
  entry.timer = setTimeout(dispose, 5000);
  chatCache.keep(entry, entry.bytes ?? 0, dispose);
}

function releaseImage(path: string) {
  const entry = cache.get(path);
  if (!entry) return;
  entry.refs = Math.max(0, entry.refs - 1);
  if (entry.refs === 0) cacheIdle(path, entry);
}
</script>

<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { ImageIcon, ImageOff, Reply } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

const props = defineProps<{ path: string; alt?: string; mentionable?: boolean; compact?: boolean; attachment?: boolean }>();
const emit = defineEmits<{
  preview: [image: { name: string; path: string; url: string }];
  mention: [image: { name: string; path: string; url: string }];
}>();

const url = ref("");
const failed = ref(false);
const name = computed(() => {
  if (props.alt?.trim()) return props.alt.trim();
  if (isSafeDataImageUrl(props.path)) return t("Gambar", "Image");
  return props.path.split(/[\\/]/).pop() || t("Gambar", "Image");
});

let activePath = "";
let requestId = 0;

function detach() {
  if (activePath) {
    releaseImage(activePath);
    activePath = "";
  }
}

watch(
  () => props.path,
  async (nextPath) => {
    const id = ++requestId;
    detach();
    url.value = "";
    failed.value = false;
    if (!nextPath) {
      failed.value = true;
      return;
    }
    if (isSafeDataImageUrl(nextPath)) {
      url.value = nextPath;
      return;
    }
    activePath = nextPath;
    try {
      const resolved = await acquireImage(nextPath);
      if (id !== requestId) return;
      if (!resolved) {
        failed.value = true;
        return;
      }
      url.value = resolved;
    } catch {
      if (id === requestId) failed.value = true;
    }
  },
  { immediate: true },
);

onUnmounted(() => {
  requestId++;
  detach();
});
</script>

<template>
  <template v-if="compact">
    <img
      v-if="url && !failed"
      :src="url"
      :alt="name"
      class="block size-10 shrink-0 rounded border border-border/70 bg-background object-contain"
      decoding="async"
      loading="lazy"
      @error="failed = true"
    />
    <span
      v-else
      class="grid size-10 shrink-0 place-items-center rounded border border-border/70 bg-muted/40 text-muted-foreground"
    >
      <ImageOff class="size-3.5" aria-hidden="true" />
    </span>
  </template>
  <template v-else-if="attachment">
    <Button
      v-if="url && !failed"
      type="button"
      variant="ghost"
      class="h-auto max-w-full flex-col items-start gap-1 rounded-md bg-background/60 p-1 hover:bg-background"
      :aria-label="t('Pratinjau gambar: ', 'Preview image: ') + name"
      @click.stop="emit('preview', { name, path: isSafeDataImageUrl(path) ? '' : path, url })"
    >
      <img
        :src="url"
        :alt="name"
        class="block max-h-32 max-w-full rounded-sm bg-background object-contain"
        decoding="async"
        loading="lazy"
        @error="failed = true"
      />
      <span class="inline-flex max-w-full items-center gap-1 px-0.5 text-[11px] font-normal text-accent-foreground">
        <ImageIcon class="size-3 shrink-0 text-muted-foreground" />
        <span class="truncate">{{ name }}</span>
      </span>
    </Button>
    <span
      v-else
      class="inline-flex max-w-full items-center gap-1 rounded-md bg-background/60 px-1.5 py-0.5 text-[11px]"
    >
      <component :is="failed ? ImageOff : ImageIcon" class="size-3 shrink-0 text-muted-foreground" />
      <span class="truncate">{{ name }}</span>
    </span>
  </template>
  <span v-else-if="url && !failed" class="group/img relative my-1.5 inline-flex max-w-full align-top">
    <Button
      type="button"
      variant="outline"
      class="flex h-auto w-fit max-w-full overflow-hidden bg-muted/40 p-0"
      :aria-label="t('Perbesar gambar', 'Enlarge image') + ': ' + name"
      @click.stop="emit('preview', { name, path: isSafeDataImageUrl(path) ? '' : path, url })"
    >
      <img
        :src="url"
        :alt="name"
        class="block h-auto max-h-[24rem] w-auto max-w-full object-contain"
        decoding="async"
        loading="lazy"
        @error="failed = true"
      />
    </Button>
    <AppTooltip v-if="mentionable" :text="t('Mention gambar ini untuk dikirim ulang', 'Mention this image to resend')">
      <Button
        type="button"
        variant="secondary"
        size="xs"
        class="absolute top-2 right-2 z-10 h-6 gap-1 rounded-md border border-border/80 bg-card/90 px-2 text-xs text-foreground opacity-0 shadow-sm backdrop-blur-xs transition-opacity group-hover/img:opacity-100 focus-visible:opacity-100 hover:bg-accent"
        :aria-label="t('Mention gambar', 'Mention image') + ': ' + name"
        @mousedown.prevent
        @click.stop="emit('mention', { name, path: isSafeDataImageUrl(path) ? '' : path, url })"
      >
        <Reply class="size-3" />
        {{ t("Mention", "Mention") }}
      </Button>
    </AppTooltip>
  </span>
  <span
    v-else-if="failed"
    class="my-1 inline-flex max-w-full items-center gap-1.5 rounded-md border border-border/70 bg-muted/40 px-2 py-1 text-xs text-muted-foreground"
  >
    <ImageOff class="size-3.5 shrink-0" />
    <span class="truncate">{{ name }}</span>
  </span>
</template>
