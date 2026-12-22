<script setup lang="ts">
import { type ShallowRef, computed, defineAsyncComponent, markRaw, toRaw, nextTick, onBeforeUnmount, onMounted, onDeactivated, ref, shallowReactive, shallowRef, watch } from "vue";
import { useEventListener } from "@vueuse/core";
import {
  Square, Circle, RectangleHorizontal, TextCursorInput, CreditCard, Pill, Smile, ChevronRight, ClipboardPaste, Component, Copy, Files, Frame, Hand, ImagePlus, Keyboard, Layers, Library, LoaderCircle, Maximize, Minus, MousePointer2,
  PenTool, Play, Plus, Redo2, ScanSearch, Shapes, SlidersHorizontal, Sparkles, Type, Undo2, Workflow,
} from "@lucide/vue";
import StudioDock, { type Side } from "./StudioDock.vue";
import StudioToolMenu from "./StudioToolMenu.vue";
import StudioShapes from "./StudioShapes.vue";
import { framePresets, shapeIcons, drawingKind, drawingLabels, isPreset, presets, type DrawingKind } from "@/lib/studioShapes";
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
import { createTextMeasurer } from "@/lib/studioStyle";
import { provideStudioAssets } from "@/lib/studioAssets";
import { mediaContainer, placeImages, projectImages, readImage, replaceImage } from "@/lib/studioMedia";
import { invoke } from "@tauri-apps/api/core";
import { relativeLuminance } from "@/lib/themePalettes";
import { createStudioTools, type StudioImageInput, type StudioRequest, type StudioTarget } from "@/lib/studioAgent";
import {
  arrange, bounds, cloneLayers, copyLayers, defaultLayout, groupLayers, hugsText, layer, layout, moveLayers, newProject,
  pasteLayers, patchLayer, pick, remapFlow, reorder, roots, subtree, ungroup,
  toLocal, type Box, type Axis, type CanvasOptions, type Interaction, type Layer, type Point, type PrototypeFlow, type StudioImage, type StudioProject, type StudioStyle, type View,
} from "@/lib/studio";
import { cleanFlow, connect, prototypeGraph, setLink } from "@/lib/studioPrototype";
import {
  addVariant, canApplyStyle, canCreateComponent, canMoveMains, components, detachInstance, editStyle, insertInstance,
  localPatch, makeComponent, recordOverrides, refreshLibrary, restoreLayers, stylePatch, wouldRecurse, type MainComponent, type StyleEdit,
} from "@/lib/studioLibrary";
import StudioLoading from "./StudioLoading.vue";
import StudioCanvas from "./StudioCanvas.vue";
import StudioCodeDialog from "./StudioCodeDialog.vue";
import type { StudioFormat } from "@/lib/studioExport";
import StudioComponentControls from "./StudioComponentControls.vue";
import StudioDocuments from "./StudioDocuments.vue";
import StudioInspector from "./StudioInspector.vue";
import StudioImporter from "./StudioImporter.vue";
import StudioLayers from "./StudioLayers.vue";
import StudioLibrary from "./StudioLibrary.vue";
import StudioPanels from "./StudioPanels.vue";
import StudioPresentation from "./StudioPresentation.vue";
import StudioPrototype from "./StudioPrototype.vue";
import StudioStyleDialog from "./StudioStyleDialog.vue";

const StudioIcons = defineAsyncComponent(() => import("./StudioIcons.vue"));
const props = defineProps<{ project: string; width: number; activity?: StudioRequest }>();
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
const scene = computed(() => layout(layers.value));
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
const session = computed(() => {
  const id = page.value.id;
  if (!sessions.has(id)) sessions.set(id, shallowReactive({ view: shallowRef<View | null>(null), selection: [], past: [], future: [] }));
  return sessions.get(id)!;
});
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
const canCreate = computed(() => canCreateComponent(layers.value, selection.value));
const instanceTexts = computed(() => active.value?.instance
  ? scene.value.filter(l => l.instanceRoot === active.value?.id && l.kind === "text") : []);
const canGroup = computed(() => selected.value.length > 1 && selected.value.every(l => l.parent === selected.value[0].parent));
const parentLayer = computed(() => layers.value.find(l => l.id === active.value?.parent));
function findContainer(sources: string[] = []) {
  let item = active.value;
  let target: Layer | undefined;
  while (item) {
    if (item.instance || item.component && sources.length && wouldRecurse(mains.value, item.id, sources)) target = undefined;
    else if (!target && (item.kind === "frame" || item.autoLayout)) target = item;
    const parent = item.parent;
    item = layers.value.find(l => l.id === parent);
  }
  return target;
}
watch(() => page.value.id, () => { hand.value = false; }, { flush: "post" });

function snapshot(style?: StyleEdit): Snapshot {
  return { layers: layers.value, selection: selection.value, style, flow: page.value.flow };
}
function select(ids: string[]) {
  session.value.selection = ids;
  canvas.value?.focus();
}
function commit(next: Layer[], ids = selection.value, merge = false, style?: StyleEdit, flow = page.value.flow) {
  if (next === layers.value && !style && flow === page.value.flow) return;
  const state = session.value;
  const inverse = style && editStyle(project.value, style);
  if (style && !inverse) return;
  if (!merge) state.past = [...state.past.slice(-79), snapshot(inverse)];
  state.future = [];
  if (next !== layers.value || style) {
    page.value.layers = recordOverrides(layers.value, next);
    refreshLibrary(project.value, page.value, textMetrics.measure, !!style);
  }
  page.value.flow = cleanFlow(scene.value, flow);
  state.selection = roots(scene.value, ids);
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
const studioTools = createStudioTools();
async function runStudioTool(request: StudioRequest, name: string, args: unknown) {
  const surface = canvas.value, source = layers.value;
  surface?.prepareForTool();
  if (!surface || surface.isBusy()) throw new Error("Canvas is busy. Retry after loading or the current gesture.");
  const result = await studioTools({
    target: target.value, layers: source, fontFamily: exportFont, importImages,
    async screenshot(area) {
      await nextTick();
      await assets.ready();
      await nextTick();
      const data = await surface.screenshot(area);
      if (surface !== canvas.value || source !== layers.value || surface.isBusy()) {
        throw new Error("Design changed during capture. Call studio_read again.");
      }
      return data;
    },
    mains: mains.value, styles: styles.value, fonts: Object.keys(FONTS),
  }, request, name, args, (next, ids) => {
    const previous = new Map(source.map(item => [item.id, item]));
    const added = next.filter(item => !previous.has(item.id)).map(item => item.id);
    commit(next, ids);
    if (props.activity?.requestId === request.requestId) {
      const actions = new Map<string, CursorActivity>();
      const touched = new Set(ids);
      for (const item of next) {
        if (touched.has(item.id)) actions.set(item.id, layerActivity(previous.get(item.id), item));
      }
      surface.showAgentEdit({ ids, added, actions });
    }
    if (added.length && selected.value.length) canvas.value?.fit(selected.value);
    else canvas.value?.reveal(selected.value);
  });
  if (props.activity?.requestId === request.requestId) {
    if (name === "studio_read") surface.showAgentTool("read");
    if (name === "studio_screenshot") surface.showAgentTool("capture");
    if (name === "studio_export") surface.showAgentTool("code");
  }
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
  lastShape.value = kind;
  drawing.value = kind;
}
function drawShape(box: Box, start: Point) {
  const kind = drawing.value;
  if (!kind) return;
  const { parent } = mediaContainer(scene.value, start);
  const item = layer(drawingKind(kind), drawingLabels()[kind], 0, 0, parent?.id);
  if (kind === "rectangle") item.radius = 0;
  if (isPreset(kind)) Object.assign(item, structuredClone(presets[kind]));
  insert({ ...item, ...toLocal(box, parent) });
}
function insert(item: Layer) {
  hand.value = false;
  drawing.value = undefined;
  commit([...layers.value, item], [item.id]);
  canvas.value?.focus();
}
function canImport() { return !!canvas.value && !canvas.value.isBusy() && !presenting.value; }
function decodeBase64(data: string) {
  const bin = atob(data);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}
// Agent studio_image: read a local file or base64 payload, store the asset and
// place the layer. Revalidates the page after every await so a concurrent edit
// aborts instead of overwriting the user's changes.
async function importImages(input: StudioImageInput) {
  const source = layers.value;
  const current = () => layers.value === source && canImport();
  const file = input.path
    ? new File([await invoke<ArrayBuffer>("agent_read_file", { path: input.path })], input.name || input.path.split(/[\\\\/]/).pop() || "Image")
    : new File([decodeBase64(input.data!)], input.name || "Image", { type: input.mimeType });
  const batch = [await readImage(file)];
  if (!current()) throw new Error("Design changed during import. Call studio_read again.");
  const images = await assets.store(batch, current);
  if (!images || !current()) throw new Error("Design changed during import. Call studio_read again.");
  const container = findContainer();
  const center = container ? { x: container.width / 2, y: container.height / 2 } : canvas.value!.midpoint();
  const items = placeImages(images, center, container);
  return { layers: [...source, ...items], selected: items.map(item => item.id) };
}
// Data URL from a browser screenshot or chat image, inserted through the normal importer.
async function insertImage(url: string, name: string) {
  const blob = await (await fetch(url)).blob();
  const file = new File([blob], name || "Screenshot.png", { type: blob.type });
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
  const dark = parent?.fill.startsWith("#") && parent.fillOpacity !== 0 ? relativeLuminance(parent.fill) < .22 : isDark.value;
  const ink = dark ? "#f1f5f9" : "#1e293b";
  const items = placeImages(images, center, parent, ink);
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
function addText() {
  const parent = findContainer();
  const item = layer("text", t("Teks", "Text"), 0, 0, parent?.id);
  if (!parent && isDark.value) item.fill = "#f1f5f9";
  const mid = parent ? { x: parent.width / 2, y: parent.height / 2 } : canvas.value!.midpoint();
  item.x = Math.round(mid.x - item.width / 2);
  item.y = Math.round(mid.y - item.height / 2);
  insert(item);
  canvas.value?.reveal(selected.value);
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
]);
const frameTools = framePresets.map(([name, w, h, icon]) => ({
  label: name, icon, shortcut: w + " × " + h, run: () => addFrame(name, w, h),
}));
const lastShape = ref<DrawingKind>("rectangle");
const drawingIcons = { rectangle: Square, ellipse: Circle, ...shapeIcons,
  button: RectangleHorizontal, pill: Pill, input: TextCursorInput, card: CreditCard };
const shapeKeys: Partial<Record<DrawingKind, string>> = { rectangle: "R", ellipse: "O", line: "L", arrow: "Shift+L" };
function shapeItems(kinds: DrawingKind[]) {
  const labels = drawingLabels();
  return kinds.map(kind => ({ label: labels[kind], icon: drawingIcons[kind], shortcut: shapeKeys[kind],
    checked: lastShape.value === kind, run: () => chooseShape(kind) }));
}
const shapeTools = computed(() => [
  ...shapeItems(["rectangle", "line", "arrow", "ellipse", "triangle", "star"]),
  { label: t("Panel bentuk", "Shapes panel"), icon: Shapes, divider: true, checked: shapesOpen.value,
    run: () => { shapesOpen.value = !shapesOpen.value; } },
]);
const shapeGroups = computed(() => [
  { label: "UI/UX", icon: CreditCard, items: shapeItems(["button", "pill", "input", "card", "tooltip", "tag", "bookmark", "ribbon"]) },
  { label: t("Bentuk lainnya", "More shapes"), icon: Shapes,
    items: shapeItems(["diamond", "pentagon", "hexagon", "octagon", "cross", "chevron", "doubleArrow", "callout"]) },
]);
const assetTools = computed(() => [
  { label: t("Ikon Lucide", "Lucide icons"), icon: Smile, shortcut: "I", disabled: importer.value?.busy, run: () => { icons.value = "insert"; } },
  { label: t("Impor gambar", "Import images"), icon: ImagePlus, shortcut: "Shift+I", disabled: importer.value?.busy, run: () => importer.value?.browse() },
  { label: t("Buat komponen", "Create component"), icon: Component, shortcut: modifier + "+Alt+K", disabled: !canCreate.value, run: createComponent },
]);
const zoomTools = computed(() => [
  { label: "Zoom in", icon: Plus, run: () => canvas.value?.zoom(1.25) },
  { label: "Zoom out", icon: Minus, run: () => canvas.value?.zoom(.8) },
  { label: t("Tampilkan semua", "Fit all"), icon: Maximize, shortcut: "Shift+1", run: () => canvas.value?.fit() },
  { label: t("Zoom ke pilihan", "Zoom to selection"), icon: ScanSearch, shortcut: "Shift+2", disabled: !selection.value.length, run: () => canvas.value?.fitSelection() },
]);
const shortcuts = computed(() => [
  ["Shift + Enter", t("Mulai presentasi", "Present prototype")],
  ["I / Shift + I", t("Ikon Lucide / Impor gambar", "Lucide icons / Import images")],
  ["Shift + drag", t("Kunci proporsi atau sudut 45°", "Constrain proportions or snap to 45°")],
  ["L / Shift + L", t("Garis / Panah", "Line / Arrow")],
  ["V / H", t("Pilih / Geser", "Select / Pan")], ["F R O T", t("Frame, kotak, elips, teks", "Frame, rectangle, ellipse, text")],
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
  else if (mod || e.altKey) return;
  else if (e.shiftKey && key === "enter") present();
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
  else if (!e.repeat && key === "f") addFrame();
  else if (!e.repeat && key === "t") addText();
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
    <StudioPanels :width="width" :stacked="stacked">
      <template #chat>
        <div ref="chatHost" role="region" aria-label="Agent" class="flex min-h-0 flex-1 flex-col" />
      </template>
      <div v-if="!canvasReady" class="relative flex-1"><StudioLoading /></div>
      <StudioCanvas v-else :toolbar-side="toolbarSide" :key="page.id" ref="canvas" :activity="activity" class="flex-1" :viewport="session.view" v-model:selection="session.selection"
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
                <Button size="icon-sm" :variant="drawing ? 'ghost' : 'default'" :title="hand ? t('Geser', 'Pan') : t('Pilih', 'Select')" @click="setHand(hand)">
                  <Hand v-if="hand" /><MousePointer2 v-else />
                </Button>
              </StudioToolMenu>
              <StudioToolMenu :side="menuSide" :label="t('Ukuran frame', 'Frame sizes')" :items="frameTools">
                <Button size="icon-sm" variant="ghost" title="Frame (F)" aria-label="Frame" aria-keyshortcuts="F" @click="addFrame()"><Frame /></Button>
              </StudioToolMenu>
              <StudioToolMenu :side="menuSide" :label="t('Bentuk', 'Shapes')" :items="shapeTools" :groups="shapeGroups" @close-auto-focus.prevent="canvas?.focus()">
                <Button size="icon-sm" :variant="drawing ? 'default' : 'ghost'" :title="drawingLabels()[lastShape]" :aria-pressed="!!drawing" @click="chooseShape(lastShape)">
                  <component :is="drawingIcons[lastShape]" />
                </Button>
              </StudioToolMenu>
              <Button size="icon-sm" variant="ghost" :title="t('Teks', 'Text') + ' (T)'" aria-keyshortcuts="T" @click="addText()"><Type /></Button>
              <StudioToolMenu :side="menuSide" :label="t('Aset', 'Assets')" :items="assetTools">
                <Button size="icon-sm" variant="ghost" :disabled="importer?.busy" :title="t('Ikon Lucide', 'Lucide icons') + ' (I)'" @click="icons = 'insert'">
                  <LoaderCircle v-if="importer?.busy" class="animate-spin" /><Smile v-else />
                </Button>
              </StudioToolMenu>
              <Button size="icon-sm" variant="ghost" :disabled="importer?.busy"
                :title="t('Impor gambar', 'Import images') + ' (Shift+I)'" :aria-label="t('Impor gambar', 'Import images')"
                aria-keyshortcuts="Shift+I" @click="importer?.browse()">
                <LoaderCircle v-if="importer?.busy" class="animate-spin" /><ImagePlus v-else />
              </Button>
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
              <Button variant="ghost" size="icon-sm" :title="t('Salin', 'Copy')" :disabled="!selection.length" @click="copy"><Copy /></Button>
              <Button variant="ghost" size="icon-sm" :title="t('Tempel', 'Paste')" :disabled="!clipboard" @click="paste"><ClipboardPaste /></Button>
              <StudioToolMenu :side="menuSide" label="Zoom" :items="zoomTools">
                <Button variant="ghost" size="sm" class="zoom-readout w-14 tabular-nums" title="100%" @click="resetZoom">{{ Math.round(scale * 100) }}%</Button>
              </StudioToolMenu>
            </div>
          </div>
        </template>
      </StudioCanvas>
      <template #panel="{ stacked }">
        <Tabs v-if="panelReady" v-model="tab" class="@container/studio-panel flex min-h-0 min-w-0 flex-1 flex-col">
          <div class="grid shrink-0 grid-cols-[minmax(0,1fr)_auto] items-center gap-2 p-2">
            <Button v-if="!stacked" variant="ghost" size="sm" class="mr-[min(3rem,var(--pet-corner-width,0rem))] min-w-0 justify-start gap-1 px-1.5"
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
            <StudioDocuments v-model="project" :file="file" :page="page" @removed="ids => ids.forEach(id => sessions.delete(id))" />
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
              @duplicate="duplicate" @remove="remove" @code="codeOpen = true" @image="importer?.browse(true)" @icon="icons = 'replace'">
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
.studio-tools:is([data-side=left], [data-side=right]) .zoom-readout { width: 3rem; }
.studio-tools:is([data-side=left], [data-side=right]) .tool-divider { display: none; }
@container canvas (max-width: 38rem) {
  .tool-divider { display: none; }
}
</style>
