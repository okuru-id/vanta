<script setup lang="ts">
import { computed, onActivated, onDeactivated, onMounted, onUnmounted, ref, shallowRef, useTemplateRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { toast } from "vue-sonner";
import { useDebounceFn, useElementSize, useEventListener } from "@vueuse/core";
import { Clapperboard, ClipboardCopy, FolderOpen, ImagePlus, LoaderCircle, Play, Plus, RectangleHorizontal, RectangleVertical, RefreshCw, Shuffle, Sparkles, Trash2, Volume2, X } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import VideoInspector from "@/components/VideoInspector.vue";
import VideoKeyField from "@/components/VideoKeyField.vue";
import VideoPanels from "@/components/VideoPanels.vue";
import VideoPicker from "@/components/VideoPicker.vue";
import VideoProgress from "@/components/VideoProgress.vue";
import VideoRecording from "@/components/VideoRecording.vue";
import VideoRewrite from "@/components/VideoRewrite.vue";
import VideoStage from "@/components/VideoStage.vue";
import VideoTimeline from "@/components/VideoTimeline.vue";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Field, FieldDescription, FieldLabel, FieldTitle } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { agentProfiles, knownAgentModels, selectableProfiles } from "@/lib/agentThreads";
import { confirm } from "@/lib/confirm";
import { dbSet, useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { RATES, SR, pronounce, speakAll, subtitles, type Convert, type Engine, type fit } from "@/lib/video/audio";
import { scriptAgent } from "@/lib/video/agent";
import { adeganKurang, gambarKosong, lepasGambar, type Gambar } from "@/lib/video/gambar.js";
import { loadPictures } from "@/lib/video/icons";
import { FPS, buatPelukis, daftarIkon, ukuranVideo, waktuPerkiraan, type Orientation, type Visual, type Waktu } from "@/lib/video/mesin.js";
import { deleteRecording, recordingPcm, type Recording } from "@/lib/video/recording";
import { aturanMusik, musikBawaan, rapikanMusik, type Musik } from "@/lib/video/musik.js";
import { begin as beginStep, end as endStep, readPartial, running, tail, type Activity, type Step } from "@/lib/video/progress";
import { painter } from "@/lib/video/pelukis";
import type { Panggung } from "@/lib/video/panggung.js";
import { accept, drawScenes, writeMusic, writeScene, writeScript, type Ask } from "@/lib/video/script";
import { CONTOH, DURASI, JENIS, KERANGKA, LATAR, TEMA, ambilJSON, buatPerintah, durasiNaskah, jumlahAdegan, rapikan, type Kerangka, type Latar, type Naskah, type Tema } from "@/lib/video/skema.js";

interface Project { id: string; topic: string; frame: Kerangka; duration?: number; orientation?: Orientation; visual?: Visual; audience: string; says: string; script: Naskah; music?: Musik; recording?: Recording }
interface Status { ffmpeg: boolean; supertonic: boolean; keys: string[]; workspace: string }

const emit = defineEmits<{ needsUi: [active: boolean] }>();
// Isi tab tetap terpasang supaya ketikan dan daftar yang sudah dimuat tidak hilang.
const page = "grid grid-cols-[minmax(0,1fr)] content-start gap-4 p-3 data-[state=inactive]:hidden";
const heading = "text-sm font-semibold";
const PROVIDERS = [
  { id: "agent", name: t("Agent Vanta", "Vanta agent") },
  { id: "claude", name: "Claude", model: "claude-opus-5-6" },
  { id: "openai", name: "OpenAI" },
  { id: "gemini", name: "Gemini" },
  { id: "ollama", name: "Ollama", url: "http://localhost:11434" },
  { id: "custom", name: t("Lainnya", "Other"), url: "https://openrouter.ai/api/v1" },
];
const AUDIENCES = ["Umum dan dewasa", "Siswa SMP dan SMA", "Anak SD, bahasa sangat sederhana"];
const VOICES = Array.from({ length: 10 }, (_, i) => ({ id: String(i), name: i < 5 ? t(`Perempuan ${i + 1}`, `Female ${i + 1}`) : t(`Laki-laki ${i - 4}`, `Male ${i - 4}`) }));

const settings = useDb("vanta-video-settings", {
  project: "", provider: "agent", agent: "", models: {} as Record<string, string>, urls: {} as Record<string, string>,
  engine: "elevenlabs" as Engine, voice: "", voiceModel: "eleven_multilingual_v2", backup: "0", music: true, musicVolume: 100,
});
/** Persen dari keras bawaan. Pengaturan yang tersimpan sebelum ada pilihan ini belum punya nilainya. */
const musicVolume = computed({ get: () => settings.value.musicVolume ?? 100, set: value => { settings.value.musicVolume = value; } });
const projects = useDb<Project[]>("vanta-video-projects", []);
const emptyScript = (frame: Kerangka, durasi?: number) => rapikan({}, frame, { durasi }).naskah;
const newProject = (): Project => ({
  id: crypto.randomUUID(), topic: "", frame: "otomatis", audience: AUDIENCES[0], says: "", script: emptyScript("otomatis"),
});
// Proyek dari sebelum ada pilihan latar: tampilannya dipertahankan, penulisan berikutnya memakai susunan otomatis.
for (const p of projects.value as (Project & { theme?: Tema })[]) if (!p.script.gaya) {
  p.script.gaya = { tema: p.theme ?? "langit", latar: "bukit", acak: 0 };
  if (p.frame === "penjelasan") p.frame = "otomatis";
  delete p.theme;
}
if (!projects.value.length) projects.value = [newProject()];
const project = computed(() => projects.value.find(p => p.id === settings.value.project) ?? projects.value[0]);
/** Belum ada teks sama sekali; ikon, angka, dan pilihan punya nilai bawaan, jadi tidak dihitung. */
const blank = computed(() => project.value.script.adegan.every(scene => Object.entries(JENIS[scene.jenis].kolom).every(([key, field]) => !["teks", "narasi"].includes(field.jenis) || !scene[key])));
/** Durasi untuk penulisan berikutnya; naskah yang sudah ada tetap sepanjang jumlah adegannya. */
const duration = computed({ get: () => project.value.duration ?? durasiNaskah(project.value.script), set: value => { project.value.duration = value; } });
const visual = computed(() => project.value.visual ?? "canvas");
const orientation = computed(() => project.value.orientation ?? "vertical");
const videoSize = computed(() => ukuranVideo(orientation.value));
watch([() => project.value.frame, duration], ([frame, durasi]) => {
  const { script } = project.value;
  if (blank.value && (script.kerangka !== frame || durasiNaskah(script) !== durasi)) project.value.script = emptyScript(frame, durasi);
});
function addProject() {
  const next = newProject();
  projects.value = [next, ...projects.value];
  settings.value.project = next.id;
}
async function removeProject() {
  const target = project.value;
  if (!(await confirm({ title: t("Hapus proyek video?", "Delete this video project?"), description: target.topic || t("Tanpa topik", "Untitled"), action: t("Hapus", "Delete"), destructive: true }))) return;
  deleteRecording(target.recording?.id);
  for (const style of STYLES) dbSet(artKey(target.id, style), null);
  const rest = projects.value.filter(p => p.id !== target.id);
  projects.value = rest.length ? rest : [newProject()];
}

const status = ref<Status>({ ffmpeg: true, supertonic: true, keys: [], workspace: "" });
const results = ref<string[]>([]);
const refreshStatus = () => invoke<Status>("video_status").then(s => { status.value = s; }).catch(e => toast.error(String(e)));
const refreshResults = () => invoke<string[]>("video_results").then(r => { results.value = r; }).catch(() => {});
const openResult = (name: string | null) => invoke("video_open", { name }).catch(e => toast.error(String(e)));

// ---------- Naskah ----------
const provider = computed(() => PROVIDERS.find(p => p.id === settings.value.provider) ?? PROVIDERS[0]);
const aiModel = computed({
  get: () => settings.value.models[provider.value.id] ?? provider.value.model ?? "",
  set: v => { settings.value.models[provider.value.id] = v; },
});
const agents = computed(() => selectableProfiles(agentProfiles.value));
const agent = computed(() => agents.value.find(p => p.id === settings.value.agent) ?? agents.value[0]);
/** Reka UI tidak menerima nilai kosong; `default` = model default profil atau bawaan agent. */
const agentModel = computed({
  get: () => settings.value.models[`agent:${agent.value?.id}`] || "default",
  set: v => { settings.value.models[`agent:${agent.value?.id}`] = v === "default" ? "" : v; },
});
const agentModels = computed(() => {
  const known = knownAgentModels.value[agent.value?.id ?? ""] ?? [], picked = agentModel.value;
  return picked === "default" || known.some(m => m.id === picked) ? known : [{ id: picked, label: picked }, ...known];
});
const aiUrl = computed(() => settings.value.urls[provider.value.id] ?? provider.value.url ?? "");
async function changeUrl(url: string) {
  const id = provider.value.id;
  if (url.trim() === aiUrl.value) return;
  // Kunci lama tidak boleh terkirim ke alamat baru.
  if (status.value.keys.includes(id)) await invoke("vault_value", { id: `video-${id}`, action: "delete", value: null }).catch(() => {});
  settings.value.urls[id] = url.trim();
  void refreshStatus();
}
const loadModels = async () => (await invoke<string[]>("video_models", { providerId: provider.value.id, url: aiUrl.value })).sort().map(id => ({ id, name: id }));
/** Susunan tiga video terakhir, supaya AI tidak mengulangnya. */
const recent = computed(() => projects.value.filter(p => p.id !== project.value.id && p.script.adegan.some(a => a.narasi1)).slice(0, 3)
  .map(({ script: { adegan, gaya } }) => `${adegan.slice(1, -1).map(a => a.jenis).join(", ")}; tema ${gaya.tema}; latar ${gaya.latar}`));
// Draf revisi hanya untuk proyek ini. Pertahankan saat gagal atau dibatalkan.
const scriptNotes = ref<Record<string, string>>({});
const topic = computed(() => {
  const { id, topic, frame, audience, script } = project.value;
  const komentar = !blank.value && scriptNotes.value[id]?.trim();
  return {
    topik: topic.trim(), kerangka: frame, penonton: audience, durasi: duration.value,
    hindari: komentar ? [] : recent.value,
    revisi: komentar ? { komentar, naskah: script } : undefined,
  };
});
// Ilustrasi disimpan terpisah dari proyek: ukurannya ratusan KB dan jarang berubah.
// Model 3D dan ilustrasi datar disimpan sendiri-sendiri, jadi ganti gaya tidak menghapus salah satunya.
const STYLES: Visual[] = ["canvas", "three"];
const artKey = (id: string, style: Visual) => style === "three" ? `video-art3/${id}` : `video-art/${id}`;
const art = shallowRef<Gambar>(gambarKosong());
async function loadArt(id: string, style: Visual): Promise<Gambar> {
  try { return JSON.parse(await invoke<string | null>("kv_get", { key: artKey(id, style) }) || "null") ?? gambarKosong(); } catch { return gambarKosong(); }
}
function saveArt(id: string, next: Gambar, style: Visual) {
  if (id === project.value.id && style === visual.value) art.value = next;
  dbSet(artKey(id, style), JSON.stringify(next));
}
watch([() => project.value.id, visual], async ([id, style]) => {
  art.value = gambarKosong();
  const saved = await loadArt(id, style);
  if (id === project.value.id && style === visual.value) art.value = saved;
}, { immediate: true });
const missing = computed(() => blank.value ? 0 : adeganKurang(project.value.script, art.value).length);
const topicReady = computed(() => topic.value.topik.length >= 4);
/** Musik susunan AI, atau bawaan menurut tema sampai AI menyusunnya. */
const music = computed(() => project.value.music ?? musikBawaan(project.value.script));
const recentMusic = () => projects.value.filter(p => p.id !== project.value.id && p.music).slice(0, 3)
  .map(({ music: m }) => `${m!.suasana}; ${m!.tempo} BPM; ${m!.dasar} ${m!.tangga}; ${m!.suara}; akor ${m!.akor}`);
const writing = ref(false);
const composing = ref(false);
const drawing = ref(false);
/** Proyek yang sedang digambar; bisa berbeda dengan yang sedang dibuka. */
const drawingFor = ref("");
const writeError = ref("");
const pasted = ref("");
/** Langkah kerja AI: di pratinjau selama proyek masih kosong, selain itu di tab Naskah. Tetap tampil bila gagal. */
const steps = ref<Step[]>([]);
/** Langkah milik penulisan ulang satu adegan, jadi tampil di panel Adegan. */
const rewriting = ref(false);
const stepList = useTemplateRef<HTMLElement>("stepList");
const aiStep = computed(() => running(steps.value));
watch([stepList, () => aiStep.value?.id], () => stepList.value?.scrollIntoView({ block: "nearest" }), { flush: "post" });
watch(() => project.value.id, () => { if (!busy.value) steps.value = []; });
const activity = computed(() => aiStep.value ? [aiStep.value.label, aiStep.value.detail].filter(Boolean).join(": ") : "");
const LABELS = { plan: t("Merencanakan cerita", "Planning the story"), write: t("Menulis naskah", "Writing the script"), music: t("Menyusun musik", "Composing the music"), art: t("Menggambar adegan", "Drawing the scenes") };
function startSteps(ids: (keyof typeof LABELS)[], labels = LABELS) {
  rewriting.value = labels !== LABELS;
  const name = agent.value?.name, wait = (id: string, label: string): Step => ({ id, label, state: "wait", detail: "", from: 0, took: 0 });
  steps.value = [...(provider.value.id === "agent" ? [wait("connect", t(`Menghubungi ${name}`, `Connecting to ${name}`))] : []), ...ids.map(id => wait(id, labels[id]))];
  go(steps.value[0].id);
}
function go(id: string, label = "", detail = "") {
  // Penyedia berkunci API mengirim jawabannya sekaligus, jadi isinya tidak bisa ditampilkan selagi ditulis.
  beginStep(steps.value, id, label, detail || (provider.value.id === "agent" ? "" : t(`Menunggu jawaban ${provider.value.name}`, `Waiting for ${provider.value.name}`)));
}
/** Jumlah adegan naskah yang sedang ditulis. */
let sceneCount = 0;
const onActivity: Activity = (kind, text) => {
  const next = steps.value.find(s => s.state === "wait");
  if (kind === "ready") { if (aiStep.value?.id === "connect" && next) go(next.id); return; }
  if (!aiStep.value) return;
  if (kind === "think") { if (text.trim()) aiStep.value.detail = t("Berpikir: ", "Thinking: ") + tail(text); return; }
  const { scene, quote } = readPartial(text), at = scene ? t(`Adegan ${scene} dari ${sceneCount}`, `Scene ${scene} of ${sceneCount}`) : "";
  aiStep.value.detail = [at, quote].filter(Boolean).join(" · ") || t("Mulai menulis jawaban", "Starting the answer");
};
/** Sesi agent yang masih terbuka; menggambar memakai beberapa sekaligus. */
const sessions = new Set<ReturnType<typeof scriptAgent>>();
let writeCancelled = false;
function cancelWrite() {
  writeCancelled = true;
  closeAi();
}
/** Tata letak, gaya kartu, dan transisi baru; isi, warna, dan latar tetap. */
const shuffle = (script: Naskah) => { script.gaya.acak = 1 + Math.floor(Math.random() * 1e9); return script; };
const aiReady = computed(() => provider.value.id !== "agent" || !!(agent.value && status.value.workspace));
const busy = computed(() => writing.value || composing.value || drawing.value);
const canWrite = computed(() => topicReady.value && aiReady.value && !busy.value);
/** Sesi agent baru, atau penyedia berkunci API; `closeAi` wajib dipanggil sesudahnya. */
function openAi(activity: Activity = onActivity): Ask & { close?: () => void } {
  const id = provider.value.id, url = aiUrl.value, model = aiModel.value;
  if (id !== "agent") return (system, messages, schema) => invoke<string>("video_ask", { providerId: id, url, model, system, messages, schema });
  const session = scriptAgent(agent.value, status.value.workspace, agentModel.value === "default" ? "" : agentModel.value, activity);
  sessions.add(session);
  return Object.assign(session.ask, { close: () => { if (sessions.delete(session)) void session.close(); } });
}
function closeAi() {
  for (const session of sessions) void session.close();
  sessions.clear();
}
async function compose() {
  const target = project.value;
  let failed = "";
  writeCancelled = false;
  writeError.value = "";
  composing.value = true;
  startSteps(["music"]);
  try {
    target.music = await writeMusic(target.topic, target.script, [...recentMusic(), ...(target.music ? [`${target.music.suasana}; ${target.music.tempo} BPM; ${target.music.suara}`] : [])], openAi());
  } catch (e) { failed = writeCancelled ? "" : e instanceof Error ? e.message : String(e); if (failed) toast.error(t(`Musik belum tersusun: ${failed}`, `The music was not composed: ${failed}`)); }
  closeAi();
  if (failed) endStep(steps.value, "fail", failed); else steps.value = [];
  composing.value = false;
}
function onAttempt(n: number, note: string) {
  if (n) go(`fix${n}`, t(`Memperbaiki naskah (${n}/2)`, `Fixing the script (${n}/2)`), note);
  else if (aiStep.value?.id !== "connect") go("write", "", note);
}
const sceneNotes = ref<Record<string, string>>({});
const sceneNote = computed({
  get: () => sceneNotes.value[`${project.value.id}:${selected.value}`] ?? "",
  set: v => { sceneNotes.value[`${project.value.id}:${selected.value}`] = v; },
});
async function rewriteScene() {
  const target = project.value, style = visual.value, { script } = target, index = selected.value, key = `${target.id}:${index}`;
  let redraw: Gambar | undefined;
  let failed = "";
  writeCancelled = false;
  writing.value = true;
  sceneCount = script.adegan.length;
  startSteps(["write"], { ...LABELS, write: t(`Menulis ulang adegan ${index + 1}`, `Rewriting scene ${index + 1}`) });
  try {
    const scene = await writeScene({ topik: target.topic, penonton: target.audience }, JSON.parse(JSON.stringify(script)), index, sceneNote.value.trim(), openAi(), onAttempt);
    const before = script.adegan[index];
    const drawn = art.value.latar[index];
    script.adegan[index] = scene;
    delete sceneNotes.value[key];
    if (drawn) redraw = lepasGambar(script, art.value, index);
    // Gambar gaya yang satunya juga sudah tidak cocok; dibuat lagi saat gaya itu dipakai.
    const other = STYLES.find(s => s !== style)!, spare = await loadArt(target.id, other);
    if (spare.latar[index]) saveArt(target.id, lepasGambar(script, spare, index), other);
    toast.success(t(`Adegan ${index + 1} sudah ditulis ulang`, `Scene ${index + 1} was rewritten`), { action: { label: t("Kembalikan", "Undo"), onClick: () => {
      script.adegan[index] = before;
      if (!drawn || target.id !== project.value.id || style !== visual.value) return;
      if (drawing.value) cancelWrite();
      saveArt(target.id, { ...art.value, latar: { ...art.value.latar, [index]: drawn } }, style);
    } } });
  } catch (e) { failed = writeCancelled ? "" : e instanceof Error ? e.message : String(e); }
  closeAi();
  if (failed) endStep(steps.value, "fail", failed); else steps.value = [];
  writing.value = false;
  if (redraw) { saveArt(target.id, redraw, style); if (style === visual.value && target.id === project.value.id) void draw(); }
}
function replaceScript(target: Project, script: Naskah) {
  target.script = shuffle(script);
  target.music = undefined;
  delete scriptNotes.value[target.id];
  for (const style of STYLES) saveArt(target.id, gambarKosong(), style);
}
async function write() {
  if (!canWrite.value) return;
  const target = project.value, request = topic.value;
  let ready = false;
  writeCancelled = false;
  writeError.value = "";
  writing.value = true;
  sceneCount = jumlahAdegan(request.durasi);
  startSteps([...(request.kerangka === "otomatis" ? ["plan" as const] : []), "write", "music"]);
  try {
    const ask = openAi(), avoid = recentMusic();
    const script = await writeScript(request, ask, onAttempt);
    if (writeCancelled) return;
    replaceScript(target, script);
    ready = true;
    go("music");
    // Naskah yang sudah jadi tidak hilang hanya karena musiknya gagal.
    try { target.music = await writeMusic(target.topic, script, avoid, ask); } catch { if (!writeCancelled) toast.warning(t("Musik memakai susunan bawaan. Klik Susun musik di timeline untuk mencoba lagi.", "Using the built-in music. Click Compose music in the timeline to try again.")); }
  } catch (e) {
    if (!writeCancelled) writeError.value = e instanceof Error ? e.message : String(e);
  } finally {
    closeAi();
    if (writeError.value) endStep(steps.value, "fail", writeError.value); else steps.value = [];
    writing.value = false;
  }
  if (ready && !writeCancelled) void draw(target);
}
/** Gambar yang belum ada. Naskah sudah bisa dilihat dan disunting selama ini berjalan. */
async function draw(target = project.value, note = "", from?: Gambar) {
  if (busy.value || !aiReady.value) return;
  const style = target.visual ?? "canvas", script: Naskah = JSON.parse(JSON.stringify(target.script)), old = target.id === project.value.id ? art.value : await loadArt(target.id, style), start = from ?? old;
  const show = (done: number, total: number) => { if (aiStep.value) aiStep.value.detail = t(`${done} dari ${total} selesai`, `${done} of ${total} done`); };
  let failed = "";
  writeCancelled = false;
  writeError.value = "";
  drawing.value = true;
  drawingFor.value = target.id;
  startSteps(["art"]);
  if (aiStep.value?.id === "connect") go("art");
  show(0, adeganKurang(script, start).length);
  try {
    const left = await drawScenes(target.topic, script, start, () => { const ask = openAi(() => {}); return { ask, close: () => ask.close?.() }; }, () => writeCancelled, (next, done, total) => {
      // Saat menggambar ulang, yang lama tetap dipakai sampai penggantinya jadi.
      saveArt(target.id, { benda: { ...old.benda, ...next.benda }, latar: { ...old.latar, ...next.latar } }, style);
      show(done, total);
    }, note, style);
    if (left && !writeCancelled) toast.warning(t(`${left} adegan belum tergambar lengkap. Klik Lengkapi ilustrasi untuk mencoba lagi.`, `${left} scenes are not fully drawn. Click Finish the illustrations to try again.`));
  } catch (e) { failed = writeCancelled ? "" : e instanceof Error ? e.message : String(e); if (failed) toast.error(t(`Ilustrasi belum jadi: ${failed}`, `The illustrations were not made: ${failed}`)); }
  closeAi();
  if (failed) endStep(steps.value, "fail", failed); else steps.value = [];
  drawing.value = false;
}
const redrawAll = () => draw(project.value, "", gambarKosong());
const redrawScene = () => draw(project.value, sceneNote.value.trim(), lepasGambar(project.value.script, art.value, selected.value));
async function copyPrompt() {
  const { sistem, pengguna } = buatPerintah(topic.value);
  try {
    await navigator.clipboard.writeText(`${sistem}\n\n${pengguna}\n\nTambahkan satu objek "musik" di JSON yang sama, sejajar dengan adegan1. ${aturanMusik(jumlahAdegan(topic.value.durasi))}`);
    toast.success(t("Perintah tersalin", "Prompt copied"));
  } catch (e) { toast.error(String(e)); }
}
function usePasted() {
  writeError.value = "";
  try {
    const script = accept(pasted.value, project.value.frame, { durasi: duration.value }), { musik } = ambilJSON(pasted.value) as { musik?: unknown };
    replaceScript(project.value, script);
    if (musik) project.value.music = rapikanMusik(musik, musikBawaan(script)).musik;
    pasted.value = "";
    steps.value = [];
  } catch (e) { writeError.value = (e as Error).message; }
}

// ---------- Pratinjau dan timeline ----------
const root = useTemplateRef<HTMLElement>("root");
const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const { width } = useElementSize(root);
const now = ref(1.8);
const picked = ref(0);
/** Naskah baru bisa punya adegan lebih sedikit daripada yang sedang dipilih. */
const selected = computed({ get: () => Math.min(picked.value, project.value.script.adegan.length - 1), set: index => { picked.value = index; } });
const playing = ref(false);
// Dihitung langsung, bukan setelah ikon dimuat: jumlah adegannya harus selalu sama dengan naskah.
const time = computed<Waktu>(() => voice.value?.time ?? waktuPerkiraan(project.value.script));
const thumbs = shallowRef<string[]>([]);
const checked = computed(() => rapikan(project.value.script, project.value.script.kerangka));
const bad = computed(() => new Set([...checked.value.fatal, ...checked.value.masalah].map(s => Number(/^adegan(\d+)\./.exec(s)?.[1]) - 1)));
let paint: ((t: number) => void) | undefined;
let stamp = 0;
const fonts = Promise.all([600, 800].map(w => document.fonts.load(`40px VideoSans${w}`)));
const sceneAt = (at: number) => { const i = time.value.adegan.findIndex(s => at < s.selesai); return i < 0 ? time.value.adegan.length - 1 : i; };
/** Adegan terpilih mengikuti playhead, kecuali saat diputar supaya isian tidak berganti sendiri. */
function seek(at: number) {
  playing.value = false;
  now.value = Math.max(0, Math.min(at, time.value.total));
  selected.value = sceneAt(now.value);
  paint?.(now.value);
}
/** Panggung 3D pratinjau; satu untuk semua proyek, karena WebView membatasi jumlah konteks WebGL. */
let stage: Panggung | null = null;
const noWebgl = ref(false);
/** Three.js baru dimuat saat gaya 3D dipakai; `null` bila WebGL tidak ada. */
const openStage = async () => (await import("@/lib/video/panggung.js")).buatPanggung();
function closeStage() { stage?.tutup(); stage = null; }
const drawThumbs = useDebounceFn((icons: Awaited<ReturnType<typeof loadPictures>>, run: number) => {
  if (run !== stamp || !canvas.value) return;
  const small = Object.assign(document.createElement("canvas"), { width: videoSize.value.width / 10, height: videoSize.value.height / 10 });
  const g = small.getContext("2d")!;
  g.scale(.1, .1);
  const draw = buatPelukis(g, project.value.script, time.value, icons, stage);
  thumbs.value = time.value.adegan.map(s => { draw(s.selesai - .5); return small.toDataURL("image/jpeg", .8); });
}, 300);
async function rebuild() {
  const run = ++stamp, script = project.value.script;
  if (blank.value) { paint = undefined; thumbs.value = []; return; }
  const wide = orientation.value === "horizontal", flat = visual.value === "three" ? gambarKosong() : art.value;
  const [icons] = await Promise.all([loadPictures(script, daftarIkon(script), flat, wide), fonts]);
  const three = visual.value === "three", opened = three && !stage ? await openStage() : null;
  const g = canvas.value?.getContext("2d");
  if (run !== stamp || !g) { opened?.tutup(); return; }
  if (three) { stage ??= opened; noWebgl.value = !stage; stage?.pasang(script, art.value, wide); } else closeStage();
  paint = buatPelukis(g, script, time.value, icons, stage);
  // Menyunting narasi menggeser waktu; pratinjau tetap di adegan yang sedang disunting.
  if (!playing.value && (now.value > time.value.total || sceneAt(now.value) !== selected.value)) now.value = time.value.adegan[selected.value].selesai - .5;
  paint(Math.min(now.value, time.value.total));
  void drawThumbs(icons, run);
}
// Naskah pengganti bisa lebih pendek. Mulai dari pembuka, termasuk setelah menempel jawaban.
watch(() => project.value.script, () => { playing.value = false; now.value = 1.8; selected.value = 0; thumbs.value = []; });
let elapsed = () => 0;
function tick() {
  if (!playing.value) return;
  now.value = elapsed();
  if (now.value >= time.value.total) { seek(0); return; }
  paint?.(now.value);
  requestAnimationFrame(tick);
}
const loading = ref(false);
async function toggle() {
  if (blank.value || loading.value) return;
  if (playing.value) { seek(now.value); return; }
  let pcm: Int16Array | undefined;
  stopAudio();
  if (voice.value || settings.value.music) {
    // Dibuat sebelum menunggu: WebView hanya mengizinkan suara yang dimulai langsung dari klik.
    const context = player = new AudioContext();
    let key: string, volume: number;
    loading.value = true;
    do { // Volume yang digeser lagi selama menunggu langsung dipakai.
      key = trackKey(time.value, voice.value);
      volume = musicVolume.value;
      try { pcm = new Int16Array(await track(time.value, voice.value), 44); } catch (e) { pcm = undefined; toast.error(String(e)); }
    } while (pcm && player === context && volume !== musicVolume.value);
    loading.value = false;
    // Selama menunggu, isi atau suaranya bisa berubah, atau suara lain mulai diputar.
    if (!pcm || player !== context || key !== trackKey(time.value, voice.value)) { if (player === context) stopAudio(); return; }
  }
  const from = now.value;
  playing.value = true;
  if (pcm) {
    // Jam audio menjadi acuan supaya gambar dan suara tidak bergeser.
    const audio = playPcm(pcm, SR, from, player), started = audio.currentTime;
    elapsed = () => from + audio.currentTime - started;
  } else {
    const started = performance.now();
    elapsed = () => from + (performance.now() - started) / 1000;
  }
  requestAnimationFrame(tick);
}
useEventListener("keydown", e => {
  const target = e.target as HTMLElement;
  if (e.code !== "Space" || e.repeat || e.ctrlKey || e.metaKey || e.altKey || rendering.value || !root.value?.offsetParent) return;
  // Tombol dan isian memakai Spasi sendiri; klip dan penggeser timeline tidak.
  if (target !== document.body && !(root.value.contains(target) && target.closest("[data-video-clip], [role=slider]"))) return;
  e.preventDefault();
  toggle();
});
/** Saat menyunting, tampilkan adegan utuh; narasi pertama ditampilkan pada kalimatnya. */
function showField(key: string) {
  const scene = time.value.adegan[selected.value];
  seek(key === "narasi1" ? scene.kalimat[0].b - .1 : scene.selesai - .5);
}

// ---------- Suara ----------
const loadVoices = () => invoke<{ id: string; name: string }[]>("video_voices");
const speak = (engine: Engine, line: string) => invoke<ArrayBuffer>("video_speak", {
  engine, line, voice: engine === "elevenlabs" ? settings.value.voice : settings.value.backup, model: engine === "elevenlabs" ? settings.value.voiceModel : "",
});
const convert: Convert = (pcm, rate, tempo) => invoke<ArrayBuffer>("video_convert", new Uint8Array(pcm.buffer, pcm.byteOffset, pcm.byteLength), { headers: { "x-rate": String(rate), "x-tempo": String(tempo) } });
const quotaNotice = () => toast.warning(t("Kuota ElevenLabs habis. Memakai suara Supertonic.", "ElevenLabs quota is used up. Using the Supertonic voice."));
const sampling = ref<Engine>();
const sampleError = ref("");
let player: AudioContext | undefined;
function stopAudio() {
  void player?.close();
  player = undefined;
}
function playPcm(pcm: Int16Array, rate: number, from = 0, context?: AudioContext) {
  if (!context) stopAudio();
  player = context ?? new AudioContext();
  const buffer = player.createBuffer(1, pcm.length, rate);
  // Angka 16-bit disalin mentah lalu dikecilkan GainNode: jutaan sampel tanpa perulangan JavaScript.
  buffer.getChannelData(0).set(pcm);
  const source = player.createBufferSource(), volume = player.createGain();
  source.buffer = buffer;
  volume.gain.value = 1 / 32768;
  source.connect(volume).connect(player.destination);
  source.start(0, from);
  return player;
}
async function sample(engine: Engine) {
  sampling.value = engine;
  sampleError.value = "";
  try {
    const line = pronounce(String(project.value.script.adegan[0].narasi1 || (CONTOH.isi as Record<string, Record<string, string>>).adegan1.narasi1), project.value.says);
    const spoken = await speakAll([line], engine, speak, () => {}, () => {});
    if (spoken.engine !== engine) quotaNotice();
    playing.value = false;
    playPcm(new Int16Array(spoken.clips[0]), RATES[spoken.engine]);
    void refreshStatus();
  } catch (e) { sampleError.value = String(e); }
  sampling.value = undefined;
}

// Galat suara lama tidak berlaku lagi setelah pilihannya diganti.
watch(() => [settings.value.engine, settings.value.voice, settings.value.voiceModel, settings.value.backup], () => { sampleError.value = ""; });

/** Naskah siap ucap; suara yang sudah dibuat hanya berlaku selama hasil fungsi ini tidak berubah. */
const finalScript = () => rapikan(JSON.parse(JSON.stringify(project.value.script)), project.value.script.kerangka, { paksa: true });
const narration = computed(() => project.value.script.adegan.flatMap(a => [String(a.narasi1), String(a.narasi2)]));
const spokenLines = (script: Naskah) => script.adegan.flatMap(a => [a.narasi1, a.narasi2]).map(line => pronounce(String(line), project.value.says));
const voiceKey = computed(() => {
  const { engine, voice, voiceModel, backup } = settings.value, { recording } = project.value;
  if (engine === "recording") return JSON.stringify([engine, recording?.id, recording?.cuts, spokenLines(finalScript().naskah)]);
  return JSON.stringify([engine, voice, voiceModel, backup, spokenLines(finalScript().naskah)]);
});
type Voice = Awaited<ReturnType<typeof fit>> & { key: string; engine: Engine };
const made = shallowRef<Voice>();
const voice = computed(() => made.value?.key === voiceKey.value ? made.value : undefined);
const voicing = ref(false);
let mixed: { key: string; wav: Promise<ArrayBuffer> } | undefined;
const trackKey = (time: Waktu, voice?: Voice) => JSON.stringify([settings.value.music && [music.value, musicVolume.value], voice?.key, time]);
/** WAV narasi dan musik; tanpa suara hanya musiknya. Hasil terakhir disimpan untuk pratinjau dan render. */
function track(time: Waktu, voice?: Voice) {
  const key = trackKey(time, voice);
  if (mixed?.key !== key) {
    const wav = mixTrack(time, voice);
    mixed = { key, wav };
    wav.catch(() => { if (mixed?.wav === wav) mixed = undefined; });
  }
  return mixed!.wav;
}
/** Musik terakhir disimpan sebelum dicampur, jadi mengubah volume tidak memainkannya ulang dari awal. */
let played: { key: string; pcm: ArrayBuffer } | undefined;
async function playMusic(time: Waktu) {
  const score = { musik: music.value, total: time.total, scenes: time.adegan.map(s => s.mulai), speech: time.adegan.flatMap(s => s.kalimat).map(k => [k.a, k.b]) }, key = JSON.stringify(score);
  if (played?.key !== key) played = { key, pcm: await invoke<ArrayBuffer>("video_music", score) };
  return played.pcm;
}
async function mixTrack(time: Waktu, voice?: Voice) {
  const volume = musicVolume.value / 100, pcm = settings.value.music ? await playMusic(time) : undefined;
  const worker = painter();
  try { return await worker.ask({ kind: "mix", time, lines: voice?.lines ?? [], music: pcm && new Int16Array(pcm), volume }); } finally { worker.close(); }
}
/** Dipakai pratinjau dan render, jadi yang didengar sama dengan yang dirender. */
async function prepareVoice(script: Naskah, share: number) {
  if (voice.value) return voice.value;
  const key = voiceKey.value, wanted = settings.value.engine, lines = spokenLines(script);
  const { recording } = project.value;
  const worker = painter(convert);
  let result: Voice;
  try {
    const spoken = wanted === "recording" ? { engine: wanted, clips: await worker.ask({ kind: "clips", pcm: await recordingPcm(recording!.id), cuts: [...recording!.cuts] }) } : await speakAll(lines, wanted, speak, (done, engine) => {
      step.value = t(`Membuat suara ${engine === "elevenlabs" ? "ElevenLabs" : "Supertonic"} ${done}/${lines.length}`, `Creating ${engine === "elevenlabs" ? "ElevenLabs" : "Supertonic"} speech ${done}/${lines.length}`);
      progress.value = done / lines.length * share;
    }, stop);
    if (spoken.engine !== wanted) quotaNotice();
    result = { ...await worker.ask({ kind: "fit", script, clips: spoken.clips, rate: RATES[spoken.engine], slowest: wanted === "recording" ? 1 : .9 }), key, engine: spoken.engine };
  } finally { worker.close(); }
  stop();
  await track(result.time, result); // Diselesaikan di sini, bukan saat menekan Putar.
  stop();
  return made.value = result;
}
function begin() {
  const final = finalScript();
  renderError.value = final.fatal.length ? t("Naskah masih punya kolom kosong.", "The script still has empty fields.")
    : settings.value.engine === "recording" ? project.value.recording ? "" : t("Unggah rekaman Anda di tab Suara, atau pilih mesin suara lain.", "Upload your recording in the Voice tab, or choose another voice engine.")
    : voice.value || settings.value.engine === "supertonic" || (settings.value.voice && status.value.keys.includes("elevenlabs")) ? ""
    : t("Isi kunci dan pilih suara ElevenLabs di tab Suara, atau pilih Supertonic.", "Add your ElevenLabs key and choose a voice in the Voice tab, or choose Supertonic.");
  const { recording } = project.value;
  if (!renderError.value && settings.value.engine === "recording" && recording!.cuts.length !== narration.value.length - 1)
    renderError.value = t("Jumlah kalimat rekaman berbeda dengan naskah. Unggah rekaman untuk naskah ini di tab Suara.", "The recording has a different number of sentences than the script. Upload a recording of this script in the Voice tab.");
  if (renderError.value) return;
  playing.value = cancelled = false;
  progress.value = 0;
  step.value = t("Menyiapkan suara", "Preparing the voice");
  return final.naskah;
}
async function makeVoice() {
  const script = begin();
  if (!script) return;
  voicing.value = true;
  try { await prepareVoice(script, 100); } catch (e) { if (!cancelled) renderError.value = e instanceof Error ? e.message : String(e); }
  voicing.value = false;
  void refreshStatus();
}
watch([() => project.value.script, voice, visual, orientation, art], () => void rebuild().catch(e => toast.error(String(e))), { deep: true });
watch(playing, on => { if (!on) stopAudio(); }, { flush: "sync" });
// Suara atau musik yang berubah saat diputar menghentikan pemutaran, bukan melanjutkan audio lama.
watch([voice, music, () => settings.value.music], () => { playing.value = false; });
// Volume yang digeser saat diputar langsung terdengar. Sinkron: WebView meminta suara dimulai dari gerakan pengguna.
watch(musicVolume, () => {
  if (!playing.value) return;
  playing.value = false;
  void toggle();
}, { flush: "sync" });

// ---------- Render ----------
const rendering = ref(false);
const step = ref("");
const progress = ref(0);
const renderError = ref("");
let cancelled = false;
const stop = () => { if (cancelled) throw new Error(t("Dibatalkan", "Cancelled")); };
const nameOf = (topic: string) => (topic.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 50) || "video")
  + "-" + new Date().toISOString().replace(/\D/g, "").slice(2, 14);
async function render() {
  const { topic, visual, orientation = "vertical" } = project.value, pictures = art.value;
  const script = begin();
  if (!script) return;
  rendering.value = true;
  let id = "", gpu = "", scenery: Panggung | null = null;
  const worker = painter();
  try {
    const spoken = await prepareVoice(script, 15), { time } = spoken;
    const wide = orientation === "horizontal", images = await loadPictures(script, daftarIkon(script), visual === "three" ? gambarKosong() : pictures, wide, wide ? .8 : 1);
    if (visual === "three") scenery = await openStage();
    let frames = (from: number, to: number) => worker.ask({ kind: "frames", from, to });
    if (scenery) {
      // WebGL hanya ada di halaman: gambar dilukis di sini, lalu dimampatkan di worker.
      const { width, height } = ukuranVideo(orientation), surface = Object.assign(document.createElement("canvas"), { width, height });
      await fonts;
      scenery.pasang(script, pictures, wide, 1);
      const draw = buatPelukis(surface.getContext("2d")!, script, time, images, scenery);
      frames = async (from, to) => {
        const drawn: ImageBitmap[] = [];
        for (let f = from; f < to; f++) { draw(f / FPS); drawn.push(await createImageBitmap(surface)); }
        return worker.ask({ kind: "encode", images: drawn }, drawn);
      };
    } else {
      const icons = new Map(await Promise.all([...images].map(async ([name, image]) => [name, await createImageBitmap(image)] as const)));
      await worker.ask({ kind: "script", script, time, icons, orientation }, [...icons.values()]);
    }
    [id, gpu] = await invoke<[string, string]>("video_render_start", new Uint8Array(await track(time, spoken)), { headers: { "x-orientation": orientation } });
    const total = Math.round(time.total * FPS), headers = { "x-render": id };
    let sent: Promise<unknown> = Promise.resolve();
    // Lima gambar per kiriman; kiriman berikutnya dilukis selagi FFmpeg memproses yang sebelumnya.
    for (let from = 0; from < total; from += 5) {
      const body = new Uint8Array(await frames(from, Math.min(total, from + 5)));
      await sent;
      stop();
      sent = invoke("video_render_frames", body, { headers });
      sent.catch(() => {}); // Ditangani oleh `await sent` berikutnya.
      progress.value = 15 + from / total * 83;
      step.value = t(`Merender gambar ${Math.round(from / total * 100)}%`, `Rendering frames ${Math.round(from / total * 100)}%`) + (gpu ? ` · GPU ${gpu}` : " · CPU");
    }
    await sent;
    step.value = t("Menyelesaikan video", "Finishing the video");
    const name = nameOf(topic);
    await invoke("video_render_finish", { id, name, srt: subtitles(time) });
    toast.success(t("Video selesai", "Video ready"), { action: { label: t("Putar", "Play"), onClick: () => void openResult(name) } });
  } catch (e) {
    if (id) await invoke("video_render_cancel", { id }).catch(() => {});
    if (!cancelled) renderError.value = e instanceof Error ? e.message : String(e);
  }
  scenery?.tutup();
  worker.close();
  rendering.value = false;
  void refreshResults();
  void refreshStatus();
}

watch(() => rendering.value || voicing.value || busy.value, active => emit("needsUi", active));
const download = listen<number>("video-download", e => { step.value = t(`Mengunduh suara Supertonic ${e.payload}%`, `Downloading the Supertonic voice ${e.payload}%`); });
onMounted(() => { void rebuild().catch(e => toast.error(String(e))); void refreshStatus(); void refreshResults(); });
onActivated(() => void rebuild().catch(() => {}));
onDeactivated(() => { playing.value = false; });
onUnmounted(() => { playing.value = false; cancelled = true; cancelWrite(); stopAudio(); closeStage(); void download.then(off => off()); });
</script>

<template>
  <div ref="root" class="flex min-w-0 flex-col @2xl:h-full @2xl:min-h-[32rem] [&_[data-slot=select-value]]:block! [&_[data-slot=select-value]]:truncate">
    <h1 class="sr-only">Video</h1>
    <header class="flex min-w-0 flex-wrap items-center gap-2 border-b bg-card px-3 py-2">
      <Clapperboard class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      <Select :model-value="project.id" @update:model-value="settings.project = String($event)">
        <SelectTrigger size="sm" class="w-72 min-w-0 shrink" :aria-label="t('Proyek', 'Project')"><SelectValue>{{ project.topic || t("Tanpa topik", "Untitled") }}</SelectValue></SelectTrigger>
        <SelectContent class="max-w-[min(28rem,var(--reka-select-content-available-width))]">
          <SelectItem v-for="p in projects" :key="p.id" :value="p.id">{{ p.topic || t("Tanpa topik", "Untitled") }}</SelectItem>
        </SelectContent>
      </Select>
      <AppTooltip :text="t('Proyek baru', 'New project')">
        <Button type="button" variant="ghost" size="icon-sm" :aria-label="t('Proyek baru', 'New project')" @click="addProject"><Plus /></Button>
      </AppTooltip>
      <AppTooltip :text="t('Hapus proyek', 'Delete project')">
        <Button type="button" variant="ghost" size="icon-sm" :disabled="busy" :aria-label="t('Hapus proyek', 'Delete project')" @click="removeProject"><Trash2 /></Button>
      </AppTooltip>
      <div class="ml-auto flex min-w-0 items-center gap-3">
        <template v-if="rendering || voicing">
          <p role="status" class="truncate text-xs tabular-nums text-muted-foreground">{{ step }}</p>
          <Progress class="w-32 shrink-0" :model-value="progress" :aria-label="t('Kemajuan', 'Progress')" />
          <Button type="button" variant="outline" size="sm" @click="cancelled = true"><X />{{ t("Batalkan", "Cancel") }}</Button>
        </template>
        <Button v-else type="button" size="sm" :disabled="blank || !status.ffmpeg || !!sampling || (drawing && drawingFor === project.id)" @click="render"><Clapperboard />{{ t("Render video", "Render video") }}</Button>
      </div>
    </header>

    <div v-if="!status.ffmpeg || renderError" class="grid gap-2 border-b p-3">
      <Alert v-if="!status.ffmpeg" variant="destructive">
        <AlertDescription>
          {{ t("FFmpeg belum terpasang, jadi video belum bisa dirender. Pasang dengan", "FFmpeg is not installed, so videos cannot be rendered yet. Install it with") }}
          <code class="font-mono">sudo apt install ffmpeg</code> (Linux), <code class="font-mono">brew install ffmpeg</code> (macOS), {{ t("atau", "or") }} <code class="font-mono">winget install ffmpeg</code> (Windows).
        </AlertDescription>
      </Alert>
      <p v-if="renderError" role="alert" class="text-sm break-words text-destructive">{{ renderError }}</p>
    </div>

    <VideoPanels>
      <template #left>
        <Tabs default-value="script" class="flex h-full min-w-0 flex-col gap-0 bg-card @max-2xl:border-y">
          <TabsList class="m-3 mb-0 w-auto">
            <TabsTrigger value="script">{{ t("Naskah", "Script") }}</TabsTrigger>
            <TabsTrigger value="voice">{{ t("Suara", "Voice") }}</TabsTrigger>
            <TabsTrigger value="results">{{ t("Hasil", "Results") }}</TabsTrigger>
          </TabsList>
          <div class="relative min-h-0 flex-1 overflow-y-auto">
          <TabsContent value="script" force-mount :class="page">
            <Field class="gap-1.5">
              <FieldLabel for="video-topic">{{ t("Apa yang ingin dijelaskan?", "What do you want to explain?") }}</FieldLabel>
              <Textarea id="video-topic" v-model="project.topic" rows="2" maxlength="300" :placeholder="CONTOH.topik" />
            </Field>
            <Field class="gap-1.5">
              <FieldLabel for="video-frame">{{ t("Kerangka", "Structure") }}</FieldLabel>
              <Select v-model="project.frame">
                <SelectTrigger id="video-frame" class="w-full"><SelectValue /></SelectTrigger>
                <SelectContent><SelectItem v-for="(k, id) in KERANGKA" :key="id" :value="id">{{ k.nama }}</SelectItem></SelectContent>
              </Select>
              <FieldDescription class="text-xs">{{ KERANGKA[project.frame].ket }}</FieldDescription>
            </Field>
            <Field class="gap-1.5">
              <FieldLabel for="video-duration">{{ t("Durasi", "Duration") }}</FieldLabel>
              <Select v-model="duration" :disabled="writing">
                <SelectTrigger id="video-duration" class="w-full"><SelectValue /></SelectTrigger>
                <SelectContent><SelectGroup><SelectItem v-for="d in DURASI" :key="d" :value="d">{{ t(`${d} detik · ${jumlahAdegan(d)} adegan`, `${d} seconds · ${jumlahAdegan(d)} scenes`) }}</SelectItem></SelectGroup></SelectContent>
              </Select>
              <FieldDescription v-if="!blank && duration !== durasiNaskah(project.script)" class="text-xs">{{ t(`Naskah sekarang masih ${durasiNaskah(project.script)} detik. Klik Tulis ulang naskah untuk membuat versi ${duration} detik.`, `The current script is still ${durasiNaskah(project.script)} seconds. Click Rewrite the script to create a ${duration}-second version.`) }}</FieldDescription>
            </Field>
            <Field class="gap-1.5">
              <div class="flex flex-wrap items-baseline justify-between gap-x-2">
                <FieldTitle id="video-orientation">{{ t("Orientasi", "Orientation") }}</FieldTitle>
                <span class="text-xs tabular-nums text-muted-foreground">{{ orientation === "horizontal" ? "16:9" : "9:16" }} · {{ videoSize.width }} × {{ videoSize.height }}</span>
              </div>
              <ToggleGroup type="single" variant="outline" class="w-full" aria-labelledby="video-orientation" :model-value="orientation" :disabled="rendering"
                @update:model-value="$event && (project.orientation = $event as Orientation)">
                <ToggleGroupItem value="vertical" class="flex-1 gap-1 px-1"><RectangleVertical />{{ t("Vertikal", "Vertical") }}</ToggleGroupItem>
                <ToggleGroupItem value="horizontal" class="flex-1 gap-1 px-1"><RectangleHorizontal />{{ t("Horizontal", "Horizontal") }}</ToggleGroupItem>
              </ToggleGroup>
            </Field>
            <Field class="gap-1.5">
              <FieldTitle id="video-visual">{{ t("Gaya visual", "Visual style") }}</FieldTitle>
              <ToggleGroup type="single" variant="outline" class="w-full" aria-labelledby="video-visual" :model-value="visual" :disabled="rendering"
                @update:model-value="$event && (project.visual = $event as Visual)">
                <ToggleGroupItem value="canvas" class="flex-1 px-2">Canvas 2D</ToggleGroupItem>
                <ToggleGroupItem value="three" class="flex-1 px-2">Three.js 3D</ToggleGroupItem>
              </ToggleGroup>
              <FieldDescription v-if="visual === 'three'" class="text-xs">{{ noWebgl ? t("WebGL tidak tersedia di perangkat ini, jadi video memakai gambar 2D.", "WebGL is not available on this device, so the video uses 2D drawings.") : t("Tempat, tokoh, dan benda dibuat AI sebagai model 3D dengan cahaya dan bayangan.", "The AI builds the places, characters and objects as 3D models with light and shadow.") }}</FieldDescription>
            </Field>
            <Field class="gap-1.5">
              <FieldLabel for="video-audience">{{ t("Penonton", "Audience") }}</FieldLabel>
              <Select v-model="project.audience">
                <SelectTrigger id="video-audience" class="w-full"><SelectValue /></SelectTrigger>
                <SelectContent><SelectItem v-for="a in AUDIENCES" :key="a" :value="a">{{ a }}</SelectItem></SelectContent>
              </Select>
            </Field>
            <Field class="gap-1.5">
              <FieldLabel for="video-provider">{{ t("AI penulis naskah", "Script writer AI") }}</FieldLabel>
              <Select v-model="settings.provider" :disabled="writing">
                <SelectTrigger id="video-provider" class="w-full"><SelectValue /></SelectTrigger>
                <SelectContent><SelectItem v-for="p in PROVIDERS" :key="p.id" :value="p.id">{{ p.name }}</SelectItem></SelectContent>
              </Select>
            </Field>
            <div v-if="provider.id === 'agent'" class="grid grid-cols-1 items-start gap-4">
              <Field class="gap-1.5">
                <FieldLabel for="video-agent">Agent</FieldLabel>
                <Select :model-value="agent?.id" :disabled="writing" @update:model-value="settings.agent = String($event)">
                  <SelectTrigger id="video-agent" class="w-full"><SelectValue :placeholder="t('Belum ada agent', 'No agents yet')" /></SelectTrigger>
                  <SelectContent><SelectItem v-for="p in agents" :key="p.id" :value="p.id">{{ p.name }}</SelectItem></SelectContent>
                </Select>
                <FieldDescription class="text-xs">{{ t("Memakai login dan langganan agent yang sudah diatur di Vanta, tanpa kunci API.", "Uses the login and subscription of the agent already set up in Vanta, with no API key.") }}</FieldDescription>
              </Field>
              <Field class="gap-1.5">
                <FieldLabel for="video-agent-model">Model</FieldLabel>
                <Select v-model="agentModel" :disabled="!agent || writing">
                  <SelectTrigger id="video-agent-model" class="w-full"><SelectValue /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="default">{{ t("Default agent", "Agent default") }}</SelectItem>
                    <SelectItem v-for="m in agentModels" :key="m.id" :value="m.id">{{ m.label }}</SelectItem>
                  </SelectContent>
                </Select>
                <FieldDescription v-if="!agentModels.length" class="text-xs">{{ t("Daftar model muncul setelah agent ini dipakai sekali.", "The model list appears after this agent has been used once.") }}</FieldDescription>
              </Field>
            </div>
            <div v-else class="grid grid-cols-1 items-start gap-4">
              <Field v-if="provider.url" class="gap-1.5">
                <FieldLabel for="video-url">{{ t("Alamat server", "Server address") }}</FieldLabel>
                <Input id="video-url" :key="provider.id" :default-value="aiUrl" spellcheck="false" @change="changeUrl(($event.target as HTMLInputElement).value)" />
              </Field>
              <VideoKeyField v-if="provider.id !== 'ollama'" :key="provider.id" :provider="provider.id" :label="t('Kunci API', 'API key')" :saved="status.keys.includes(provider.id)" @changed="refreshStatus" />
              <VideoPicker id="video-model" :key="provider.id + aiUrl" v-model="aiModel" label="Model" :load="loadModels" />
            </div>
            <Field v-if="!blank" class="gap-1.5" :data-disabled="writing">
              <FieldLabel for="video-script-note">{{ t("Komentar revisi (opsional)", "Revision notes (optional)") }}</FieldLabel>
              <Textarea id="video-script-note" :key="project.id" v-model="scriptNotes[project.id]" rows="3" maxlength="500" class="max-h-32" :disabled="writing" aria-describedby="video-script-note-help"
                :placeholder="t('Pertahankan pembuka dan sederhanakan narasi untuk anak SD.', 'Keep the opening and simplify the narration for young children.')"
                @keydown.ctrl.enter.prevent="write" @keydown.meta.enter.prevent="write" />
              <FieldDescription id="video-script-note-help" class="text-xs">{{ t("Kosongkan untuk membuat naskah baru dari topik.", "Leave blank to write a new script from the topic.") }}</FieldDescription>
            </Field>
            <div class="flex flex-wrap items-center gap-3">
              <Button type="button" :disabled="!canWrite" @click="write">
                <template v-if="writing && !rewriting"><LoaderCircle data-icon="inline-start" class="animate-spin" />{{ t("Sedang menulis", "Writing") }}</template>
                <template v-else-if="blank"><Sparkles data-icon="inline-start" />{{ t("Tulis naskah", "Write the script") }}</template>
                <template v-else><RefreshCw data-icon="inline-start" />{{ t("Tulis ulang naskah", "Rewrite the script") }}</template>
              </Button>
              <Button v-if="(busy && !rewriting && provider.id === 'agent') || drawing" type="button" variant="outline" @click="cancelWrite"><X />{{ t("Batalkan", "Cancel") }}</Button>
              <p v-if="writeError" role="alert" class="min-w-0 flex-1 text-sm text-destructive">{{ writeError }}</p>
            </div>
            <Field v-if="!blank && !writing" class="gap-1.5">
              <FieldTitle id="video-art">{{ t("Ilustrasi", "Illustrations") }}</FieldTitle>
              <div class="flex flex-wrap items-center gap-3" aria-labelledby="video-art">
                <Button type="button" variant="outline" size="sm" :disabled="busy || !aiReady" @click="missing ? draw() : redrawAll()">
                  <LoaderCircle v-if="drawing" data-icon="inline-start" class="animate-spin" /><ImagePlus v-else data-icon="inline-start" />
                  {{ drawing ? t("Sedang menggambar", "Drawing") : !missing ? t("Gambar ulang semua", "Redraw everything") : missing === project.script.adegan.length ? t("Gambar ilustrasi", "Draw illustrations") : t("Lengkapi ilustrasi", "Finish the illustrations") }}
                </Button>
                <span class="text-xs tabular-nums text-muted-foreground">{{ t(`${project.script.adegan.length - missing} dari ${project.script.adegan.length} adegan`, `${project.script.adegan.length - missing} of ${project.script.adegan.length} scenes`) }}</span>
              </div>
              <FieldDescription class="text-xs">{{ visual === "three" ? t("AI membuat model 3D untuk setiap adegan. Adegan yang belum dibuat memakai tempat bawaan dan emoji.", "The AI builds 3D models for each scene. Scenes not made yet use built-in places and emoji.") : t("AI menggambar kejadian di setiap adegan. Adegan yang belum digambar memakai emoji.", "The AI draws what happens in each scene. Scenes not drawn yet use emoji.") }}</FieldDescription>
            </Field>
            <div v-if="steps.length && !blank && !rewriting" ref="stepList" class="scroll-my-3"><VideoProgress :steps="steps" /></div>
            <p role="status" class="sr-only">{{ aiStep?.label }}</p>
            <Collapsible>
              <CollapsibleTrigger class="text-sm text-muted-foreground underline-offset-4 hover:underline">{{ t("Tanpa kunci API: pakai chat AI mana pun", "No API key: use any AI chat") }}</CollapsibleTrigger>
              <CollapsibleContent class="grid grid-cols-1 gap-3 pt-3">
                <p class="text-sm text-muted-foreground">{{ t("Salin perintah, kirim ke chat AI pilihan Anda, lalu tempel jawabannya di sini.", "Copy the prompt, send it to the AI chat you like, then paste the answer here.") }}</p>
                <Textarea v-model="pasted" class="max-h-48" rows="4" :aria-label="t('Jawaban AI', 'AI answer')" :placeholder="t('Tempel jawaban AI', 'Paste the AI answer')" />
                <div class="flex flex-wrap gap-2">
                  <Button type="button" variant="outline" :disabled="!topicReady" @click="copyPrompt"><ClipboardCopy />{{ t("Salin perintah", "Copy prompt") }}</Button>
                  <Button type="button" variant="outline" :disabled="!pasted.trim() || busy" @click="usePasted">{{ t("Pakai jawaban", "Use the answer") }}</Button>
                </div>
              </CollapsibleContent>
            </Collapsible>
          </TabsContent>
          <TabsContent value="voice" force-mount :class="page">
            <p v-if="sampleError" role="alert" class="text-sm break-words text-destructive">{{ sampleError }}</p>
            <ToggleGroup type="single" variant="outline" class="w-full" :model-value="settings.engine" :aria-label="t('Mesin suara', 'Voice engine')"
              @update:model-value="$event && (settings.engine = $event as Engine)">
              <ToggleGroupItem value="elevenlabs" class="flex-1 px-2">ElevenLabs</ToggleGroupItem>
              <ToggleGroupItem value="supertonic" class="flex-1 px-2">Supertonic</ToggleGroupItem>
              <ToggleGroupItem value="recording" class="flex-1 px-2">{{ t("Rekaman", "Recording") }}</ToggleGroupItem>
            </ToggleGroup>
            <VideoRecording v-if="settings.engine === 'recording'" :key="project.id" v-model="project.recording" :lines="narration" :says="project.says" :blank="blank" :busy="rendering || voicing || !status.ffmpeg"
              @ready="makeVoice" @play="pcm => { playing = false; playPcm(pcm, SR); }" @stop="stopAudio" />
            <div v-if="settings.engine === 'elevenlabs'" class="grid grid-cols-1 items-start gap-4">
              <VideoKeyField provider="elevenlabs" :label="t('Kunci API ElevenLabs', 'ElevenLabs API key')" :saved="status.keys.includes('elevenlabs')" @changed="refreshStatus" />
              <Field class="gap-1.5">
                <FieldLabel for="video-voice-model">{{ t("Model suara", "Voice model") }}</FieldLabel>
                <Select v-model="settings.voiceModel">
                  <SelectTrigger id="video-voice-model" class="w-full"><SelectValue /></SelectTrigger>
                  <SelectContent>
                    <SelectItem value="eleven_multilingual_v2">Multilingual v2</SelectItem>
                    <SelectItem value="eleven_v3">Eleven v3</SelectItem>
                    <SelectItem value="eleven_flash_v2_5">{{ t("Flash v2.5 (lebih hemat)", "Flash v2.5 (cheaper)") }}</SelectItem>
                  </SelectContent>
                </Select>
              </Field>
              <VideoPicker id="video-voice" v-model="settings.voice" :label="t('Suara', 'Voice')" :placeholder="t('ID suara, atau muat daftar', 'Voice ID, or load the list')" :load="loadVoices" />
              <Button type="button" variant="outline" class="self-end justify-self-start" :disabled="!!sampling || rendering || voicing || !settings.voice || !status.keys.includes('elevenlabs')" @click="sample('elevenlabs')">
                <LoaderCircle v-if="sampling === 'elevenlabs'" class="animate-spin" /><Volume2 v-else />{{ t("Dengar contoh", "Play a sample") }}
              </Button>
            </div>
            <div v-if="settings.engine !== 'recording'" class="grid grid-cols-1 items-start gap-4">
              <Field class="gap-1.5">
                <FieldLabel for="video-backup">{{ settings.engine === "elevenlabs" ? t("Suara cadangan (Supertonic)", "Backup voice (Supertonic)") : t("Suara Supertonic", "Supertonic voice") }}</FieldLabel>
                <Select v-model="settings.backup">
                  <SelectTrigger id="video-backup" class="w-full"><SelectValue /></SelectTrigger>
                  <SelectContent><SelectItem v-for="v in VOICES" :key="v.id" :value="v.id">{{ v.name }}</SelectItem></SelectContent>
                </Select>
                <FieldDescription class="text-xs">
                  {{ settings.engine === "elevenlabs" ? t("Dipakai otomatis saat kuota ElevenLabs habis.", "Used automatically when the ElevenLabs quota runs out.") : t("Berjalan di PC ini, tanpa kuota.", "Runs on this PC, with no quota.") }}
                  {{ status.supertonic ? "" : t("Diunduh sekali saat pertama dipakai (±160 MB).", "Downloaded once on first use (about 160 MB).") }}
                </FieldDescription>
              </Field>
              <Button type="button" variant="outline" class="justify-self-start" :disabled="!!sampling || rendering || voicing" @click="sample('supertonic')">
                <LoaderCircle v-if="sampling === 'supertonic'" class="animate-spin" /><Volume2 v-else />
                {{ sampling === "supertonic" && !status.supertonic && step ? step : t("Dengar contoh", "Play a sample") }}
              </Button>
            </div>
            <Field class="gap-1.5">
              <FieldLabel for="video-says">{{ t("Ejaan ucapan", "Pronunciation") }}</FieldLabel>
              <Textarea id="video-says" v-model="project.says" rows="2" placeholder="Rayleigh = Reili" spellcheck="false" />
              <FieldDescription class="text-xs">{{ t("Satu per baris. Hanya mengubah suara; teks layar dan subtitle tetap.", "One per line. Only changes the voice; on-screen text and subtitles stay the same.") }}</FieldDescription>
            </Field>
          </TabsContent>
          <TabsContent value="results" force-mount :class="page">
            <Button type="button" variant="outline" size="sm" class="justify-self-start" @click="openResult(null)"><FolderOpen />{{ t("Buka folder", "Open folder") }}</Button>
            <div v-if="results.length" class="grid min-w-0 grid-cols-1 gap-1">
              <Button v-for="name in results" :key="name" type="button" variant="ghost" size="sm" class="min-w-0 justify-start" @click="openResult(name)"><Play /><span class="truncate">{{ name }}</span></Button>
            </div>
            <p v-else class="text-sm text-muted-foreground">{{ t("Belum ada video. Klik Render video untuk membuatnya.", "No videos yet. Click Render video to make one.") }}</p>
          </TabsContent>
          </div>
        </Tabs>

      </template>

      <VideoStage :key="orientation" class="@max-2xl:h-[28rem]" :ratio="videoSize.width / videoSize.height" :wheel="width >= 672">
        <canvas v-show="!blank" ref="canvas" :width="videoSize.width" :height="videoSize.height" role="img" class="size-full" :aria-label="t('Pratinjau video', 'Video preview')" />
        <div v-if="blank" class="flex size-full flex-col items-center justify-center gap-2 overflow-hidden rounded-md border border-dashed p-3 text-center text-sm text-muted-foreground">
          <VideoProgress v-if="steps.length" :steps="steps" class="w-full border-0 p-0 text-left text-foreground" />
          <template v-else><Clapperboard class="size-5 shrink-0" aria-hidden="true" />{{ t("Belum ada naskah. Isi topik, lalu klik Tulis naskah.", "No script yet. Enter a topic, then click Write the script.") }}</template>
        </div>
        <template #controls>
          <div v-if="!blank" class="flex flex-wrap items-center justify-center gap-2">
            <Select v-model="project.script.gaya.tema">
              <SelectTrigger size="sm" class="bg-card" :aria-label="t('Warna video', 'Video colours')">
                <SelectValue><span class="text-muted-foreground">{{ t("Warna", "Colours") }}</span> {{ TEMA[project.script.gaya.tema].nama }}</SelectValue>
              </SelectTrigger>
              <SelectContent>
                <SelectItem v-for="(theme, id) in TEMA" :key="id" :value="id">
                  <span class="flex items-center gap-2"><span class="size-4 rounded-full border-4" :style="{ background: theme.aksen[0], borderColor: theme.latar[1] }" />{{ theme.nama }}</span>
                </SelectItem>
              </SelectContent>
            </Select>
            <!-- Adegan film punya tempatnya sendiri di panel Adegan. -->
            <Select v-if="!JENIS[project.script.adegan[0].jenis].film" v-model="project.script.gaya.latar">
              <SelectTrigger size="sm" class="bg-card" :aria-label="t('Latar video', 'Video backdrop')">
                <SelectValue><span class="text-muted-foreground">{{ t("Latar", "Backdrop") }}</span> {{ LATAR[project.script.gaya.latar as Latar].nama }}</SelectValue>
              </SelectTrigger>
              <SelectContent><SelectItem v-for="(scenery, id) in LATAR" :key="id" :value="id">{{ scenery.nama }}</SelectItem></SelectContent>
            </Select>
            <AppTooltip :text="t('Acak tata letak dan transisi; isi naskah tetap', 'Shuffle the layouts and transitions; the script stays the same')">
              <Button type="button" variant="outline" size="sm" @click="shuffle(project.script)"><Shuffle />{{ t("Acak", "Shuffle") }}</Button>
            </AppTooltip>
          </div>
        </template>
      </VideoStage>

      <template #right>
        <aside class="flex h-full min-w-0 flex-col bg-card">
          <h2 :class="heading" class="border-b px-3 py-3">{{ t("Adegan", "Scene") }} {{ selected + 1 }}: {{ JENIS[project.script.adegan[selected].jenis].nama }}</h2>
          <div class="relative min-h-0 flex-1 overflow-y-auto p-3">
            <VideoInspector :script="project.script" :selected="selected" :checked="checked" :blank="blank" @edit="showField" />
          </div>
          <VideoRewrite v-if="!blank" v-model="sceneNote" :scene="selected + 1" :steps="rewriting ? steps : []" :running="writing && rewriting" :disabled="busy || !aiReady" :can-cancel="provider.id === 'agent'" @rewrite="rewriteScene" @redraw="redrawScene" @cancel="cancelWrite" />
        </aside>
      </template>

      <template #bottom>
        <VideoTimeline v-model:music="settings.music" v-model:volume="musicVolume" :score="music" :composing="composing" :activity="blank ? '' : activity" :can-compose="aiReady && !writing && !drawing && topicReady" :loading="loading" :script="project.script" :time="time" :now="now" :selected="selected"
          :playing="playing" :disabled="rendering" :blank="blank" :voice="voice?.engine" :voicing="voicing" :can-voice="!rendering && !sampling" :thumbs="thumbs" :bad="bad" @seek="seek" @toggle="toggle" @voice="makeVoice" @compose="compose" />
      </template>
    </VideoPanels>
  </div>
</template>

<style>
@font-face { font-family: VideoSans600; src: url("@/assets/video/font-600.ttf"); }
@font-face { font-family: VideoSans800; src: url("@/assets/video/font-800.ttf"); }
</style>
