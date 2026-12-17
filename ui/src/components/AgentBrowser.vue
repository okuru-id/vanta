<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useResizeObserver } from "@vueuse/core";
import { invoke } from "@tauri-apps/api/core";
import { ArrowLeft, ArrowRight, ChevronLeft, ChevronRight, Copy, CopyPlus, CornerDownLeft, CornerDownRight, Eraser, Globe, Maximize2, Minimize2, MousePointer2, PenLine, Plus, RotateCw, SquareDashed, X } from "@lucide/vue";
import ContextActions from "@/components/ContextActions.vue";
import type { MenuEntry } from "@/lib/context-menu";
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
const props = defineProps<{ full?: boolean; visible: boolean }>();
const savedTabs = defineModel<BrowserTabs>({ required: true });
const emit = defineEmits<{ pick: [pick: BrowserPick]; close: []; toggleFull: [] }>();

interface Tab { id: string; url: string; title: string; origin: string; src: string; key: number; error: string; navigation: number }

const makeTab = (url = ""): Tab => ({ id: crypto.randomUUID(), url, title: "", origin: "", src: "", key: 0, error: "", navigation: 0 });
const tabs = ref<Tab[]>((savedTabs.value.urls.length ? savedTabs.value.urls : [""]).map(makeTab));
const activeId = ref((tabs.value[savedTabs.value.active] ?? tabs.value[0]).id);
const tab = computed(() => tabs.value.find((x) => x.id === activeId.value) ?? tabs.value[0]);
function saveTabs() {
  savedTabs.value = {
    urls: tabs.value.map(x => x.url),
    active: tabs.value.findIndex(x => x.id === activeId.value),
  };
}
const typed = ref(tab.value.url);
/** Mode pointing aktif; null = tidak pointing. Erase menghapus coretan/region yang sudah dibuat di halaman. */
type PointMode = "select" | "region" | "draw" | "erase";
const pointMode = ref<PointMode | null>(null);
const picking = computed(() => pointMode.value !== null);
const frame = ref<HTMLIFrameElement | null>(null);
const input = ref<InstanceType<typeof Input> | null>(null);
const editing = ref(false);
/** Elemen terakhir yang ditunjuk user (untuk tool browser_selected). */
const lastPick = ref<BrowserPick | null>(null);
const calls = new Map<number, { tabId: string; win: Window; finish: (ok: boolean, value: unknown) => void }>();
// Hanya satu iframe terpasang. Semua tool yang menunggu halaman berbagi satu timer.
let ready = false;
let pendingNav: { promise: Promise<void>; finish: (error?: Error) => void } | undefined;
let restoring: Promise<void> | undefined;
function restoreTab() {
  const target = tab.value;
  restoring = target.url && !target.src ? go(target.url, target) : undefined;
}
function reload(target: Tab) {
  if (target.id === activeId.value) stopWaiting(target.id);
  target.key++;
}
let disposed = false;
let callId = 0;

const tabLabel = (x: Tab) => x.title || x.url.replace(/^https?:\/\//, "").replace(/\/$/, "") || t("Tab baru", "New tab");

function stopPicking() {
  if (pointMode.value) frame.value?.contentWindow?.postMessage({ vanta: "pick", on: false }, "*");
  pointMode.value = null;
}
watch(() => props.visible, (visible) => { if (!visible) stopPicking(); });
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
watch([() => tabs.value.length, activeId, () => props.visible], () => nextTick(() => {
  if (!props.visible) return;
  strip.value?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  updateArrows();
}));
function selectTab(id: string) {
  stopPicking();
  // Hanya tab aktif yang punya iframe; tab yang ditinggal dimuat ulang di alamat terakhirnya.
  const prev = tab.value;
  if (activeId.value !== id) stopWaiting(activeId.value);
  if (prev.id !== id && prev.src && prev.url) {
    const url = new URL(prev.url);
    prev.src = new URL(prev.src).origin + url.pathname + url.search + url.hash;
  }
  if (activeId.value !== id) {
    activeId.value = id;
    restoreTab();
  }
  typed.value = tab.value.url;
  saveTabs();
}
function addTab() {
  const created = makeTab();
  tabs.value.push(created);
  selectTab(created.id);
  void nextTick(() => input.value?.$el.focus());
}
function closeTab(id: string) {
  const i = tabs.value.findIndex((x) => x.id === id);
  if (i < 0) return;
  stopWaiting(id);
  tabs.value.splice(i, 1);
  if (!tabs.value.length) tabs.value.push(makeTab());
  if (id === activeId.value) selectTab(tabs.value[Math.min(i, tabs.value.length - 1)].id);
  saveTabs();
}

function duplicateTab(id: string) {
  const i = tabs.value.findIndex((x) => x.id === id);
  const created = makeTab(tabs.value[i].url);
  tabs.value.splice(i + 1, 0, created);
  selectTab(created.id);
}
/** Tutup beberapa tab sekaligus; tab aktif pindah ke tab yang tersisa. */
function closeTabs(keep: (x: Tab, i: number) => boolean) {
  for (const x of tabs.value.filter((x, i) => !keep(x, i))) closeTab(x.id);
}
function tabMenu(x: Tab): MenuEntry[] {
  const i = tabs.value.indexOf(x);
  return [
    { label: t("Tab baru", "New tab"), icon: Plus, action: addTab },
    { label: t("Duplikat", "Duplicate"), icon: CopyPlus, action: () => duplicateTab(x.id) },
    { label: t("Muat ulang", "Reload"), icon: RotateCw, disabled: !x.src, action: () => reload(x) },
    { label: t("Salin alamat", "Copy address"), icon: Copy, disabled: !x.url, action: () => navigator.clipboard.writeText(x.url) },
    "-",
    { label: t("Tutup tab", "Close tab"), icon: X, action: () => closeTab(x.id) },
    { label: t("Tutup tab lain", "Close other tabs"), disabled: tabs.value.length < 2, action: () => closeTabs((y) => y.id === x.id) },
    { label: t("Tutup tab di kanan", "Close tabs to the right"), icon: CornerDownRight, disabled: i === tabs.value.length - 1, action: () => closeTabs((_, j) => j <= i) },
    { label: t("Tutup semua tab", "Close all tabs"), destructive: true, action: () => closeTabs(() => false) },
  ];
}
/** Geser tab: tahan lalu arahkan ke posisi tab lain. */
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
  if (tabId === activeId.value) {
    frame.value = null;
    ready = false;
    pendingNav?.finish(new Error(message));
  }
  for (const call of calls.values()) {
    if (call.tabId === tabId) call.finish(false, message);
  }
}
/** Tunggu laporan navigasi dari skrip di iframe aktif. */
function waitNav() {
  if (pendingNav) return pendingNav.promise;
  let finish!: (error?: Error) => void;
  const promise = new Promise<void>((resolve, reject) => {
    finish = (error) => {
      clearTimeout(timer);
      pendingNav = undefined;
      if (error) reject(error);
      else resolve();
    };
    const timer = setTimeout(() => finish(new Error(t("Halaman tidak menjawab.", "The page did not respond."))), 15000);
  });
  pendingNav = { promise, finish };
  return promise;
}
/** Kirim perintah ke skrip di halaman tab aktif (browser_picker.js) dan tunggu jawabannya. */
function command(target: Tab, name: string, args: unknown) {
  const win = target.id === activeId.value && frame.value?.contentWindow;
  if (!win) return Promise.reject(new Error(t("Belum ada halaman yang terbuka di browser Vanta.", "No page is open in the Vanta browser.")));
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
  const target = tab.value;
  if (name !== "browser_navigate" && name !== "browser_selected") {
    const restore = restoring;
    await restore;
    if (disposed || target !== tab.value || restore !== restoring) throw new Error(t("Tab berubah.", "The tab changed."));
    if (target.src && !ready && name !== "browser_reload") await waitNav();
  }
  const status = () => ({ url: target.url, title: target.title });
  switch (name) {
    case "browser_navigate": {
      await go(String(args.url ?? ""), target, true);
      return status();
    }
    case "browser_status":
      return target.src ? status() : t("Browser terbuka tanpa halaman.", "The browser is open without a page.");
    case "browser_reload": {
      if (!target.src) throw new Error(t("Belum ada halaman yang terbuka.", "No page is open."));
      reload(target);
      await waitNav();
      return status();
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
    case "browser_snapshot": {
      const snap = (await command(target, "snapshot", {})) as { url: string };
      return { ...snap, url: target.url };
    }
    default:
      return command(target, name.replace(/^browser_/, ""), args);
  }
}
defineExpose({ exec });

/** Halaman dibuka lewat proxy lokal (browser.rs) yang menyisipkan skrip pemilih elemen. Alamat
 *  lokal maupun situs internet (http/https). */
async function go(raw = typed.value, target = tab.value, wait = false) {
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
      ready = false;
      pendingNav?.finish(new Error(t("Navigasi diganti.", "Navigation was replaced.")));
    }
    target.origin = url.origin;
    target.url = url.href;
    target.title = "";
    if (target.id === activeId.value) typed.value = url.href;
    target.src = `http://localhost:${port}${url.pathname}${url.search}${url.hash}`;
    target.key++;
    saveTabs();
    if (wait) await waitNav();
  } catch (e) {
    if (wait) throw e;
    if (navigation === target.navigation) target.error = String(e);
  }
}

function togglePick(mode?: PointMode) {
  const next = mode && pointMode.value !== mode ? mode : null;
  pointMode.value = next;
  syncPickerKeys();
}

function syncPickerKeys() {
  frame.value?.contentWindow?.postMessage({ vanta: "pick", on: !!pointMode.value, mode: pointMode.value, cancelKeys: effectiveShortcutKeys("browserCancel") }, "*");
}
watch(() => effectiveShortcutKeys("browserCancel").join(" "), () => { if (pointMode.value) syncPickerKeys(); });

function pickerKey(event: KeyboardEvent) {
  if (!pointMode.value || !matchesShortcut("browserCancel", event)) return;
  event.preventDefault();
  stopPicking();
}

function onMessage(e: MessageEvent) {
  if (e.data?.vanta !== true) return;
  const from = tab.value;
  if (!e.source || frame.value?.contentWindow !== e.source) return;
  const d = e.data;
  if (d.type === "nav") {
    const previousUrl = from.url;
    from.url = from.origin + d.path;
    from.title = d.title ?? "";
    if (!editing.value) typed.value = from.url;
    ready = true;
    pendingNav?.finish();
    if (from.url !== previousUrl) saveTabs();
  } else if (d.type === "result") {
    const call = calls.get(d.id);
    if (call?.win === e.source) call.finish(d.ok, d.result);
  } else if (d.type === "pick" && props.visible && from.id === activeId.value && pointMode.value) {
    const mode = pointMode.value;
    const kind = (d.kind === "region" || d.kind === "draw") ? d.kind : "select";
    // Select selesai sekali klik; region/draw tetap aktif agar bisa menggambar lagi atau erase.
    if (mode === "select") pointMode.value = null;
    lastPick.value = {
      url: from.origin + d.path,
      selector: d.selector,
      tag: d.tag,
      text: d.text,
      html: d.html,
      styles: d.styles,
      image: d.image || undefined,
      kind,
      rect: d.rect && typeof d.rect === "object" ? d.rect : undefined,
    };
    if (mode !== "erase") emit("pick", lastPick.value);
  } else if (d.type === "cancel" && from.id === activeId.value) pointMode.value = null;
}
onMounted(() => {
  window.addEventListener("message", onMessage);
  window.addEventListener("pointerup", stopDrag);
  restoreTab();
});
onBeforeUnmount(() => {
  disposed = true;
  window.removeEventListener("message", onMessage);
  window.removeEventListener("pointerup", stopDrag);
  for (const target of tabs.value) stopWaiting(target.id);
});
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-col bg-card" @keydown="pickerKey">
    <div class="flex items-center gap-0.5 border-b px-1.5 pt-1">
      <AppTooltip v-if="canLeft || canRight" :text="t('Tab sebelumnya', 'Previous tabs')">
        <Button variant="ghost" size="icon-sm" class="size-7 shrink-0" :disabled="!canLeft" :aria-label="t('Tab sebelumnya', 'Previous tabs')" @click="scrollTabs(-1)">
          <ChevronLeft />
        </Button>
      </AppTooltip>
      <div ref="strip" class="flex min-w-0 items-center gap-0.5 overflow-x-hidden" role="tablist" :aria-label="t('Tab browser', 'Browser tabs')" @scroll="updateArrows">
      <ContextActions v-for="x in tabs" :key="x.id" :items="() => tabMenu(x)">
      <div
        class="group flex max-w-48 min-w-0 shrink-0 touch-none items-center rounded-t-md select-none"
        :class="[x.id === activeId ? 'bg-accent text-accent-foreground' : 'text-muted-foreground hover:bg-accent/50', dragId === x.id && 'opacity-60', dragId && 'cursor-grabbing']"
        @pointerdown.left="dragId = x.id"
        @pointerenter="dragOver(x.id)"
      >
        <AppTooltip :text="x.url">
          <Button
            variant="ghost"
            size="sm"
            role="tab"
            class="h-7 min-w-0 flex-1 justify-start gap-1.5 rounded-none rounded-tl-md px-2 text-xs font-normal hover:bg-transparent"
            :aria-selected="x.id === activeId"
            @click="selectTab(x.id)"
            @auxclick.prevent="$event.button === 1 && closeTab(x.id)"
          >
            <Globe class="size-3.5 shrink-0" /><span class="truncate">{{ tabLabel(x) }}</span>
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
        <Button variant="ghost" size="icon-sm" class="size-7 shrink-0" :disabled="!canRight" :aria-label="t('Tab berikutnya', 'Next tabs')" @click="scrollTabs(1)">
          <ChevronRight />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Tab baru', 'New tab')">
        <Button variant="ghost" size="icon-sm" class="size-7 shrink-0" :aria-label="t('Tab baru', 'New tab')" @click="addTab">
          <Plus />
        </Button>
      </AppTooltip>
    </div>
    <form class="flex items-center gap-1 border-b px-2 py-1.5" @submit.prevent="go()">
      <AppTooltip :text="t('Kembali', 'Back')">
        <Button type="button" size="icon-sm" variant="ghost" :disabled="!tab.src" :aria-label="t('Kembali', 'Back')" @click="navHistory(-1)">
          <ArrowLeft />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Maju', 'Forward')">
        <Button type="button" size="icon-sm" variant="ghost" :disabled="!tab.src" :aria-label="t('Maju', 'Forward')" @click="navHistory(1)">
          <ArrowRight />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Muat ulang', 'Reload')">
        <Button type="button" size="icon-sm" variant="ghost" :disabled="!tab.src" :aria-label="t('Muat ulang', 'Reload')" @click="reload(tab)">
          <RotateCw />
        </Button>
      </AppTooltip>
      <Input
        ref="input"
        v-model="typed"
        class="h-8 min-w-0 flex-1 font-mono text-xs"
        spellcheck="false"
        placeholder="http://localhost:5173 · example.com"
        :aria-label="t('Alamat', 'Address')"
        @focus="editing = true"
        @blur="editing = false"
      />
      <AppTooltip :text="t('Buka', 'Go')"><Button type="submit" size="icon-sm" variant="ghost" :aria-label="t('Buka', 'Go')"><CornerDownLeft /></Button></AppTooltip>
      <AppTooltip :text="full ? t('Kembali ke tampilan terbagi', 'Back to split view') : t('Browser selebar halaman, chat melayang', 'Full-width browser, floating chat')">
        <Button
          type="button"
          size="icon-sm"
          variant="ghost"
          :aria-pressed="full"
          :aria-label="full ? t('Kembali ke tampilan terbagi', 'Back to split view') : t('Browser selebar halaman', 'Full-width browser')"
          @click="emit('toggleFull')"
        >
          <Minimize2 v-if="full" /><Maximize2 v-else />
        </Button>
      </AppTooltip>
      <AppTooltip :text="t('Tutup browser', 'Close browser')"><Button type="button" size="icon-sm" variant="ghost" :aria-label="t('Tutup browser', 'Close browser')" @click="emit('close')"><X /></Button></AppTooltip>
    </form>
    <p v-if="tab.error" role="alert" class="border-b px-3 py-2 text-xs text-destructive">{{ tab.error }}</p>
    <!-- Petunjuk mode pointing melayang di atas halaman, tidak mendorong konten. -->
    <p v-if="picking" class="pointer-events-none absolute inset-x-3 top-2 z-20 mx-auto w-fit max-w-full truncate rounded-full bg-accent px-3 py-1.5 text-center text-xs text-accent-foreground shadow-md">
      {{ pointMode === 'region'
        ? t("Seret kotak di halaman untuk menandai wilayah. Esc untuk batal.", "Drag a box on the page to mark a region. Esc to cancel.")
        : pointMode === 'draw'
          ? t("Gambar di atas halaman, lalu lepas untuk mengirim anotasi ke agent. Esc untuk batal.", "Draw on the page, then release to send the annotation to the agent. Esc to cancel.")
          : pointMode === 'erase'
            ? t("Klik coretan atau kotak wilayah untuk menghapusnya dari halaman. Esc untuk selesai.", "Click a stroke or region box to erase it from the page. Esc to finish.")
            : t("Klik elemen di halaman untuk dikirim ke agent. Esc untuk batal.", "Click an element on the page to send it to the agent. Esc to cancel.") }}
    </p>
    <!-- Toolbar pointing melayang di atas halaman (pojok bawah-tengah). -->
    <div class="absolute inset-x-0 bottom-3 z-20 flex justify-center" role="group" :aria-label="t('Mode pointing', 'Pointing mode')">
      <AppTooltip :text="t('Pilih mode pointing: elemen, wilayah, gambar, atau hapus anotasi', 'Choose a pointing mode: element, region, draw, or erase annotations')">
        <div class="flex items-center gap-0.5 rounded-full border bg-card p-1 shadow-lg" :class="picking && 'ring-1 ring-primary/40'">
          <AppTooltip :text="pointMode === 'select' ? withShortcut(t('Batalkan pilih elemen', 'Cancel picking'), 'browserCancel') : t('Pilih elemen untuk dikirim ke agent', 'Pick an element to send to the agent')">
            <Button type="button" size="icon-xs" :variant="pointMode === 'select' ? 'default' : 'ghost'" class="size-8 rounded-full" :disabled="!tab.src" :aria-pressed="pointMode === 'select'" :aria-label="t('Pilih elemen', 'Pick element')" @click="togglePick('select')"><MousePointer2 class="size-4" /></Button>
          </AppTooltip>
          <AppTooltip :text="pointMode === 'region' ? withShortcut(t('Batalkan pilih wilayah', 'Cancel region picking'), 'browserCancel') : t('Seret kotak untuk menandai wilayah', 'Drag a box to mark a region')">
            <Button type="button" size="icon-xs" :variant="pointMode === 'region' ? 'default' : 'ghost'" class="size-8 rounded-full" :disabled="!tab.src" :aria-pressed="pointMode === 'region'" :aria-label="t('Pilih wilayah', 'Pick region')" @click="togglePick('region')"><SquareDashed class="size-4" /></Button>
          </AppTooltip>
          <AppTooltip :text="pointMode === 'draw' ? withShortcut(t('Batalkan gambar', 'Cancel drawing'), 'browserCancel') : t('Gambar bebas di atas halaman untuk ditunjuk ke agent', 'Draw freely on the page to point the agent at it')">
            <Button type="button" size="icon-xs" :variant="pointMode === 'draw' ? 'default' : 'ghost'" class="size-8 rounded-full" :disabled="!tab.src" :aria-pressed="pointMode === 'draw'" :aria-label="t('Gambar di halaman', 'Draw on the page')" @click="togglePick('draw')"><PenLine class="size-4" /></Button>
          </AppTooltip>
          <AppTooltip :text="pointMode === 'erase' ? withShortcut(t('Selesai menghapus anotasi', 'Done erasing annotations'), 'browserCancel') : t('Hapus coretan/wilayah yang sudah dibuat', 'Erase strokes/regions already drawn')">
            <Button type="button" size="icon-xs" :variant="pointMode === 'erase' ? 'default' : 'ghost'" class="size-8 rounded-full" :disabled="!tab.src" :aria-pressed="pointMode === 'erase'" :aria-label="t('Hapus anotasi', 'Erase annotations')" @click="togglePick('erase')"><Eraser class="size-4" /></Button>
          </AppTooltip>
        </div>
      </AppTooltip>
    </div>
    <iframe
      v-if="tab.src"
      :key="tab.id + ':' + tab.key"
      ref="frame"
      :src="tab.src"
      class="min-h-0 w-full flex-1 bg-white"
      :title="tabLabel(tab)"
    />
    <div v-if="!tab.src" class="m-auto flex max-w-xs flex-col items-center gap-2 p-6 text-center text-sm text-muted-foreground">
      <Globe class="size-8" />
      {{ t("Buka frontend lokal (mis. http://localhost:5173) atau situs internet, lalu pilih elemen untuk ditunjuk ke agent.", "Open a local frontend (e.g. http://localhost:5173) or an internet site, then pick elements to point the agent at.") }}
    </div>
  </div>
</template>
