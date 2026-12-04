<script setup lang="ts">
import { computed, nextTick, onUnmounted, reactive, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createReusableTemplate, useElementBounding, useElementSize, useStorage, useWindowSize } from "@vueuse/core";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "vue-sonner";
import { ChevronRight, CornerDownRight, Folder, FolderOpen, GitBranch, Globe, GripHorizontal, Layers3, Minus, PanelLeftClose, PanelLeftOpen, Pencil, Plus, Settings2, ShieldAlert } from "@lucide/vue";
import AgentChat from "./AgentChat.vue";
import AgentLogo from "./AgentLogo.vue";
import AgentBrowser, { type BrowserPick } from "./AgentBrowser.vue";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { agentProfiles, type AgentProfile, type AgentThread, type ThreadState } from "@/lib/agentThreads";
import { t } from "@/lib/i18n";
import { petChat } from "@/lib/pet";

const props = defineProps<{ query: string }>();
const emit = defineEmits<{ state: [running: boolean, busy: boolean, count: number] }>();
const storageError = ref(false);
const storageOptions = { onError: () => { storageError.value = true; } };
const profiles = agentProfiles;
const threads = useStorage<AgentThread[]>("vanta-agent-threads", [], undefined, storageOptions);
const selected = useStorage("vanta-agent-selected", "");
const current = computed(() => threads.value.find(x => x.id === selected.value));
const opened = reactive(new Set<string>());
const mountedThreads = computed(() => threads.value.filter(x => opened.has(x.id)));
const chats = new Map<string, InstanceType<typeof AgentChat>>();
const states = reactive<Record<string, ThreadState>>({});
const dialog = ref<"thread" | "delegate" | "profiles" | null>(null);
const parent = ref<AgentThread>();
const profileId = ref(profiles.value[0]?.id || "");
const folder = ref("");
const task = ref("");
const editor = ref<AgentProfile | null>(null);

const DEFAULT_SIDEBAR_WIDTH = 248;
const MIN_SIDEBAR_WIDTH = 180;
const MAX_SIDEBAR_WIDTH = 420;
const workspace = ref<HTMLElement | null>(null);
const { width: workspaceWidth, height: workspaceHeight } = useElementSize(workspace);
const projectsHidden = useStorage("vanta-agent-projects-hidden", false);
const browserOpen = useStorage("vanta-agent-browser", false);
const browser = ref<InstanceType<typeof AgentBrowser> | null>(null);
/** Tool MCP vanta-browser dari agent: buka panel bila perlu, jalankan, kirim hasilnya ke Rust. */
const unlistenTool = listen<{ id: number; name: string; args: Record<string, unknown> | null }>("browser-tool", async ({ payload }) => {
  const reply = (ok: boolean, result: unknown) => invoke("browser_tool_result", { id: payload.id, ok, result: result ?? null }).catch(() => {});
  try {
    if (!browser.value) {
      if (payload.name !== "browser_navigate") throw new Error(t("Browser Vanta belum dibuka. Pakai browser_navigate dulu.", "The Vanta browser is not open. Use browser_navigate first."));
      browserOpen.value = true;
      await nextTick();
    }
    if (!browser.value) throw new Error(t("Browser Vanta tidak tersedia.", "The Vanta browser is unavailable."));
    await reply(true, await browser.value.exec(payload.name, payload.args ?? {}));
  } catch (e) {
    await reply(false, e instanceof Error ? e.message : String(e));
  }
});
onUnmounted(() => void unlistenTool.then((f) => f()));
/** Browser selebar halaman; chat melayang di atasnya. */
const browserFull = useStorage("vanta-agent-browser-full", false);
const fullBrowser = computed(() => browserOpen.value && browserFull.value);
watch(fullBrowser, (on) => Object.assign(petChat, { floating: on, hidden: false }), { immediate: true });
/** Balon pet mengikuti thread aktif: bekerja, minta izin, atau cuplikan jawaban saat selesai. */
watch(
  () => {
    const s = states[selected.value];
    return s?.permission ? "ask" : s?.busy ? "work" : "idle";
  },
  (now, before) => {
    if (now === "ask") Object.assign(petChat, { tone: "ask", say: t("Butuh izinmu — klik aku.", "I need your approval — click me.") });
    else if (now === "work") Object.assign(petChat, { tone: "work", say: t("Sedang mengerjakan…", "Working on it…") });
    else if (before !== "idle" && petChat.hidden) {
      const reply = (chats.get(selected.value)?.lastReply() ?? "").replace(/[#*`_>|]/g, "").replace(/\s+/g, " ").trim();
      Object.assign(petChat, { tone: "done", say: reply ? (reply.length > 140 ? reply.slice(0, 140) + "…" : reply) : t("Selesai!", "Done!") });
    } else Object.assign(petChat, { tone: "", say: "" });
  },
);

/** Chat melayang: ukurannya disimpan, posisinya menempel di samping pet (kiri, atau kanan bila tak muat). */
const floatBox = useStorage("vanta-agent-float", { x: -1, y: -1, w: 440, h: 560 });
const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi));
const { left: workspaceLeft, top: workspaceTop } = useElementBounding(workspace);
const viewport = useWindowSize();
/** Posisi pet di layar, sama seperti yang digambar App. */
const petScreen = computed(() => {
  const s = petChat.size;
  const p = petChat.pos ?? { x: viewport.width.value - s - 16, y: viewport.height.value - s - 16 };
  return { x: clamp(p.x, 0, viewport.width.value - s), y: clamp(p.y, 0, viewport.height.value - s), s };
});
/** Jarak awan ke kepala pet; diisi dua gelembung kecil seperti awan pikiran. */
const PET_GAP = 40;
const floatRect = computed(() => {
  const W = workspaceWidth.value;
  const H = workspaceHeight.value;
  const w = clamp(floatBox.value.w, 300, W - 32);
  const h = clamp(floatBox.value.h, 240, H - 32);
  const pet = { ...petScreen.value, x: petScreen.value.x - workspaceLeft.value, y: petScreen.value.y - workspaceTop.value };
  const cx = pet.x + pet.s / 2;
  // Awan di atas pet (di bawahnya bila tak muat), memanjang ke sisi yang lebih lega.
  const above = pet.y - PET_GAP - h >= 0 || pet.y > H - pet.y - pet.s;
  const toLeft = cx - w >= 0 || cx > W - cx;
  const x = clamp(toLeft ? cx - w : cx, 0, W - w);
  const y = clamp(above ? pet.y - PET_GAP - h : pet.y + pet.s + PET_GAP, 0, H - h);
  // Gelembung: besar dekat awan, kecil dekat kepala pet.
  const dir = toLeft ? -1 : 1;
  const edge = above ? y + h : y;
  const v = above ? 1 : -1;
  const dots = [
    { d: 16, x: cx + dir * 34 - 8, y: edge + v * 8 - (above ? 0 : 16) },
    { d: 9, x: cx + dir * 14 - 4.5, y: edge + v * 26 - (above ? 0 : 9) },
  ];
  return { x, y, w, h, dots, puffs: cloudPuffs(w, h) };
});
/** Tonjolan awan di sepanjang tepi (relatif ke kotak chat); ukurannya berselang supaya tidak kaku. */
function cloudPuffs(w: number, h: number) {
  const puffs: { x: number; y: number; d: number }[] = [];
  const along = (len: number, sizes: number[], gap: number, at: (pos: number, d: number) => { x: number; y: number }) => {
    const n = Math.max(1, Math.round((len - 60) / gap));
    for (let i = 0; i <= n; i++) {
      const d = sizes[i % sizes.length];
      puffs.push({ ...at(30 + ((len - 60) * i) / n, d), d });
    }
  };
  // Gumpalan saling tumpang tindih (jarak < diameter) supaya tepinya bergelombang tanpa celah lurus.
  along(w, [80, 96, 86, 102], 64, (p, d) => ({ x: p - d / 2, y: -d * 0.2 }));
  along(w, [90, 78, 98, 84], 66, (p, d) => ({ x: p - d / 2, y: h - d * 0.8 }));
  along(h, [64, 74, 68], 54, (p, d) => ({ x: -d * 0.18, y: p - d / 2 }));
  along(h, [70, 62, 76], 54, (p, d) => ({ x: w - d * 0.82, y: p - d / 2 }));
  return puffs;
}
/** Garis tepi 1px dan bayangan mengikuti bentuk awan (gabungan kotak + tonjolan). */
const CLOUD_FILTER = ["1px 0", "-1px 0", "0 1px", "0 -1px"].map((o) => `drop-shadow(${o} 0 var(--border))`).join(" ")
  + " drop-shadow(0 14px 28px rgb(0 0 0 / 0.35))";
/** "move" atau arah tepi yang ditarik untuk ubah ukuran: kombinasi n/s/e/w. */
const floatDrag = ref<string | null>(null);
let floatStart = { px: 0, py: 0, x: 0, y: 0, w: 0, h: 0, petX: 0, petY: 0 };
function grabFloat(mode: string, e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  floatStart = { px: e.clientX, py: e.clientY, ...floatRect.value, petX: petScreen.value.x, petY: petScreen.value.y };
  floatDrag.value = mode;
}
function dragFloat(e: PointerEvent) {
  if (!floatDrag.value || !(e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) return;
  const dx = e.clientX - floatStart.px;
  const dy = e.clientY - floatStart.py;
  const { x, y, w, h } = floatStart;
  const W = workspaceWidth.value;
  const H = workspaceHeight.value;
  const mode = floatDrag.value;
  if (mode === "move") {
    // Chat menempel di pet: yang dipindah petnya, chat mengikuti.
    const s = petScreen.value.s;
    petChat.pos = {
      x: clamp(floatStart.petX + dx, 0, viewport.width.value - s),
      y: clamp(floatStart.petY + dy, 0, viewport.height.value - s),
    };
    return;
  }
  // Tepi lawan tetap di tempat; ukuran minimal 300×240.
  const box = { x, y, w, h };
  if (mode.includes("e")) box.w = clamp(w + dx, 300, W - x);
  if (mode.includes("s")) box.h = clamp(h + dy, 240, H - y);
  if (mode.includes("w")) {
    box.x = clamp(x + dx, 0, x + w - 300);
    box.w = w - (box.x - x);
  }
  if (mode.includes("n")) {
    box.y = clamp(y + dy, 0, y + h - 240);
    box.h = h - (box.y - y);
  }
  floatBox.value = box;
}
/** Pegangan ubah ukuran: 4 sisi dan 4 sudut. */
const FLOAT_HANDLES: [string, string][] = [
  ["n", "inset-x-2 top-0 h-1.5 cursor-ns-resize"],
  ["s", "inset-x-2 bottom-0 h-1.5 cursor-ns-resize"],
  ["e", "inset-y-2 right-0 w-1.5 cursor-ew-resize"],
  ["w", "inset-y-2 left-0 w-1.5 cursor-ew-resize"],
  ["nw", "top-0 left-0 size-3 cursor-nwse-resize"],
  ["ne", "top-0 right-0 size-3 cursor-nesw-resize"],
  ["sw", "bottom-0 left-0 size-3 cursor-nesw-resize"],
  ["se", "right-0 bottom-0 size-3 cursor-nwse-resize"],
];
/** Elemen dari browser jadi chip di kotak tulis thread aktif. */
function pointAt(pick: BrowserPick) {
  const chat = chats.get(selected.value);
  if (!chat) return toast.info(t("Pilih atau buat thread dulu.", "Select or create a thread first."));
  chat.attach(pick);
}
const sidebarWidth = useStorage("vanta-agent-sidebar-width", DEFAULT_SIDEBAR_WIDTH, undefined, storageOptions);
const draggingSidebar = ref(false);
let dragStartX = 0;
let dragStartWidth = DEFAULT_SIDEBAR_WIDTH;

function clampSidebarWidth(width: number) {
  const maxByContainer = workspaceWidth.value > 0 ? Math.max(MIN_SIDEBAR_WIDTH, workspaceWidth.value - 260) : MAX_SIDEBAR_WIDTH;
  const upper = Math.min(MAX_SIDEBAR_WIDTH, maxByContainer);
  return Math.round(Math.min(upper, Math.max(MIN_SIDEBAR_WIDTH, width)));
}

const clampedSidebarWidth = computed(() => clampSidebarWidth(Number(sidebarWidth.value) || DEFAULT_SIDEBAR_WIDTH));

function grabSidebar(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  dragStartX = e.clientX;
  dragStartWidth = clampedSidebarWidth.value;
  draggingSidebar.value = true;
}

function dragSidebar(e: PointerEvent) {
  if (!draggingSidebar.value || !(e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) return;
  sidebarWidth.value = clampSidebarWidth(dragStartWidth + (e.clientX - dragStartX));
}

function releaseSidebar() {
  draggingSidebar.value = false;
}

function onSeparatorKey(e: KeyboardEvent) {
  if (e.key === "ArrowLeft") sidebarWidth.value = clampSidebarWidth(clampedSidebarWidth.value - 16);
  else if (e.key === "ArrowRight") sidebarWidth.value = clampSidebarWidth(clampedSidebarWidth.value + 16);
  else if (e.key === "Enter" || e.key === " ") sidebarWidth.value = DEFAULT_SIDEBAR_WIDTH;
  else return;
  e.preventDefault();
}

/** Lebar panel browser (px), bisa digeser lewat garis pemisah dengan chat. */
const browserWidth = useStorage("vanta-agent-browser-width", 520);
const draggingBrowser = ref(false);
function clampBrowserWidth(width: number) {
  const room = workspaceWidth.value - (projectsHidden.value ? 0 : clampedSidebarWidth.value) - 320;
  return Math.round(Math.max(320, Math.min(room > 320 ? room : 320, width)));
}
const clampedBrowserWidth = computed(() => clampBrowserWidth(Number(browserWidth.value) || 520));
let browserStartX = 0;
let browserStartWidth = 520;
function grabBrowser(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  browserStartX = e.clientX;
  browserStartWidth = clampedBrowserWidth.value;
  draggingBrowser.value = true;
}
function dragBrowser(e: PointerEvent) {
  if (!draggingBrowser.value || !(e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) return;
  browserWidth.value = clampBrowserWidth(browserStartWidth - (e.clientX - browserStartX));
}
function onBrowserSeparatorKey(e: KeyboardEvent) {
  if (e.key === "ArrowLeft") browserWidth.value = clampBrowserWidth(clampedBrowserWidth.value + 16);
  else if (e.key === "ArrowRight") browserWidth.value = clampBrowserWidth(clampedBrowserWidth.value - 16);
  else if (e.key === "Enter" || e.key === " ") browserWidth.value = 520;
  else return;
  e.preventDefault();
}

const [DefineThreadButton, ThreadButton] = createReusableTemplate<{ thread: AgentThread; child?: boolean }>();

const collapsed = useStorage<Record<string, boolean>>("vanta-agent-collapsed", {}, undefined, storageOptions);
const isOpen = (key: string) => !!props.query.trim() || !collapsed.value[key];
const toggle = (key: string) => {
  if (props.query.trim()) return;
  collapsed.value = { ...collapsed.value, [key]: isOpen(key) };
};
const projectName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() || path || "~";
const projectCount = (families: { root: AgentThread; children: AgentThread[] }[]) =>
  families.reduce((sum, family) => sum + 1 + family.children.length, 0);

function selectThread(thread: AgentThread) {
  if (thread.parentId) collapsed.value = { ...collapsed.value, [thread.parentId]: false, ["p:" + thread.cwd]: false };
  else collapsed.value = { ...collapsed.value, ["p:" + thread.cwd]: false };
  if (thread.parentId) opened.add(thread.parentId);
  opened.add(thread.id);
  selected.value = thread.id;
}
if (current.value) selectThread(current.value);

const projects = computed(() => {
  const groups = new Map<string, { root: AgentThread; children: AgentThread[] }[]>();
  const query = props.query.trim().toLowerCase();
  for (const root of threads.value.filter(x => !x.parentId)) {
    const children = threads.value.filter(x => x.parentId === root.id);
    if (![root, ...children].some(x => [x.title, x.cwd, x.profile.name].join(" ").toLowerCase().includes(query))) continue;
    const rows = groups.get(root.cwd) ?? [];
    rows.push({ root, children });
    groups.set(root.cwd, rows);
  }
  return groups;
});
const activeCount = computed(() => Object.values(states).filter(s => s.running).length);
watch(() => [activeCount.value, Object.values(states).some(s => s.busy)] as const,
  ([count, busy]) => emit("state", count > 0, busy, count), { immediate: true });

function compose(owner?: AgentThread) {
  parent.value = owner;
  profileId.value = (owner ? profiles.value.find(p => p.id !== owner.profile.id) : profiles.value[0])?.id || profiles.value[0]?.id || "";
  folder.value = owner?.cwd ?? current.value?.cwd ?? profiles.value.find(p => p.id === profileId.value)?.cwd ?? "";
  task.value = "";
  dialog.value = owner ? "delegate" : "thread";
}

async function browse(profile?: AgentProfile) {
  const dir = await open({ directory: true, multiple: false, defaultPath: (profile ? profile.cwd : folder.value) || undefined });
  if (dir && profile) profile.cwd = dir;
  else if (dir) folder.value = dir;
}

function addProfile() {
  editor.value = { id: crypto.randomUUID(), name: "", cwd: "", command: "" };
}

function saveProfile() {
  const p = editor.value;
  if (!p || !p.name.trim() || !p.command.trim()) return;
  const stored = { ...p, name: p.name.trim(), command: p.command.trim() };
  const index = profiles.value.findIndex(item => item.id === p.id);
  if (index < 0) profiles.value.push(stored);
  else profiles.value.splice(index, 1, stored);
  editor.value = null;
}

async function createThread(profileKey: string, cwd: string, initialTask: string, owner?: AgentThread) {
  const profile = profiles.value.find(x => x.id === profileKey);
  if (!profile || (owner && !initialTask.trim())) return;
  const thread: AgentThread = {
    id: crypto.randomUUID(), parentId: owner?.id, pendingTask: initialTask.trim(), cwd: owner?.cwd ?? cwd.trim(), profile: { ...profile },
    title: initialTask.trim().split("\n")[0].slice(0, 72) || t("Thread baru", "New thread"),
  };
  threads.value.unshift(thread);
  selectThread(thread);
  dialog.value = null;
  await nextTick();
  await startThread(threads.value.find(item => item.id === thread.id)!);
}

async function startThread(thread: AgentThread) {
  const chat = chats.get(thread.id);
  if (!chat || states[thread.id]?.connecting || states[thread.id]?.running) return;
  const savedProfile = profiles.value.find(p => p.id === thread.profile.id);
  if (savedProfile) thread.profile = { ...savedProfile };
  const started = await chat.start();
  const task = thread.pendingTask;
  if (!task) return;
  let result: string;
  if (started) {
    delete thread.pendingTask;
    result = await chat.send(task);
  } else {
    result = chat.getError();
  }
  if (thread.parentId) {
    const report = result || t("Tugas dihentikan.", "Task stopped.");
    chats.get(thread.parentId)?.deliver(`${thread.profile.name} · ${thread.title}\n\n${report}`);
  }
}

const agentsOf = (thread: AgentThread) => thread.agents?.length ? thread.agents : [thread.profile.id];
/** Ikon bertumpuk: agent yang pernah dipakai, agent aktif paling depan. */
function stack(thread: AgentThread) {
  const ids = agentsOf(thread).filter(id => id !== thread.profile.id).slice(-2);
  return [...ids.map(id => profiles.value.find(p => p.id === id)).filter((p): p is AgentProfile => !!p), thread.profile];
}

/** Ganti agent di thread yang sama. Riwayat percakapan ikut dikirim ke agent baru (lihat
 *  `restoredContext` di AgentChat), jadi semua agent berbagi satu sesi proyek. */
async function switchAgent(thread: AgentThread, profileKey: string) {
  const profile = profiles.value.find(p => p.id === profileKey);
  const chat = chats.get(thread.id);
  if (!profile || !chat || profile.id === thread.profile.id) return false;
  await chat.stop();
  await nextTick(); // status "running" di `states` diperbarui lewat event, tunggu dulu
  thread.agents = [...agentsOf(thread).filter(id => id !== profile.id), profile.id];
  thread.profile = { ...profile };
  chat.note(t(`Beralih ke ${profile.name}.`, `Switched to ${profile.name}.`));
  return true;
}

/** Delegasi tanpa cabang baru: agent tujuan mengerjakan tugas di thread ini, lalu agent asal
 *  dilanjutkan dengan hasilnya. */
async function delegate(thread: AgentThread, profileKey: string, task: string) {
  const from = thread.profile.id;
  dialog.value = null;
  if (!task.trim() || !(await switchAgent(thread, profileKey))) return;
  thread.pendingTask = task.trim();
  await startThread(thread);
  const chat = chats.get(thread.id);
  if (!chat || !(await switchAgent(thread, from))) return;
  if (await chat.start()) {
    await chat.send(t("Tugas delegasi selesai; hasilnya ada di riwayat di atas. Lanjutkan permintaan awal.", "The delegated task is done; its result is in the transcript above. Continue the original request."), true);
  }
}

function stopTree(thread: AgentThread) {
  void chats.get(thread.id)?.stop();
  for (const child of threads.value.filter(x => x.parentId === thread.id)) void chats.get(child.id)?.stop();
}

function stateText(id: string) {
  const state = states[id];
  if (state?.permission) return t("Menunggu izin", "Needs approval");
  if (state?.connecting) return t("Menghubungkan", "Connecting");
  if (state?.busy) return t("Bekerja", "Working");
  if (state?.running) return t("Siap", "Ready");
  return t("Berhenti", "Stopped");
}

function stateDot(id: string) {
  const state = states[id];
  if (state?.permission) return "bg-warning";
  if (state?.connecting || state?.busy) return "bg-warning animate-pulse";
  if (state?.running) return "bg-success";
  return "bg-muted-foreground/45";
}
</script>

<template>
  <div class="mx-4 mb-4 flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border bg-card shadow-sm">
    <DefineThreadButton v-slot="{ thread, child }">
      <Button
        variant="ghost"
        class="h-auto w-full min-w-0 flex-1 justify-start gap-2 rounded-md px-2 py-1.5 text-left"
        :aria-current="thread.id === selected ? 'page' : undefined"
        :class="thread.id === selected ? 'bg-accent text-accent-foreground hover:bg-accent' : 'hover:bg-accent/50'"
        @click="selectThread(thread)"
      >
        <span class="flex shrink-0 -space-x-1.5">
          <span
            v-for="(a, i) in stack(thread)"
            :key="a.id"
            class="grid size-5 place-items-center rounded-full bg-card ring-2 ring-card"
            :style="{ zIndex: i }"
            :title="a.name"
          >
            <AgentLogo :name="a.name" :command="a.command" class="size-3" />
          </span>
        </span>
        <span class="min-w-0 flex-1">
          <span class="block truncate text-[13px] leading-snug font-medium" :title="thread.title">{{ thread.title }}</span>
          <span
            class="flex items-center gap-1.5 text-[11px] leading-snug font-normal"
            :class="thread.id === selected ? 'text-accent-foreground/75' : 'text-muted-foreground'"
          >
            <span class="size-1.5 shrink-0 rounded-full" :class="stateDot(thread.id)" />
            <span class="truncate">{{ thread.profile.name }} · {{ stateText(thread.id) }}</span>
          </span>
        </span>
        <ShieldAlert v-if="states[thread.id]?.permission" class="size-3.5 shrink-0 text-warning" />
      </Button>
    </DefineThreadButton>
    <header class="flex h-11 shrink-0 items-center gap-2 border-b px-3">
      <Button
        size="icon-sm"
        variant="ghost"
        class="-ml-1 size-7 text-muted-foreground"
        :aria-pressed="!projectsHidden"
        :aria-label="projectsHidden ? t('Tampilkan daftar proyek', 'Show projects') : t('Sembunyikan daftar proyek', 'Hide projects')"
        :title="projectsHidden ? t('Tampilkan daftar proyek', 'Show projects') : t('Sembunyikan daftar proyek', 'Hide projects')"
        @click="projectsHidden = !projectsHidden"
      >
        <PanelLeftOpen v-if="projectsHidden" /><PanelLeftClose v-else />
      </Button>
      <Layers3 class="size-4 shrink-0 text-accent-foreground" />
      <h1 class="text-[15px] font-bold">Agent</h1>
      <span v-if="current" class="h-4 w-px shrink-0 bg-border" />
      <div id="agent-thread-header" class="flex min-w-0 flex-1 items-center" />
      <Button
        size="icon-sm" class="size-7"
        :variant="browserOpen ? 'secondary' : 'ghost'"
        :aria-pressed="browserOpen"
        :aria-label="t('Browser frontend', 'Frontend browser')"
        :title="t('Browser frontend: tunjuk elemen ke agent', 'Frontend browser: point the agent at elements')"
        @click="browserOpen = !browserOpen"
      >
        <Globe />
      </Button>
      <Button size="icon-sm" class="size-7" variant="ghost" :aria-label="t('Profil agent', 'Agent profiles')" :title="t('Profil agent', 'Agent profiles')" @click="editor = null; dialog = 'profiles'"><Settings2 /></Button>
      <Button size="sm" class="h-7 px-2.5 text-xs" @click="compose()"><Plus />{{ t("Thread baru", "New thread") }}</Button>
    </header>
    <p v-if="storageError" role="alert" class="px-4 py-2 text-sm text-destructive">{{ t("Penyimpanan lokal penuh atau tidak tersedia.", "Local storage is full or unavailable.") }}</p>
    <div ref="workspace" class="relative flex min-h-0 flex-1 flex-col md:flex-row">
      <aside
        v-show="!projectsHidden && !fullBrowser"
        class="max-h-48 overflow-y-auto border-b bg-secondary/15 p-2.5 md:max-h-none md:w-[var(--agent-sidebar-w)] md:shrink-0 md:border-b-0"
        :style="{ '--agent-sidebar-w': `${clampedSidebarWidth}px` }"
      >
        <h2 class="px-2 pt-0.5 pb-1.5 text-[10px] font-bold tracking-[1.2px] text-label uppercase">
          {{ t("Proyek", "Projects") }}
        </h2>
        <p v-if="!projects.size" class="px-2 py-2 text-xs text-muted-foreground">{{ props.query ? t("Tidak ada hasil.", "No results.") : t("Belum ada thread.", "No threads yet.") }}</p>
        <div class="space-y-1.5">
          <Collapsible
            v-for="[path, families] in projects"
            :key="path"
            :open="isOpen('p:' + path)"
            @update:open="toggle('p:' + path)"
          >
            <CollapsibleTrigger as-child>
              <Button
                variant="ghost"
                size="sm"
                class="h-8 w-full justify-start gap-1.5 rounded-md px-2 text-left font-semibold text-foreground/90 hover:bg-accent/50"
                :title="path || '~'"
              >
                <ChevronRight
                  class="size-3.5 shrink-0 text-muted-foreground transition-transform duration-150"
                  :class="isOpen('p:' + path) && 'rotate-90'"
                />
                <component
                  :is="isOpen('p:' + path) ? FolderOpen : Folder"
                  class="size-4 shrink-0 text-accent-foreground"
                />
                <span class="min-w-0 flex-1 truncate text-[13px]">{{ projectName(path) }}</span>
                <span class="ml-auto shrink-0 rounded bg-secondary/80 px-1.5 py-0.5 text-[10px] font-medium tabular-nums text-muted-foreground">
                  {{ projectCount(families) }}
                </span>
              </Button>
            </CollapsibleTrigger>
            <CollapsibleContent class="mt-0.5 space-y-0.5 pl-3">
              <Collapsible
                v-for="{ root, children } in families"
                :key="root.id"
                :open="isOpen(root.id)"
                @update:open="toggle(root.id)"
              >
                <div class="flex items-center gap-0.5">
                  <CollapsibleTrigger v-if="children.length" as-child>
                    <Button
                      variant="ghost"
                      size="icon-xs"
                      class="size-4 shrink-0 text-muted-foreground hover:text-foreground"
                      :aria-label="isOpen(root.id) ? t('Ciutkan', 'Collapse') : t('Bentangkan', 'Expand')"
                    >
                      <ChevronRight
                        class="size-3 transition-transform duration-150"
                        :class="isOpen(root.id) && 'rotate-90'"
                      />
                    </Button>
                  </CollapsibleTrigger>
                  <span v-else class="w-4 shrink-0" />
                  <ThreadButton :thread="root" />
                </div>
                <CollapsibleContent
                  v-if="children.length"
                  class="mt-0.5 ml-[33px] space-y-0.5 border-l pl-1.5"
                >
                  <ThreadButton v-for="item in children" :key="item.id" :thread="item" child />
                </CollapsibleContent>
              </Collapsible>
            </CollapsibleContent>
          </Collapsible>
        </div>
      </aside>
      <div
        v-show="!projectsHidden && !fullBrowser"
        role="separator"
        aria-orientation="vertical"
        tabindex="0"
        :aria-label="t('Ubah lebar sidebar', 'Resize sidebar')"
        :aria-valuemin="MIN_SIDEBAR_WIDTH"
        :aria-valuemax="MAX_SIDEBAR_WIDTH"
        :aria-valuenow="clampedSidebarWidth"
        :title="t('Geser untuk ubah lebar · Klik 2x untuk reset', 'Drag to resize · Double-click to reset')"
        class="relative z-10 -mx-1 hidden w-2 shrink-0 cursor-col-resize touch-none select-none outline-none before:absolute before:inset-y-0 before:left-1/2 before:w-px before:-translate-x-1/2 before:transition-colors focus-visible:before:w-0.5 focus-visible:before:bg-ring md:block"
        :class="draggingSidebar ? 'before:w-0.5 before:bg-primary' : 'before:bg-border hover:before:w-0.5 hover:before:bg-primary/70'"
        @mousedown.prevent
        @pointerdown="grabSidebar"
        @pointermove="dragSidebar"
        @pointerup="releaseSidebar"
        @pointercancel="releaseSidebar"
        @dblclick="sidebarWidth = DEFAULT_SIDEBAR_WIDTH"
        @keydown="onSeparatorKey"
      />
      <template v-if="fullBrowser">
        <span
          v-for="(dot, i) in floatRect.dots"
          v-show="!petChat.hidden"
          :key="i"
          aria-hidden="true"
          class="pointer-events-none absolute z-20 rounded-full bg-card"
          :style="{ left: `${dot.x}px`, top: `${dot.y}px`, width: `${dot.d}px`, height: `${dot.d}px`, filter: CLOUD_FILTER }"
        />
      </template>
      <section
        v-show="!(fullBrowser && petChat.hidden)"
        class="flex min-h-0 min-w-0 flex-col"
        :class="fullBrowser ? 'absolute z-20 rounded-[2rem] bg-card' : 'flex-1'"
        :style="fullBrowser ? { left: `${floatRect.x}px`, top: `${floatRect.y}px`, width: `${floatRect.w}px`, height: `${floatRect.h}px`, filter: CLOUD_FILTER } : undefined"
      >
        <span
          v-for="(puff, i) in fullBrowser ? floatRect.puffs : []"
          :key="`puff-${i}`"
          aria-hidden="true"
          class="pointer-events-none absolute -z-10 rounded-full bg-card"
          :style="{ left: `${puff.x}px`, top: `${puff.y}px`, width: `${puff.d}px`, height: `${puff.d}px` }"
        />
        <div
          v-if="fullBrowser"
          class="relative flex h-5 shrink-0 cursor-grab touch-none items-center justify-center rounded-t-[2rem] text-muted-foreground select-none active:cursor-grabbing"
          :title="t('Geser untuk memindah · Klik 2x ke pojok kanan bawah', 'Drag to move · Double-click to dock bottom-right')"
          @pointerdown="grabFloat('move', $event)"
          @pointermove="dragFloat"
          @pointerup="floatDrag = null"
          @pointercancel="floatDrag = null"
          @dblclick="petChat.pos = null"
        >
          <GripHorizontal class="size-4" />
          <Button
            size="icon-xs"
            variant="ghost"
            class="absolute top-0 right-1 size-5"
            :aria-label="t('Sembunyikan ke pet', 'Hide into the pet')"
            :title="t('Sembunyikan ke pet — klik pet untuk membuka lagi', 'Hide into the pet — click the pet to reopen')"
            @pointerdown.stop
            @dblclick.stop
            @click="petChat.hidden = true"
          ><Minus class="size-3.5" /></Button>
        </div>
        <div
          v-for="[dir, place] in fullBrowser ? FLOAT_HANDLES : []"
          :key="dir"
          class="absolute z-30 touch-none"
          :class="place"
          @pointerdown="grabFloat(dir, $event)"
          @pointermove="dragFloat"
          @pointerup="floatDrag = null"
          @pointercancel="floatDrag = null"
        />
        <AgentChat v-for="item in mountedThreads" v-show="selected === item.id" :key="item.id"
          :ref="el => { if (el) chats.set(item.id, el as InstanceType<typeof AgentChat>); else chats.delete(item.id); }"
          :thread="item" :profiles="profiles" :visible="selected === item.id" :compact="fullBrowser"
          :class="fullBrowser && 'overflow-hidden rounded-b-[2rem]'"
          @start-session="startThread(item)" @title="item.title = $event" @state="states[item.id] = $event" @stop-tree="stopTree(item)"
          @delegate="(id, brief) => delegate(item, id, brief)">
          <template #title>
            <Button v-if="item.parentId" size="icon-xs" variant="ghost" :aria-label="t('Ke thread induk', 'Go to parent thread')" :title="t('Ke thread induk', 'Go to parent thread')" @click="selectThread(threads.find(x => x.id === item.parentId)!)"><CornerDownRight /></Button>
            <strong class="min-w-0 truncate text-sm" :title="item.title">{{ item.title }}</strong>
          </template>
          <template #actions>
            <Select :model-value="item.profile.id" :disabled="states[item.id]?.busy || states[item.id]?.connecting" @update:model-value="async (id) => { if (await switchAgent(item, String(id))) startThread(item); }">
              <SelectTrigger size="sm" class="data-[size=sm]:h-7 border-transparent shadow-none hover:bg-accent dark:bg-transparent" :aria-label="t('Ganti agent', 'Switch agent')" :title="t('Ganti agent; riwayat thread ikut dibawa', 'Switch agent; the thread history carries over')">
                <!-- Reka hanya menyalin teks item ke SelectValue, jadi logonya ditaruh di sini. -->
                <AgentLogo :name="item.profile.name" :command="item.profile.command" class="size-4" />
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem v-for="p in profiles" :key="p.id" :value="p.id"><AgentLogo :name="p.name" :command="p.command" class="size-4" />{{ p.name }}</SelectItem>
              </SelectContent>
            </Select>
            <Button v-if="!item.parentId" size="icon-sm" variant="ghost" :disabled="!states[item.id]?.running" :aria-label="t('Delegasikan', 'Delegate')" :title="t('Delegasikan tugas ke agent lain', 'Delegate a task to another agent')" @click="compose(item)"><GitBranch /></Button>
          </template>
        </AgentChat>
        <div v-if="!current" class="m-auto flex max-w-sm flex-col items-center gap-3 px-5 py-8 text-center">
          <span class="grid size-14 place-items-center rounded-2xl border border-primary/25 bg-accent text-accent-foreground"><GitBranch class="size-7" /></span>
          <h2 class="text-xl font-bold">{{ t("Mulai thread proyek", "Start a project thread") }}</h2>
          <p class="text-sm text-muted-foreground">{{ t("Pilih folder kerja dan agent untuk tugas pertama Anda.", "Choose a working folder and an agent for your first task.") }}</p>
          <Button variant="outline" @click="compose()"><Plus />{{ t("Buat thread", "Create thread") }}</Button>
        </div>
      </section>
      <div
        v-if="browserOpen && !fullBrowser"
        role="separator"
        aria-orientation="vertical"
        tabindex="0"
        :aria-label="t('Ubah lebar browser', 'Resize browser')"
        :aria-valuenow="clampedBrowserWidth"
        :title="t('Geser untuk ubah lebar · Klik 2x untuk reset', 'Drag to resize · Double-click to reset')"
        class="relative z-10 -mx-1 hidden w-2 shrink-0 cursor-col-resize touch-none select-none outline-none before:absolute before:inset-y-0 before:left-1/2 before:w-px before:-translate-x-1/2 before:transition-colors focus-visible:before:w-0.5 focus-visible:before:bg-ring md:block"
        :class="draggingBrowser ? 'before:w-0.5 before:bg-primary' : 'before:bg-border hover:before:w-0.5 hover:before:bg-primary/70'"
        @mousedown.prevent
        @pointerdown="grabBrowser"
        @pointermove="dragBrowser"
        @pointerup="draggingBrowser = false"
        @pointercancel="draggingBrowser = false"
        @dblclick="browserWidth = 520"
        @keydown="onBrowserSeparatorKey"
      />
      <AgentBrowser
        v-if="browserOpen"
        ref="browser"
        :full="browserFull"
        class="border-t md:border-t-0"
        :class="[
          fullBrowser ? 'min-h-0 flex-1' : 'h-[50vh] md:h-auto md:w-[var(--agent-browser-w)] md:shrink-0',
          (draggingBrowser || draggingSidebar || floatDrag) && '[&_iframe]:pointer-events-none',
        ]"
        :style="{ '--agent-browser-w': `${clampedBrowserWidth}px` }"
        @pick="pointAt"
        @close="browserOpen = false"
        @toggle-full="browserFull = !browserFull"
      />
    </div>

    <Dialog :open="!!dialog" @update:open="value => { if (!value) dialog = null }">
      <DialogContent :aria-describedby="undefined" class="max-h-[85vh] overflow-auto">
        <DialogHeader>
          <DialogTitle>{{ dialog === 'profiles' ? t("Profil agent", "Agent profiles") : dialog === 'delegate' ? t("Delegasikan tugas", "Delegate task") : t("Thread baru", "New thread") }}</DialogTitle>
          <DialogDescription v-if="dialog !== 'profiles'">
            {{ parent ? t("Agent lain mengerjakan tugas ini di folder yang sama, lalu melapor kembali.", "Another agent works on this task in the same folder, then reports back.") : t("Pilih agent dan folder proyek yang akan dikerjakan.", "Pick an agent and the project folder to work in.") }}
          </DialogDescription>
        </DialogHeader>
        <template v-if="dialog === 'profiles'">
          <form v-if="editor" class="grid gap-4" @submit.prevent="saveProfile">
            <Field><FieldLabel for="profile-name">{{ t("Nama profil", "Profile name") }}</FieldLabel><Input id="profile-name" v-model="editor.name" required /></Field>
            <Field><FieldLabel for="agent-command">{{ t("Perintah ACP", "ACP command") }}</FieldLabel><Input id="agent-command" v-model="editor.command" class="font-mono" required /></Field>
            <Field><FieldLabel for="profile-folder">{{ t("Folder bawaan", "Default folder") }}</FieldLabel><div class="flex gap-1"><Input id="profile-folder" v-model="editor.cwd" placeholder="~" /><Button type="button" variant="outline" :aria-label="t('Pilih folder', 'Browse folder')" @click="browse(editor)"><FolderOpen /></Button></div></Field>
            <div class="flex justify-end gap-2"><Button type="button" variant="ghost" @click="editor = null">{{ t("Batal", "Cancel") }}</Button><Button type="submit">{{ t("Simpan", "Save") }}</Button></div>
          </form>
          <template v-else>
            <div v-for="p in profiles" :key="p.id" class="flex min-w-0 items-center gap-2 border-b pb-2"><div class="min-w-0 flex-1"><strong class="text-sm">{{ p.name }}</strong><p class="truncate font-mono text-xs text-muted-foreground">{{ p.command }}</p></div><Button variant="ghost" size="icon-sm" :aria-label="'Edit ' + p.name" @click="editor = { ...p }"><Pencil /></Button></div>
            <Button variant="outline" @click="addProfile"><Plus />{{ t("Tambah profil", "Add profile") }}</Button>
          </template>
        </template>
        <form v-else class="grid gap-4" @submit.prevent="parent ? delegate(parent, profileId, task) : createThread(profileId, folder, task)">
          <Field class="gap-1.5"><FieldLabel for="thread-agent">Agent</FieldLabel>
            <Select v-model="profileId" @update:model-value="id => { if (!parent && !current) folder = profiles.find(p => p.id === id)?.cwd || ''; }">
              <SelectTrigger id="thread-agent" class="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem v-for="p in profiles" :key="p.id" :value="p.id">
                  <AgentLogo :name="p.name" :command="p.command" class="size-4" />{{ p.name }}
                </SelectItem>
              </SelectContent>
            </Select>
          </Field>
          <Field class="gap-1.5"><FieldLabel for="thread-folder">{{ t("Folder kerja", "Working folder") }}</FieldLabel>
            <div class="flex gap-2">
              <div class="relative min-w-0 flex-1">
                <Folder class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
                <Input id="thread-folder" v-model="folder" :readonly="!!parent" class="pl-9 font-mono text-[13px]" spellcheck="false" placeholder="~" />
              </div>
              <Button v-if="!parent" type="button" variant="outline" @click="browse()"><FolderOpen />{{ t("Pilih", "Browse") }}</Button>
            </div>
          </Field>
          <Field class="gap-1.5"><FieldLabel for="thread-task">{{ parent ? t("Tugas", "Task") : t("Pesan pertama", "First message") }}<span v-if="!parent" class="font-normal text-muted-foreground">({{ t("opsional", "optional") }})</span></FieldLabel>
            <Textarea id="thread-task" v-model="task" :required="!!parent" rows="4" class="resize-none" :placeholder="parent ? t('Jelaskan tugas untuk agent ini…', 'Describe the task for this agent…') : t('Mis. Jelaskan struktur proyek ini', 'E.g. Explain this project structure')" />
          </Field>
          <DialogFooter>
            <Button type="button" variant="outline" @click="dialog = null">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="!profileId || (!!parent && !task.trim())">{{ parent ? t("Jalankan tugas", "Run task") : t("Mulai thread", "Start thread") }}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  </div>
</template>
