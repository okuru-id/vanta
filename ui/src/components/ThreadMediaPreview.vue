<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { Maximize, Music, Pause, Play, Volume2, VolumeX } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { Slider } from "@/components/ui/slider";
import { t } from "@/lib/i18n";

const props = defineProps<{ root: string; path: string; video: boolean }>();
const emit = defineEmits<{ ready: [] }>();
const root = ref<HTMLElement | null>(null);
defineExpose({ focus: () => root.value?.focus() });
const url = ref("");
const error = ref("");
const media = ref<HTMLMediaElement | null>(null);
const stage = ref<HTMLElement | null>(null);
const playing = ref(false);
const time = ref(0);
const duration = ref(0);
const volume = ref(1);
const muted = ref(false);
const silent = computed(() => muted.value || volume.value === 0);
const name = computed(() => props.path.split(/[\\/]/).pop());
let disposed = false;

function clock(seconds: number) {
  const s = Math.floor(seconds);
  const mm = String(Math.floor(s / 60) % 60).padStart(2, "0");
  const ss = String(s % 60).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${mm}:${ss}` : `${mm}:${ss}`;
}
function toggle() {
  const el = media.value;
  if (!el) return;
  // Kegagalan memutar dilaporkan lewat event `error`.
  if (el.paused) void el.play().catch(() => {});
  else el.pause();
}
function seek(value: number) {
  if (!media.value || !duration.value) return;
  // GStreamer kembali ke awal bila sebagian MP4 digeser tepat ke durasinya.
  time.value = media.value.currentTime = Math.max(Math.min(value, duration.value - 0.1), 0);
}
function setVolume(value: number) {
  if (!media.value) return;
  // Sistem audio mengingat volume per aplikasi. Volume 0 akan membisukan file berikutnya.
  if (value > 0) media.value.volume = value;
  media.value.muted = value === 0;
}
function toggleMute() {
  if (!media.value) return;
  if (!silent.value) media.value.muted = true;
  else setVolume(volume.value || 1);
}
function fullscreen() {
  if (document.fullscreenElement) void document.exitFullscreen();
  else void stage.value?.requestFullscreen().catch(() => {});
}
function onDuration() {
  const value = media.value?.duration ?? 0;
  duration.value = Number.isFinite(value) ? value : 0;
  onVolume();
}
function onVolume() {
  volume.value = media.value?.volume ?? 1;
  muted.value = media.value?.muted ?? false;
}
function onKeydown(event: KeyboardEvent) {
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  // Slider volume memakai panahnya sendiri, dan Spasi pada tombol tetap menekan tombol itu.
  if ((event.target as HTMLElement).closest("[data-volume]")) return;
  if (event.key === " " && event.target === root.value) toggle();
  else if (event.key === "ArrowLeft") seek(time.value - 5);
  else if (event.key === "ArrowRight") seek(time.value + 5);
  else return;
  event.preventDefault();
  event.stopPropagation();
}

onMounted(async () => {
  emit("ready");
  try {
    const opened = await invoke<string>("open_thread_media", { root: props.root, path: props.path });
    if (disposed) void invoke("close_thread_media", { url: opened });
    else url.value = opened;
  } catch {
    error.value = t("File tidak dapat dibuka. Pastikan file dapat diakses.", "Could not open the file. Check that it is accessible.");
  }
});
onUnmounted(() => {
  disposed = true;
  if (url.value) void invoke("close_thread_media", { url: url.value });
});
</script>

<template>
  <div
    ref="root"
    class="flex min-h-0 flex-1 flex-col outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
    tabindex="0"
    role="group"
    :aria-label="name"
    @keydown.capture="onKeydown"
  >
    <p v-if="error" role="alert" class="p-4 text-xs text-destructive">{{ error }}</p>
    <p v-else-if="!url" role="status" class="p-4 text-xs text-muted-foreground">{{ t("Memuat pratinjau…", "Loading preview…") }}</p>
    <div v-else ref="stage" class="flex min-h-0 flex-1 flex-col bg-background">
      <div
        class="flex min-h-0 flex-1 items-center justify-center overflow-hidden"
        :class="video ? 'bg-black' : 'bg-muted/30'"
        @click="toggle"
      >
        <Music v-if="!video" class="size-16 text-muted-foreground" />
        <component
          :is="video ? 'video' : 'audio'"
          ref="media"
          :src="url"
          preload="metadata"
          class="max-h-full max-w-full"
          @play="playing = true"
          @pause="playing = false"
          @timeupdate="time = media?.currentTime ?? 0"
          @durationchange="onDuration"
          @volumechange="onVolume"
          @error="error = t('Media tidak dapat diputar. File mungkin rusak atau codec-nya belum terpasang di sistem.', 'Could not play the media. The file may be damaged or its codec is not installed on this system.')"
        />
      </div>
      <div class="flex shrink-0 items-center gap-2 border-t bg-card px-3 py-2 text-xs">
        <AppTooltip :text="playing ? t('Jeda', 'Pause') : t('Putar', 'Play')">
          <Button type="button" variant="ghost" size="icon-xs" :aria-label="playing ? t('Jeda', 'Pause') : t('Putar', 'Play')" @click="toggle">
            <Pause v-if="playing" /><Play v-else />
          </Button>
        </AppTooltip>
        <span class="shrink-0 tabular-nums text-muted-foreground">{{ clock(time) }} / {{ clock(duration) }}</span>
        <Slider
          class="min-w-16 flex-1"
          :model-value="[time]" :max="duration || 1" :step="duration > 60 ? 1 : 0.1" :disabled="!duration"
          role="group" :aria-label="t('Posisi putar', 'Playback position')"
          @update:model-value="(value) => value && seek(value[0])"
        />
        <AppTooltip :text="silent ? t('Bunyikan', 'Unmute') : t('Bisukan', 'Mute')">
          <Button type="button" variant="ghost" size="icon-xs" :aria-label="silent ? t('Bunyikan', 'Unmute') : t('Bisukan', 'Mute')" @click="toggleMute">
            <VolumeX v-if="silent" /><Volume2 v-else />
          </Button>
        </AppTooltip>
        <Slider
          class="w-20 shrink-0"
          data-volume
          :model-value="[muted ? 0 : volume]" :max="1" :step="0.05"
          role="group" :aria-label="t('Volume', 'Volume')"
          @update:model-value="(value) => value && setVolume(value[0])"
        />
        <AppTooltip v-if="video" :text="t('Layar penuh', 'Full screen')">
          <Button type="button" variant="ghost" size="icon-xs" :aria-label="t('Layar penuh', 'Full screen')" @click="fullscreen"><Maximize /></Button>
        </AppTooltip>
      </div>
    </div>
  </div>
</template>
