<script setup lang="ts">
import { dbDelete, dbGet, useDb } from "@/lib/db";
import { confirm } from "@/lib/confirm";
import { computed, nextTick, onUnmounted, reactive, ref, shallowReactive, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createReusableTemplate, useElementSize } from "@vueuse/core";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "vue-sonner";
import { ArrowDown, ArrowUp, ChevronRight, MessageSquare, ChevronsDownUp, ChevronsUpDown, CornerDownRight, Folder, FolderOpen, FolderPlus, GitBranch, GitCompareArrows, Globe, GripHorizontal, GripVertical, Layers3, Minus, PanelLeftClose, PanelLeftOpen, Pencil, Plus, Search, Network, ShieldAlert, Square, Trash2, X } from "@lucide/vue";
import AgentChat from "./AgentChat.vue";
import ContextActions from "./ContextActions.vue";
import AgentLogo from "./AgentLogo.vue";
import AgentBrowser, { type BrowserTabs } from "./AgentBrowser.vue";
import AgentGit from "./AgentGit.vue";
import AgentMap from "./AgentMap.vue";
import SwitchField from "./SwitchField.vue";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group";
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { agentOrchestrators, agentProfiles, orchestratorWorkers, validateDelegation, type AgentOrchestrator, type AgentProfile, type AgentThread, type DelegatedTask, type ThreadState } from "@/lib/agentThreads";
import type { MenuEntry } from "@/lib/context-menu";
import { gitBranchName } from "@/lib/git";
import { t } from "@/lib/i18n";

const props = defineProps<{ query: string; tasksOpen: boolean }>();
const emit = defineEmits<{
  state: [running: boolean, busy: boolean, count: number, waiting: boolean];
  failure: [];
}>();
const storageError = ref(false);
const storageOptions = { onError: () => { storageError.value = true; } };
const profiles = agentProfiles;
const threads = useDb<AgentThread[]>("vanta-agent-threads", [], storageOptions.onError);
const selected = useDb("vanta-agent-selected", "");
const current = computed(() => threads.value.find(x => x.id === selected.value));
const opened = reactive(new Set<string>());
const mountedThreads = computed(() => threads.value.filter(x => opened.has(x.id)));
const chats = shallowReactive(new Map<string, InstanceType<typeof AgentChat>>());
const footer = computed(() => chats.get(selected.value)?.footer);
defineExpose({ footer });
const states = reactive<Record<string, ThreadState>>({});
const batches = shallowReactive(new Map<string, string[]>());
const teamOptions = computed(() => agentOrchestrators.value.flatMap(orchestrator => {
  const coordinator = profiles.value.find(profile => profile.id === orchestrator.coordinatorId);
  if (!coordinator || !orchestratorWorkers(orchestrator, profiles.value).length) return [];
  return [{ value: `orchestrator:${orchestrator.id}`, orchestrator, coordinator }];
}));
const dialog = ref(false);
const profileId = ref(profiles.value[0]?.id || "");
const folder = ref("");
const worktree = ref(false);
const mapOpen = ref(false);
const task = ref("");

const DEFAULT_SIDEBAR_WIDTH = 248;
const MIN_SIDEBAR_WIDTH = 180;
const MAX_SIDEBAR_WIDTH = 420;
const workspace = ref<HTMLElement | null>(null);
const { width: workspaceWidth, height: workspaceHeight } = useElementSize(workspace);
const projectsHidden = useDb("vanta-agent-projects-hidden", false);
// Saat daftar proyek disembunyikan, hover tombol menampilkannya sementara.
const peek = ref(false);
let peekTimer: ReturnType<typeof setTimeout> | undefined;
function peekOn() {
  clearTimeout(peekTimer);
  if (projectsHidden.value) peek.value = true;
}
function peekOff() {
  clearTimeout(peekTimer);
  peekTimer = setTimeout(() => (peek.value = false), 200);
}
interface BrowserSession {
  open: boolean;
  tabs: BrowserTabs;
}
const browserSessions = useDb<Record<string, BrowserSession> | null>("vanta-agent-browsers", null, storageOptions.onError);
watch(current, (thread) => {
  if (!thread || browserSessions.value !== null) return;
  const open = useDb("vanta-agent-browser", false).value;
  const url = useDb("vanta-browser-url", "http://localhost:5173/").value;
  const urls = useDb<string[] | null>("vanta-browser-tabs", null).value;
  const legacyTabs = urls ?? (open || dbGet("vanta-browser-url") !== null ? [url] : []);
  browserSessions.value = { [thread.id]: { open, tabs: { urls: legacyTabs, active: 0 } } };
}, { immediate: true });
const mountedBrowsers = computed(() => mountedThreads.value.flatMap(({ id }) => {
  const session = browserSessions.value?.[id];
  return session?.open ? [{ id, session }] : [];
}));
function setBrowserOpen(id: string, open: boolean) {
  const sessions = (browserSessions.value ??= {});
  const session = sessions[id];
  if (session) session.open = open;
  else if (open) sessions[id] = { open, tabs: { urls: [], active: 0 } };
}
const browserOpen = computed({
  get: () => !!current.value && !!browserSessions.value?.[current.value.id]?.open,
  set: (open: boolean) => { if (current.value) setBrowserOpen(current.value.id, open); },
});
const gitOpen = useDb("vanta-agent-git", false);
const gitBranches = reactive<Record<string, string>>({});
const gitBranch = computed(() => (current.value ? gitBranches[current.value.cwd] ?? "" : ""));
const gitBranchSeqs = new Map<string, number>();
let nextGitBranchSeq = 0;
let gitBranchLoading = false;
async function refreshGitBranch(cwd = current.value?.cwd) {
  if (cwd === undefined) return;
  const seq = ++nextGitBranchSeq;
  gitBranchSeqs.set(cwd, seq);
  gitBranchLoading = true;
  try {
    const out = await invoke<string>("agent_git", { cwd });
    if (gitBranchSeqs.get(cwd) === seq) gitBranches[cwd] = gitBranchName(out);
  } catch {
    if (gitBranchSeqs.get(cwd) === seq) gitBranches[cwd] = "";
  } finally {
    if (seq === nextGitBranchSeq) gitBranchLoading = false;
  }
}
const browsers = new Map<string, InstanceType<typeof AgentBrowser>>();
function setBrowser(id: string, value: unknown) {
  if (value) browsers.set(id, value as InstanceType<typeof AgentBrowser>);
  else browsers.delete(id);
}
/** Tool MCP vanta-browser dari agent: buka panel bila perlu, jalankan, kirim hasilnya ke Rust. */
const unlistenTool = listen<{ id: number; threadId: string; name: string; args: Record<string, unknown> | null }>("browser-tool", async ({ payload }) => {
  const reply = (ok: boolean, result: unknown) => invoke("browser_tool_result", { id: payload.id, ok, result: result ?? null }).catch(() => {});
  try {
    const { threadId } = payload;
    if (!threads.value.some(thread => thread.id === threadId)) {
      throw new Error(t("Thread browser tidak tersedia.", "The browser thread is unavailable."));
    }
    if (!browsers.has(threadId)) {
      if (payload.name !== "browser_navigate") throw new Error(t("Browser Vanta belum dibuka. Pakai browser_navigate dulu.", "The Vanta browser is not open. Use browser_navigate first."));
      opened.add(threadId);
      setBrowserOpen(threadId, true);
      await nextTick();
    }
    const browser = browsers.get(threadId);
    if (!browser) throw new Error(t("Browser Vanta tidak tersedia.", "The Vanta browser is unavailable."));
    await reply(true, await browser.exec(payload.name, payload.args ?? {}));
  } catch (e) {
    await reply(false, e instanceof Error ? e.message : String(e));
  }
});
onUnmounted(() => void unlistenTool.then((f) => f()));
watch(() => current.value?.cwd, (cwd) => {
  if (cwd !== undefined) void refreshGitBranch(cwd);
}, { immediate: true });
watch(() => (current.value ? states[current.value.id]?.busy : false), (busy, prev) => {
  if (prev && !busy) void refreshGitBranch();
});
const gitBranchTimer = setInterval(() => {
  if (!gitShown.value && !gitBranchLoading && current.value && !document.hidden) void refreshGitBranch();
}, 5000);
const onWindowFocus = () => {
  if (!gitShown.value && current.value) void refreshGitBranch();
};
window.addEventListener("focus", onWindowFocus);
/** Thread di latar yang selesai bekerja ditutup sesudah 1 menit: proses agent berhenti (±480 MiB),
 *  riwayat tetap tersimpan, dan agent dimulai lagi saat thread dibuka. */
const idleSince = new Map<string, number>();
const idleTimer = setInterval(() => {
  const keep = new Set([selected.value, current.value?.parentId, ...batches.keys(), ...[...batches.values()].flat()]);
  for (const id of [...opened]) {
    const s = states[id];
    if (keep.has(id) || s?.busy || s?.connecting || s?.permission) {
      idleSince.delete(id);
    } else if (!idleSince.has(id)) {
      idleSince.set(id, Date.now());
    } else if (Date.now() - idleSince.get(id)! >= 60_000) {
      idleSince.delete(id);
      opened.delete(id);
      delete states[id];
    }
  }
}, 15_000);
onUnmounted(() => {
  clearInterval(idleTimer);
  clearInterval(gitBranchTimer);
  window.removeEventListener("focus", onWindowFocus);
});
/** Browser selebar halaman; chat melayang di atasnya. */
const browserFull = useDb("vanta-agent-browser-full", false);
const fullBrowser = computed(() => browserOpen.value && browserFull.value);
/** Chat melayang diciutkan jadi tombol sendiri. */
const chatHidden = ref(false);
watch(fullBrowser, () => (chatHidden.value = false));
/** Status thread aktif untuk titik di tombol chat: bekerja atau minta izin. */
const chatStatus = computed(() => {
  const s = states[selected.value];
  return s?.permission ? "ask" : s?.busy ? "work" : "";
});

/** Chat melayang: posisi & ukuran (px dari kiri-atas area kerja); x/y < 0 = pojok kanan bawah. */
const floatBox = useDb("vanta-agent-float", { x: -1, y: -1, w: 440, h: 560 });
const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi));
const floatRect = computed(() => {
  const W = workspaceWidth.value;
  const H = workspaceHeight.value;
  const w = clamp(floatBox.value.w, 300, W - 32);
  const h = clamp(floatBox.value.h, 240, H - 32);
  const x = floatBox.value.x < 0 ? W - w - 16 : clamp(floatBox.value.x, 0, W - w);
  const y = floatBox.value.y < 0 ? H - h - 16 : clamp(floatBox.value.y, 0, H - h);
  return { x, y, w, h };
});
/** "move" atau arah tepi yang ditarik untuk ubah ukuran: kombinasi n/s/e/w. */
const floatDrag = ref<string | null>(null);
let floatStart = { px: 0, py: 0, x: 0, y: 0, w: 0, h: 0 };
function grabFloat(mode: string, e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  floatStart = { px: e.clientX, py: e.clientY, ...floatRect.value };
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
    floatBox.value = { x: clamp(x + dx, 0, W - w), y: clamp(y + dy, 0, H - h), w, h };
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
const sidebarWidth = useDb("vanta-agent-sidebar-width", DEFAULT_SIDEBAR_WIDTH, storageOptions.onError);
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

/** Lebar panel Git (px), bisa digeser lewat garis pemisah. */
const gitWidth = useDb("vanta-agent-git-width", 420);
const draggingGit = ref(false);
/** Ruang untuk browser + Git setelah sidebar dan lebar minimal chat (320px). */
const panelRoom = () => workspaceWidth.value - (projectsHidden.value ? 0 : clampedSidebarWidth.value) - 320;
const clampGit = (w: number) => Math.round(Math.max(260, Math.min(panelRoom() - (browserOpen.value ? 320 : 0), w)));
const clampedGitWidth = computed(() => clampGit(Number(gitWidth.value) || 420));
const gitShown = computed(() => gitOpen.value && !!current.value && !fullBrowser.value);
let gitStartX = 0;
let gitStartWidth = 420;
function grabGit(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  gitStartX = e.clientX;
  gitStartWidth = clampedGitWidth.value;
  draggingGit.value = true;
}
function dragGit(e: PointerEvent) {
  if (draggingGit.value) gitWidth.value = clampGit(gitStartWidth - (e.clientX - gitStartX));
}

/** Lebar panel browser (px), bisa digeser lewat garis pemisah dengan chat. */
const browserWidth = useDb("vanta-agent-browser-width", 520);
const draggingBrowser = ref(false);
function clampBrowserWidth(width: number) {
  const room = panelRoom() - (gitShown.value ? clampedGitWidth.value : 0);
  return Math.round(Math.max(320, Math.min(room, width)));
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

const projectSearch = ref("");
const projectSearchInput = ref<InstanceType<typeof InputGroupInput>>();
function clearProjectSearch() {
  projectSearch.value = "";
  projectSearchInput.value?.$el.focus();
}
const projectQueries = computed(() => [projectSearch.value, props.query].map(query => query.trim().toLowerCase()).filter(Boolean));
const filteringProjects = computed(() => projectQueries.value.length > 0);
const collapsed = useDb<Record<string, boolean>>("vanta-agent-collapsed", {}, storageOptions.onError);
const isOpen = (key: string) => filteringProjects.value || !collapsed.value[key];
const toggle = (key: string) => {
  if (filteringProjects.value) return;
  collapsed.value = { ...collapsed.value, [key]: isOpen(key) };
};
/** Ciutkan/bentangkan semua proyek sekaligus. */
const anyOpen = computed(() => [...projects.value.keys()].some((path) => isOpen("p:" + path)));
const setAll = (open: boolean) => {
  collapsed.value = { ...collapsed.value, ...Object.fromEntries([...projects.value.keys()].map((path) => ["p:" + path, !open])) };
};
const projectPath = (thread: AgentThread) => thread.repo ?? thread.cwd;
const projectName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() || path || "~";
type ProjectFamily = { root: AgentThread; children: AgentThread[] };
const projectCount = (families: ProjectFamily[]) =>
  families.reduce((sum, family) => sum + 1 + family.children.length, 0);

function selectThread(thread: AgentThread) {
  const parent = thread.parentId && threads.value.find(item => item.id === thread.parentId);
  const project = "p:" + projectPath(parent || thread);
  collapsed.value = { ...collapsed.value, [project]: false, ...(parent ? { [parent.id]: false } : {}) };
  if (parent) opened.add(parent.id);
  opened.add(thread.id);
  selected.value = thread.id;
}
function selectThreadById(id: string) {
  const thread = threads.value.find(item => item.id === id);
  if (thread) selectThread(thread);
}
if (current.value) selectThread(current.value);

const projectGroups = computed(() => {
  const groups = new Map<string, ProjectFamily[]>();
  const childrenByParent = new Map<string, AgentThread[]>();
  for (const thread of threads.value) {
    if (!thread.parentId) continue;
    const children = childrenByParent.get(thread.parentId) ?? [];
    children.push(thread);
    childrenByParent.set(thread.parentId, children);
  }
  for (const root of threads.value.filter(x => !x.parentId)) {
    const rows = groups.get(projectPath(root)) ?? [];
    rows.push({ root, children: childrenByParent.get(root.id) ?? [] });
    groups.set(projectPath(root), rows);
  }
  return groups;
});
const projectOrder = useDb<string[]>("vanta-agent-project-order", [], storageOptions.onError);
const orderedProjectPaths = computed(() => [...new Set([
  ...projectOrder.value.filter(path => projectGroups.value.has(path)),
  ...projectGroups.value.keys(),
])]);
const projects = computed(() => {
  const result = new Map<string, ProjectFamily[]>();
  for (const path of orderedProjectPaths.value) {
    const families = projectGroups.value.get(path) ?? [];
    const folder = `${projectName(path)} ${path}`.toLowerCase();
    const search = projectQueries.value.filter(query => !folder.includes(query));
    const matches = families.filter(({ root, children }) => search.every(query =>
      [root, ...children].some(thread => [thread.title, thread.cwd, thread.profile.name, thread.orchestrator?.name].join(" ").toLowerCase().includes(query)),
    ));
    if (matches.length) result.set(path, matches);
  }
  return result;
});

const visibleProjectPaths = computed(() => [...projects.value.keys()]);
const projectList = ref<HTMLElement>();
const draggingProject = ref<string | null>(null);
const projectDrop = ref<{ path: string; after: boolean } | null>(null);
const projectAnnouncement = ref("");
let projectDrag: { path: string; id: number; startX: number; startY: number; x: number; y: number } | null = null;
let projectScrollFrame = 0;
let suppressProjectClick = false;

function reorderProject(source: string, target: string, after: boolean) {
  const visible = visibleProjectPaths.value;
  const next = visible.filter(path => path !== source);
  const targetIndex = next.indexOf(target);
  if (!visible.includes(source) || targetIndex < 0) return;
  next.splice(targetIndex + Number(after), 0, source);
  if (next.every((path, index) => path === visible[index])) return;

  // Proyek yang tersembunyi menyimpan slotnya ketika urutan hasil pencarian berubah.
  const slots = new Set(visible);
  let position = 0;
  projectOrder.value = orderedProjectPaths.value.map(path => slots.has(path) ? next[position++] : path);
  const index = projectOrder.value.indexOf(source) + 1;
  const name = projectName(source);
  projectAnnouncement.value = t(`${name} dipindahkan ke urutan ${index}.`, `${name} moved to position ${index}.`);
}

function moveProjectBy(path: string, offset: -1 | 1) {
  const visible = visibleProjectPaths.value;
  const neighbor = visible[visible.indexOf(path) + offset];
  if (neighbor !== undefined) reorderProject(path, neighbor, offset > 0);
}

function startProjectDrag(event: PointerEvent, path: string) {
  if (!event.isPrimary || event.button !== 0) return;
  suppressProjectClick = false;
  const { clientX: x, clientY: y, pointerId: id } = event;
  projectDrag = { path, id, startX: x, startY: y, x, y };
  (event.currentTarget as HTMLElement).setPointerCapture(id);
}

function updateProjectDrop(x: number, y: number) {
  const group = document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-agent-project]");
  const path = group?.dataset.agentProject;
  if (!group || path === undefined || draggingProject.value === path || !projectList.value?.contains(group)) {
    projectDrop.value = null;
    return;
  }
  const bounds = (group.firstElementChild ?? group).getBoundingClientRect();
  projectDrop.value = { path, after: y >= bounds.top + bounds.height / 2 };
}

function scrollProjectDrag() {
  const list = projectList.value;
  if (!projectDrag || !list) return;
  const { x, y } = projectDrag;
  const bounds = list.getBoundingClientRect();
  if (x >= bounds.left && x <= bounds.right && y >= bounds.top && y <= bounds.bottom) {
    const edge = Math.min(24, bounds.height / 3);
    const before = list.scrollTop;
    if (y < bounds.top + edge) list.scrollTop -= 7;
    if (y > bounds.bottom - edge) list.scrollTop += 7;
    if (list.scrollTop !== before) updateProjectDrop(x, y);
  }
  projectScrollFrame = requestAnimationFrame(scrollProjectDrag);
}

function trackProjectDrag(event: PointerEvent) {
  if (!projectDrag || projectDrag.id !== event.pointerId) return;
  const { clientX: x, clientY: y } = event;
  if (draggingProject.value === null) {
    if (Math.hypot(x - projectDrag.startX, y - projectDrag.startY) < 5) return;
    draggingProject.value = projectDrag.path;
    suppressProjectClick = true;
    projectScrollFrame = requestAnimationFrame(scrollProjectDrag);
  }
  projectDrag.x = x;
  projectDrag.y = y;
  updateProjectDrop(x, y);
}

function resetProjectDrag() {
  cancelAnimationFrame(projectScrollFrame);
  projectDrag = null;
  draggingProject.value = null;
  projectDrop.value = null;
}
onUnmounted(resetProjectDrag);

function finishProjectDrag(event: PointerEvent, commit = false) {
  if (!projectDrag || projectDrag.id !== event.pointerId) return;
  if (commit && draggingProject.value !== null) {
    updateProjectDrop(event.clientX, event.clientY);
    if (projectDrop.value) reorderProject(draggingProject.value, projectDrop.value.path, projectDrop.value.after);
  }
  resetProjectDrag();
}

function preventClickAfterDrag(event: MouseEvent) {
  if (!suppressProjectClick || event.detail === 0) return;
  suppressProjectClick = false;
  event.preventDefault();
  event.stopImmediatePropagation();
}

const activeCount = computed(() => Object.values(states).filter(s => s.running).length);
const busy = computed(() => Object.values(states).some(s => s.busy));
watch([activeCount, busy, chatStatus],
  ([count, working, status]) => emit("state", count > 0, working, count, status === "ask"), { immediate: true });

function compose(dir?: string, separate?: boolean) {
  if (separate !== undefined) worktree.value = separate;
  const currentTeam = teamOptions.value.find(option => option.orchestrator.id === current.value?.orchestrator?.id);
  profileId.value = currentTeam?.value ?? profiles.value[0]?.id ?? "";
  folder.value = dir || current.value?.cwd || profiles.value[0]?.cwd || "";
  task.value = "";
  dialog.value = true;
}

/** Menu klik kanan pada header project: thread baru langsung di folder itu. */
function projectMenu(path: string): MenuEntry[] {
  return [
    { label: t("Thread baru di folder ini", "New thread in this folder"), icon: FolderPlus, action: () => compose(path, false) },
    { label: t("Thread baru di git worktree", "New thread in a git worktree"), icon: GitBranch, action: () => compose(path, true) },
  ];
}

/** Menu klik kanan pada thread. */
function threadMenu(thread: AgentThread): MenuEntry[] {
  return [
    { label: t("Hapus thread", "Delete thread"), icon: Trash2, destructive: true, action: () => deleteThread(thread) },
    ...(thread.repo ? [{ label: t("Hapus thread dan worktree", "Delete thread and worktree"), icon: Trash2, destructive: true, action: () => deleteThread(thread, true) }] : []),
  ];
}

/** Hapus thread, thread worker-nya, dan riwayat chatnya. Agent yang berjalan dihentikan saat
 *  chat-nya dilepas. Folder git worktree hanya dihapus bila `withWorktree` (lihat
 *  `agent_worktree_remove`: ditolak git bila masih ada perubahan yang belum di-commit). */
async function deleteThread(thread: AgentThread, withWorktree = false) {
  const ids = new Set([thread.id, ...threads.value.filter(x => x.parentId === thread.id).map(x => x.id)]);
  const workers = ids.size - 1;
  if (!(await confirm({
    title: t("Hapus thread?", "Delete thread?"),
    description: [
      workers ? t(`${thread.title} dan ${workers} thread worker`, `${thread.title} and ${workers} worker threads`) : thread.title,
      withWorktree ? t(`Worktree ${thread.cwd} dan branch-nya juga dihapus.`, `The worktree ${thread.cwd} and its branch are also deleted.`) : "",
    ].filter(Boolean).join(". "),
    action: t("Hapus", "Delete"),
    destructive: true,
  }))) return;
  if (withWorktree && thread.repo) {
    try {
      await invoke("agent_worktree_remove", { repo: thread.repo, path: thread.cwd });
    } catch (e) {
      return toast.error(t("Gagal menghapus worktree", "Could not delete the worktree"), { description: String(e) });
    }
  }
  threads.value = threads.value.filter(x => !ids.has(x.id));
  for (const id of ids) {
    opened.delete(id);
    delete states[id];
    if (browserSessions.value) delete browserSessions.value[id];
  }
  if (ids.has(selected.value)) {
    if (threads.value[0]) selectThread(threads.value[0]);
    else selected.value = "";
  }
  await nextTick();
  for (const id of ids) {
    for (const key of [`vanta-agent-history-${id}`, `vanta-agent-proposal-${id}`]) {
      await dbDelete(key);
    }
  }
}

async function browse() {
  const dir = await open({ directory: true, multiple: false, defaultPath: folder.value || undefined });
  if (dir) folder.value = dir;
}

function selectThreadProfile(id: unknown) {
  if (current.value) return;
  folder.value = teamOptions.value.find(option => option.value === id)?.coordinator.cwd
    ?? profiles.value.find(profile => profile.id === id)?.cwd ?? "";
}

function makeThread(profile: AgentProfile, cwd: string, initialTask: string, parentId?: string): AgentThread {
  const brief = initialTask.trim();
  return {
    id: crypto.randomUUID(), parentId, pendingTask: brief, cwd, profile: { ...profile },
    title: brief.split("\n")[0].slice(0, 72) || t("Thread baru", "New thread"),
  };
}

async function createThread(profileKey: string, cwd: string, initialTask: string) {
  const team = teamOptions.value.find(option => option.value === profileKey);
  const profile = team?.coordinator ?? profiles.value.find(x => x.id === profileKey);
  if (!profile) return;
  const thread = makeThread(profile, cwd.trim(), initialTask);
  if (worktree.value) {
    try {
      thread.cwd = await invoke<string>("agent_worktree", { cwd: thread.repo = cwd.trim(), name: thread.id.slice(0, 8) });
    } catch (e) {
      toast.error(t("Gagal membuat worktree", "Could not create the worktree"), { description: String(e) });
      return;
    }
  }
  if (team) thread.orchestrator = { ...team.orchestrator, workerIds: [...team.orchestrator.workerIds] };
  threads.value.unshift(thread);
  selectThread(thread);
  dialog.value = false;
  await nextTick();
  await startThread(threads.value.find(item => item.id === thread.id)!);
}

function workerReport(thread: AgentThread, result: string | undefined, limit = 6000) {
  const full = result || t("Tugas dihentikan.", "Task stopped.");
  const report = full.length > limit
    ? full.slice(0, Math.floor(limit / 4)) + t("\n…[dipotong, lihat thread worker]…\n", "\n…[truncated, see worker thread]…\n") + full.slice(-Math.floor(3 * limit / 4))
    : full;
  return `${thread.profile.name} · ${thread.title}\n\n${report}`;
}

async function startThread(thread: AgentThread, relay = true) {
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
  if (thread.parentId && relay) await report(thread.parentId, workerReport(thread, result));
  return result;
}

/** Kirim laporan worker ke koordinator; sesi koordinator dimulai lagi bila sudah berhenti,
 *  karena laporan hanya diteruskan ke agent yang berjalan. */
async function report(parentId: string, text: string) {
  const chat = chats.get(parentId);
  if (!chat) return;
  if (!states[parentId]?.running) await chat.start();
  chat.deliver(text);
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
  if (!profile || !chat || (profile.id === thread.profile.id && !thread.orchestrator)) return false;
  delete thread.orchestrator;
  await chat.stop();
  await nextTick(); // status "running" di `states` diperbarui lewat event, tunggu dulu
  const from = thread.profile.id;
  thread.agents = [...agentsOf(thread).filter(id => id !== profile.id), profile.id];
  thread.profile = { ...profile };
  chat.note(t(`Beralih ke ${profile.name}.`, `Switched to ${profile.name}.`), [from, profile.id]);
  return true;
}

/** Pilihan di header thread: agent tunggal atau orkestrator (koordinatornya jadi agent thread). */
const threadMode = (thread: AgentThread) => thread.orchestrator ? `orchestrator:${thread.orchestrator.id}` : thread.profile.id;
async function switchMode(thread: AgentThread, value: string) {
  const team = teamOptions.value.find(option => option.value === value);
  if (!team) return switchAgent(thread, value);
  const chat = chats.get(thread.id);
  if (!chat || value === threadMode(thread)) return false;
  await chat.stop();
  await nextTick();
  const from = thread.profile.id;
  thread.agents = [...agentsOf(thread).filter(id => id !== team.coordinator.id), team.coordinator.id];
  thread.profile = { ...team.coordinator };
  thread.orchestrator = { ...team.orchestrator, workerIds: [...team.orchestrator.workerIds] };
  chat.note(t(`Beralih ke orkestrator ${team.orchestrator.name}.`, `Switched to orchestrator ${team.orchestrator.name}.`), [from, team.coordinator.id]);
  return true;
}

/** Delegasi tanpa cabang baru: agent tujuan mengerjakan tugas di thread ini, lalu agent asal
 *  dilanjutkan dengan hasilnya. */
async function delegateSingle(thread: AgentThread, { profileId, task }: DelegatedTask) {
  const from = thread.profile.id;
  if (!task.trim() || !(await switchAgent(thread, profileId))) return;
  thread.pendingTask = task.trim();
  await startThread(thread);
  const chat = chats.get(thread.id);
  if (!chat || !(await switchAgent(thread, from))) return;
  if (await chat.start()) {
    await chat.send(t("Tugas delegasi selesai; hasilnya ada di riwayat di atas. Lanjutkan permintaan awal.", "The delegated task is done; its result is in the transcript above. Continue the original request."), true);
  }
}

function teamWorkers(orchestrator?: AgentOrchestrator) {
  return orchestrator ? orchestratorWorkers(orchestrator, profiles.value) : undefined;
}

async function delegate(thread: AgentThread, tasks: DelegatedTask[], cwd: string) {
  if (!thread.orchestrator) {
    if (tasks[0]) await delegateSingle(thread, tasks[0]);
    return;
  }
  if (batches.has(thread.id)) return;
  const workers = teamWorkers(thread.orchestrator) ?? [];
  const approved = validateDelegation(tasks, workers, true);
  if (!approved) return;

  const children = approved.map(({ profileId, task }) => makeThread(workers.find(worker => worker.id === profileId)!, cwd || thread.cwd, task, thread.id));
  const childIds = children.map(child => child.id);
  batches.set(thread.id, childIds);
  // Kelompokkan subthread berdasarkan folder proyek induknya, walau cwd dari ACP sudah absolut.
  collapsed.value = { ...collapsed.value, [thread.id]: false, ["p:" + projectPath(thread)]: false };
  threads.value.unshift(...children);
  for (const id of childIds) opened.add(id);
  await nextTick();
  if (batches.get(thread.id) !== childIds) return;

  const reports = await Promise.all(childIds.map(async id => {
    const child = threads.value.find(item => item.id === id)!;
    const result = await startThread(child, false).catch(error => String(error));
    return workerReport(child, result, Math.min(6000, Math.floor(12000 / childIds.length)));
  }));
  if (batches.get(thread.id) !== childIds) return;
  batches.delete(thread.id);
  await report(thread.id, reports.join("\n\n"));
}

/** Worker untuk peta agent: batch yang berjalan, atau thread terakhir tiap worker orkestrator.
 *  Worker yang belum pernah diberi tugas tampil sebagai node tanpa thread (id `profile:`). */
function mapWorkers(thread: AgentThread): AgentThread[] {
  const ids = batches.get(thread.id);
  if (ids) return threads.value.filter(item => ids.includes(item.id));
  return (teamWorkers(thread.orchestrator) ?? []).map(profile =>
    threads.value.find(item => item.parentId === thread.id && item.profile.id === profile.id)
      ?? { id: `profile:${profile.id}`, cwd: thread.cwd, title: "", profile });
}
const mapThread = (id: string) => !id.startsWith("profile:");
const mapState = (id: string) => mapThread(id) ? stateText(id) : t("Belum dipakai", "Not used yet");
const mapDot = (id: string) => mapThread(id) ? stateDot(id) : "bg-muted-foreground/45";
const mapWorking = (id: string) => !!(states[id]?.busy || states[id]?.connecting);

/** Hentikan semua worker batch ini; laporan "Tugas dihentikan." tetap dikirim ke koordinator. */
function stopWorkers(thread: AgentThread) {
  for (const id of batches.get(thread.id) ?? []) void chats.get(id)?.stop();
}

/** Agent yang sedang bekerja: koordinator, atau worker selama batch delegasi berjalan. */
function workingAgents(thread: AgentThread) {
  const ids = batches.get(thread.id);
  return ids ? threads.value.filter(item => ids.includes(item.id)).map(item => item.profile.name).join(", ") : thread.profile.name;
}
const agentLabel = (thread: AgentThread) =>
  thread.orchestrator ? `${thread.orchestrator.name} · ${workingAgents(thread)}` : thread.profile.name;

function stateText(id: string) {
  const state = states[id];
  if (state?.permission) return t("Menunggu izin", "Needs approval");
  if (state?.connecting) return t("Menghubungkan", "Connecting");
  if (batches.has(id)) return t("Worker bekerja", "Workers active");
  if (state?.busy) return t("Bekerja", "Working");
  if (state?.running) return t("Siap", "Ready");
  return t("Berhenti", "Stopped");
}

function stateDot(id: string) {
  const state = states[id];
  if (state?.permission) return "bg-warning";
  if (state?.connecting || state?.busy || batches.has(id)) return "bg-warning";
  if (state?.running) return "bg-success";
  return "bg-muted-foreground/45";
}
</script>

<template>
  <div class="mx-2 mb-2 flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border bg-card shadow-sm">
    <DefineThreadButton v-slot="{ thread, child }">
      <ContextActions :items="() => threadMenu(thread)">
        <Button
          variant="ghost"
          class="h-auto w-full min-w-0 flex-1 justify-start gap-2 rounded-md px-2 py-1.5 text-left"
          :aria-current="thread.id === selected ? 'page' : undefined"
          :class="thread.id === selected ? 'bg-accent text-accent-foreground hover:bg-accent' : 'hover:bg-accent/50'"
          @click="selectThread(thread)"
        >
          <span class="min-w-0 flex-1">
            <span class="block truncate text-[13px] leading-snug font-medium" :title="thread.title">{{ thread.title }}</span>
            <span
              class="flex items-center gap-1.5 text-[11px] leading-snug font-normal"
              :class="thread.id === selected ? 'text-accent-foreground/75' : 'text-muted-foreground'"
            >
              <span class="size-1.5 shrink-0 rounded-full" :class="stateDot(thread.id)" />
              <span class="truncate">{{ agentLabel(thread) }} · {{ stateText(thread.id) }}</span>
            </span>
          </span>
          <ShieldAlert v-if="states[thread.id]?.permission" class="size-3.5 shrink-0 text-warning" />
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
        </Button>
      </ContextActions>
    </DefineThreadButton>
    <header class="flex h-11 shrink-0 items-center gap-2 border-b px-3">
      <Button
        size="icon-sm"
        variant="ghost"
        class="-ml-1 size-7 text-muted-foreground"
        :aria-pressed="!projectsHidden"
        :aria-label="projectsHidden ? t('Tampilkan daftar proyek', 'Show projects') : t('Sembunyikan daftar proyek', 'Hide projects')"
        :title="projectsHidden ? t('Tampilkan daftar proyek', 'Show projects') : t('Sembunyikan daftar proyek', 'Hide projects')"
        @click="projectsHidden = !projectsHidden; peek = false"
        @mouseenter="peekOn"
        @mouseleave="peekOff"
      >
        <PanelLeftOpen v-if="projectsHidden" /><PanelLeftClose v-else />
      </Button>
      <Layers3 class="size-4 shrink-0 text-accent-foreground" />
      <h1 class="text-[15px] font-bold">Agent</h1>
      <span v-if="current" class="h-4 w-px shrink-0 bg-border" />
      <div id="agent-thread-header" class="flex min-w-0 flex-1 items-center" />
      <Button
        v-if="current"
        :size="gitBranch ? 'xs' : 'icon-sm'"
        :class="gitBranch ? 'h-7 max-w-44 gap-1.5 has-[>svg]:px-2' : 'size-7'"
        :variant="gitOpen ? 'secondary' : 'ghost'"
        :aria-pressed="gitOpen"
        :aria-label="gitBranch ? t(`Perubahan git (${gitBranch})`, `Git changes (${gitBranch})`) : t('Perubahan git', 'Git changes')"
        :title="gitBranch ? t(`Perubahan git · ${gitBranch}`, `Git changes · ${gitBranch}`) : t('Perubahan git', 'Git changes')"
        @click="gitOpen = !gitOpen"
      >
        <GitBranch v-if="gitBranch" class="size-3.5 shrink-0" />
        <GitCompareArrows v-else />
        <span v-if="gitBranch" class="truncate">{{ gitBranch }}</span>
      </Button>
      <Button
        size="icon-sm" class="size-7"
        :variant="browserOpen ? 'secondary' : 'ghost'"
        :disabled="!current"
        :aria-pressed="browserOpen"
        :aria-label="t('Browser frontend', 'Frontend browser')"
        :title="t('Browser frontend: tunjuk elemen ke agent', 'Frontend browser: point the agent at elements')"
        @click="browserOpen = !browserOpen"
      >
        <Globe />
      </Button>
    </header>
    <p v-if="storageError" role="alert" class="px-4 py-2 text-sm text-destructive">{{ t("Penyimpanan lokal penuh atau tidak tersedia.", "Local storage is full or unavailable.") }}</p>
    <div ref="workspace" class="relative flex min-h-0 min-w-0 flex-1 flex-col md:flex-row md:overflow-hidden">
      <aside
        v-show="(!projectsHidden || peek) && !fullBrowser"
        :class="projectsHidden && peek && 'absolute inset-y-0 left-0 z-30 shadow-xl bg-background md:border-r' || 'bg-secondary/15'"
        @mouseenter="peekOn"
        @mouseleave="peekOff"
        class="flex max-h-48 flex-col overflow-hidden border-b p-2.5 md:max-h-none md:w-[var(--agent-sidebar-w)] md:shrink-0 md:border-b-0"
        :style="{ '--agent-sidebar-w': `${clampedSidebarWidth}px` }"
      >
        <div class="flex shrink-0 items-center gap-0.5 pb-1 pl-2">
          <h2 class="flex-1 text-[10px] font-bold tracking-[1.2px] text-label uppercase">
            {{ t("Proyek", "Projects") }}
          </h2>
          <Button
            v-if="projects.size && !filteringProjects"
            size="icon-xs"
            variant="ghost"
            class="text-muted-foreground"
            :aria-label="anyOpen ? t('Ciutkan semua', 'Collapse all') : t('Bentangkan semua', 'Expand all')"
            :title="anyOpen ? t('Ciutkan semua', 'Collapse all') : t('Bentangkan semua', 'Expand all')"
            @click="setAll(!anyOpen)"
          >
            <ChevronsDownUp v-if="anyOpen" /><ChevronsUpDown v-else />
          </Button>
          <Button size="icon-xs" variant="ghost" class="text-muted-foreground" :aria-label="t('Thread baru', 'New thread')" :title="t('Thread baru', 'New thread')" @click="compose()"><Pencil /></Button>
        </div>
        <InputGroup class="mb-2 h-8 shrink-0 bg-background">
          <InputGroupAddon class="pl-2"><Search class="size-3.5" /></InputGroupAddon>
          <InputGroupInput
            ref="projectSearchInput"
            v-model="projectSearch"
            type="search"
            class="h-full min-w-0 text-xs [&::-webkit-search-cancel-button]:appearance-none"
            :aria-label="t('Cari proyek', 'Search projects')"
            :placeholder="t('Cari proyek…', 'Search projects…')"
            @keydown.esc.stop.prevent="clearProjectSearch"
          />
          <InputGroupAddon v-if="projectSearch" align="inline-end" class="pr-2">
            <InputGroupButton size="icon-xs" :aria-label="t('Hapus pencarian proyek', 'Clear project search')" @click="clearProjectSearch"><X /></InputGroupButton>
          </InputGroupAddon>
        </InputGroup>
        <p class="sr-only" role="status">{{ projectAnnouncement }}</p>
        <div ref="projectList" class="min-h-0 flex-1 space-y-1.5 overflow-y-auto">
          <p v-if="!projects.size" class="px-2 py-2 text-xs text-muted-foreground">{{ filteringProjects ? t("Tidak ada hasil.", "No results.") : t("Belum ada thread.", "No threads yet.") }}</p>
          <Collapsible
            v-for="([path, families], index) in projects"
            :key="path"
            :open="isOpen('p:' + path)"
            :data-agent-project="path"
            class="relative"
            :class="{
              'opacity-50': draggingProject === path,
              'before:pointer-events-none before:absolute before:inset-x-0 before:z-10 before:h-0.5 before:rounded-full before:bg-primary': projectDrop?.path === path,
              'before:top-0': projectDrop?.path === path && !projectDrop.after,
              'before:bottom-0': projectDrop?.path === path && projectDrop.after,
            }"
            @update:open="toggle('p:' + path)"
          >
            <ContextActions :items="() => projectMenu(path)">
              <div class="flex min-w-0 items-center gap-0.5">
                <CollapsibleTrigger as-child>
                  <Button
                    variant="ghost"
                    size="sm"
                    class="h-8 min-w-0 flex-1 justify-start gap-1.5 rounded-md px-2 text-left font-semibold text-foreground/90 hover:bg-accent/50"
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
                <DropdownMenu v-if="projects.size > 1">
                  <DropdownMenuTrigger as-child>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-xs"
                      class="shrink-0 cursor-grab touch-none select-none text-muted-foreground active:cursor-grabbing"
                      :aria-label="t(`Atur urutan ${projectName(path)}`, `Reorder ${projectName(path)}`)"
                      :title="t('Seret atau klik untuk mengatur urutan', 'Drag or click to reorder')"
                      @pointerdown="startProjectDrag($event, path)"
                      @pointermove="trackProjectDrag"
                      @pointerup="finishProjectDrag($event, true)"
                      @pointercancel="finishProjectDrag"
                      @lostpointercapture="finishProjectDrag"
                      @click.capture="preventClickAfterDrag"
                    ><GripVertical class="size-3.5" /></Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <DropdownMenuItem :disabled="index === 0" @select="moveProjectBy(path, -1)"><ArrowUp />{{ t("Pindah ke atas", "Move up") }}</DropdownMenuItem>
                    <DropdownMenuItem :disabled="index === projects.size - 1" @select="moveProjectBy(path, 1)"><ArrowDown />{{ t("Pindah ke bawah", "Move down") }}</DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </div>
            </ContextActions>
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
      <Button
        v-if="fullBrowser && chatHidden"
        variant="outline"
        class="absolute right-4 bottom-4 z-20 h-11 gap-2 rounded-full border bg-card pr-4 pl-1.5 text-card-foreground shadow-xl transition-transform hover:-translate-y-0.5 hover:bg-accent hover:text-accent-foreground active:translate-y-0 dark:bg-card dark:hover:bg-accent"
        :aria-label="t('Buka chat agent', 'Open the agent chat')"
        :title="t('Buka chat agent', 'Open the agent chat')"
        @click="chatHidden = false"
      >
        <span class="relative grid size-8 place-items-center rounded-full bg-primary text-primary-foreground">
          <MessageSquare class="size-4" />
          <span v-if="chatStatus" class="absolute -top-0.5 -right-0.5 flex size-2.5">
            <span class="absolute inline-flex size-full animate-ping rounded-full opacity-75" :class="chatStatus === 'ask' ? 'bg-warning' : 'bg-primary'" />
            <span class="relative inline-flex size-2.5 rounded-full ring-2 ring-card" :class="chatStatus === 'ask' ? 'bg-warning' : 'bg-primary'" />
          </span>
        </span>
        {{ chatStatus === "ask" ? t("Butuh izin", "Needs approval") : chatStatus === "work" ? t("Bekerja…", "Working…") : "Chat" }}
      </Button>
      <section
        v-show="!(fullBrowser && chatHidden)"
        class="flex min-h-0 min-w-0 flex-col"
        :class="fullBrowser ? 'absolute z-20 overflow-hidden rounded-xl border bg-card shadow-2xl' : 'flex-1'"
        :style="fullBrowser ? { left: `${floatRect.x}px`, top: `${floatRect.y}px`, width: `${floatRect.w}px`, height: `${floatRect.h}px` } : undefined"
      >
        <div
          v-if="fullBrowser"
          class="relative flex h-5 shrink-0 cursor-grab touch-none items-center justify-center border-b bg-secondary/50 text-muted-foreground select-none active:cursor-grabbing"
          :title="t('Geser untuk memindah · Klik 2x ke pojok kanan bawah', 'Drag to move · Double-click to dock bottom-right')"
          @pointerdown="grabFloat('move', $event)"
          @pointermove="dragFloat"
          @pointerup="floatDrag = null"
          @pointercancel="floatDrag = null"
          @dblclick="floatBox = { ...floatBox, x: -1, y: -1 }"
        >
          <GripHorizontal class="size-4" />
          <Button
            size="icon-xs"
            variant="ghost"
            class="absolute top-0 right-1 size-5"
            :aria-label="t('Ciutkan chat', 'Minimize chat')"
            :title="t('Ciutkan chat', 'Minimize chat')"
            @pointerdown.stop
            @dblclick.stop
            @click="chatHidden = true"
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
          :thread="item" :profiles="profiles" :visible="selected === item.id" :compact="fullBrowser" :tasks-open="tasksOpen"
          :workers="teamWorkers(item.orchestrator)" :delegating="batches.has(item.id)"
          @start-session="startThread(item)" @title="item.title = $event" @state="states[item.id] = $event" @failure="emit('failure')"
          @delegate="(tasks, cwd) => delegate(item, tasks, cwd)">
          <template #title>
            <Button v-if="item.parentId" size="icon-xs" variant="ghost" :aria-label="t('Ke thread induk', 'Go to parent thread')" :title="t('Ke thread induk', 'Go to parent thread')" @click="selectThreadById(item.parentId)"><CornerDownRight /></Button>
            <strong class="min-w-0 truncate text-sm" :title="item.title">{{ item.title }}</strong>
          </template>
          <template #actions>
            <Button v-if="item.orchestrator" variant="ghost" size="icon-sm" class="size-7" :aria-label="t('Peta agent', 'Agent map')" :title="t('Peta agent', 'Agent map')" @click="mapOpen = true"><Network /></Button>
            <Dialog v-if="item.orchestrator" v-model:open="mapOpen">
              <DialogContent class="gap-0 overflow-hidden p-0 sm:max-w-xl">
                <DialogTitle class="sr-only">{{ t("Peta agent", "Agent map") }}</DialogTitle>
                <DialogDescription class="sr-only">{{ t("Koordinator dan worker orkestrator beserta statusnya.", "The orchestrator lead and workers with their status.") }}</DialogDescription>
                <AgentMap class="rounded-none border-0" :lead="item" :workers="mapWorkers(item)" :state="mapState" :dot="mapDot" :working="mapWorking" :openable="mapThread"
                  @open="thread => { mapOpen = false; selectThread(thread); }" />
              </DialogContent>
            </Dialog>
            <Select :model-value="threadMode(item)" :disabled="states[item.id]?.busy || states[item.id]?.connecting || batches.has(item.id)" @update:model-value="async (id) => { if (await switchMode(item, String(id))) startThread(item); }">
              <SelectTrigger size="sm" class="data-[size=sm]:h-7 border-transparent shadow-none hover:bg-accent dark:bg-transparent" :aria-label="t('Ganti agent', 'Switch agent')" :title="t('Ganti agent; riwayat thread ikut dibawa', 'Switch agent; the thread history carries over')">
                <!-- Reka hanya menyalin teks item ke SelectValue, jadi logonya ditaruh di sini. -->
                <span v-if="item.orchestrator" class="flex min-w-0 items-center gap-1.5" :title="agentLabel(item)">
                  <Layers3 class="size-4" />{{ item.orchestrator.name }}
                  <span class="text-muted-foreground">·</span>
                  <AgentLogo v-if="!batches.has(item.id)" :name="item.profile.name" :command="item.profile.command" class="size-4" />
                  <span class="max-w-40 truncate">{{ workingAgents(item) }}</span>
                </span>
                <template v-else>
                  <AgentLogo :name="item.profile.name" :command="item.profile.command" class="size-4" />
                  <SelectValue />
                </template>
              </SelectTrigger>
              <SelectContent>
                <SelectGroup v-if="teamOptions.length && !item.parentId">
                  <SelectLabel>{{ t("Orkestrator", "Orchestrators") }}</SelectLabel>
                  <SelectItem v-for="option in teamOptions" :key="option.value" :value="option.value"><Layers3 class="size-4" />{{ option.orchestrator.name }}</SelectItem>
                </SelectGroup>
                <SelectGroup>
                  <SelectLabel v-if="teamOptions.length && !item.parentId">{{ t("Agent tunggal", "Individual agents") }}</SelectLabel>
                  <SelectItem v-for="p in profiles" :key="p.id" :value="p.id"><AgentLogo :name="p.name" :command="p.command" class="size-4" />{{ p.name }}</SelectItem>
                </SelectGroup>
              </SelectContent>
            </Select>
          </template>
          <template #delegation>
            <div class="grid gap-2">
              <AgentMap :lead="item" :workers="mapWorkers(item)" :state="mapState" :dot="mapDot" :working="mapWorking" @open="selectThread" />
              <Button variant="outline" size="sm" class="justify-self-start" @click="stopWorkers(item)"><Square />{{ t("Hentikan worker", "Stop workers") }}</Button>
            </div>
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
      <!-- Pertahankan viewport tab di latar belakang agar tool browser tetap dapat membaca halaman. -->
      <AgentBrowser
        v-for="{ id, session } in mountedBrowsers"
        :key="id"
        :ref="el => setBrowser(id, el)"
        v-model="session.tabs"
        :visible="id === selected"
        :aria-hidden="id !== selected || undefined"
        :inert="id !== selected || undefined"
        :full="browserFull"
        class="border-t md:border-t-0"
        :class="[
          id !== selected && 'pointer-events-none invisible absolute right-0 top-0 w-full',
          browserFull
            ? (id === selected ? 'min-h-0 flex-1' : 'h-full')
            : ['h-[50vh] md:w-[var(--agent-browser-w)] md:shrink-0', id === selected ? 'md:h-auto' : 'md:h-full'],
          (draggingBrowser || draggingGit || draggingSidebar || floatDrag) && '[&_iframe]:pointer-events-none',
        ]"
        :style="{ '--agent-browser-w': `${clampedBrowserWidth}px` }"
        @pick="pick => { if (id === selected) chats.get(id)?.attach(pick); }"
        @close="setBrowserOpen(id, false)"
        @toggle-full="browserFull = !browserFull"
      />
      <div
        v-if="gitOpen && current && !fullBrowser"
        role="separator"
        aria-orientation="vertical"
        :aria-label="t('Ubah lebar panel Git', 'Resize Git panel')"
        :title="t('Geser untuk ubah lebar · Klik 2x untuk reset', 'Drag to resize · Double-click to reset')"
        class="relative z-10 -mx-1 hidden w-2 shrink-0 cursor-col-resize touch-none select-none before:absolute before:inset-y-0 before:left-1/2 before:w-px before:-translate-x-1/2 before:transition-colors md:block"
        :class="draggingGit ? 'before:w-0.5 before:bg-primary' : 'before:bg-border hover:before:w-0.5 hover:before:bg-primary/70'"
        @mousedown.prevent
        @pointerdown="grabGit"
        @pointermove="dragGit"
        @pointerup="draggingGit = false"
        @pointercancel="draggingGit = false"
        @dblclick="gitWidth = 420"
      />
      <AgentGit
        v-if="gitOpen && current && !fullBrowser"
        :cwd="current.cwd"
        class="h-[50vh] border-t md:h-auto md:w-[var(--agent-git-w)] md:shrink-0 md:border-t-0 md:border-l-0"
        :style="{ '--agent-git-w': `${clampedGitWidth}px` }"
        @branch="(name, cwd) => { gitBranches[cwd] = name; }"
        @close="gitOpen = false"
      />
    </div>

    <Dialog v-model:open="dialog">
      <DialogContent :aria-describedby="undefined" class="max-h-[85vh] overflow-auto">
        <DialogHeader>
          <DialogTitle>{{ t("Thread baru", "New thread") }}</DialogTitle>
          <DialogDescription>
            {{ t("Pilih agent atau orkestrator dan folder proyek yang akan dikerjakan.", "Choose an agent or orchestrator and the project folder to work in.") }}
          </DialogDescription>
        </DialogHeader>
        <form class="grid gap-4" @submit.prevent="createThread(profileId, folder, task)">
          <Field class="gap-1.5"><FieldLabel for="thread-agent">Agent</FieldLabel>
            <Select v-model="profileId" @update:model-value="selectThreadProfile">
              <SelectTrigger id="thread-agent" class="w-full"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectGroup v-if="teamOptions.length">
                  <SelectLabel>{{ t("Orkestrator", "Orchestrators") }}</SelectLabel>
                  <SelectItem v-for="option in teamOptions" :key="option.value" :value="option.value"><Layers3 class="size-4" />{{ option.orchestrator.name }}</SelectItem>
                </SelectGroup>
                <SelectGroup>
                  <SelectLabel v-if="teamOptions.length">{{ t("Agent tunggal", "Individual agents") }}</SelectLabel>
                  <SelectItem v-for="p in profiles" :key="p.id" :value="p.id">
                    <AgentLogo :name="p.name" :command="p.command" class="size-4" />{{ p.name }}
                  </SelectItem>
                </SelectGroup>
              </SelectContent>
            </Select>
          </Field>
          <Field class="gap-1.5"><FieldLabel for="thread-folder">{{ t("Folder kerja", "Working folder") }}</FieldLabel>
            <div class="flex gap-2">
              <div class="relative min-w-0 flex-1">
                <Folder class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
                <Input id="thread-folder" v-model="folder" class="pl-9 font-mono text-[13px]" spellcheck="false" placeholder="~" />
              </div>
              <Button type="button" variant="outline" @click="browse()"><FolderOpen />{{ t("Pilih", "Browse") }}</Button>
            </div>
          </Field>
          <SwitchField id="thread-worktree" v-model="worktree" :label="t('Git worktree terpisah', 'Separate git worktree')"
            :description="t('Thread bekerja di branch vanta/… dan folder sendiri, sehingga folder utama tidak berubah.', 'The thread works on a vanta/… branch in its own folder, so the main folder stays unchanged.')" />
          <Field class="gap-1.5"><FieldLabel for="thread-task">{{ t("Pesan pertama", "First message") }}<span class="font-normal text-muted-foreground">({{ t("opsional", "optional") }})</span></FieldLabel>
            <Textarea id="thread-task" v-model="task" rows="4" class="resize-none" :placeholder="t('Mis. Jelaskan struktur proyek ini', 'E.g. Explain this project structure')" />
          </Field>
          <DialogFooter>
            <Button type="button" variant="outline" @click="dialog = false">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="!profileId">{{ t("Mulai thread", "Start thread") }}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  </div>
</template>
