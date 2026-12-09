<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDown, ArrowLeftRight, ArrowRight, ArrowUp, Bot, CalendarDays, CircleCheck, CirclePlay, Download, Globe, House, Info, Laptop, LoaderCircle,
  Route, ShieldCheck, ShieldOff, SquareTerminal, Terminal, Upload, Zap,
} from "@lucide/vue";
import { Button } from "@/components/ui/button";
import LocationMap from "@/components/LocationMap.vue";
import { lang, t } from "@/lib/i18n";
import { type TermTab } from "@/lib/split";
import { KINDS, PHASE_TEXT, endpoint, wgValue, type Phase, type Profile } from "@/types";

const props = defineProps<{
  profiles: Profile[];
  hero: Profile | null;
  phaseOf: (p: Profile) => Phase;
  address: (p: Profile) => string;
  duration: (id: string) => string;
  terms: TermTab[];
  agent: { running: boolean; busy: boolean; count: number };
  activity: { title: string; desc: string; time: string; tone: "ok" | "err" | "muted"; icon?: "vpn" | "agent" | "terminal" }[];
  now: number;
}>();
const emit = defineEmits<{ go: [view: string]; detail: [p: Profile]; tab: [key: number] }>();

// Trafik & rute tunnel dibaca dari sistem (Linux); di OS lain kosong.
const stats = ref<{ rx: number; tx: number; routes: { dst: string; dev: string }[] } | null>(null);
const poll = () => invoke<typeof stats.value>("tunnel_stats").then((v) => (stats.value = v)).catch(() => {});
poll();
const timer = setInterval(poll, 3000);
onUnmounted(() => clearInterval(timer));

function size(n: number) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  for (; n >= 1024 && i < units.length - 1; i++) n /= 1024;
  return `${n.toFixed(i ? 1 : 0)} ${units[i]}`;
}
const traffic = computed(() => (stats.value && stats.value.rx + stats.value.tx ? stats.value : null));

const connected = computed(() => !!props.hero && props.phaseOf(props.hero) === "connected");
const vpnIp = (p: Profile) =>
  p.kind === "wireguard" ? wgValue(p.config, "Address").split(",")[0] || "—" : p.kind === "tailscale" || p.kind === "netbird" ? props.address(p) : "—";
const date = computed(() =>
  new Date(props.now).toLocaleString(lang.value === "id" ? "id-ID" : "en-US", {
    weekday: "short", day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit",
  }),
);

// Topologi yang sedang berjalan: perangkat ini → VPN aktif (atau internet langsung) → sesi SSH/transfer yang terbuka.
// Terminal lokal dan agent berjalan di perangkat ini, jadi tampil di bawahnya.
const gateways = computed(() => props.profiles.filter((p) => p.kind !== "ssh" && !["disconnected", "error"].includes(props.phaseOf(p))));
const viaVpn = computed(() => gateways.value.some((p) => props.phaseOf(p) === "connected"));
const sessions = computed(() =>
  props.terms
    .filter((x) => x.id)
    .map((x) => {
      const host = props.profiles.find((p) => p.id === x.id);
      const app = x.apps[x.pane];
      return {
        key: x.key,
        name: x.name,
        transfer: x.transfer,
        where: host ? endpoint(host) : "",
        doing: x.transfer
          ? x.transfer.upload ? t("Mengunggah file", "Uploading files") : t("Mengunduh file", "Downloading files")
          : app ? t(`Menjalankan ${app}`, `Running ${app}`) : "Shell",
      };
    }),
);
const shown = computed(() => sessions.value.slice(0, 5));
const more = computed(() => sessions.value.length - shown.value.length);
const rows = computed(() => shown.value.length + (more.value ? 1 : 0));
const locals = computed(() => props.terms.filter((x) => !x.id));
const localApps = computed(() => [...new Set(locals.value.map((x) => x.apps[x.pane]).filter(Boolean))]);
/** Garis dari tengah kolom kiri ke baris `i` dari `n` di kolom kanan. */
const curve = (i: number, n: number) => {
  const y = ((i + 0.5) / n) * 100;
  return `M0 50 C 55 50, 45 ${y}, 100 ${y}`;
};

/** Aktif: VPN terhubung, atau server SSH yang punya sesi terbuka. */
const isOn = (p: Profile) => (p.kind === "ssh" ? props.terms.some((x) => x.id === p.id) : props.phaseOf(p) === "connected");

const card = "rounded-[15px] border bg-card";
</script>

<template>
  <div class="flex flex-wrap items-center gap-4">
    <House class="size-8 text-muted-foreground" />
    <div class="mr-auto">
      <h1 class="sr-only">{{ t("Ringkasan", "Overview") }}</h1>
      <p class="text-muted-foreground">
        {{ t("Dashboard ringkas: status koneksi, topologi jaringan, dan aktivitas terbaru.", "At a glance: connection status, network topology and recent activity.") }}
      </p>
    </div>
    <span class="flex items-center gap-2 rounded-[10px] border bg-card px-4 py-2.5 text-sm tabular-nums"><CalendarDays class="size-4 text-muted-foreground" />{{ date }}</span>
  </div>

  <div class="grid gap-5 xl:grid-cols-[minmax(0,1fr)_320px]">
    <div class="grid min-w-0 gap-5">
      <section :class="card" class="topology flex flex-col overflow-hidden" aria-labelledby="topology-title">
        <div class="flex items-center justify-between gap-3 border-b px-5 py-4">
          <h2 id="topology-title" class="flex items-center gap-2.5 text-base font-bold">
            <Route class="size-5 text-accent-foreground" />{{ t("Topologi jaringan", "Network topology") }}
          </h2>
          <span class="flex items-center gap-2 text-xs font-medium">
            <span class="size-1.5 rounded-full" :class="viaVpn || sessions.length || locals.length || agent.running ? 'bg-success' : 'bg-label'" />{{ t("Langsung", "Live") }}
          </span>
        </div>

        <div class="topology-map">
          <div class="topology-device grid min-w-0 justify-items-center text-center">
            <span class="device-icon grid size-14 place-items-center rounded-2xl border border-primary/35 text-accent-foreground"><Laptop class="size-8" /></span>
            <div class="grid max-w-full content-start justify-items-center gap-1.5 pt-2">
              <strong class="text-sm">{{ t("Perangkat ini", "This device") }}</strong>
              <AppTooltip v-if="locals.length" :text="localApps.join(', ')">
                <Button size="sm" variant="outline" class="h-auto max-w-full gap-1 px-2 py-1 text-xs" @click="emit('go', 'local')">
                  <Terminal /><span class="truncate">{{ locals.length }} {{ t("terminal lokal", locals.length === 1 ? "local terminal" : "local terminals") }}{{ localApps.length ? " · " + localApps.join(", ") : "" }}</span>
                </Button>
              </AppTooltip>
              <Button v-if="agent.running" size="sm" variant="outline" class="h-auto max-w-full gap-1 px-2 py-1 text-xs" @click="emit('go', 'agent')">
                <component :is="agent.busy ? CirclePlay : Bot" />Agent · {{ agent.busy ? t("bekerja", "working") : t("siap", "ready") }}
              </Button>
              <span v-if="!locals.length && !agent.running" class="text-xs text-muted-foreground">{{ t("Tidak ada proses lokal", "Nothing running locally") }}</span>
            </div>
          </div>

          <svg class="map-link device-link" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
            <path v-for="(p, i) in gateways.length ? gateways : [null]" :key="p?.id ?? 'net'"
              :d="curve(i, gateways.length || 1)" fill="none" vector-effect="non-scaling-stroke" stroke-width="1.5"
              :class="p && 'topology-flow'"
              :stroke="p && phaseOf(p) !== 'connected' ? 'var(--warning)' : 'var(--accent-foreground)'" />
          </svg>

          <div class="map-gateways grid min-w-0 auto-rows-fr items-center justify-items-center gap-4">
            <Button v-for="p in gateways" :key="p.id" variant="outline" class="h-auto w-full flex-col gap-1 whitespace-normal rounded-xl px-2 py-3"
              :class="phaseOf(p) === 'connected' ? 'border-primary/50' : 'border-warning/60'"
              @click="emit('detail', p)">
              <ShieldCheck v-if="phaseOf(p) === 'connected'" class="mb-1 size-7 text-accent-foreground" />
              <LoaderCircle v-else class="mb-1 size-7 text-warning motion-safe:animate-spin" />
              <AppTooltip :text="p.name"><strong class="w-full truncate text-sm">{{ p.name }}</strong></AppTooltip>
              <span class="text-xs text-muted-foreground">{{ KINDS[p.kind].label }}</span>
              <span class="text-xs"><span class="mr-1.5 inline-block size-1.5 rounded-full" :class="phaseOf(p) === 'connected' ? 'bg-success' : 'bg-warning'" />{{ PHASE_TEXT[phaseOf(p)] }}</span>
            </Button>
            <Button v-if="!gateways.length" variant="ghost" class="internet-hub h-auto flex-col gap-1 rounded-full text-center" @click="emit('go', 'vpn')">
              <Globe class="mb-0.5 size-9 stroke-[1.4] text-accent-foreground" />
              <strong class="text-base leading-tight">Internet</strong>
              <span class="text-xs font-normal text-muted-foreground">{{ t("Langsung, tanpa VPN", "Direct, no VPN") }}</span>
            </Button>
          </div>

          <svg class="map-link" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
            <path v-for="i in rows || 1" :key="i" :d="curve(i - 1, rows || 1)"
              fill="none" vector-effect="non-scaling-stroke" stroke-width="1.5"
              :stroke-dasharray="rows ? undefined : '3 5'" :class="i <= shown.length && 'topology-flow'"
              :stroke="rows && viaVpn ? 'var(--accent-foreground)' : 'var(--label)'" />
          </svg>

          <div class="map-sessions grid min-w-0 auto-rows-fr items-center gap-2">
            <Button v-for="x in shown" :key="x.key" variant="outline" class="h-auto w-full justify-start gap-2 px-3 py-2.5 text-left" @click="emit('tab', x.key)">
              <component :is="!x.transfer ? SquareTerminal : x.transfer.upload ? Upload : Download" class="size-5 shrink-0 text-accent-foreground" />
              <span class="min-w-0 flex-1">
                <strong class="block truncate text-sm">{{ x.name }}</strong>
                <span class="block truncate text-xs font-normal text-muted-foreground">{{ x.doing }}<template v-if="x.where"> · {{ x.where }}</template></span>
              </span>
              <span class="size-1.5 shrink-0 rounded-full bg-success" />
            </Button>
            <Button v-if="more" size="sm" variant="outline" class="border-dashed" @click="emit('go', 'ssh')">+{{ more }} {{ t("sesi lain", "more sessions") }}</Button>
            <div v-if="!rows" class="overflow-hidden rounded-xl border bg-card shadow-sm">
              <div class="flex items-center gap-2 border-b bg-secondary/50 px-3 py-2 font-mono text-xs font-semibold"><SquareTerminal class="size-4 text-accent-foreground" />SSH</div>
              <div class="p-3">
                <p class="mb-3 text-xs leading-relaxed text-muted-foreground">{{ t("Belum ada sesi SSH atau transfer terbuka.", "No open SSH sessions or transfers.") }}</p>
                <Button size="sm" variant="outline" class="max-w-full" @click="emit('go', 'ssh')">{{ t("Buka SSH", "Open SSH") }}<ArrowRight /></Button>
              </div>
            </div>
          </div>
        </div>
      </section>

      <!-- Kartu angka -->
      <div class="grid gap-4 sm:grid-cols-2 2xl:grid-cols-4">
        <div :class="card" class="flex items-center gap-4 p-4">
          <span class="grid size-12 place-items-center rounded-xl bg-secondary" :class="connected ? 'text-success' : 'text-muted-foreground'"><ShieldCheck /></span>
          <div><p class="text-sm font-semibold">VPN</p><span class="mt-1 inline-block rounded-full px-2.5 py-0.5 text-xs" :class="connected ? 'bg-success/15 text-success' : 'bg-secondary text-muted-foreground'">{{ connected ? t("Terhubung", "Connected") : t("Terputus", "Disconnected") }}</span></div>
        </div>
        <button type="button" :class="card" class="flex items-center gap-4 p-4 text-left hover:bg-accent" @click="emit('go', 'local')">
          <span class="grid size-12 place-items-center rounded-xl bg-secondary text-accent-foreground"><SquareTerminal /></span>
          <div><p class="text-sm font-semibold">{{ t("Sesi aktif", "Active sessions") }}</p><p class="text-2xl font-bold">{{ terms.length }}</p></div>
        </button>
        <button type="button" :class="card" class="flex items-center gap-4 p-4 text-left hover:bg-accent" @click="emit('go', 'agent')">
          <span class="grid size-12 place-items-center rounded-xl bg-secondary text-[#a599ff]"><Bot /></span>
          <div><p class="text-sm font-semibold">{{ t("Agent berjalan", "Running agents") }}</p><p class="text-2xl font-bold">{{ agent.count }}</p></div>
        </button>
        <div :class="card" class="flex items-center gap-4 p-4">
          <span class="grid size-12 place-items-center rounded-xl bg-secondary text-[#f1c760]"><ArrowLeftRight /></span>
          <div>
            <p class="text-sm font-semibold">{{ t("Total trafik", "Total traffic") }}</p>
            <p class="text-2xl font-bold tabular-nums">{{ traffic ? size(traffic.rx + traffic.tx) : "—" }}</p>
            <p v-if="traffic" class="flex gap-2 text-xs whitespace-nowrap text-muted-foreground tabular-nums"><span>↓ {{ size(traffic.rx) }}</span><span>↑ {{ size(traffic.tx) }}</span></p>
          </div>
        </div>
      </div>
    </div>

    <!-- Detail koneksi -->
    <section :class="card" class="p-5">
      <h2 class="flex items-center gap-2 border-b pb-4 text-base font-bold"><Info class="size-5 text-muted-foreground" />{{ t("Detail koneksi", "Connection details") }}</h2>
      <template v-if="hero">
        <div class="mt-4 flex items-center gap-3">
          <ShieldCheck class="size-6 shrink-0" :class="connected ? 'text-success' : 'text-warning'" />
          <strong class="min-w-0 flex-1 truncate text-sm">{{ hero.name }}</strong>
          <span class="rounded-full px-2.5 py-0.5 text-xs" :class="connected ? 'bg-success/15 text-success' : 'bg-secondary text-warning'">{{ PHASE_TEXT[phaseOf(hero)] }}</span>
        </div>
        <dl class="mt-5 grid grid-cols-[auto_minmax(0,1fr)] gap-x-6 gap-y-3 text-sm">
          <dt class="text-muted-foreground">{{ t("Tipe", "Type") }}</dt><dd class="truncate">{{ KINDS[hero.kind].label }}</dd>
          <dt class="text-muted-foreground">Server</dt><AppTooltip :text="endpoint(hero)"><dd class="truncate">{{ endpoint(hero) || "—" }}</dd></AppTooltip>
          <dt class="text-muted-foreground">IP (VPN)</dt><dd class="truncate">{{ vpnIp(hero) }}</dd>
          <dt class="text-muted-foreground">{{ t("Terhubung", "Connected") }}</dt><dd class="tabular-nums">{{ duration(hero.id) }}</dd>
          <dt class="text-muted-foreground">Transfer</dt>
          <dd class="flex gap-3 tabular-nums">
            <template v-if="traffic"><span class="flex items-center gap-1"><ArrowDown class="size-3.5 text-success" />{{ size(traffic.rx) }}</span><span class="flex items-center gap-1"><ArrowUp class="size-3.5 text-accent-foreground" />{{ size(traffic.tx) }}</span></template>
            <template v-else>—</template>
          </dd>
        </dl>
        <Button variant="outline" size="sm" class="mt-5 w-full" @click="emit('detail', hero)">{{ t("Lihat detail", "View details") }}</Button>
      </template>
      <div v-else class="mt-6 grid justify-items-center gap-3 text-center">
        <ShieldOff class="size-9 text-muted-foreground" />
        <p class="text-sm text-muted-foreground">{{ t("Tidak ada VPN yang aktif.", "No VPN is active.") }}</p>
        <Button size="sm" @click="emit('go', 'vpn')">{{ t("Buka VPN", "Open VPN") }}</Button>
      </div>
      <h3 class="mt-6 flex items-center gap-2 border-t pt-4 text-sm font-bold"><Route class="size-4 text-muted-foreground" />{{ t("Rute aktif", "Active routes") }}</h3>
      <ul class="mt-3 grid gap-2.5 text-sm">
        <li v-for="r in stats?.routes.slice(0, 6)" :key="r.dst + r.dev" class="flex items-center gap-3">
          <span class="min-w-0 flex-1 truncate font-mono text-xs">{{ r.dst }}</span>
          <span class="text-xs text-muted-foreground">via {{ r.dev }}</span>
          <CircleCheck class="size-4 text-success" />
        </li>
        <li v-if="(stats?.routes.length ?? 0) > 6" class="text-xs text-muted-foreground">+{{ stats!.routes.length - 6 }} {{ t("rute lain", "more routes") }}</li>
        <li v-if="!stats?.routes.length" class="text-xs text-muted-foreground">{{ t("Belum ada rute lewat tunnel.", "No routes through a tunnel.") }}</li>
      </ul>
    </section>
  </div>

  <div class="grid gap-5 lg:grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)]">
    <!-- Koneksi per lokasi -->
    <section :class="card" class="overflow-hidden p-5">
      <h2 class="flex items-center gap-2 text-base font-bold"><Globe class="size-5 text-accent-foreground" />{{ t("Koneksi per lokasi", "Connections by location") }}</h2>
      <LocationMap :profiles="profiles" :is-on="isOn" @go="(v) => emit('go', v)" />
    </section>

    <!-- Aktivitas -->
    <section :class="card" class="p-5">
      <div class="flex items-center justify-between">
        <h2 class="flex items-center gap-2 text-base font-bold"><Zap class="size-5 text-success" />{{ t("Aktivitas terbaru", "Recent activity") }}</h2>
        <button type="button" class="flex items-center gap-1 text-xs text-accent-foreground hover:underline" @click="emit('go', 'logs')">{{ t("Lihat semua", "View all") }}<ArrowRight class="size-3.5" /></button>
      </div>
      <ul class="mt-3">
        <li v-for="(a, i) in activity" :key="i" class="flex items-center gap-3 border-b py-3 last:border-0">
          <span class="grid size-9 shrink-0 place-items-center rounded-lg bg-secondary" :class="{ 'text-success': a.tone === 'ok', 'text-destructive': a.tone === 'err', 'text-muted-foreground': a.tone === 'muted' }">
            <component :is="a.icon === 'agent' ? Bot : a.icon === 'terminal' ? SquareTerminal : ShieldCheck" class="size-4" />
          </span>
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm font-semibold">{{ a.title }}</p>
            <AppTooltip :text="a.desc"><p class="truncate text-xs text-muted-foreground">{{ a.desc }}</p></AppTooltip>
          </div>
          <time class="shrink-0 text-[11px] text-muted-foreground">{{ a.time }}</time>
        </li>
        <li v-if="!activity.length" class="py-6 text-sm text-muted-foreground">{{ t("Belum ada aktivitas di sesi ini.", "No activity in this session yet.") }}</li>
      </ul>
    </section>
  </div>
</template>

<style scoped>
.topology {
  container-type: inline-size;
}

.topology-map {
  display: grid;
  flex: 1;
  grid-template-columns: repeat(2, minmax(3.5rem, .5fr)) minmax(1.25rem, .6fr) 9rem minmax(1.25rem, .6fr) minmax(9rem, 1.35fr);
  align-items: center;
  min-height: 16rem;
  padding: 2rem clamp(1rem, 3cqi, 2rem);
  background-image:
    radial-gradient(circle, color-mix(in srgb, var(--foreground) 14%, transparent) .8px, transparent 1px),
    radial-gradient(ellipse at 43% 48%, color-mix(in srgb, var(--primary) 8%, transparent), transparent 67%);
  background-size: 14px 14px, 100% 100%;
}

.topology-device {
  align-self: stretch;
  grid-template-rows: 1fr auto 1fr;
}

.topology-device::before {
  content: "";
}

.device-icon {
  background: linear-gradient(145deg, var(--card) 15%, var(--accent));
  box-shadow: 0 3px 0 var(--border);
}

.map-link, .map-gateways, .map-sessions {
  align-self: stretch;
}

.map-link {
  width: 100%;
  height: 100%;
  pointer-events: none;
}

@container (width > 34rem) {
  .topology-device {
    grid-area: 1 / 1 / 2 / 3;
  }

  /* Kolom kedua dimulai di pusat ikon. Geser pangkal garis ke tepi kanannya. */
  .device-link {
    grid-area: 1 / 2 / 2 / 4;
    margin-left: 1.75rem;
    width: calc(100% - 1.75rem);
  }
}

.internet-hub {
  width: 8.25rem;
  aspect-ratio: 1;
  border: 1px solid color-mix(in srgb, var(--primary) 40%, var(--border));
  background: radial-gradient(circle at 50% 12%, var(--accent), var(--card) 73%);
  outline: 1px dashed color-mix(in srgb, var(--primary) 36%, transparent);
  outline-offset: 5px;
}

.internet-hub:hover, .internet-hub:focus-visible {
  outline-style: solid;
  border-color: var(--primary);
}

@container (max-width: 34rem) {
  .topology-map {
    grid-template-columns: minmax(0, 1fr);
    justify-items: center;
    padding: 1.5rem 1rem;
  }

  .topology-device {
    grid-template-rows: auto auto;
  }

  .topology-device::before {
    display: none;
  }

  .map-link {
    width: 0;
    height: 2rem;
    border-left: 1.5px solid var(--accent-foreground);
    overflow: hidden;
  }

  .map-link:nth-last-child(2) {
    border-left: 1.5px dashed var(--label);
  }

  .map-sessions, .map-gateways {
    width: min(100%, 17rem);
  }
}
</style>
