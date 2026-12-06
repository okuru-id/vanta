<script setup lang="ts">
import { useDb } from "@/lib/db";
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useResizeObserver } from "@vueuse/core";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, ChevronLeft, ChevronRight, Crosshair, Globe, Maximize2, Minimize2, Plus, RotateCw, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { t } from "@/lib/i18n";

/** Elemen yang dipilih di halaman (lihat src-tauri/src/browser_picker.js). */
export interface BrowserPick {
  url: string;
  selector: string;
  tag: string;
  text: string;
  html: string;
  styles: string;
  image?: string;
}
defineProps<{ full?: boolean }>();
const emit = defineEmits<{ pick: [pick: BrowserPick]; close: []; toggleFull: [] }>();

interface Tab { id: string; url: string; title: string; origin: string; src: string; key: number; error: string }

const legacyUrl = useDb("vanta-browser-url", "http://localhost:5173/");
/** URL tiap tab yang tersimpan, urut seperti di bar tab. */
const savedTabs = useDb<string[]>("vanta-browser-tabs", [legacyUrl.value]);
const makeTab = (url = ""): Tab => ({ id: crypto.randomUUID(), url, title: "", origin: "", src: "", key: 0, error: "" });
const tabs = ref<Tab[]>((savedTabs.value.length ? savedTabs.value : [""]).map(makeTab));
const activeId = ref(tabs.value[0].id);
const tab = computed(() => tabs.value.find((x) => x.id === activeId.value) ?? tabs.value[0]);
const saveTabs = () => (savedTabs.value = tabs.value.map((x) => x.url));
const typed = ref(tab.value.url);
const picking = ref(false);
const frames = new Map<string, HTMLIFrameElement>();
const setFrame = (id: string, el: unknown) => {
  if (el instanceof HTMLIFrameElement) frames.set(id, el);
};
const input = ref<InstanceType<typeof Input> | null>(null);
const editing = ref(false);
/** Elemen terakhir yang ditunjuk user (untuk tool browser_selected). */
const lastPick = ref<BrowserPick | null>(null);
let navWaiters: (() => void)[] = [];
const calls = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
let callId = 0;

const tabLabel = (x: Tab) => x.title || x.url.replace(/^https?:\/\//, "").replace(/\/$/, "") || t("Tab baru", "New tab");

function stopPicking() {
  if (picking.value) frames.get(activeId.value)?.contentWindow?.postMessage({ vanta: "pick", on: false }, "*");
  picking.value = false;
}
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
watch([() => tabs.value.length, activeId], () => nextTick(() => {
  strip.value?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  updateArrows();
}));
function selectTab(id: string) {
  stopPicking();
  activeId.value = id;
  typed.value = tab.value.url;
}
function addTab() {
  const created = makeTab();
  tabs.value.push(created);
  selectTab(created.id);
  saveTabs();
  void nextTick(() => input.value?.$el.focus());
}
function closeTab(id: string) {
  const i = tabs.value.findIndex((x) => x.id === id);
  frames.delete(id);
  tabs.value.splice(i, 1);
  if (!tabs.value.length) tabs.value.push(makeTab());
  if (id === activeId.value) selectTab(tabs.value[Math.min(i, tabs.value.length - 1)].id);
  saveTabs();
}

/** Tunggu halaman (baru) melapor, maks. `ms`. */
function waitNav(ms = 15000) {
  return new Promise<void>((resolve) => {
    const done = () => resolve();
    navWaiters.push(done);
    setTimeout(done, ms);
  });
}
/** Kirim perintah ke skrip di halaman tab aktif (browser_picker.js) dan tunggu jawabannya. */
function command(name: string, args: unknown) {
  const win = frames.get(activeId.value)?.contentWindow;
  if (!win) return Promise.reject(new Error(t("Belum ada halaman yang terbuka di browser Vanta.", "No page is open in the Vanta browser.")));
  const id = ++callId;
  return new Promise((resolve, reject) => {
    calls.set(id, { resolve, reject });
    win.postMessage({ vanta: "cmd", id, name, args }, "*");
    setTimeout(() => {
      if (calls.delete(id)) reject(new Error(t("Halaman tidak menjawab.", "The page did not respond.")));
    }, 15000);
  });
}
const status = () => ({ url: tab.value.url, title: tab.value.title });
/** Tool MCP vanta-browser dari agent (lihat browser.rs); semuanya bekerja di tab aktif. */
async function exec(name: string, args: Record<string, unknown>): Promise<unknown> {
  switch (name) {
    case "browser_navigate": {
      const nav = waitNav();
      await go(String(args.url ?? ""));
      if (tab.value.error) throw new Error(tab.value.error);
      await nav;
      return status();
    }
    case "browser_status":
      return tab.value.src ? status() : t("Browser terbuka tanpa halaman.", "The browser is open without a page.");
    case "browser_reload": {
      const nav = waitNav();
      tab.value.key++;
      await nav;
      return status();
    }
    case "browser_selected":
      return lastPick.value ?? t("User belum menunjuk elemen apa pun.", "The user has not pointed at any element.");
    case "browser_snapshot": {
      const snap = (await command("snapshot", {})) as { url: string };
      return { ...snap, url: tab.value.url };
    }
    default:
      return command(name.replace(/^browser_/, ""), args);
  }
}
defineExpose({ exec });

/** Halaman dibuka lewat proxy lokal (browser.rs) yang menyisipkan skrip pemilih elemen. Alamat
 *  lokal maupun situs internet (http/https). */
async function go(raw = typed.value, target = tab.value) {
  target.error = "";
  if (target.id === activeId.value) stopPicking();
  const text = raw.trim();
  let url: URL;
  try {
    url = new URL(/^https?:\/\//.test(text) ? text : `${/^(localhost|127\.|\[::1\]|0\.0\.0\.0)/.test(text) ? "http" : "https"}://${text}`);
  } catch {
    target.error = t("Alamat tidak valid.", "Invalid address.");
    return;
  }
  try {
    const port = await invoke<number>("browser_proxy", { target: url.origin });
    target.origin = url.origin;
    target.url = url.href;
    target.title = "";
    if (target.id === activeId.value) typed.value = url.href;
    target.src = `http://localhost:${port}${url.pathname}${url.search}${url.hash}`;
    target.key++;
    saveTabs();
  } catch (e) {
    target.error = String(e);
  }
}

function togglePick() {
  picking.value = !picking.value;
  frames.get(activeId.value)?.contentWindow?.postMessage({ vanta: "pick", on: picking.value }, "*");
}

function onMessage(e: MessageEvent) {
  if (e.data?.vanta !== true) return;
  const from = tabs.value.find((x) => frames.get(x.id)?.contentWindow === e.source);
  if (!from) return;
  const d = e.data;
  if (d.type === "nav") {
    from.url = from.origin + d.path;
    from.title = d.title ?? "";
    if (from.id === activeId.value) {
      if (!editing.value) typed.value = from.url;
      navWaiters.splice(0).forEach((f) => f());
    }
    saveTabs();
  } else if (d.type === "result") {
    const call = calls.get(d.id);
    calls.delete(d.id);
    if (d.ok) call?.resolve(d.result);
    else call?.reject(new Error(String(d.result)));
  } else if (d.type === "pick") {
    picking.value = false;
    lastPick.value = { url: from.origin + d.path, selector: d.selector, tag: d.tag, text: d.text, html: d.html, styles: d.styles, image: d.image || undefined };
    emit("pick", lastPick.value);
  } else if (d.type === "cancel") picking.value = false;
}
onMounted(() => {
  window.addEventListener("message", onMessage);
  for (const x of tabs.value) if (x.url) void go(x.url, x);
});
onUnmounted(() => window.removeEventListener("message", onMessage));
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-col bg-card">
    <div class="flex items-center gap-0.5 border-b px-1.5 pt-1">
      <Button v-if="canLeft || canRight" variant="ghost" size="icon-sm" class="size-7 shrink-0" :disabled="!canLeft" :aria-label="t('Tab sebelumnya', 'Previous tabs')" :title="t('Tab sebelumnya', 'Previous tabs')" @click="scrollTabs(-1)">
        <ChevronLeft />
      </Button>
      <div ref="strip" class="flex min-w-0 items-center gap-0.5 overflow-x-hidden" role="tablist" :aria-label="t('Tab browser', 'Browser tabs')" @scroll="updateArrows">
      <div
        v-for="x in tabs"
        :key="x.id"
        class="group flex max-w-48 min-w-0 shrink-0 items-center rounded-t-md"
        :class="x.id === activeId ? 'bg-accent text-accent-foreground' : 'text-muted-foreground hover:bg-accent/50'"
      >
        <Button
          variant="ghost"
          size="sm"
          role="tab"
          class="h-7 min-w-0 flex-1 justify-start gap-1.5 rounded-none rounded-tl-md px-2 text-xs font-normal hover:bg-transparent"
          :aria-selected="x.id === activeId"
          :title="x.url"
          @click="selectTab(x.id)"
          @auxclick.prevent="$event.button === 1 && closeTab(x.id)"
        >
          <Globe class="size-3.5 shrink-0" /><span class="truncate">{{ tabLabel(x) }}</span>
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          class="mr-0.5 size-5 shrink-0 opacity-60 hover:opacity-100"
          :aria-label="t('Tutup tab', 'Close tab')"
          :title="t('Tutup tab', 'Close tab')"
          @click="closeTab(x.id)"
        >
          <X class="size-3" />
        </Button>
      </div>
      </div>
      <Button v-if="canLeft || canRight" variant="ghost" size="icon-sm" class="size-7 shrink-0" :disabled="!canRight" :aria-label="t('Tab berikutnya', 'Next tabs')" :title="t('Tab berikutnya', 'Next tabs')" @click="scrollTabs(1)">
        <ChevronRight />
      </Button>
      <Button variant="ghost" size="icon-sm" class="size-7 shrink-0" :aria-label="t('Tab baru', 'New tab')" :title="t('Tab baru', 'New tab')" @click="addTab">
        <Plus />
      </Button>
    </div>
    <form class="flex items-center gap-1 border-b px-2 py-1.5" @submit.prevent="go()">
      <Button type="button" size="icon-sm" variant="ghost" :disabled="!tab.src" :aria-label="t('Muat ulang', 'Reload')" :title="t('Muat ulang', 'Reload')" @click="tab.key++">
        <RotateCw />
      </Button>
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
      <Button type="submit" size="icon-sm" variant="ghost" :aria-label="t('Buka', 'Go')" :title="t('Buka', 'Go')"><ArrowRight /></Button>
      <Button
        type="button"
        size="icon-sm"
        :variant="picking ? 'default' : 'ghost'"
        :disabled="!tab.src"
        :aria-pressed="picking"
        :aria-label="t('Pilih elemen', 'Pick element')"
        :title="t('Pilih elemen untuk dikirim ke agent (Esc batal)', 'Pick an element to send to the agent (Esc cancels)')"
        @click="togglePick"
      >
        <Crosshair />
      </Button>
      <Button
        type="button"
        size="icon-sm"
        variant="ghost"
        :aria-pressed="full"
        :aria-label="full ? t('Kembali ke tampilan terbagi', 'Back to split view') : t('Browser selebar halaman', 'Full-width browser')"
        :title="full ? t('Kembali ke tampilan terbagi', 'Back to split view') : t('Browser selebar halaman, chat melayang', 'Full-width browser, floating chat')"
        @click="emit('toggleFull')"
      >
        <Minimize2 v-if="full" /><Maximize2 v-else />
      </Button>
      <Button type="button" size="icon-sm" variant="ghost" :aria-label="t('Tutup browser', 'Close browser')" :title="t('Tutup browser', 'Close browser')" @click="emit('close')"><X /></Button>
    </form>
    <p v-if="tab.error" role="alert" class="border-b px-3 py-2 text-xs text-destructive">{{ tab.error }}</p>
    <p v-if="picking" class="border-b bg-accent px-3 py-1.5 text-xs text-accent-foreground">
      {{ t("Klik elemen di halaman untuk dikirim ke agent. Esc untuk batal.", "Click an element on the page to send it to the agent. Esc to cancel.") }}
    </p>
    <template v-for="x in tabs" :key="x.id + ':' + x.key">
      <iframe
        v-if="x.src"
        v-show="x.id === activeId"
        :ref="(el) => setFrame(x.id, el)"
        :src="x.src"
        class="min-h-0 w-full flex-1 bg-white"
        :title="tabLabel(x)"
      />
    </template>
    <div v-if="!tab.src" class="m-auto flex max-w-xs flex-col items-center gap-2 p-6 text-center text-sm text-muted-foreground">
      <Globe class="size-8" />
      {{ t("Buka frontend lokal (mis. http://localhost:5173) atau situs internet, lalu pilih elemen untuk ditunjuk ke agent.", "Open a local frontend (e.g. http://localhost:5173) or an internet site, then pick elements to point the agent at.") }}
    </div>
  </div>
</template>
