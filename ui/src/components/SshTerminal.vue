<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { THEMES, combo, termConfig, termOptions } from "@/lib/terminal";

const props = defineProps<{
  /** ID profil SSH. */
  id: string;
  /** Tab ini sedang tampil. */
  active: boolean;
}>();
const emit = defineEmits<{ close: [] }>();

const el = ref<HTMLElement | null>(null);
const ended = ref(false);
const term = new Terminal(termOptions());
const fit = new FitAddon();
/** Nomor sesi di backend; 0 = tidak ada. */
let session = 0;
let disposed = false;
/** Input dikirim satu per satu supaya urutannya terjaga. */
let writes: Promise<unknown> = Promise.resolve();

async function start() {
  ended.value = false;
  /** Kode keluar; 255 = ssh sendiri gagal, null = dihentikan paksa atau tidak jadi berjalan. */
  let code: number | null = null;
  term.reset();
  term.focus();
  try {
    const s = await invoke<number>("ssh_open", { id: props.id, cols: term.cols, rows: term.rows });
    if (disposed) return void invoke("ssh_close", { session: s });
    session = s;
    resize(); // ukuran bisa berubah selama sesi dibuka
    writes = Promise.resolve();
    for (;;) {
      const data = await invoke<ArrayBuffer>("ssh_read", { session: s });
      if (disposed) return;
      if (!data.byteLength) break;
      await new Promise<void>((done) => term.write(new Uint8Array(data), done));
    }
    code = await invoke<number | null>("ssh_wait", { session: s });
    if (disposed) return;
  } catch (err) {
    if (disposed) return;
    term.write(`\x1b[31m${String(err).replace(/\n/g, "\r\n")}\x1b[0m\r\n`);
  }
  session = 0;
  if (termConfig.closeOnExit && code !== null && code !== 255) emit("close");
  else ended.value = true;
}

function resize() {
  if (session) invoke("ssh_resize", { session, cols: term.cols, rows: term.rows }).catch(() => {});
}

term.onResize(resize);
term.onData((data) => {
  const s = session;
  if (s) writes = writes.then(() => invoke("ssh_write", { session: s, data })).catch(() => {});
});

function copy() {
  if (term.hasSelection()) navigator.clipboard.writeText(term.getSelection()).catch(() => {});
}
/** Hasilnya event `paste` biasa, yang sudah ditangani xterm. */
function paste() {
  term.focus();
  invoke("paste").catch(() => {});
}
term.attachCustomKeyEventHandler((e) => {
  const key = combo(e);
  // Webview menempel sendiri dengan tombol ini, walau tombol tempelnya sudah diganti.
  if (key === "Ctrl+Shift+V") e.preventDefault();
  if (!key || (key !== termConfig.copyKey && key !== termConfig.pasteKey)) return true;
  if (key === termConfig.copyKey) {
    // Tanpa pilihan, tombol seperti Ctrl+C tetap dikirim ke server. Kecuali saat ditahan:
    // pilihannya baru saja disalin, jadi jangan sampai ikut menghentikan proses.
    if (!term.hasSelection() && !e.shiftKey && !e.repeat) return true;
    if (e.type === "keydown") {
      copy();
      term.clearSelection();
    }
  } else if (e.type === "keydown") {
    paste();
  }
  e.preventDefault();
  return false;
});
term.onSelectionChange(() => {
  if (termConfig.copyOnSelect) copy();
});
function onContextMenu(e: MouseEvent) {
  if (!termConfig.rightClickPaste) return;
  e.preventDefault();
  paste();
}

// Ditunda sebentar supaya animasi sidebar tidak mengirim puluhan perubahan ukuran.
let resizeTimer = 0;
const observer = new ResizeObserver(() => {
  clearTimeout(resizeTimer);
  resizeTimer = window.setTimeout(() => {
    if (el.value?.clientWidth) fit.fit(); // lebar 0 = tab tersembunyi
  }, 100);
});
onMounted(async () => {
  await nextTick(); // tunggu v-show pembungkus; selama tersembunyi, fit() dan focus() gagal
  if (disposed) return;
  term.loadAddon(fit);
  term.open(el.value!);
  fit.fit();
  observer.observe(el.value!);
  start();
});
onUnmounted(() => {
  disposed = true;
  observer.disconnect();
  clearTimeout(resizeTimer);
  if (session) invoke("ssh_close", { session });
  term.dispose();
});
// Pengaturan diubah saat terminal tersembunyi, sedangkan ukuran huruf hanya bisa diukur saat tampil.
watch(
  () => props.active,
  async (v) => {
    if (!v) return;
    await nextTick();
    term.options = termOptions();
    fit.fit();
    term.focus();
  },
);
</script>

<template>
  <div class="flex h-full flex-col">
    <!-- Tanpa padding di elemen xterm: FitAddon memakai ukurannya apa adanya. -->
    <div ref="el" class="min-h-0 flex-1 overflow-hidden" @contextmenu="onContextMenu" />
    <div v-if="ended" class="flex items-center gap-2 pt-3">
      <span class="mr-auto text-sm" :style="{ color: THEMES[termConfig.theme].colors.foreground }">{{ t("Sesi berakhir.", "Session ended.") }}</span>
      <Button size="sm" @click="start">{{ t("Sambungkan lagi", "Reconnect") }}</Button>
      <Button size="sm" variant="secondary" @click="emit('close')">{{ t("Tutup", "Close") }}</Button>
    </div>
  </div>
</template>
