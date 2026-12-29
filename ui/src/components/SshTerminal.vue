<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { Channel, invoke } from "@tauri-apps/api/core";
import { reportActivity } from "@/lib/activityIpc";
import { toast } from "vue-sonner";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { Braces, ClipboardPaste, Columns2, Copy, Eraser, Rows2, Sparkles, TextSelect } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import ContextActions from "@/components/ContextActions.vue";
import TerminalSnippetDialog from "@/components/TerminalSnippetDialog.vue";
import type { MenuEntry } from "@/lib/context-menu";
import VimHelp from "@/components/VimHelp.vue";
import { dismissPasswordRequest, passwordRequests, terminalPasswordPrompt, type TerminalPasswordRequest } from "@/lib/terminalPassword";
import { locked } from "@/lib/master";
import { atPrompt, startedApp } from "@/lib/app-name";
import { t } from "@/lib/i18n";
import { TERMINAL_FONT_SIZES, THEMES, combo, termConfig, termOptions } from "@/lib/terminal";
import { terminalBuffers } from "@/lib/operations";
import { paneDirs, paneSessions, type UbuntuUpgradeStatus } from "@/lib/split";
import { runsVim, showsVim } from "@/lib/vim";
import type { Transfer } from "@/types";
import { proxyEndpointUrl, useProxyInventory, type ProxyAgentLaunch, type ProxyCheck } from "@/lib/proxy-apps";

const props = defineProps<{
  /** ID profil SSH; kosong = shell lokal. */
  id: string;
  terminalName: string;
  /** Tab ini sedang tampil. */
  active: boolean;
  background?: boolean;
  /** Panel yang aktif di tab ini. */
  focused: boolean;
  /** Jalankan scp, bukan shell. */
  transfer?: Transfer;
  ubuntuUpgrade?: boolean;
  proxyAgent?: ProxyAgentLaunch;
  snippet?: {command: string};
  /** Nomor panel; shell lokal memakainya untuk mewarisi folder saat dibagi. */
  pane?: number;
}>();
const emit = defineEmits<{ askAgent: [text: string]; close: []; split: [row: boolean]; next: []; app: [name: string]; consumed: []; activate: []; ubuntuUpgradeStatus: [status: UbuntuUpgradeStatus] }>();

const root = ref<HTMLElement | null>(null);
const el = ref<HTMLElement | null>(null);
const ended = ref(false);
/** Transfer selesai tanpa kesalahan. */
const done = ref(false);
/** Vim sedang terbuka. */
const vim = ref(false);
/** App yang sedang berjalan; kosong = di prompt, atau tidak diketahui. */
const app = ref("");
const term = new Terminal(termOptions());
const fit = new FitAddon();
/** Nomor sesi di backend; 0 = tidak ada. */
let session = 0;
let disposed = false;
/** Input dikirim satu per satu supaya urutannya terjaga. */
let writes: Promise<unknown> = Promise.resolve();
let pendingPassword: TerminalPasswordRequest | undefined;
let lastPrompt = "";
let lineFeeds = 0;

function clearPassword() {
  if (pendingPassword) dismissPasswordRequest(pendingPassword);
  pendingPassword = undefined;
}

async function start() {
  ended.value = false;
  vim.value = false;
  app.value = "";
  /** Kode keluar; 255 = ssh sendiri gagal, null = dihentikan paksa atau tidak jadi berjalan. */
  let code: number | null = null;
  term.reset();
  if (props.active && props.focused) term.focus();
  try {
    const size = { cols: term.cols, rows: term.rows };
    let s: number;
    if (props.proxyAgent) {
      const address = proxyEndpointUrl(props.proxyAgent.endpoint);
      term.writeln(t(`Memeriksa proxy ${address}…`, `Checking proxy ${address}…`));
      const { recordCheck } = useProxyInventory();
      const progress = new Channel<ProxyCheck>(check => recordCheck(address, check));
      s = await invoke<number>("proxy_open_agent", { ...props.proxyAgent, ...size, progress });
    } else if (props.id) {
      s = await invoke<number>("ssh_open", { id: props.id, ...size, transfer: props.transfer, ubuntuUpgrade: props.ubuntuUpgrade });
    } else {
      s = await invoke<number>("shell_open", { ...size, cwd: props.pane ? paneDirs.get(props.pane) : undefined });
    }
    if (disposed) return void invoke("ssh_close", { session: s });
    session = s;
    if (props.ubuntuUpgrade) emit("ubuntuUpgradeStatus", { state: "running" });
    lastPrompt = "";
    if (disposed) return;
    if (props.pane) {
      paneSessions.set(props.pane, s);
      terminalBuffers.set(props.pane, {
        read(lines) {
          const buffer = term.buffer.active;
          const end = Math.min(buffer.length, buffer.baseY + buffer.cursorY + 1);
          const output = [];
          for (let i = Math.max(0, end - lines); i < end; i++) output.push(buffer.getLine(i)?.translateToString(true) ?? "");
          return output.join("\n").slice(-65536);
        },
        send(command) {
          const send = writes.then(async () => {
            if (disposed || locked.value || session !== s || pendingPassword || terminalPasswordPrompt(term.buffer.active)) {
              throw new Error("Sesi tidak siap atau sedang meminta password.");
            }
            entered = true;
            await invoke("ssh_write", { session: s, data: command + "\r" });
          });
          writes = send.catch(() => {});
          return send;
        },
      });
    }
    resize(); // ukuran bisa berubah selama sesi dibuka
    writes = Promise.resolve();
    for (;;) {
      const data = await invoke<ArrayBuffer>("ssh_read", { session: s });
      if (disposed) return;
      if (!data.byteLength) { clearPassword(); break; }
      await new Promise<void>((done) => term.write(new Uint8Array(data), done));
    }
    code = await invoke<number | null>("ssh_wait", { session: s });
    if (disposed) return;
    if (props.transfer && code !== null) {
      reportActivity("ipc", { action: "scp_transfer", level: code === 0 ? "info" : "error", detail: code === 0 ? "completed" : "failed", profileId: props.id });
    } else if (props.id && code === 255) {
      reportActivity("ipc", { action: "ssh_wait", level: "anomaly", detail: "unexpected_exit", profileId: props.id });
    } else if (props.proxyAgent && code !== null && code !== 0) {
      reportActivity("ipc", { action: "proxy_agent_exit", level: "error", detail: "failed" });
    }
  } catch (err) {
    if (disposed) return;
    term.write(`\x1b[31m${String(err).replace(/\n/g, "\r\n")}\x1b[0m\r\n`);
  }
  clearPassword();
  if (props.pane) { paneSessions.delete(props.pane); terminalBuffers.delete(props.pane); }
  session = 0;
  app.value = "";
  if (props.ubuntuUpgrade) {
    // The fixed remote command reserves 42 for a successful upgrade that requires a reboot.
    const completed = code === 0 || code === 42;
    emit("ubuntuUpgradeStatus", completed
      ? { state: "completed", reboot_required: code === 42 }
      : { state: "failed", exit_code: code });
    ended.value = true;
    return;
  }
  if (props.transfer) {
    done.value = code === 0;
    ended.value = true;
    if (props.active) return;
    if (done.value) toast.success(t("Transfer file selesai", "File transfer finished"));
    else toast.error(t("Transfer file gagal", "File transfer failed"));
    return;
  }
  // Kode shell lokal hanya hasil perintah terakhirnya, jadi 255 pun bukan kegagalan.
  const canClose = props.proxyAgent ? code === 0 : code !== null && (code !== 255 || !props.id);
  if (termConfig.closeOnExit && canClose) emit("close");
  else ended.value = true;
}

function resize() {
  if (session) invoke("ssh_resize", { session, cols: term.cols, rows: term.rows }).catch(() => {});
}

term.onResize(resize);
term.onData((data) => {
  if (data.includes("\r")) entered = true;
  if (data && pendingPassword) clearPassword();
  const s = session;
  if (s) writes = writes.then(() => invoke("ssh_write", { session: s, data })).catch(() => {});
});

function copy() {
  if (term.hasSelection()) navigator.clipboard.writeText(term.getSelection()).catch(() => {});
}
/** Linux: hasilnya event `paste` biasa, yang sudah ditangani xterm. OS lain: hasilnya teks clipboard. */
function paste() {
  term.focus();
  invoke<string | null>("paste").then((text) => text && term.paste(text)).catch(() => {});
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
  } else if (key === "Ctrl++" || key === "Ctrl+Shift++" || key === "Ctrl+=" || key === "Ctrl+-") {
    if (down) {
      const size = termConfig.fontSize;
      const next = key === "Ctrl+-"
        ? [...TERMINAL_FONT_SIZES].reverse().find(n => n < size)
        : TERMINAL_FONT_SIZES.find(n => n > size);
      if (next !== undefined) termConfig.fontSize = next;
    }
  } else {
    return true;
  }
  e.preventDefault();
  return false;
});
/** Enter baru ditekan, tetapi perintahnya belum tentu sudah tampil (lewat SSH bisa agak lama). */
let entered = false;
term.onLineFeed(() => {
  lineFeeds++;
  if (!entered || props.transfer || props.proxyAgent) return;
  entered = false;
  // Selama app berjalan, Enter adalah input untuk app itu.
  if (!app.value && term.buffer.active.type === "normal") app.value = startedApp(term.buffer.active);
});
/** Vim bisa dibuka lewat alias atau app lain, mis. `git commit`. */
const title = computed(() => (vim.value && !/^n?vi/.test(app.value) ? "vim" : app.value));
// Perintah singkat seperti `ls` tidak mengubah judul tab.
let titleTimer = 0;
watch(title, (name) => {
  clearTimeout(titleTimer);
  titleTimer = window.setTimeout(() => emit("app", name), name ? 500 : 0);
});
/** Saat app layar penuh dibuka; 0 = tidak ada. */
let fullScreenAt = 0;
term.buffer.onBufferChange((buffer) => {
  const full = buffer.type === "alternate";
  fullScreenAt = full ? Date.now() : 0;
  vim.value = full && runsVim(term.buffer.normal);
});
let delivered: typeof props.snippet;
function deliverSnippet() {
  const request = props.snippet;
  if (!session || !request || delivered === request || !props.active || !props.focused) return;
  if (term.buffer.active.type !== "normal" || !atPrompt(term.buffer.active)) return;
  delivered = request;
  emit("consumed");
  term.input(request.command.replace(/\r?\n/g, "\r") + "\r", true);
}
watch(() => props.snippet, (request, _, cleanup) => {
  if (!request) return;
  deliverSnippet();
  const timer = window.setTimeout(() => {
    if (props.snippet !== request || delivered === request) return;
    emit("consumed");
    toast.error(t("Terminal belum berada di prompt shell.", "Terminal is not at a shell prompt."));
  }, 5000);
  cleanup(() => clearTimeout(timer));
}, {immediate:true, flush:"post"});
function checkPassword() {
  if (props.background && !props.active) return;
  const s = session;
  if (!s || disposed) return;
  const prompt = terminalPasswordPrompt(term.buffer.active);
  const key = prompt ? lineFeeds + ":" + prompt : "";
  if (key === lastPrompt) return;
  lastPrompt = key;
  clearPassword();
  if (!prompt) return;
  // Sesi SSH (login/perintah) atau ssh di shell lokal: bisa diisi password profil SSH tersimpan bila master password aktif.
  const canCheckSaved = !props.proxyAgent && (!!props.id || /['’]s\s+password\s*:$/i.test(prompt));
  if (canCheckSaved) {
    void invoke<boolean>("terminal_saved_ssh_password", { session: s, prompt, id: props.id || null }).catch(() => false).then(saved => {
      if (!disposed && session === s && lastPrompt === key) pushPassword(s, prompt, saved, !props.id);
    });
    return;
  }
  pushPassword(s, prompt, false, false);
}
function pushPassword(s: number, prompt: string, saved: boolean, shellSsh: boolean) {
  const request: TerminalPasswordRequest = {
    session: s,
    terminal: props.terminalName,
    prompt,
    saved,
    focus: () => { emit("activate"); void nextTick(() => term.focus()); },
    send: (value, useSaved) => {
      const write = writes.then(() => {
        if (disposed || locked.value || session !== s || !passwordRequests.includes(request) || pendingPassword !== request || terminalPasswordPrompt(term.buffer.active) !== prompt) {
          throw new Error(t("Permintaan password sudah berakhir.", "This password request has ended."));
        }
        if (useSaved && request.saved && shellSsh) return invoke<void>("terminal_ssh_password", { session: s, prompt, master: value });
        if (useSaved && request.saved) return invoke<void>("ssh_sudo_password", { session: s, id: props.id, master: value });
        return invoke<void>("terminal_write_password", { session: s, password: value });
      });
      writes = write.catch(() => {});
      return write;
    },
  };
  pendingPassword = request;
  passwordRequests.push(request);
}
term.onWriteParsed(() => {
  ensureRendererActive();
  deliverSnippet();
  checkPassword();
  if (app.value && term.buffer.active.type === "normal" && atPrompt(term.buffer.active)) app.value = "";
  // Hanya di awal, supaya teks di dalam app lain tidak dikira Vim. Lewat SSH bisa agak lama.
  if (!vim.value && fullScreenAt && Date.now() - fullScreenAt < 3000) vim.value = showsVim(term.buffer.active, term.rows);
});
const hasSelection = ref(false);
const pasteOnRightClick = computed(() => termConfig.rightClickPaste && !hasSelection.value);
term.onSelectionChange(() => {
  hasSelection.value = term.hasSelection();
  if (termConfig.copyOnSelect) copy();
});
function onContextMenu(e: MouseEvent) {
  if (!pasteOnRightClick.value) return;
  e.preventDefault();
  paste();
}
const snippetDialogOpen = ref(false);
watch(() => props.active && !ended.value && !locked.value, (available) => {
  if (!available) snippetDialogOpen.value = false;
});
function runTerminalSnippet(command: string) {
  snippetDialogOpen.value = false;
  if (session && props.active && !ended.value && !locked.value) {
    term.input(command.replace(/\r?\n/g, "\r") + "\r", true);
  }
}
function restoreSnippetFocus(event: Event) {
  if (!disposed && props.active && props.focused && !locked.value) {
    event.preventDefault();
    term.focus();
  }
}
function askAgentItem(): MenuEntry {
  const selection = term.getSelection();
  const source = props.id ? "SSH" : "Terminal";
  return {
    label: t("Tanya Agent", "Ask to Agent"),
    icon: Sparkles,
    disabled: !selection.trim(),
    action: () => emit("askAgent", source + " · " + props.terminalName + "\n> " + selection.replace(/\r?\n/g, "\n> ") + "\n\n"),
  };
}
const menu = (): MenuEntry[] => [
  askAgentItem(),
  { label: t("Salin", "Copy"), icon: Copy, shortcut: termConfig.copyKey, disabled: !term.hasSelection(), action: copy },
  { label: t("Tempel", "Paste"), icon: ClipboardPaste, shortcut: termConfig.pasteKey, disabled: ended.value, action: paste },
  { label: t("Pilih semua", "Select all"), icon: TextSelect, action: () => term.selectAll() },
  { label: t("Bersihkan layar", "Clear screen"), icon: Eraser, action: () => term.clear() },
  ...(!props.proxyAgent ? [{ label: "Snippets", icon: Braces, disabled: ended.value, action: () => { snippetDialogOpen.value = true; } }] : []),
  "-",
  { label: t("Bagi ke kanan", "Split right"), icon: Columns2, shortcut: termConfig.splitRightKey, disabled: !!(props.transfer || props.proxyAgent), action: () => emit("split", true) },
  { label: t("Bagi ke bawah", "Split down"), icon: Rows2, shortcut: termConfig.splitDownKey, disabled: !!(props.transfer || props.proxyAgent), action: () => emit("split", false) },
];

type InternalRenderService = {
  _isPaused?: boolean;
  _handleIntersectionChange?: (entry: { isIntersecting: boolean }) => void;
};
function ensureRendererActive() {
  if (disposed || !props.active || !el.value?.clientWidth || !el.value?.clientHeight) return;
  const renderService = (term as unknown as { _core?: { _renderService?: InternalRenderService } })._core?._renderService;
  if (renderService?._isPaused && renderService._handleIntersectionChange) {
    renderService._handleIntersectionChange({ isIntersecting: true });
  }
}

let refreshFrame = 0;
function scheduleRefresh() {
  if (refreshFrame) cancelAnimationFrame(refreshFrame);
  refreshFrame = requestAnimationFrame(() => {
    refreshFrame = 0;
    if (disposed || !props.active || !el.value?.clientWidth || !el.value?.clientHeight) return;
    ensureRendererActive();
    term.refresh(0, term.rows - 1);
  });
}

function fitTerminal(forceRefresh = false) {
  if (disposed || !props.active || !term.element || !el.value?.clientWidth || !el.value?.clientHeight) return;
  const dims = fit.proposeDimensions();
  if (!dims || Number.isNaN(dims.cols) || Number.isNaN(dims.rows)) return;
  const changed = term.cols !== dims.cols || term.rows !== dims.rows;
  // Hindari FitAddon.fit() yang memanggil _renderService.clear() lebih dulu; di WebKitGTK hal itu
  // dapat membiarkan terminal kosong bila RenderService sempat terjebak paused saat layout berubah.
  if (changed) term.resize(dims.cols, dims.rows);
  if (changed || forceRefresh) scheduleRefresh();
}

// Ditunda sebentar supaya animasi sidebar atau geser panel tidak mengirim puluhan perubahan ukuran.
let resizeTimer = 0;
const observer = new ResizeObserver(() => {
  clearTimeout(resizeTimer);
  resizeTimer = window.setTimeout(() => {
    fitTerminal(true);
  }, 100);
});
onMounted(async () => {
  await nextTick(); // tunggu v-show pembungkus; selama tersembunyi, fit() dan focus() gagal
  if (disposed) return;
  term.parser.registerOscHandler(7, uri => {
    const buffer = props.pane && terminalBuffers.get(props.pane);
    if (buffer) buffer.directoryUri = uri.length <= 4096 ? uri : "";
    return false;
  });
  term.loadAddon(fit);
  term.open(el.value!);
  fitTerminal(true);
  observer.observe(el.value!);
  start();
});
onUnmounted(() => {
  disposed = true;
  clearPassword();
  if (props.pane) {
    paneSessions.delete(props.pane);
    terminalBuffers.delete(props.pane);
    paneDirs.delete(props.pane);
  }
  observer.disconnect();
  clearTimeout(resizeTimer);
  clearTimeout(titleTimer);
  if (refreshFrame) cancelAnimationFrame(refreshFrame);
  if (session) invoke("ssh_close", { session });
  term.dispose();
});
watch(() => termConfig.fontSize, (size) => {
  if (!props.active || !term.element) return;
  term.options.fontSize = size;
  fitTerminal(true);
});
// Pengaturan diubah saat terminal tersembunyi, sedangkan ukuran huruf hanya bisa diukur saat tampil.
watch(
  () => props.active,
  async (v) => {
    if (!v) return;
    await nextTick();
    if (props.background) checkPassword();
    term.options = termOptions();
    fitTerminal(true);
  },
);
watch(
  () => props.active && props.focused,
  async (v) => {
    if (!v) return;
    await nextTick();
    // Jangan rebut fokus dari tombol di panel ini.
    if (!snippetDialogOpen.value && !root.value?.contains(document.activeElement)) term.focus();
  },
);
</script>

<template>
  <div ref="root" class="flex h-full flex-col">
    <!-- Padding di pembungkus luar agar elemen xterm tetap tanpa padding untuk FitAddon. Kanan lebih kecil: xterm sudah menyisihkan 14px untuk scrollbar. -->
    <ContextActions :items="menu" :disabled="pasteOnRightClick">
      <div
        class="flex min-h-0 flex-1 cursor-text py-1 pr-1 pl-2"
        @contextmenu="onContextMenu"
        @mousedown.left.self.prevent="term.focus()"
      >
        <div ref="el" class="min-h-0 min-w-0 flex-1 overflow-hidden" />
      </div>
    </ContextActions>
    <TerminalSnippetDialog v-if="!proxyAgent" v-model:open="snippetDialogOpen"
      @select="runTerminalSnippet" @close-auto-focus="restoreSnippetFocus" />
    <VimHelp v-if="vim && !ended && termConfig.vimHelp" />
    <div v-if="ended" class="flex flex-wrap items-center gap-2 border-t border-current/10 px-3 py-2">
      <span class="mr-auto text-sm" :style="{ color: THEMES[termConfig.theme].colors.foreground }">{{
        !transfer ? t("Sesi berakhir.", "Session ended.") : done ? t("Transfer selesai.", "Transfer finished.") : t("Transfer gagal.", "Transfer failed.")
      }}</span>
      <Button v-if="!done && !ubuntuUpgrade" size="sm" @click="start">{{
        transfer ? t("Coba lagi", "Try again") : id ? t("Sambungkan lagi", "Reconnect") : t("Buka lagi", "Reopen")
      }}</Button>
      <Button size="sm" variant="secondary" @click="emit('close')">{{ t("Tutup", "Close") }}</Button>
    </div>
  </div>
</template>
