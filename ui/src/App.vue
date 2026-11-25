<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "vue-sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Toaster } from "@/components/ui/sonner";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Alert, AlertDescription } from "@/components/ui/alert";
import FortiForm from "@/components/FortiForm.vue";
import SshForm from "@/components/SshForm.vue";
import TailscaleForm from "@/components/TailscaleForm.vue";
import { isDark, setDark } from "@/lib/theme";
import {
  KINDS,
  PHASE_DOT,
  PHASE_TEXT,
  emptyProfile,
  isFullTunnel,
  subtitle,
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

const LOG_LIMIT = 500;
const ACTIVE: Phase[] = ["connecting", "connected", "reconnecting", "disconnecting"];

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
  return [st.dns_name, st.ips[0], st.current_exit && "exit: " + st.current_exit].filter(Boolean).join(" · ");
}

const active = computed(() => profiles.value.filter((p) => ACTIVE.includes(phaseOf(p))));
const current = computed(() => profiles.value.find((p) => p.id === selectedId.value) ?? null);
const phase = computed<Phase>(() => (current.value ? phaseOf(current.value) : "disconnected"));
const canConnect = computed(() => phase.value === "disconnected" || phase.value === "error");
const canDisconnect = computed(() => ["connecting", "connected", "reconnecting"].includes(phase.value));
const dirty = computed(() => !!form.value && JSON.stringify(form.value) !== savedJson.value);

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

async function select(p: Profile) {
  selectedId.value = p.id;
  cardError.value = "";
  info.value = "";
  await fill(p);
}

function startAdd() {
  selectedId.value = "";
  form.value = null;
  cardError.value = "";
  info.value = "";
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
  const next = profiles.value[0];
  if (next) await select(next);
  else startAdd();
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
  } catch (err) {
    cardError.value = String(err);
  }
}

// ---------------------------------------------------------------- connect

async function onConnect() {
  cardError.value = "";
  const f = form.value;
  if (!f) return;
  const others = active.value.filter((p) => p.id !== f.id && isFullTunnel(p));
  if (isFullTunnel(f) && others.length) {
    const names = others.map((p) => p.name).join(", ");
    if (!confirm(`${names} juga mengalihkan semua trafik internet. Hanya satu yang benar-benar berlaku. Tetap lanjut?`)) return;
  }
  try {
    const sec = secret.value;
    const saved = await save();
    await fill(saved, sec);
    if (saved.kind === "tailscale") {
      await tsRun("ts_up", { id: saved.id }, saved.id, "Tailscale terhubung");
    } else {
      await invoke("connect", { id: saved.id, secret: sec || null, remember: true });
    }
  } catch (err) {
    cardError.value = String(err);
  }
}

function onDisconnect() {
  const p = current.value;
  if (!p) return;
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
    cardError.value = String(err);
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

watch(visibleLogs, async () => {
  await nextTick();
  if (logEl.value) logEl.value.scrollTop = logEl.value.scrollHeight;
});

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
  setInterval(tsRefresh, 5000);
  if (profiles.value[0]) await select(profiles.value[0]);
  else startAdd();
});
</script>

<template>
  <Toaster />
  <div class="grid h-screen grid-cols-[260px_1fr] overflow-hidden">
    <aside class="flex flex-col gap-3 overflow-auto border-r bg-card p-4">
      <h1 class="text-lg font-semibold">OpenFortie</h1>

      <nav class="flex flex-col gap-1">
        <button
          v-for="p in profiles"
          :key="p.id"
          type="button"
          class="flex items-center gap-2.5 rounded-md px-3 py-2 text-left transition-colors hover:bg-accent"
          :class="p.id === selectedId ? 'bg-accent' : ''"
          @click="select(p)"
        >
          <span class="size-2 shrink-0 rounded-full" :class="PHASE_DOT[phaseOf(p)]" :title="PHASE_TEXT[phaseOf(p)]" />
          <span class="grid min-w-0 flex-1 gap-0.5">
            <span class="truncate font-medium">{{ p.name }}</span>
            <small class="truncate text-muted-foreground">{{ KINDS[p.kind].label }} · {{ subtitle(p) }}</small>
          </span>
        </button>
        <p v-if="profiles.length === 0" class="px-3 text-sm text-muted-foreground">Belum ada koneksi.</p>
      </nav>

      <Button variant="outline" @click="startAdd">+ Tambah koneksi</Button>
      <Button variant="ghost" size="sm" @click="onImport">Impor config openfortivpn…</Button>
      <div class="mt-auto flex items-center justify-between gap-3 rounded-md border px-3 py-2">
        <Label for="dark-mode">Mode gelap</Label>
        <Switch id="dark-mode" :model-value="isDark" @update:model-value="(v: boolean) => setDark(v)" />
      </div>
    </aside>

    <main class="flex min-h-0 flex-col gap-4 overflow-auto p-4">
      <!-- Bar status: semua koneksi yang aktif, dari tipe apa pun. -->
      <div class="flex flex-wrap items-center gap-2 text-sm">
        <span class="text-muted-foreground">Aktif:</span>
        <span v-if="active.length === 0" class="text-muted-foreground">tidak ada</span>
        <button
          v-for="p in active"
          :key="p.id"
          type="button"
          class="flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 hover:bg-accent"
          @click="select(p)"
        >
          <span class="size-2 rounded-full" :class="PHASE_DOT[phaseOf(p)]" />
          {{ p.name }}
        </button>
      </div>

      <!-- Pilih tipe koneksi baru. -->
      <Card v-if="!form" class="shrink-0">
        <CardHeader><CardTitle>Tambah koneksi</CardTitle></CardHeader>
        <CardContent class="grid gap-3 sm:grid-cols-3">
          <button
            v-for="(meta, kind) in KINDS"
            :key="kind"
            type="button"
            class="grid content-start gap-1 rounded-lg border p-4 text-left transition-colors hover:border-primary hover:bg-accent"
            @click="pickKind(kind)"
          >
            <span class="font-semibold">{{ meta.label }}</span>
            <span class="text-sm text-muted-foreground">{{ meta.desc }}</span>
          </button>
        </CardContent>
      </Card>

      <template v-else>
        <Card class="shrink-0">
          <CardContent class="flex flex-wrap items-center gap-3">
            <span class="size-2.5 shrink-0 rounded-full" :class="PHASE_DOT[phase]" />
            <span class="font-semibold">{{ PHASE_TEXT[phase] }}</span>
            <span class="min-w-0 flex-1 truncate text-sm text-muted-foreground">
              {{ current ? messageOf(current) : "Belum disimpan" }}
            </span>
            <Button :disabled="!canConnect || !!tsBusy" @click="onConnect">Connect</Button>
            <Button variant="outline" :disabled="!canDisconnect || !!tsBusy" @click="onDisconnect">Disconnect</Button>
          </CardContent>
        </Card>

        <Alert v-if="tsAuthUrl">
          <AlertDescription>
            Login di browser untuk melanjutkan:
            <a :href="tsAuthUrl" target="_blank" class="break-all underline">{{ tsAuthUrl }}</a>
          </AlertDescription>
        </Alert>

        <Card class="shrink-0">
          <CardHeader>
            <CardTitle class="flex items-center gap-2">
              {{ form.id ? form.name : `${KINDS[form.kind].label} baru` }}
              <Badge variant="secondary">{{ KINDS[form.kind].label }}</Badge>
              <Badge v-if="dirty && form.id" variant="outline">Belum disimpan</Badge>
            </CardTitle>
          </CardHeader>
          <CardContent>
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

              <div class="flex gap-2 border-t pt-4">
                <Button type="submit">Simpan</Button>
                <Button v-if="form.id" type="button" variant="ghost" class="ml-auto text-destructive" @click="onDelete">
                  Hapus koneksi
                </Button>
              </div>
            </form>
          </CardContent>
        </Card>
      </template>

      <Card class="shrink-0 overflow-hidden">
        <CardHeader>
          <CardTitle class="self-center">Log</CardTitle>
          <CardAction class="row-span-1 flex items-center gap-3 self-center">
            <div v-if="selectedId" class="flex items-center gap-2">
              <Switch id="only-this" v-model="onlyThis" />
              <Label for="only-this" class="text-sm font-normal">Hanya koneksi ini</Label>
            </div>
            <Button size="sm" variant="ghost" @click="logs = []">Bersihkan</Button>
          </CardAction>
        </CardHeader>
        <CardContent>
          <div ref="logEl" class="h-64 w-full overflow-auto rounded-md bg-zinc-950 p-3 font-mono text-xs leading-relaxed text-zinc-200">
            <p v-if="visibleLogs.length === 0" class="italic text-zinc-500">Belum ada log.</p>
            <div v-for="(l, i) in visibleLogs" :key="i" class="flex gap-2">
              <span class="shrink-0 text-zinc-500">{{ l.time }}</span>
              <span class="shrink-0 text-sky-400">[{{ logSource(l) }}]</span>
              <span class="min-w-0 whitespace-pre-wrap break-words" :class="logTextClass(l.line)">{{ l.line }}</span>
            </div>
          </div>
        </CardContent>
      </Card>
    </main>
  </div>
</template>
