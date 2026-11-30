<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { THEMES, combo, termConfig, termOptions } from "@/lib/terminal";
import type { Transfer } from "@/types";

const props = defineProps<{
  /** ID profil SSH; kosong = shell lokal. */
  id: string;
  /** Tab ini sedang tampil. */
  active: boolean;
  /** Panel yang aktif di tab ini. */
  focused: boolean;
  /** Jalankan scp, bukan shell. */
  transfer?: Transfer;
}>();
const emit = defineEmits<{ close: []; split: [row: boolean]; next: [] }>();

const el = ref<HTMLElement | null>(null);
const ended = ref(false);
/** Transfer selesai tanpa kesalahan. */
const done = ref(false);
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
    const size = { cols: term.cols, rows: term.rows };
    const s = props.id
      ? await invoke<number>("ssh_open", { id: props.id, ...size, transfer: props.transfer })
      : await invoke<number>("shell_open", size);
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
  if (props.transfer) {
    done.value = code === 0;
    ended.value = true;
    if (props.active) return;
    if (done.value) toast.success(t("Transfer file selesai", "File transfer finished"));
    else toast.error(t("Transfer file gagal", "File transfer failed"));
    return;
  }
  // Kode shell lokal hanya hasil perintah terakhirnya, jadi 255 pun bukan kegagalan.
  if (termConfig.closeOnExit && code !== null && (code !== 255 || !props.id)) emit("close");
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
  if (!key) return true;
  const down = e.type === "keydown";
  if (key === termConfig.copyKey) {
    // Tanpa pilihan, tombol seperti Ctrl+C tetap dikirim ke server. Kecuali saat ditahan:
    // pilihannya baru saja disalin, jadi jangan sampai ikut menghentikan proses.
    if (!term.hasSelection() && !e.shiftKey && !e.repeat) return true;
    if (down) {
      copy();
      term.clearSelection();
    }
  } else if (key === termConfig.pasteKey) {
    if (down) paste();
  } else if (key === termConfig.splitRightKey || key === termConfig.splitDownKey) {
    // Saat ditahan, jangan membuka banyak koneksi sekaligus.
    if (down && !e.repeat) emit("split", key === termConfig.splitRightKey);
  } else if (key === termConfig.nextPaneKey) {
    if (down) emit("next");
  } else {
    return true;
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
  },
);
watch(
  () => props.active && props.focused,
  async (v) => {
    if (!v) return;
    await nextTick();
    // Jangan rebut fokus dari tombol di panel ini.
    if (!el.value?.parentElement?.contains(document.activeElement)) term.focus();
  },
);
</script>

<template>
  <div class="flex h-full flex-col">
    <!-- Tanpa padding di elemen xterm: FitAddon memakai ukurannya apa adanya. -->
    <div ref="el" class="min-h-0 flex-1 overflow-hidden" @contextmenu="onContextMenu" />
    <div v-if="ended" class="flex flex-wrap items-center gap-2 pt-3">
      <span class="mr-auto text-sm" :style="{ color: THEMES[termConfig.theme].colors.foreground }">{{
        !transfer ? t("Sesi berakhir.", "Session ended.") : done ? t("Transfer selesai.", "Transfer finished.") : t("Transfer gagal.", "Transfer failed.")
      }}</span>
      <Button v-if="!done" size="sm" @click="start">{{
        transfer ? t("Coba lagi", "Try again") : id ? t("Sambungkan lagi", "Reconnect") : t("Buka lagi", "Reopen")
      }}</Button>
      <Button size="sm" variant="secondary" @click="emit('close')">{{ t("Tutup", "Close") }}</Button>
    </div>
  </div>
</template>
