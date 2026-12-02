<script setup lang="ts">
import { computed, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDown, ArrowLeftRight, ArrowRight, ArrowUp, Bot, CalendarDays, CircleCheck, House, Info, Laptop, Route, ShieldCheck,
  ShieldOff, SquareTerminal, Zap,
} from "@lucide/vue";
import { Button } from "@/components/ui/button";
import KindIcon from "@/components/KindIcon.vue";
import { lang, t } from "@/lib/i18n";
import type { TermTab } from "@/lib/split";
import { KINDS, PHASE_TEXT, endpoint, wgValue, type Phase, type Profile } from "@/types";

const props = defineProps<{
  profiles: Profile[];
  hero: Profile | null;
  phaseOf: (p: Profile) => Phase;
  address: (p: Profile) => string;
  duration: (id: string) => string;
  terms: TermTab[];
  agent: { running: boolean; busy: boolean };
  activity: { title: string; desc: string; time: string; tone: "ok" | "err" | "muted"; icon?: "vpn" | "agent" | "terminal" }[];
  now: number;
}>();
const emit = defineEmits<{ go: [view: string]; detail: [p: Profile]; ssh: [p: Profile] }>();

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

// Topologi: perangkat ini → VPN → server SSH (yang punya sesi terbuka dulu) + agent.
const hosts = computed(() =>
  props.profiles
    .filter((p) => p.kind === "ssh")
    .map((p) => ({ p, open: props.terms.some((x) => x.id === p.id) }))
    .sort((a, b) => +b.open - +a.open)
    .slice(0, 4),
);
const rows = computed(() => hosts.value.length + 1);
const curve = (i: number) => {
  const y = ((i + 0.5) / rows.value) * 100;
  return `M0 50 C 55 50, 45 ${y}, 100 ${y}`;
};

const byKind = computed(() => {
  const m = new Map<Profile["kind"], { total: number; on: number }>();
  for (const p of props.profiles) {
    const v = m.get(p.kind) ?? { total: 0, on: 0 };
    v.total++;
    if (p.kind === "ssh" ? props.terms.some((x) => x.id === p.id) : props.phaseOf(p) === "connected") v.on++;
    m.set(p.kind, v);
  }
  return [...m].map(([kind, v]) => ({ kind, ...v }));
});
const pins = ["left-[6%] top-[16%]", "right-[6%] top-[14%]", "left-[10%] bottom-[14%]", "right-[8%] bottom-[12%]", "left-[38%] top-[6%]", "left-[40%] bottom-[5%]", "right-[34%] top-[40%]"];

const card = "rounded-[15px] border bg-card";
</script>

<template>
  <div class="flex flex-wrap items-center gap-4">
    <House class="size-8 text-muted-foreground" />
    <div class="mr-auto">
      <h1 class="text-[29px] font-bold tracking-[-1px]">{{ t("Ringkasan", "Overview") }}</h1>
      <p class="text-muted-foreground">
        {{ t("Dashboard ringkas: status koneksi, topologi jaringan, dan aktivitas terbaru.", "At a glance: connection status, network topology and recent activity.") }}
      </p>
    </div>
    <span class="flex items-center gap-2 rounded-[10px] border bg-card px-4 py-2.5 text-sm tabular-nums"><CalendarDays class="size-4 text-muted-foreground" />{{ date }}</span>
  </div>

  <div class="grid gap-5 xl:grid-cols-[minmax(0,1fr)_320px]">
    <div class="grid min-w-0 gap-5">
      <!-- Topologi jaringan -->
      <section :class="card" class="overflow-hidden p-5">
        <h2 class="flex items-center gap-2 text-base font-bold"><Route class="size-5 text-accent-foreground" />{{ t("Topologi jaringan", "Network topology") }}</h2>
        <div class="mt-4 grid min-h-64 grid-cols-[auto_minmax(24px,1fr)_auto_minmax(40px,1fr)_minmax(0,1.7fr)] items-center">
          <div class="grid justify-items-center gap-1 text-center">
            <span class="grid size-20 place-items-center rounded-2xl border bg-secondary text-primary shadow-[0_0_28px_-6px_var(--primary)]"><Laptop class="size-11" /></span>
            <strong class="mt-2 text-sm">{{ t("Perangkat ini", "This device") }}</strong>
            <span class="text-xs text-muted-foreground">Vanta client</span>
            <span class="mt-1 flex items-center gap-1.5 rounded-full bg-success/15 px-2.5 py-0.5 text-xs text-success"><span class="size-1.5 rounded-full bg-success" />Online</span>
          </div>
          <div class="h-0.5" :class="connected ? 'bg-gradient-to-r from-primary to-accent-foreground shadow-[0_0_8px_var(--primary)]' : 'bg-border'" />
          <button
            type="button"
            class="grid justify-items-center gap-1 rounded-xl border px-4 py-3 text-center transition-colors hover:bg-accent"
            :class="connected ? 'border-primary/70 shadow-[0_0_24px_-8px_var(--primary)]' : ''"
            @click="hero ? emit('detail', hero) : emit('go', 'vpn')"
          >
            <component :is="connected ? ShieldCheck : ShieldOff" class="size-8" :class="connected ? 'text-accent-foreground' : 'text-muted-foreground'" />
            <strong class="text-sm">VPN</strong>
            <span class="max-w-28 truncate text-xs text-muted-foreground">{{ hero ? KINDS[hero.kind].label : t("Tidak aktif", "Inactive") }}</span>
            <span class="mt-1 rounded-full px-2.5 py-0.5 text-xs" :class="connected ? 'bg-success/15 text-success' : 'bg-secondary text-muted-foreground'">
              {{ connected ? t("Terhubung", "Connected") : hero ? PHASE_TEXT[phaseOf(hero)] : t("Terputus", "Disconnected") }}
            </span>
          </button>
          <svg class="h-full w-full self-stretch" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
            <path
              v-for="i in rows"
              :key="i"
              :d="curve(i - 1)"
              fill="none"
              vector-effect="non-scaling-stroke"
              :stroke-dasharray="i === rows ? '3 4' : undefined"
              :stroke="connected && i < rows ? 'var(--accent-foreground)' : 'var(--input)'"
              stroke-width="1.5"
            />
          </svg>
          <div class="grid min-w-0 auto-rows-fr self-stretch">
            <div v-for="h in hosts" :key="h.p.id" class="py-1">
              <button type="button" class="flex h-full w-full items-center gap-3 rounded-[10px] border bg-secondary/40 px-3 py-2 text-left hover:bg-accent" @click="emit('ssh', h.p)">
                <SquareTerminal class="size-5 shrink-0 text-accent-foreground" />
                <span class="size-2 shrink-0 rounded-full" :class="h.open ? 'bg-success' : 'bg-label'" />
                <span class="min-w-0">
                  <strong class="block truncate text-sm">{{ h.p.name }}</strong>
                  <span class="block truncate text-xs text-muted-foreground">{{ endpoint(h.p) }} · SSH</span>
                </span>
              </button>
            </div>
            <div class="py-1">
              <button type="button" class="flex h-full w-full items-center gap-3 rounded-[10px] border bg-secondary/40 px-3 py-2 text-left hover:bg-accent" @click="emit('go', 'agent')">
                <Bot class="size-5 shrink-0 text-[#a599ff]" />
                <span class="size-2 shrink-0 rounded-full" :class="agent.running ? 'bg-success' : 'bg-label'" />
                <span class="min-w-0">
                  <strong class="block truncate text-sm">AI Agent</strong>
                  <span class="block truncate text-xs text-muted-foreground">ACP · {{ agent.running ? (agent.busy ? t("Bekerja", "Working") : t("Berjalan", "Running")) : t("Berhenti", "Stopped") }}</span>
                </span>
              </button>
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
          <div><p class="text-sm font-semibold">{{ t("Agent berjalan", "Running agents") }}</p><p class="text-2xl font-bold">{{ agent.running ? 1 : 0 }}</p></div>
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
          <dt class="text-muted-foreground">Server</dt><dd class="truncate" :title="endpoint(hero)">{{ endpoint(hero) || "—" }}</dd>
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
    <!-- Sebaran koneksi -->
    <section :class="card" class="overflow-hidden p-5">
      <h2 class="flex items-center gap-2 text-base font-bold"><Zap class="size-5 text-accent-foreground" />{{ t("Sebaran koneksi", "Connections by type") }}</h2>
      <div class="overview-map relative mt-4 h-60 rounded-xl">
        <button type="button" class="absolute top-1/2 left-1/2 grid size-14 -translate-x-1/2 -translate-y-1/2 place-items-center rounded-full border-2 border-accent-foreground bg-card text-accent-foreground shadow-[0_0_24px_-4px_var(--accent-foreground)]" :title="t('Semua koneksi', 'All connections')" @click="emit('go', 'connections')"><Laptop class="size-6" /></button>
        <button
          v-for="(k, i) in byKind.slice(0, pins.length)"
          :key="k.kind"
          type="button"
          class="absolute flex items-center gap-2 rounded-full border bg-card/90 px-3 py-1.5 text-xs font-semibold backdrop-blur hover:bg-accent"
          :class="pins[i]"
          @click="emit('go', k.kind === 'ssh' ? 'ssh' : 'vpn')"
        >
          <span class="size-2 rounded-full" :class="k.on ? 'bg-success' : 'bg-label'" />
          <KindIcon :kind="k.kind" class="size-3.5 text-muted-foreground" />{{ KINDS[k.kind].label }}
          <span class="text-muted-foreground">{{ k.on }}/{{ k.total }}</span>
        </button>
        <p v-if="!byKind.length" class="absolute inset-x-0 bottom-4 text-center text-sm text-muted-foreground">{{ t("Belum ada koneksi tersimpan.", "No saved connections yet.") }}</p>
      </div>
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
            <p class="truncate text-xs text-muted-foreground" :title="a.desc">{{ a.desc }}</p>
          </div>
          <time class="shrink-0 text-[11px] text-muted-foreground">{{ a.time }}</time>
        </li>
        <li v-if="!activity.length" class="py-6 text-sm text-muted-foreground">{{ t("Belum ada aktivitas di sesi ini.", "No activity in this session yet.") }}</li>
      </ul>
    </section>
  </div>
</template>
