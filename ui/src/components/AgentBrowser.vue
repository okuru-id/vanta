<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useDocumentVisibility, useResizeObserver } from "@vueuse/core";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowLeft,
  ArrowRight,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Circle,
  Columns2,
  Copy,
  CopyPlus,
  CornerDownRight,
  Eraser,
  Globe,
  LoaderCircle,
  Maximize,
  MessageSquare,
  Minus,
  Monitor,
  MousePointer2,
  MoveUpRight,
  PenLine,
  Plus,
  RotateCw,
  Scaling,
  Send,
  Smartphone,
  Square,
  SquareDashed,
  SquareTerminal,
  Tablet,
  Trash2,
  Undo2,
  X,
} from "@lucide/vue";
import ContextActions from "@/components/ContextActions.vue";
import type { MenuEntry } from "@/lib/context-menu";
import { useIdleBrowserTabs } from "@/lib/browserIdle";
import { Badge } from "@/components/ui/badge";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuRadioGroup,
  DropdownMenuRadioItem, DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { t } from "@/lib/i18n";
import { effectiveShortcutKeys, matchesShortcut, withShortcut } from "@/lib/shortcuts";

/** Elemen yang dipilih di halaman (lihat src-tauri/src/browser_picker.js). */
export interface BrowserPick {
  url: string;
  selector: string;
  tag: string;
  text: string;
  html: string;
  styles: string;
  image?: string;
  /** Mode pointing: select (elemen), region (kotak), draw (coretan bebas). */
  kind?: "select" | "region" | "draw";
  /** Kotak region/draw dalam koordinat viewport halaman (untuk AI). */
  rect?: { x: number; y: number; width: number; height: number };
}
export interface BrowserTabs {
  urls: string[];
  active: number;
}
type ViewportPreset = "fit" | "tablet" | "mobile" | "custom";
interface ViewportCustom { width: number; height?: number }
interface ErrorSummary { consoleErrors: number; consoleWarnings: number; networkFailed: number }

const props = defineProps<{
  standalone?: boolean;
  proxy?: boolean;
  full?: boolean;
  visible: boolean;
  keepActive?: boolean;
  chatHidden?: boolean;
  chatStatus?: "" | "ask" | "work" | null;
}>();
const savedTabs = defineModel<BrowserTabs>({ required: true });
const emit = defineEmits<{ pick: [pick: BrowserPick]; close: []; detach: []; toggleFull: []; showChat: [] }>();

interface Tab {
  id: string;
  url: string;
  title: string;
  origin: string;
  src: string;
  key: number;
  error: string;
  navigation: number;
  opened: boolean;
  loading: boolean;
  tools: number;
  restoring?: Promise<void>;
  closing?: Promise<void>;
  devtoolsOpen: boolean;
  zoom: number;
  errors: ErrorSummary;
}

const emptyErrors = (): ErrorSummary => ({ consoleErrors: 0, consoleWarnings: 0, networkFailed: 0 });
const makeTab = (url = ""): Tab => ({
  id: crypto.randomUUID(),
  url,
  title: "",
  origin: "",
  src: "",
  key: 0,
  error: "",
  navigation: 0,
  opened: false,
  loading: false,
  tools: 0,
  devtoolsOpen: false,
  zoom: 1,
  errors: emptyErrors(),
});

const tabs = ref<Tab[]>((savedTabs.value.urls.length ? savedTabs.value.urls : [""]).map(makeTab));
const activeId = ref((tabs.value[savedTabs.value.active] ?? tabs.value[0]).id);
const tab = computed(() => tabs.value.find((x) => x.id === activeId.value) ?? tabs.value[0]);

function saveTabs() {
  savedTabs.value = {
    urls: tabs.value.map((x) => x.url),
    active: tabs.value.findIndex((x) => x.id === activeId.value),
  };
}

const typed = ref(tab.value.url);
/** Mode pointing aktif; null = tidak pointing. */
type PointMode = "select" | "region" | "draw" | "erase";
type DrawShape = "freehand" | "arrow" | "rect" | "ellipse" | "line";
const pointMode = ref<PointMode | null>(null);
const picking = computed(() => pointMode.value !== null);
const drawShape = ref<DrawShape>("freehand");
const drawCount = ref(0);
const sendingDraw = ref(false);
const drawShapeOptions = computed(() => [
  { id: "freehand" as DrawShape, icon: PenLine, label: t("Gambar bebas", "Freehand") },
  { id: "arrow" as DrawShape, icon: MoveUpRight, label: t("Panah", "Arrow") },
  { id: "rect" as DrawShape, icon: Square, label: t("Kotak", "Rectangle") },
  { id: "ellipse" as DrawShape, icon: Circle, label: t("Lingkaran / elips", "Circle / ellipse") },
  { id: "line" as DrawShape, icon: Minus, label: t("Garis lurus", "Straight line") },
]);
const showDrawBar = computed(() => pointMode.value === "draw" || (pointMode.value === "erase" && drawCount.value > 0));

/** Native child WebView mode (aktif di Tauri desktop; fallback ke iframe di preview browser). */
const nativeMode = ref(false);
const nativeChecked = ref(false);
const visibility = useDocumentVisibility();
const shown = computed(() => props.visible && visibility.value === "visible");
const viewportHost = ref<HTMLElement | null>(null);
const viewportBox = ref<HTMLElement | null>(null);
const viewportPreset = ref<ViewportPreset>("fit");
const customViewport = ref<ViewportCustom | null>(null);
const measuredViewport = ref({ width: 0, height: 0 });
const overlayBlocking = ref(false);

const frame = ref<HTMLIFrameElement | null>(null);
const input = ref<InstanceType<typeof Input> | null>(null);
const editing = ref(false);
const lastPick = ref<BrowserPick | null>(null);

const calls = new Map<number, { tabId: string; win: Window; finish: (ok: boolean, value: unknown) => void }>();
const readyTabs = new Set<string>();
const pendingNavs = new Map<string, { promise: Promise<void>; finish: (error?: Error) => void }>();
let disposed = false;
let callId = 0;

const tabLabel = (x: Tab) => x.title || x.url.replace(/^https?:\/\//, "").replace(/\/$/, "") || t("Tab baru", "New tab");
const tabHasPage = (x: Tab) => (nativeMode.value ? x.opened : !!x.src);
const activeErrorCount = computed(() => tab.value.errors.consoleErrors + tab.value.errors.networkFailed);

const viewportBoxStyle = computed(() => {
  if (viewportPreset.value === "tablet") return { width: "min(100%, 768px)", height: "100%" };
  if (viewportPreset.value === "mobile") return { width: "min(100%, 390px)", height: "100%" };
  if (viewportPreset.value === "custom" && customViewport.value) {
    const w = Math.max(240, Math.min(2560, customViewport.value.width));
    const h = customViewport.value.height ? Math.max(240, Math.min(2560, customViewport.value.height)) : null;
    return {
      width: `min(100%, ${w}px)`,
      height: h ? `min(100%, ${h}px)` : "100%",
    };
  }
  return { width: "100%", height: "100%" };
});

const viewportChoices = computed(() => [
  { id: "fit", icon: Monitor, label: "Desktop", width: t("Penuh", "Fit") },
  { id: "tablet", icon: Tablet, label: "Tablet", width: "768 px" },
  { id: "mobile", icon: Smartphone, label: t("Ponsel", "Mobile"), width: "390 px" },
] as const);
const currentDevice = computed(() => viewportChoices.value.find(item => item.id === viewportPreset.value));
const viewportLabel = computed(() => {
  const device = currentDevice.value;
  const size = device ? device.label + " · " + device.width : measuredViewport.value.width + " × " + measuredViewport.value.height + " px";
  return t("Ukuran layar", "Viewport") + " · " + size;
});
const errorLabel = computed(() => {
  const { consoleErrors, networkFailed } = tab.value.errors;
  return t(`${consoleErrors} error konsol · ${networkFailed} permintaan gagal`,
    `${consoleErrors} console errors · ${networkFailed} failed requests`);
});

const devtoolsLabel = computed(() => activeErrorCount.value ? `DevTools · ${errorLabel.value}` : "DevTools (Web Inspector)");

function setViewportPreset(preset: "fit" | "tablet" | "mobile") {
  viewportPreset.value = preset;
  customViewport.value = null;
  void nextTick(syncNativeBounds);
}

function getViewportBounds() {
  const el = viewportBox.value;
  if (!el) return { x: 0, y: 0, width: 1, height: 1, valid: false };
  const r = el.getBoundingClientRect();
  measuredViewport.value = { width: Math.round(r.width), height: Math.round(r.height) };
  return {
    x: r.left,
    y: r.top,
    width: Math.max(1, r.width),
    height: Math.max(1, r.height),
    valid: r.width >= 8 && r.height >= 8,
  };
}

/** Deteksi overlay/dialog/popover/menu/lockscreen yang menutupi area native child WebView. */
const OVERLAY_SELECTOR = [
  '[data-vanta-overlay]',
  '[role="dialog"]',
  '[role="alertdialog"]',
  '[data-slot="dialog-overlay"]',
  '[data-slot="dialog-content"]',
  '[data-slot="alert-dialog-overlay"]',
  '[data-slot="alert-dialog-content"]',
  '[data-slot="popover-content"]',
  '[data-slot="select-content"]',
  '[data-slot="combobox-list"]',
  '[data-slot="dropdown-menu-content"]',
  '[data-slot="dropdown-menu-sub-content"]',
  '[data-slot="context-menu-content"]',
  '[data-slot="context-menu-sub-content"]',
].join(", ");

function isOverlayActive(el: Element): boolean {
  if (el.getAttribute("data-state") === "closed") return false;
  if (el.hasAttribute("hidden")) return false;
  const cs = getComputedStyle(el);
  if (cs.display === "none" || cs.visibility === "hidden") return false;
  // Reka UI memakai animasi masuk (`animate-in fade-in-0`), sehingga pada frame
  // pertama `opacity` masih "0" saat animasi mulai — jangan abaikan overlay yang sedang terbuka.
  if (cs.opacity === "0" && cs.animationName === "none" && el.getAttribute("data-state") !== "open") {
    return false;
  }
  return true;
}

function checkOverlayBlocking() {
  if (!nativeMode.value || !props.visible) {
    if (overlayBlocking.value) overlayBlocking.value = false;
    return;
  }
  const box = viewportBox.value;
  let br = box?.getBoundingClientRect();
  if (!br || br.width < 4 || br.height < 4) {
    br = viewportHost.value?.getBoundingClientRect();
  }
  if (!br || br.width < 4 || br.height < 4) return;
  let blocked = false;
  for (const el of document.querySelectorAll(OVERLAY_SELECTOR)) {
    if (!isOverlayActive(el)) continue;
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) continue;
    const intersects = !(r.right <= br.left || r.left >= br.right || r.bottom <= br.top || r.top >= br.bottom);
    if (intersects) {
      blocked = true;
      break;
    }
  }
  if (overlayBlocking.value !== blocked) {
    overlayBlocking.value = blocked;
    void syncNativeBounds();
  }
}

let overlayRecheckRaf = 0;
function scheduleOverlayRecheck() {
  if (!nativeMode.value || overlayRecheckRaf) return;
  overlayRecheckRaf = requestAnimationFrame(() => {
    overlayRecheckRaf = 0;
    checkOverlayBlocking();
  });
}

let syncScheduled = false;
let settleSyncTimer: ReturnType<typeof setTimeout> | null = null;
function scheduleBoundsSync() {
  if (!nativeMode.value || syncScheduled) return;
  syncScheduled = true;
  requestAnimationFrame(() => {
    syncScheduled = false;
    checkOverlayBlocking();
    void syncNativeBounds();
  });
}

function scheduleBoundsSyncWithSettle() {
  scheduleBoundsSync();
  if (!nativeMode.value) return;
  if (settleSyncTimer) clearTimeout(settleSyncTimer);
  // Sinkronkan ulang setelah transisi sidebar (`duration-200`) selesai agar koordinat tepat piksel.
  settleSyncTimer = setTimeout(() => {
    settleSyncTimer = null;
    scheduleBoundsSync();
  }, 240);
}

async function syncNativeBounds() {
  if (!nativeMode.value || disposed) return;
  const { x, y, width, height, valid } = getViewportBounds();
  const canShowActive = shown.value && !overlayBlocking.value && valid;
  for (const item of tabs.value) {
    if (!item.opened) continue;
    const show = canShowActive && item.id === activeId.value;
    void invoke("agent_browser_set_bounds", {
      tabId: item.id,
      bounds: { x, y, width, height },
      visible: show,
    }).catch(() => {});
  }
}

function stopPicking() {
  if (!pointMode.value && drawCount.value === 0) return;
  pointMode.value = null;
  drawCount.value = 0;
  sendingDraw.value = false;
  if (nativeMode.value) {
    if (tab.value.opened) {
      void invoke("agent_browser_set_pick", { tabId: tab.value.id, mode: null, cancelKeys: [] }).catch(() => {});
    }
  } else {
    frame.value?.contentWindow?.postMessage({ vanta: "pick", on: false }, "*");
  }
}

watch(() => props.visible, (visible) => {
  if (!visible) stopPicking();
});
watch(shown, (visible) => {
  if (visible && nativeChecked.value && nativeMode.value) restoreTab();
  scheduleBoundsSyncWithSettle();
});
watch([() => props.full, () => props.chatHidden], () => {
  void nextTick(scheduleBoundsSyncWithSettle);
});
watch([viewportPreset, customViewport], () => {
  void nextTick(scheduleBoundsSync);
});

/** Strip tab tanpa scrollbar: bila penuh, geser dengan tombol < dan >. */
const strip = ref<HTMLElement>();
const canLeft = ref(false);
const canRight = ref(false);
function updateArrows() {
  const el = strip.value;
  if (!el) return;
  canLeft.value = el.scrollLeft > 0;
  canRight.value = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
}
const scrollTabs = (dir: number) => strip.value?.scrollBy({ left: dir * strip.value.clientWidth * 0.8, behavior: "smooth" });
useResizeObserver(strip, updateArrows);
useResizeObserver(viewportBox, () => scheduleBoundsSync());
useResizeObserver(viewportHost, () => scheduleBoundsSync());

watch([() => tabs.value.length, activeId, () => props.visible], () => nextTick(() => {
  if (!props.visible) return;
  strip.value?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  updateArrows();
}));

useIdleBrowserTabs(
  tabs,
  target => target.id === activeId.value && (shown.value || !!props.keepActive),
  target => command(target, "idleUrl", {}),
  (target, url) => {
    if (target.url !== url) {
      target.url = url;
      saveTabs();
    }
    stopWaiting(target.id);
    target.opened = false;
    // A quick return to this tab must wait for the OS to release its WebView label.
    target.closing = invoke<void>("agent_browser_close", { tabId: target.id }).catch(() => {
      if (disposed || !tabs.value.includes(target)) return;
      target.opened = true;
      readyTabs.add(target.id);
      scheduleBoundsSync();
    }).finally(() => { target.closing = undefined; });
  },
);

function restoreTab() {
  const target = tab.value;
  if (nativeMode.value) {
    if (!shown.value && !target.tools) return;
    scheduleBoundsSync();
  }
  if (target.url && !tabHasPage(target) && !target.restoring && !target.loading) {
    target.restoring = go(target.url, target).finally(() => { target.restoring = undefined; });
  }
  return target.restoring;
}

function reload(target: Tab) {
  if (nativeMode.value) {
    if (!target.opened) return;
    readyTabs.delete(target.id);
    target.loading = true;
    void invoke("agent_browser_reload", { tabId: target.id }).catch((e) => {
      target.error = String(e);
      target.loading = false;
    });
    return;
  }
  if (target.id === activeId.value) stopWaiting(target.id);
  target.key++;
}

const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
const ZOOM_MIN = 0.25;
const ZOOM_MAX = 3;
async function applyZoom(target: Tab, zoom: number) {
  target.zoom = zoom;
  if (!target.opened) return;
  try {
    await invoke("agent_browser_set_zoom", { tabId: target.id, zoom });
  } catch (e) {
    target.error = String(e);
  }
}
function stepZoom(target: Tab, dir: number) {
  if (!nativeMode.value) return;
  if (dir === 0) return void applyZoom(target, 1);
  const i = ZOOM_STEPS.findIndex((z) => z >= target.zoom - 0.001);
  const next = dir > 0 ? ZOOM_STEPS[Math.min(ZOOM_STEPS.length - 1, (ZOOM_STEPS[i] ?? 0) > target.zoom + 0.001 ? i : i + 1)] : ZOOM_STEPS[Math.max(0, i - 1)];
  void applyZoom(target, next);
}

async function toggleDevtools() {
  if (!nativeMode.value || !tab.value.opened) return;
  try {
    tab.value.devtoolsOpen = await invoke<boolean>("agent_browser_devtools", {
      tabId: tab.value.id,
      open: !tab.value.devtoolsOpen,
    });
  } catch (e) {
    tab.value.error = String(e);
  }
}

function selectTab(id: string) {
  stopPicking();
  const prev = tab.value;
  if (!nativeMode.value) {
    if (prev.id !== id) stopWaiting(prev.id);
    if (prev.id !== id && prev.src && prev.url) {
      try {
        const url = new URL(prev.url);
        prev.src = new URL(prev.src).origin + url.pathname + url.search + url.hash;
      } catch {}
    }
  }
  if (activeId.value !== id) {
    activeId.value = id;
    restoreTab();
  }
  typed.value = tab.value.url;
  saveTabs();
  scheduleBoundsSync();
}

function addTab(initialUrl = "") {
  const created = makeTab(initialUrl);
  tabs.value.push(created);
  selectTab(created.id);
  if (!initialUrl) void nextTick(() => input.value?.$el.focus());
}

function closeTab(id: string) {
  const i = tabs.value.findIndex((x) => x.id === id);
  if (i < 0) return;
  const target = tabs.value[i];
  stopWaiting(id);
  if (nativeMode.value && target.opened) {
    target.opened = false;
    void invoke("agent_browser_close", { tabId: id }).catch(() => {});
  }
  tabs.value.splice(i, 1);
  if (!tabs.value.length) tabs.value.push(makeTab());
  if (id === activeId.value) selectTab(tabs.value[Math.min(i, tabs.value.length - 1)].id);
  saveTabs();
  scheduleBoundsSync();
}

function duplicateTab(id: string) {
  const i = tabs.value.findIndex((x) => x.id === id);
  const created = makeTab(tabs.value[i].url);
  tabs.value.splice(i + 1, 0, created);
  selectTab(created.id);
}

function closeTabs(keep: (x: Tab, i: number) => boolean) {
  for (const x of tabs.value.filter((x, i) => !keep(x, i))) closeTab(x.id);
}

function tabMenu(x: Tab): MenuEntry[] {
  const i = tabs.value.indexOf(x);
  return [
    { label: t("Tab baru", "New tab"), icon: Plus, action: () => addTab() },
    { label: t("Duplikat", "Duplicate"), icon: CopyPlus, action: () => duplicateTab(x.id) },
    { label: t("Muat ulang", "Reload"), icon: RotateCw, disabled: !tabHasPage(x), action: () => reload(x) },
    { label: t("Salin alamat", "Copy address"), icon: Copy, disabled: !x.url, action: () => navigator.clipboard.writeText(x.url) },
    "-",
    { label: t("Tutup tab", "Close tab"), icon: X, action: () => closeTab(x.id) },
    { label: t("Tutup tab lain", "Close other tabs"), disabled: tabs.value.length < 2, action: () => closeTabs((y) => y.id === x.id) },
    { label: t("Tutup tab di kanan", "Close tabs to the right"), icon: CornerDownRight, disabled: i === tabs.value.length - 1, action: () => closeTabs((_, j) => j <= i) },
    { label: t("Tutup semua tab", "Close all tabs"), destructive: true, action: () => closeTabs(() => false) },
  ];
}

const dragId = ref<string | null>(null);
function dragOver(id: string) {
  if (!dragId.value || dragId.value === id) return;
  const from = tabs.value.findIndex((x) => x.id === dragId.value);
  const to = tabs.value.findIndex((x) => x.id === id);
  tabs.value.splice(to, 0, ...tabs.value.splice(from, 1));
  saveTabs();
}
const stopDrag = () => (dragId.value = null);
const navHistory = (delta: number) => command(tab.value, "history", { delta }).catch(() => {});

function stopWaiting(tabId: string) {
  const message = t("Tab browser ditutup.", "The browser tab was closed.");
  readyTabs.delete(tabId);
  const pending = pendingNavs.get(tabId);
  if (pending) pending.finish(new Error(message));
  if (!nativeMode.value && tabId === activeId.value) {
    frame.value = null;
  }
  for (const call of calls.values()) {
    if (call.tabId === tabId) call.finish(false, message);
  }
}

function waitNav(tabId: string) {
  const existing = pendingNavs.get(tabId);
  if (existing) return existing.promise;
  let finish!: (error?: Error) => void;
  const promise = new Promise<void>((resolve, reject) => {
    finish = (error) => {
      clearTimeout(timer);
      pendingNavs.delete(tabId);
      if (error) reject(error);
      else resolve();
    };
    const timer = setTimeout(() => finish(new Error(t("Halaman tidak menjawab.", "The page did not respond."))), 15000);
  });
  pendingNavs.set(tabId, { promise, finish });
  return promise;
}

/** Kirim perintah ke skrip halaman tab (native WebView eval atau iframe postMessage). */
async function command(target: Tab, name: string, args: unknown): Promise<unknown> {
  if (nativeMode.value) {
    if (!target.opened) {
      throw new Error(t("Belum ada halaman yang terbuka di browser Vanta.", "No page is open in the Vanta browser."));
    }
    return invoke("agent_browser_exec", { tabId: target.id, name, args: args ?? {} });
  }
  const win = target.id === activeId.value && frame.value?.contentWindow;
  if (!win) {
    throw new Error(t("Belum ada halaman yang terbuka di browser Vanta.", "No page is open in the Vanta browser."));
  }
  const id = ++callId;
  return new Promise((resolve, reject) => {
    const finish = (ok: boolean, value: unknown) => {
      clearTimeout(timer);
      calls.delete(id);
      if (ok) resolve(value);
      else reject(new Error(String(value)));
    };
    const timer = setTimeout(() => finish(false, t("Halaman tidak menjawab.", "The page did not respond.")), 15000);
    calls.set(id, { tabId: target.id, win, finish });
    win.postMessage({ vanta: "cmd", id, name, args }, "*");
  });
}

/** Tool MCP vanta-browser dari agent (lihat browser.rs); semuanya bekerja di tab aktif. */
async function exec(name: string, args: Record<string, unknown>): Promise<unknown> {
  if (!nativeChecked.value) await nativeCheckPromise;
  if (disposed) throw new Error(t("Tab browser ditutup.", "The browser tab was closed."));
  const target = tab.value;
  target.tools++;
  try {
    return await runTool(target, name, args);
  } finally {
    target.tools--;
  }
}

/** Isi halaman sebagai teks. Navigasi memutus skrip halaman, jadi dicoba lagi di halaman baru. */
async function readPage(target: Tab, args: Record<string, unknown> = {}, retry = true): Promise<string> {
  const deadline = Date.now() + 10_000;
  for (;;) {
    try {
      const snap = (await command(target, "snapshot", args)) as { url: string; text: string; errors: ErrorSummary };
      target.errors = snap.errors;
      return `URL: ${nativeMode.value ? snap.url : target.url}\n${snap.text}`;
    } catch (e) {
      if (!retry || disposed || target !== tab.value || Date.now() > deadline) throw e;
      await new Promise((r) => setTimeout(r, 150));
    }
  }
}

/** Aksi sudah terjadi: kegagalan membaca halaman tidak boleh membuat agent mengulang aksinya. */
async function withPage(target: Tab, message: string) {
  try {
    return `${message}\n\n${await readPage(target, { maxText: 5000 })}`;
  } catch {
    return `${message}\n\n${t("Aksi berhasil, tetapi halaman belum bisa dibaca. Jangan ulangi aksi; panggil browser_snapshot.", "The action succeeded, but the page cannot be read yet. Do not repeat it; call browser_snapshot.")}`;
  }
}

async function runTool(target: Tab, name: string, args: Record<string, unknown>): Promise<unknown> {
  let restore: Promise<void> | undefined;
  if (name !== "browser_navigate" && name !== "browser_selected" && name !== "browser_viewport") {
    restore = restoreTab();
    const navigation = target.navigation;
    await restore;
    if (disposed || target !== tab.value || navigation !== target.navigation) throw new Error(t("Tab berubah.", "The tab changed."));
    if (tabHasPage(target) && !readyTabs.has(target.id) && (name !== "browser_reload" || restore)) {
      await waitNav(target.id);
    }
  }
  const basicStatus = () => ({ url: target.url, title: target.title, tabCount: tabs.value.length, viewport: measuredViewport.value, errors: target.errors });
  switch (name) {
    case "browser_navigate": {
      await go(String(args.url ?? ""), target, true);
      return withPage(target, t("Halaman dibuka.", "Page opened."));
    }
    case "browser_status": {
      if (!tabHasPage(target)) return t("Browser terbuka tanpa halaman.", "The browser is open without a page.");
      try {
        const live = (await command(target, "status", {})) as Record<string, unknown>;
        return { ...basicStatus(), ...live, tabCount: tabs.value.length };
      } catch {
        return basicStatus();
      }
    }
    case "browser_reload": {
      if (!tabHasPage(target)) throw new Error(t("Belum ada halaman yang terbuka.", "No page is open."));
      if (!restore) {
        reload(target);
        await waitNav(target.id);
      }
      return basicStatus();
    }
    case "browser_selected": {
      const p = lastPick.value;
      if (!p) return t("User belum menunjuk apa pun di browser.", "The user has not pointed at anything in the browser yet.");
      return {
        kind: p.kind ?? "select",
        url: p.url,
        ...(p.selector && { selector: p.selector }),
        ...(p.rect && { rect: p.rect }),
        ...(p.text && { text: p.text }),
        ...(p.html && { html: p.html }),
        ...(p.styles && { styles: p.styles }),
      };
    }
    case "browser_viewport": {
      const preset = typeof args.preset === "string" ? args.preset.toLowerCase() : "";
      const width = typeof args.width === "number" ? args.width : undefined;
      const height = typeof args.height === "number" ? args.height : undefined;
      if (width && width > 0) {
        viewportPreset.value = "custom";
        customViewport.value = { width, height };
      } else if (preset === "tablet" || preset === "mobile") {
        viewportPreset.value = preset;
        customViewport.value = null;
      } else {
        viewportPreset.value = "fit";
        customViewport.value = null;
      }
      await nextTick();
      await syncNativeBounds();
      await new Promise((r) => setTimeout(r, 80));
      return { preset: viewportPreset.value, viewport: getViewportBounds() };
    }
    case "browser_screenshot": {
      if (!tabHasPage(target)) throw new Error(t("Belum ada halaman yang terbuka.", "No page is open."));
      const selector = typeof args.selector === "string" && args.selector.trim() ? args.selector.trim() : null;
      const fullPage = Boolean(args.fullPage);
      // Baca dulu (menunggu halaman tenang), agar gambar dan ref berasal dari kondisi yang sama.
      const page = await readPage(target, { maxText: 5000, ...(selector && { selector }) }, false).catch(() => "");
      let image: { mimeType: string; data: string; caption: string };
      if (nativeMode.value) {
        image = (await invoke<{ __mcp_image: typeof image }>("agent_browser_screenshot", { tabId: target.id, selector, fullPage })).__mcp_image;
      } else {
        const res = (await command(target, "screenshot", { selector, fullPage })) as { dataUrl?: string; caption?: string };
        const match = res.dataUrl?.match(/^data:([^;]+);base64,(.+)$/);
        if (!match) throw new Error(t("Gagal mengambil tangkapan layar halaman.", "Failed to capture page screenshot."));
        image = { mimeType: match[1], data: match[2], caption: res.caption || target.url };
      }
      return { __mcp_image: { ...image, caption: page ? `${image.caption}\n\n${page}` : image.caption } };
    }
    case "browser_snapshot":
      return readPage(target, args, false);
    case "browser_click":
    case "browser_select":
    case "browser_press":
      return withPage(target, String(await command(target, name.replace(/^browser_/, ""), args)));
    case "browser_type": {
      const message = String(await command(target, "type", args));
      return args.submit ? withPage(target, message) : message;
    }
    case "browser_wait":
      await command(target, "wait", args);
      return withPage(target, t("Ditemukan.", "Found."));
    default:
      return command(target, name.replace(/^browser_/, ""), args);
  }
}
defineExpose({ exec });

async function go(raw = typed.value, target = tab.value, wait = false) {
  if (!nativeChecked.value) await nativeCheckPromise;
  const navigation = ++target.navigation;
  target.error = "";
  if (target.id === activeId.value) stopPicking();
  const text = raw.trim();
  let url: URL;
  try {
    url = new URL(/^https?:\/\//.test(text) ? text : `${/^(localhost|127\.|\[::1\]|0\.0\.0\.0)/.test(text) ? "http" : "https"}://${text}`);
  } catch {
    target.error = t("Alamat tidak valid.", "Invalid address.");
    if (wait) throw new Error(target.error);
    return;
  }

  if (nativeMode.value) {
    try {
      if (target.closing) await target.closing;
      if (disposed || !tabs.value.includes(target) || navigation !== target.navigation) {
        if (wait) throw new Error(t("Tab berubah.", "The tab changed."));
        return;
      }
      checkOverlayBlocking();
      const bounds = getViewportBounds();
      const canShow = shown.value && !overlayBlocking.value && bounds.valid && target.id === activeId.value;
      readyTabs.delete(target.id);
      pendingNavs.get(target.id)?.finish(new Error(t("Navigasi diganti.", "Navigation was replaced.")));
      target.loading = true;
      target.origin = url.origin;
      target.url = url.href;
      target.title = "";
      target.errors = emptyErrors();
      if (target.id === activeId.value) typed.value = url.href;
      const normalized = await invoke<string>("agent_browser_open", {
        tabId: target.id,
        url: url.href,
        bounds: { x: bounds.x, y: bounds.y, width: bounds.width, height: bounds.height },
        visible: canShow,
      });
      if (disposed || !tabs.value.includes(target)) {
        void invoke("agent_browser_close", { tabId: target.id }).catch(() => {});
        throw new Error(t("Tab browser ditutup.", "The browser tab was closed."));
      }
      if (navigation !== target.navigation) {
        if (wait) throw new Error(t("Navigasi diganti.", "Navigation was replaced."));
        return;
      }
      target.opened = true;
      if (target.zoom !== 1) void applyZoom(target, target.zoom);
      target.url = normalized;
      if (target.id === activeId.value && !editing.value) typed.value = normalized;
      saveTabs();
      scheduleBoundsSync();
      if (wait && !readyTabs.has(target.id)) await waitNav(target.id);
    } catch (e) {
      target.loading = false;
      if (wait) throw e;
      if (navigation === target.navigation) target.error = String(e);
    }
    return;
  }

  if (props.standalone) {
    target.error = t("WebView tidak tersedia.", "WebView unavailable.");
    if (wait) throw new Error(target.error);
    return;
  }
  // Fallback iframe proxy (untuk preview browser non-Tauri)
  try {
    const port = await invoke<number>("browser_proxy", { target: url.origin });
    if (disposed || !tabs.value.includes(target)) {
      throw new Error(t("Tab browser ditutup.", "The browser tab was closed."));
    }
    if (navigation !== target.navigation || (wait && target.id !== activeId.value)) {
      if (wait) throw new Error(t("Navigasi diganti.", "Navigation was replaced."));
      return;
    }
    if (target.id === activeId.value) {
      frame.value = null;
      readyTabs.delete(target.id);
      pendingNavs.get(target.id)?.finish(new Error(t("Navigasi diganti.", "Navigation was replaced.")));
    }
    target.origin = url.origin;
    target.url = url.href;
    target.title = "";
    target.errors = emptyErrors();
    if (target.id === activeId.value) typed.value = url.href;
    target.src = `http://localhost:${port}${url.pathname}${url.search}${url.hash}`;
    target.key++;
    saveTabs();
    if (wait) await waitNav(target.id);
  } catch (e) {
    if (wait) throw e;
    if (navigation === target.navigation) target.error = String(e);
  }
}

function togglePick(mode?: PointMode) {
  const next = mode && pointMode.value !== mode ? mode : null;
  if (!next) {
    stopPicking();
    return;
  }
  pointMode.value = next;
  syncPickerKeys();
}

function syncPickerKeys() {
  const keys = effectiveShortcutKeys("browserCancel");
  if (nativeMode.value) {
    if (tab.value.opened) {
      void invoke("agent_browser_set_pick", { tabId: tab.value.id, mode: pointMode.value, cancelKeys: keys }).catch(() => {});
      if (pointMode.value === "draw") {
        void command(tab.value, "drawShape", { shape: drawShape.value }).catch(() => {});
      }
    }
  } else {
    frame.value?.contentWindow?.postMessage({ vanta: "pick", on: !!pointMode.value, mode: pointMode.value, cancelKeys: keys }, "*");
    if (pointMode.value === "draw") {
      void command(tab.value, "drawShape", { shape: drawShape.value }).catch(() => {});
    }
  }
}
watch(() => effectiveShortcutKeys("browserCancel").join(" "), () => { if (pointMode.value) syncPickerKeys(); });
watch([pointMode, showDrawBar], () => { void nextTick(scheduleBoundsSync); });

function selectDrawShape(shape: DrawShape) {
  drawShape.value = shape;
  if (pointMode.value !== "draw") {
    pointMode.value = "draw";
    syncPickerKeys();
    return;
  }
  if (tabHasPage(tab.value)) {
    void command(tab.value, "drawShape", { shape }).catch(() => {});
  }
}

async function undoDrawing() {
  if (!tabHasPage(tab.value) || drawCount.value <= 0) return;
  try {
    const res = (await command(tab.value, "drawUndo", {})) as { count?: number };
    if (typeof res?.count === "number") drawCount.value = res.count;
  } catch {}
}

async function clearDrawing() {
  if (!tabHasPage(tab.value) || drawCount.value <= 0) return;
  try {
    await command(tab.value, "drawClear", {});
    drawCount.value = 0;
  } catch {}
}

async function captureCroppedImage(
  target: Tab,
  rect: NonNullable<BrowserPick["rect"]>,
  viewport: { width?: number; height?: number } | undefined,
  includeCanvas: boolean,
): Promise<string> {
  const bounds = getViewportBounds();
  const vw = typeof viewport?.width === "number" && viewport.width > 0 ? viewport.width : bounds.width;
  const vh = typeof viewport?.height === "number" && viewport.height > 0 ? viewport.height : bounds.height;
  if (nativeMode.value) {
    try {
      const nativeImg = await invoke<string | null>("agent_browser_crop_screenshot", {
        tabId: target.id,
        rect,
        viewportWidth: vw,
        viewportHeight: vh,
      });
      if (nativeImg) return nativeImg;
    } catch {}
  }
  try {
    const fallback = (await command(target, "captureRect", { rect, pad: 0, includeCanvas })) as { image?: string };
    return typeof fallback?.image === "string" ? fallback.image : "";
  } catch {
    return "";
  }
}

async function commitDrawing() {
  const target = tab.value;
  if (sendingDraw.value || drawCount.value <= 0 || !tabHasPage(target)) return;
  sendingDraw.value = true;
  try {
    const res = (await command(target, "drawCommit", {
      includeImage: !nativeMode.value,
      pad: 20,
    })) as Record<string, unknown>;
    const rect = res.rect && typeof res.rect === "object" ? (res.rect as NonNullable<BrowserPick["rect"]>) : undefined;
    const viewport = res.viewport && typeof res.viewport === "object" ? (res.viewport as { width?: number; height?: number }) : undefined;
    let image = typeof res.image === "string" && res.image ? res.image : "";
    if (!image && rect) {
      image = await captureCroppedImage(target, rect, viewport, true);
    }
    const url = typeof res.url === "string" && res.url ? res.url : (target.origin + String(res.path ?? ""));
    const shapes = Array.isArray(res.shapes) ? res.shapes.filter((s): s is string => typeof s === "string") : [];
    const baseText = String(res.text ?? "");
    const shapeSuffix = shapes.length ? `[shapes: ${shapes.join(", ")}]` : "";
    lastPick.value = {
      url,
      selector: String(res.selector ?? ""),
      tag: String(res.tag ?? ""),
      text: [shapeSuffix, baseText].filter(Boolean).join(" ").trim(),
      html: String(res.html ?? ""),
      styles: String(res.styles ?? ""),
      image: image || undefined,
      kind: "draw",
      rect,
    };
    emit("pick", lastPick.value);
    stopPicking();
  } catch (e) {
    target.error = String(e);
  } finally {
    sendingDraw.value = false;
  }
}

function pickerKey(event: KeyboardEvent) {
  if (!pointMode.value || !matchesShortcut("browserCancel", event)) return;
  event.preventDefault();
  stopPicking();
}

async function handlePickPayload(from: Tab, d: Record<string, unknown>) {
  if (!props.visible || from.id !== activeId.value || !pointMode.value) return;
  if (d.erased) return;
  const mode = pointMode.value;
  const kind = d.kind === "region" || d.kind === "draw" ? d.kind : "select";
  if (mode === "select") pointMode.value = null;
  const url = typeof d.url === "string" && d.url ? d.url : (from.origin + String(d.path ?? ""));
  const rect = d.rect && typeof d.rect === "object" ? (d.rect as NonNullable<BrowserPick["rect"]>) : undefined;
  const viewport = d.viewport && typeof d.viewport === "object" ? (d.viewport as { width?: number; height?: number }) : undefined;
  let image = typeof d.image === "string" && d.image ? d.image : "";
  if (kind === "region" && !image && rect && nativeMode.value) {
    image = await captureCroppedImage(from, rect, viewport, false);
  }
  if (disposed || from.id !== activeId.value) return;
  lastPick.value = {
    url,
    selector: String(d.selector ?? ""),
    tag: String(d.tag ?? ""),
    text: String(d.text ?? ""),
    html: String(d.html ?? ""),
    styles: String(d.styles ?? ""),
    image: image || undefined,
    kind,
    rect,
  };
  if (mode !== "erase") emit("pick", lastPick.value);
}

function onMessage(e: MessageEvent) {
  if (nativeMode.value || e.data?.vanta !== true) return;
  const from = tab.value;
  if (!e.source || frame.value?.contentWindow !== e.source) return;
  const d = e.data;
  if (d.type === "nav") {
    const previousUrl = from.url;
    from.url = from.origin + d.path;
    from.title = d.title ?? "";
    if (!editing.value) typed.value = from.url;
    readyTabs.add(from.id);
    pendingNavs.get(from.id)?.finish();
    if (from.url !== previousUrl) saveTabs();
  } else if (d.type === "result") {
    const call = calls.get(d.id);
    if (call?.win === e.source) call.finish(d.ok, d.result);
  } else if (d.type === "pick") {
    void handlePickPayload(from, d);
  } else if (d.type === "draw-state" && from.id === activeId.value) {
    drawCount.value = Math.max(0, Number(d.count ?? 0));
  } else if (d.type === "cancel" && from.id === activeId.value) {
    pointMode.value = null;
    drawCount.value = 0;
  }
}

let unlistenNative: (() => void) | null = null;
let overlayObserver: MutationObserver | null = null;
let pollTimer: ReturnType<typeof setInterval> | null = null;
let draining = false;

async function pollNativeState() {
  if (!nativeMode.value || disposed || draining || !shown.value) return;
  const current = tab.value;
  if (!current.opened) return;
  draining = true;
  try {
    const res = await invoke<{
      url?: string;
      title?: string;
      errors?: ErrorSummary;
      events?: Array<Record<string, unknown>>;
    }>("agent_browser_drain_events", { tabId: current.id });
    if (disposed || !current.opened || current.id !== activeId.value) return;
    if (res?.url && res.url !== "about:blank" && res.url !== current.url) {
      current.url = res.url;
      if (!editing.value) typed.value = res.url;
      saveTabs();
    }
    if (typeof res?.title === "string" && res.title) current.title = res.title;
    if (res?.errors) current.errors = res.errors;
    for (const ev of res?.events ?? []) {
      if (ev.type === "pick") await handlePickPayload(current, ev);
      else if (ev.type === "zoom") stepZoom(current, Number(ev.dir ?? 0));
      else if (ev.type === "draw-state") drawCount.value = Math.max(0, Number(ev.count ?? 0));
      else if (ev.type === "cancel") {
        pointMode.value = null;
        drawCount.value = 0;
      }
    }
  } catch {
    // Halaman mungkin sedang navigasi lintas-origin; abaikan sampai selesai memuat.
  } finally {
    draining = false;
  }
}

function restartPollTimer() {
  if (pollTimer) {
    clearInterval(pollTimer);
    pollTimer = null;
  }
  if (!nativeMode.value || !shown.value || !tab.value.opened) return;
  // Saat mode pointing aktif, drain cepat (100ms); saat idle, cek ringkas tiap 1.5s untuk SPA URL & badge error.
  pollTimer = setInterval(() => { void pollNativeState(); }, pointMode.value ? 100 : 1500);
}
watch([nativeMode, shown, () => tab.value.opened, pointMode], restartPollTimer);

let resolveNativeCheck!: () => void;
const nativeCheckPromise = new Promise<void>((r) => { resolveNativeCheck = r; });

onMounted(async () => {
  window.addEventListener("message", onMessage);
  window.addEventListener("pointerup", stopDrag);
  window.addEventListener("resize", scheduleBoundsSync);

  try {
    nativeMode.value = await invoke<boolean>("agent_browser_available");
  } catch {
    nativeMode.value = false;
  }
  if (nativeMode.value && !disposed) {
    overlayObserver = new MutationObserver(() => {
      checkOverlayBlocking();
      if (overlayBlocking.value || document.querySelector(OVERLAY_SELECTOR)) {
        scheduleOverlayRecheck();
      }
    });
    overlayObserver.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["class", "style", "data-state", "data-vanta-overlay", "aria-hidden", "hidden"] });
    const unlisten = await listen<{ tabId: string; type: string; event?: string; url?: string; title?: string }>("agent-browser-event", ({ payload }) => {
      const target = tabs.value.find((x) => x.id === payload.tabId);
      if (!target || target.closing || (!target.opened && !target.loading)) return;
      if (payload.type === "load") {
        if (payload.event === "started") {
          target.loading = true;
          target.error = "";
          readyTabs.delete(target.id);
        } else if (payload.event === "finished") {
          target.loading = false;
          readyTabs.add(target.id);
          if (payload.url && payload.url !== "about:blank") {
            const changed = target.url !== payload.url;
            target.url = payload.url;
            if (target.id === activeId.value && !editing.value) typed.value = payload.url;
            if (changed) saveTabs();
          }
          pendingNavs.get(target.id)?.finish();
          if (target.id === activeId.value && pointMode.value) syncPickerKeys();
        }
      } else if (payload.type === "title") {
        target.title = payload.title ?? "";
      } else if (payload.type === "new-tab" && payload.url) {
        addTab(payload.url);
      }
    }).catch(() => null);
    if (disposed) unlisten?.();
    else unlistenNative = unlisten;
  }

  nativeChecked.value = true;
  resolveNativeCheck();
  if (!disposed) restoreTab();
});

onBeforeUnmount(() => {
  disposed = true;
  window.removeEventListener("message", onMessage);
  window.removeEventListener("pointerup", stopDrag);
  window.removeEventListener("resize", scheduleBoundsSync);
  overlayObserver?.disconnect();
  overlayObserver = null;
  if (overlayRecheckRaf) {
    cancelAnimationFrame(overlayRecheckRaf);
    overlayRecheckRaf = 0;
  }
  if (settleSyncTimer) {
    clearTimeout(settleSyncTimer);
    settleSyncTimer = null;
  }
  if (pollTimer) clearInterval(pollTimer);
  unlistenNative?.();
  for (const target of tabs.value) {
    stopWaiting(target.id);
    if (nativeMode.value && target.opened) {
      void invoke("agent_browser_close", { tabId: target.id }).catch(() => {});
    }
  }
});
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-col bg-card" @keydown="pickerKey">
    <Teleport to="#browser-titlebar" :disabled="!standalone">
    <div class="flex min-w-0 items-center gap-0.5 px-1.5" :class="standalone ? 'h-full flex-1' : 'border-b'">
      <AppTooltip
        v-if="chatHidden"
        :text="chatStatus === 'ask' ? t('Chat agent · Butuh izin', 'Agent chat · Needs approval') : chatStatus === 'work' ? t('Chat agent · Bekerja…', 'Agent chat · Working…') : t('Buka chat agent', 'Open the agent chat')"
      >
        <Button
          type="button"
          size="icon-xs"
          variant="ghost"
          class="relative my-1 size-7 shrink-0"
          :aria-label="t('Buka chat agent', 'Open the agent chat')"
          @click="emit('showChat')"
        >
          <MessageSquare class="size-4" />
          <span v-if="chatStatus" class="absolute top-1 right-1 flex size-2">
            <span class="absolute inline-flex size-full animate-ping rounded-full opacity-75" :class="chatStatus === 'ask' ? 'bg-warning' : 'bg-primary'" />
            <span class="relative inline-flex size-2 rounded-full" :class="chatStatus === 'ask' ? 'bg-warning' : 'bg-primary'" />
          </span>
        </Button>
      </AppTooltip>
      <AppTooltip v-if="canLeft || canRight" :text="t('Tab sebelumnya', 'Previous tabs')">
        <Button variant="ghost" size="icon-sm" class="my-1 size-7 shrink-0" :disabled="!canLeft" :aria-label="t('Tab sebelumnya', 'Previous tabs')" @click="scrollTabs(-1)">
          <ChevronLeft />
        </Button>
      </AppTooltip>
      <div ref="strip" class="flex min-w-0 items-end gap-0.5 self-end overflow-x-hidden pt-1" role="tablist" :aria-label="t('Tab browser', 'Browser tabs')" @scroll="updateArrows">
        <ContextActions v-for="x in tabs" :key="x.id" :items="() => tabMenu(x)">
          <div
            data-window-no-drag
            class="group flex max-w-48 min-w-0 shrink-0 touch-none items-center rounded-t-md select-none"
            :class="[x.id === activeId ? 'bg-accent text-accent-foreground' : 'text-muted-foreground hover:bg-accent/50', dragId === x.id && 'opacity-60', dragId && 'cursor-grabbing']"
            @pointerdown.left="dragId = x.id"
            @pointerenter="dragOver(x.id)"
          >
            <AppTooltip :text="x.url" content-class="max-w-sm truncate whitespace-nowrap">
              <Button
                variant="ghost"
                size="sm"
                role="tab"
                class="h-8 min-w-0 flex-1 justify-start gap-1.5 rounded-none rounded-tl-md px-2 text-xs font-normal hover:bg-transparent dark:hover:bg-transparent"
                :aria-selected="x.id === activeId"
                @click="selectTab(x.id)"
                @auxclick.prevent="$event.button === 1 && closeTab(x.id)"
              >
                <LoaderCircle v-if="x.loading" class="size-3.5 shrink-0 animate-spin" />
                <Globe v-else class="size-3.5 shrink-0" />
                <span class="truncate">{{ tabLabel(x) }}</span>
              </Button>
            </AppTooltip>
            <AppTooltip :text="t('Tutup tab', 'Close tab')">
              <Button
                variant="ghost"
                size="icon-sm"
                class="mr-0.5 size-5 shrink-0 opacity-60 hover:opacity-100"
                :aria-label="t('Tutup tab', 'Close tab')"
                @click="closeTab(x.id)"
              >
                <X class="size-3" />
              </Button>
            </AppTooltip>
          </div>
        </ContextActions>
      </div>
      <AppTooltip v-if="canLeft || canRight" :text="t('Tab berikutnya', 'Next tabs')">
        <Button variant="ghost" size="icon-sm" class="my-1 size-7 shrink-0" :disabled="!canRight" :aria-label="t('Tab berikutnya', 'Next tabs')" @click="scrollTabs(1)">
          <ChevronRight />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Tab baru', 'New tab')">
        <Button variant="ghost" size="icon-sm" class="my-1 size-7 shrink-0" :aria-label="t('Tab baru', 'New tab')" @click="addTab()">
          <Plus />
        </Button>
      </AppTooltip>
      <div v-if="!proxy" data-window-no-drag class="my-0.5 ml-auto flex shrink-0 items-center gap-0.5 rounded-lg bg-muted p-0.5 text-muted-foreground" role="group" :aria-label="t('Mode pointing', 'Pointing mode')">
        <AppTooltip :text="pointMode === 'select' ? withShortcut(t('Batalkan pilih elemen', 'Cancel picking'), 'browserCancel') : t('Pilih elemen untuk dikirim ke agent', 'Pick an element to send to the agent')">
          <Button type="button" size="icon-xs" :variant="pointMode === 'select' ? 'default' : 'ghost'" class="size-7" :disabled="!tabHasPage(tab)" :aria-pressed="pointMode === 'select'" :aria-label="t('Pilih elemen', 'Pick element')" @click="togglePick('select')"><MousePointer2 class="size-4" /></Button>
        </AppTooltip>
        <AppTooltip :text="pointMode === 'region' ? withShortcut(t('Batalkan pilih wilayah', 'Cancel region picking'), 'browserCancel') : t('Seret kotak untuk menandai wilayah', 'Drag a box to mark a region')">
          <Button type="button" size="icon-xs" :variant="pointMode === 'region' ? 'default' : 'ghost'" class="size-7" :disabled="!tabHasPage(tab)" :aria-pressed="pointMode === 'region'" :aria-label="t('Pilih wilayah', 'Pick region')" @click="togglePick('region')"><SquareDashed class="size-4" /></Button>
        </AppTooltip>
        <AppTooltip :text="pointMode === 'draw' ? withShortcut(t('Batalkan gambar', 'Cancel drawing'), 'browserCancel') : t('Gambar anotasi (bebas, panah, kotak, lingkaran, garis) lalu kirim ke chat', 'Draw annotations (freehand, arrow, box, circle, line) then send to chat')">
          <Button type="button" size="icon-xs" :variant="pointMode === 'draw' ? 'default' : 'ghost'" class="size-7" :disabled="!tabHasPage(tab)" :aria-pressed="pointMode === 'draw'" :aria-label="t('Gambar di halaman', 'Draw on the page')" @click="togglePick('draw')"><PenLine class="size-4" /></Button>
        </AppTooltip>
        <AppTooltip :text="pointMode === 'erase' ? withShortcut(t('Selesai menghapus anotasi', 'Done erasing annotations'), 'browserCancel') : t('Hapus coretan/wilayah yang sudah dibuat', 'Erase strokes/regions already drawn')">
          <Button type="button" size="icon-xs" :variant="pointMode === 'erase' ? 'default' : 'ghost'" class="size-7" :disabled="!tabHasPage(tab)" :aria-pressed="pointMode === 'erase'" :aria-label="t('Hapus anotasi', 'Erase annotations')" @click="togglePick('erase')"><Eraser class="size-4" /></Button>
        </AppTooltip>
      </div>
    </div>
    </Teleport>

    <form class="flex items-center gap-1 border-b px-2 py-1.5" @submit.prevent="go()">
      <AppTooltip :text="t('Kembali', 'Back')">
        <Button type="button" size="icon-sm" variant="ghost" :disabled="!tabHasPage(tab)" :aria-label="t('Kembali', 'Back')" @click="navHistory(-1)">
          <ArrowLeft />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Maju', 'Forward')">
        <Button type="button" size="icon-sm" variant="ghost" :disabled="!tabHasPage(tab)" :aria-label="t('Maju', 'Forward')" @click="navHistory(1)">
          <ArrowRight />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Muat ulang', 'Reload')">
        <Button type="button" size="icon-sm" variant="ghost" :disabled="!tabHasPage(tab)" :aria-label="t('Muat ulang', 'Reload')" @click="reload(tab)">
          <RotateCw :class="tab.loading && 'animate-spin'" />
        </Button>
      </AppTooltip>
      <Input
        ref="input"
        v-model="typed"
        class="h-8 min-w-0 flex-1 font-mono text-xs"
        spellcheck="false"
        :placeholder="proxy ? 'https://example.com' : 'http://localhost:5173 · example.com'"
        :aria-label="t('Alamat', 'Address')"
        @focus="editing = true"
        @blur="editing = false"
      />

      <DropdownMenu>
        <AppTooltip :text="viewportLabel">
          <DropdownMenuTrigger as-child>
            <Button
              type="button"
              size="sm"
              :variant="viewportPreset === 'fit' ? 'ghost' : 'secondary'"
              class="gap-1 px-2"
              :aria-label="viewportLabel"
            >
              <component :is="currentDevice?.icon ?? Scaling" />
              <ChevronDown class="size-3" />
            </Button>
          </DropdownMenuTrigger>
        </AppTooltip>
        <DropdownMenuContent align="end" class="w-48">
          <DropdownMenuRadioGroup :model-value="viewportPreset" :aria-label="t('Ukuran layar', 'Viewport')">
            <DropdownMenuRadioItem
              v-for="device in viewportChoices"
              :key="device.id"
              :value="device.id"
              @select="setViewportPreset(device.id)"
            >
              <component :is="device.icon" />
              {{ device.label }}
              <span class="ml-auto text-xs text-muted-foreground">{{ device.width }}</span>
            </DropdownMenuRadioItem>
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>

      <div v-if="nativeMode" class="flex items-center">
        <AppTooltip :text="t('Perkecil', 'Zoom out')">
          <Button type="button" variant="ghost" size="icon-sm" :disabled="!tabHasPage(tab) || tab.zoom <= ZOOM_MIN" :aria-label="t('Perkecil', 'Zoom out')" @click="stepZoom(tab, -1)"><Minus /></Button>
        </AppTooltip>
        <AppTooltip :text="t('Kembali ke 100%', 'Reset to 100%')">
          <Button type="button" variant="ghost" size="xs" class="min-w-11 tabular-nums" :disabled="!tabHasPage(tab)" @click="stepZoom(tab, 0)">{{ Math.round(tab.zoom * 100) }}%</Button>
        </AppTooltip>
        <AppTooltip :text="t('Perbesar', 'Zoom in')">
          <Button type="button" variant="ghost" size="icon-sm" :disabled="!tabHasPage(tab) || tab.zoom >= ZOOM_MAX" :aria-label="t('Perbesar', 'Zoom in')" @click="stepZoom(tab, 1)"><Plus /></Button>
        </AppTooltip>
      </div>

      <AppTooltip v-if="nativeMode && !proxy" :text="devtoolsLabel">
        <Button
          type="button"
          size="icon-sm"
          :variant="tab.devtoolsOpen ? 'secondary' : 'ghost'"
          class="relative aria-pressed:text-primary"
          :disabled="!tabHasPage(tab)"
          :aria-pressed="tab.devtoolsOpen"
          :aria-label="devtoolsLabel"
          @click="toggleDevtools"
        >
          <SquareTerminal />
          <Badge
            v-if="activeErrorCount"
            aria-hidden="true"
            variant="destructive"
            class="pointer-events-none absolute -top-1 -right-1 h-4 min-w-4 px-0.5 py-0 text-[10px] tabular-nums"
          >{{ activeErrorCount > 99 ? '99+' : activeErrorCount }}</Badge>
        </Button>
      </AppTooltip>

      <AppTooltip v-else-if="activeErrorCount" :text="errorLabel">
        <Badge variant="destructive" role="status" :aria-label="errorLabel">{{ activeErrorCount }}</Badge>
      </AppTooltip>

      <div
        v-if="!standalone"
        role="group"
        :aria-label="t('Tampilan dan jendela browser', 'Browser layout and window')"
        class="flex shrink-0 items-center border-l pl-1 text-muted-foreground"
      >
        <AppTooltip v-if="nativeMode" :text="t('Pisahkan ke jendela baru (tab dimuat ulang)', 'Detach to a new window (reloads tabs)')">
          <Button type="button" size="icon-sm" variant="ghost" :aria-label="t('Pisahkan jendela', 'Detach window')" @click="emit('detach')">
            <Copy />
          </Button>
        </AppTooltip>
        <AppTooltip :text="full ? t('Kembali ke tampilan terbagi', 'Back to split view') : t('Perlebar panel browser', 'Expand browser to full width')">
          <Button
            type="button"
            size="icon-sm"
            variant="ghost"
            :aria-label="full ? t('Kembali ke tampilan terbagi', 'Back to split view') : t('Perlebar panel browser', 'Expand browser to full width')"
            @click="emit('toggleFull')"
          >
            <Columns2 v-if="full" /><Maximize v-else />
          </Button>
        </AppTooltip>
        <AppTooltip :text="t('Tutup browser', 'Close browser')">
          <Button type="button" size="icon-sm" variant="ghost" class="hover:bg-destructive/10 hover:text-destructive dark:hover:bg-destructive/15" :aria-label="t('Tutup browser', 'Close browser')" @click="emit('close')">
            <X />
          </Button>
        </AppTooltip>
      </div>
    </form>

    <p v-if="tab.error" role="alert" class="border-b px-3 py-2 text-xs text-destructive">{{ tab.error }}</p>

    <!-- Bilah kontrol mode gambar (di alur flex agar tidak tertutup native child WebView). -->
    <div
      v-if="showDrawBar"
      class="flex flex-wrap items-center gap-1 border-b bg-accent/80 px-2 py-1 text-xs text-accent-foreground"
    >
      <div class="flex items-center gap-0.5" role="group" :aria-label="t('Bentuk anotasi', 'Annotation shapes')">
        <AppTooltip v-for="opt in drawShapeOptions" :key="opt.id" :text="opt.label">
          <Button
            type="button"
            size="icon-xs"
            :variant="pointMode === 'draw' && drawShape === opt.id ? 'default' : 'ghost'"
            class="size-6"
            :aria-pressed="pointMode === 'draw' && drawShape === opt.id"
            :aria-label="opt.label"
            @click="selectDrawShape(opt.id)"
          >
            <component :is="opt.icon" class="size-3.5" />
          </Button>
        </AppTooltip>
      </div>
      <div class="mx-0.5 h-4 w-px bg-border" />
      <AppTooltip :text="t('Urungkan coretan terakhir', 'Undo last shape')">
        <Button type="button" size="icon-xs" variant="ghost" class="size-6" :disabled="drawCount === 0 || sendingDraw" :aria-label="t('Urungkan', 'Undo')" @click="undoDrawing">
          <Undo2 class="size-3.5" />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Hapus semua coretan', 'Clear all drawings')">
        <Button type="button" size="icon-xs" variant="ghost" class="size-6" :disabled="drawCount === 0 || sendingDraw" :aria-label="t('Bersihkan', 'Clear')" @click="clearDrawing">
          <Trash2 class="size-3.5" />
        </Button>
      </AppTooltip>
      <span class="hidden text-[11px] text-muted-foreground sm:inline">
        {{ pointMode === 'erase'
          ? t('Klik bentuk untuk menghapusnya', 'Click a shape to erase it')
          : t('Gambar di halaman, lalu kirim ke chat (Shift: lurus/simetris)', 'Draw on page, then send to chat (Shift: snap/square)') }}
      </span>
      <div class="ml-auto flex items-center gap-1">
        <Button
          type="button"
          size="xs"
          class="h-6 gap-1 px-2 text-xs"
          :disabled="drawCount === 0 || sendingDraw"
          @click="commitDrawing"
        >
          <LoaderCircle v-if="sendingDraw" class="size-3 animate-spin" />
          <Send v-else class="size-3" />
          <span>{{ t('Kirim ke chat', 'Send to chat') }}{{ drawCount > 0 ? ` (${drawCount})` : '' }}</span>
        </Button>
        <Button type="button" size="xs" variant="ghost" class="h-6 px-1.5 text-xs" @click="stopPicking">
          {{ t('Batal', 'Cancel') }}
        </Button>
      </div>
    </div>

    <!-- Petunjuk mode pointing ditempatkan di alur flex (tidak tumpang tindih dengan native child WebView). -->
    <p v-else-if="picking" class="border-b bg-accent px-3 py-1.5 text-center text-xs text-accent-foreground">
      {{ pointMode === 'region'
        ? t("Seret kotak di halaman untuk memotong dan mengirim wilayah ke agent. Esc untuk batal.", "Drag a box on the page to crop and send a region to the agent. Esc to cancel.")
        : pointMode === 'erase'
          ? t("Klik coretan atau kotak wilayah untuk menghapusnya dari halaman. Esc untuk selesai.", "Click a stroke or region box to erase it from the page. Esc to finish.")
          : t("Klik elemen di halaman untuk dikirim ke agent. Esc untuk batal.", "Click an element on the page to send it to the agent. Esc to cancel.") }}
    </p>

    <div
      v-if="viewportPreset !== 'fit' && tabHasPage(tab)"
      class="flex items-center justify-center gap-2 border-b bg-muted/40 px-3 py-1 font-mono text-[11px] text-muted-foreground"
    >
      <span>{{ viewportPreset === 'tablet' ? 'Tablet' : viewportPreset === 'mobile' ? 'Mobile' : 'Custom' }}</span>
      <span v-if="measuredViewport.width">{{ measuredViewport.width }} × {{ measuredViewport.height }}px</span>
    </div>

    <div
      ref="viewportHost"
      class="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden"
      :class="viewportPreset !== 'fit' && tabHasPage(tab) ? 'bg-muted/50 p-2' : 'bg-card'"
    >
      <div
        v-show="tabHasPage(tab)"
        ref="viewportBox"
        :data-native-browser-viewport="nativeMode && visible && tabHasPage(tab) && !overlayBlocking ? '' : undefined"
        class="relative flex min-h-0 overflow-hidden"
        :class="[viewportPreset !== 'fit' && 'rounded-md border shadow-sm', nativeMode && overlayBlocking ? 'bg-card' : 'bg-white']"
        :style="viewportBoxStyle"
      >
        <iframe
          v-if="!nativeMode && tab.src"
          :key="tab.id + ':' + tab.key"
          ref="frame"
          :src="tab.src"
          class="min-h-0 h-full w-full flex-1 bg-white"
          :title="tabLabel(tab)"
        />
        <div
          v-else-if="nativeMode && overlayBlocking"
          class="m-auto flex flex-col items-center gap-2 p-6 text-center text-xs text-muted-foreground"
        >
          <Globe class="size-6 opacity-60" />
          <span>{{ tabLabel(tab) }}</span>
        </div>
      </div>

      <div v-if="!tabHasPage(tab)" class="m-auto flex max-w-xs flex-col items-center gap-2 p-6 text-center text-sm text-muted-foreground">
        <Globe class="size-8" />
        {{ proxy ? t("Masukkan alamat situs publik HTTP atau HTTPS.", "Enter a public HTTP or HTTPS address.") : t("Buka frontend lokal (mis. http://localhost:5173) atau situs internet, lalu pilih elemen untuk ditunjuk ke agent.", "Open a local frontend (e.g. http://localhost:5173) or an internet site, then pick elements to point the agent at.") }}
      </div>
    </div>
  </div>
</template>
