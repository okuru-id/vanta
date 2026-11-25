<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "vue-sonner";
import {
  ArrowLeft,
  Diamond,
  FileDown,
  LayoutGrid,
  Moon,
  Network,
  Plus,
  ScrollText,
  ShieldCheck,
  ShieldOff,
} from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Toaster } from "@/components/ui/sonner";
import { Alert, AlertDescription } from "@/components/ui/alert";
import ConnectionTable from "@/components/ConnectionTable.vue";
import FortiForm from "@/components/FortiForm.vue";
import KindIcon from "@/components/KindIcon.vue";
import SshForm from "@/components/SshForm.vue";
import TailscaleForm from "@/components/TailscaleForm.vue";
import { isDark, setDark } from "@/lib/theme";
import {
  KINDS,
  PHASE_DOT,
  PHASE_TEXT,
  emptyProfile,
  endpoint,
  isFullTunnel,
  type Kind,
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

type View = "overview" | "connections" | "logs" | "detail";

const LOG_LIMIT = 500;
const ACTIVE: Phase[] = ["connecting", "connected", "reconnecting", "disconnecting"];
const NAV: { view: View; label: string; icon: typeof LayoutGrid }[] = [
  { view: "overview", label: "Ringkasan", icon: LayoutGrid },
  { view: "connections", label: "Koneksi", icon: Network },
  { view: "logs", label: "Log", icon: ScrollText },
];
const TITLES: Record<View, string> = { overview: "Ringkasan", connections: "Koneksi", logs: "Log", detail: "Koneksi" };

const view = ref<View>("overview");
const profiles = ref<Profile[]>([]);
const selectedId = ref("");
/** Salinan profil yang sedang diedit; null saat memilih tipe koneksi baru. */
const form = ref<Profile | null>(null);
const savedJson = ref("");
const secret = ref("");
const formKey = ref(0);
const cardError = ref("");
const info = ref("");

const snaps = ref<Record<string, Snapshot>>({});
const tsStatus = ref<TsStatus | null>(null);
const tsAccounts = ref<TailAccount[]>([]);
/** id koneksi Tailscale yang sedang diproses ("*" = perintah akun). */
const tsBusy = ref("");
const tsAuthUrl = ref("");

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

function phaseOf(p: Profile): Phase {
  if (p.kind !== "tailscale") return snaps.value[p.id]?.phase ?? "disconnected";
  if (tsBusy.value === p.id) return "connecting";
  return tsStatus.value?.state === "Running" && tsActiveFor(p) ? "connected" : "disconnected";
}

function messageOf(p: Profile): string {
  if (p.kind !== "tailscale") return snaps.value[p.id]?.message ?? "";
  const st = tsStatus.value;
  if (!st) return "";
  if (tsBusy.value === p.id) return "Menjalankan tailscale up…";
  if (st.state !== "Running") return st.error || (st.state ? `Status Tailscale: ${st.state}` : "");
  if (!tsActiveFor(p)) return "Tailscale aktif di akun lain";
  return [st.dns_name, st.current_exit && "exit: " + st.current_exit].filter(Boolean).join(" · ");
}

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
  const t = connectedAt.value[id];
  if (!t) return "—";
  const s = Math.max(0, Math.floor((now.value - t) / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(Math.floor(s / 3600))}j ${pad(Math.floor((s % 3600) / 60))}m ${pad(s % 60)}d`;
}

function heroAddress(p: Profile) {
  if (p.kind === "tailscale") return tsStatus.value?.ips[0] ?? "—";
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
      connected: [`Terhubung ke ${p.name}`, "ok"],
      error: [`${p.name} gagal`, "err"],
      disconnected: [`${p.name} terputus`, "muted"],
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
    toast.success("Koneksi tersimpan", { description: saved.name });
  } catch (err) {
    cardError.value = String(err);
  }
}

async function onDelete() {
  const p = current.value;
  if (!p) return;
  if (ACTIVE.includes(phaseOf(p))) {
    cardError.value = "Putuskan koneksi ini dulu sebelum menghapusnya.";
    return;
  }
  const what =
    p.kind === "tailscale"
      ? "pengaturan Tailscale ini (akun Tailscale tidak ikut terhapus)"
      : `koneksi "${p.name}" beserta rahasianya di keyring`;
  if (!confirm(`Hapus ${what}?`)) return;
  await invoke("delete_profile", { id: p.id });
  await reload();
  selectedId.value = "";
  view.value = "connections";
}

async function onImport() {
  try {
    const path = await open({ title: "Pilih config openfortivpn", defaultPath: "/etc/openfortivpn/", multiple: false, directory: false });
    if (!path) return;
    const r = await invoke<Imported>("import_config", { path });
    selectedId.value = "";
    await fill(r.profile, r.password ?? "");
    cardError.value = "";
    info.value = ["Config terbaca. Periksa isian lalu klik Simpan.", ...r.warnings].join("\n• ");
    view.value = "detail";
  } catch (err) {
    toast.error("Gagal impor", { description: String(err) });
  }
}

// ---------------------------------------------------------------- connect

/** Hanya satu koneksi full-tunnel yang benar-benar berlaku; minta konfirmasi bila bentrok. */
function confirmConflict(p: Profile) {
  const others = active.value.filter((o) => o.id !== p.id && isFullTunnel(o));
  if (!isFullTunnel(p) || !others.length) return true;
  const names = others.map((o) => o.name).join(", ");
  return confirm(`${names} juga mengalihkan semua trafik internet. Hanya satu yang benar-benar berlaku. Tetap lanjut?`);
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
    toast.error(`Gagal connect ${p.name}`, { description: String(err) });
  }
}

async function connectSaved(p: Profile, sec: string) {
  if (p.kind === "tailscale") await tsRun("ts_up", { id: p.id }, p.id, "Tailscale terhubung");
  else await invoke("connect", { id: p.id, secret: sec || null, remember: !!sec });
}

function disconnect(p: Profile) {
  if (p.kind === "tailscale") tsRun("ts_down", {}, p.id);
  else invoke("disconnect", { id: p.id });
}

async function tsRefresh() {
  tsStatus.value = await invoke<TsStatus>("ts_status");
  tsAccounts.value = tsStatus.value.installed ? await invoke<TailAccount[]>("ts_accounts") : [];
}

async function tsRun(cmd: string, args: Record<string, unknown>, busyId: string, ok?: string) {
  tsAuthUrl.value = "";
  tsBusy.value = busyId;
  try {
    await invoke(cmd, args);
    if (ok) toast.success(ok);
  } catch (err) {
    if (view.value === "detail") cardError.value = String(err);
    else toast.error("Tailscale gagal", { description: String(err) });
  } finally {
    tsBusy.value = "";
    tsAuthUrl.value = "";
    await tsRefresh();
  }
}

function onAddAccount(loginServer: string) {
  cardError.value = "";
  tsRun("ts_add_account", { loginServer }, "*", "Akun Tailscale ditambahkan");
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
  await listen<string>("ts-auth-url", (e) => (tsAuthUrl.value = e.payload));

  await reload();
  await tsRefresh();
  for (const p of active.value) if (phaseOf(p) === "connected") connectedAt.value[p.id] = Date.now();
  ready.value = true;
  timers = [window.setInterval(tsRefresh, 5000), window.setInterval(() => (now.value = Date.now()), 1000)];
});
onUnmounted(() => timers.forEach(clearInterval));

const tinyLabel = "text-[11px] font-extrabold tracking-[1.5px] text-label uppercase";
const panel = "rounded-[15px] border bg-card";
</script>

<template>
  <Toaster />
  <div class="grid h-screen grid-cols-[244px_1fr] overflow-hidden">
    <!-- Sidebar -->
    <aside class="flex flex-col gap-1 overflow-auto border-r bg-sidebar px-4 py-6">
      <div class="mb-8 flex items-center gap-3 px-2">
        <span class="grid size-10 place-items-center rounded-[11px] bg-primary text-primary-foreground">
          <Diamond class="size-5" />
        </span>
        <span class="grid">
          <span class="font-display text-[22px] leading-6 font-bold">OpenFortie</span>
          <span class="text-[10px] font-semibold tracking-[2px] text-label">VPN MANAGER</span>
        </span>
      </div>

      <div :class="tinyLabel" class="px-3.5 pb-2 text-[10px]">Ruang kerja</div>
      <button
        v-for="n in NAV"
        :key="n.view"
        type="button"
        class="flex h-[42px] items-center gap-3 rounded-[9px] px-3.5 text-sm font-semibold transition-colors"
        :class="
          view === n.view || (n.view === 'connections' && view === 'detail')
            ? 'bg-accent text-accent-foreground shadow-[inset_3px_0_0_var(--primary)]'
            : 'text-muted-foreground hover:bg-accent/60 hover:text-foreground'
        "
        @click="view = n.view"
      >
        <component :is="n.icon" class="size-[18px]" />
        {{ n.label }}
        <span
          v-if="n.view === 'connections'"
          class="ml-auto rounded-md bg-secondary px-1.5 text-xs text-secondary-foreground"
        >{{ profiles.length }}</span>
      </button>

      <div :class="tinyLabel" class="mt-6 px-3.5 pb-2 text-[10px]">Preferensi</div>
      <button
        type="button"
        class="flex h-[42px] items-center gap-3 rounded-[9px] px-3.5 text-sm font-semibold text-muted-foreground transition-colors hover:bg-accent/60 hover:text-foreground"
        @click="onImport"
      >
        <FileDown class="size-[18px]" />
        Impor config
      </button>
      <label class="flex h-[42px] cursor-pointer items-center gap-3 rounded-[9px] px-3.5 text-sm font-semibold text-muted-foreground hover:text-foreground">
        <Moon class="size-[18px]" />
        Mode gelap
        <Switch class="ml-auto" :model-value="isDark" @update:model-value="(v: boolean) => setDark(v)" />
      </label>

      <div class="mt-auto rounded-xl border p-4 text-center" :class="connectedCount ? 'bg-accent' : 'bg-card'">
        <component
          :is="connectedCount ? ShieldCheck : ShieldOff"
          class="mx-auto mb-2 size-6"
          :class="connectedCount ? 'text-success' : 'text-muted-foreground'"
        />
        <strong class="block text-sm">{{ connectedCount ? "Terlindungi" : "Tidak terhubung" }}</strong>
        <p class="mt-1 text-xs text-muted-foreground">
          {{ connectedCount ? `${connectedCount} koneksi aktif.` : "Belum ada koneksi VPN yang aktif." }}
        </p>
      </div>
    </aside>

    <main class="min-h-0 overflow-auto px-9">
      <!-- Header -->
      <header class="flex h-[83px] items-center gap-4 border-b">
        <nav class="text-sm text-muted-foreground">
          Ruang kerja <span class="mx-2">/</span>
          <span class="font-semibold text-foreground">{{ view === "detail" && form?.id ? form.name : TITLES[view] }}</span>
        </nav>
        <span
          class="ml-auto rounded-full border px-4 py-1.5 text-xs font-medium"
          :class="connectedCount ? 'border-success/40 bg-accent text-success' : 'text-muted-foreground'"
        >
          ◉ {{ connectedCount ? `${connectedCount} koneksi aktif` : "Tidak ada koneksi aktif" }}
        </span>
      </header>

      <div class="flex flex-col gap-6 py-7">
        <!-- Judul halaman -->
        <div v-if="view !== 'detail'" class="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 class="text-[29px] font-bold tracking-[-1px]">
              {{ view === "overview" ? "Ruang kerja VPN Anda" : TITLES[view] }}
            </h1>
            <p class="mt-1 text-muted-foreground">
              {{
                view === "logs"
                  ? "Output openfortivpn, sshuttle, dan Tailscale dari sesi ini."
                  : "Kelola, pantau, dan amankan semua koneksi VPN di satu tempat."
              }}
            </p>
          </div>
          <Button v-if="view !== 'logs'" class="h-11 rounded-[9px] px-5 font-extrabold" @click="startAdd">
            <Plus class="size-4" /> Tambah koneksi
          </Button>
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
            <div :class="tinyLabel">Koneksi saat ini</div>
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
                    {{ phaseOf(hero) === "connected" ? "Terlindungi & Terhubung" : PHASE_TEXT[phaseOf(hero)] + "…" }}
                  </h2>
                  <p class="truncate text-muted-foreground">{{ hero.name }}</p>
                </div>
              </div>
              <dl class="mt-7 grid max-w-md grid-cols-2 gap-x-5 gap-y-5">
                <div>
                  <dt class="text-[11px] text-label uppercase">{{ hero.kind === "tailscale" ? "IP Tailscale" : "Server" }}</dt>
                  <dd class="mt-1 truncate font-semibold">{{ heroAddress(hero) }}</dd>
                </div>
                <div>
                  <dt class="text-[11px] text-label uppercase">Tipe</dt>
                  <dd class="mt-1 font-semibold">{{ KINDS[hero.kind].label }}</dd>
                </div>
                <div>
                  <dt class="text-[11px] text-label uppercase">Lama terhubung</dt>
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
                <Button variant="outline" class="h-[42px] rounded-[9px] px-4" @click="openDetail(hero)">Lihat detail</Button>
              </div>
              <p v-if="active.length > 1" class="mt-4 text-xs text-muted-foreground">
                +{{ active.length - 1 }} koneksi aktif lain: {{ active.filter((p) => p.id !== hero!.id).map((p) => p.name).join(", ") }}
              </p>
            </template>
            <div v-else class="mt-6 flex items-center gap-4">
              <span class="grid size-14 place-items-center rounded-[14px] bg-secondary text-muted-foreground">
                <ShieldOff class="size-7" />
              </span>
              <div>
                <h2 class="text-[25px] leading-8 font-bold">Tidak terhubung</h2>
                <p class="text-muted-foreground">Pilih koneksi di tabel di bawah, lalu klik Connect.</p>
              </div>
            </div>
          </section>

          <section :class="panel" class="p-6">
            <div class="flex items-center justify-between">
              <h3 class="text-base font-bold">Aktivitas terbaru</h3>
              <button type="button" class="text-xs text-muted-foreground hover:text-foreground" @click="view = 'logs'">Lihat log</button>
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
              <li v-if="activity.length === 0" class="py-6 text-sm text-muted-foreground">Belum ada aktivitas di sesi ini.</li>
            </ul>
          </section>
        </div>

        <!-- Tabel koneksi -->
        <template v-if="view === 'overview' || view === 'connections'">
          <div v-if="view === 'overview'" class="-mb-2 flex items-baseline justify-between">
            <h2 class="text-xl font-bold">
              Koneksi tersimpan <span class="text-sm font-normal text-muted-foreground">({{ profiles.length }})</span>
            </h2>
            <span class="text-xs text-muted-foreground">Klik baris untuk mengedit</span>
          </div>
          <ConnectionTable
            :profiles="profiles"
            :phase-of="phaseOf"
            :busy="!!tsBusy"
            @open="openDetail"
            @connect="quickConnect"
            @disconnect="disconnect"
          />
        </template>

        <!-- Detail / tambah koneksi -->
        <template v-if="view === 'detail'">
          <button
            type="button"
            class="flex items-center gap-1.5 self-start text-sm text-muted-foreground hover:text-foreground"
            @click="view = 'connections'"
          >
            <ArrowLeft class="size-4" /> Semua koneksi
          </button>

          <section v-if="!form" :class="panel" class="p-6">
            <h2 class="text-xl font-bold">Tambah koneksi</h2>
            <p class="mt-1 text-sm text-muted-foreground">Pilih tipe koneksi yang ingin dibuat.</p>
            <div class="mt-5 grid gap-3 sm:grid-cols-3">
              <button
                v-for="(meta, kind) in KINDS"
                :key="kind"
                type="button"
                class="grid content-start gap-2 rounded-xl border p-4 text-left transition-colors hover:border-primary hover:bg-accent"
                @click="pickKind(kind)"
              >
                <span class="grid size-9 place-items-center rounded-[10px] bg-secondary"><KindIcon :kind="kind" class="size-4" /></span>
                <span class="font-semibold">{{ meta.label }}</span>
                <span class="text-sm text-muted-foreground">{{ meta.desc }}</span>
              </button>
            </div>
          </section>

          <template v-else>
            <section :class="panel" class="flex flex-wrap items-center gap-3 p-5">
              <span class="size-2.5 shrink-0 rounded-full" :class="PHASE_DOT[phase]" />
              <span class="font-semibold">{{ PHASE_TEXT[phase] }}</span>
              <span class="min-w-0 flex-1 truncate text-sm text-muted-foreground">
                {{ current ? messageOf(current) : "Belum disimpan" }}
              </span>
              <Button class="rounded-[9px] font-bold" :disabled="!canConnect || !!tsBusy" @click="onConnect">Connect</Button>
              <Button
                variant="secondary"
                class="rounded-[9px] border border-input font-bold"
                :disabled="!canDisconnect || !!tsBusy"
                @click="current && disconnect(current)"
              >
                Disconnect
              </Button>
            </section>

            <Alert v-if="tsAuthUrl">
              <AlertDescription>
                Login di browser untuk melanjutkan:
                <a :href="tsAuthUrl" target="_blank" class="break-all underline">{{ tsAuthUrl }}</a>
              </AlertDescription>
            </Alert>

            <section :class="panel" class="p-6">
              <div class="mb-5 flex flex-wrap items-center gap-2">
                <span class="grid size-9 place-items-center rounded-[10px] bg-secondary"><KindIcon :kind="form.kind" class="size-4" /></span>
                <h2 class="text-xl font-bold">{{ form.id ? form.name : `${KINDS[form.kind].label} baru` }}</h2>
                <span class="rounded-md border border-input px-2 py-0.5 text-[10px] font-semibold text-muted-foreground">
                  {{ KINDS[form.kind].label }}
                </span>
                <span v-if="dirty && form.id" class="rounded-md bg-accent px-2 py-0.5 text-[10px] font-semibold text-accent-foreground">
                  Belum disimpan
                </span>
              </div>
              <form :key="formKey" class="grid gap-5" autocomplete="off" @submit.prevent="onSave">
                <Alert v-if="cardError" variant="destructive">
                  <AlertDescription class="whitespace-pre-line">{{ cardError }}</AlertDescription>
                </Alert>
                <Alert v-else-if="info">
                  <AlertDescription class="whitespace-pre-line">{{ info }}</AlertDescription>
                </Alert>

                <div class="grid gap-1.5">
                  <Label for="name">Nama koneksi</Label>
                  <Input id="name" v-model="form.name" placeholder="Kantor" />
                </div>
                <FortiForm v-if="form.kind === 'fortigate'" v-model="form" v-model:secret="secret" />
                <SshForm v-else-if="form.kind === 'ssh_exit'" v-model="form" v-model:secret="secret" />
                <TailscaleForm
                  v-else
                  v-model="form"
                  v-model:secret="secret"
                  :accounts="tsAccounts"
                  :status="tsStatus"
                  :busy="!!tsBusy"
                  @add-account="onAddAccount"
                />

                <div class="flex gap-2 border-t pt-5">
                  <Button type="submit" class="rounded-[9px] font-bold">Simpan</Button>
                  <Button v-if="form.id" type="button" variant="ghost" class="ml-auto text-destructive" @click="onDelete">
                    Hapus koneksi
                  </Button>
                </div>
              </form>
            </section>
          </template>
        </template>

        <!-- Log -->
        <section v-if="view === 'logs' || (view === 'detail' && form?.id)" :class="panel" class="overflow-hidden">
          <div class="flex items-center gap-3 border-b px-6 py-4">
            <h3 class="text-base font-bold">{{ view === "logs" ? "Semua log" : "Log koneksi" }}</h3>
            <label v-if="view === 'logs' && selectedId" class="ml-auto flex items-center gap-2 text-sm text-muted-foreground">
              <Switch v-model="onlyThis" /> Hanya {{ current?.name }}
            </label>
            <Button size="sm" variant="ghost" :class="view === 'logs' && selectedId ? '' : 'ml-auto'" @click="logs = []">
              Bersihkan
            </Button>
          </div>
          <div ref="logEl" class="h-72 overflow-auto bg-[#080d18] p-4 font-mono text-xs leading-relaxed text-zinc-200">
            <p v-if="(view === 'logs' ? visibleLogs : logs.filter((l) => l.id === selectedId)).length === 0" class="text-zinc-500 italic">
              Belum ada log.
            </p>
            <div v-for="(l, i) in view === 'logs' ? visibleLogs : logs.filter((x) => x.id === selectedId)" :key="i" class="flex gap-2">
              <span class="shrink-0 text-zinc-500">{{ l.time }}</span>
              <span class="shrink-0 text-[#baf47f]">[{{ logSource(l) }}]</span>
              <span class="min-w-0 break-words whitespace-pre-wrap" :class="logTextClass(l.line)">{{ l.line }}</span>
            </div>
          </div>
        </section>
      </div>
    </main>
  </div>
</template>
