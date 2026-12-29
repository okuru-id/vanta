<script setup lang="ts">
import { homeDir } from "@tauri-apps/api/path";
import TableFilters from "@/components/TableFilters.vue";
import { useFavoriteFilter, useFilter, useGroupFilter } from "@/lib/tableFilters";
import AppLogo from "@/components/AppLogo.vue";
import AppTooltip from "@/components/AppTooltip.vue";
import GlobalSearchTrigger from "@/components/global-search/GlobalSearchTrigger.vue";
import { agentProfiles, isSignedOut } from "@/lib/agentThreads";
import { useSnippets } from "@/lib/snippets";
import type { Command, HistoryEntry, FileContext, FileItem, FileSearchBatch, FileSearchFolder, Operation, Resources, Scope, SearchResult, SearchTarget } from "@/lib/global-search/types";
import type { AgentThread } from "@/lib/agentThreads";
import { dbGet, dbSet, prepareForSleep, useDb } from "@/lib/db";
import { reportActivity, type ConnectionLogLine } from "@/lib/activityIpc";
import { useWorkspaceSidebarWidth } from "@/lib/workspaceSidebarWidth";
import { computed, defineAsyncComponent, nextTick, onMounted, onUnmounted, reactive, ref, shallowRef, watch } from "vue";
import { getIdentifier, getVersion } from "@tauri-apps/api/app";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "vue-sonner";
import { notify } from "@/lib/notify";
import {
  Folder, Container, Braces, LockKeyhole, KeyRound,
  ArrowLeft,
  ArrowUp,
  ArrowDown,
  ArrowDownToLine,
  Search, Server, ArrowUpRight,
  ArrowUpDown,
  Check,
  Columns2,
  Download,
  FileDown,
  LoaderCircle,
  LayoutGrid,
  ChevronDown,
  Cog,
  Workflow,
  Network,
  Route,
  Plus,
  RefreshCw,
  Rows2,
  ScrollText,
  Send,
  Settings2,
  ShieldCheck,
  ShieldOff,
  Timer,
  Sparkles,
  SquareTerminal,
  Terminal,
  SquareX,
  CopyPlus,
  Pencil,
  Upload,
  PanelLeftClose,
  PanelLeftOpen,
  X,
  EyeOff,
  RotateCcw,
} from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Badge } from "@/components/ui/badge";
import { Field, FieldDescription, FieldGroup, FieldLabel, FieldSeparator } from "@/components/ui/field";
import { Tabs, TabsTrigger } from "@/components/ui/tabs";
import AnimatedTabsList from "@/components/AnimatedTabsList.vue";
import SettingRow from "@/components/SettingRow.vue";
import SpinIcon from "@/components/SpinIcon.vue";
import CodexPetSprite from "@/components/CodexPetSprite.vue";
import vantaCatSheet from "@/assets/vanta-cat.webp";
import vantaRobotCatSheet from "@/assets/vanta-robot-cat.webp";
import { petSheet, type CodexPose } from "@/lib/pets";
import SwitchField from "@/components/SwitchField.vue";
import { Toaster } from "@/components/ui/sonner";
import { Alert, AlertDescription } from "@/components/ui/alert";
import ConfirmDialog from "@/components/ConfirmDialog.vue";
import CommandPalette from "@/components/global-search/CommandPalette.vue";
import LockScreen from "@/components/LockScreen.vue";
import MasterPasswordSettings from "@/components/MasterPasswordSettings.vue";
import DatabaseBackupSettings from "@/components/DatabaseBackupSettings.vue";
import { locked } from "@/lib/master";
import { listenWorkspaceTools } from "@/lib/workspaceTools";
import ContextActions from "@/components/ContextActions.vue";
import ConnectionTable from "@/components/ConnectionTable.vue";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import TabStrip from "@/components/TabStrip.vue";
import WorkspaceSidebarSections from "@/components/WorkspaceSidebarSections.vue";
import GroupPicker from "@/components/GroupPicker.vue";
import { manualPlaces } from "@/lib/geo";
import { chatCache } from "@/lib/byteCache";
import AgentWorkspace from "@/components/AgentWorkspace.vue";
import FortiForm from "@/components/FortiForm.vue";
import FontPicker from "@/components/FontPicker.vue";
import AppearanceThemePicker from "@/components/AppearanceThemePicker.vue";
import KindIcon from "@/components/KindIcon.vue";
import SshForm from "@/components/SshForm.vue";
import ShortcutSettings from "@/components/ShortcutSettings.vue";
import { isRecordingShortcut, matchesShortcut, shortcutLabel } from "@/lib/shortcuts";
import TransferForm from "@/components/TransferForm.vue";
import WireguardForm from "@/components/WireguardForm.vue";
import OpenvpnForm from "@/components/OpenvpnForm.vue";
import NetbirdForm from "@/components/NetbirdForm.vue";
import { createReusableTemplate, until, useDocumentVisibility, useElementSize, useEventListener, useTimeoutFn, useWindowSize } from "@vueuse/core";
import TerminalPasswordDialog from "@/components/TerminalPasswordDialog.vue";
import { Separator } from "@/components/ui/separator";
import WindowControls from "@/components/WindowControls.vue";
import TerminalSshMenu from "@/components/TerminalSshMenu.vue";
import AgentTasks from "@/components/AgentTasks.vue";
import ResourceFooter from "@/components/ResourceFooter.vue";
import TailscaleForm from "@/components/TailscaleForm.vue";
import { confirm } from "@/lib/confirm";
import { textMenu, type MenuEntry } from "@/lib/context-menu";
import { isLinux, isMac } from "@/lib/os";

const isDevBuild = ref(import.meta.env.DEV);
const appName = computed(() => isDevBuild.value ? "Vanta Dev" : "Vanta");
import ConnectionKindPicker from "@/components/ConnectionKindPicker.vue";
import type { TerminalContext } from "@/lib/terminalAgent";
import { closePane, paneDirs, paneSessions, newTab, restoreTab, saveLocalTabs, tabTitle, splitPane, type SavedTab, type TermTab } from "@/lib/split";
import { proxyAgentNames, type ProxyAgentLaunch } from "@/lib/proxy-apps";
import { FONT_SIZES, WINDOW_RADII, fontLigatures, fontSize, setFontLigatures, setFontSize, type FontSize, isMonoFont, setWindowBorder, setWindowRadius, windowBorder, windowRadius, type WindowRadius } from "@/lib/theme";
import { THEMES, termConfig } from "@/lib/terminal";
import { lang, setLang, t, type Lang } from "@/lib/i18n";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import {
  KINDS,
  PHASE_DOT,
  PHASE_TEXT,
  connectionUnavailableMessage,
  supportsConnectionKind,
  emptyProfile,
  endpoint,
  isFullTunnel,
  type Kind,
  type NbStatus,
  type Phase,
  type Profile,
  type Snapshot,
  type TailAccount,
  type TsStatus,
  type Transfer,
} from "@/types";

interface Imported {
  profile: Profile;
  password: string | null;
  warnings: string[];
}

interface Activity {
  title: string;
  desc: string;
  time: string;
  tone: "ok" | "err" | "muted";
  icon?: "vpn" | "agent" | "terminal";
}

/** Program yang dibutuhkan satu tipe koneksi. */
interface RequiredApp {
  kind: Kind;
  package: string;
  installed: boolean;
}

type View = "docker" | "proxy" | "vpn" | "files" | "snippets" | "vault" | "keys" | "preferences" | "overview" | "connections" | "ssh" | "local" | "agent" | "orchestrators" | "logs" | "detail" | "terminal" | "transfer";

const CONNECTION_LOG_LIMIT = 500;
const ACTIVE: Phase[] = ["connecting", "connected", "reconnecting", "disconnecting"];
const workspaceTools = [
  { view: "overview", icon: LayoutGrid, group: "main" },
  { view: "agent", icon: Sparkles, group: "main" },
  { view: "local", icon: Terminal, group: "main" },
  { view: "orchestrators", icon: Workflow, group: "main" },
  { view: "connections", icon: Network, group: "network" },
  { view: "vpn", icon: ShieldCheck, group: "network" },
  { view: "proxy", icon: Route, group: "network" },
  { view: "ssh", icon: SquareTerminal, group: "server" },
  { view: "docker", icon: Container, group: "server" },
  { view: "files", icon: Folder, group: "server" },
  { view: "snippets", icon: Braces, group: "server" },
  { view: "vault", icon: LockKeyhole, group: "security" },
  { view: "keys", icon: KeyRound, group: "security" },
  { view: "logs", icon: ScrollText, group: "system" },
] as const;
const preferencesNav = { view: "preferences" as View, icon: Cog };
const PetChooser = defineAsyncComponent(() => import("@/components/PetChooser.vue"));
const AgentSettings = defineAsyncComponent(() => import("@/components/AgentSettings.vue"));
const AgentOrchestratorSettings = defineAsyncComponent(() => import("@/components/AgentOrchestratorSettings.vue"));
const ActivityLogPanel = defineAsyncComponent(() => import("@/components/ActivityLogPanel.vue"));
const OverviewDashboard = defineAsyncComponent(() => import("@/components/OverviewDashboard.vue"));
const WorkspaceDocker = defineAsyncComponent(() => import("@/components/WorkspaceDocker.vue"));
const WorkspaceFiles = defineAsyncComponent(() => import("@/components/WorkspaceFiles.vue"));
const WorkspaceVault = defineAsyncComponent(() => import("@/components/WorkspaceVault.vue"));
const WorkspaceKeys = defineAsyncComponent(() => import("@/components/WorkspaceKeys.vue"));
const WorkspaceSnippets = defineAsyncComponent(() => import("@/components/WorkspaceSnippets.vue"));
const SplitTerminal = defineAsyncComponent(() => import("@/components/SplitTerminal.vue"));
const TerminalSettings = defineAsyncComponent(() => import("@/components/TerminalSettings.vue"));
const RemoteAccessSettings = defineAsyncComponent(() => import("@/components/RemoteAccessSettings.vue"));
const WorkspaceProxy = defineAsyncComponent(() => import("@/components/WorkspaceProxy.vue"));
const preferenceTab = ref("general");
const remoteTab = ref<"browser" | "telegram">("browser");
/** Data terenkripsi dihapus dari layar kunci: muat ulang supaya daftar di memori ikut kosong. */
const reloadPage = () => location.reload();
const startPage = useDb<"connections" | "overview" | "vpn" | "ssh" | "agent" | "local">("vanta-start-page", "agent");
const vaultTimeout = useDb("vanta-vault-hide-seconds", 30);
const preferencePages = computed(() => ({
  general:t("Umum","General"), terminal:"Terminal", agent:"Agent", appearance:t("Tampilan","Appearance"),
  remote:t("Akses HP","Phone access"), shortcuts:t("Pintasan","Shortcuts")
}));
const defaultKey = useDb("vanta-default-key", "");
const taskNotifications = useDb("vanta-task-notifications", true);
const taskNotificationSound = useDb("vanta-task-notification-sound", true);
function title(v: View) {
  if (v === "detail") v = listView.value;
  return {
    docker: "Docker", proxy: "Proxy", vpn: "VPN", files: t("File", "Files"), snippets:"Snippets", vault:"Vault", keys:t("Kunci SSH","SSH keys"), preferences:t("Pengaturan","Settings"),
    overview: t("Ringkasan", "Overview"),
    connections: t("Koneksi", "Connections"),
    ssh: "SSH",
    local: "Terminal",
    agent: t("Agent", "Agent"),
    orchestrators: t("Orkestrator", "Orchestrators"),
    logs: "Log",
    terminal: t("Pengaturan terminal", "Terminal settings"),
    transfer: t("Transfer file (SCP)", "Transfer files (SCP)"),
  }[v];
}

const view = ref<View>(startPage.value);
const desktopReady = ref(false);
const proxyNeedsUi = ref(false);
const orchestratorNeedsUi = ref(false);
const resumableViews = new Set<View>(["agent", "overview", "vpn", "connections", "ssh", "logs", "local"]);
const remoteSettingsOpen = computed(() => !locked.value && view.value === "preferences" && preferenceTab.value === "remote");
const telegramSettingsOpen = computed(() => remoteSettingsOpen.value && remoteTab.value === "telegram");
watch(remoteSettingsOpen, open => {
  if (!open) remoteTab.value = "browser";
});
const documentVisibility = useDocumentVisibility();
// Bila WebKit melaporkan jendela tersembunyi sejak awal (autostart --hidden), jangan
// anggap UI langsung terlihat sebelum pengecekan isVisible() selesai.
const inTray = ref(documentVisibility.value === "hidden");
const uiVisible = computed(() => !inTray.value && documentVisibility.value !== "hidden");
// Only a real tray hide starts sleep. Minimizing or switching workspaces does not.
const traySleep = ref<"awake" | "light" | "deep">("awake");
watch(inTray, (hidden, _, onCleanup) => {
  traySleep.value = "awake";
  if (!hidden) return;
  const light = setTimeout(() => {
    traySleep.value = "light";
    chatCache.clear();
  }, 30_000);
  const deep = setTimeout(() => { traySleep.value = "deep"; }, 120_000);
  onCleanup(() => { clearTimeout(light); clearTimeout(deep); });
}, { immediate: true, flush: "sync" });
const trayListener = listen<boolean>("main-in-tray", e => { inTray.value = e.payload; });
onUnmounted(() => void trayListener.then(off => off()));
onMounted(async () => {
  await trayListener;
  const visible = await getCurrentWindow().isVisible().catch(() => undefined);
  if (typeof visible === "boolean") inTray.value = !visible;
});
useEventListener(window, "focus", () => { inTray.value = false; });
const searchScope = ref<Scope>("all");
const searchFolder = shallowRef<FileSearchFolder>();
const searchTargetRow = ref<SearchTarget>();
const fileTarget = ref<{ file: FileItem; reveal: boolean }>();
const filesWorkspace = ref<InstanceType<typeof WorkspaceFiles>>();
const snippets = useSnippets();
function openSearch(scope: Scope = "all", folder?: FileSearchFolder) {
  if (locked.value || commandPaletteOpen.value || document.querySelector('[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]')) return;
  searchScope.value = scope;
  searchFolder.value = folder;
  commandPaletteOpen.value = true;
}
const commandPaletteOpen = ref(false);
watch(locked, active => {
  if (!active) return;
  commandPaletteOpen.value = false;
  searchFolder.value = undefined;
  searchTargetRow.value = fileTarget.value = undefined;
});
const lastUsed = useDb<Record<string, number>>("vanta-last-used", {});
const favorites = useDb<string[]>("vanta-favorites", []);
function toggleFavorite(id: string) {
  favorites.value = favorites.value.includes(id) ? favorites.value.filter(x => x !== id) : [...favorites.value, id];
}
const topBarWindow = getCurrentWindow();
const topBarControls = [
  "button", "input", "label", "textarea", "select", "a[href]", "summary",
  "[role=button]", "[role=link]", "[role=menuitem]", "[role=tab]", "[role=combobox]",
  "[contenteditable]:not([contenteditable=false])", "[tabindex]", "[data-window-no-drag]",
].join(",");
const MODAL_OVERLAY_SELECTOR = '[data-slot="dialog-overlay"], [data-slot="alert-dialog-overlay"]';
let suppressTopBarClick = false;
function hasOpenModal() {
  return !!document.querySelector(MODAL_OVERLAY_SELECTOR);
}
function onTopBarPointerDown(event: PointerEvent) {
  suppressTopBarClick = false;
  if (!hasOpenModal()) return;
  const target = event.target;
  const header = event.currentTarget;
  if (!(target instanceof Element) || !(header instanceof HTMLElement)) return;
  if (target.closest("[data-window-controls]")) return;
  const control = target.closest(topBarControls);
  if (control && header.contains(control)) {
    suppressTopBarClick = true;
    const clear = () => {
      window.setTimeout(() => { suppressTopBarClick = false; }, 0);
    };
    window.addEventListener("pointerup", clear, { once: true });
    window.addEventListener("pointercancel", clear, { once: true });
    return;
  }
  // Geser jendela dari area kosong header tidak menutup modal yang terbuka.
  event.stopPropagation();
}
function onTopBarMouseDownCapture(event: MouseEvent) {
  if (!suppressTopBarClick) return;
  event.preventDefault();
}
function onTopBarClickCapture(event: MouseEvent) {
  if (!suppressTopBarClick && !hasOpenModal()) return;
  const target = event.target;
  if (target instanceof Element && target.closest("[data-window-controls]")) return;
  suppressTopBarClick = false;
  event.preventDefault();
  event.stopPropagation();
}
function moveWindowFromTopBar(event: MouseEvent) {
  if (event.defaultPrevented || event.button !== 0 || event.buttons !== 1
    || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
  const target = event.target;
  const header = event.currentTarget;
  if (!(target instanceof Element) || !(header instanceof HTMLElement)) return;
  const control = target.closest(topBarControls);
  if (control && header.contains(control)) return;
  // Start on the native mouse press, outside controls, including nested title text.
  // data-tauri-drag-region alone matches the exact hit element, not its children.
  if (event.detail > 2) return;
  event.preventDefault();
  const action = event.detail === 2 ? topBarWindow.toggleMaximize() : topBarWindow.startDragging();
  void action.catch(error => console.warn("Top bar window action failed:", error));
}

// Menu bawaan WebKit (Back, Reload, dll) tidak dipakai, juga di luar area yang punya menu sendiri.
useEventListener(window, "contextmenu", (e) => e.preventDefault());
/** Capture agar pintasan global ditangani sebelum input di terminal atau editor. */
useEventListener(window, "keydown", (event: KeyboardEvent) => {
  if (locked.value || event.keyCode === 229 || isRecordingShortcut(event)) return;
  if (matchesShortcut("commandPalette", event)) {
    if (!commandPaletteOpen.value && document.querySelector('[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]')) return;
    event.preventDefault();
    event.stopPropagation();
    if (!event.repeat) openSearch("actions");
    return;
  }
  if (commandPaletteOpen.value || !matchesShortcut("switchWorkspace", event)) return;
  if (document.querySelector("[data-vanta-file-editor]") || (event.target instanceof HTMLElement && event.target.closest("[data-thread-code-editor]"))) return;
  event.preventDefault();
  event.stopPropagation();
  openMenu(view.value === "agent" ? "local" : "agent");
}, { capture: true });
useEventListener(window, "keydown", (event: KeyboardEvent) => {
  if (locked.value || commandPaletteOpen.value || event.keyCode === 229 || isRecordingShortcut(event) || !matchesShortcut("sidebarSearch", event)) return;
  if (document.querySelector('[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]')) return;
  if (document.querySelector("[data-vanta-file-editor]") || (event.target instanceof HTMLElement && event.target.closest(".xterm,[data-thread-code-editor]"))) return;
  event.preventDefault();
  if (!event.repeat) openSearch();
});
const profiles = ref<Profile[]>([]);
const selectedId = ref("");
/** Salinan profil yang sedang diedit; null saat memilih tipe koneksi baru. */
const form = ref<Profile | null>(null);
const connectionLogProfileId = computed(() => view.value === "detail" && form.value?.kind !== "ssh" ? form.value?.id : undefined);
/** Menu asal halaman detail. */
const listView = computed(() => (form.value?.kind === "ssh" ? "ssh" : "connections"));
/** Halaman asal pengaturan terminal dan transfer file. */
const backTo = ref<View>("ssh");
/** Menu yang disorot di sidebar. */
const menu = computed(() => {
  if (view.value === "detail") return listView.value;
  if (view.value !== "terminal" && view.value !== "transfer") return view.value;
  return backTo.value === "local" ? "local" : "ssh";
});
const savedJson = ref("");
const secret = ref("");
const savedSecret = ref("");
const formKey = ref(0);
const formOutdated = ref(false);
const cardError = ref("");
const info = ref("");

/** Semua sesi tampil di Terminal. Menu SSH hanya menampilkan daftar server. */
const terms = ref<TermTab[]>([]);
const pickedTerm = ref(0);
const termKind = (tab: TermTab) => (tab.id ? "ssh" : "local");
const termKey = computed({
  get: () => view.value === "local" ? pickedTerm.value : 0,
  set: (key) => { if (view.value === "local") pickedTerm.value = key; },
});
const shownTerm = computed(() => terms.value.find((x) => x.key === termKey.value));
const agentWorkspace = ref<{
  $el: HTMLElement;
  askFromTerminal: (text: string, cwd: string, home: string, context?: TerminalContext) => void;
  canSleep: () => boolean;
  activeThreads: AgentThread[];
  footer: InstanceType<typeof AgentWorkspace>["footer"];
  compose: (dir?: string, separate?: boolean, agent?: string) => void;
  current?: AgentThread;
  editorOpen: boolean;
  studioShown: boolean;
  fullBrowser: boolean;
  browserInset: number;
  runningIds: string[];
  selectThreadById: (id: string, revealChat?: boolean) => void;
} | null>(null);
const tasksOpen = ref(false);
watch(view, async (v) => {
  reportActivity("menu", { action: v });
  if (v !== "agent") return;
  await nextTick();
  // Kotak chat thread yang tampil; thread lain tersembunyi dengan v-show.
  const box = [...(agentWorkspace.value?.$el.querySelectorAll<HTMLElement>("textarea[role=combobox]") ?? [])].find((x) => x.offsetParent);
  box?.focus();
});
const harnessApps = new Set(["codex", "claude", "gemini", "opencode", "aider", "agy", "copilot", "cursor-agent", "pi"]);
/** Keadaan menu Agent. */
const agent = reactive({ running: false, busy: false, count: 0, waiting: false });
/** Pengaturan pet (Pengaturan > Tampilan). */
const PET_SIZES = { small: { rem: 4.5, label: ["Kecil", "Small"] }, medium: { rem: 6, label: ["Sedang", "Medium"] }, large: { rem: 7.5, label: ["Besar", "Large"] } } as const;
type PetSize = keyof typeof PET_SIZES;
/** Detik diam sebelum pet tidur; 0 = tidak pernah. */
const PET_NAPS = [30, 60, 300, 0] as const;
const PET_SPEEDS = [0.5, 0.75, 1, 1.5, 2] as const;
type PetSpeed = typeof PET_SPEEDS[number];
const petShown = useDb("vanta-pet", false);
const petSize = useDb<PetSize>("vanta-pet-size", "medium");
const petRobot = useDb("vanta-pet-robot", true);
const petNap = useDb<number>("vanta-pet-nap", 60);
const petAnimate = useDb("vanta-pet-animate", true);
const petSpeed = useDb<PetSpeed>("vanta-pet-speed", 1);
const petRate = computed(() => PET_SPEEDS.includes(petSpeed.value) ? petSpeed.value : 1);
/** Pet Codex yang dipakai ("" = kucing Vanta) dan spritesheet-nya. */
const petSkin = useDb<string>("vanta-pet-skin", "");
const petSheetUrl = ref("");
watch(petSkin, (id) => {
  if (!id) return void (petSheetUrl.value = "");
  petSheet(id).then((url) => { if (petSkin.value === id) petSheetUrl.value = url; }).catch((e) => {
    console.warn("pet", e);
    if (petSkin.value === id) petSheetUrl.value = "";
  });
}, { immediate: true });
const petWave = useTimeoutFn(() => {}, () => 1600 / petRate.value, { immediate: false });
const petJump = useTimeoutFn(() => {}, () => 600 / petRate.value, { immediate: false });
const petFailure = useTimeoutFn(() => {}, () => 1800 / petRate.value, { immediate: false });
const petReview = useTimeoutFn(() => {}, () => 1800 / petRate.value, { immediate: false });
watch(() => agent.busy, (busy) => {
  if (busy) petReview.stop();
  else {
    resetPetStandby();
    petReview.start();
  }
});
const napLabel = (n: number) => n === 0 ? t("Tidak pernah", "Never") : n < 60 ? t(`${n} detik`, `${n} seconds`) : n === 60 ? t("1 menit", "1 minute") : t(`${n / 60} menit`, `${n / 60} minutes`);
const robotPet = computed(() => {
  if (!petRobot.value) return false;
  if (view.value === "agent") return agent.running;
  const tab = shownTerm.value;
  return !!tab && harnessApps.has(tab.apps[tab.pane]?.toLowerCase());
});
const displayedPetSheet = computed(() => petSheetUrl.value || (robotPet.value ? vantaRobotCatSheet : vantaCatSheet));
/** Server untuk halaman transfer file. */
const transferHost = ref<Profile | null>(null);
const showTerm = computed(() => termKey.value !== 0);
const terminalAgentOpen = ref(false);
const workspaceSplit = ref<HTMLElement | null>(null);
const { width: workspaceSplitWidth, height: workspaceSplitHeight } = useElementSize(workspaceSplit);
const terminalAgentWide = computed(() => (workspaceSplitWidth.value || windowWidth.value) >= 768);
const DEFAULT_TERMINAL_AGENT_WIDTH = 420;
const DEFAULT_TERMINAL_AGENT_HEIGHT = 320;
const terminalAgentWidth = useDb("vanta-terminal-agent-width", DEFAULT_TERMINAL_AGENT_WIDTH);
const terminalAgentHeight = useDb("vanta-terminal-agent-height", DEFAULT_TERMINAL_AGENT_HEIGHT);
const draggingTerminalAgent = ref(false);
function clampTerminalAgentWidth(width: number) {
  const room = workspaceSplitWidth.value || windowWidth.value || 1024;
  return Math.round(Math.max(300, Math.min(Math.max(300, Math.min(840, room - 260)), width)));
}
function clampTerminalAgentHeight(height: number) {
  const room = workspaceSplitHeight.value || 640;
  return Math.round(Math.max(180, Math.min(Math.max(180, room - 160), height)));
}
const clampedTerminalAgentWidth = computed(() => clampTerminalAgentWidth(Number(terminalAgentWidth.value) || DEFAULT_TERMINAL_AGENT_WIDTH));
const clampedTerminalAgentHeight = computed(() => clampTerminalAgentHeight(Number(terminalAgentHeight.value) || DEFAULT_TERMINAL_AGENT_HEIGHT));
const terminalAgentStyle = computed(() => {
  if (!terminalAgentOpen.value) return undefined;
  return terminalAgentWide.value
    ? { width: `${clampedTerminalAgentWidth.value}px` }
    : { height: `${clampedTerminalAgentHeight.value}px` };
});
let terminalAgentStartPos = 0;
let terminalAgentStartSize = DEFAULT_TERMINAL_AGENT_WIDTH;
function grabTerminalAgent(e: PointerEvent) {
  (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  terminalAgentStartPos = terminalAgentWide.value ? e.clientX : e.clientY;
  terminalAgentStartSize = terminalAgentWide.value ? clampedTerminalAgentWidth.value : clampedTerminalAgentHeight.value;
  draggingTerminalAgent.value = true;
}
function dragTerminalAgent(e: PointerEvent) {
  if (!draggingTerminalAgent.value || !(e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) return;
  if (terminalAgentWide.value) {
    terminalAgentWidth.value = clampTerminalAgentWidth(terminalAgentStartSize - (e.clientX - terminalAgentStartPos));
  } else {
    terminalAgentHeight.value = clampTerminalAgentHeight(terminalAgentStartSize - (e.clientY - terminalAgentStartPos));
  }
}
function resetTerminalAgentSize() {
  if (terminalAgentWide.value) terminalAgentWidth.value = DEFAULT_TERMINAL_AGENT_WIDTH;
  else terminalAgentHeight.value = DEFAULT_TERMINAL_AGENT_HEIGHT;
}
function onTerminalAgentSeparatorKey(e: KeyboardEvent) {
  if (terminalAgentWide.value) {
    if (matchesShortcut("panelWider", e) || e.key === "ArrowLeft") terminalAgentWidth.value = clampTerminalAgentWidth(clampedTerminalAgentWidth.value + 16);
    else if (matchesShortcut("panelNarrower", e) || e.key === "ArrowRight") terminalAgentWidth.value = clampTerminalAgentWidth(clampedTerminalAgentWidth.value - 16);
    else if (matchesShortcut("panelReset", e)) terminalAgentWidth.value = DEFAULT_TERMINAL_AGENT_WIDTH;
    else return;
  } else {
    if (e.key === "ArrowUp") terminalAgentHeight.value = clampTerminalAgentHeight(clampedTerminalAgentHeight.value + 16);
    else if (e.key === "ArrowDown") terminalAgentHeight.value = clampTerminalAgentHeight(clampedTerminalAgentHeight.value - 16);
    else if (matchesShortcut("panelReset", e)) terminalAgentHeight.value = DEFAULT_TERMINAL_AGENT_HEIGHT;
    else return;
  }
  e.preventDefault();
}
let terminalFocus: HTMLElement | null = null;
watch(termKey, () => {
  terminalAgentOpen.value = false;
  terminalFocus = null;
});
const agentPanelLabel = computed(() => terminalAgentOpen.value
  ? t("Sembunyikan panel Agent", "Hide Agent panel")
  : t("Tampilkan panel Agent", "Show Agent panel"));
let terminalRequest = 0;
const terminalBinding = ref<{ pane: number; session: number; target: string | null }>();
function shellTarget(session: number) {
  return invoke<string | null>("shell_ssh_target", { session });
}
// Only observe the pane while its Agent panel is open. A changed foreground
// connection must not keep a composer bound to the previous host or project.
watch([terminalAgentOpen, terminalBinding], ([open, binding], _, cleanup) => {
  if (!open || !binding) return;
  const { pane, session, target } = binding;
  let stopped = false;
  let timer: number;
  async function check() {
    const current = shownTerm.value?.id ? target : await shellTarget(session).catch(() => undefined);
    if (stopped) return;
    if (shownTerm.value?.pane !== pane || paneSessions.get(pane) !== session || current !== target) {
      closeTerminalAgent();
      return;
    }
    timer = window.setTimeout(check, 1200);
  }
  cleanup(() => { stopped = true; clearTimeout(timer); });
  void check();
});
async function askFromTerminal(text = "", pane = shownTerm.value?.pane) {
  const tab = shownTerm.value;
  if (!tab || pane == null) return;
  const request = ++terminalRequest;
  const session = paneSessions.get(pane);
  if (!terminalAgentOpen.value) terminalFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  try {
    const host = shownHost.value;
    const target = tab.id
      ? host?.kind === "ssh" ? `profile ${host.user}@${host.host}:${host.port} id=${tab.id}` : `profile ${tab.id}`
      : session != null ? await shellTarget(session) : null;
    const [cwd, home] = await Promise.all([
      target ? invoke<string>("agent_ssh_dir", { target })
        : session != null ? invoke<string | null>("shell_cwd", { session }) : null,
      homeDir(),
    ]);
    if (request !== terminalRequest || tab !== shownTerm.value || session !== paneSessions.get(pane)) return;
    if (!cwd) toast.warning(t("Folder terminal tidak terbaca. Pilih folder kerja.", "Terminal folder unavailable. Choose a working folder."));
    terminalBinding.value = session == null ? undefined : { pane, session, target };
    const context = target && session != null ? { target, tab: tab.key, pane, session, profile: tab.id || undefined } : undefined;
    agentWorkspace.value?.askFromTerminal(text, cwd ?? "", home, context);
  } catch (err) {
    toast.error(t("Gagal menyiapkan folder Agent", "Could not prepare the Agent folder"), { description: String(err) });
  }
}
function closeTerminalAgent() {
  terminalRequest++;
  terminalAgentOpen.value = false;
  terminalFocus?.focus({ preventScroll: true });
  terminalFocus = null;
}

const snaps = ref<Record<string, Snapshot>>({});
const tsStatus = ref<TsStatus | null>(null);
const tsAccounts = ref<TailAccount[]>([]);
const nbStatus = ref<NbStatus | null>(null);
const nbProfiles = ref<string[]>([]);
/** id koneksi Tailscale yang sedang diproses ("*" = perintah akun). */
const meshBusy = ref("");
const authUrl = ref("");

const logs = ref<ConnectionLogLine[]>([]);
const resourceFooter = ref<InstanceType<typeof ResourceFooter> | null>(null);
const { height: footerHeight } = useElementSize(resourceFooter, undefined, { box: "border-box" });
const { width: windowWidth } = useWindowSize();
/** Lebar panel browser native di kanan agar pet bergeser ke kiri dan tidak tertutup WebView. */
const browserRightInset = computed(() => (
  view.value === "agent" && windowWidth.value >= 768
    ? (agentWorkspace.value?.browserInset ?? 0)
    : 0
));
/** Posisi setelah digeser (px dari kiri-atas); null = pojok kanan bawah. */
const petPosition = useDb<{ x: number; y: number } | null>("vanta-pet-position", null);
const petStyle = computed(() => ({
  "--pet-size": `${PET_SIZES[petSize.value]?.rem ?? 6}rem`,
  "--pet-speed": petRate.value,
  ...(petPosition.value
    ? {
        left: `clamp(0px, ${petPosition.value.x}px, max(0px, calc(100vw - ${browserRightInset.value}px - var(--pet-size) - ${browserRightInset.value ? "8px" : "0px"})))`,
        top: `clamp(0px, ${petPosition.value.y}px, calc(100vh - var(--pet-size)))`,
      }
    : agentWorkspace.value?.studioShown
    ? { "--pet-size": "2.75rem", right: "3.5rem", top: "calc(var(--app-header-height) + 0.25rem)" }
    : {
        right: browserRightInset.value ? `calc(${browserRightInset.value}px + 1rem)` : "1rem",
        bottom: `calc(${footerHeight.value}px + 1rem)`,
      }),
}));
let petDrag: { id: number; startX: number; startY: number; lastX: number; offsetX: number; offsetY: number } | null = null;
const petDirection = ref<"running-left" | "running-right" | null>(null);
let petMoved = false;

function startPetDrag(event: PointerEvent) {
  if (!event.isPrimary || event.button !== 0) return;
  const button = event.currentTarget as HTMLButtonElement;
  const bounds = button.getBoundingClientRect();
  petMoved = false;
  petDrag = {
    id: event.pointerId, startX: event.clientX, startY: event.clientY, lastX: event.clientX,
    offsetX: event.clientX - bounds.left, offsetY: event.clientY - bounds.top,
  };
  button.setPointerCapture(event.pointerId);
}

function movePet(event: PointerEvent) {
  if (petDrag?.id !== event.pointerId) return;
  if (!petMoved && Math.hypot(event.clientX - petDrag.startX, event.clientY - petDrag.startY) < 5) return;
  petMoved = true;
  if (event.clientX !== petDrag.lastX) {
    petDirection.value = event.clientX < petDrag.lastX ? "running-left" : "running-right";
    petDrag.lastX = event.clientX;
  }
  const button = event.currentTarget as HTMLButtonElement;
  petPosition.value = {
    x: Math.max(0, Math.min(window.innerWidth - button.offsetWidth, event.clientX - petDrag.offsetX)),
    y: Math.max(0, Math.min(window.innerHeight - button.offsetHeight, event.clientY - petDrag.offsetY)),
  };
}

function endPetDrag() {
  petDrag = null;
  petDirection.value = null;
  if (petMoved) resetPetStandby();
}

const editAction = ref<"typing" | "deleting">("typing");
const editPulse = useTimeoutFn(() => {}, 650, { immediate: false });
const logPulse = useTimeoutFn(() => {}, 1500, { immediate: false });
const petActivity = computed(() => {
  if (editPulse.isPending.value) return editAction.value;
  const transitioning = Object.values(snaps.value).some(({ phase }) =>
    ["connecting", "reconnecting", "disconnecting"].includes(phase),
  );
  return meshBusy.value || agent.busy || transitioning || logPulse.isPending.value ? "processing" : "idle";
});

const napDelay = useTimeoutFn(() => {}, () => Math.max(1, petNap.value) * 1000, { immediate: false });

function resetPetStandby() {
  if (petActivity.value === "idle") napDelay.start();
  else napDelay.stop();
}

watch([petActivity, petNap], resetPetStandby, { immediate: true });
const petState = computed(() =>
  petActivity.value === "idle" && petNap.value > 0 && !napDelay.isPending.value ? "napping" : petActivity.value,
);
const codexPose = computed<CodexPose>(() => {
  if (petDirection.value) return petDirection.value;
  if (petJump.isPending.value) return "jumping";
  if (petWave.isPending.value) return "waving";
  if (petFailure.isPending.value) return "failed";
  if (agent.waiting) return "waiting";
  // Kucing Vanta: baris "waving" = cakar bergantian menekan keyboard.
  const busyPose = petSheetUrl.value ? "running" : "waving";
  if (petState.value === "typing") return petSheetUrl.value ? "running-right" : busyPose;
  if (petState.value === "deleting") return petSheetUrl.value ? "running-left" : busyPose;
  if (petState.value === "processing") return busyPose;
  if (petReview.isPending.value || (petState.value === "idle" && petSheetUrl.value && robotPet.value)) return "review";
  return petState.value === "napping" ? "waiting" : "idle";
});
const builtInPetSleeping = computed(() => !petSheetUrl.value && petState.value === "napping"
  && codexPose.value === "waiting" && !agent.waiting);

function petClick() {
  if (!petMoved) {
    resetPetStandby();
    petWave.start();
  }
}

function petDoubleClick() {
  if (petMoved) return;
  petWave.stop();
  petJump.start();
}

function reactToPetFailure() {
  resetPetStandby();
  petFailure.start();
}

function openAppearanceSettings() {
  preferenceTab.value = "appearance";
  openMenu("preferences");
}

function hidePet() {
  petShown.value = false;
  toast(t("Pet disembunyikan", "Pet hidden"), {
    description: t("Tampilkan lagi di Pengaturan > Tampilan.", "Show it again in Settings > Appearance."),
    action: { label: t("Batalkan", "Undo"), onClick: () => (petShown.value = true) },
  });
}

function petMenu(): MenuEntry[] {
  return [
    {
      label: t("Ukuran", "Size"),
      children: (Object.keys(PET_SIZES) as PetSize[]).map((key) => ({
        label: t(PET_SIZES[key].label[0], PET_SIZES[key].label[1]), icon: petSize.value === key ? Check : undefined, action: () => (petSize.value = key),
      })),
    },
    { label: t("Animasi", "Animation"), icon: petAnimate.value ? Check : undefined, action: () => (petAnimate.value = !petAnimate.value) },
    { label: t("Kembalikan ke pojok", "Back to the corner"), icon: RotateCcw, disabled: !petPosition.value, action: () => (petPosition.value = null) },
    "-",
    { label: t("Pengaturan pet…", "Pet settings…"), icon: Settings2, action: openAppearanceSettings },
    { label: t("Sembunyikan pet", "Hide pet"), icon: EyeOff, action: hidePet },
  ];
}

function onPetInput(event: Event) {
  if (!(event instanceof InputEvent)) return;
  editAction.value = event.inputType?.startsWith("delete") ? "deleting" : "typing";
  editPulse.start();
}

function onPetKeydown(event: KeyboardEvent) {
  resetPetStandby();
  const target = event.target;
  if (!(target instanceof HTMLElement)) return;
  const terminal = target.closest(".xterm");
  if (event.key === "Backspace" || event.key === "Delete") {
    if (!terminal && !target.matches("input, textarea") && !target.isContentEditable) return;
    editAction.value = "deleting";
  } else if (terminal && event.key.length === 1) {
    editAction.value = "typing";
  } else {
    return;
  }
  editPulse.start();
}

const activity = ref<Activity[]>([]);
const connectedAt = ref<Record<string, number>>({});
const now = ref(Date.now());
/** Aktivitas hanya dicatat setelah status awal termuat, bukan saat app dibuka. */
const ready = ref(false);

// ---------------------------------------------------------------- status

function tsActiveFor(p: Profile) {
  if (p.kind !== "tailscale") return false;
  const sel = tsAccounts.value.find((a) => a.selected)?.id ?? "";
  return !p.account_id || p.account_id === sel;
}

function nbActiveFor(p: Profile) {
  return p.kind === "netbird" && nbStatus.value?.profile === p.nb_profile;
}

function phaseOf(p: Profile): Phase {
  if (meshBusy.value === p.id) return "connecting";
  if (p.kind === "netbird") return nbStatus.value?.state === "Connected" && nbActiveFor(p) ? "connected" : "disconnected";
  if (p.kind !== "tailscale") return snaps.value[p.id]?.phase ?? "disconnected";
  return tsStatus.value?.state === "Running" && tsActiveFor(p) ? "connected" : "disconnected";
}

function messageOf(p: Profile): string {
  if (p.kind === "netbird") {
    const st = nbStatus.value;
    if (meshBusy.value === p.id) return t("Menjalankan netbird up…", "Running netbird up…");
    if (!st) return "";
    if (!st.installed) return t("netbird belum terpasang", "netbird is not installed");
    if (!nbActiveFor(p)) return st.state === "Connected" ? t("NetBird aktif di profil lain", "NetBird is active on another profile") : "";
    if (st.state === "Connected") return [st.fqdn, `${st.peers_connected}/${st.peers_total} peer`].filter(Boolean).join(" · ");
    return st.error || (st.state ? `${t("Status NetBird", "NetBird state")}: ${st.state}` : "");
  }
  if (p.kind !== "tailscale") return snaps.value[p.id]?.message ?? "";
  const st = tsStatus.value;
  if (!st) return "";
  if (meshBusy.value === p.id) return t("Menjalankan tailscale up…", "Running tailscale up…");
  if (st.state !== "Running") return st.error || (st.state ? `${t("Status Tailscale", "Tailscale state")}: ${st.state}` : "");
  if (!tsActiveFor(p)) return t("Tailscale aktif di akun lain", "Tailscale is active on another account");
  return [st.dns_name, st.current_exit && "exit: " + st.current_exit].filter(Boolean).join(" · ");
}

/** Grup yang sudah dipakai, untuk saran di form. */
const groups = computed(() => [...new Set(profiles.value.map((p) => p.group?.trim()).filter(Boolean))].sort((a, b) => a.localeCompare(b)));
const connectionType = useFilter(() => t("Tipe", "Type"), () => [
  { value: "ssh", label: "SSH" }, { value: "vpn", label: "VPN" },
]);
const favoriteFilter = useFavoriteFilter();
const folder = useGroupFilter(() => groups.value);
const connectionFilters = [connectionType, favoriteFilter, folder];
const listedConnections = computed(() => profiles.value.filter(p =>
  connectionType.matches(p.kind === "ssh" ? "ssh" : "vpn") &&
  (!favoriteFilter.selected.length || favorites.value.includes(p.id)) &&
  folder.matches(p.group?.trim())
));
const vpns = computed(() => profiles.value.filter((p) => p.kind !== "ssh"));
const sshHosts = computed(() => profiles.value.filter((p) => p.kind === "ssh"));
/** Server untuk tab terminal yang tampil; tidak ada bila sudah dihapus. */
const shownHost = computed(() => sshHosts.value.find((p) => p.id === shownTerm.value?.id));
const active = computed(() => profiles.value.filter((p) => ACTIVE.includes(phaseOf(p))));
const connectedCount = computed(() => active.value.filter((p) => phaseOf(p) === "connected").length);
/** Koneksi utama di kartu atas: yang terhubung dulu, lalu yang sedang proses. */
const hero = computed(
  () => active.value.find((p) => phaseOf(p) === "connected") ?? active.value[0] ?? null,
);
const current = computed(() => profiles.value.find((p) => p.id === selectedId.value) ?? null);
const phase = computed<Phase>(() => (current.value ? phaseOf(current.value) : "disconnected"));
const canConnect = computed(() => phase.value === "disconnected" || phase.value === "error");
const canDisconnect = computed(() => ["connecting", "connected", "reconnecting"].includes(phase.value));
/** Lokasi manual di form; disimpan bersama profil. */
const placeDraft = ref("");
const savedPlace = (id: string) => manualPlaces.value[id] ?? "";
const dirty = computed(
  () => !!form.value && (JSON.stringify(form.value) !== savedJson.value || secret.value !== savedSecret.value || placeDraft.value.trim() !== savedPlace(form.value.id)),
);

function duration(id: string) {
  const start = connectedAt.value[id];
  if (!start) return "—";
  const s = Math.max(0, Math.floor((now.value - start) / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(Math.floor(s / 3600))}${t("j", "h")} ${pad(Math.floor((s % 3600) / 60))}m ${pad(s % 60)}${t("d", "s")}`;
}

function heroAddress(p: Profile) {
  if (p.kind === "tailscale") return tsStatus.value?.ips[0] ?? "—";
  if (p.kind === "netbird") return nbStatus.value?.ip || "—";
  return endpoint(p);
}

// Catat perubahan fase: waktu mulai terhubung dan daftar aktivitas.
const phaseMap = computed(() => Object.fromEntries(profiles.value.map((p) => [p.id, phaseOf(p)])));
function recordActivity(title: string, desc: string, tone: Activity["tone"], icon: Activity["icon"] = "vpn") {
  activity.value = [{title, desc, tone, icon, time:new Date().toLocaleTimeString()}, ...activity.value].slice(0,6);
}
watch(() => agent.running, running => recordActivity(running ? t("Agent dimulai","Agent started") : t("Agent dihentikan","Agent stopped"), "ACP", running ? "ok" : "muted", "agent"));
watch(phaseMap, (next, prev) => {
  if (!prev || !ready.value) return;
  for (const p of profiles.value) {
    const [a, b] = [prev[p.id], next[p.id]];
    if (!a || a === b) continue;
    if (b === "error") reactToPetFailure();
    if (b === "connected") connectedAt.value[p.id] = snaps.value[p.id]?.connected_at ?? Date.now();
    if (b !== "connected") delete connectedAt.value[p.id];
    const entry: Record<string, [string, Activity["tone"]]> = {
      connected: [`${t("Terhubung ke", "Connected to")} ${p.name}`, "ok"],
      error: [`${p.name} ${t("gagal", "failed")}`, "err"],
      disconnected: [`${p.name} ${t("terputus", "disconnected")}`, "muted"],
    };
    if (!entry[b]) continue;
    const [title, tone] = entry[b];
    const desc = b === "error" ? snaps.value[p.id]?.message || KINDS[p.kind].label : `${KINDS[p.kind].label} · ${endpoint(p)}`;
    recordActivity(title, desc, tone);
    notify(title, desc);
  }
});

// ---------------------------------------------------------------- form

async function reload() {
  profiles.value = await invoke<Profile[]>("list_profiles");
}

async function fill(p: Profile, sec?: string) {
  formKey.value++;
  formOutdated.value = false;
  form.value = JSON.parse(JSON.stringify(p));
  placeDraft.value = savedPlace(p.id);
  savedJson.value = p.id ? JSON.stringify(p) : "";
  secret.value = savedSecret.value = sec ?? (p.id ? ((await invoke<string | null>("saved_secret", { id: p.id })) ?? "") : "");
}

const unsaved = () => view.value === "detail" && dirty.value;
/** Panggil hanya bila unsaved(), supaya navigasi tanpa draf tetap sinkron. */
async function leaveForm() {
  const ok = await confirm({
    title: t("Tinggalkan formulir?", "Leave this form?"),
    description: t("Perubahan yang belum disimpan akan hilang.", "Unsaved changes will be lost."),
    action: t("Buang perubahan", "Discard changes"), destructive: true,
  });
  if (!ok) return false;
  if (view.value === "detail") view.value = listView.value;
  form.value = null;
  secret.value = "";
  return true;
}

async function openDetail(p: Profile) {
  selectedId.value = p.id;
  cardError.value = "";
  info.value = "";
  await fill(p);
  view.value = "detail";
}

async function duplicateProfile(p: Profile) {
  if (locked.value) return;
  const origin = view.value;
  const revision = formKey.value;
  try {
    const credential = await invoke<string | null>("saved_secret", { id: p.id });
    if (locked.value || view.value !== origin || formKey.value !== revision || !profiles.value.includes(p)) return;

    const names = new Set(profiles.value.map(profile => profile.name));
    const base = `${p.name} (${t("Salinan", "Copy")})`;
    let name = base;
    for (let n = 2; names.has(name); n++) name = `${base} ${n}`;

    selectedId.value = "";
    await fill({ ...p, id: "", name }, credential ?? "");
    placeDraft.value = savedPlace(p.id);
    cardError.value = "";
    info.value = t(
      "Periksa tujuan dan kredensial sebelum menyimpan salinan sebagai profil baru.",
      "Review the destination and credentials before saving this copy as a new profile.",
    );
    view.value = "detail";
  } catch (err) {
    toast.error(t("Gagal menduplikasi profil", "Could not duplicate profile"), { description: String(err) });
  }
}

function startAdd() {
  selectedId.value = "";
  form.value = null;
  cardError.value = "";
  info.value = "";
  view.value = "detail";
  refreshApps();
}

const apps = ref<Partial<Record<Kind, RequiredApp>>>({});
/** Tipe koneksi yang programnya sedang dipasang. */
const installing = ref<Kind | "">("");

async function refreshApps() {
  const list = await invoke<RequiredApp[]>("required_apps");
  apps.value = Object.fromEntries(list.map((a) => [a.kind, a]));
}

async function installApp({ kind, package: name }: RequiredApp) {
  installing.value = kind;
  try {
    if (await invoke<boolean>("install_app", { kind })) toast.success(t(`${name} terpasang`, `${name} installed`));
    else toast.info(t("Lanjutkan pemasangan di browser", "Continue the installation in your browser"));
  } catch (err) {
    toast.error(t(`Gagal memasang ${name}`, `Could not install ${name}`), { description: String(err) });
  } finally {
    installing.value = "";
    refreshApps();
    meshPoll();
  }
}

function addSsh() {
  startAdd();
  pickKind("ssh");
}

function pickKind(kind: Kind) {
  const profile = emptyProfile(kind);
  if ((profile.kind === "ssh" || profile.kind === "ssh_exit") && defaultKey.value) {
    profile.auth = "key";
    profile.key_path = defaultKey.value.replace(/\.pub$/, "");
  }
  fill(profile);
  savedJson.value = JSON.stringify(profile); // Formulir kosong belum dianggap draf.
}

async function save(): Promise<Profile> {
  if (formOutdated.value) throw new Error(t("Profil sudah berubah. Buka kembali dari daftar koneksi.", "Profile changed. Reopen it from the connection list."));
  const saved = await invoke<Profile>("save_profile", { profile: { ...form.value, group: form.value?.group?.trim() ?? "" }, secret: secret.value || null });
  selectedId.value = saved.id;
  info.value = "";
  const { [saved.id]: _, ...rest } = manualPlaces.value;
  manualPlaces.value = placeDraft.value.trim() ? { ...rest, [saved.id]: placeDraft.value.trim() } : rest;
  await reload();
  return saved;
}

async function onSave() {
  cardError.value = "";
  try {
    const sec = secret.value;
    const saved = await save();
    await fill(saved, sec);
    toast.success(t("Koneksi tersimpan", "Connection saved"), { description: saved.name });
  } catch (err) {
    cardError.value = String(err);
  }
}

async function onDelete() {
  const p = current.value;
  if (!p) return;
  if (ACTIVE.includes(phaseOf(p))) {
    cardError.value = t("Putuskan koneksi ini dulu sebelum menghapusnya.", "Disconnect this connection before deleting it.");
    return;
  }
  if (await removeProfile(p)) view.value = listView.value;
}
/** Hasilnya false bila dibatalkan. */
async function removeProfile(p: Profile) {
  const ok = await confirm({
    title: t(`Hapus ${p.name}?`, `Delete ${p.name}?`),
    description:
      p.kind === "tailscale" || p.kind === "netbird"
        ? t(`Pengaturannya dihapus. Akun ${KINDS[p.kind].label} tidak ikut terhapus.`, `Its settings will be deleted. The ${KINDS[p.kind].label} account itself is kept.`)
        : t("Koneksi ini dan rahasianya akan dihapus.", "This connection and its saved secret will be deleted."),
    action: t("Hapus", "Delete"),
    destructive: true,
  });
  if (!ok) return false;
  await invoke("delete_profile", { id: p.id });
  await reload();
  if (selectedId.value === p.id) selectedId.value = "";
  return true;
}

const IMPORT_KINDS = [
  { kind: "wireguard", label: "WireGuard", hint: ".conf" },
  { kind: "openvpn", label: "OpenVPN", hint: ".ovpn" },
  { kind: "fortigate", label: "FortiGate", hint: "openfortivpn config" },
] as const;
async function onImport(kind: (typeof IMPORT_KINDS)[number]["kind"]) {
  try {
    const label = IMPORT_KINDS.find((k) => k.kind === kind)!.label;
    const path = await open({
      title: t(`Pilih config ${label}`, `Choose a ${label} config`),
      multiple: false,
      directory: false,
      filters:
        kind === "wireguard"
          ? [{ name: "WireGuard", extensions: ["conf"] }]
          : kind === "openvpn"
            ? [{ name: "OpenVPN", extensions: ["ovpn", "conf"] }]
            : undefined,
    });
    if (!path) return;
    const r = await invoke<Imported>("import_config", { path, kind });
    selectedId.value = "";
    await fill(r.profile, r.password ?? "");
    cardError.value = "";
    info.value = [t("Config terbaca. Periksa isian lalu klik Simpan.", "Config loaded. Check the fields, then click Save."), ...r.warnings].join("\n• ");
    view.value = "detail";
  } catch (err) {
    toast.error(t("Gagal impor", "Import failed"), { description: String(err) });
  }
}

// ---------------------------------------------------------------- connect

/** Hanya satu koneksi full-tunnel yang benar-benar berlaku; minta konfirmasi bila bentrok. */
async function confirmConflict(p: Profile) {
  const others = active.value.filter((o) => o.id !== p.id && isFullTunnel(o));
  if (!isFullTunnel(p) || !others.length) return true;
  const names = others.map((o) => o.name).join(", ");
  return confirm({
    title: t("Tetap hubungkan?", "Connect anyway?"),
    description: t(
      `${names} juga mengalihkan semua trafik internet. Hanya satu yang benar-benar berlaku.`,
      `${names} also routes all internet traffic. Only one can take effect.`,
    ),
    action: t("Tetap hubungkan", "Connect anyway"),
  });
}

/** Connect dari form: simpan dulu, lalu pakai rahasia di form. */
async function onConnect() {
  cardError.value = "";
  const f = form.value;
  if (!f) return;
  if (!supportsConnectionKind(f.kind)) {
    cardError.value = connectionUnavailableMessage();
    return;
  }
  if (!(await confirmConflict(f))) return;
  try {
    const sec = secret.value;
    const saved = await save();
    await fill(saved, sec);
    await connectSaved(saved, sec);
  } catch (err) {
    cardError.value = String(err);
  }
}

/** Connect dari tabel/kartu: rahasia diambil dari database. */
async function quickConnect(p: Profile) {
  if (!supportsConnectionKind(p.kind)) {
    toast.error(connectionUnavailableMessage());
    return;
  }
  if (!(await confirmConflict(p)) || locked.value || !profiles.value.some(item => item.id === p.id)) return;
  try {
    await connectSaved(p, "");
  } catch (err) {
    toast.error(`${t("Gagal connect", "Could not connect")} ${p.name}`, { description: String(err) });
  }
}

async function connectSaved(p: Profile, sec: string) {
  if (!supportsConnectionKind(p.kind)) throw new Error(connectionUnavailableMessage());
  lastUsed.value[p.id] = Date.now();
  if (p.kind === "tailscale") await meshRun("ts_up", { id: p.id }, p.id, t("Tailscale terhubung", "Tailscale connected"));
  else if (p.kind === "netbird") await meshRun("nb_up", { id: p.id }, p.id, t("NetBird terhubung", "NetBird connected"));
  else if (p.kind === "ssh") openTerm(p);
  else await invoke("connect", { id: p.id, secret: sec || null, remember: !!sec });
}

function disconnect(p: Profile) {
  if (p.kind === "tailscale") meshRun("ts_down", {}, p.id);
  else if (p.kind === "netbird") meshRun("nb_down", {}, p.id);
  else invoke("disconnect", { id: p.id });
}

function meshInUse(kind: "tailscale" | "netbird") {
  return profiles.value.some(profile => profile.kind === kind) ||
    (view.value === "detail" && form.value?.kind === kind);
}
const needsMeshStatus = computed(() => meshInUse("tailscale") || meshInUse("netbird"));

async function meshRefresh() {
  // Do not launch provider CLIs for types the user hasn't configured or opened.
  if (meshInUse("tailscale")) {
    tsStatus.value = await invoke<TsStatus>("ts_status");
    tsAccounts.value = tsStatus.value.installed ? await invoke<TailAccount[]>("ts_accounts") : [];
  }
  if (meshInUse("netbird")) {
    nbStatus.value = await invoke<NbStatus>("nb_status");
    nbProfiles.value = nbStatus.value.installed && form.value?.kind === "netbird" && view.value === "detail"
      ? await invoke<string[]>("nb_profiles") : [];
  }
}

async function meshRun(cmd: string, args: Record<string, unknown>, busyId: string, ok?: string) {
  authUrl.value = "";
  meshBusy.value = busyId;
  try {
    await invoke(cmd, args);
    if (ok) toast.success(ok);
  } catch (err) {
    if (view.value === "detail") cardError.value = String(err);
    else toast.error(t("Gagal", "Failed"), { description: String(err) });
  } finally {
    meshBusy.value = "";
    authUrl.value = "";
    await meshRefresh();
  }
}

function onAddAccount(loginServer: string) {
  cardError.value = "";
  meshRun("ts_add_account", { loginServer }, "*", t("Akun Tailscale ditambahkan", "Tailscale account added"));
}

// ---------------------------------------------------------------- terminal

async function showTab(tab: TermTab) {
  if (unsaved() && !await leaveForm()) return;
  terms.value.push(tab);
  recordActivity(t("Terminal dibuka","Terminal opened"), tab.name, "ok", "terminal");
  view.value = "local";
  termKey.value = tab.key;
}
async function openTab(key: number) {
  if (unsaved() && !await leaveForm()) return;
  const tab = terms.value.find((x) => x.key === key);
  if (!tab) return;
  view.value = "local";
  termKey.value = key;
}
function openTerm(p: Profile, transfer?: Transfer) {
  showTab(newTab(p.id, p.name, transfer));
}
let localCount = 0;
function openLocal(cwd?: unknown) {
  // Nomor mulai lagi dari 1 setelah semua tab lokal ditutup.
  if (!terms.value.some((x) => !x.id)) localCount = 0;
  const tab = newTab("", `Terminal ${++localCount}`);
  if (typeof cwd === "string" && cwd.trim()) paneDirs.set(tab.pane, cwd.trim());
  showTab(tab);
}
function openProxyAgent(launch: ProxyAgentLaunch) {
  const tab = newTab("", `${proxyAgentNames[launch.agent]} · Proxy`);
  tab.proxyAgent = launch;
  beforeTerminal.value = "proxy";
  showTab(tab);
}
/** Tab shell lokal dibuka lagi saat app mulai, di folder kerja terakhirnya. */
const savedLocal = useDb<SavedTab[]>("vanta-local-terms", []);
terms.value.push(...savedLocal.value.map(restoreTab));
localCount = terms.value.length;
pickedTerm.value = terms.value[0]?.key ?? 0;
// Folder kerja berubah karena `cd` di shell, jadi dibaca ulang secara berkala.
let savingLocal = false;
watch(() => terms.value.some(tab => !tab.id && !tab.proxyAgent), (hasLocal, _, onCleanup) => {
  if (!hasLocal) {
    if (savedLocal.value.length) savedLocal.value = [];
    return;
  }
  const timer = window.setInterval(async () => {
    if (savingLocal || document.hidden) return;
    savingLocal = true;
    try {
      const next = await saveLocalTabs(terms.value);
      if (terms.value.some(tab => !tab.id && !tab.proxyAgent) && JSON.stringify(next) !== JSON.stringify(savedLocal.value)) savedLocal.value = next;
    } finally {
      savingLocal = false;
    }
  }, 2000);
  onCleanup(() => window.clearInterval(timer));
}, { immediate: true });
function runSnippet(key: number, command: string, cwd?: string) {
  if (!key) openLocal(cwd);
  const tab = key ? terms.value.find(x => x.key === key) : shownTerm.value;
  if (!tab || tab.transfer || tab.proxyAgent) return;
  view.value = "local";
  termKey.value = tab.key;
  tab.snippet = { pane: tab.pane, command };
  reportActivity("snippet");
}
async function openMenu(v: View) {
  if (unsaved() && !await leaveForm()) return;
  if (v === "local" && !pickedTerm.value) openLocal();
  else view.value = v;
}

function openTelegramSettings() {
  preferenceTab.value = "remote";
  remoteTab.value = "telegram";
  openMenu("preferences");
}

watch(view, () => {
  searchTargetRow.value = undefined;
  fileTarget.value = undefined;
}, { flush: "sync" });

const beforeTerminal = ref<View>("agent");
const showAgentHeader = computed(() => view.value === "agent" || (view.value === "local" && beforeTerminal.value === "agent"));
function activateThreadHeader(event: MouseEvent) {
  if (view.value === "local" && event.target instanceof Element && event.target.closest("button")) openMenu("agent");
}
async function toggleTerminalView() {
  if (unsaved() && !await leaveForm()) return;
  if (view.value === "local") {
    openMenu(beforeTerminal.value);
    return;
  }
  if (view.value !== "terminal" && view.value !== "transfer") beforeTerminal.value = view.value;
  openMenu("local");
}

const paletteActions = computed<Command[]>(() => [
  { id: "new-thread", label: t("Sesi agent baru", "Create agent session"), keywords: "new thread", icon: Pencil, run: () => agentWorkspace.value?.compose() },
  { id: "new-terminal", label: t("Sesi terminal baru", "New terminal session"), icon: Plus, run: openLocal },
  { id: "connect-vpn", label: t("Sambungkan VPN", "Connect VPN"), icon: ShieldCheck, scope: "vpn" },
  { id: "help", label: t("Bantuan pencarian", "Search help"), icon: Search, scope: "help" },
  { id: "clear-history", label: t("Hapus riwayat pencarian", "Clear search history"), icon: RotateCcw, disabled: !searchHistory.value.length, run: clearSearchHistory },
  ...[...workspaceTools, preferencesNav].map(({ view, icon }) => ({
    id: view, page: true, label: title(view), icon,
    keywords: [t("Buka", "Open") + " " + title(view), view === "agent" ? "Agent Threads" : view === "preferences" ? "settings preferences pengaturan" : ""].join(" "),
    run: () => view === "local" && menu.value !== "local" ? toggleTerminalView() : openMenu(view),
  })),
]);
const searchHistory = useDb<HistoryEntry[]>("vanta-search-history", []);
async function clearSearchHistory() {
  if (locked.value || !searchHistory.value.length) return;
  const accepted = await confirm({
    title: t("Hapus riwayat pencarian?", "Clear search history?"),
    description: t("Pilihan dan frekuensi pencarian lokal akan dihapus.", "This clears your local search selections and usage counts."),
    action: t("Hapus", "Clear"), destructive: true,
  });
  if (accepted && !locked.value) searchHistory.value = [];
}
const noFiles: FileContext = { items: [] };
const searchData: Resources = reactive({
  get commands() { return paletteActions.value; },
  get profiles() { return profiles.value; },
  get terms() { return terms.value; },
  get threads() { return agentWorkspace.value?.activeThreads ?? []; },
  get currentThread() { return agentWorkspace.value?.current; },
  get running() { return agentWorkspace.value?.runningIds ?? []; },
  get preferences() { return preferencePages.value; },
  get lastUsed() { return lastUsed.value; },
  get files() { return filesWorkspace.value?.searchContext ?? noFiles; },
  get context() { return menu.value; },
  phase: phaseOf, duration,
});

function showFileSearchResults(batch: FileSearchBatch) {
  if (!locked.value && !filesWorkspace.value?.showSearchResults(batch)) {
    toast.info(t("Folder sudah berganti.", "The folder has changed."));
  }
}

async function runSearchAction(item: SearchResult, operation: Operation, folder?: FileSearchFolder) {
  try {
    if (locked.value) return;
    const status = await invoke<{ unlocked: boolean }>("master_status");
    if (!status.unlocked || locked.value) return;
    const { id, kind } = item;
    if (operation === "clear") return clearSearchHistory();
    const stays = operation === "copy" || operation === "disconnect" || (operation === "connect" && kind === "vpn");
    if (!stays && unsaved() && !await leaveForm()) return;
    if (locked.value) return;
    if (kind === "actions" || kind === "pages") {
      paletteActions.value.find(c => c.id === id)?.run?.();
    } else if (kind === "preferences") {
      preferenceTab.value = id in preferencePages.value ? id : "general";
      openMenu("preferences");
    } else if (kind === "ssh" || kind === "vpn") {
      const p = profiles.value.find(p => p.id === id);
      if (!p) return;
      if (operation === "copy" && p.kind === "ssh") await navigator.clipboard.writeText(p.host);
      else if (operation === "connect") {
        if (p.kind !== "ssh" && ACTIVE.includes(phaseOf(p))) return;
        await quickConnect(p);
      } else if (operation === "disconnect") {
        if (await confirm({ title: t("Putuskan koneksi?", "Disconnect?"), description: p.name,
          action: t("Putuskan", "Disconnect"), destructive: true }) && !locked.value &&
          profiles.value.includes(p) && ACTIVE.includes(phaseOf(p))) disconnect(p);
      } else if (operation === "edit") await openDetail(p);
      else if (operation === "duplicate") await duplicateProfile(p);
      else if (operation === "open") {
        openMenu(p.kind === "ssh" ? "ssh" : "vpn");
        searchTargetRow.value = { id, operation };
      }
    } else if (kind === "local") {
      const tab = terms.value.find(x => x.key === Number(id));
      if (!tab) return;
      if (operation !== "new") openTab(tab.key);
      else if (!tab.id) openLocal();
      else {
        const host = sshHosts.value.find(p => p.id === tab.id);
        if (host) await quickConnect(host);
      }
    } else if (kind === "agent" || kind === "threads") {
      const agent = agentProfiles.value.find(p => p.id === id);
      const thread = kind === "threads" ? searchData.threads.find(th => th.id === id) :
        searchData.threads.find(th => th.profile.id === id && searchData.running.includes(th.id)) ??
        searchData.threads.find(th => th.profile.id === id);
      if (kind === "agent" && (!agent || (operation === "new" && isSignedOut(agent)))) return;
      if (operation === "workspace") {
        const path = thread?.cwd || agent?.cwd;
        if (path) {
          openMenu("files");
          fileTarget.value = { file: { path, name: path, directory: true }, reveal: false };
        }
      } else if (operation === "new" && agent) {
        agentWorkspace.value?.compose(agent.cwd, false, agent.id);
      } else if (kind === "agent" && operation === "open") {
        preferenceTab.value = "agent";
        openMenu("preferences");
        searchTargetRow.value = { id, operation };
      } else if (thread) {
        openMenu("agent");
        agentWorkspace.value?.selectThreadById(thread.id, true);
      }
    } else if (kind === "files" && item.file) {
      if (folder && searchData.files[folder.side]?.token !== folder.token) {
        toast.info(t("Folder sudah berganti.", "The folder has changed."));
        return;
      }
      if (item.file.server && searchData.files.remote?.server !== item.file.server) return;
      if (operation === "copy") await navigator.clipboard.writeText(item.file.path);
      else {
        openMenu("files");
        fileTarget.value = { file: item.file, reveal: operation === "reveal" };
      }
    } else if (kind === "snippets" && operation === "copy") {
      const snippet = snippets.value.find(s => s.id === id);
      if (!snippet) return;
      await navigator.clipboard.writeText(snippet.command);
    } else if (kind === "snippets" || kind === "vault" || kind === "keys" ||
      kind === "proxy" || kind === "logs" || kind === "orchestrators") {
      openMenu(kind);
      searchTargetRow.value = { id, operation };
    }
    if (operation === "copy") toast.success(t("Disalin", "Copied"));
  } catch {
    toast.error(t("Tindakan tidak dapat dijalankan.", "Could not complete this action."));
  }
}

function openTermSettings() {
  if (view.value !== "terminal") backTo.value = view.value;
  view.value = "terminal";
}
function openTransfer(p: Profile) {
  backTo.value = view.value;
  transferHost.value = p;
  view.value = "transfer";
}

/** Tab yang namanya sedang diganti. */
const renaming = ref(0);
let oldName = "";
function renameTab(x: TermTab, done = true) {
  if (!done || !x.name.trim()) x.name = oldName;
  renaming.value = 0;
}
function renameTabKey(event: KeyboardEvent, tab: TermTab) {
  const confirm = matchesShortcut("renameConfirm", event);
  if (!confirm && !matchesShortcut("renameCancel", event)) return;
  event.preventDefault();
  renameTab(tab, confirm);
}
function tabMenu(x: TermTab): MenuEntry[] {
  const others = terms.value.filter((y) => y !== x && termKind(y) === termKind(x));
  const i = terms.value.indexOf(x);
  const below = terms.value.slice(i + 1).filter((y) => termKind(y) === termKind(x));
  return [
    { label: t("Duplikat", "Duplicate"), icon: CopyPlus, disabled: !!(x.transfer || x.proxyAgent), action: () => (x.id ? showTab(newTab(x.id, x.name)) : openLocal()) },
    { label: t("Ganti nama", "Rename"), icon: Pencil, action: () => {
      oldName = x.name;
      renaming.value = x.key;
    } },
    "-",
    { label: t("Pindah ke atas", "Move up"), icon: ArrowUp, disabled: i === 0, action: () => moveTab(x, i - 1) },
    { label: t("Pindah ke bawah", "Move down"), icon: ArrowDown, disabled: i === terms.value.length - 1, action: () => moveTab(x, i + 1) },
    "-",
    { label: t("Tutup sesi di bawah", "Close sessions below"), icon: ArrowDownToLine, disabled: !below.length, action: () => below.forEach((y) => closeTerm(y.key)) },
    { label: t("Tutup sesi lain", "Close other sessions"), icon: SquareX, disabled: !others.length, action: () => others.forEach((y) => closeTerm(y.key)) },
    { label: t("Tutup", "Close"), icon: X, action: () => closeTerm(x.key) },
  ];
}

function moveTab(x: TermTab, to: number) {
  const list = terms.value;
  list.splice(list.indexOf(x), 1);
  list.splice(to, 0, x);
}

// Geser tab dengan mouse: tab yang ditekan pindah ke posisi tab yang dilewati kursor.
let dragging: TermTab | null = null;
function dragOver(x: TermTab) {
  if (dragging && dragging !== x && renaming.value !== dragging.key) moveTab(dragging, terms.value.indexOf(x));
}
window.addEventListener("pointerup", () => (dragging = null));

function closeTerm(key: number) {
  const tab = terms.value.find((x) => x.key === key);
  if (!tab) return;
  // Bisa dipanggil meski menu Terminal tidak sedang tampil.
  const index = terms.value.indexOf(tab);
  if (pickedTerm.value === key) {
    pickedTerm.value = (terms.value[index + 1] ?? terms.value[index - 1])?.key ?? 0;
  }
  terms.value.splice(index, 1);
}

// Putaran dilewati selama yang sebelumnya belum selesai, supaya CLI yang lambat tidak menumpuk.
let polling = false;
async function meshPoll() {
  if (polling || document.hidden || !needsMeshStatus.value) return;
  polling = true;
  try {
    await meshRefresh();
  } catch (error) {
    console.warn("VPN status refresh", error);
  } finally {
    polling = false;
  }
}

watch(needsMeshStatus, (needed, _, onCleanup) => {
  if (!needed) return;
  if (ready.value) void meshPoll();
  const timer = window.setInterval(meshPoll, 5000);
  onCleanup(() => window.clearInterval(timer));
});
watch(() => view.value === "detail" ? form.value?.kind : undefined, kind => {
  if (kind === "tailscale" || kind === "netbird") void meshPoll();
});
watch(() => uiVisible.value && (view.value === "vpn" || view.value === "overview"), (showClock, _, onCleanup) => {
  if (!showClock) return;
  const tick = () => { now.value = Date.now(); };
  tick();
  const timer = window.setInterval(tick, 1000);
  onCleanup(() => window.clearInterval(timer));
}, { immediate: true });
useEventListener(document, "visibilitychange", () => { if (!document.hidden) void meshPoll(); });

// Perubahan lewat MCP tidak memindahkan tampilan atau menimpa draf dan rahasia di form.
const vaultPanel = shallowRef<InstanceType<typeof WorkspaceVault>>();
const unlistenWorkspace = listenWorkspaceTools(terms, closeTerm, {
  current: pickedTerm, notifications: taskNotifications, sound: taskNotificationSound,
}, async request => {
  if (document.querySelector('[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]')) {
    throw new Error("Tutup dialog aktif terlebih dahulu.");
  }
  await openMenu("vault");
  await until(vaultPanel).toBeTruthy({ timeout: 5000 });
  if (locked.value || view.value !== "vault" || !vaultPanel.value) throw new Error("Vault tidak tersedia.");
  vaultPanel.value.openRequest(request);
});
onUnmounted(() => void unlistenWorkspace.then((unlisten) => unlisten()));

const unlistenProfile = listen<string>("mcp-profile-changed", async ({ payload: id }) => {
  if (form.value?.id === id) {
    formOutdated.value = true;
    cardError.value = t("Profil diubah atau dihapus oleh agent. Periksa daftar koneksi.", "An agent edited or deleted this profile. Check the connection list.");
  }
  await reload();
});
onUnmounted(() => void unlistenProfile.then((unlisten) => unlisten()));

onMounted(async () => {
  async function openNotificationThread(id: string) {
    if (!id.trim()) return;
    if (unsaved() && !await leaveForm()) return;
    openMenu("agent");
    void nextTick(() => agentWorkspace.value?.selectThreadById(id, true));
  }
  await listen<string>("notification-open-thread", e => openNotificationThread(e.payload));
  const resume = await invoke<{ view?: View; thread?: string } | null>("main_ready").catch(() => null);
  if (resume?.thread) openNotificationThread(resume.thread);
  else if (resume?.view && resumableViews.has(resume.view)) view.value = resume.view;
  desktopReady.value = true;
  await listen<Snapshot>("conn-status", (e) => {
    snaps.value[e.payload.id] = e.payload;
    if (e.payload.phase === "error" && e.payload.id === selectedId.value) cardError.value = e.payload.message;
  });
  // Events received while fetching the snapshot are newer than the initial state.
  for (const s of await invoke<Snapshot[]>("statuses")) snaps.value[s.id] ??= s;
  await listen<{ id: string; kind: string; line: string }>("conn-log", (e) => {
    logPulse.start();
    logs.value = [...logs.value.slice(-(CONNECTION_LOG_LIMIT - 1)), { time: Date.now(), ...e.payload }];
  });
  await listen<string>("auth-url", (e) => (authUrl.value = e.payload));
  await reload();
  await meshPoll();
  for (const p of active.value) if (phaseOf(p) === "connected") connectedAt.value[p.id] = snaps.value[p.id]?.connected_at ?? Date.now();
  ready.value = true;
});

const panel = "rounded-[15px] border bg-card";

function withKey(label: string, key: string) {
  return key ? `${label} (${key})` : label;
}

// Mode sidebar selama mengedit atau browser penuh terpisah dari preferensi utama.
const preferredSidebarMini = ref(dbGet("vanta-workspace-sidebar-hidden") === "hidden");
const editorActive = computed(() => view.value === "agent" && !!(agentWorkspace.value?.editorOpen || agentWorkspace.value?.fullBrowser));
const editorSidebarMini = ref(true);
watch(editorActive, (active) => {
  if (!active) editorSidebarMini.value = true;
});
const sidebarMini = computed(() => editorActive.value ? editorSidebarMini.value : preferredSidebarMini.value);
function toggleSidebar() {
  const mode = editorActive.value ? editorSidebarMini : preferredSidebarMini;
  mode.value = !mode.value;
}
const {
  minWidth: minSidebarWidth, maxWidth: maxSidebarWidth, width: sidebarWidth, dragging: resizingSidebar,
  start: startSidebarResize, move: moveSidebarResize, finish: finishSidebarResize, keydown: keySidebarResize,
} = useWorkspaceSidebarWidth();
const threadSectionOpen = useDb("vanta-agent-thread-section-open", true);
const sidebarGroups = ref<InstanceType<typeof WorkspaceSidebarSections> | null>(null);
const termTab = "flex h-6 shrink-0 items-center rounded-md border border-transparent text-xs font-medium transition-colors";
const inactiveTab = "opacity-60 hover:bg-current/10 hover:opacity-100";
const termAction = `size-6 ${inactiveTab} hover:text-current dark:hover:bg-current/10`;
const [DefineSessions, Sessions] = createReusableTemplate();
const sidebarSection = ref("agent");
const sidebarTools = workspaceTools.filter(item => !["agent", "local"].includes(item.view));
const toolGroups = computed(() => [
  { id: "main", label: "" },
  { id: "network", label: t("Jaringan", "Network") },
  { id: "server", label: "Server" },
  { id: "security", label: t("Keamanan", "Security") },
  { id: "system", label: t("Sistem", "System") },
].map(group => ({ ...group, items: sidebarTools.filter(item => item.group === group.id) })));
// ponytail: in-memory last tool; persist with useDb if needed across restarts
const lastTool = ref<View>(sidebarTools[0].view);
watch(menu, (page) => {
  if (page === "agent" || page === "local") {
    sidebarSection.value = page;
  } else {
    sidebarSection.value = "tools";
    lastTool.value = page;
  }
}, { immediate: true });
async function openSidebarSection(value: string) {
  if (view.value === "detail" && value === "tools") return;
  await openMenu(value === "agent" || value === "local" ? value : lastTool.value);
  if (view.value === "detail") sidebarSection.value = "tools"; // Batal meninggalkan formulir.
}

watch([pickedTerm, sidebarSection, sidebarMini], ([key, section]) => {
  if (section === "local" && key) {
    document.getElementById(`terminal-session-${key}`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}, { flush: "post" });

watch(preferredSidebarMini, (mini) => dbSet("vanta-workspace-sidebar-hidden", mini ? "hidden" : "open"));

// Jalankan otomatis saat login (masuk ke tray, tanpa jendela).
const autostart = ref(false);
invoke<boolean>("autostart_enabled").then((v) => (autostart.value = v)).catch(() => {});
async function setAutostart(v: boolean) {
  try {
    await invoke("set_autostart", { enabled: v });
    autostart.value = v;
  } catch (e) {
    toast.error(String(e));
  }
}

// Pembaruan aplikasi. Versi kosong = belum ada yang baru; gagal mengecek (mis. offline) dicoba lagi nanti.
type UpdateChannel = "stable" | "nightly";
const savedUpdateChannel = useDb<"" | UpdateChannel>("vanta-update-channel", "");
const appVersion = ref("");
const isNightlyBuild = computed(() => appVersion.value.includes("-nightly"));
const updateChannel = computed<UpdateChannel>({
  get: () => savedUpdateChannel.value || (isNightlyBuild.value ? "nightly" : "stable"),
  set: (v) => { savedUpdateChannel.value = v; },
});
const newVersion = ref("");
/** Persen unduhan (100 = sedang dipasang); null = tidak sedang memperbarui. */
const updating = ref<number | null>(null);
async function checkUpdate() {
  const version = (await invoke<string | null>("check_update", { channel: updateChannel.value })) ?? "";
  if (updating.value === null) newVersion.value = version;
}
/** Versi yang notifikasinya sudah dijawab. Tombol di header tetap ada. */
const seenVersion = ref("");
const autoCheck = () => checkUpdate().catch(() => {});
getVersion().then((v) => {
  appVersion.value = v;
  autoCheck();
}).catch(() => autoCheck());
getIdentifier().then(id => { isDevBuild.value = id.endsWith(".dev"); }).catch(() => {});
const updateTimer = setInterval(autoCheck, 60 * 60 * 1000);
onUnmounted(() => clearInterval(updateTimer));

function canSleep() {
  return inTray.value && traySleep.value === "deep" && ready.value && !locked.value &&
    resumableViews.has(view.value) && !terms.value.length && !savingLocal &&
    !dirty.value && !meshBusy.value && !authUrl.value && updating.value === null &&
    !tasksOpen.value && !commandPaletteOpen.value && !proxyNeedsUi.value && !orchestratorNeedsUi.value &&
    !document.querySelector('[role="dialog"], [role="alertdialog"]') && agentWorkspace.value?.canSleep();
}

// Retry after idle chats finish flushing, or when a background session ends.
watch(traySleep, (phase, _, onCleanup) => {
  if (!isLinux || phase !== "deep") return;
  let cancelled = false;
  let timer: ReturnType<typeof setTimeout>;
  async function attempt() {
    try {
      if (canSleep() && await prepareForSleep() && !cancelled && canSleep()) {
        await invoke("sleep_main", { view: view.value });
      }
    } catch { /* Keep the hidden window and retry. */ }
    if (!cancelled) timer = setTimeout(attempt, 30_000);
  }
  timer = setTimeout(attempt, 1000);
  onCleanup(() => { cancelled = true; clearTimeout(timer); });
});

const checking = ref(false);
/** Tombol di sidebar: hasilnya selalu diberitahukan, dan notifikasi yang sudah dijawab muncul lagi. */
async function manualCheck() {
  checking.value = true;
  seenVersion.value = "";
  try {
    await checkUpdate();
    if (!newVersion.value) toast.success(t("Vanta sudah versi terbaru", "Vanta is up to date"));
  } catch (e) {
    toast.error(t("Gagal mengecek pembaruan", "Could not check for updates"), { description: String(e) });
  } finally {
    checking.value = false;
  }
}

function changeUpdateChannel(value: unknown) {
  if (value !== "stable" && value !== "nightly") return;
  if (updateChannel.value === value) return;
  updateChannel.value = value;
  newVersion.value = "";
  seenVersion.value = "";
  void manualCheck();
}

async function installUpdate() {
  seenVersion.value = newVersion.value;
  const ok = await confirm({
    title: t(`Perbarui Vanta ke ${newVersion.value}?`, `Update Vanta to ${newVersion.value}?`),
    description: t(
      "Koneksi FortiGate, Exit SSH, WireGuard, dan OpenVPN akan diputus. Terminal, transfer file, dan agent akan ditutup. Setelah itu Vanta dibuka ulang.",
      "FortiGate, SSH Exit, WireGuard and OpenVPN connections will be disconnected. Terminals, file transfers and agents will be closed. Vanta then reopens.",
    ),
    action: t("Perbarui", "Update"),
  });
  if (!ok) return;
  updating.value = 0;
  const progress = new Channel<number>();
  progress.onmessage = (percent) => (updating.value = percent);
  try {
    // Bila berhasil, aplikasi dibuka ulang. Kembali tanpa error = versi barunya sudah tidak ada.
    await invoke("install_update", { channel: updateChannel.value, progress });
    newVersion.value = "";
  } catch (e) {
    toast.error(t("Gagal memperbarui Vanta", "Could not update Vanta"), { description: String(e) });
  } finally {
    updating.value = null;
  }
}
</script>

<template>
  <DefineSessions>
    <Button v-if="!sidebarMini" variant="secondary" size="sm" :aria-label="t('Terminal baru', 'New terminal')"
      class="w-full justify-start" @click="openLocal">
      <Plus /><span>{{ t("Terminal baru", "New terminal") }}</span>
    </Button>
    <ContextActions v-for="tab in terms" :key="tab.key" :items="() => tabMenu(tab)" :disabled="renaming === tab.key">
      <div :id="`terminal-session-${tab.key}`" :data-active="pickedTerm === tab.key"
        :class="sidebarMini
          ? [termTab, pickedTerm === tab.key ? 'bg-current/15' : inactiveTab]
          : ['group flex shrink-0 items-center rounded-md hover:bg-accent', pickedTerm === tab.key && 'bg-accent text-accent-foreground']" @pointerenter="dragOver(tab)">
        <Input v-if="renaming === tab.key" v-model="tab.name" :class="sidebarMini ? 'ml-2 h-5 w-36 bg-background px-1 text-xs text-foreground' : 'h-8 px-2 text-xs'"
          :aria-label="t('Nama terminal', 'Terminal name')"
          @vue:mounted="({ el }) => nextTick(() => el?.select())"
          @keydown="renameTabKey($event, tab)"
          @blur="renaming === tab.key && renameTab(tab)" />
        <template v-else>
          <AppTooltip :text="tabTitle(tab)" :side="sidebarMini ? 'bottom' : 'right'">
            <Button variant="ghost" size="sm" :class="sidebarMini
              ? 'h-full gap-1.5 rounded-none py-0 has-[>svg]:pl-2 has-[>svg]:pr-0 text-xs hover:bg-transparent hover:text-current dark:hover:bg-transparent [&_svg]:size-3'
              : 'min-w-0 flex-1 justify-start pr-1 text-xs'" :aria-label="tabTitle(tab)"
              :aria-current="pickedTerm === tab.key ? 'true' : undefined"
              @pointerdown.left="dragging = tab" @click="openTab(tab.key)">
              <component :is="!tab.id ? Terminal : !tab.transfer ? SquareTerminal : tab.transfer.upload ? Upload : Download" />
              <span class="truncate" :class="sidebarMini && 'max-w-40'">{{ tabTitle(tab) }}</span>
            </Button>
          </AppTooltip>
          <AppTooltip :text="t('Tutup terminal', 'Close terminal')" :side="sidebarMini ? 'bottom' : 'right'">
            <Button variant="ghost" size="icon-xs" :class="sidebarMini
              ? 'mx-0.5 size-5 rounded hover:bg-current/10 hover:text-current dark:hover:bg-current/10 [&_svg]:size-3'
              : 'mr-1 opacity-0 group-hover:opacity-100 focus-visible:opacity-100'"
              :aria-label="`${t('Tutup terminal', 'Close terminal')} ${tabTitle(tab)}`"
              @mousedown.prevent @click="closeTerm(tab.key)">
              <X />
            </Button>
          </AppTooltip>
        </template>
      </div>
    </ContextActions>
  </DefineSessions>
  <Toaster />
  <ConfirmDialog />
  <TerminalPasswordDialog />
  <CommandPalette v-model:open="commandPaletteOpen" :data="searchData" :initial="searchScope" :initial-folder="searchFolder"
    @run="runSearchAction" @show-files="showFileSearchResults" />
  <!-- Kunci sekarang: tombol pintas aplikasi di belakangnya tidak ikut menerima tombol. -->
  <LockScreen v-if="locked" @keydown.stop @unlocked="locked = false" @reset="reloadPage" />
  <!-- Bukan toast: toast yang dibuat saat jendela masih di tray salah mengukur tingginya. -->
  <div
    v-if="newVersion && newVersion !== seenVersion && updating === null"
    role="status"
    class="fixed right-6 bottom-6 z-40 grid w-80 animate-in gap-3 rounded-[15px] border bg-popover p-4 text-popover-foreground shadow-lg fade-in-0 slide-in-from-bottom-4"
  >
    <div class="flex gap-3">
      <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-accent text-accent-foreground"><Download class="size-4" /></span>
      <div class="min-w-0">
        <p class="text-sm font-bold">{{ t(`Vanta ${newVersion} tersedia`, `Vanta ${newVersion} is available`) }}</p>
        <p class="mt-0.5 text-xs text-muted-foreground">
          {{ t("Unduh dan pasang langsung dari GitHub Releases.", "Download and install it straight from GitHub Releases.") }}
        </p>
      </div>
    </div>
    <div class="flex justify-end gap-2">
      <Button variant="ghost" size="sm" @click="seenVersion = newVersion">{{ t("Nanti", "Later") }}</Button>
      <Button size="sm" @click="installUpdate">{{ t("Perbarui", "Update") }}</Button>
    </div>
  </div>
  <ContextActions :items="textMenu">
  <div
    @pointerdown.capture="resetPetStandby"
    @input="onPetInput"
    @keydown.capture="onPetKeydown"
    class="grid h-screen grid-rows-[minmax(0,1fr)_auto] overflow-hidden bg-sidebar"
    :class="resizingSidebar ? 'cursor-col-resize select-none' : !sidebarMini && 'motion-safe:transition-[grid-template-columns] duration-200'"
    :style="{
      gridTemplateColumns: `${sidebarMini ? 56 : sidebarWidth}px minmax(0,1fr)`,
    }"
  >
    <aside
      id="vanta-sidebar"
      :data-sidebar-mode="sidebarMini ? 'mini' : 'full'"
      :aria-label="t('Ruang kerja Vanta', 'Vanta workspace')"
      class="flex min-h-0 min-w-0 flex-col bg-sidebar"
      :class="sidebarMini ? 'relative' : 'overflow-hidden'"
      :style="sidebarMini ? { '--thread-panel-width': `${sidebarWidth}px` } : undefined"
    >
      <div class="flex h-11 shrink-0 items-stretch border-b" :class="sidebarMini ? 'w-full' : isMac && 'gap-1 px-1'">
        <WindowControls v-if="isMac && !sidebarMini" mac class="[&_button]:size-[28px]" />
        <AppTooltip text="VPN, Agent and Terminal" side="right">
          <div
            data-tauri-drag-region
            class="pointer-events-auto flex min-w-0 flex-1 items-center gap-2 *:pointer-events-none"
            :class="sidebarMini ? 'justify-center' : isMac ? 'pr-2' : 'px-3'"
            @pointerdown="(event) => { if (hasOpenModal()) event.stopPropagation(); }"
          >
            <AppLogo :dev="isDevBuild" class="size-6 shrink-0" />
            <span v-show="!sidebarMini" class="truncate font-display text-base font-bold">{{ appName }}</span>
          </div>
        </AppTooltip>
      </div>

      <WorkspaceSidebarSections ref="sidebarGroups" v-model="sidebarSection" :mini="sidebarMini" @open="openSidebarSection">
        <template #agent="{ close }">
          <div class="shrink-0 px-2">
            <Button variant="secondary" class="min-h-9 w-full justify-start gap-2.5 px-3 text-[13px]"
              @click="close(); agentWorkspace?.compose()">
              <Pencil class="size-4" aria-hidden="true" />
              {{ t("Thread baru", "New thread") }}
            </Button>
          </div>
          <div id="app-thread-sidebar" class="mt-2 flex min-h-0 flex-col"
            :class="sidebarMini || threadSectionOpen ? 'flex-1 overflow-hidden' : 'shrink-0'" />
        </template>
        <template #tools="{ close }">
          <h2 v-if="sidebarMini" class="px-4 py-2 text-xs font-semibold uppercase text-label">Tools</h2>
          <nav :aria-label="t('Alat ruang kerja', 'Workspace tools')" class="overlay-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain px-2">
            <template v-for="group in toolGroups" :key="group.id">
              <h3 v-if="group.label" :id="`tool-group-${group.id}`" class="px-2.5 pt-2 text-[11px] font-medium text-label">{{ group.label }}</h3>
              <ul class="grid list-none gap-0.5 py-1" :aria-labelledby="group.label ? `tool-group-${group.id}` : undefined">
                <li v-for="n in group.items" :key="n.view">
                  <Button variant="ghost" size="sm" class="h-8 w-full justify-start gap-2.5 px-2.5 text-[13px]"
                    :class="menu === n.view ? 'bg-accent/65 text-accent-foreground shadow-[inset_2px_0_0_var(--primary)]' : 'text-foreground/85'"
                    :aria-current="menu === n.view ? 'page' : undefined" @click="close(); openMenu(n.view)">
                    <component :is="n.icon" class="size-4" aria-hidden="true" />
                    <span class="truncate">{{ title(n.view) }}</span>
                  </Button>
                </li>
              </ul>
            </template>
          </nav>
        </template>
        <template #terminal>
          <Sessions v-if="!sidebarMini" />
        </template>
      </WorkspaceSidebarSections>

      <div v-if="!sidebarMini" class="mt-auto flex shrink-0 items-center gap-1.5 border-t px-2 py-1 text-[11px] text-muted-foreground">
        <component
          :is="connectedCount ? ShieldCheck : ShieldOff"
          class="size-4 shrink-0"
          :class="connectedCount ? 'text-success' : undefined"
          aria-hidden="true"
        />
        <span class="min-w-0 flex-1 truncate" role="status">
          {{ connectedCount ? t(`${connectedCount} VPN aktif`, `${connectedCount} VPN active`) : t("Tidak ada VPN aktif", "No active VPN") }}
        </span>
        <span class="shrink-0 tabular-nums">v{{ appVersion }}</span>
        <AppTooltip :text="t('Cek pembaruan', 'Check for updates')">
          <Button
            variant="ghost"
            size="icon-xs"
            class="transition-colors"
            :disabled="checking || updating !== null"
            :aria-label="t('Cek pembaruan', 'Check for updates')"
            @click="manualCheck"
          >
            <SpinIcon :spinning="checking"><RefreshCw /></SpinIcon>
          </Button>
        </AppTooltip>
      </div>
    </aside>

    <div
      v-if="!sidebarMini"
      role="separator"
      tabindex="0"
      aria-orientation="vertical"
      aria-controls="vanta-sidebar"
      :aria-label="t('Ubah lebar sidebar', 'Resize sidebar')"
      :aria-valuemin="minSidebarWidth"
      :aria-valuemax="maxSidebarWidth"
      :aria-valuenow="sidebarWidth"
      class="relative z-10 col-start-2 row-start-1 w-2 cursor-col-resize touch-none self-stretch justify-self-start before:pointer-events-none before:absolute before:top-1/2 before:left-1/2 before:h-6 before:w-0.5 before:-translate-1/2 before:rounded-full before:bg-border after:pointer-events-none after:absolute after:inset-y-0 after:left-1/2 after:w-0.5 after:-translate-x-1/2 after:rounded-full hover:after:bg-primary/60 focus-visible:after:bg-primary focus-visible:outline-none"
      :class="resizingSidebar && 'after:bg-primary'"
      @pointerdown="startSidebarResize"
      @pointermove="moveSidebarResize"
      @pointerup="finishSidebarResize"
      @pointercancel="finishSidebarResize"
      @lostpointercapture="finishSidebarResize"
      @keydown="keySidebarResize"
    />

    <!-- Shared inset surface: contextual toolbar and page content stay in one panel. -->
    <main
      id="vanta-workspace-inset"
      class="relative col-start-2 row-start-1 flex min-h-0 min-w-0 flex-col overflow-clip rounded-t-xl bg-background"
    >
      <!-- Jendela tanpa frame bawaan: header ini jadi area geser + tombol jendela. -->
      <header
        data-app-header
        @pointerdown="onTopBarPointerDown"
        @mousedown.capture="onTopBarMouseDownCapture"
        @click.capture="onTopBarClickCapture"
        @mousedown="moveWindowFromTopBar"
        aria-label="Toolbar Vanta"
        class="grid h-11 min-w-0 shrink-0 grid-cols-[minmax(0,1fr)_clamp(9rem,33.333%,18rem)_minmax(min-content,1fr)] items-center gap-1.5 border-b"
        :class="isMac && sidebarMini ? 'px-1' : 'px-3'"
      >
        <div class="flex min-w-0 items-center gap-1.5">
          <WindowControls v-if="isMac && sidebarMini" mac />
          <AppTooltip :text="sidebarMini ? t('Bentangkan sidebar', 'Expand sidebar') : t('Ciutkan sidebar', 'Collapse sidebar')">
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              class="shrink-0 text-muted-foreground"
              :aria-label="sidebarMini ? t('Bentangkan sidebar', 'Expand sidebar') : t('Ciutkan sidebar', 'Collapse sidebar')"
              :aria-expanded="!sidebarMini"
              aria-controls="vanta-sidebar"
              @click="toggleSidebar"
            >
              <component :is="sidebarMini ? PanelLeftOpen : PanelLeftClose" class="size-[18px]" />
            </Button>
          </AppTooltip>
          <!-- Target teleport tetap terpasang saat pindah halaman. -->
          <div v-show="showAgentHeader" class="flex min-w-0 flex-1 items-center gap-2">
            <Sparkles v-if="view === 'agent'" class="pointer-events-none hidden size-3.5 shrink-0 text-accent-foreground sm:block" />
            <h1 class="shrink-0 text-sm font-semibold">{{ title(menu) }}</h1>
            <div id="agent-thread-header" @click="activateThreadHeader" class="flex min-w-0 flex-1 items-center empty:hidden" />
          </div>
          <span v-if="!showAgentHeader && view !== 'vpn'" class="min-w-0 truncate text-sm font-semibold">{{ title(menu) }}</span>
        </div>
        <GlobalSearchTrigger @click="openSearch()" />
        <div class="flex items-center justify-end gap-1.5">
          <div data-window-no-drag class="flex shrink-0 items-center gap-0.5">
            <AgentTasks
              v-model:open="tasksOpen"
              :scope="agentWorkspace?.footer?.scope ?? ''"
              :queued="agentWorkspace?.footer?.queued"
              :running="agentWorkspace?.footer?.running"
              :busy="agentWorkspace?.footer?.busy"
              :can-send="agentWorkspace?.footer?.canSend"
              :sending="agentWorkspace?.footer?.sendingQueued"
              @loaded="(tasks, queued) => agentWorkspace?.footer?.syncQueue(tasks, queued)"
              @send="id => agentWorkspace?.footer?.send(id)"
              @rename="(id, text) => agentWorkspace?.footer?.rename(id, text)"
              @remove="id => agentWorkspace?.footer?.remove(id)"
              @stop="agentWorkspace?.footer?.stop()"
            />
            <div v-show="showAgentHeader" id="agent-toolbar-actions" class="flex shrink-0 items-center gap-0.5 empty:hidden" />
          </div>
          <AppTooltip v-if="newVersion" :text="t(`Perbarui ke ${newVersion}`, `Update to ${newVersion}`)">
            <Button
              variant="secondary"
              size="xs"
              class="h-7"
              :disabled="updating !== null"
              :aria-label="t(`Perbarui ke ${newVersion}`, `Update to ${newVersion}`)"
              @click="installUpdate"
            >
              <LoaderCircle v-if="updating !== null" class="animate-spin" />
              <Download v-else />
              <span class="hidden xl:inline">{{ updating === null ? newVersion : updating < 100 ? `${updating}%` : t("Memasang…", "Installing…") }}</span>
            </Button>
          </AppTooltip>
          <Separator v-if="!isMac" orientation="vertical" class="mx-1 data-[orientation=vertical]:h-4" />
          <WindowControls v-if="!isMac" :mac="false" />
        </div>
      </header>

      <div ref="workspaceSplit" v-show="showTerm || view === 'agent'" class="@container/workspace flex min-h-0 min-w-0 flex-1">
      <div class="flex min-h-0 min-w-0 flex-1 flex-col @[48rem]/workspace:flex-row">
      <div
        v-show="showTerm" class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
        :style="showTerm ? { background: THEMES[termConfig.theme].colors.background, color: THEMES[termConfig.theme].colors.foreground } : undefined"
      >
      <!-- Baris sendiri, bukan melayang: kontrol tidak boleh menutupi teks terminal. Saat sidebar terbuka, tab ada di sidebar. -->
      <nav v-if="showTerm" aria-label="Terminal" class="flex shrink-0 items-center gap-1 border-b border-current/10 p-1">
        <TabStrip v-if="sidebarMini" :active="pickedTerm">
          <Sessions />
        </TabStrip>
        <AppTooltip v-if="sidebarMini" :text="t('Tab baru', 'New tab')">
          <Button variant="ghost" size="icon-xs" :class="[termTab, inactiveTab, 'w-6 hover:text-current dark:hover:bg-current/10']"
            :aria-label="t('Tab baru', 'New tab')" @click="openLocal">
            <Plus class="size-3" />
          </Button>
        </AppTooltip>
        <div role="group" :aria-label="t('Kontrol terminal', 'Terminal controls')"
          class="ml-auto flex shrink-0 items-center gap-0.5"
          @mousedown.prevent>
          <AppTooltip :text="agentPanelLabel">
            <Button type="button" variant="ghost" size="icon-sm" :class="[termAction, terminalAgentOpen && 'bg-current/15 opacity-100']"
              :aria-label="agentPanelLabel"
              :aria-expanded="terminalAgentOpen"
              aria-controls="agent-workspace-panel"
              @click="terminalAgentOpen ? closeTerminalAgent() : askFromTerminal()"
            >
              <Sparkles class="size-4" aria-hidden="true" />
            </Button>
          </AppTooltip>
          <TerminalSshMenu :hosts="sshHosts" :trigger-class="[termAction, 'w-9 text-current data-[state=open]:bg-current/15 data-[state=open]:text-current data-[state=open]:opacity-100']" @connect="openTerm" @manage="openMenu('ssh')" />
          <AppTooltip v-if="shownHost" :text="t('Transfer file (SCP)', 'Transfer files (SCP)')">
            <Button variant="ghost" size="icon-sm" :class="termAction"
              type="button"
              :aria-label="t('Transfer file (SCP)', 'Transfer files (SCP)')"
              @click="openTransfer(shownHost)"
            >
              <ArrowUpDown class="size-4" aria-hidden="true" />
            </Button>
          </AppTooltip>
          <template v-if="shownTerm && !shownTerm.transfer && !shownTerm.proxyAgent">
            <AppTooltip v-if="typeof shownTerm.root !== 'number'" :text="withKey(t('Tutup panel yang aktif', 'Close the active pane'), termConfig.closePaneKey)">
              <Button variant="ghost" size="icon-sm" :class="termAction"
                type="button"
                :aria-label="t('Tutup panel yang aktif', 'Close the active pane')"
                @click="closePane(shownTerm, shownTerm.pane)"
              >
                <SquareX class="size-4" aria-hidden="true" />
              </Button>
            </AppTooltip>
            <AppTooltip :text="withKey(t('Bagi ke kanan', 'Split right'), termConfig.splitRightKey)">
              <Button variant="ghost" size="icon-sm" :class="termAction"
                type="button"
                :aria-label="t('Bagi ke kanan', 'Split right')"
                @click="splitPane(shownTerm, true)"
              >
                <Columns2 class="size-4" aria-hidden="true" />
              </Button>
            </AppTooltip>
            <AppTooltip :text="withKey(t('Bagi ke bawah', 'Split down'), termConfig.splitDownKey)">
              <Button variant="ghost" size="icon-sm" :class="termAction"
                type="button"
                :aria-label="t('Bagi ke bawah', 'Split down')"
                @click="splitPane(shownTerm, false)"
              >
                <Rows2 class="size-4" aria-hidden="true" />
              </Button>
            </AppTooltip>
          </template>
          <AppTooltip :text="t('Pengaturan terminal', 'Terminal settings')">
            <Button variant="ghost" size="icon-sm" :class="termAction"
              type="button"
              :aria-label="t('Pengaturan terminal', 'Terminal settings')"
              @click="openTermSettings"
            >
              <Settings2 class="size-4" aria-hidden="true" />
            </Button>
          </AppTooltip>
        </div>
      </nav>
      <!-- v-show, bukan v-if: terminal tetap hidup saat tidak tampil. -->
      <div v-show="showTerm" class="relative min-h-0 flex-1">
        <SplitTerminal
          v-for="x in terms"
          v-show="termKey === x.key"
          :key="x.key"
          :tab="x"
          :active="showTerm && termKey === x.key"
          @ask-agent="askFromTerminal"
          @close="closeTerm(x.key)"
          @activate="openTab(x.key)"
        />
      </div>
      </div>

      <AppTooltip v-if="terminalAgentOpen" :side="terminalAgentWide ? 'left' : 'top'" :text="t('Geser untuk ubah ukuran · Klik 2x untuk reset', 'Drag to resize · Double-click to reset')">
        <div
          role="separator"
          :aria-orientation="terminalAgentWide ? 'vertical' : 'horizontal'"
          tabindex="0"
          :aria-label="terminalAgentWide ? t('Ubah lebar panel Agent', 'Resize Agent panel width') : t('Ubah tinggi panel Agent', 'Resize Agent panel height')"
          :aria-valuenow="terminalAgentWide ? clampedTerminalAgentWidth : clampedTerminalAgentHeight"
          class="relative z-10 shrink-0 touch-none select-none outline-none before:absolute before:transition-colors focus-visible:before:bg-ring"
          :class="[
            terminalAgentWide
              ? '-mx-1 w-2 cursor-col-resize before:inset-y-0 before:left-1/2 before:w-px before:-translate-x-1/2 focus-visible:before:w-0.5'
              : '-my-1 h-2 cursor-row-resize before:inset-x-0 before:top-1/2 before:h-px before:-translate-y-1/2 focus-visible:before:h-0.5',
            draggingTerminalAgent
              ? (terminalAgentWide ? 'before:w-0.5 before:bg-primary' : 'before:h-0.5 before:bg-primary')
              : (terminalAgentWide ? 'before:bg-border hover:before:w-0.5 hover:before:bg-primary/70' : 'before:bg-border hover:before:h-0.5 hover:before:bg-primary/70'),
          ]"
          @mousedown.prevent
          @pointerdown="grabTerminalAgent"
          @pointermove="dragTerminalAgent"
          @pointerup="draggingTerminalAgent = false"
          @pointercancel="draggingTerminalAgent = false"
          @dblclick="resetTerminalAgentSize"
          @keydown="onTerminalAgentSeparatorKey"
        />
      </AppTooltip>

      <!-- v-show, bukan v-if: agent tetap hidup saat pindah menu. -->
      <div
        id="agent-workspace-panel"
        v-show="view === 'agent' || terminalAgentOpen"
        class="flex min-h-0 min-w-0 flex-col"
        :class="terminalAgentOpen ? 'shrink-0 overflow-hidden bg-card' : 'flex-1'"
        :style="terminalAgentStyle"
      >
        <div v-show="terminalAgentOpen" class="flex h-10 shrink-0 items-center gap-1 border-b pr-1.5 pl-3">
          <Sparkles class="size-4 text-muted-foreground" />
          <div id="terminal-agent-header" class="flex min-w-0 flex-1 items-center">
            <strong v-if="!agentWorkspace?.current" class="ml-2 text-sm">Agent</strong>
          </div>
          <AppTooltip :text="t('Buka halaman Agent', 'Open Agent page')">
            <Button variant="ghost" size="icon-sm" :aria-label="t('Buka halaman Agent', 'Open Agent page')" @click="openMenu('agent')"><ArrowUpRight /></Button>
          </AppTooltip>
          <AppTooltip :text="t('Tutup panel Agent', 'Close Agent panel')">
            <Button variant="ghost" size="icon-sm" :aria-label="t('Tutup panel Agent', 'Close Agent panel')" @click="closeTerminalAgent"><X /></Button>
          </AppTooltip>
        </div>
        <AgentWorkspace
          ref="agentWorkspace"
          :in-terminal="terminalAgentOpen"
          @show-terminal-agent="terminalAgentOpen = showTerm"
          v-model:thread-section-open="threadSectionOpen"
          :active="desktopReady && (view === 'agent' || terminalAgentOpen) && uiVisible"
          :in-tray="inTray"
          :tray-sleep="traySleep"
          :tasks-open="tasksOpen"
          :sidebar-mini="sidebarMini"
          @state="(running, busy, count, waiting) => Object.assign(agent, { running, busy, count, waiting })"
          @failure="reactToPetFailure"
          @activate="sidebarGroups?.close(); openMenu('agent')"
          @manage-agents="preferenceTab = 'agent'; openMenu('preferences')"
          @run-command="(command, cwd) => runSnippet(0, command, cwd)"
        />
      </div>

      </div>
      </div>

      <!-- Hanya isi halaman yang di-scroll; header tetap di luar. -->
      <div class="min-h-0 flex-1 overflow-auto px-4" :class="(showTerm || view === 'agent') && 'hidden'">
      <div class="workspace-page flex min-w-0 flex-col gap-5 pt-2 pb-8">
        <Button v-if="view === 'terminal' || view === 'transfer'" variant="link" class="-mb-4 self-start px-0 text-muted-foreground hover:text-foreground" @click="view = backTo">
          <ArrowLeft /> {{ t("Kembali", "Back") }}
        </Button>

        <WorkspacePagePanel v-if="view === 'connections'" :title="title('connections')"
          :description="t('Kelola koneksi, VPN, dan agent dalam satu ruang kerja.', 'Manage your connections, VPN, and agents in one place.')">
          <div><Server aria-hidden="true" /><dt>{{ t("Koneksi", "Connections") }}</dt><dd>{{ profiles.length }}</dd></div>
          <div><ShieldCheck aria-hidden="true" /><dt>VPN</dt><dd>{{ connectedCount }}</dd></div>
          <div><Sparkles aria-hidden="true" /><dt>Agent</dt><dd>{{ agent.count }}</dd></div>
        </WorkspacePagePanel>
        <WorkspacePagePanel v-else-if="view === 'vpn'" :title="title('vpn')"
          :description="hero ? [
            hero.name,
            PHASE_TEXT[phaseOf(hero)],
            messageOf(hero),
            active.length > 1 ? t('Koneksi aktif lain: ', 'Other active connections: ') + active.filter(profile => profile.id !== hero?.id).map(profile => profile.name).join(', ') : '',
          ].filter(Boolean).join(' · ') : t('Tidak ada VPN yang terhubung.', 'No VPN is connected.')">
          <template v-if="hero">
            <div><ShieldCheck aria-hidden="true" /><dt>{{ t("Tipe", "Type") }}</dt><dd>{{ KINDS[hero.kind].label }}</dd></div>
            <div><Server aria-hidden="true" /><dt>{{ hero.kind === 'tailscale' || hero.kind === 'netbird' ? 'IP' : 'Server' }}</dt><dd>{{ heroAddress(hero) }}</dd></div>
            <div><Timer aria-hidden="true" /><dt>{{ t("Lama terhubung", "Connected for") }}</dt><dd>{{ duration(hero.id) }}</dd></div>
          </template>
          <template v-else>
            <div><ShieldOff aria-hidden="true" /><dt>{{ t("Profil VPN", "VPN profiles") }}</dt><dd>{{ vpns.length }}</dd></div>
          </template>
        </WorkspacePagePanel>
        <WorkspacePagePanel v-else-if="view === 'ssh'" :title="title('ssh')"
          :description="t('Buka sesi SSH ke server Anda dari Vanta.', 'Open SSH sessions to your servers from Vanta.')">
          <div><Server aria-hidden="true" /><dt>{{ t("Server SSH", "SSH servers") }}</dt><dd>{{ sshHosts.length }}</dd></div>
        </WorkspacePagePanel>
        <WorkspacePagePanel v-else-if="view === 'preferences' || view === 'transfer'" :title="title(view)"
          :description="view === 'preferences'
            ? t('Sesuaikan tampilan, perilaku, keamanan, dan pintasan Vanta.', 'Customize Vanta appearance, behavior, security, and shortcuts.')
            : transferHost ? transferHost.name : undefined" />

        <OverviewDashboard
          v-if="view === 'overview' && traySleep === 'awake'"
          :profiles="profiles" :hero="hero" :phase-of="phaseOf" :address="heroAddress" :duration="duration"
          :terms="terms" :agent="agent" :activity="activity" :now="now"
          @go="(v) => openMenu(v as View)" @detail="openDetail" @tab="openTab"
        />

        <div v-if="view === 'local'" class="workspace-actions justify-end">
          <Button variant="outline" @click="openTermSettings">
            <Settings2 class="size-4" /> {{ t("Pengaturan terminal", "Terminal settings") }}
          </Button>
          <TerminalSshMenu :hosts="sshHosts" @connect="openTerm" @manage="openMenu('ssh')" />
          <Button @click="openLocal"><Terminal class="size-4" /> {{ t("Buka terminal", "Open terminal") }}</Button>
        </div>

        <!-- Tabel koneksi -->
        <template v-if="view === 'connections' || view === 'vpn'">
          <ConnectionTable
            :profiles="view === 'connections' ? listedConnections : vpns"
            :target="view === 'vpn' ? searchTargetRow : undefined"
            @handled="searchTargetRow = undefined"
            :key="view"
            :workspace="view === 'connections'"
            :filtered="view === 'connections' && connectionFilters.some(f => f.selected.length)"
            :favorites="favorites"
            :last-used="lastUsed"
            @favorite="toggleFavorite"
            @transfer="openTransfer"
            :phase-of="phaseOf"
            :busy="!!meshBusy"
            @open="openDetail"
            @duplicate="duplicateProfile"
            @connect="quickConnect"
            @delete="removeProfile"
            @disconnect="disconnect"
          >
            <template v-if="view === 'connections'" #filters><TableFilters :filters="connectionFilters" /></template>
            <template #actions>
              <template v-if="view === 'vpn' && hero">
                <Button variant="outline" @click="openDetail(hero)">{{ t("Lihat detail", "View details") }}</Button>
                <Button variant="secondary" @click="disconnect(hero)">Disconnect</Button>
              </template>
              <DropdownMenu v-if="!isMac">
                <DropdownMenuTrigger as-child>
                  <Button variant="outline">
                    <FileDown class="size-4" /> {{ t("Impor config", "Import config") }} <ChevronDown class="size-4 opacity-60" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" :side-offset="6" class="min-w-52">
                  <DropdownMenuItem v-for="k in IMPORT_KINDS" :key="k.kind" class="py-2" @select="onImport(k.kind)">
                    <KindIcon :kind="k.kind" />
                    <span class="font-medium">{{ k.label }}</span>
                    <span class="ml-auto text-xs text-muted-foreground">{{ k.hint }}</span>
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </template>
            <template #add>
              <Button @click="connectionType.selected.length === 1 && connectionType.selected[0] === 'ssh' && view === 'connections' ? addSsh() : startAdd()">
                <Plus class="size-4" /> {{ t("Tambah koneksi", "Add connection") }}
              </Button>
            </template>
          </ConnectionTable>
        </template>
        <div v-if="view === 'connections'" class="workspace-status">
          <Button variant="outline" class="h-auto whitespace-normal" @click="openMenu('vpn')"><ShieldCheck /><span>VPN<strong>{{ connectedCount ? t("Terhubung", "Connected") : t("Terputus", "Disconnected") }}</strong></span><ArrowUpRight /></Button>
          <Button variant="outline" class="h-auto whitespace-normal" @click="openMenu('agent')"><Sparkles /><span>Agent<strong>{{ agent.running ? t("Agent aktif", "Agent running") : t("Buka agent", "Open agent") }}</strong></span><ArrowUpRight /></Button>
          <Button variant="outline" class="h-auto whitespace-normal" @click="openMenu('local')"><Terminal /><span>Terminal<strong>{{ terms.length }} {{ t("sesi terbuka", "open sessions") }}</strong></span><ArrowUpRight /></Button>
        </div>
        <ConnectionTable
          v-if="view === 'ssh'"
          ssh
          :profiles="sshHosts"
          :target="searchTargetRow"
          @handled="searchTargetRow = undefined"
          :phase-of="phaseOf"
          :busy="false"
          @open="openDetail"
          @duplicate="duplicateProfile"
          @connect="quickConnect"
          @transfer="openTransfer"
          @delete="removeProfile"
        >
          <template #actions>
              <Button variant="outline" @click="openTermSettings">
                <Settings2 class="size-4" /> {{ t("Pengaturan terminal", "Terminal settings") }}
              </Button>
          </template>
          <template #add>
              <Button @click="addSsh">
                <Plus class="size-4" /> {{ t("Tambah SSH", "Add SSH") }}
              </Button>
          </template>
        </ConnectionTable>

        <KeepAlive :include="proxyNeedsUi ? ['WorkspaceProxy'] : []">
          <WorkspaceProxy @needs-ui="proxyNeedsUi = $event" v-if="view === 'proxy'" :target="searchTargetRow" @handled="searchTargetRow = undefined" @open-agent="openProxyAgent" />
        </KeepAlive>
        <WorkspaceDocker v-if="view === 'docker'" :hosts="sshHosts" />
        <WorkspaceFiles ref="filesWorkspace" :target="fileTarget" @handled="fileTarget = undefined" v-if="view === 'files'" :hosts="sshHosts"
          @search="folder => openSearch('files', folder)" />
        <WorkspaceKeys :target="searchTargetRow" @handled="searchTargetRow = undefined" v-if="view === 'keys'" :hosts="sshHosts" />
        <WorkspaceVault ref="vaultPanel" :target="searchTargetRow" @handled="searchTargetRow = undefined" v-if="view === 'vault'" :hide-seconds="vaultTimeout" />
        <WorkspaceSnippets :target="searchTargetRow" @handled="searchTargetRow = undefined" v-if="view === 'snippets'" :tabs="terms" @run="runSnippet" />
        <KeepAlive :include="orchestratorNeedsUi ? ['AgentOrchestratorSettings'] : []">
          <AgentOrchestratorSettings @needs-ui="orchestratorNeedsUi = $event" v-if="view === 'orchestrators'" :target="searchTargetRow" @handled="searchTargetRow = undefined" />
        </KeepAlive>
        <section v-if="view === 'preferences'" class="grid gap-5">
          <Tabs v-model="preferenceTab">
            <AnimatedTabsList class="h-auto flex-wrap justify-start">
              <TabsTrigger v-for="(label, key) in preferencePages" :key="key" :value="key">{{ label }}</TabsTrigger>
            </AnimatedTabsList>
          </Tabs>
          <!-- Panel preferensi: tiap panel punya key, jadi transisi berjalan saat tab berganti. -->
          <Transition name="tab-panel" mode="out-in">
            <div v-if="preferenceTab === 'general'" key="general" class="grid gap-5">
              <section class="rounded-[15px] border bg-card p-6">
                <h2 class="mb-5 text-xl font-bold">{{ t("Umum", "General") }}</h2>
                <FieldGroup class="gap-6">
                  <SettingRow id="pref-lang" :label="t('Bahasa', 'Language')">
                    <Select :model-value="lang" @update:model-value="(v) => setLang(v as Lang)">
                      <SelectTrigger id="pref-lang" class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent><SelectItem value="id">Indonesia</SelectItem><SelectItem value="en">English</SelectItem></SelectContent>
                    </Select>
                  </SettingRow>
                  <SettingRow id="pref-start" :label="t('Halaman awal', 'Startup page')" :description="t('Vanta membuka AI Agent secara bawaan.', 'Vanta opens AI Agent by default.')">
                    <Select v-model="startPage">
                      <SelectTrigger id="pref-start" class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent><SelectItem v-for="v in (['agent', 'overview', 'connections', 'vpn', 'ssh', 'local'] as const)" :key="v" :value="v">{{ title(v) }}</SelectItem></SelectContent>
                    </Select>
                  </SettingRow>
                  <FieldSeparator />
                  <SwitchField id="pref-autostart" :model-value="autostart" :label="t('Jalankan saat login', 'Launch at login')" :description="t('Vanta berjalan di tray setelah Anda masuk ke komputer.', 'Vanta starts in the tray after you sign in.')" @update:model-value="setAutostart" />
                </FieldGroup>
              </section>

              <section class="rounded-[15px] border bg-card p-6">
                <h2 class="mb-5 text-xl font-bold">{{ t("Notifikasi", "Notifications") }}</h2>
                <FieldGroup class="gap-6">
                  <SwitchField
                    id="pref-task-notifications"
                    v-model="taskNotifications"
                    :label="t('Notifikasi sistem', 'System notifications')"
                    :description="t('Tampilkan notifikasi saat task agent selesai, juga saat proses lain (koneksi, transfer, pembaruan, dll.) selesai atau gagal ketika jendela Vanta tidak aktif atau di tray.', 'Show a notification when an agent task finishes, and when other processes (connections, transfers, updates, etc.) finish or fail while the Vanta window is inactive or in the tray.')"
                  />
                  <SwitchField
                    id="pref-task-notification-sound"
                    v-model="taskNotificationSound"
                    :disabled="!taskNotifications"
                    :label="t('Suara notifikasi', 'Notification sound')"
                    :description="t('Putar bunyi bersama notifikasi.', 'Play a sound with notifications.')"
                  />
                  <FieldSeparator />
                  <SettingRow id="pref-notify-test" :label="t('Uji notifikasi', 'Test notification')" :description="t('Kirim satu notifikasi contoh sesuai pengaturan di atas.', 'Send a sample notification using the settings above.')">
                    <Button id="pref-notify-test" variant="outline" class="justify-self-start" :disabled="!taskNotifications" @click="invoke('notify', { title: 'Vanta', body: t('Notifikasi berfungsi.', 'Notifications are working.') })">
                      {{ t("Kirim notifikasi uji", "Send test notification") }}
                    </Button>
                  </SettingRow>
                </FieldGroup>
              </section>

              <section class="rounded-[15px] border bg-card p-6">
                <h2 class="mb-5 text-xl font-bold">{{ t("Keamanan", "Security") }}</h2>
                <FieldGroup class="gap-6">
                  <MasterPasswordSettings />
                  <DatabaseBackupSettings />
                  <SettingRow id="pref-search-history" :label="t('Riwayat pencarian', 'Search history')">
                    <Button id="pref-search-history" variant="outline" size="sm" :disabled="!searchHistory.length" @click="clearSearchHistory">{{ t("Hapus riwayat pencarian", "Clear search history") }}</Button>
                  </SettingRow>
                  <SettingRow id="pref-vault" :label="t('Sembunyikan isi Vault setelah', 'Hide revealed secrets after')">
                    <Select v-model="vaultTimeout">
                      <SelectTrigger id="pref-vault" class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent><SelectItem v-for="n in [15, 30, 60]" :key="n" :value="n">{{ n }} {{ t("detik", "seconds") }}</SelectItem></SelectContent>
                    </Select>
                  </SettingRow>
                </FieldGroup>
              </section>

              <section class="rounded-[15px] border bg-card p-6">
                <h2 class="mb-5 text-xl font-bold">{{ t("Tentang", "About") }}</h2>
                <FieldGroup class="gap-6">
                  <SettingRow
                    id="pref-update-channel"
                    :label="t('Saluran pembaruan', 'Update channel')"
                    :description="updateChannel === 'nightly'
                      ? t('Mengikuti build Nightly terbaru dari main (prerelease). Anda dapat kembali ke Stabil kapan saja.', 'Follows the latest Nightly builds from main (prerelease). You can switch back to Stable at any time.')
                      : t('Hanya menerima rilis stabil resmi. Pilih Nightly untuk mencoba fitur terbaru lebih awal.', 'Receives official stable releases only. Choose Nightly to try new features early.')"
                  >
                    <Select :model-value="updateChannel" :disabled="checking || updating !== null" @update:model-value="changeUpdateChannel">
                      <SelectTrigger id="pref-update-channel" class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem value="stable">{{ t("Stabil", "Stable") }}</SelectItem>
                        <SelectItem value="nightly">Nightly</SelectItem>
                      </SelectContent>
                    </Select>
                  </SettingRow>
                  <FieldSeparator />
                  <SettingRow
                    id="pref-update"
                    :label="`Vanta ${appVersion}`"
                    :description="updateChannel === 'nightly'
                      ? t('Periksa build Nightly terbaru di GitHub Releases.', 'Check GitHub Releases for the latest Nightly build.')
                      : t('Periksa versi stabil terbaru di GitHub Releases.', 'Check GitHub Releases for the latest stable version.')"
                  >
                    <div class="flex flex-wrap items-center gap-2">
                      <Button id="pref-update" variant="outline" class="px-3 transition-colors" :disabled="checking || updating !== null" @click="manualCheck">
                        <SpinIcon :spinning="checking"><RefreshCw /></SpinIcon>{{ t("Cek pembaruan", "Check for updates") }}
                      </Button>
                      <Button v-if="newVersion" :disabled="updating !== null" @click="installUpdate">
                        <LoaderCircle v-if="updating !== null" class="animate-spin" />
                        <Download v-else />
                        {{ updating === null ? t(`Perbarui ke ${newVersion}`, `Update to ${newVersion}`) : updating < 100 ? `${updating}%` : t("Memasang…", "Installing…") }}
                      </Button>
                    </div>
                  </SettingRow>
                </FieldGroup>
              </section>
            </div>
            <div v-else-if="preferenceTab === 'terminal'" key="terminal" class="grid gap-5">
              <TerminalSettings />
            </div>
            <ShortcutSettings v-else-if="preferenceTab === 'shortcuts'" key="shortcuts" />
            <AgentSettings :target="searchTargetRow" @handled="searchTargetRow = undefined" v-else-if="preferenceTab === 'agent'" key="agent" @run="(command) => runSnippet(0, command)" />
            <template v-else-if="preferenceTab === 'remote'">
              <RemoteAccessSettings v-if="!locked" key="remote" v-model="remoteTab" />
            </template>
            <div v-else key="appearance" class="rounded-[15px] border bg-card p-6">
              <FieldGroup class="gap-6">
                <AppearanceThemePicker />
                <FieldSeparator />
                <SettingRow id="pref-font" :label="t('Font', 'Font')" :description="t('Font untuk seluruh aplikasi, kecuali terminal.', 'Font for the whole app, except the terminal.')">
                  <FontPicker id="pref-font" />
                </SettingRow>
                <SwitchField
                  id="pref-font-ligatures"
                  :model-value="isMonoFont && fontLigatures"
                  :disabled="!isMonoFont"
                  :label="t('Aktifkan ligatur', 'Enable ligatures')"
                  :description="t('Gabungkan simbol seperti => dan != pada font monospace yang mendukung ligatur.', 'Combine symbols like => and != in monospace fonts that support ligatures.')"
                  @update:model-value="setFontLigatures"
                />
                <SettingRow id="pref-font-size" :label="t('Ukuran teks', 'Text size')">
                  <Tabs :model-value="fontSize" @update:model-value="(v) => setFontSize(v as FontSize)">
                    <AnimatedTabsList id="pref-font-size" class="w-full">
                      <TabsTrigger v-for="(f, key) in FONT_SIZES" :key="key" :value="key">{{ t(f.label[0], f.label[1]) }}</TabsTrigger>
                    </AnimatedTabsList>
                  </Tabs>
                </SettingRow>
                <FieldSeparator />
                <SettingRow id="pref-radius" :label="t('Sudut jendela', 'Window corners')" :description="t('Kembali kotak saat jendela dimaksimalkan.', 'Square again when the window is maximized.')">
                  <Tabs :model-value="windowRadius" @update:model-value="(v) => setWindowRadius(v as WindowRadius)">
                    <AnimatedTabsList id="pref-radius" class="w-full">
                      <TabsTrigger v-for="(r, key) in WINDOW_RADII" :key="key" :value="key">{{ t(r.label[0], r.label[1]) }}</TabsTrigger>
                    </AnimatedTabsList>
                  </Tabs>
                </SettingRow>
                <SwitchField id="pref-border" :model-value="windowBorder" :label="t('Garis tepi jendela', 'Window border')" :description="t('Garis tipis di sekeliling jendela aplikasi.', 'A thin line around the app window.')" @update:model-value="setWindowBorder" />
                <FieldSeparator />
                <SwitchField
                  id="pref-pet"
                  v-model="petShown"
                  :label="t('Pet', 'Pet')"
                  :description="t('Teman di pojok jendela yang mengetik bersamamu, berpikir saat VPN atau agent bekerja, dan tidur saat diam. Klik kanan pet untuk pengaturan cepat.', 'A companion in the window corner that types along with you, thinks while a VPN or agent works, and naps when idle. Right-click it for quick settings.')"
                />
                <template v-if="petShown">
                  <PetChooser v-model="petSkin" />
                  <SettingRow id="pref-pet-size" :label="t('Ukuran pet', 'Pet size')">
                    <Tabs v-model="petSize">
                      <AnimatedTabsList id="pref-pet-size" class="w-full">
                        <TabsTrigger v-for="(s, key) in PET_SIZES" :key="key" :value="key">{{ t(s.label[0], s.label[1]) }}</TabsTrigger>
                      </AnimatedTabsList>
                    </Tabs>
                  </SettingRow>
                  <SettingRow id="pref-pet-nap" :label="t('Tidur setelah diam', 'Nap when idle for')">
                    <Select v-model="petNap">
                      <SelectTrigger id="pref-pet-nap" class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent><SelectItem v-for="n in PET_NAPS" :key="n" :value="n">{{ napLabel(n) }}</SelectItem></SelectContent>
                    </Select>
                  </SettingRow>
                  <SwitchField id="pref-pet-robot" v-model="petRobot" :label="t('Jadi robot saat agent berjalan', 'Turn into a robot while an agent runs')" :description="t('Di menu Agent, atau saat agent CLI (Claude, Codex, …) terbuka di terminal. Pet Codex memakai pose review.', 'In the Agent menu, or when an agent CLI (Claude, Codex, …) is open in a terminal. Codex pets use their review pose.')" />
                  <SwitchField id="pref-pet-animate" v-model="petAnimate" :label="t('Animasi pet', 'Pet animation')" :description="t('Mati: pose tetap berganti, tapi tidak bergerak. Animasi juga berhenti bila sistem meminta gerakan dikurangi.', 'Off: poses still change, but nothing moves. Animation also stops when the system asks for reduced motion.')" />
                  <SettingRow id="pref-pet-speed" :label="t('Kecepatan animasi pet', 'Pet animation speed')">
                    <Select v-model="petSpeed">
                      <SelectTrigger id="pref-pet-speed" class="w-full"><SelectValue /></SelectTrigger>
                      <SelectContent>
                        <SelectItem v-for="speed in PET_SPEEDS" :key="speed" :value="speed">{{ speed.toLocaleString(lang) }}×</SelectItem>
                      </SelectContent>
                    </Select>
                  </SettingRow>
                  <SettingRow id="pref-pet-position" :label="t('Posisi pet', 'Pet position')" :description="t('Geser pet ke mana saja; posisinya diingat.', 'Drag the pet anywhere; its position is remembered.')">
                    <Button id="pref-pet-position" variant="outline" class="justify-self-start" :disabled="!petPosition" @click="petPosition = null">
                      <RotateCcw />{{ t("Kembalikan ke pojok", "Back to the corner") }}
                    </Button>
                  </SettingRow>
                </template>
              </FieldGroup>
            </div>
          </Transition>
        </section>
        <template v-if="view === 'terminal'">
          <h1 class="text-lg font-bold leading-tight">{{ title('terminal') }}</h1>
          <TerminalSettings />
        </template>
        <TransferForm v-if="view === 'transfer' && transferHost" @start="(x) => openTerm(transferHost!, x)" />

        <!-- Detail / tambah koneksi -->
        <template v-if="view === 'detail'">
          <Button variant="link" class="self-start px-0 text-muted-foreground hover:text-foreground" @click="openMenu(listView)">
            <ArrowLeft /> {{ listView === "ssh" ? t("Semua SSH", "All SSH") : t("Semua koneksi", "All connections") }}
          </Button>

          <ConnectionKindPicker
            v-if="!form"
            :class="panel"
            :apps="apps"
            :installing="installing"
            @pick="pickKind"
            @install="installApp"
          />

          <template v-else>
            <section v-if="form.kind === 'ssh'" :class="panel" class="flex flex-wrap items-center gap-3 p-5">
              <span class="min-w-0 flex-1 text-sm text-muted-foreground">
                {{ t("Sesi dibuka di tab terminal dalam aplikasi. Perubahan disimpan dulu.", "The session opens in a terminal tab in the app. Changes are saved first.") }}
              </span>
              <Button :disabled="formOutdated" @click="onConnect">{{ t("Buka terminal", "Open terminal") }}</Button>
            </section>
            <section v-else :class="panel" class="flex flex-wrap items-center gap-3 p-5">
              <span class="size-2.5 shrink-0 rounded-full" :class="PHASE_DOT[phase]" />
              <span class="font-semibold">{{ PHASE_TEXT[phase] }}</span>
              <span class="min-w-0 flex-1 truncate text-sm text-muted-foreground">
                {{ !supportsConnectionKind(form.kind) ? connectionUnavailableMessage() : current ? messageOf(current) : t("Belum disimpan", "Not saved yet") }}
              </span>
              <Button :disabled="formOutdated || !supportsConnectionKind(form.kind) || !canConnect || !!meshBusy" @click="onConnect">Connect</Button>
              <Button
                variant="secondary"
                class="border border-input"
                :disabled="formOutdated || !canDisconnect || !!meshBusy"
                @click="current && disconnect(current)"
              >
                Disconnect
              </Button>
            </section>

            <Alert v-if="authUrl">
              <AlertDescription>
                {{ t("Login di browser untuk melanjutkan:", "Log in in your browser to continue:") }}
                <a :href="authUrl" target="_blank" class="break-all underline">{{ authUrl }}</a>
              </AlertDescription>
            </Alert>

            <section :class="panel" class="p-6">
              <div class="mb-5 flex flex-wrap items-center gap-2">
                <span class="grid size-9 place-items-center rounded-[10px] bg-secondary"><KindIcon :kind="form.kind" class="size-4" /></span>
                <h2 class="text-xl font-bold">{{ form.id ? form.name : t(`${KINDS[form.kind].label} baru`, `New ${KINDS[form.kind].label}`) }}</h2>
                <Badge variant="outline" class="text-muted-foreground">{{ KINDS[form.kind].label }}</Badge>
                <Badge v-if="dirty && form.id" class="bg-accent text-accent-foreground">{{ t("Belum disimpan", "Unsaved") }}</Badge>
              </div>
              <form :key="formKey" class="grid gap-5" autocomplete="off" @submit.prevent="onSave">
                <Alert v-if="cardError" variant="destructive">
                  <AlertDescription class="whitespace-pre-line">{{ cardError }}</AlertDescription>
                </Alert>
                <Alert v-else-if="info">
                  <AlertDescription class="whitespace-pre-line">{{ info }}</AlertDescription>
                </Alert>

                <Field>
                  <FieldLabel for="name">{{ t("Nama koneksi", "Connection name") }}</FieldLabel>
                  <Input id="name" v-model="form.name" :placeholder="t('Kantor', 'Office')" />
                </Field>
                <Field>
                  <FieldLabel for="group">{{ t("Grup", "Group") }}</FieldLabel>
                  <GroupPicker id="group" v-model="form.group" :groups="groups" />
                  <FieldDescription>{{ t("Koneksi dengan grup yang sama dikelompokkan di daftar. Berlaku untuk SSH dan VPN.", "Connections with the same group are listed together. Works for SSH and VPN.") }}</FieldDescription>
                </Field>
                <Field>
                  <FieldLabel for="place">{{ t("Lokasi", "Location") }}</FieldLabel>
                  <Input id="place" v-model="placeDraft" :placeholder="t('Otomatis dari IP server', 'Automatic from the server IP')" />
                  <FieldDescription>{{ t("Kosongkan agar dicari otomatis. Isi nama kota (mis. Singapore) untuk menimpanya.", "Leave empty to detect it automatically. Enter a city (e.g. Singapore) to override it.") }}</FieldDescription>
                </Field>
                <FortiForm v-if="form.kind === 'fortigate'" v-model="form" v-model:secret="secret" />
                <SshForm v-else-if="form.kind === 'ssh_exit' || form.kind === 'ssh'" v-model="form" v-model:secret="secret" :vpns="vpns" />
                <WireguardForm v-else-if="form.kind === 'wireguard'" v-model="form" v-model:secret="secret" />
                <OpenvpnForm v-else-if="form.kind === 'openvpn'" v-model="form" v-model:secret="secret" />
                <NetbirdForm v-else-if="form.kind === 'netbird'" v-model="form" v-model:secret="secret" :profiles="nbProfiles" />
                <TailscaleForm
                  v-else-if="form.kind === 'tailscale'"
                  v-model="form"
                  v-model:secret="secret"
                  :accounts="tsAccounts"
                  :status="tsStatus"
                  :busy="!!meshBusy"
                  @add-account="onAddAccount"
                />

                <div class="flex gap-2 border-t pt-5">
                  <Button type="submit" :disabled="formOutdated">{{ t("Simpan", "Save") }}</Button>
                  <Button v-if="form.id" type="button" variant="ghost" class="ml-auto text-destructive" :disabled="formOutdated" @click="onDelete">
                    {{ t("Hapus koneksi", "Delete connection") }}
                  </Button>
                </div>
              </form>
            </section>
          </template>
        </template>

        <ActivityLogPanel
          v-if="!locked && (view === 'logs' || connectionLogProfileId)"
          :key="connectionLogProfileId ?? 'activity-log'"
          :profile-id="connectionLogProfileId"
          :target="view === 'logs' ? searchTargetRow : undefined"
          :profiles="profiles"
          :connection-logs="logs"
          @handled="searchTargetRow = undefined"
          @clear="logs = []"
        />
      </div>
      </div>
    </main>
    <ResourceFooter
      ref="resourceFooter"
      :agent="agentWorkspace?.footer"
      class="col-span-full row-start-2"
    >
      <template #left>
        <AppTooltip :text="title(preferencesNav.view)">
          <Button
            variant="ghost"
            size="icon"
            class="size-7 shrink-0 rounded-md hover:bg-transparent focus-visible:ring-2 dark:hover:bg-transparent"
            :class="menu === preferencesNav.view ? 'text-primary hover:text-primary/80' : 'text-muted-foreground hover:text-foreground'"
            :aria-pressed="menu === preferencesNav.view"
            :aria-label="title(preferencesNav.view)"
            @click="openMenu(preferencesNav.view)"
          >
            <component :is="preferencesNav.icon" class="size-3.5" />
          </Button>
        </AppTooltip>
        <AppTooltip text="Telegram Remote">
          <Button
            type="button"
            variant="ghost"
            size="icon"
            class="size-7 shrink-0 rounded-md hover:bg-transparent focus-visible:ring-2 dark:hover:bg-transparent"
            :class="telegramSettingsOpen ? 'text-primary hover:text-primary/80' : 'text-muted-foreground hover:text-foreground'"
            :aria-pressed="telegramSettingsOpen"
            aria-label="Telegram Remote"
            :disabled="locked"
            @click="openTelegramSettings"
          >
            <Send aria-hidden="true" class="size-3.5" />
          </Button>
        </AppTooltip>
      </template>
      <AppTooltip :text="withKey(title('local'), shortcutLabel('switchWorkspace'))">
        <Button
          type="button"
          variant="ghost"
          size="icon"
          class="h-7 w-6 shrink-0 rounded-md hover:bg-transparent focus-visible:ring-2 dark:hover:bg-transparent"
          :class="menu === 'local' ? 'text-primary hover:text-primary/80' : 'text-muted-foreground hover:text-foreground'"
          :aria-pressed="menu === 'local'"
          :aria-label="title('local')"
          @click="toggleTerminalView"
        >
          <Terminal aria-hidden="true" class="size-3.5" />
        </Button>
      </AppTooltip>
    </ResourceFooter>

    <ContextActions v-if="petShown && uiVisible" :items="petMenu">
    <AppTooltip :text="t('Geser untuk memindah, klik dua kali untuk melompat, klik kanan untuk pengaturan', 'Drag to move, double-click to jump, right-click for settings')">
      <button
        type="button"
        class="pet-button fixed z-40 flex touch-none select-none items-center justify-center rounded-lg bg-transparent"
        :class="{ 'pet-still': !petAnimate || !uiVisible }"
        :style="petStyle"
        @pointerdown="startPetDrag"
        @pointermove="movePet"
        @lostpointercapture="endPetDrag"
        @click="petClick"
        @dblclick="petDoubleClick"
        aria-hidden="true"
        tabindex="-1"
      >
        <span v-if="builtInPetSleeping" aria-hidden="true" class="pet-nap size-full" :class="{ 'robot-nap': robotPet }" />
        <CodexPetSprite v-else :sheet="displayedPetSheet" :pose="codexPose" :animate="petAnimate && uiVisible" :speed="petRate" />
      </button>
    </AppTooltip>
    </ContextActions>
  </div>
  </ContextActions>
</template>


<style scoped>
.pet-button {
  --pet-size: 6rem;
  width: var(--pet-size);
  height: var(--pet-size);
  cursor: grab;
}
.pet-button:active { cursor: grabbing; }
.pet-still .pet-nap, .pet-still .pet-nap::before, .pet-still .pet-nap::after { animation: none !important; }
.pet-nap {
  background: url("./assets/terminal-cat-nap.png") center bottom / contain no-repeat;
  transform-origin: center bottom;
}
.robot-nap {
  background: url("./assets/terminal-cat-robot-nap.png") 0 bottom / 200% 100% no-repeat;
}
@keyframes robot-tail-sway {
  50% { background-position-x: 100%; }
}
@keyframes pet-tail-sway {
  0%, 100% { transform: rotate(0); }
  50% { transform: rotate(13deg) translateX(-1%); }
}
@keyframes pet-breathe {
  50% { transform: scaleY(.96); }
}
@media (prefers-reduced-motion: no-preference) {
  .pet-nap:not(.robot-nap) {
    position: relative;
    background: none;
    animation: pet-breathe calc(3s / var(--pet-speed)) ease-in-out infinite;
  }
  .pet-nap:not(.robot-nap)::before,
  .pet-nap:not(.robot-nap)::after {
    content: "";
    position: absolute;
    inset: auto 0 0;
    aspect-ratio: 144 / 78;
    background: url("./assets/terminal-cat-nap.png") center / contain no-repeat;
  }
  /* Follow the dark outline between the haunch and the curled tail. */
  .pet-nap:not(.robot-nap)::before {
    clip-path: polygon(0 0, 80% 0, 80% 28%, 84% 40%, 87% 59%, 83% 57%, 79% 59%, 76% 65%, 76% 74%, 80% 84%, 80% 100%, 0 100%);
    z-index: 1;
  }
  .pet-nap:not(.robot-nap)::after {
    clip-path: polygon(79% 0, 100% 0, 100% 100%, 79% 100%, 79% 84%, 75% 74%, 75% 65%, 78% 59%, 82% 56%, 86% 58%, 83% 40%, 79% 28%);
    transform-origin: 81% 32%;
    animation: pet-tail-sway calc(2.4s / var(--pet-speed)) ease-in-out infinite;
  }
  .robot-nap {
    animation: pet-breathe calc(3s / var(--pet-speed)) ease-in-out infinite, robot-tail-sway calc(2.4s / var(--pet-speed)) step-end infinite;
  }
}
</style>
