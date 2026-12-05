<script setup lang="ts">
import { useDb } from "@/lib/db";
import { onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, Crosshair, Globe, Maximize2, Minimize2, RotateCw, X } from "@lucide/vue";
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

const address = useDb("vanta-browser-url", "http://localhost:5173/");
const typed = ref(address.value);
const origin = ref("");
const src = ref("");
const reloadKey = ref(0);
const error = ref("");
const picking = ref(false);
const frame = ref<HTMLIFrameElement | null>(null);
const editing = ref(false);
const title = ref("");
/** Elemen terakhir yang ditunjuk user (untuk tool browser_selected). */
const lastPick = ref<BrowserPick | null>(null);
let navWaiters: (() => void)[] = [];
const calls = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
let callId = 0;

/** Tunggu halaman (baru) melapor, maks. `ms`. */
function waitNav(ms = 15000) {
  return new Promise<void>((resolve) => {
    const done = () => resolve();
    navWaiters.push(done);
    setTimeout(done, ms);
  });
}
/** Kirim perintah ke skrip di halaman (browser_picker.js) dan tunggu jawabannya. */
function command(name: string, args: unknown) {
  const win = frame.value?.contentWindow;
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
const status = () => ({ url: address.value, title: title.value });
/** Tool MCP vanta-browser dari agent (lihat browser.rs). */
async function exec(name: string, args: Record<string, unknown>): Promise<unknown> {
  switch (name) {
    case "browser_navigate": {
      const nav = waitNav();
      await go(String(args.url ?? ""));
      if (error.value) throw new Error(error.value);
      await nav;
      return status();
    }
    case "browser_status":
      return src.value ? status() : t("Browser terbuka tanpa halaman.", "The browser is open without a page.");
    case "browser_reload": {
      const nav = waitNav();
      reloadKey.value++;
      await nav;
      return status();
    }
    case "browser_selected":
      return lastPick.value ?? t("User belum menunjuk elemen apa pun.", "The user has not pointed at any element.");
    case "browser_snapshot": {
      const snap = (await command("snapshot", {})) as { url: string };
      return { ...snap, url: address.value };
    }
    default:
      return command(name.replace(/^browser_/, ""), args);
  }
}
defineExpose({ exec });

/** Halaman dibuka lewat proxy lokal (browser.rs) yang menyisipkan skrip pemilih elemen. */
async function go(raw = typed.value) {
  error.value = "";
  picking.value = false;
  let url: URL;
  try {
    url = new URL(/^https?:\/\//.test(raw.trim()) ? raw.trim() : `http://${raw.trim()}`);
  } catch {
    error.value = t("Alamat tidak valid.", "Invalid address.");
    return;
  }
  try {
    const port = await invoke<number>("browser_proxy", { target: `${url.hostname}:${url.port || 80}` });
    origin.value = url.origin;
    address.value = typed.value = url.href;
    src.value = `http://127.0.0.1:${port}${url.pathname}${url.search}${url.hash}`;
    reloadKey.value++;
  } catch (e) {
    error.value = String(e);
  }
}

function togglePick() {
  picking.value = !picking.value;
  frame.value?.contentWindow?.postMessage({ vanta: "pick", on: picking.value }, "*");
}

function onMessage(e: MessageEvent) {
  if (!frame.value || e.source !== frame.value.contentWindow || e.data?.vanta !== true) return;
  const d = e.data;
  if (d.type === "nav") {
    if (!editing.value) typed.value = origin.value + d.path;
    address.value = origin.value + d.path;
    title.value = d.title ?? "";
    navWaiters.splice(0).forEach((f) => f());
  } else if (d.type === "result") {
    const call = calls.get(d.id);
    calls.delete(d.id);
    if (d.ok) call?.resolve(d.result);
    else call?.reject(new Error(String(d.result)));
  } else if (d.type === "pick") {
    picking.value = false;
    lastPick.value = { url: origin.value + d.path, selector: d.selector, tag: d.tag, text: d.text, html: d.html, styles: d.styles, image: d.image || undefined };
    emit("pick", lastPick.value);
  } else if (d.type === "cancel") picking.value = false;
}
onMounted(() => {
  window.addEventListener("message", onMessage);
  if (address.value) void go(address.value);
});
onUnmounted(() => window.removeEventListener("message", onMessage));
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-col bg-card">
    <form class="flex items-center gap-1 border-b px-2 py-1.5" @submit.prevent="go()">
      <Button type="button" size="icon-sm" variant="ghost" :disabled="!src" :aria-label="t('Muat ulang', 'Reload')" :title="t('Muat ulang', 'Reload')" @click="reloadKey++">
        <RotateCw />
      </Button>
      <Input
        v-model="typed"
        class="h-8 min-w-0 flex-1 font-mono text-xs"
        spellcheck="false"
        placeholder="http://localhost:5173"
        :aria-label="t('Alamat', 'Address')"
        @focus="editing = true"
        @blur="editing = false"
      />
      <Button type="submit" size="icon-sm" variant="ghost" :aria-label="t('Buka', 'Go')" :title="t('Buka', 'Go')"><ArrowRight /></Button>
      <Button
        type="button"
        size="icon-sm"
        :variant="picking ? 'default' : 'ghost'"
        :disabled="!src"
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
    <p v-if="error" role="alert" class="border-b px-3 py-2 text-xs text-destructive">{{ error }}</p>
    <p v-if="picking" class="border-b bg-accent px-3 py-1.5 text-xs text-accent-foreground">
      {{ t("Klik elemen di halaman untuk dikirim ke agent. Esc untuk batal.", "Click an element on the page to send it to the agent. Esc to cancel.") }}
    </p>
    <iframe v-if="src" ref="frame" :key="reloadKey" :src="src" class="min-h-0 w-full flex-1 bg-white" :title="t('Browser', 'Browser')" />
    <div v-else class="m-auto flex max-w-xs flex-col items-center gap-2 p-6 text-center text-sm text-muted-foreground">
      <Globe class="size-8" />
      {{ t("Buka frontend lokal (mis. http://localhost:5173), lalu pilih elemen untuk ditunjuk ke agent.", "Open a local frontend (e.g. http://localhost:5173), then pick elements to point the agent at.") }}
    </div>
  </div>
</template>
