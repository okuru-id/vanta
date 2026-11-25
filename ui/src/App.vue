<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Toaster } from "@/components/ui/sonner";
import PasswordInput from "@/components/PasswordInput.vue";
import { isDark, setDark } from "@/lib/theme";
import { toast } from "vue-sonner";
import {
  NumberField,
  NumberFieldContent,
  NumberFieldDecrement,
  NumberFieldIncrement,
  NumberFieldInput,
} from "@/components/ui/number-field";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Alert, AlertDescription } from "@/components/ui/alert";

type Phase = "disconnected" | "connecting" | "connected" | "reconnecting" | "disconnecting" | "error";

interface Snapshot {
  phase: Phase;
  message: string;
  profile: string;
}

interface Profile {
  id: string;
  name: string;
  host: string;
  port: number;
  username: string;
  trusted_certs: string[];
  set_routes: boolean;
  set_dns: boolean;
  pppd_use_peerdns: boolean;
  auto_reconnect: boolean;
  exit_node: boolean;
  ssh_exit: boolean;
  ssh_host: string;
  ssh_user: string;
  ssh_port: number;
}

type SshPhase = "stopped" | "starting" | "running" | "stopping" | "error";

interface SshSnapshot {
  phase: SshPhase;
  message: string;
  profile: string;
}

const SSH_LABEL: Record<SshPhase, string> = {
  stopped: "Berhenti",
  starting: "Menghubungkan",
  running: "Aktif",
  stopping: "Menghentikan",
  error: "Gagal",
};

const SSH_DOT: Record<SshPhase, string> = {
  stopped: "bg-muted-foreground",
  starting: "bg-warning",
  running: "bg-success",
  stopping: "bg-warning",
  error: "bg-destructive",
};

interface Imported {
  profile: Profile;
  password: string | null;
  warnings: string[];
}

const PHASE_TEXT: Record<Phase, string> = {
  disconnected: "Terputus",
  connecting: "Menghubungkan",
  connected: "Terhubung",
  reconnecting: "Menghubungkan ulang",
  disconnecting: "Memutuskan",
  error: "Gagal",
};

const DOT_CLASS: Record<Phase, string> = {
  disconnected: "bg-muted-foreground",
  connecting: "bg-warning",
  reconnecting: "bg-warning",
  disconnecting: "bg-warning",
  connected: "bg-success",
  error: "bg-destructive",
};

interface TailConfig {
  login_server: string;
  hostname: string;
  exit_node: string;
  exit_node_allow_lan: boolean;
  accept_routes: boolean;
  accept_dns: boolean;
}

interface TailStatus {
  installed: boolean;
  state: string;
  ips: string[];
  dns_name: string;
  current_exit: string;
  exit_nodes: { name: string; ip: string; online: boolean }[];
  error: string;
}

interface TailAccount {
  id: string;
  nickname: string;
  tailnet: string;
  account: string;
  selected: boolean;
}

const TS_LABEL: Record<string, string> = {
  Running: "Terhubung",
  Stopped: "Terputus",
  NeedsLogin: "Perlu login",
  NeedsMachineAuth: "Menunggu persetujuan admin",
  Starting: "Memulai",
  NoState: "Belum siap",
};

const LOG_LIMIT = 500;

interface LogEntry {
  time: string;
  source: "vpn" | "ssh" | "ts";
  text: string;
}

function emptyProfile(): Profile {
  return {
    id: "",
    name: "",
    host: "",
    port: 443,
    username: "",
    trusted_certs: [],
    set_routes: true,
    set_dns: true,
    pppd_use_peerdns: false,
    auto_reconnect: true,
    exit_node: false,
    ssh_exit: false,
    ssh_host: "",
    ssh_user: "",
    ssh_port: 22,
  };
}

const profiles = ref<Profile[]>([]);
const selectedId = ref("");
const phase = ref<Phase>("disconnected");
const statusMsg = ref("");
const logLines = ref<LogEntry[]>([]);
const logEl = ref<HTMLElement | null>(null);

function pushLog(source: LogEntry["source"], text: string) {
  logLines.value = [...logLines.value.slice(-(LOG_LIMIT - 1)), { time: new Date().toLocaleTimeString(), source, text }];
}

// Pewarnaan berdasarkan level pada teks log dari openfortivpn atau sshuttle/ssh.
function logTextClass(text: string): string {
  if (/^ERROR[ :]/i.test(text) || /fatal|permission denied|host key verification failed|connection refused|could not resolve|timed out/i.test(text)) {
    return "text-red-400";
  }
  if (/^WARN[ :]/i.test(text)) {
    return "text-amber-400";
  }
  return "";
}
const notice = ref<{ text: string; error: boolean } | null>(null);
const password = ref("");
const sshPassword = ref("");
// Berubah setiap form dimuat ulang; membuat ulang field password (ikon mata kembali tertutup).
const formKey = ref(0);
const form = reactive<Profile>(emptyProfile());
const tailForm = ref<TailConfig>({
  login_server: "https://controlplane.tailscale.com",
  hostname: "",
  exit_node: "",
  exit_node_allow_lan: false,
  accept_routes: false,
  accept_dns: true,
});

// Textarea berisi satu fingerprint per baris.
const trustedText = computed({
  get: () => form.trusted_certs.join("\n"),
  set: (v: string) => {
    form.trusted_certs = v.split("\n").map((s) => s.trim()).filter(Boolean);
  },
});

const canConnect = computed(() => phase.value === "disconnected" || phase.value === "error");
const sshStatus = ref<SshSnapshot>({ phase: "stopped", message: "", profile: "" });
const sshRunning = computed(() => ["starting", "running", "stopping"].includes(sshStatus.value.phase));

async function onSshStart() {
  notice.value = null;
  try {
    const saved = await save();
    const pw = sshPassword.value;
    sshPassword.value = "";
    await invoke("ssh_start", { id: saved.id, password: pw || null, remember: true });
    await fill(saved);
  } catch (err) {
    showError(err);
  }
}

function onSshStop() {
  invoke("ssh_stop");
}

const tsAuthKey = ref("");
const tsStatus = ref<TailStatus | null>(null);
const tsBusy = ref(false);
const tsAuthUrl = ref("");
const tsDot = computed(() => {
  const st = tsStatus.value?.state;
  if (st === "Running") return "bg-success";
  if (tsBusy.value || st === "Starting") return "bg-warning";
  if (tsStatus.value?.error) return "bg-destructive";
  return "bg-muted-foreground";
});

const tsSummary = computed(() => {
  const st = tsStatus.value;
  if (!st) return "";
  if (st.error) return st.error;
  const exit = st.current_exit ? "exit: " + st.current_exit : "";
  return [st.dns_name, st.ips[0], exit].filter(Boolean).join(" · ");
});

const tsAccounts = ref<TailAccount[]>([]);

async function tsRefresh() {
  tsStatus.value = await invoke<TailStatus>("ts_status");
  tsAccounts.value = await invoke<TailAccount[]>("ts_accounts");
}

async function tsRun(cmd: string, args: Record<string, unknown> = {}, ok?: string) {
  notice.value = null;
  tsAuthUrl.value = "";
  tsBusy.value = true;
  try {
    await invoke(cmd, args);
    if (ok) toast.success(ok);
  } catch (err) {
    showError(err);
  } finally {
    tsBusy.value = false;
    tsAuthUrl.value = "";
    await tsRefresh();
  }
}

function onTsSwitch(a: TailAccount) {
  if (a.selected || tsBusy.value) return;
  tsRun("ts_switch", { id: a.id }, `Pindah ke ${a.nickname || a.account}`);
}

async function onTsAddAccount() {
  try {
    await tsSave();
  } catch (err) {
    return showError(err);
  }
  tsRun("ts_add_account", {}, "Akun ditambahkan");
}

async function tsSave() {
  await invoke("ts_save_config", { config: { ...tailForm.value }, authKey: tsAuthKey.value || null });
}

async function onTsSave() {
  try {
    await tsSave();
    toast.success("Config Tailscale tersimpan");
  } catch (err) {
    showError(err);
  }
}

async function onTsUp() {
  try {
    await tsSave();
  } catch (err) {
    return showError(err);
  }
  tsRun("ts_up", {}, "Tailscale terhubung");
}

function onTsDown() {
  tsRun("ts_down");
}

const canDisconnect = computed(() => ["connecting", "connected", "reconnecting"].includes(phase.value));

function showError(err: unknown) {
  notice.value = { text: String(err), error: true };
}

async function reload() {
  profiles.value = await invoke<Profile[]>("list_profiles");
}

// Tanpa pw/sshPw: password diambil dari keyring (tetap tersamar, bisa dilihat dengan ikon mata).
async function fill(p: Profile, pw?: string, sshPw?: string) {
  formKey.value++;
  Object.assign(form, p);
  const saved = p.id
    ? await invoke<{ vpn: string | null; ssh: string | null }>("saved_passwords", { id: p.id })
    : { vpn: null, ssh: null };
  password.value = pw ?? saved.vpn ?? "";
  sshPassword.value = sshPw ?? saved.ssh ?? "";
}

async function select(p: Profile) {
  selectedId.value = p.id;
  notice.value = null;
  await fill(p);
}

function newProfile() {
  selectedId.value = "";
  notice.value = null;
  fill(emptyProfile());
}

async function save(): Promise<Profile> {
  const profile: Profile = {
    ...form,
    name: form.name.trim(),
    host: form.host.trim(),
    username: form.username.trim(),
    trusted_certs: form.trusted_certs.map((s) => s.trim()).filter(Boolean),
  };
  const saved = await invoke<Profile>("save_profile", {
    profile,
    password: password.value || null,
    sshPassword: sshPassword.value || null,
  });
  selectedId.value = saved.id;
  await reload();
  return saved;
}

async function onSave() {
  try {
    // Password tetap di field setelah disimpan (tersamar, bisa dilihat dengan ikon mata).
    const pw = password.value;
    const sshPw = sshPassword.value;
    const saved = await save();
    await fill(saved, pw, sshPw);
    notice.value = null;
    toast.success("Profil tersimpan", { description: saved.name || saved.host });
  } catch (err) {
    showError(err);
    toast.error("Gagal menyimpan profil", { description: String(err) });
    await reload();
  }
}

async function onConnect() {
  notice.value = null;
  try {
    const saved = await save();
    const pw = password.value;
    password.value = "";
    await invoke("connect", { id: saved.id, password: pw || null, remember: true });
    await fill(saved);
  } catch (err) {
    showError(err);
  }
}

function onDisconnect() {
  invoke("disconnect");
}

async function onDelete() {
  if (!form.id || !confirm("Hapus profil ini beserta password di keyring?")) return;
  await invoke("delete_profile", { id: form.id });
  await reload();
  const next = profiles.value[0];
  selectedId.value = next?.id ?? "";
  await fill(next ?? emptyProfile());
}

async function onImport() {
  try {
    const path = await open({
      title: "Pilih config openfortivpn",
      defaultPath: "/etc/openfortivpn/",
      multiple: false,
      directory: false,
    });
    if (!path) return;
    const r = await invoke<Imported>("import_config", { path });
    selectedId.value = "";
    await fill(r.profile, r.password ?? "");
    notice.value = {
      text: ["Config terbaca. Periksa isian lalu klik Simpan.", ...r.warnings].join("\n• "),
      error: false,
    };
  } catch (err) {
    showError(err);
  }
}

const dotClass = computed(() => DOT_CLASS[phase.value]);

watch(logLines, async () => {
  await nextTick();
  if (logEl.value) logEl.value.scrollTop = logEl.value.scrollHeight;
});

onMounted(async () => {
  const status = await invoke<Snapshot>("status");
  phase.value = status.phase;
  statusMsg.value = status.message;

  sshStatus.value = await invoke<SshSnapshot>("ssh_status");
  await listen<SshSnapshot>("ssh-status", (e) => {
    sshStatus.value = e.payload;
    if (e.payload.phase === "error") notice.value = { text: e.payload.message, error: true };
  });

  await listen<Snapshot>("vpn-status", (e) => {
    phase.value = e.payload.phase;
    statusMsg.value = e.payload.message;
    if (e.payload.phase === "error") notice.value = { text: e.payload.message, error: true };
  });
  await listen<string>("ssh-log", (e) => pushLog("ssh", e.payload));
  await listen<string>("vpn-log", (e) => pushLog("vpn", e.payload));
  await listen<string>("ts-log", (e) => pushLog("ts", e.payload));
  await listen<string>("ts-auth-url", (e) => (tsAuthUrl.value = e.payload));
  const tsCfg = await invoke<{ config: TailConfig; auth_key: string | null }>("ts_get_config");
  tailForm.value = tsCfg.config;
  tsAuthKey.value = tsCfg.auth_key ?? "";
  await tsRefresh();
  setInterval(tsRefresh, 5000);

  await reload();
  if (profiles.value[0]) await select(profiles.value[0]);
  else newProfile();
});
</script>

<template>
  <Toaster />
  <div class="grid h-screen grid-cols-[240px_1fr] overflow-hidden">
    <aside class="flex flex-col gap-3 overflow-auto border-r bg-card p-4">
      <h1 class="text-lg font-semibold">OpenFortie</h1>

      <nav class="flex flex-col gap-1">
        <button
          v-for="p in profiles"
          :key="p.id"
          type="button"
          class="flex flex-col items-start gap-0.5 rounded-md px-3 py-2 text-left transition-colors hover:bg-accent"
          :class="p.id === selectedId ? 'bg-primary text-primary-foreground hover:bg-primary/90' : ''"
          @click="select(p)"
        >
          <span class="w-full truncate font-medium">{{ p.name || p.host }}</span>
          <small class="w-full truncate opacity-70">{{ p.host }}:{{ p.port }}</small>
        </button>
      </nav>

      <Button variant="outline" @click="newProfile">+ Profil baru</Button>
      <div class="mt-auto flex items-center justify-between gap-3 rounded-md border px-3 py-2">
        <Label for="dark-mode">Mode gelap</Label>
        <Switch id="dark-mode" :model-value="isDark" @update:model-value="(v: boolean) => setDark(v)" />
      </div>
      <Button variant="outline" @click="onImport">Impor config openfortivpn…</Button>
    </aside>

    <main class="flex min-h-0 flex-col gap-4 overflow-auto p-4">
      <Alert v-if="notice" :variant="notice.error ? 'destructive' : 'default'">
        <AlertDescription class="whitespace-pre-line">{{ notice.text }}</AlertDescription>
      </Alert>

      <Tabs default-value="vpn" class="flex flex-col gap-4">
        <TabsList>
          <TabsTrigger value="vpn">VPN</TabsTrigger>
          <TabsTrigger value="ssh">sshuttle</TabsTrigger>
          <TabsTrigger value="ts">Tailscale</TabsTrigger>
        </TabsList>

        <TabsContent value="vpn" class="flex flex-col gap-4">
          <Card class="shrink-0">
            <CardContent class="flex flex-wrap items-center gap-3">
              <span class="size-2.5 shrink-0 rounded-full" :class="dotClass" />
              <span class="font-semibold">{{ PHASE_TEXT[phase] }}</span>
              <span class="min-w-0 flex-1 truncate text-sm text-muted-foreground">{{ statusMsg }}</span>
              <Button :disabled="!canConnect" @click="onConnect">Connect</Button>
              <Button variant="outline" :disabled="!canDisconnect" @click="onDisconnect">Disconnect</Button>
            </CardContent>
          </Card>

          <Card class="shrink-0">
            <CardHeader>
              <CardTitle>{{ selectedId ? "Edit profil" : "Profil baru" }}</CardTitle>
            </CardHeader>
            <CardContent>
              <form class="grid gap-5" autocomplete="off" @submit.prevent="onSave">
                <div class="grid gap-4 sm:grid-cols-2">
                  <div class="grid gap-1.5">
                    <Label for="name">Nama profil</Label>
                    <Input id="name" v-model="form.name" placeholder="Kantor" />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="username">Username</Label>
                    <Input id="username" v-model="form.username" required spellcheck="false" />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="host">Host</Label>
                    <Input id="host" v-model="form.host" required placeholder="vpn.example.com" spellcheck="false" />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="port">Port</Label>
                    <NumberField
                      id="port"
                      v-model="form.port"
                      :min="1"
                      :max="65535"
                      locale="en-US"
                      :format-options="{ useGrouping: false, maximumFractionDigits: 0 }"
                    >
                      <NumberFieldContent>
                        <NumberFieldDecrement />
                        <NumberFieldInput />
                        <NumberFieldIncrement />
                      </NumberFieldContent>
                    </NumberField>
                  </div>
                  <div class="grid gap-1.5 sm:col-span-2">
                    <Label for="password">Password</Label>
                    <PasswordInput
                      :key="formKey"
                      id="password"
                      v-model="password"
                    />
                  </div>
                  <div class="grid gap-1.5 sm:col-span-2">
                    <Label for="trusted">Trusted cert (SHA256, satu per baris)</Label>
                    <Textarea id="trusted" v-model="trustedText" rows="2" spellcheck="false" />
                  </div>
                </div>

                <div class="grid gap-3 sm:grid-cols-2">
                  <div class="flex items-center justify-between gap-3">
                    <Label for="auto">Reconnect otomatis</Label>
                    <Switch id="auto" v-model="form.auto_reconnect" />
                  </div>
                  <div class="flex items-center justify-between gap-3">
                    <Label for="routes">set-routes</Label>
                    <Switch id="routes" v-model="form.set_routes" />
                  </div>
                  <div class="flex items-center justify-between gap-3">
                    <Label for="dns">set-dns</Label>
                    <Switch id="dns" v-model="form.set_dns" />
                  </div>
                  <div class="flex items-center justify-between gap-3">
                    <Label for="peerdns">pppd-use-peerdns</Label>
                    <Switch id="peerdns" v-model="form.pppd_use_peerdns" />
                  </div>
                  <div class="flex items-center justify-between gap-3 sm:col-span-2">
                    <div class="grid gap-0.5">
                      <Label for="exit">Exit node (semua trafik lewat VPN)</Label>
                      <p class="text-xs text-muted-foreground">
                        Laptop memakai IP server. Server harus mengizinkan forwarding ke internet.
                      </p>
                    </div>
                    <Switch id="exit" v-model="form.exit_node" />
                  </div>
                </div>

                <div class="flex gap-2">
                  <Button type="submit">Simpan</Button>
                  <Button v-if="form.id" type="button" variant="destructive" @click="onDelete">Hapus</Button>
                </div>
              </form>
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="ssh" class="flex flex-col gap-4">
          <Card class="shrink-0">
            <CardContent class="flex flex-wrap items-center gap-3">
              <span class="size-2.5 shrink-0 rounded-full" :class="SSH_DOT[sshStatus.phase]" />
              <span class="font-semibold">Exit SSH: {{ SSH_LABEL[sshStatus.phase] }}</span>
              <span class="min-w-0 flex-1 truncate text-sm text-muted-foreground">{{ sshStatus.message }}</span>
              <Button :disabled="sshRunning" @click="onSshStart">Connect SSH</Button>
              <Button variant="outline" :disabled="!sshRunning" @click="onSshStop">Disconnect SSH</Button>
            </CardContent>
          </Card>

          <Card class="shrink-0">
            <CardHeader>
              <CardTitle>Exit lewat SSH (sshuttle)</CardTitle>
            </CardHeader>
            <CardContent>
              <form class="grid gap-5" autocomplete="off" @submit.prevent="onSave">
                <div class="flex items-center justify-between gap-3">
                  <Label for="ssh-exit">Gunakan server SSH sebagai exit node</Label>
                  <Switch id="ssh-exit" v-model="form.ssh_exit" />
                </div>
                <div v-if="form.ssh_exit" class="grid gap-4 sm:grid-cols-2">
                  <div class="grid gap-1.5">
                    <Label for="ssh-host">Host SSH</Label>
                    <Input id="ssh-host" v-model="form.ssh_host" placeholder="server.example.com" spellcheck="false" />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="ssh-user">User SSH</Label>
                    <Input id="ssh-user" v-model="form.ssh_user" spellcheck="false" />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="ssh-pass">Password SSH</Label>
                    <PasswordInput :key="formKey" id="ssh-pass" v-model="sshPassword" autocomplete="new-password" />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="ssh-port">Port SSH</Label>
                    <NumberField
                      id="ssh-port"
                      v-model="form.ssh_port"
                      :min="1"
                      :max="65535"
                      locale="en-US"
                      :format-options="{ useGrouping: false, maximumFractionDigits: 0 }"
                    >
                      <NumberFieldContent>
                        <NumberFieldDecrement />
                        <NumberFieldInput />
                        <NumberFieldIncrement />
                      </NumberFieldContent>
                    </NumberField>
                  </div>
                  <p class="text-xs text-muted-foreground sm:col-span-2">
                    Login memakai user dan password di atas. Kosongkan password untuk memakai key di ~/.ssh (id_ed25519, id_ecdsa, atau id_rsa tanpa passphrase). Trafik lokal (localhost dan LAN) tetap tidak lewat SSH.
                  </p>
                </div>

                <div class="flex gap-2">
                  <Button type="submit">Simpan</Button>
                  <Button v-if="form.id" type="button" variant="destructive" @click="onDelete">Hapus</Button>
                </div>
              </form>
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="ts" class="flex flex-col gap-4">
          <Card class="shrink-0">
            <CardContent class="flex flex-wrap items-center gap-3">
              <span class="size-2.5 shrink-0 rounded-full" :class="tsDot" />
              <span class="font-semibold">
                Tailscale: {{ tsBusy ? "Memproses" : TS_LABEL[tsStatus?.state ?? ""] ?? (tsStatus?.state || "-") }}
              </span>
              <span class="min-w-0 flex-1 truncate text-sm text-muted-foreground">
                {{ tsSummary }}
              </span>
              <Button :disabled="tsBusy || !tsStatus?.installed" @click="onTsUp">Connect</Button>
              <Button variant="outline" :disabled="tsBusy || tsStatus?.state !== 'Running'" @click="onTsDown">Disconnect</Button>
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
              <CardTitle class="self-center">Akun</CardTitle>
              <CardAction class="row-span-1 self-center">
                <Button size="sm" variant="outline" :disabled="tsBusy || !tsStatus?.installed" @click="onTsAddAccount">
                  + Tambah akun
                </Button>
              </CardAction>
            </CardHeader>
            <CardContent class="flex flex-col gap-1">
              <p v-if="tsAccounts.length === 0" class="text-sm text-muted-foreground">Belum ada akun. Klik Connect atau Tambah akun untuk login.</p>
              <button
                v-for="a in tsAccounts"
                :key="a.id"
                type="button"
                :disabled="tsBusy"
                class="flex items-center gap-3 rounded-md px-3 py-2 text-left transition-colors hover:bg-accent disabled:opacity-60"
                :class="a.selected ? 'bg-primary text-primary-foreground hover:bg-primary/90' : ''"
                @click="onTsSwitch(a)"
              >
                <span class="size-2 shrink-0 rounded-full" :class="a.selected ? 'bg-success' : 'bg-muted-foreground/40'" />
                <span class="min-w-0 flex-1 truncate font-medium">{{ a.account || a.nickname }}</span>
                <small class="truncate opacity-70">{{ a.tailnet || "tailnet belum diketahui" }}</small>
              </button>
              <p class="mt-1 text-xs text-muted-foreground">
                Klik akun untuk berpindah. Akun baru memakai login server di config.
              </p>
            </CardContent>
          </Card>

          <Card class="shrink-0">
            <CardHeader>
              <CardTitle>Config Tailscale</CardTitle>
            </CardHeader>
            <CardContent>
              <form class="grid gap-5" autocomplete="off" @submit.prevent="onTsSave">
                <div class="grid gap-4 sm:grid-cols-2">
                  <div class="grid gap-1.5">
                    <Label for="ts-server">Login server akun baru</Label>
                    <Input id="ts-server" v-model="tailForm.login_server" placeholder="https://controlplane.tailscale.com" spellcheck="false" />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="ts-host">Hostname (opsional)</Label>
                    <Input id="ts-host" v-model="tailForm.hostname" spellcheck="false" />
                  </div>
                  <div class="grid gap-1.5 sm:col-span-2">
                    <Label for="ts-key">Auth key (opsional)</Label>
                    <PasswordInput id="ts-key" v-model="tsAuthKey" autocomplete="new-password" />
                  </div>
                  <div class="grid gap-1.5 sm:col-span-2">
                    <Label for="ts-exit">Exit node</Label>
                    <select
                      id="ts-exit"
                      v-model="tailForm.exit_node"
                      class="h-9 rounded-md border border-input bg-transparent px-3 text-sm shadow-xs dark:bg-input/30"
                    >
                      <option value="">Tidak ada</option>
                      <option v-for="n in tsStatus?.exit_nodes ?? []" :key="n.ip" :value="n.ip">
                        {{ n.name }} ({{ n.ip }}){{ n.online ? "" : " · offline" }}
                      </option>
                      <option
                        v-if="tailForm.exit_node && !tsStatus?.exit_nodes.some((n) => n.ip === tailForm.exit_node)"
                        :value="tailForm.exit_node"
                      >
                        {{ tailForm.exit_node }}
                      </option>
                    </select>
                  </div>
                </div>

                <div class="grid gap-3 sm:grid-cols-2">
                  <div class="flex items-center justify-between gap-3">
                    <Label for="ts-routes">Terima subnet routes</Label>
                    <Switch id="ts-routes" v-model="tailForm.accept_routes" />
                  </div>
                  <div class="flex items-center justify-between gap-3">
                    <Label for="ts-dns">Pakai DNS Tailscale</Label>
                    <Switch id="ts-dns" v-model="tailForm.accept_dns" />
                  </div>
                  <div v-if="tailForm.exit_node" class="flex items-center justify-between gap-3">
                    <Label for="ts-lan">Izinkan akses LAN saat exit node</Label>
                    <Switch id="ts-lan" v-model="tailForm.exit_node_allow_lan" />
                  </div>
                </div>
                <p class="text-xs text-muted-foreground">
                  Belum login? Klik Connect, lalu login di browser yang terbuka. Perubahan config berlaku saat Connect.
                </p>

                <div class="flex gap-2">
                  <Button type="submit">Simpan</Button>
                </div>
              </form>
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>

      <Card class="shrink-0 overflow-hidden">
        <CardHeader>
          <CardTitle class="self-center">Log</CardTitle>
          <CardAction class="row-span-1 self-center">
            <Button size="sm" variant="ghost" @click="logLines = []">Bersihkan</Button>
          </CardAction>
        </CardHeader>
        <CardContent>
          <div
            ref="logEl"
            class="h-64 w-full overflow-auto rounded-md bg-zinc-950 p-3 font-mono text-xs leading-relaxed text-zinc-200"
          >
            <p v-if="logLines.length === 0" class="italic text-zinc-500">Belum ada log. Aktivitas VPN dan SSH akan tampil di sini.</p>
            <div v-for="(l, i) in logLines" :key="i" class="flex gap-2">
              <span class="shrink-0 text-zinc-500">{{ l.time }}</span>
              <span v-if="l.source === 'ssh'" class="shrink-0 text-sky-400">[ssh]</span>
              <span v-else-if="l.source === 'ts'" class="shrink-0 text-violet-400">[ts]</span>
              <span class="min-w-0 whitespace-pre-wrap break-words" :class="logTextClass(l.text)">{{ l.text }}</span>
            </div>
          </div>
        </CardContent>
      </Card>
    </main>
  </div>
</template>
