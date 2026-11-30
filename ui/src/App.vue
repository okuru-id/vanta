<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "vue-sonner";
import { DropdownMenuContent, DropdownMenuItem, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from "reka-ui";
import {
  ArrowLeft,
  Check,
  Download,
  FileDown,
  LoaderCircle,
  LayoutGrid,
  Moon,
  ChevronDown,
  Power,
  Sun,
  Network,
  Plus,
  ScrollText,
  Settings2,
  ShieldCheck,
  ShieldOff,
  SquareTerminal,
  Languages,
  PanelLeftClose,
  PanelLeftOpen,
  X,
} from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Badge } from "@/components/ui/badge";
import { Field, FieldLabel } from "@/components/ui/field";
import { Switch } from "@/components/ui/switch";
import { Toaster } from "@/components/ui/sonner";
import { Alert, AlertDescription } from "@/components/ui/alert";
import ConnectionTable from "@/components/ConnectionTable.vue";
import FortiForm from "@/components/FortiForm.vue";
import KindIcon from "@/components/KindIcon.vue";
import SshForm from "@/components/SshForm.vue";
import SshTerminal from "@/components/SshTerminal.vue";
import TerminalSettings from "@/components/TerminalSettings.vue";
import WireguardForm from "@/components/WireguardForm.vue";
import OpenvpnForm from "@/components/OpenvpnForm.vue";
import NetbirdForm from "@/components/NetbirdForm.vue";
import AppLogo from "@/components/AppLogo.vue";
import WindowControls from "@/components/WindowControls.vue";
import TailscaleForm from "@/components/TailscaleForm.vue";
import { isDark, setDark } from "@/lib/theme";
import { THEMES, termConfig } from "@/lib/terminal";
import { lang, setLang, t, type Lang } from "@/lib/i18n";
import { Select, SelectContent, SelectItem, SelectTrigger } from "@/components/ui/select";
import {
  KINDS,
  PHASE_DOT,
  PHASE_TEXT,
  VPN_KINDS,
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
} from "@/types";

interface Imported {
  profile: Profile;
  password: string | null;
  warnings: string[];
}

interface LogEntry {
  time: string;
  id: string;
  kind: string;
  line: string;
}

interface Activity {
  title: string;
  desc: string;
  time: string;
  tone: "ok" | "err" | "muted";
}

/** Program yang dibutuhkan satu tipe koneksi. */
interface RequiredApp {
  kind: Kind;
  package: string;
  installed: boolean;
}

type View = "overview" | "connections" | "ssh" | "logs" | "detail" | "terminal";

const LOG_LIMIT = 500;
const ACTIVE: Phase[] = ["connecting", "connected", "reconnecting", "disconnecting"];
const NAV: { view: View; icon: typeof LayoutGrid }[] = [
  { view: "overview", icon: LayoutGrid },
  { view: "connections", icon: Network },
  { view: "ssh", icon: SquareTerminal },
  { view: "logs", icon: ScrollText },
];
function title(v: View) {
  if (v === "detail") v = listView.value;
  return {
    overview: t("Ringkasan", "Overview"),
    connections: t("Koneksi", "Connections"),
    ssh: "SSH",
    logs: "Log",
    terminal: t("Pengaturan terminal", "Terminal settings"),
  }[v];
}

const view = ref<View>("overview");
const profiles = ref<Profile[]>([]);
const selectedId = ref("");
/** Salinan profil yang sedang diedit; null saat memilih tipe koneksi baru. */
const form = ref<Profile | null>(null);
/** Menu asal halaman detail. */
const listView = computed(() => (form.value?.kind === "ssh" ? "ssh" : "connections"));
/** Menu yang disorot di sidebar. */
const menu = computed(() => (view.value === "detail" ? listView.value : view.value === "terminal" ? "ssh" : view.value));
const savedJson = ref("");
const secret = ref("");
const formKey = ref(0);
const cardError = ref("");
const info = ref("");

/** Tab terminal SSH. Sesinya tetap berjalan saat pindah menu. */
const terms = ref<{ key: number; id: string; name: string }[]>([]);
/** Tab yang dipilih di menu SSH; 0 = daftar server. */
const termKey = ref(0);
let lastTermKey = 0;
const showTerm = computed(() => view.value === "ssh" && termKey.value !== 0);

const snaps = ref<Record<string, Snapshot>>({});
const tsStatus = ref<TsStatus | null>(null);
const tsAccounts = ref<TailAccount[]>([]);
const nbStatus = ref<NbStatus | null>(null);
const nbProfiles = ref<string[]>([]);
/** id koneksi Tailscale yang sedang diproses ("*" = perintah akun). */
const meshBusy = ref("");
const authUrl = ref("");

const logs = ref<LogEntry[]>([]);
const logEl = ref<HTMLElement | null>(null);
const onlyThis = ref(false);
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

const vpns = computed(() => profiles.value.filter((p) => p.kind !== "ssh"));
const sshHosts = computed(() => profiles.value.filter((p) => p.kind === "ssh"));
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
const dirty = computed(() => !!form.value && JSON.stringify(form.value) !== savedJson.value);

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
watch(phaseMap, (next, prev) => {
  if (!prev || !ready.value) return;
  for (const p of profiles.value) {
    const [a, b] = [prev[p.id], next[p.id]];
    if (!a || a === b) continue;
    if (b === "connected") connectedAt.value[p.id] = Date.now();
    if (b !== "connected") delete connectedAt.value[p.id];
    const entry: Record<string, [string, Activity["tone"]]> = {
      connected: [`${t("Terhubung ke", "Connected to")} ${p.name}`, "ok"],
      error: [`${p.name} ${t("gagal", "failed")}`, "err"],
      disconnected: [`${p.name} ${t("terputus", "disconnected")}`, "muted"],
    };
    if (!entry[b]) continue;
    const [title, tone] = entry[b];
    const desc = b === "error" ? snaps.value[p.id]?.message || KINDS[p.kind].label : `${KINDS[p.kind].label} · ${endpoint(p)}`;
    activity.value = [{ title, desc, tone, time: new Date().toLocaleTimeString() }, ...activity.value].slice(0, 6);
  }
});

// ---------------------------------------------------------------- form

async function reload() {
  profiles.value = await invoke<Profile[]>("list_profiles");
}

async function fill(p: Profile, sec?: string) {
  formKey.value++;
  form.value = JSON.parse(JSON.stringify(p));
  savedJson.value = p.id ? JSON.stringify(p) : "";
  secret.value = sec ?? (p.id ? ((await invoke<string | null>("saved_secret", { id: p.id })) ?? "") : "");
}

async function openDetail(p: Profile) {
  selectedId.value = p.id;
  cardError.value = "";
  info.value = "";
  await fill(p);
  view.value = "detail";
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
    await invoke("install_app", { kind });
    toast.success(t(`${name} terpasang`, `${name} installed`));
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
  fill(emptyProfile(kind));
}

async function save(): Promise<Profile> {
  const saved = await invoke<Profile>("save_profile", { profile: form.value, secret: secret.value || null });
  selectedId.value = saved.id;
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
  const what =
    p.kind === "tailscale" || p.kind === "netbird"
      ? t(`Hapus pengaturan ${p.name}? Akun ${KINDS[p.kind].label} tidak ikut terhapus.`, `Delete the ${p.name} settings? The ${KINDS[p.kind].label} account itself is kept.`)
      : t(`Hapus koneksi "${p.name}" beserta rahasianya di keyring?`, `Delete connection "${p.name}" and its keyring secret?`);
  if (!confirm(what)) return;
  await invoke("delete_profile", { id: p.id });
  await reload();
  selectedId.value = "";
  view.value = listView.value;
}

const IMPORT_KINDS = [
  { kind: "wireguard", label: "WireGuard", hint: ".conf (wg-quick)" },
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
function confirmConflict(p: Profile) {
  const others = active.value.filter((o) => o.id !== p.id && isFullTunnel(o));
  if (!isFullTunnel(p) || !others.length) return true;
  const names = others.map((o) => o.name).join(", ");
  return confirm(
    t(
      `${names} juga mengalihkan semua trafik internet. Hanya satu yang benar-benar berlaku. Tetap lanjut?`,
      `${names} also routes all internet traffic. Only one can take effect. Continue anyway?`,
    ),
  );
}

/** Connect dari form: simpan dulu, lalu pakai rahasia di form. */
async function onConnect() {
  cardError.value = "";
  const f = form.value;
  if (!f || !confirmConflict(f)) return;
  try {
    const sec = secret.value;
    const saved = await save();
    await fill(saved, sec);
    await connectSaved(saved, sec);
  } catch (err) {
    cardError.value = String(err);
  }
}

/** Connect dari tabel/kartu: rahasia diambil dari keyring. */
async function quickConnect(p: Profile) {
  if (!confirmConflict(p)) return;
  try {
    await connectSaved(p, "");
  } catch (err) {
    toast.error(`${t("Gagal connect", "Could not connect")} ${p.name}`, { description: String(err) });
  }
}

async function connectSaved(p: Profile, sec: string) {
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

async function meshRefresh() {
  tsStatus.value = await invoke<TsStatus>("ts_status");
  tsAccounts.value = tsStatus.value.installed ? await invoke<TailAccount[]>("ts_accounts") : [];
  nbStatus.value = await invoke<NbStatus>("nb_status");
  nbProfiles.value = nbStatus.value.installed ? await invoke<string[]>("nb_profiles") : [];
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

function openTerm(p: Profile) {
  termKey.value = ++lastTermKey;
  terms.value.push({ key: termKey.value, id: p.id, name: p.name });
  view.value = "ssh";
}

/** Halaman asal pengaturan terminal. */
let settingsFrom: View = "ssh";
function openTermSettings() {
  settingsFrom = view.value;
  view.value = "terminal";
}

function closeTerm(key: number) {
  const i = terms.value.findIndex((x) => x.key === key);
  terms.value.splice(i, 1);
  if (termKey.value === key) termKey.value = (terms.value[i] ?? terms.value[i - 1])?.key ?? 0;
}

// ---------------------------------------------------------------- log

const visibleLogs = computed(() =>
  onlyThis.value && selectedId.value ? logs.value.filter((l) => l.id === selectedId.value) : logs.value,
);

function logSource(l: LogEntry) {
  return profiles.value.find((p) => p.id === l.id)?.name ?? KINDS[l.kind as Kind]?.label ?? l.kind;
}

function logTextClass(text: string): string {
  if (/^ERROR[ :]/i.test(text) || /fatal|permission denied|host key verification failed|connection refused|could not resolve|timed out/i.test(text)) {
    return "text-red-400";
  }
  return /^WARN[ :]/i.test(text) ? "text-amber-400" : "";
}

watch([visibleLogs, view], async () => {
  await nextTick();
  if (logEl.value) logEl.value.scrollTop = logEl.value.scrollHeight;
});

// Putaran dilewati selama yang sebelumnya belum selesai, supaya CLI yang lambat tidak menumpuk.
let polling = false;
async function meshPoll() {
  if (polling) return;
  polling = true;
  await meshRefresh().finally(() => (polling = false));
}

let timers: number[] = [];
onMounted(async () => {
  for (const s of await invoke<Snapshot[]>("statuses")) snaps.value[s.id] = s;
  await listen<Snapshot>("conn-status", (e) => {
    snaps.value[e.payload.id] = e.payload;
    if (e.payload.phase === "error" && e.payload.id === selectedId.value) cardError.value = e.payload.message;
  });
  await listen<{ id: string; kind: string; line: string }>("conn-log", (e) => {
    logs.value = [...logs.value.slice(-(LOG_LIMIT - 1)), { time: new Date().toLocaleTimeString(), ...e.payload }];
  });
  await listen<string>("auth-url", (e) => (authUrl.value = e.payload));

  await reload();
  await meshRefresh();
  for (const p of active.value) if (phaseOf(p) === "connected") connectedAt.value[p.id] = Date.now();
  ready.value = true;
  timers = [window.setInterval(meshPoll, 5000), window.setInterval(() => (now.value = Date.now()), 1000)];
});
onUnmounted(() => timers.forEach(clearInterval));

const tinyLabel = "text-[11px] font-extrabold tracking-[1.5px] text-label uppercase";
const termTab = "flex h-8 shrink-0 items-center rounded-lg border text-sm font-medium transition-colors";
const termTabTone = (on: boolean) =>
  on ? "border-primary/50 bg-accent text-accent-foreground" : "text-muted-foreground hover:bg-accent/60 hover:text-foreground";
const panel = "rounded-[15px] border bg-card";

// Sidebar diciutkan: diingat per perangkat.
// Di macOS tombol jendela ada di kiri atas (user agent WKWebView selalu memuat "Macintosh").
const isMac = navigator.userAgent.includes("Macintosh");
const collapsed = ref(false);
try {
  collapsed.value = localStorage.getItem("vanta-sidebar") === "collapsed";
} catch {
  // Penyimpanan tidak tersedia: mulai terbuka.
}
watch(collapsed, (v) => {
  try {
    localStorage.setItem("vanta-sidebar", v ? "collapsed" : "open");
  } catch {
    // Tetap berlaku untuk sesi ini.
  }
});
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
const navItem = computed(
  () =>
    `flex h-[42px] items-center gap-3 rounded-[9px] text-sm font-semibold transition-colors ${collapsed.value ? "justify-center" : "px-3.5"}`,
);
</script>

<template>
  <Toaster />
  <div
    class="grid h-screen overflow-hidden bg-sidebar transition-[grid-template-columns] duration-200"
    :class="collapsed ? 'grid-cols-[68px_1fr]' : 'grid-cols-[244px_1fr]'"
  >
    <!-- Sidebar (bisa diciutkan jadi ikon saja) -->
    <aside class="flex flex-col gap-1 overflow-x-hidden overflow-y-auto py-6" :class="collapsed ? 'px-2.5' : 'px-4'">
      <!-- Ruang untuk tombol jendela macOS, sekaligus area geser. -->
      <div v-if="isMac" data-tauri-drag-region class="-mt-6 h-12 shrink-0" />
      <div data-tauri-drag-region title="Virtual Access & Network Tunnel Administrator" class="mb-8 flex items-center gap-3" :class="collapsed ? 'justify-center' : 'px-2'">
        <span class="grid size-10 shrink-0 place-items-center rounded-[11px] bg-primary text-primary-foreground">
          <AppLogo class="size-5" />
        </span>
        <span v-if="!collapsed" class="grid">
          <span class="font-display text-[22px] leading-6 font-bold">Vanta</span>
          <span class="text-[10px] font-semibold tracking-[2px] text-label">VPN MANAGER</span>
        </span>
      </div>

      <div v-if="!collapsed" :class="tinyLabel" class="px-3.5 pb-2 text-[10px]">{{ t("Ruang kerja", "Workspace") }}</div>
      <button
        v-for="n in NAV"
        :key="n.view"
        type="button"
        :class="[
          navItem,
          n.view === menu
            ? 'bg-accent text-accent-foreground shadow-[inset_3px_0_0_var(--primary)]'
            : 'text-muted-foreground hover:bg-accent/60 hover:text-foreground',
        ]"
        :title="collapsed ? title(n.view) : undefined"
        @click="view = n.view"
      >
        <component :is="n.icon" class="size-[18px] shrink-0" />
        <template v-if="!collapsed">
          {{ title(n.view) }}
          <span
            v-if="n.view === 'connections' || n.view === 'ssh'"
            class="ml-auto rounded-md bg-secondary px-1.5 text-xs text-secondary-foreground"
          >{{ n.view === "ssh" ? sshHosts.length : vpns.length }}</span>
        </template>
      </button>


      <div
        class="mt-auto rounded-xl border text-center"
        :class="[connectedCount ? 'bg-accent' : 'bg-card', collapsed ? 'py-3' : 'p-4']"
        :title="collapsed ? (connectedCount ? t('Terlindungi', 'Protected') : t('Tidak terhubung', 'Not connected')) : undefined"
      >
        <component
          :is="connectedCount ? ShieldCheck : ShieldOff"
          class="mx-auto size-6"
          :class="[connectedCount ? 'text-success' : 'text-muted-foreground', collapsed ? '' : 'mb-2']"
        />
        <template v-if="!collapsed">
          <strong class="block text-sm">{{ connectedCount ? t("Terlindungi", "Protected") : t("Tidak terhubung", "Not connected") }}</strong>
          <p class="mt-1 text-xs text-muted-foreground">
            {{ connectedCount ? `${connectedCount} ${t("koneksi aktif.", "active connection(s).")}` : t("Belum ada koneksi VPN yang aktif.", "No VPN connection is active.") }}
          </p>
        </template>
      </div>
    </aside>

    <main class="flex min-h-0 min-w-0 flex-col">
      <!-- Jendela tanpa frame bawaan: header ini jadi area geser + tombol jendela. -->
      <header data-tauri-drag-region class="flex h-12 shrink-0 items-center gap-3 pl-9" :class="isMac ? 'pr-4' : 'pr-2'">
        <button
          type="button"
          class="-ml-5 grid size-8 shrink-0 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          :aria-label="collapsed ? t('Buka menu', 'Expand menu') : t('Ciutkan menu', 'Collapse menu')"
          :title="collapsed ? t('Buka menu', 'Expand menu') : t('Ciutkan menu', 'Collapse menu')"
          @click="collapsed = !collapsed"
        >
          <component :is="collapsed ? PanelLeftOpen : PanelLeftClose" class="size-[18px]" />
        </button>
        <nav data-tauri-drag-region class="min-w-0 truncate text-sm text-muted-foreground">
          {{ t("Ruang kerja", "Workspace") }} <span class="mx-2">/</span>
          <span class="font-semibold text-foreground">{{ view === "detail" && form?.id ? form.name : title(view) }}</span>
        </nav>
        <span
          class="ml-auto shrink-0 rounded-full border px-3 py-0.5 text-xs font-medium"
          :class="connectedCount ? 'border-success/40 bg-accent text-success' : 'text-muted-foreground'"
        >
          ◉ {{ connectedCount ? `${connectedCount} ${t("koneksi aktif", "active")}` : t("Tidak ada koneksi aktif", "No active connections") }}
        </span>
        <Select :model-value="lang" @update:model-value="(v) => setLang(v as Lang)">
          <SelectTrigger size="sm" class="ml-1 h-7 gap-1 px-2 text-xs uppercase [&>svg:last-child]:hidden" :aria-label="t('Bahasa', 'Language')" :title="t('Bahasa', 'Language')">
            <Languages class="size-3.5" />{{ lang }}
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="id">Indonesia</SelectItem>
            <SelectItem value="en">English</SelectItem>
          </SelectContent>
        </Select>
        <button
          type="button"
          class="grid size-7 shrink-0 place-items-center rounded-md border transition-colors hover:bg-accent"
          :class="autostart ? 'border-primary/50 text-primary' : 'text-muted-foreground hover:text-foreground'"
          :aria-pressed="autostart"
          :aria-label="t('Jalankan saat login', 'Launch at login')"
          :title="autostart ? t('Jalankan saat login: aktif', 'Launch at login: on') : t('Jalankan saat login: mati', 'Launch at login: off')"
          @click="setAutostart(!autostart)"
        >
          <Power class="size-3.5" />
        </button>
        <button
          type="button"
          class="grid size-7 shrink-0 place-items-center rounded-md border text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
          :aria-label="isDark ? t('Mode terang', 'Light mode') : t('Mode gelap', 'Dark mode')"
          :title="isDark ? t('Mode terang', 'Light mode') : t('Mode gelap', 'Dark mode')"
          @click="setDark(!isDark)"
        >
          <component :is="isDark ? Sun : Moon" class="size-3.5" />
        </button>
        <!-- macOS: tetap di pojok jendela, juga saat sidebar diciutkan (lebih sempit dari ketiga tombol). -->
        <WindowControls :mac="isMac" :class="isMac && 'fixed top-0 left-1 h-12'" />
      </header>

      <!-- Tab menu SSH: daftar server + terminal yang terbuka -->
      <div v-if="view === 'ssh' && terms.length" class="mr-2 flex shrink-0 flex-wrap gap-1.5 pb-2">
        <button type="button" :class="[termTab, termTabTone(!termKey)]" class="px-3" @click="termKey = 0">
          {{ t("Daftar server", "Servers") }}
        </button>
        <div v-for="x in terms" :key="x.key" :class="[termTab, termTabTone(termKey === x.key)]">
          <button type="button" class="flex h-full items-center gap-2 pl-3" @click="termKey = x.key">
            <SquareTerminal class="size-3.5 shrink-0" /><span class="max-w-40 truncate">{{ x.name }}</span>
          </button>
          <button
            type="button"
            class="mx-1 grid size-6 place-items-center rounded-md hover:bg-secondary"
            :aria-label="`${t('Tutup terminal', 'Close terminal')} ${x.name}`"
            :title="t('Tutup terminal', 'Close terminal')"
            @mousedown.prevent
            @click="closeTerm(x.key)"
          >
            <X class="size-3.5" />
          </button>
        </div>
        <button
          type="button"
          :class="[termTab, termTabTone(false)]"
          class="ml-auto w-8 justify-center"
          :aria-label="t('Pengaturan terminal', 'Terminal settings')"
          :title="t('Pengaturan terminal', 'Terminal settings')"
          @click="openTermSettings"
        >
          <Settings2 class="size-3.5" />
        </button>
      </div>
      <!-- v-show, bukan v-if: terminal tetap hidup saat tidak tampil. -->
      <div
        v-show="showTerm"
        class="mr-2 mb-2 min-h-0 flex-1 rounded-xl border p-3 shadow-sm"
        :style="{ background: THEMES[termConfig.theme].colors.background }"
      >
        <SshTerminal
          v-for="x in terms"
          v-show="termKey === x.key"
          :id="x.id"
          :key="x.key"
          :active="showTerm && termKey === x.key"
          @close="closeTerm(x.key)"
        />
      </div>

      <!-- Hanya isi halaman yang di-scroll; header tetap di luar. -->
      <div v-show="!showTerm" class="mr-2 mb-2 min-h-0 flex-1 overflow-auto rounded-xl border bg-background px-9 shadow-sm">
      <div class="flex flex-col gap-6 py-6">
        <Button v-if="view === 'terminal'" variant="link" class="-mb-4 self-start px-0 text-muted-foreground hover:text-foreground" @click="view = settingsFrom">
          <ArrowLeft /> {{ t("Kembali", "Back") }}
        </Button>

        <!-- Judul halaman -->
        <div v-if="view !== 'detail'" class="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 class="text-[29px] font-bold tracking-[-1px]">
              {{ view === "overview" ? t("Ruang kerja VPN Anda", "Your VPN workspace") : title(view) }}
            </h1>
            <p class="mt-1 text-muted-foreground">
              {{
                view === "logs"
                  ? t("Output openfortivpn, sshuttle, WireGuard, OpenVPN, dan Tailscale dari sesi ini.", "Output from openfortivpn, sshuttle, WireGuard, OpenVPN and Tailscale in this session.")
                  : view === "ssh"
                    ? t("Buka sesi SSH ke server Anda langsung di aplikasi, dengan password atau key.", "Open SSH sessions to your servers right in the app, with a password or key.")
                    : view === "terminal"
                      ? t("Atur tampilan, tombol, dan perilaku terminal SSH.", "Adjust how the SSH terminal looks, its shortcuts and its behavior.")
                      : t("Kelola, pantau, dan amankan semua koneksi VPN di satu tempat.", "Manage, monitor and secure all your VPN connections in one place.")
              }}
            </p>
          </div>
          <div v-if="view === 'ssh'" class="flex gap-2">
            <Button variant="outline" class="h-11 rounded-[9px] px-5 font-bold" @click="openTermSettings">
              <Settings2 class="size-4" /> {{ t("Pengaturan terminal", "Terminal settings") }}
            </Button>
            <Button class="h-11 rounded-[9px] px-5 font-extrabold" @click="addSsh">
              <Plus class="size-4" /> {{ t("Tambah SSH", "Add SSH") }}
            </Button>
          </div>
          <div v-else-if="view === 'overview' || view === 'connections'" class="flex gap-2">
            <DropdownMenuRoot>
              <DropdownMenuTrigger as-child>
                <Button variant="outline" class="h-11 rounded-[9px] px-5 font-bold">
                  <FileDown class="size-4" /> {{ t("Impor config", "Import config") }} <ChevronDown class="size-4 opacity-60" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuPortal>
                <DropdownMenuContent
                  align="end"
                  :side-offset="6"
                  class="z-50 min-w-52 rounded-lg border bg-popover p-1 text-popover-foreground shadow-md"
                >
                  <DropdownMenuItem
                    v-for="k in IMPORT_KINDS"
                    :key="k.kind"
                    class="flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-sm outline-none data-[highlighted]:bg-accent data-[highlighted]:text-accent-foreground"
                    @select="onImport(k.kind)"
                  >
                    <KindIcon :kind="k.kind" class="size-4 text-muted-foreground" />
                    <span class="font-medium">{{ k.label }}</span>
                    <span class="ml-auto text-xs text-muted-foreground">{{ k.hint }}</span>
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenuPortal>
            </DropdownMenuRoot>
            <Button class="h-11 rounded-[9px] px-5 font-extrabold" @click="startAdd">
              <Plus class="size-4" /> {{ t("Tambah koneksi", "Add connection") }}
            </Button>
          </div>
        </div>

        <!-- Ringkasan: koneksi saat ini + aktivitas -->
        <div v-if="view === 'overview'" class="grid gap-5 lg:grid-cols-[1.4fr_1fr]">
          <section
            :class="panel"
            class="relative overflow-hidden p-7"
            :style="
              hero && phaseOf(hero) === 'connected'
                ? 'background: radial-gradient(at 90% 15%, var(--hero-from) 0%, var(--hero-to) 65%)'
                : ''
            "
          >
            <div :class="tinyLabel">{{ t("Koneksi saat ini", "Current connection") }}</div>
            <template v-if="hero">
              <div class="mt-6 flex items-center gap-4">
                <span
                  class="grid size-14 place-items-center rounded-[14px]"
                  :class="phaseOf(hero) === 'connected' ? 'bg-primary text-primary-foreground' : 'bg-secondary text-warning'"
                >
                  <ShieldCheck class="size-7" />
                </span>
                <div class="min-w-0">
                  <h2 class="text-[25px] leading-8 font-bold">
                    {{ phaseOf(hero) === "connected" ? t("Terlindungi & Terhubung", "Protected & Connected") : PHASE_TEXT[phaseOf(hero)] + "…" }}
                  </h2>
                  <p class="truncate text-muted-foreground">{{ hero.name }}</p>
                </div>
              </div>
              <dl class="mt-7 grid max-w-md grid-cols-2 gap-x-5 gap-y-5">
                <div>
                  <dt class="text-[11px] text-label uppercase">{{ hero.kind === "tailscale" || hero.kind === "netbird" ? t(`IP ${KINDS[hero.kind].label}`, `${KINDS[hero.kind].label} IP`) : "Server" }}</dt>
                  <dd class="mt-1 truncate font-semibold">{{ heroAddress(hero) }}</dd>
                </div>
                <div>
                  <dt class="text-[11px] text-label uppercase">{{ t("Tipe", "Type") }}</dt>
                  <dd class="mt-1 font-semibold">{{ KINDS[hero.kind].label }}</dd>
                </div>
                <div>
                  <dt class="text-[11px] text-label uppercase">{{ t("Lama terhubung", "Connected for") }}</dt>
                  <dd class="mt-1 font-semibold tabular-nums">{{ duration(hero.id) }}</dd>
                </div>
                <div>
                  <dt class="text-[11px] text-label uppercase">Info</dt>
                  <dd class="mt-1 truncate font-semibold" :title="messageOf(hero)">{{ messageOf(hero) || "—" }}</dd>
                </div>
              </dl>
              <div class="mt-7 flex gap-2.5">
                <Button variant="secondary" class="h-[42px] rounded-[9px] border border-input px-5 font-bold" @click="disconnect(hero)">
                  Disconnect
                </Button>
                <Button variant="outline" class="h-[42px] rounded-[9px] px-4" @click="openDetail(hero)">{{ t("Lihat detail", "View details") }}</Button>
              </div>
              <p v-if="active.length > 1" class="mt-4 text-xs text-muted-foreground">
                +{{ active.length - 1 }} {{ t("koneksi aktif lain", "other active") }}: {{ active.filter((p) => p.id !== hero!.id).map((p) => p.name).join(", ") }}
              </p>
            </template>
            <div v-else class="mt-6 flex items-center gap-4">
              <span class="grid size-14 place-items-center rounded-[14px] bg-secondary text-muted-foreground">
                <ShieldOff class="size-7" />
              </span>
              <div>
                <h2 class="text-[25px] leading-8 font-bold">{{ t("Tidak terhubung", "Not connected") }}</h2>
                <p class="text-muted-foreground">{{ t("Pilih koneksi di tabel di bawah, lalu klik Connect.", "Pick a connection in the table below, then click Connect.") }}</p>
              </div>
            </div>
          </section>

          <section :class="panel" class="p-6">
            <div class="flex items-center justify-between">
              <h3 class="text-base font-bold">{{ t("Aktivitas terbaru", "Recent activity") }}</h3>
              <button type="button" class="text-xs text-muted-foreground hover:text-foreground" @click="view = 'logs'">{{ t("Lihat log", "View log") }}</button>
            </div>
            <ul class="mt-4 grid gap-1">
              <li v-for="(a, i) in activity" :key="i" class="flex gap-3 border-b py-3 last:border-0">
                <span
                  class="mt-1.5 size-2 shrink-0 rounded-full"
                  :class="{ 'bg-success': a.tone === 'ok', 'bg-destructive': a.tone === 'err', 'bg-muted-foreground/50': a.tone === 'muted' }"
                />
                <div class="min-w-0 flex-1">
                  <p class="truncate text-sm font-semibold">{{ a.title }}</p>
                  <p class="truncate text-xs text-muted-foreground" :title="a.desc">{{ a.desc }}</p>
                </div>
                <time class="shrink-0 text-[11px] text-muted-foreground">{{ a.time }}</time>
              </li>
              <li v-if="activity.length === 0" class="py-6 text-sm text-muted-foreground">{{ t("Belum ada aktivitas di sesi ini.", "No activity in this session yet.") }}</li>
            </ul>
          </section>
        </div>

        <!-- Tabel koneksi -->
        <template v-if="view === 'overview' || view === 'connections'">
          <div v-if="view === 'overview'" class="-mb-2 flex items-baseline justify-between">
            <h2 class="text-xl font-bold">
              {{ t("Koneksi tersimpan", "Saved connections") }} <span class="text-sm font-normal text-muted-foreground">({{ vpns.length }})</span>
            </h2>
            <span class="text-xs text-muted-foreground">{{ t("Klik baris untuk mengedit", "Click a row to edit") }}</span>
          </div>
          <ConnectionTable
            :profiles="vpns"
            :phase-of="phaseOf"
            :busy="!!meshBusy"
            @open="openDetail"
            @connect="quickConnect"
            @disconnect="disconnect"
          />
        </template>
        <!-- Server SSH: di menu SSH dan Ringkasan -->
        <div v-if="view === 'overview'" class="-mb-2 flex flex-wrap items-center gap-2">
          <h2 class="mr-auto text-xl font-bold">
            {{ t("Server SSH", "SSH servers") }} <span class="text-sm font-normal text-muted-foreground">({{ sshHosts.length }})</span>
          </h2>
          <Button size="sm" variant="ghost" class="text-muted-foreground" @click="openTermSettings">
            <Settings2 /> {{ t("Pengaturan terminal", "Terminal settings") }}
          </Button>
          <Button size="sm" variant="outline" @click="addSsh"><Plus /> {{ t("Tambah SSH", "Add SSH") }}</Button>
        </div>
        <ConnectionTable
          v-if="view === 'overview' || view === 'ssh'"
          ssh
          :profiles="sshHosts"
          :phase-of="phaseOf"
          :busy="false"
          @open="openDetail"
          @connect="quickConnect"
        />

        <TerminalSettings v-if="view === 'terminal'" />

        <!-- Detail / tambah koneksi -->
        <template v-if="view === 'detail'">
          <Button variant="link" class="self-start px-0 text-muted-foreground hover:text-foreground" @click="view = listView">
            <ArrowLeft /> {{ listView === "ssh" ? t("Semua SSH", "All SSH") : t("Semua koneksi", "All connections") }}
          </Button>

          <section v-if="!form" :class="panel" class="p-6">
            <h2 class="text-xl font-bold">{{ t("Tambah koneksi", "Add connection") }}</h2>
            <p class="mt-1 text-sm text-muted-foreground">{{ t("Pilih tipe koneksi yang ingin dibuat. Bila programnya belum terpasang, klik Install; password admin akan diminta dan prosesnya tampil di Log.", "Choose the type of connection to create. If its program is missing, click Install; you will be asked for the admin password and progress is shown in the Log.") }}</p>
            <div class="mt-5 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
              <div
                v-for="kind in VPN_KINDS"
                :key="kind"
                class="relative flex flex-col gap-3 rounded-xl border p-4 transition-colors hover:border-primary hover:bg-accent"
              >
                <!-- after:inset-0: seluruh kartu bisa diklik, kecuali bagian install di atasnya. -->
                <button
                  type="button"
                  class="grid content-start gap-2 text-left outline-none after:absolute after:inset-0 after:rounded-xl focus-visible:after:ring-2 focus-visible:after:ring-ring"
                  @click="pickKind(kind)"
                >
                  <span class="grid size-9 place-items-center rounded-[10px] bg-secondary"><KindIcon :kind="kind" class="size-4" /></span>
                  <span class="font-semibold">{{ KINDS[kind].label }}</span>
                  <span class="text-sm text-muted-foreground">{{ KINDS[kind].desc }}</span>
                </button>
                <template v-for="a in [apps[kind]]" :key="a?.package">
                  <span v-if="a?.installed" class="mt-auto flex h-8 items-center gap-1.5 text-xs text-muted-foreground">
                    <Check class="size-3.5 text-success" /> {{ a.package }} {{ t("terpasang", "installed") }}
                  </span>
                  <!-- Pembungkus menahan klik saat tombolnya nonaktif, supaya form tidak ikut terbuka. -->
                  <div v-else-if="a" class="relative z-10 mt-auto self-start">
                    <Button size="sm" variant="outline" :disabled="!!installing" @click="installApp(a)">
                      <LoaderCircle v-if="installing === kind" class="animate-spin" />
                      <Download v-else />
                      {{ installing === kind ? t("Memasang", "Installing") : "Install" }} {{ a.package }}
                    </Button>
                  </div>
                </template>
              </div>
            </div>
          </section>

          <template v-else>
            <section v-if="form.kind === 'ssh'" :class="panel" class="flex flex-wrap items-center gap-3 p-5">
              <span class="min-w-0 flex-1 text-sm text-muted-foreground">
                {{ t("Sesi dibuka di tab terminal dalam aplikasi. Perubahan disimpan dulu.", "The session opens in a terminal tab in the app. Changes are saved first.") }}
              </span>
              <Button class="rounded-[9px] font-bold" @click="onConnect">{{ t("Buka terminal", "Open terminal") }}</Button>
            </section>
            <section v-else :class="panel" class="flex flex-wrap items-center gap-3 p-5">
              <span class="size-2.5 shrink-0 rounded-full" :class="PHASE_DOT[phase]" />
              <span class="font-semibold">{{ PHASE_TEXT[phase] }}</span>
              <span class="min-w-0 flex-1 truncate text-sm text-muted-foreground">
                {{ current ? messageOf(current) : t("Belum disimpan", "Not saved yet") }}
              </span>
              <Button class="rounded-[9px] font-bold" :disabled="!canConnect || !!meshBusy" @click="onConnect">Connect</Button>
              <Button
                variant="secondary"
                class="rounded-[9px] border border-input font-bold"
                :disabled="!canDisconnect || !!meshBusy"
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
                <FortiForm v-if="form.kind === 'fortigate'" v-model="form" v-model:secret="secret" />
                <SshForm v-else-if="form.kind === 'ssh_exit' || form.kind === 'ssh'" v-model="form" v-model:secret="secret" />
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
                  <Button type="submit" class="rounded-[9px] font-bold">{{ t("Simpan", "Save") }}</Button>
                  <Button v-if="form.id" type="button" variant="ghost" class="ml-auto text-destructive" @click="onDelete">
                    {{ t("Hapus koneksi", "Delete connection") }}
                  </Button>
                </div>
              </form>
            </section>
          </template>
        </template>

        <!-- Log -->
        <section v-if="view === 'logs' || (view === 'detail' && form?.id && form.kind !== 'ssh')" :class="panel" class="overflow-hidden">
          <div class="flex items-center gap-3 border-b px-6 py-4">
            <h3 class="text-base font-bold">{{ view === "logs" ? t("Semua log", "All logs") : t("Log koneksi", "Connection log") }}</h3>
            <label v-if="view === 'logs' && selectedId" class="ml-auto flex items-center gap-2 text-sm text-muted-foreground">
              <Switch v-model="onlyThis" /> {{ t("Hanya", "Only") }} {{ current?.name }}
            </label>
            <Button size="sm" variant="ghost" :class="view === 'logs' && selectedId ? '' : 'ml-auto'" @click="logs = []">
              {{ t("Bersihkan", "Clear") }}
            </Button>
          </div>
          <div ref="logEl" class="h-72 overflow-auto bg-[#080d18] p-4 font-mono text-xs leading-relaxed text-zinc-200">
            <p v-if="(view === 'logs' ? visibleLogs : logs.filter((l) => l.id === selectedId)).length === 0" class="text-zinc-500 italic">
              {{ t("Belum ada log.", "No logs yet.") }}
            </p>
            <div v-for="(l, i) in view === 'logs' ? visibleLogs : logs.filter((x) => x.id === selectedId)" :key="i" class="flex gap-2">
              <span class="shrink-0 text-zinc-500">{{ l.time }}</span>
              <span class="shrink-0 text-[#baf47f]">[{{ logSource(l) }}]</span>
              <span class="min-w-0 break-words whitespace-pre-wrap" :class="logTextClass(l.line)">{{ l.line }}</span>
            </div>
          </div>
        </section>
      </div>
      </div>
    </main>
  </div>
</template>
