<script setup lang="ts">
// Timeline editor video. Urutan dan durasi adegan ditentukan mesin.js, jadi klip dipilih, bukan digeser.
import { computed, ref, useTemplateRef, watch } from "vue";
import { AudioLines, LoaderCircle, Pause, Play, SkipBack, SkipForward, Sparkles, TriangleAlert, Volume2, VolumeX, ZoomIn } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Slider } from "@/components/ui/slider";
import { Toggle } from "@/components/ui/toggle";
import { t } from "@/lib/i18n";
import type { Engine } from "@/lib/video/audio";
import type { Waktu } from "@/lib/video/mesin.js";
import type { Musik } from "@/lib/video/musik.js";
import { JENIS, type Naskah } from "@/lib/video/skema.js";

const props = defineProps<{ script: Naskah; time: Waktu; now: number; selected: number; playing: boolean; disabled: boolean; blank: boolean; thumbs: string[]; bad: Set<number>; voice?: Engine; voicing: boolean; canVoice: boolean; score: Musik; composing: boolean; activity: string; canCompose: boolean; loading: boolean }>();
const music = defineModel<boolean>("music", { required: true });
const volume = defineModel<number>("volume", { required: true });
/** Nilai selama digeser; baru dipakai saat dilepas karena suaranya harus dicampur ulang. */
const sliding = ref<number>();
const audible = computed(() => music.value && (sliding.value ?? volume.value) > 0);
const emit = defineEmits<{ seek: [at: number]; toggle: []; voice: []; compose: [] }>();

const zoom = ref(1);
const scroller = useTemplateRef<HTMLElement>("scroller");
const lane = useTemplateRef<HTMLElement>("lane");
const pct = (at: number) => `${at / props.time.total * 100}%`;
const span = (from: number, to: number) => ({ left: pct(from), width: pct(to - from) });
const ticks = computed(() => {
  const every = zoom.value < 2 ? 5 : zoom.value < 4 ? 2 : 1;
  return Array.from({ length: Math.ceil(props.time.total / every) }, (_, i) => i * every);
});
const stamp = (at: number) => `${Math.floor(at / 60)}:${String(Math.floor(at % 60)).padStart(2, "0")}`;
const precise = (at: number) => `${stamp(at)}.${Math.floor(at * 10 % 10)}`;
/** Klik memindahkan playhead ke titik yang diklik; keyboard (detail 0) memakai posisi bawaan klip. */
function pick(event: MouseEvent, fallback: number) {
  const box = lane.value!.getBoundingClientRect();
  emit("seek", event.detail ? (event.clientX - box.left) / box.width * props.time.total : fallback);
}
function jump(step: -1 | 1) {
  const scenes = props.time.adegan, i = props.selected;
  const back = props.now - scenes[i].mulai > .5 ? i : Math.max(0, i - 1);
  emit("seek", step < 0 ? scenes[back].mulai : scenes[Math.min(scenes.length - 1, i + 1)].mulai);
}
// Saat diperbesar, playhead selalu terlihat.
watch([() => props.now, zoom], () => {
  const view = scroller.value, track = lane.value;
  if (!view || !track || zoom.value === 1) return;
  const visible = view.clientWidth - track.offsetLeft, x = props.now / props.time.total * track.offsetWidth;
  if (x < view.scrollLeft || x > view.scrollLeft + visible - 24) view.scrollLeft = x - visible * .1;
}, { flush: "post" });
const row = "flex items-stretch";
const head = "sticky left-0 z-20 flex w-24 shrink-0 items-center gap-1 border-r bg-card px-3 text-xs text-muted-foreground";
const clip = "absolute inset-y-0.5 h-auto min-w-0 justify-start gap-1 overflow-hidden rounded-md border px-2 text-xs font-normal";
</script>

<template>
  <section class="flex h-full min-w-0 flex-col bg-card @max-2xl:border-t" :aria-label="t('Timeline', 'Timeline')">
    <div class="grid shrink-0 grid-cols-[1fr_auto_1fr] items-center gap-2 border-b px-3 py-1.5">
      <div class="flex min-w-0 items-center gap-3 text-xs text-muted-foreground">
        <span class="whitespace-nowrap tabular-nums"><strong class="font-medium text-foreground">{{ precise(blank ? 0 : now) }}</strong> / {{ precise(time.total) }}</span>
        <span v-if="voice" class="flex min-w-0 items-center gap-1"><AudioLines class="size-3.5 shrink-0" aria-hidden="true" /><span class="truncate">{{ voice === "elevenlabs" ? "ElevenLabs" : voice === "recording" ? t("Rekaman sendiri", "Own recording") : "Supertonic" }}</span></span>
        <AppTooltip v-else :text="t('Pratinjau masih tanpa suara. Hanya kalimat baru yang memakai kuota.', 'The preview is still silent. Only new sentences use quota.')">
          <Button type="button" variant="outline" size="sm" :disabled="blank || voicing || !canVoice" @click="emit('voice')"><LoaderCircle v-if="voicing" class="animate-spin" /><AudioLines v-else />{{ t("Buat suara", "Create voice") }}</Button>
        </AppTooltip>
      </div>
      <div class="flex items-center gap-1">
        <AppTooltip :text="t('Adegan sebelumnya', 'Previous scene')">
          <Button type="button" variant="ghost" size="icon-sm" :disabled="blank" :aria-label="t('Adegan sebelumnya', 'Previous scene')" @click="jump(-1)"><SkipBack /></Button>
        </AppTooltip>
        <AppTooltip :text="t('Putar atau jeda (Spasi)', 'Play or pause (Space)')">
          <Button type="button" size="icon-sm" :disabled="disabled || blank" :aria-label="playing ? t('Jeda', 'Pause') : t('Putar pratinjau', 'Play preview')" @click="emit('toggle')"><LoaderCircle v-if="loading" class="animate-spin" /><Pause v-else-if="playing" /><Play v-else /></Button>
        </AppTooltip>
        <AppTooltip :text="t('Adegan berikutnya', 'Next scene')">
          <Button type="button" variant="ghost" size="icon-sm" :disabled="blank" :aria-label="t('Adegan berikutnya', 'Next scene')" @click="jump(1)"><SkipForward /></Button>
        </AppTooltip>
      </div>
      <div class="flex items-center gap-2 justify-self-end text-muted-foreground">
        <ZoomIn class="size-4" aria-hidden="true" />
        <Slider class="w-24" :model-value="[zoom]" :min="1" :max="6" :step="0.5" :aria-label="t('Perbesar timeline', 'Zoom the timeline')" @update:model-value="zoom = $event?.[0] ?? 1" />
      </div>
    </div>

    <div ref="scroller" class="flex min-h-0 flex-1 flex-col overflow-auto pb-2">
      <!-- Tinggi tambahan dari panel dipakai jalur Adegan. -->
      <div class="relative grid flex-[1_0_auto] grid-rows-[1.75rem_minmax(4.5rem,1fr)_2rem_2rem] gap-1" :style="{ width: `calc(6rem + (100% - 6rem) * ${zoom})` }">
        <div :class="row" class="sticky top-0 z-30 bg-card">
          <div :class="head" />
          <div ref="lane" class="relative min-w-0 flex-1 border-b">
            <span v-for="at in ticks" :key="at" class="pointer-events-none absolute inset-y-0 border-l pl-1 text-[10px] leading-4 tabular-nums text-muted-foreground" :style="{ left: pct(at) }">{{ stamp(at) }}</span>
            <Slider v-if="!blank" class="absolute inset-0 z-10 cursor-pointer items-end [&_[data-slot=slider-range]]:bg-transparent [&_[data-slot=slider-thumb]]:size-3 [&_[data-slot=slider-thumb]]:border-0 [&_[data-slot=slider-thumb]]:bg-primary [&_[data-slot=slider-track]]:bg-transparent"
              thumb-alignment="overflow" :model-value="[now]" :min="0" :max="time.total" :step="0.1" :aria-label="t('Posisi pratinjau', 'Preview position')" @update:model-value="emit('seek', $event?.[0] ?? 0)" />
          </div>
        </div>

        <div :class="row">
          <div :class="head">{{ t("Adegan", "Scenes") }}</div>
          <div v-if="!blank" class="relative min-w-0 flex-1">
            <Button v-for="(scene, i) in script.adegan" :key="i" type="button" variant="ghost" :aria-pressed="i === selected"
              :class="[clip, 'flex-col items-stretch gap-0 bg-muted p-0', i === selected && 'border-primary ring-1 ring-primary']"
              :style="span(time.adegan[i].mulai, time.adegan[i].selesai)" @click="pick($event, time.adegan[i].selesai - .5)" data-video-clip>
              <span class="flex h-5 shrink-0 items-center gap-1 px-1.5" :class="i === selected ? 'bg-primary text-primary-foreground' : 'bg-accent text-accent-foreground'">
                <TriangleAlert v-if="bad.has(i)" class="size-3" :aria-label="t('Perlu diperiksa', 'Needs checking')" />
                <span class="truncate">{{ i + 1 }}. {{ JENIS[scene.jenis].nama }}</span>
              </span>
              <span class="min-h-0 flex-1 bg-contain bg-left bg-repeat-x" :style="thumbs[i] ? { backgroundImage: `url(${thumbs[i]})` } : undefined" />
            </Button>
          </div>
        </div>

        <div :class="row">
          <div :class="head">{{ t("Narasi", "Narration") }}</div>
          <div v-if="!blank" class="relative min-w-0 flex-1">
            <template v-for="(scene, i) in time.adegan" :key="i">
              <Button v-for="(line, n) in scene.kalimat" :key="n" type="button" variant="ghost" :class="[clip, 'bg-accent text-accent-foreground']"
                :style="span(line.a, line.b)" :title="line.teks" @click="pick($event, line.b - .1)" data-video-clip><span class="truncate">{{ line.teks }}</span></Button>
            </template>
          </div>
        </div>

        <div :class="row">
          <div :class="head" class="justify-between pr-1">
            {{ t("Musik", "Music") }}
            <Popover>
              <AppTooltip :text="t('Volume musik latar', 'Background music volume')">
                <PopoverTrigger as-child>
                  <Button type="button" variant="ghost" size="icon-sm" class="size-6" :class="audible && 'bg-accent text-accent-foreground'" :aria-label="t('Volume musik latar', 'Background music volume')"><Volume2 v-if="audible" /><VolumeX v-else /></Button>
                </PopoverTrigger>
              </AppTooltip>
              <PopoverContent side="top" class="flex w-auto flex-col items-center gap-2 p-2 text-xs">
                <span class="w-9 text-center tabular-nums">{{ sliding ?? volume }}%</span>
                <Slider orientation="vertical" class="data-[orientation=vertical]:h-28 data-[orientation=vertical]:min-h-0 [&_[data-slot=slider-thumb]]:size-3 [&_[data-slot=slider-track]]:bg-foreground/15" :model-value="[sliding ?? volume]" :min="0" :max="200" :step="5" :disabled="disabled || !music" :aria-label="t('Volume musik', 'Music volume')"
                  @update:model-value="sliding = $event?.[0]" @value-commit="volume = $event[0]; sliding = undefined" />
                <AppTooltip side="right" :text="music ? t('Matikan musik latar', 'Turn background music off') : t('Nyalakan musik latar', 'Turn background music on')">
                  <Toggle v-model="music" size="sm" class="h-6 min-w-6 px-1" :aria-label="t('Musik latar', 'Background music')"><Volume2 v-if="music" /><VolumeX v-else /></Toggle>
                </AppTooltip>
              </PopoverContent>
            </Popover>
          </div>
          <div class="relative min-w-0 flex-1">
            <div class="absolute inset-x-0 inset-y-0.5 flex items-center gap-2 rounded-md border px-2 text-xs text-muted-foreground" :class="music ? 'bg-muted' : 'border-dashed'">
              <span class="truncate">{{ activity ? activity : !music ? t("Tanpa musik", "No music") : blank ? t("Musik mengikuti naskah", "The music follows the script") : `${score.suasana} · ${score.tempo} BPM` }}</span>
              <AppTooltip v-if="music && !blank" :text="t('AI menyusun musik baru yang cocok dengan isi video', 'The AI composes new music that fits the video')">
                <Button type="button" variant="ghost" size="sm" class="h-6 shrink-0 px-2 text-xs" :disabled="disabled || composing || voicing || !canCompose" @click="emit('compose')"><LoaderCircle v-if="composing" class="animate-spin" /><Sparkles v-else />{{ composing ? t("Menyusun musik", "Composing") : t("Susun musik", "Compose music") }}</Button>
              </AppTooltip>
            </div>
          </div>
        </div>

        <div v-if="!blank" class="pointer-events-none absolute top-6 bottom-0 z-10 w-px bg-primary" :style="{ left: `calc(6rem + (100% - 6rem) * ${now / time.total})` }" />
      </div>
    </div>
  </section>
</template>
