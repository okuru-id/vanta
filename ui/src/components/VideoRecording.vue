<script setup lang="ts">
// Rekaman sendiri: unggah satu file, dipotong otomatis per kalimat, lalu batasnya bisa dikoreksi.
import { computed, nextTick, onUnmounted, ref, shallowRef, useTemplateRef } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { ChevronDown, ClipboardCopy, LoaderCircle, Play, Scissors, TriangleAlert, Upload } from "@lucide/vue";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Slider } from "@/components/ui/slider";
import { t } from "@/lib/i18n";
import { SR, cutRecording, recordingClips, voiceText, type PAUSES } from "@/lib/video/audio";
import { deleteRecording, recordingPcm, type Recording } from "@/lib/video/recording";

const props = defineProps<{ lines: string[]; says: string; blank: boolean; busy: boolean }>();
const recording = defineModel<Recording | undefined>({ required: true });
const emit = defineEmits<{ ready: []; play: [pcm: Int16Array]; stop: [] }>();

const loading = ref(false);
const error = ref("");
/** Jumlah kalimatnya sudah lain, misalnya durasi video diganti: potongannya tidak bisa dipakai lagi. */
const recut = computed(() => !!recording.value && recording.value.cuts.length !== props.lines.length - 1);
/** Kalimat yang teksnya berubah sejak direkam; suaranya masih yang lama. */
const changed = computed(() => props.lines.flatMap((line, i) => recording.value && line !== recording.value.lines[i] ? [i + 1] : []));

async function upload() {
  const path = await open({ multiple: false, title: t("Pilih rekaman narasi", "Choose the narration recording"), filters: [{ name: "Audio", extensions: ["mp3", "wav", "m4a", "aac", "ogg", "opus", "flac", "webm", "mp4"] }] });
  if (typeof path !== "string") return;
  loading.value = true;
  error.value = "";
  let id = "";
  try {
    id = await invoke<string>("video_recording_import", { path });
    const lines = [...props.lines], found = cutRecording(await recordingPcm(id), lines);
    deleteRecording(recording.value?.id);
    recording.value = { id, name: path.split(/[\\/]/).pop()!, ...found, lines };
    await nextTick();
    if (found.doubt.length) void review(); else emit("ready");
  } catch (e) {
    deleteRecording(id);
    error.value = e instanceof Error ? e.message : String(e);
  }
  loading.value = false;
}
async function copyLines(pause: keyof typeof PAUSES) {
  try {
    await navigator.clipboard.writeText(voiceText(props.lines, props.says, pause));
    toast.success(pause === "none" ? t("Naskah tersalin", "Script copied") : t("Tersalin, tinggal tempel di ElevenLabs", "Copied, ready to paste into ElevenLabs"));
  } catch (e) { toast.error(String(e)); }
}

// ---------- Koreksi batas ----------
const wave = useTemplateRef<HTMLCanvasElement>("wave");
const reviewing = ref(false);
const pcm = shallowRef<Int16Array>();
const cuts = ref<number[]>([]);
const doubt = ref<number[]>([]);
const total = computed(() => (pcm.value?.length ?? 0) / SR);
const pieces = computed(() => props.lines.map((line, i) => ({ line, from: cuts.value[i - 1] ?? 0, to: cuts.value[i] ?? total.value })));
async function review() {
  error.value = "";
  try {
    pcm.value = await recordingPcm(recording.value!.id);
    cuts.value = [...recording.value!.cuts];
    doubt.value = [...recording.value!.doubt];
    reviewing.value = true;
    await nextTick();
    draw();
  } catch (e) { error.value = String(e); }
}
function draw() {
  const canvas = wave.value, samples = pcm.value;
  if (!canvas || !samples) return;
  const w = canvas.width = canvas.clientWidth * devicePixelRatio, h = canvas.height = canvas.clientHeight * devicePixelRatio;
  const g = canvas.getContext("2d")!, step = samples.length / w;
  let top = 1;
  for (let i = 0; i < samples.length; i += 7) top = Math.max(top, Math.abs(samples[i]));
  g.fillStyle = getComputedStyle(canvas).color;
  for (let x = 0; x < w; x++) {
    let peak = 0;
    for (let i = Math.floor(x * step); i < (x + 1) * step; i += 3) peak = Math.max(peak, Math.abs(samples[i]));
    const y = Math.max(1, peak / top * h * .9);
    g.fillRect(x, (h - y) / 2, 1, y);
  }
}
function detect() {
  ({ cuts: cuts.value, doubt: doubt.value } = cutRecording(pcm.value!, props.lines));
}
/** Yang diputar persis yang dipakai di video, jadi kata yang terpotong langsung terdengar. */
function listen(i: number) {
  const clip = recordingClips(pcm.value!, cuts.value)[i];
  if (clip.byteLength) emit("play", new Int16Array(clip));
  else toast.warning(t("Bagian ini tidak berisi suara.", "This part has no speech."));
}
function save() {
  recording.value = { ...recording.value!, cuts: [...cuts.value], doubt: [] };
  reviewing.value = false;
  emit("stop");
  void nextTick(() => emit("ready"));
}
onUnmounted(() => emit("stop"));
</script>

<template>
  <div class="grid grid-cols-1 gap-3">
    <p v-if="blank" class="text-sm text-muted-foreground">{{ t("Tulis naskahnya dulu, lalu rekam bacaannya.", "Write the script first, then record yourself reading it.") }}</p>
    <template v-else>
      <div class="flex items-center justify-between gap-2">
        <h3 class="text-sm font-medium">{{ t("Baca naskah ini", "Read this script") }}</h3>
        <DropdownMenu>
          <DropdownMenuTrigger as-child><Button type="button" variant="ghost" size="sm"><ClipboardCopy />{{ t("Salin", "Copy") }}<ChevronDown /></Button></DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem @select="copyLines('tags')">{{ t("Untuk ElevenLabs v3 atau v4", "For ElevenLabs v3 or v4") }}</DropdownMenuItem>
            <DropdownMenuItem @select="copyLines('breaks')">{{ t("Untuk ElevenLabs v2 atau Flash", "For ElevenLabs v2 or Flash") }}</DropdownMenuItem>
            <DropdownMenuItem @select="copyLines('none')">{{ t("Teks biasa", "Plain text") }}</DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      <ol class="max-h-56 list-decimal space-y-1.5 overflow-y-auto rounded-md border py-2 pr-3 pl-8 text-sm marker:text-muted-foreground">
        <li v-for="(line, i) in lines" :key="i">{{ line }}</li>
      </ol>
      <p class="text-xs text-muted-foreground">{{ t("Rekam sendiri dalam satu file dengan jeda sekitar satu detik setelah tiap kalimat. Atau salin untuk ElevenLabs, unduh audionya, lalu unggah di sini.", "Record yourself in one file, pausing for about a second after each sentence. Or copy it for ElevenLabs, download the audio, then upload it here.") }}</p>
      <div v-if="recording" class="grid gap-2 rounded-md border p-3">
        <p class="truncate text-sm font-medium" :title="recording.name">{{ recording.name }}</p>
        <div v-if="recut || changed.length" class="grid justify-items-start gap-2 text-xs">
          <p class="text-destructive">{{ recut || changed.length === lines.length ? t("Naskah sudah berganti sejak direkam. Rekam ulang, lalu unggah lagi.", "The script has been replaced since this recording. Record it again, then upload it.")
            : t(`Teks kalimat ${changed.join(", ")} berubah sejak direkam, tetapi suaranya masih yang lama.`, `The text of sentence ${changed.join(", ")} has changed since this recording, but the voice has not.`) }}</p>
          <Button v-if="!recut" type="button" variant="outline" size="sm" @click="recording = { ...recording, lines: [...lines] }">{{ t("Suaranya sudah cocok", "The voice already matches") }}</Button>
        </div>
        <Button type="button" variant="outline" size="sm" class="justify-self-start" :disabled="busy || loading || recut" @click="review"><Scissors />{{ t("Periksa potongan", "Check the cuts") }}</Button>
      </div>
      <Button type="button" :variant="recording ? 'outline' : 'default'" class="justify-self-start" :disabled="busy || loading" @click="upload">
        <LoaderCircle v-if="loading" class="animate-spin" /><Upload v-else />{{ recording ? t("Ganti rekaman", "Replace the recording") : t("Unggah rekaman", "Upload a recording") }}
      </Button>
      <p v-if="error" role="alert" class="text-sm break-words text-destructive">{{ error }}</p>
    </template>

    <Dialog v-model:open="reviewing" @update:open="$event || emit('stop')">
      <DialogContent class="flex max-h-[85vh] flex-col sm:max-w-4xl">
        <DialogHeader>
          <DialogTitle>{{ t("Periksa potongan", "Check the cuts") }}</DialogTitle>
          <DialogDescription>
            {{ doubt.length ? t(`Kalimat ${doubt.map(i => i + 1).join(", ")} kurang pasti. Putar dulu, lalu geser garisnya ke jeda yang benar.`, `Sentence ${doubt.map(i => i + 1).join(", ")} is uncertain. Play it, then drag its line to the right pause.`)
              : t("Geser garis ke jeda antarkalimat bila ada kata yang terpotong.", "Drag a line to the pause between sentences if a word is cut off.") }}
          </DialogDescription>
        </DialogHeader>
        <div class="shrink-0 overflow-x-auto rounded-md border bg-muted/40">
          <div class="relative h-32" :style="{ minWidth: `${lines.length * 4.7}rem` }">
            <canvas ref="wave" class="absolute inset-x-0 top-5 h-[calc(100%-1.25rem)] w-full text-muted-foreground" aria-hidden="true" />
            <span v-for="(p, i) in pieces" :key="i" class="pointer-events-none absolute top-0 h-5 truncate pl-1.5 text-xs leading-5 tabular-nums" :class="doubt.includes(i) ? 'font-semibold text-destructive' : 'text-muted-foreground'"
              :style="{ left: `${p.from / total * 100}%`, width: `${(p.to - p.from) / total * 100}%` }">{{ i + 1 }}</span>
            <Slider v-model="cuts" :min="0" :max="total" :step="0.01" :min-steps-between-thumbs="10" thumb-alignment="overflow" :aria-label="t('Batas kalimat', 'Sentence boundaries')"
              class="absolute inset-0 h-full items-stretch [&_[data-slot=slider-thumb]]:h-32 [&_[data-slot=slider-thumb]]:w-1 [&_[data-slot=slider-thumb]]:cursor-ew-resize [&_[data-slot=slider-thumb]]:rounded-none [&_[data-slot=slider-thumb]]:border-0 [&_[data-slot=slider-thumb]]:bg-primary [&_[data-slot=slider-track]]:h-full! [&_[data-slot=slider-track]]:bg-transparent [&_[data-slot=slider-range]]:bg-transparent" />
          </div>
        </div>
        <ul class="min-h-0 flex-1 overflow-y-auto">
          <li v-for="(p, i) in pieces" :key="i">
            <Button type="button" variant="ghost" size="sm" class="h-auto min-h-8 w-full justify-start gap-2 text-left font-normal whitespace-normal" @click="listen(i)">
              <Play class="shrink-0" :aria-label="t('Putar', 'Play')" />
              <span class="w-5 shrink-0 text-right tabular-nums text-muted-foreground">{{ i + 1 }}</span>
              <span class="min-w-0 flex-1">{{ p.line }}</span>
              <TriangleAlert v-if="doubt.includes(i)" class="shrink-0 text-destructive" :aria-label="t('Kurang pasti', 'Uncertain')" />
              <span class="shrink-0 tabular-nums text-muted-foreground">{{ (p.to - p.from).toFixed(1) }} {{ t("dtk", "s") }}</span>
            </Button>
          </li>
        </ul>
        <DialogFooter>
          <Button type="button" variant="ghost" class="sm:mr-auto" @click="detect">{{ t("Deteksi ulang", "Detect again") }}</Button>
          <Button type="button" variant="outline" @click="reviewing = false; emit('stop')">{{ t("Batal", "Cancel") }}</Button>
          <Button type="button" @click="save">{{ t("Pakai potongan ini", "Use these cuts") }}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>
