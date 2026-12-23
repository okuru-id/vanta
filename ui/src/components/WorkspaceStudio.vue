<script setup lang="ts">
import { type ShallowRef, computed, defineAsyncComponent, markRaw, toRaw, nextTick, onBeforeUnmount, onMounted, onDeactivated, ref, shallowReactive, shallowRef, watch } from "vue";
import { useEventListener } from "@vueuse/core";
import {
  Smile, ChevronDown, ChevronRight, ClipboardPaste, Component, Copy, Files, Frame, Hand, ImagePlus, Keyboard, Layers, Library, LoaderCircle, Maximize, Minus, MousePointer2,
  PenTool, Play, Plus, Redo2, ScanSearch, Pin, Fullscreen, SlidersHorizontal, Sparkles, Type, Undo2, Workflow,
} from "@lucide/vue";
import StudioDock, { type Side } from "./StudioDock.vue";
import StudioToolMenu from "./StudioToolMenu.vue";
import StudioShapeIcon from "./StudioShapeIcon.vue";
import StudioShapePicker from "./StudioShapePicker.vue";
import StudioShapes from "./StudioShapes.vue";
import { createDrawing, drawingLabels, framePresets, shapeKeys, shapeSize, type DrawingKind } from "@/lib/studioShapes";
import { layerActivity, type CursorActivity } from "@/lib/studioCursor";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { isMac } from "@/lib/os";
import { FONTS, font, fontLigatures, isDark } from "@/lib/theme";
import { createTextMeasurer, textRuns } from "@/lib/studioStyle";
import { provideStudioAssets } from "@/lib/studioAssets";
import { dataFile, decodeBase64, mediaContainer, placeImages, projectImages, readImage, replaceImage, type ImportedImage } from "@/lib/studioMedia";
import { invoke } from "@tauri-apps/api/core";
import { relativeLuminance } from "@/lib/themePalettes";
import { captureDesign } from "@/lib/studioScreenshot";
import { createStudioTools, type StudioAgentPresence, type StudioImageInput, type StudioRequest, type StudioTarget } from "@/lib/studioAgent";
import {
  arrange, bounds, center, cloneLayers, copyLayers, defaultLayout, groupLayers, hugsText, layer, layout, moveLayers, newProject,
  pasteLayers, patchLayer, pick, remapFlow, reorder, reuseItems, roots, subtree, ungroup,
  toLocal, type Box, type Axis, type CanvasOptions, type Interaction, type Layer, type Point, type PrototypeFlow, type StudioImage, type StudioProject, type SceneItem, type StudioStyle, type View,
} from "@/lib/studio";
import { cleanFlow, connect, prototypeGraph, setLink } from "@/lib/studioPrototype";
import {
  addVariant, canApplyStyle, canCreateComponent, canMoveMains, components, detachInstance, editStyle, insertInstance,
  localPatch, makeComponent, recordOverrides, refreshLibrary, restoreLayers, stylePatch, wouldRecurse, type MainComponent, type StyleEdit,
} from "@/lib/studioLibrary";
import StudioLoading from "./StudioLoading.vue";
import StudioCanvas from "./StudioCanvas.vue";
import StudioCodeDialog from "./StudioCodeDialog.vue";
import { fileName, type ImageFormat, type StudioFormat } from "@/lib/studioExport";
import StudioComponentControls from "./StudioComponentControls.vue";
import StudioDocuments from "./StudioDocuments.vue";
import StudioInspector from "./StudioInspector.vue";
import StudioImporter from "./StudioImporter.vue";
import StudioLayers from "./StudioLayers.vue";
import StudioLibrary from "./StudioLibrary.vue";
import StudioPlane from "./StudioPlane.vue";
import StudioPanels from "./StudioPanels.vue";
import StudioPresentation from "./StudioPresentation.vue";
import StudioPrototype from "./StudioPrototype.vue";
import StudioStyleDialog from "./StudioStyleDialog.vue";

const StudioIcons = defineAsyncComponent(() => import("./StudioIcons.vue"));
const props = defineProps<{ project: string; width: number; agents: StudioAgentPresence[] }>();
const emit = defineEmits<{ implement: [format: StudioFormat] }>();
const panel = defineModel<string>("panel", { required: true });
// Agent chat: a left panel on wide layouts, the "agent" tab when stacked.
const chat = defineModel<boolean>("chat", { required: true });
// Agent (280), canvas (320), sidebar (304) and two dividers.
const stacked = computed(() => props.width < 906);
const chatVisible = computed(() => !stacked.value || chat.value);
const tab = computed({
  get: () => stacked.value && chat.value ? "agent" : panel.value,
  set: (value: string) => {
    if (value === "agent") chat.value = true;
    else { panel.value = value; if (stacked.value) chat.value = false; }
  },
});
watch(panel, () => { if (stacked.value) chat.value = false; });
const saveError = () => toast.error(t("Gagal menyimpan desain", "Could not save design"));
// Keep the original per-project canvas intact. Once v2 exists, it takes precedence over v1.
const legacy = useDb<Layer[]>(`vanta-studio-v1:${props.project}`, []);
const projectKey = `vanta-studio-v2:${props.project}`;
const project = useDb<StudioProject>(projectKey,
  newProject(t("Desain 1", "Design 1"), t("Halaman 1", "Page 1"), legacy.value), saveError, document => {
    // Edits, library sync and undo always replace the whole layer snapshot.
    for (const file of document.files) {
      for (const page of file.pages) markRaw(toRaw(page).layers);
    }
  });
const assets = provideStudioAssets(project, projectKey);
const importer = ref<InstanceType<typeof StudioImporter>>();
const images = computed(() => [...projectImages(project.value.files).values()].filter(image => image.format !== "lucide"));
const shapesOpen = ref(false);
const shapeMenu = ref(false);
const focused = ref(false);
function toggleFocus() { focused.value = !focused.value; canvas.value?.focus(); }
const toolbarSide = useDb<Side>("vanta-studio-toolbar-side", "bottom");
const drawing = ref<DrawingKind>();
const icons = ref<"insert" | "replace">();
onDeactivated(() => { icons.value = undefined; drawing.value = undefined; });
const options = useDb<CanvasOptions>(`vanta-studio-options:${props.project}`, {
  showNames: false, rulers: true, grid: false, spacing: 8, snapGrid: false, snapObjects: true,
}, saveError);
const file = computed(() => project.value.files.find(f => f.id === project.value.fileId)!);
const page = computed(() => file.value.pages.find(p => p.id === file.value.pageId)!);
const layers = computed(() => page.value.layers);
const scene = computed<SceneItem[]>(previous => reuseItems(layout(layers.value), previous));
const canvas = ref<InstanceType<typeof StudioCanvas>>();
const chatHost = ref<HTMLElement>();
const tabs = computed(() => [
  ...stacked.value ? [{ value: "agent", label: "Agent", icon: Sparkles }] : [],
  { value: "layers", label: t("Layer", "Layers"), icon: Layers },
  { value: "library", label: t("Pustaka", "Library"), icon: Library },
  { value: "design", label: t("Desain", "Design"), icon: PenTool },
  { value: "prototype", label: t("Prototipe", "Prototype"), icon: Workflow },
]);
const prototyping = computed(() => tab.value === "prototype");
const graph = computed(() => prototypeGraph(scene.value, page.value.flow));
const presenting = shallowRef<{ graph: ReturnType<typeof prototypeGraph>; layers: Layer[]; start: string }>();
function present() {
  if (!graph.value.start || !canvas.value || canvas.value.isBusy()) return;
  presenting.value = { graph: graph.value, layers: layers.value, start: graph.value.start };
}
function exitPresentation() { presenting.value = undefined; }
watch(() => page.value.id, exitPresentation);
onDeactivated(exitPresentation);
const styleDialog = ref<InstanceType<typeof StudioStyleDialog>>();
const styles = computed(() => project.value.styles ?? []);
const mains = computed(() => components(project.value));
const hand = ref(false);
const clipboard = shallowRef<ReturnType<typeof copyLayers> & { flow?: PrototypeFlow }>();
const textMetrics = createTextMeasurer(item => item.fontFamily && FONTS[item.fontFamily]?.family);

// Mount the chat and splitter first. Measure saved text in bounded batches
// before fit so the initial viewport uses the final layer dimensions.
const panelReady = ref(false);
let panelFrame = 0;
onMounted(() => {
  panelFrame = requestAnimationFrame(() => { panelReady.value = true; });
});
onBeforeUnmount(() => cancelAnimationFrame(panelFrame));
const canvasReady = ref(false);
const fontRevision = ref(0);
useEventListener(document.fonts, "loadingdone", () => { fontRevision.value++; });
watch([() => page.value.id, font, fontLigatures, fontRevision, panelReady], ([id], previous, cleanup) => {
  if (!panelReady.value) return;
  if (id !== previous[0]) canvasReady.value = false;
  textMetrics.clear();
  const texts = layers.value.filter(hugsText);
  const batchSize = 192;
  let offset = 0;
  let frame = requestAnimationFrame(prepare);
  function prepare() {
    if (offset < texts.length) {
      textMetrics.prime(texts.slice(offset, offset + batchSize), texts.length);
      offset += batchSize;
      if (offset < texts.length) {
        frame = requestAnimationFrame(prepare);
        return;
      }
    }
    if (texts.length || layers.value.some(l => l.instance)) {
      refreshLibrary(project.value, page.value, textMetrics.measure);
    }
    canvasReady.value = true;
  }
  cleanup(() => cancelAnimationFrame(frame));
});

interface Snapshot { layers: Layer[]; selection: string[]; style?: StyleEdit; flow?: PrototypeFlow }
interface Session {
  view: ShallowRef<View | null>;
  selection: string[];
  past: Snapshot[];
  future: Snapshot[];
}
const sessions = new Map<string, Session>();
function sessionOf(id: string) {
  if (!sessions.has(id)) sessions.set(id, shallowReactive({ view: shallowRef<View | null>(null), selection: [], past: [], future: [] }));
  return sessions.get(id)!;
}
const session = computed(() => sessionOf(page.value.id));
const selection = computed(() => session.value.selection);
const selected = computed(() => scene.value.filter(l => selection.value.includes(l.id)));
const target = computed<StudioTarget>(() => ({
  project: props.project, fileId: file.value.id, pageId: page.value.id, file: file.value.name, page: page.value.name,
  selection: selected.value.map(({ id, name, kind, width, height, component }) => ({ id, name, kind, width, height, component })),
}));
const active = computed(() => selection.value.length === 1 ? layers.value.find(l => l.id === selection.value[0]) : undefined);
const codeOpen = ref(false);
watch(() => active.value?.id, () => { codeOpen.value = false; icons.value = undefined; });
watch(() => page.value.id, () => { icons.value = undefined; drawing.value = undefined; });
function exportFont(item: Layer) {
  const family = FONTS[item.fontFamily ?? (font.value as keyof typeof FONTS)]?.family.replace(/"/g, "'");
  return family && family !== "system-ui" ? `${family}, ${family.replace(" Variable", "")}, system-ui, sans-serif` : family;
}
const exportItems = computed(() => selected.value.filter(l => !l.concealed));
const exportArea = computed(() => exportItems.value.length ? bounds(exportItems.value) : undefined);
const exporting = ref(false);
async function exportImage(format: ImageFormat, scale = 1) {
  const surface = canvas.value, area = exportArea.value;
  if (!surface || !area || exporting.value) return;
  const ids = exportItems.value.map(l => l.id), source = layers.value;
  const filename = fileName(active.value?.name ?? page.value.name, format);
  exporting.value = true;
  try {
    surface.prepareForTool();
    await assets.ready();
    await nextTick();
    const data = format === "png" ? await surface.screenshot(area, { ids: subtree(source, ids), scale })
      : (await import("@/lib/studioSvg")).exportSvg(source, ids, area, {
        family: exportFont, source: assets.source, runs: item => textRuns(item, exportFont(item)),
      });
    if (await invoke<boolean>("save_studio_image", { filename, data })) toast.success(t("Gambar tersimpan", "Image saved"));
  } catch (error) {
    if (error === "already_exists") toast.error(t("File sudah ada. Pilih nama baru.", "File exists. Choose a new name."));
    else if (error === "invalid_name") toast.error(t(`Gunakan ekstensi .${format}`, `Use the .${format} extension`));
    else if (error === "too_large") toast.error(t("Gambar melebihi 50 MiB.", "Image exceeds 50 MiB."));
    else toast.error(t("Gagal mengekspor gambar", "Could not export image"));
  } finally { exporting.value = false; }
}
const transferring = ref(false);
let closed = false;
onBeforeUnmount(() => { closed = true; });
async function saveDocument() {
  if (transferring.value) return;
  const { id, name } = file.value;
  transferring.value = true;
  try {
    const { exportDocument } = await import("@/lib/studioDocument");
    const { data, count } = await exportDocument(project.value, id, async images => {
      images.forEach(assets.source);
      await assets.ready();
      return images.map(assets.source);
    });
    if (await invoke<boolean>("save_studio_document", { filename: fileName(name, "json"), data })) {
      toast.success(t("Dokumen tersimpan", "Document saved"), { description: count > 1
        ? t(`Termasuk ${count - 1} file lain yang memuat komponennya.`, `Includes ${count - 1} more file(s) that define its components.`) : undefined });
    }
  } catch (error) {
    if (error === "already_exists") toast.error(t("File sudah ada. Pilih nama baru.", "File exists. Choose a new name."));
    else if (error === "invalid_name") toast.error(t("Gunakan ekstensi .json", "Use the .json extension"));
    else if (error === "too_large") toast.error(t("Dokumen melebihi 100 MiB.", "Document exceeds 100 MiB."));
    else toast.error(t("Gagal mengekspor dokumen", "Could not export document"));
  } finally { transferring.value = false; }
}
async function openDocument(source: File) {
  if (transferring.value) return;
  transferring.value = true;
  try {
    const { documentLimit, linkAssets, parseDocument } = await import("@/lib/studioDocument");
    if (source.size > documentLimit) throw new Error("too_large");
    const { files, styles, assets: rows } = parseDocument(await source.text(), Object.keys(FONTS));
    const batch: ImportedImage[] = [];
    for (const row of rows) batch.push(await readImage(dataFile(row.source, "Image")));
    const images = await assets.store(batch, () => !closed);
    if (!images) return;
    linkAssets(files, new Map(rows.map((row, i) => [row.assetId, images[i]])));
    const names = new Set(project.value.files.map(f => f.name));
    for (const item of files) {
      const base = item.name;
      for (let index = 2; names.has(item.name); index++) item.name = `${base} ${index}`;
      names.add(item.name);
    }
    project.value.styles = [...project.value.styles ?? [], ...styles];
    project.value.files = [...project.value.files, ...files];
    // Leave the page alone when the user started a gesture or presentation meanwhile.
    if (canImport()) project.value.fileId = files[0].id;
    toast.success(t(`“${files[0].name}” diimpor`, `Imported “${files[0].name}”`));
  } catch (error) {
    const reason = error instanceof Error ? error.message : "";
    toast.error(t("Impor dibatalkan. Desain Anda tidak berubah.", "Import canceled. Your designs are unchanged."), { description:
      reason === "too_large" ? t("Dokumen atau gambarnya terlalu besar.", "The document or one of its images is too large.")
      : reason === "version" ? t("Dokumen dibuat oleh versi Vanta yang berbeda. Perbarui Vanta, lalu coba lagi.", "The document comes from a different Vanta version. Update Vanta and try again.")
      : t("Berkas bukan dokumen Vanta Studio yang utuh, atau asetnya gagal disimpan.", "The file is not a complete Vanta Studio document, or its assets could not be saved.") });
  } finally { transferring.value = false; }
}
const canCreate = computed(() => canCreateComponent(layers.value, selection.value));
const instanceTexts = computed(() => active.value?.instance
  ? scene.value.filter(l => l.instanceRoot === active.value?.id && l.kind === "text") : []);
const canGroup = computed(() => selected.value.length > 1 && selected.value.every(l => l.parent === selected.value[0].parent));
const parentLayer = computed(() => layers.value.find(l => l.id === active.value?.parent));
function findContainer(sources: string[] = [], item = active.value, all = layers.value) {
  let target: Layer | undefined;
  while (item) {
    if (item.instance || item.component && sources.length && wouldRecurse(mains.value, item.id, sources)) target = undefined;
    else if (!target && (item.kind === "frame" || item.autoLayout)) target = item;
    const parent = item.parent;
    item = all.find(l => l.id === parent);
  }
  return target;
}
watch(() => page.value.id, () => { hand.value = false; }, { flush: "post" });

function snapshot(style?: StyleEdit, doc = page.value): Snapshot {
  return { layers: doc.layers, selection: sessionOf(doc.id).selection, style, flow: doc.flow };
}
function select(ids: string[]) {
  session.value.selection = ids;
  canvas.value?.focus();
}
function commit(next: Layer[], ids = selection.value, merge = false, style?: StyleEdit, flow = page.value.flow, doc = page.value) {
  if (next === doc.layers && !style && flow === doc.flow) return;
  const state = sessionOf(doc.id);
  const inverse = style && editStyle(project.value, style);
  if (style && !inverse) return;
  if (!merge) state.past = [...state.past.slice(-79), snapshot(inverse, doc)];
  state.future = [];
  if (next !== doc.layers || style) {
    doc.layers = recordOverrides(doc.layers, next);
    refreshLibrary(project.value, doc, textMetrics.measure, !!style);
  }
  const items = doc === page.value ? scene.value : layout(doc.layers);
  doc.flow = cleanFlow(items, flow);
  state.selection = roots(items, ids);
}
function changeFlow(flow: PrototypeFlow) {
  commit(layers.value, selection.value, false, undefined, flow);
}
function editLink(id: string, link?: Interaction) {
  const item = graph.value.sources.get(id);
  if (!item || item.blocked) return;
  changeFlow(setLink(page.value.flow, id, link));
}
function linkFrames(id: string, target: string) {
  const old = page.value.flow?.links[id];
  if (old && "target" in old && old.target === target) return;
  editLink(id, connect(old?.action === "overlay" ? "overlay" : "navigate", target, old));
}
function commitCopies(result: { layers: Layer[]; ids: string[]; remap: Map<string, string> }, source?: PrototypeFlow) {
  const copied = remapFlow(source, result.remap, true);
  const flow = page.value.flow;
  commit(result.layers, result.ids, false, undefined, copied
    ? { start: flow?.start, links: { ...flow?.links, ...copied.links } } : flow);
}
const visibleAgents = computed(() => props.agents.filter(({ request }) => request.pageId === page.value.id));
const busyDocuments = computed(() => new Set(props.agents.flatMap(({ request }) => [request.fileId, request.pageId])));
// Renders a page that is not open, mounted only while it is captured.
const offscreen = shallowRef<SceneItem[]>();
const offscreenPlane = ref<HTMLElement>();
let captures: Promise<unknown> = Promise.resolve();
function capturePage(items: SceneItem[], area: Box) {
  const job = captures.then(async () => {
    offscreen.value = items.filter(item => !item.concealed);
    try {
      await nextTick();
      await assets.ready();
      await nextTick();
      if (!offscreenPlane.value) throw new Error("Studio closed during capture.");
      return await captureDesign(offscreenPlane.value, area);
    } finally { offscreen.value = undefined; }
  });
  captures = job.catch(() => {});
  return job;
}
// Editing a file replaces its object, so look the page up again after every await.
function requestPage({ fileId, pageId }: StudioRequest) {
  const owner = project.value.files.find(f => f.id === fileId);
  const doc = owner?.pages.find(p => p.id === pageId);
  if (!owner || !doc) throw new Error("The Studio page was deleted. Tell the user to open another page and send a new request.");
  return { owner, doc };
}
const studioTools = createStudioTools();
async function runStudioTool(request: StudioRequest, name: string, args: unknown) {
  const { owner, doc } = requestPage(request);
  const source = doc.layers;
  const surface = doc === page.value ? canvas.value : undefined;
  if (doc === page.value) {
    surface?.prepareForTool();
    if (!surface || surface.isBusy()) throw new Error("Canvas is busy. Retry after loading or the current gesture.");
  }
  const { requestId } = request;
  const result = await studioTools({
    target: { ...request, file: owner.name, page: doc.name }, layers: source, fontFamily: exportFont,
    importImages: input => importImages(input, request),
    async screenshot(area) {
      if (!surface) return capturePage(layout(source), area);
      await nextTick();
      await assets.ready();
      await nextTick();
      return surface.screenshot(area);
    },
    mains: mains.value, styles: styles.value, fonts: Object.keys(FONTS),
  }, request, name, args, (next, ids) => {
    const { doc } = requestPage(request);
    const previous = new Map(doc.layers.map(item => [item.id, item]));
    const added = next.filter(item => !previous.has(item.id)).map(item => item.id);
    const opened = doc === page.value;
    const before = new Map(opened ? scene.value.map(item => [item.id, item]) : []);
    // Several agents would fight over the selection and camera. Leave both to the user.
    const alone = visibleAgents.value.length < 2;
    commit(next, opened && !alone ? selection.value : ids, false, undefined, doc.flow, doc);
    if (opened) {
      const actions = new Map<string, CursorActivity>();
      const touched = new Set(ids);
      for (const item of next) {
        if (touched.has(item.id)) actions.set(item.id, layerActivity(previous.get(item.id), item));
      }
      canvas.value?.showAgentEdit(requestId, { ids, added, actions, before });
      if (alone) {
        // Show new artboards whole, then keep the camera still while their sections are built.
        const artboards = selected.value.filter(item => !item.depth && added.includes(item.id));
        if (artboards.length) canvas.value?.fit(artboards);
        else canvas.value?.reveal(selected.value);
      }
    }
    return { layers: doc.layers, mains: mains.value, styles: styles.value };
  });
  if (name === "studio_read") surface?.showAgentTool(requestId, "read");
  if (name === "studio_screenshot") surface?.showAgentTool(requestId, "capture");
  if (name === "studio_export") surface?.showAgentTool(requestId, "code");
  return result;
}
defineExpose({ target, chatHost, chatVisible, runStudioTool, insertImage, showCode: () => { codeOpen.value = !!active.value; } });
function history(redo = false) {
  const state = session.value;
  const from = redo ? "future" : "past", to = redo ? "past" : "future";
  const previous = state[from].at(-1);
  if (!previous) return;
  const inverse = previous.style && editStyle(project.value, previous.style);
  state[to] = [...state[to], snapshot(inverse)];
  state[from] = state[from].slice(0, -1);
  const restored = restoreLayers(project.value, page.value.id, previous.layers, previous.selection, previous.flow);
  page.value.layers = restored.layers;
  refreshLibrary(project.value, page.value, textMetrics.measure, !!inverse);
  page.value.flow = cleanFlow(scene.value, restored.flow);
  state.selection = roots(scene.value, restored.selection);
}
function patch(change: Partial<Layer>, merge = false) {
  const item = active.value;
  if (!item) return;
  if (change.instance && change.instance.mainId !== item.instance?.mainId &&
      wouldRecurse(mains.value, item.id, [change.instance.mainId])) {
    toast.error(t("Varian ini akan membuat referensi melingkar.", "This variant would create a circular reference."));
    return;
  }
  let next = patchLayer(layers.value, scene.value, item, localPatch(item, change));
  if (item.component && change.name) {
    const family = item.component.family;
    next = next.map(l => l.component?.family === family ? { ...l, name: change.name! } : l);
  }
  commit(next, selection.value, merge);
}
async function editText(id: string) {
  focused.value = false;
  panel.value = "design";
  const root = scene.value.find(l => l.id === id)?.instanceRoot;
  select([root ?? id]);
  // The tab mounts its inspector after Vue has applied the selection.
  await new Promise(requestAnimationFrame);
  if (panel.value !== "design" || active.value?.id !== (root ?? id)) return;
  const field = document.getElementById(root ? "studio-override-" + id : "studio-text");
  if (field instanceof HTMLTextAreaElement) { field.focus(); field.select(); }
}
function remove() {
  if (!selection.value.length) return;
  const ids = subtree(layers.value, selection.value);
  commit(layers.value.filter(l => !ids.has(l.id)), []);
}
function copy() {
  if (selection.value.length) clipboard.value = { ...copyLayers(layers.value, selection.value), flow: page.value.flow };
}
function editing(event: Event) {
  return event.target instanceof Element && (chatHost.value?.contains(event.target) || !!event.target.closest("input,textarea,[contenteditable=true]"));
}
function copyEvent(event: ClipboardEvent) {
  if (presenting.value || event.defaultPrevented || editing(event) || !selection.value.length) return;
  copy();
  event.preventDefault();
  event.clipboardData?.setData("text/plain", selected.value.map(item => item.name).join("\n"));
  if (event.type === "cut") remove();
}
function pasteEvent(event: ClipboardEvent) {
  if (!presenting.value && !event.defaultPrevented && !editing(event)) void importer.value?.paste(event);
}
function paste() {
  if (!clipboard.value) return;
  const sources = clipboard.value.copies.flatMap(l => l.component ? [l.id] : l.instance ? [l.instance.mainId] : []);
  const move = canMoveMains(project.value, clipboard.value.copies);
  const target = findContainer(sources);
  const insideMain = move && target && mains.value.some(main => main.layers.some(l => l.id === target.id));
  const result = pasteLayers(layers.value, clipboard.value, insideMain ? undefined : target, move);
  commitCopies(result, clipboard.value.flow);
  canvas.value?.reveal(selected.value);
  canvas.value?.focus();
}
function duplicate() {
  if (!selection.value.length) return;
  const result = cloneLayers(layers.value, selection.value, 20);
  commitCopies({ ...result, layers: [...layers.value, ...result.copies] }, page.value.flow);
  canvas.value?.focus();
}
function group(auto = false) {
  const result = groupLayers(layers.value, selection.value, auto ? "Auto Layout" : t("Grup", "Group"), auto);
  if (result) commit(result.layers, [result.id]);
}
function toggleLayout() {
  const item = active.value;
  if (item?.autoLayout) patch({ autoLayout: undefined });
  else if (item?.kind === "frame") patch({ autoLayout: defaultLayout() });
  else if (item?.kind === "group") patch({
    autoLayout: defaultLayout(item.width > item.height ? "x" : "y"), widthMode: "hug", heightMode: "hug",
  });
  else group(true);
}
function split() {
  if (active.value?.kind !== "group" || active.value.instance || active.value.component) return;
  const result = ungroup(layers.value, active.value);
  commit(result.layers, result.ids);
}
function align(axis: Axis, mode: 0 | .5 | 1 | "space") {
  commit(arrange(layers.value, scene.value, selected.value, axis, mode));
}
function stack(step: 1 | -1) {
  if (active.value) commit(reorder(layers.value, active.value, step));
}

function chooseShape(kind: DrawingKind) {
  setHand(false);
  shapeMenu.value = false;
  if (kind !== "frame" && kind !== "text") lastShape.value = kind;
  drawing.value = kind;
}
// Readable text or icon color on the container, or on the canvas itself.
function inkOn(parent?: Layer) {
  const dark = parent?.fill.startsWith("#") && parent.fillOpacity !== 0 ? relativeLuminance(parent.fill) < .22 : isDark.value;
  return dark ? "#f1f5f9" : "#1e293b";
}
function drawShape(drawn: Box | undefined, start: Point) {
  const kind = drawing.value;
  if (!kind) return;
  const { parent } = mediaContainer(scene.value, start);
  const size = shapeSize(kind);
  const box = toLocal(drawn ?? { x: start.x - size.width / 2, y: start.y - size.height / 2, ...size }, parent);
  // Whole pixels keep edges sharp. Lines keep their exact end points.
  if (!box.rotation && !["line", "arrow", "doubleArrow"].includes(kind)) {
    const right = Math.round(box.x + box.width), bottom = Math.round(box.y + box.height);
    box.x = Math.round(box.x);
    box.y = Math.round(box.y);
    box.width = Math.max(1, right - box.x);
    box.height = Math.max(1, bottom - box.y);
  }
  const [item, ...children] = createDrawing(kind, box, parent?.id);
  if (kind === "text") Object.assign(item, { fill: inkOn(parent), heightMode: "hug", widthMode: drawn ? "fixed" : "hug" });
  insert(item, children);
  if (kind === "text") void editText(item.id);
  else if (!prototyping.value && !(stacked.value && chat.value)) panel.value = "design";
}
function insert(item: Layer, children: Layer[] = []) {
  hand.value = false;
  drawing.value = undefined;
  commit([...layers.value, item, ...children], [item.id]);
  canvas.value?.focus();
}
function canImport() { return !!canvas.value && !canvas.value.isBusy() && !presenting.value; }
// Agent studio_image: read a local file or base64 payload, store the asset and
// place the layer. Appends to the layers present after the awaits, so edits made
// by the user or another agent in the meantime are kept.
async function importImages(input: StudioImageInput, request: StudioRequest) {
  const editable = () => requestPage(request).doc !== page.value || canImport();
  const file = input.path
    ? new File([await invoke<ArrayBuffer>("agent_read_file", { path: input.path })], input.name || input.path.split(/[\\\\/]/).pop() || "Image")
    : new File([decodeBase64(input.data!)], input.name || "Image", { type: input.mimeType });
  const batch = [await readImage(file)];
  const images = editable() ? await assets.store(batch, editable) : undefined;
  if (!images || !editable()) throw new Error("Canvas is busy. Retry after the current gesture.");
  const { doc } = requestPage(request);
  const ids = sessionOf(doc.id).selection;
  const container = findContainer([], ids.length === 1 ? doc.layers.find(l => l.id === ids[0]) : undefined, doc.layers);
  const middle = container ? { x: container.width / 2, y: container.height / 2 } : doc === page.value ? canvas.value!.midpoint()
    : doc.layers.length ? center(bounds(layout(doc.layers))) : { x: 0, y: 0 };
  const items = placeImages(images, middle, container);
  return { layers: [...doc.layers, ...items], selected: items.map(item => item.id) };
}
// Data URL from a browser screenshot or chat image, inserted through the normal importer.
async function insertImage(url: string, name: string) {
  const file = dataFile(url, name || "Screenshot.png");
  for (let attempt = 0; attempt < 100 && !canImport(); attempt++) {
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  if (!canImport()) {
    toast.error(t("Kanvas Studio belum siap. Coba lagi.", "The Studio canvas is not ready. Try again."));
    return;
  }
  await importer.value?.add([file]);
}
function chooseIcon(file: File) {
  void importer.value?.add([file], undefined, icons.value === "replace", true);
  icons.value = undefined;
}
function insertImages(images: StudioImage[], point?: Point) {
  const container = findContainer();
  const { parent, center } = point ? mediaContainer(scene.value, point) :
    { parent: container, center: container ? { x: container.width / 2, y: container.height / 2 } : canvas.value!.midpoint() };
  const items = placeImages(images, center, parent, inkOn(parent));
  hand.value = false;
  drawing.value = undefined;
  commit([...layers.value, ...items], items.map(item => item.id));
  if (!point && !parent) canvas.value?.fit(selected.value);
  else canvas.value?.reveal(selected.value);
  canvas.value?.focus();
}
function addFrame(name = "Mobile", width = 390, height = 844) {
  const box = scene.value.length ? bounds(scene.value) : null;
  const item = { ...layer("frame", name, box ? Math.ceil(box.x + box.width) + 64 : 0, 0), width, height };
  insert(item);
  canvas.value?.fit([item]);
}
function createComponent() {
  if (!canCreate.value) return;
  const base = active.value?.name ?? t("Komponen", "Component");
  let name = base, index = 2;
  while (mains.value.some(m => m.root.name === name)) name = base + " " + index++;
  const result = makeComponent(layers.value, selection.value, name, t("Standar", "Default"));
  if (result) commit(result.layers, [result.id]);
}
async function newVariant() {
  const item = active.value;
  if (!item?.component) return;
  const names = new Set(mains.value.filter(m => m.root.component.family === item.component!.family)
    .map(m => m.root.component.variant.toLowerCase()));
  const prefix = t("Varian ", "Variant ");
  let index = names.size + 1;
  while (names.has(prefix.toLowerCase() + index)) index++;
  const result = addVariant(layers.value, item, prefix + index);
  if (!result) return;
  commit(result.layers, [result.id]);
  canvas.value?.fit(scene.value.filter(l => l.id === item.id || l.id === result.id));
  await nextTick();
  document.querySelector<HTMLInputElement>("#studio-variant-name")?.select();
}
function placeInstance(main: MainComponent) {
  const parent = findContainer([main.root.id]);
  const current = active.value;
  const center = parent ? { x: parent.width / 2, y: parent.height / 2 } : canvas.value!.midpoint();
  if (current && !parent?.autoLayout && current.parent === parent?.id) {
    center.x = current.x + current.width + 32 + main.root.width / 2;
    center.y = current.y + main.root.height / 2;
  }
  insert(insertInstance(main, center, parent?.id));
  canvas.value?.reveal(selected.value);
}
async function locateMain(main: MainComponent) {
  project.value.fileId = main.fileId;
  file.value.pageId = main.pageId;
  panel.value = "layers";
  await nextTick();
  const item = scene.value.find(l => l.id === main.root.id);
  if (!item) return;
  select(roots(scene.value, [item.id]));
  canvas.value?.fit([item], true);
  if (item.blocked || item.concealed) toast.info(t("Komponen terkunci atau tersembunyi.", "The component is locked or hidden."));
}
function applyStyle(style: StudioStyle, edit?: StyleEdit) {
  const next = layers.value.map(item => selection.value.includes(item.id) && canApplyStyle(item, style.kind)
    ? { ...item, ...stylePatch(style) } : item);
  commit(next, selection.value, false, edit);
}
function saveStyle(edit: StyleEdit, apply: boolean) {
  if (apply && edit.value) applyStyle(edit.value, edit);
  else commit(layers.value, selection.value, false, edit);
  panel.value = "library";
}
function markSelection(key: "locked" | "hidden") {
  if (selection.value.length) commit(layers.value.map(l => selection.value.includes(l.id) ? { ...l, [key]: true } : l));
}
const scale = computed(() => session.value.view.value?.scale ?? 1);
function resetZoom() { canvas.value?.zoom(1 / scale.value); }
function setHand(value: boolean) { drawing.value = undefined; hand.value = value; canvas.value?.focus(); }
function setSpacing(event: Event) {
  const field = event.target as HTMLInputElement;
  if (Number.isFinite(field.valueAsNumber)) options.value.spacing = Math.max(1, Math.min(256, Math.round(field.valueAsNumber)));
  field.value = String(options.value.spacing);
}
const settings = computed(() => ({
  showNames: t("Nama frame dan komponen", "Frame and component names"),
  rulers: t("Penggaris", "Rulers"), grid: t("Tampilkan grid", "Show grid"),
  snapGrid: t("Rapatkan ke grid", "Snap to grid"), snapObjects: t("Panduan otomatis", "Smart guides"),
}));
const modifier = isMac ? "⌘" : "Ctrl";
const menuSide = computed(() => ({ bottom: "top", top: "bottom", left: "right", right: "left" } as const)[toolbarSide.value]);
const pointerTools = computed(() => [
  { label: t("Pilih", "Select"), icon: MousePointer2, shortcut: "V", checked: !hand.value && !drawing.value, run: () => setHand(false) },
  { label: t("Geser", "Pan"), icon: Hand, shortcut: "H", checked: hand.value, run: () => setHand(true) },
  { label: t("Salin", "Copy"), icon: Copy, shortcut: modifier + "+C", divider: true, disabled: !selection.value.length, run: copy },
  { label: t("Tempel", "Paste"), icon: ClipboardPaste, shortcut: modifier + "+V", disabled: !clipboard.value, run: paste },
]);
const frameTools = framePresets.map(([name, w, h, icon]) => ({
  label: name, icon, shortcut: w + " × " + h, run: () => addFrame(name, w, h),
}));
const lastShape = ref<DrawingKind>("rectangle");
const shapeArmed = computed(() => !!drawing.value && drawing.value !== "frame" && drawing.value !== "text");
const shapeTitle = computed(() => drawingLabels()[lastShape.value] + (shapeKeys[lastShape.value] ? ` (${shapeKeys[lastShape.value]})` : ""));
const assetTools = computed(() => [
  { label: t("Ikon Lucide", "Lucide icons"), icon: Smile, shortcut: "I", disabled: importer.value?.busy, run: () => { icons.value = "insert"; } },
  { label: t("Impor gambar", "Import images"), icon: ImagePlus, shortcut: "Shift+I", disabled: importer.value?.busy, run: () => importer.value?.browse() },
  { label: t("Buat komponen", "Create component"), icon: Component, shortcut: modifier + "+Alt+K", disabled: !canCreate.value, run: createComponent },
]);
const shortcuts = computed(() => [
  ["Shift + Enter", t("Mulai presentasi", "Present prototype")],
  ["I / Shift + I", t("Ikon Lucide / Impor gambar", "Lucide icons / Import images")],
  ["Shift + drag", t("Kunci proporsi atau sudut 45°", "Constrain proportions or snap to 45°")],
  ["L / Shift + L", t("Garis / Panah", "Line / Arrow")],
  ["V / H", t("Pilih / Geser", "Select / Pan")], ["F R O T", t("Frame, kotak, elips, teks", "Frame, rectangle, ellipse, text")],
  [t("Seret / klik", "Drag / click"), t("Gambar bebas / ukuran bawaan", "Draw freely / default size")],
  ["Enter", t("Taruh alat aktif di tengah", "Place active tool in the center")],
  [modifier + " + \\", t("Fokus kanvas", "Focus canvas")],
  ["Shift + 1 / 2", t("Semua / pilihan", "Fit all / selection")], ["Shift + R / G", t("Penggaris / Grid", "Rulers / Grid")],
  ["Space", t("Geser kanvas", "Pan canvas")],
  ["Shift + ↔", t("Geser 10 piksel", "Nudge 10 pixels")],
  ["Shift + A", "Auto Layout"],
  [modifier + " + Alt + K", t("Buat komponen", "Create component")],
  ["Alt", t("Abaikan snap saat menyeret", "Bypass snapping while dragging")],
  [modifier + " + A", t("Pilih semua", "Select all")], [modifier + " + C / V", t("Salin / Tempel", "Copy / Paste")],
  [modifier + " + D", t("Duplikat", "Duplicate")], [modifier + " + G", t("Kelompokkan", "Group")],
  [modifier + " + Shift + G", t("Pisahkan grup", "Ungroup")], ["[ / ]", t("Mundurkan / Majukan", "Send backward / Bring forward")],
  [modifier + " + Shift + L / H", t("Kunci / Sembunyikan", "Lock / Hide")],
  [modifier + " + Z", "Undo"], [modifier + " + Shift + Z", "Redo"],
]);
function keydown(e: KeyboardEvent) {
  if (!canvasReady.value || presenting.value || e.defaultPrevented || e.isComposing || editing(e)) return;
  const key = e.key.toLowerCase(), mod = e.ctrlKey || e.metaKey;
  if (mod && key === "z") history(e.shiftKey);
  else if (mod && key === "y") history(true);
  else if (mod && key === "d") duplicate();
  else if (mod && e.altKey && (key === "k" || e.code === "KeyK")) createComponent();
  else if (mod && ["c", "x", "v"].includes(key)) { e.stopPropagation(); return; }
  else if (mod && key === "a") select(roots(scene.value, layers.value.map(l => l.id)));
  else if (mod && key === "g") e.shiftKey ? split() : group();
  else if (mod && e.shiftKey && key === "l") markSelection("locked");
  else if (mod && e.shiftKey && key === "h") markSelection("hidden");
  else if (mod && key === "0") resetZoom();
  else if (mod && !e.shiftKey && !e.altKey && e.code === "Backslash") toggleFocus();
  else if (mod || e.altKey) return;
  else if (e.shiftKey && key === "enter") present();
  else if (key === "enter" && drawing.value && e.target instanceof Element && e.target.classList.contains("canvas")) drawShape(undefined, canvas.value!.midpoint());
  else if (e.shiftKey && e.code === "Digit1") canvas.value?.fit();
  else if (e.shiftKey && e.code === "Digit2") canvas.value?.fitSelection();
  else if (e.shiftKey && key === "a" && !e.repeat) toggleLayout();
  else if (e.shiftKey && key === "r") options.value.rulers = !options.value.rulers;
  else if (e.shiftKey && key === "g") options.value.grid = !options.value.grid;
  else if (key === "i" && !e.repeat) {
    if (e.shiftKey) importer.value?.browse();
    else icons.value = "insert";
  }
  else if (key === "v" || key === "h") setHand(key === "h");
  else if (!e.repeat && (key === "r" || key === "o")) chooseShape(key === "r" ? "rectangle" : "ellipse");
  else if (!e.repeat && key === "l") chooseShape(e.shiftKey ? "arrow" : "line");
  else if (!e.repeat && key === "f") chooseShape("frame");
  else if (!e.repeat && key === "t") chooseShape("text");
  else if (key === "escape") {
    if (!drawing.value && !shapesOpen.value) select([]);
    shapesOpen.value = false;
    setHand(false);
  }
  else if (key === "delete" || key === "backspace") {
    if (!prototyping.value) remove();
    else if (active.value && page.value.flow?.links[active.value.id]) editLink(active.value.id);
  }
  else if (key === "[" || key === "]") stack(key === "[" ? -1 : 1);
  else if (selection.value.length && key.startsWith("arrow") && !(e.target instanceof HTMLElement && e.target.closest("[data-slot=toggle-group],[role=combobox],[role=tab]"))) {
    if (parentLayer.value?.autoLayout) {
      stack(key === "arrowleft" || key === "arrowup" ? -1 : 1);
    } else {
      const step = e.shiftKey ? 10 : 1;
      commit(moveLayers(layers.value, scene.value, selected.value, {
        x: key === "arrowleft" ? -step : key === "arrowright" ? step : 0,
        y: key === "arrowup" ? -step : key === "arrowdown" ? step : 0,
      }));
    }
  } else return;
  e.preventDefault();
  e.stopPropagation();
}
</script>

<template>
  <section class="studio flex min-h-0 min-w-0 flex-1 flex-col border-t" @keydown="keydown" @copy="copyEvent" @cut="copyEvent" @paste="pasteEvent">
    <StudioImporter ref="importer" :key="page.id" :selection="selection" :store="assets.store" :can-edit="canImport"
      @insert="insertImages" @fill="active && patch(replaceImage(active, $event))" @paste="paste" />
    <StudioPanels :width="width" :stacked="stacked" :focused="focused">
      <template #chat>
        <div ref="chatHost" role="region" aria-label="Agent" class="flex min-h-0 flex-1 flex-col" />
      </template>
      <div v-if="!canvasReady" class="relative flex-1"><StudioLoading /></div>
      <StudioCanvas v-else :toolbar-side="toolbarSide" :key="page.id" ref="canvas" :agents="visibleAgents" class="flex-1" :viewport="session.view" v-model:selection="session.selection"
        :layers="layers" :saved="scene" :measure="textMetrics.measure" :options="options" :hand="hand" :drawing="drawing" @draw="drawShape" @commit="commit" @edit-text="editText"
        :prototype="prototyping ? graph : undefined" @connect="linkFrames" @drop-images="(files, point) => importer?.add(files, point)">
        <StudioShapes v-if="shapesOpen" :active="drawing" @choose="chooseShape" @close="shapesOpen = false; canvas?.focus()" />
        <template #toolbar>
          <div role="group" :aria-label="t('Alat desain', 'Design tools')"
            :data-side="toolbarSide"
            class="studio-tools pointer-events-auto flex max-h-full max-w-full items-center gap-0.5 rounded-xl border bg-popover p-1.5 text-popover-foreground shadow-lg">
            <div class="flex min-w-0 max-w-full items-center gap-0.5">
              <StudioDock v-model="toolbarSide" grip />
              <StudioToolMenu :side="menuSide" :label="t('Alat navigasi', 'Navigation tools')" :items="pointerTools" @close-auto-focus.prevent="canvas?.focus()">
                <Button size="icon-sm" :variant="drawing ? 'ghost' : 'default'" :title="hand ? t('Geser', 'Pan') + ' (H)' : t('Pilih', 'Select') + ' (V)'" @click="setHand(hand)">
                  <Hand v-if="hand" /><MousePointer2 v-else />
                </Button>
              </StudioToolMenu>
              <StudioToolMenu :side="menuSide" :label="t('Ukuran frame', 'Frame sizes')" :items="frameTools">
                <Button size="icon-sm" :variant="drawing === 'frame' ? 'default' : 'ghost'" :aria-pressed="drawing === 'frame'" title="Frame (F)" aria-label="Frame" aria-keyshortcuts="F" @click="chooseShape('frame')"><Frame /></Button>
              </StudioToolMenu>
              <div class="flex shrink-0 items-center">
                <Button size="icon-sm" :variant="shapeArmed ? 'default' : 'ghost'" :title="shapeTitle" :aria-label="shapeTitle" :aria-pressed="shapeArmed" @click="chooseShape(lastShape)">
                  <StudioShapeIcon :kind="lastShape" />
                </Button>
                <Popover v-model:open="shapeMenu">
                  <PopoverTrigger as-child>
                    <Button variant="ghost" size="icon-xs" class="h-8 w-4 data-[state=open]:bg-accent" :title="t('Bentuk', 'Shapes')" :aria-label="t('Bentuk', 'Shapes')"><ChevronDown /></Button>
                  </PopoverTrigger>
                  <PopoverContent :side="menuSide" align="start" :side-offset="12" :collision-padding="8"
                    class="max-h-(--reka-popover-content-available-height) w-auto overflow-y-auto rounded-xl p-3" @close-auto-focus.prevent="canvas?.focus()">
                    <StudioShapePicker :active="shapeArmed ? drawing : undefined" class="w-44" @choose="chooseShape" />
                    <Separator class="my-2" />
                    <Button variant="ghost" size="sm" class="w-full justify-start text-xs" @click="shapeMenu = false; shapesOpen = !shapesOpen">
                      <Pin data-icon="inline-start" />{{ shapesOpen ? t("Lepas dari kanvas", "Unpin from canvas") : t("Sematkan di kanvas", "Pin to canvas") }}
                    </Button>
                  </PopoverContent>
                </Popover>
              </div>
              <Button size="icon-sm" :variant="drawing === 'text' ? 'default' : 'ghost'" :aria-pressed="drawing === 'text'" :title="t('Teks', 'Text') + ' (T)'" aria-keyshortcuts="T" @click="chooseShape('text')"><Type /></Button>
              <StudioToolMenu :side="menuSide" :label="t('Aset', 'Assets')" :items="assetTools">
                <Button size="icon-sm" variant="ghost" :disabled="importer?.busy" :title="t('Ikon Lucide', 'Lucide icons') + ' (I)'" @click="icons = 'insert'">
                  <LoaderCircle v-if="importer?.busy" class="animate-spin" /><Smile v-else />
                </Button>
              </StudioToolMenu>
              <Popover>
                <PopoverTrigger as-child>
                  <Button variant="ghost" size="icon-sm" :title="t('Pintasan', 'Shortcuts')" :aria-label="t('Pintasan', 'Shortcuts')"><Keyboard /></Button>
                </PopoverTrigger>
                <PopoverContent :side="menuSide" :side-offset="12" :collision-padding="8"
                  class="max-h-(--reka-popover-content-available-height) w-84 overflow-y-auto text-xs">
                  <h3 class="mb-3 font-semibold">{{ t("Pintasan", "Shortcuts") }}</h3>
                  <div v-for="[key, action] in shortcuts" :key="key" class="flex justify-between gap-2 py-1">
                    <span>{{ action }}</span><kbd class="text-muted-foreground">{{ key }}</kbd>
                  </div>
                </PopoverContent>
              </Popover>
              <Popover>
                <PopoverTrigger as-child>
                  <Button variant="ghost" size="icon-sm" :title="t('Pengaturan kanvas', 'Canvas settings')" :aria-label="t('Pengaturan kanvas', 'Canvas settings')"><SlidersHorizontal /></Button>
                </PopoverTrigger>
                <PopoverContent :side="menuSide" :side-offset="12" :collision-padding="8"
                  class="max-h-(--reka-popover-content-available-height) w-60 overflow-y-auto">
                  <FieldGroup class="gap-3">
                    <Field orientation="horizontal" class="justify-between">
                      <FieldLabel>{{ t("Posisi alat", "Toolbar position") }}</FieldLabel>
                      <StudioDock v-model="toolbarSide" />
                    </Field>
                    <Field v-for="(label, key) in settings" :key="key" orientation="horizontal" class="justify-between">
                      <FieldLabel :for="'studio-' + key">{{ label }}</FieldLabel>
                      <Switch :id="'studio-' + key" v-model="options[key]" />
                    </Field>
                    <Field orientation="horizontal" class="justify-between">
                      <FieldLabel for="studio-spacing">{{ t("Jarak grid", "Grid spacing") }} (px)</FieldLabel>
                      <Input id="studio-spacing" type="number" min="1" max="256" class="h-8 w-20" :model-value="options.spacing" @change="setSpacing" />
                    </Field>
                  </FieldGroup>
                </PopoverContent>
              </Popover>
            </div>
            <Separator orientation="vertical" class="tool-divider mx-1 data-[orientation=vertical]:h-5" />
            <div class="flex min-w-0 max-w-full items-center gap-0.5 rounded-lg bg-muted">
              <Button variant="ghost" size="icon-sm" title="Undo" :disabled="!session.past.length" @click="history()"><Undo2 /></Button>
              <Button variant="ghost" size="icon-sm" title="Redo" :disabled="!session.future.length" @click="history(true)"><Redo2 /></Button>
              <div role="group" aria-label="Zoom" class="zoom-tools flex shrink-0 items-center">
                <Button variant="ghost" size="icon-sm" :title="t('Perkecil', 'Zoom out')" :aria-label="t('Perkecil', 'Zoom out')" @click="canvas?.zoom(.8)"><Minus /></Button>
                <Button variant="ghost" size="sm" class="zoom-readout w-11 px-0 tabular-nums" :title="t('Kembali ke 100%', 'Reset to 100%') + ` (${modifier}+0)`" @click="resetZoom">{{ Math.round(scale * 100) }}%</Button>
                <Button variant="ghost" size="icon-sm" :title="t('Perbesar', 'Zoom in')" :aria-label="t('Perbesar', 'Zoom in')" @click="canvas?.zoom(1.25)"><Plus /></Button>
              </div>
              <Button variant="ghost" size="icon-sm" :title="t('Tampilkan semua', 'Fit all') + ' (Shift+1)'" :aria-label="t('Tampilkan semua', 'Fit all')" @click="canvas?.fit()"><Maximize /></Button>
              <Button variant="ghost" size="icon-sm" class="zoom-selection" :disabled="!selection.length" :title="t('Zoom ke pilihan', 'Zoom to selection') + ' (Shift+2)'" :aria-label="t('Zoom ke pilihan', 'Zoom to selection')" @click="canvas?.fitSelection()"><ScanSearch /></Button>
              <Button :variant="focused ? 'default' : 'ghost'" size="icon-sm" :aria-pressed="focused" :aria-label="t('Fokus kanvas', 'Focus canvas')"
                :title="t('Fokus kanvas', 'Focus canvas') + ` (${modifier}+\\)`" @click="toggleFocus"><Fullscreen /></Button>
            </div>
          </div>
        </template>
      </StudioCanvas>
      <template #panel="{ stacked }">
        <Tabs v-if="panelReady" v-model="tab" class="@container/studio-panel flex min-h-0 min-w-0 flex-1 flex-col">
          <div class="grid shrink-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-2 p-2">
            <Button v-if="!stacked" variant="ghost" size="sm" class="min-w-0 justify-start gap-1 px-1.5"
              :title="file.name + ' / ' + page.name" :aria-label="t('Lihat file dan halaman', 'View files and pages')" @click="panel = 'layers'">
              <Files data-icon="inline-start" />
              <span class="truncate">{{ file.name }}</span>
              <ChevronRight class="text-muted-foreground" />
              <span class="truncate text-muted-foreground">{{ page.name }}</span>
            </Button>
            <TabsList class="w-full" :class="stacked ? 'compact-tabs h-9' : 'col-span-2 h-13 @min-[29rem]/studio-panel:h-9'"
              :aria-label="t('Panel Studio', 'Studio panel')">
              <TabsTrigger v-for="tab in tabs" :key="tab.value" :value="tab.value" :title="tab.label" :aria-label="tab.label"
                class="min-w-0 flex-auto gap-1 px-1 text-xs" :class="!stacked && '@max-[29rem]/studio-panel:flex-col @max-[29rem]/studio-panel:gap-0.5'">
                <component :is="tab.icon" />
                <span class="@max-[18rem]/studio-panel:sr-only">{{ tab.label }}</span>
              </TabsTrigger>
            </TabsList>
            <Button size="icon-sm" class="col-start-2 row-start-1" :disabled="!canvasReady || !graph.start" :aria-label="t('Mulai presentasi', 'Present prototype')"
              :title="t('Mulai presentasi', 'Present prototype') + ' (Shift + Enter)'" aria-keyshortcuts="Shift+Enter" @click="present">
              <Play class="fill-current" />
            </Button>
          </div>
          <Separator />
          <TabsContent v-if="stacked" value="agent" force-mount class="flex min-h-0 flex-col data-[state=inactive]:hidden">
            <div ref="chatHost" class="flex min-h-0 flex-1 flex-col" />
          </TabsContent>
          <TabsContent :inert="!canvasReady" value="layers" class="flex min-h-0 flex-col">
            <StudioDocuments v-model="project" :busy="busyDocuments" :transferring="transferring" :file="file" :page="page" @export="saveDocument" @import="openDocument" @removed="ids => ids.forEach(id => sessions.delete(id))" />
            <h3 class="px-3 py-2 text-xs font-semibold">{{ t("Layer", "Layers") }}
              <span class="ml-1 font-normal text-muted-foreground tabular-nums">{{ scene.filter(l => !l.instanceRoot).length }}</span>
            </h3>
            <StudioLayers :key="page.id" :layers="layers" :selection="selection" @commit="commit"
              @select="(id, extend) => select(pick(scene, selection, id, extend))" @fit="item => canvas?.fit([item], true)" />
          </TabsContent>
          <TabsContent :inert="!canvasReady" value="library" class="flex min-h-0 flex-col pt-2">
            <StudioLibrary :mains="mains" :styles="styles" :selection="selected" :can-create="canCreate" :images="images"
              @icons="icons = 'insert'" @browse="importer?.browse()" @image="insertImages([$event])"
              @create="createComponent" @insert="placeInstance" @locate="locateMain" @apply="applyStyle"
              @create-style="kind => styleDialog?.show(kind)" @edit="(style, action) => styleDialog?.show(style.kind, action, style)" />
          </TabsContent>
          <TabsContent :inert="!canvasReady" value="design" class="flex min-h-0 flex-col">
            <StudioInspector :active="active" :parent="parentLayer" :count="selection.length" :can-group="canGroup"
              :in-flow="selected.some(l => l.inFlow)" :styles="styles" @toggle-layout="toggleLayout"
              @create-style="kind => styleDialog?.show(kind)"
              @frame="addFrame" @patch="patch" @group="group" @ungroup="split" @arrange="align" @reorder="stack"
              @duplicate="duplicate" @remove="remove" @code="codeOpen = true" :export-area="exportArea" :exporting="exporting" @export="exportImage" @image="importer?.browse(true)" @icon="icons = 'replace'">
              <StudioComponentControls v-if="active && (active.component || active.instance)" :item="active" :mains="mains" :texts="instanceTexts"
                @add-variant="newVariant" @insert="placeInstance" @patch="patch" @locate="locateMain" @detach="commit(detachInstance(layers, active.id))" />
            </StudioInspector>
          </TabsContent>
          <TabsContent :inert="!canvasReady" value="prototype" class="flex min-h-0 flex-col">
            <StudioPrototype :key="page.id" :active="active" :flow="page.flow" :graph="graph"
              @start="start => changeFlow({ start, links: page.flow?.links ?? {} })"
              @link="editLink" @fit="canvas?.fit()" @frame="addFrame()" @select="id => { select([id]); canvas?.reveal(selected); }" />
          </TabsContent>
        </Tabs>
      </template>
    </StudioPanels>
    <StudioPresentation v-if="presenting" v-bind="presenting" :page="page.name" @close="exitPresentation" />
    <StudioIcons v-if="icons" @close="icons = undefined" @choose="chooseIcon" />
    <StudioCodeDialog v-if="active" v-model="codeOpen" :active="active" :layers="layers" :font-family="exportFont"
      @implement="emit('implement', $event)" />
    <div v-if="offscreen" aria-hidden="true" class="pointer-events-none fixed top-0 -left-[200vw] size-0 overflow-hidden">
      <div ref="offscreenPlane" class="absolute left-0 top-0 origin-top-left"><StudioPlane :items="offscreen" /></div>
    </div>
    <StudioStyleDialog ref="styleDialog" :active="active" :styles="styles" @save="saveStyle" />
  </section>
</template>

<style scoped>
@container studio-panel (max-width: 29rem) {
  .compact-tabs :deep([aria-selected=false] span) { display: none; }
}
.studio-tools { flex-wrap: wrap; justify-content: center; overflow: auto; }
.studio-tools > div { flex-wrap: wrap; justify-content: center; }
.studio-tools:is([data-side=left], [data-side=right]) {
  flex-flow: column nowrap;
  justify-content: flex-start;
  width: 5rem;
}
.studio-tools:is([data-side=left], [data-side=right]) > div { flex-shrink: 0; }
.studio-tools:is([data-side=left], [data-side=right]) .zoom-tools { flex-wrap: wrap; justify-content: center; width: 100%; gap: .125rem; }
.studio-tools:is([data-side=left], [data-side=right]) .zoom-readout { order: 1; width: 100%; }
.studio-tools:is([data-side=left], [data-side=right]) .tool-divider { display: none; }
/* Shift+2 still works when a narrow canvas needs the space. */
@container canvas (max-width: 40rem) {
  .studio-tools:is([data-side=top], [data-side=bottom]) .zoom-selection { display: none; }
}
@container canvas (max-width: 38rem) {
  .tool-divider { display: none; }
}
</style>
