<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { useStorage, useResizeObserver } from "@vueuse/core";
import {
  ArrowDown, ArrowUp, Brain, Check, ChevronRight, Circle, CircleCheck, CircleSlash, CircleX, Copy, FileText, FolderInput,
  FolderOpen, Globe, ListTodo, LoaderCircle, Pencil, Play, Plus, ScrollText, Search, ShieldAlert, Sparkles, Square,
  SquareTerminal, Trash2, Wrench,
} from "@lucide/vue";
import AgentOption from "@/components/AgentOption.vue";
import AgentMarkdown from "@/components/AgentMarkdown.vue";
import AgentToolDetail from "@/components/AgentToolDetail.vue";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Table, TableBody, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";
import type { AcpCommand, AcpEvent, AcpInfo, AcpOption, AcpPermissionOption, AcpPlanEntry, AcpToolCall } from "@/types";

const props = defineProps<{ query: string }>();
const emit = defineEmits<{ state: [running: boolean, busy: boolean] }>();

/** Satu bagian percakapan; `id` pesan dipakai untuk menyambung potongannya. */
type Entry =
  | { role: "user" | "agent" | "thought" | "system"; text: string; id?: string }
  | { role: "tool"; tool: AcpToolCall }
  | { role: "plan"; plan: AcpPlanEntry[] };

// Claude, Codex, dan Pi belum bisa ACP langsung; adapternya sesuai registry ACP (agentclientprotocol.com).
const PRESETS = [
  { name: "Claude", command: "npx -y @agentclientprotocol/claude-agent-acp" },
  { name: "Codex", command: "npx -y @agentclientprotocol/codex-acp" },
  { name: "Pi", command: "npx -y pi-acp" },
  { name: "OpenCode", command: "opencode acp" },
  { name: "Gemini CLI", command: "gemini --acp" },
];
const TOOL_ICONS: Record<string, typeof Wrench> = {
  read: FileText, edit: Pencil, delete: Trash2, move: FolderInput, search: Search, execute: SquareTerminal, think: Brain, fetch: Globe,
};

interface AgentProfile { id: string; name: string; command: string; cwd: string }
const profiles = useStorage<AgentProfile[]>("vanta-agent-profiles", PRESETS.map(p => ({...p, id:p.name, cwd:""})));
const editing = ref(false);
const profileName = ref("");
const selectedId = ref("");
const statusFilter = ref("all");
const shownProfiles = computed(() => {
  const q = props.query.trim().toLowerCase();
  return profiles.value.filter(
    (p) =>
      (statusFilter.value === "all" || (statusFilter.value === "running") === (running.value && selectedId.value === p.id)) &&
      `${p.name} ${p.command}`.toLowerCase().includes(q),
  );
});
function editProfile(profile?: AgentProfile) {
  selectedId.value = profile?.id ?? "";
  profileName.value = profile?.name ?? "";
  if (profile) { command.value=profile.command; cwd.value=profile.cwd; }
  editing.value = true;
}
function saveProfile() {
  const id = selectedId.value || crypto.randomUUID();
  profiles.value = [...profiles.value.filter(p=>p.id !== id), {id,name:profileName.value.trim(),command:command.value.trim(),cwd:cwd.value}];
  selectedId.value=id;
  editing.value=false;
}
async function launch(profile: AgentProfile) {
  selectedId.value=profile.id;
  command.value=profile.command;
  cwd.value=profile.cwd;
  await start();
}
const KEY = "vanta-agent";
const saved = (() => {
  try {
    return JSON.parse(localStorage.getItem(KEY) || "{}");
  } catch {
    return {};
  }
})();

const command = ref<string>(saved.command || "opencode acp");
const cwd = ref<string>(saved.cwd || "");
/** false = halaman pengaturan. */
const chat = ref(false);
const connecting = ref(false);
const running = ref(false);
/** Satu giliran sedang dikerjakan agent. */
const busy = ref(false);
const info = ref<AcpInfo | null>(null);
/** Pengaturan sesi dari agent, menurut urutannya. */
const options = ref<AcpOption[]>([]);
const selects = computed(() => options.value.filter((o) => o.type === "select" && o.options?.length));
/** Pengaturan sedang diganti. */
const changing = ref(false);
const preset = computed(() => PRESETS.find((p) => p.command === command.value.trim()));
const usesNpx = computed(() => /^npx\s/.test(command.value.trim()));
const error = ref("");
/**
 * Cermin isi kotak tulis, yang sengaja tanpa `:value`/`v-model`. Listener `input` di App (animasi
 * kucing) berjalan lebih dulu dan merender ulang komponen ini sebelum `draft` diperbarui, sehingga
 * ketikan pertama akan ditimpa nilai lama. Untuk mengubah isinya dari kode, pakai `setDraft`.
 */
const draft = ref("");
const entries = ref<Entry[]>([]);
const logs = ref<string[]>([]);
const showLogs = ref(false);
/** Agent bisa meminta beberapa izin sekaligus; semuanya harus dijawab, satu per satu. */
const requests = ref<{ requestId: number | string; tool: AcpToolCall; options: AcpPermissionOption[] }[]>([]);
const request = computed(() => requests.value[0]);
const copied = ref(-1);

const commands = ref<AcpCommand[]>([]);
/** Urutan perintah yang disorot di menu `/`. */
const active = ref(0);
/** Isi kotak tulis saat menu `/` ditutup dengan Esc; menu terbuka lagi begitu isinya berubah. */
const dismissed = ref("");
/** Perintah yang namanya memuat teks setelah `/`: yang sama persis, lalu yang berawalan sama, lalu sisanya. */
const matches = computed(() => {
  if (!running.value || !draft.value.startsWith("/") || draft.value === dismissed.value) return [];
  const query = draft.value.slice(1).toLowerCase();
  const rank = (c: AcpCommand) => {
    const name = c.name.toLowerCase();
    return name === query ? 0 : name.startsWith(query) ? 1 : name.includes(query) ? 2 : 3;
  };
  return commands.value.filter((c) => rank(c) < 3).sort((a, b) => rank(a) - rank(b));
});
/** Daftarnya bisa memendek selagi menu terbuka. */
const activeIndex = computed(() => Math.min(active.value, matches.value.length - 1));
/** Perintah berisian yang sudah dipilih, tetapi isiannya masih kosong. */
const awaiting = computed(() => commands.value.find((c) => c.input?.hint && draft.value.trimEnd() === `/${c.name}`));

const inputEl = ref<HTMLTextAreaElement | null>(null);
const body = ref<HTMLElement | null>(null);
const content = ref<HTMLElement | null>(null);
/** Ikuti isi terbaru, kecuali user sedang membaca bagian atas. */
const stick = ref(true);
/** Nomor agent yang sedang dipakai; kejadian dan jawaban milik nomor lain diabaikan. */
let run = 0;
let unlisten: (() => void) | null = null;
let unmounted = false;

const agentName = computed(() => info.value?.agent?.title || info.value?.agent?.name || command.value);

watch([command, cwd], () => {
  try {
    localStorage.setItem(KEY, JSON.stringify({ command: command.value, cwd: cwd.value }));
  } catch {
    // Penyimpanan tidak tersedia: hanya berlaku untuk sesi ini.
  }
});
watch([running, busy], ([r, b]) => emit("state", r, b));
watch(draft, (text) => {
  active.value = 0;
  if (text !== dismissed.value) dismissed.value = "";
});
watch(activeIndex, async (i) => {
  await nextTick();
  document.getElementById(`agent-command-${i}`)?.scrollIntoView({ block: "nearest" });
});
watch(error, (e) => e && (showLogs.value = true));
// Kotak tulis meninggi mengikuti isinya, sampai batas max-h.
watch(draft, async () => {
  await nextTick();
  const el = inputEl.value;
  if (!el) return;
  el.style.height = "auto";
  el.style.height = `${el.scrollHeight}px`;
});

function toBottom() {
  stick.value = true;
  body.value?.scrollTo({ top: body.value.scrollHeight });
}
function onScroll() {
  const el = body.value;
  // Tinggi 0 = menu lain sedang tampil.
  if (el?.clientHeight) stick.value = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
}
useResizeObserver([body, content], () => {
  if (stick.value && chat.value) toBottom();
});

const note = (text: string) => entries.value.push({ role: "system", text });

/** Sambung potongan teks agent yang datang berurutan, atau mulai bagian baru. */
function chunk(role: "agent" | "thought", text: string, id?: string) {
  if (!text) return;
  const last = entries.value[entries.value.length - 1];
  if (last?.role === role && last.id === id) last.text += text;
  else entries.value.push({ role, text, id });
}

/** Perbarui tool call, atau tambahkan bila belum ada. Field kosong berarti tidak berubah. */
function updateTool(change: AcpToolCall) {
  const fields = Object.fromEntries(Object.entries(change).filter(([k, v]) => v != null && k !== "sessionUpdate"));
  for (const entry of entries.value) {
    if (entry.role === "tool" && entry.tool.toolCallId === change.toolCallId) return Object.assign(entry.tool, fields);
  }
  entries.value.push({ role: "tool", tool: { ...fields, toolCallId: change.toolCallId } });
  return change;
}

/** Satu rencana per giliran; tiap pembaruan berisi daftar lengkapnya. */
function updatePlan(plan: AcpPlanEntry[]) {
  for (let i = entries.value.length - 1; i >= 0; i--) {
    const entry = entries.value[i];
    if (entry.role === "user") break;
    if (entry.role === "plan") return void (entry.plan = plan);
  }
  if (plan.length) entries.value.push({ role: "plan", plan });
}

const unfinished = (status?: string | null) => status !== "completed" && status !== "failed" && status !== "cancelled";

/** Giliran terhenti sebelum selesai: tidak ada lagi yang menunggu izin atau berjalan. */
function interrupt() {
  requests.value = [];
  for (const entry of entries.value) {
    if (entry.role === "tool" && unfinished(entry.tool.status)) entry.tool.status = "cancelled";
  }
}

function handle(e: AcpEvent) {
  if (e.run !== run) return;
  switch (e.kind) {
    case "log":
      logs.value.push(e.line);
      if (logs.value.length > 300) logs.value.shift();
      return;
    case "exit":
      // Selagi menyambung, kesalahannya sudah dilaporkan `start`.
      if (!running.value) return;
      running.value = busy.value = false;
      interrupt();
      note(t("Agent berhenti.", "Agent stopped."));
      return;
    case "permission": {
      // Statusnya tidak ikut: tool call bisa sudah lebih maju.
      const { status: _, ...tool } = e.params.toolCall;
      requests.value.push({ requestId: e.requestId, tool: { ...updateTool(tool) }, options: e.params.options ?? [] });
      return;
    }
  }
  const update = e.params?.update;
  switch (update?.sessionUpdate) {
    case "agent_message_chunk":
      return chunk("agent", update.content?.text ?? "", update.messageId);
    case "agent_thought_chunk":
      return chunk("thought", update.content?.text ?? "", update.messageId);
    case "tool_call":
    case "tool_call_update":
      return void updateTool(update);
    case "plan":
      return updatePlan(update.entries ?? []);
    case "available_commands_update":
      commands.value = update.availableCommands ?? [];
      return;
    case "config_option_update":
      options.value = update.configOptions ?? [];
      return;
  }
}

/** Cara lama memilih model, disamakan bentuknya. `id` kosong = `session/set_model`. */
function modelOption(models: AcpInfo["models"]): AcpOption[] {
  if (!models) return [];
  const list = models.availableModels.map(({ modelId, ...x }) => ({ ...x, value: modelId }));
  return [{ id: "", name: "Model", category: "model", type: "select", currentValue: models.currentModelId, options: list }];
}

async function changeOption(option: AcpOption, value: string) {
  const mine = run;
  changing.value = true;
  error.value = "";
  try {
    const list = await invoke<AcpOption[] | null>("acp_set_option", { id: option.id, value });
    if (mine !== run) return;
    // Agent membalas dengan seluruh daftar, karena pilihan lain bisa ikut berubah.
    options.value = list ?? options.value.map((o) => (o.id === option.id ? { ...o, currentValue: value } : o));
  } catch (e) {
    if (mine === run) error.value = String(e);
  } finally {
    if (mine === run) changing.value = false;
  }
}

async function start() {
  const mine = ++run;
  error.value = "";
  logs.value = [];
  // Dikosongkan sekarang, bukan setelah tersambung: agent bisa langsung mengirim pesan dan pengaturan.
  entries.value = [];
  options.value = [];
  commands.value = [];
  showLogs.value = changing.value = false;
  connecting.value = true;
  try {
    const result = await invoke<AcpInfo>("acp_start", { run: mine, command: command.value, cwd: cwd.value });
    if (mine !== run) return;
    info.value = result;
    if (!options.value.length) options.value = result.configOptions?.length ? result.configOptions : modelOption(result.models);
    stick.value = true;
    running.value = chat.value = true;
    await nextTick();
    inputEl.value?.focus();
  } catch (e) {
    if (mine === run) error.value = String(e);
  } finally {
    if (mine === run) connecting.value = false;
  }
}

/** Hentikan agent, juga selagi masih menyambung. */
async function stop() {
  run++;
  if (running.value) note(t("Agent dihentikan.", "Agent stopped."));
  connecting.value = running.value = busy.value = changing.value = false;
  interrupt();
  await invoke("acp_stop").catch(() => {});
}

function newChat() {
  chat.value = showLogs.value = false;
  // Kotak tulisnya ikut hilang, jadi cerminnya dikosongkan juga.
  draft.value = "";
  entries.value = [];
  error.value = "";
}

function stopNote(reason?: string) {
  switch (reason) {
    case undefined:
    case "end_turn":
      return "";
    case "cancelled":
      return t("Dibatalkan.", "Cancelled.");
    case "max_tokens":
      return t("Berhenti: batas token tercapai.", "Stopped: token limit reached.");
    case "max_turn_requests":
      return t("Berhenti: batas langkah per giliran tercapai.", "Stopped: step limit for this turn reached.");
    case "refusal":
      return t("Agent menolak melanjutkan.", "The agent refused to continue.");
    default:
      return reason;
  }
}

async function send() {
  const text = draft.value.trim();
  if (!text || busy.value || !running.value) return;
  const mine = run;
  setDraft("");
  error.value = "";
  entries.value.push({ role: "user", text });
  busy.value = true;
  toBottom();
  try {
    const result = await invoke<{ stopReason?: string } | null>("acp_prompt", { text });
    if (mine !== run) return;
    const reason = stopNote(result?.stopReason);
    if (reason) note(reason);
    if (result?.stopReason === "cancelled") interrupt();
  } catch (e) {
    if (mine === run) error.value = String(e);
  } finally {
    if (mine === run) busy.value = false;
  }
}

async function cancel() {
  interrupt();
  await invoke("acp_cancel").catch((e) => (error.value = String(e)));
}

async function answer(optionId: string | null) {
  const pending = requests.value.shift();
  if (!pending) return;
  await invoke("acp_permission", { requestId: pending.requestId, optionId }).catch((e) => (error.value = String(e)));
}

const isReject = (o: AcpPermissionOption) => o.kind.startsWith("reject");
/** Hanya "izinkan sekali" yang menonjol; izin permanen harus dipilih dengan sengaja. */
const optionClass = (o: AcpPermissionOption) => (isReject(o) ? "text-destructive hover:text-destructive" : "");

function askTitle(kind?: string | null) {
  switch (kind) {
    case "execute":
      return t("Izinkan menjalankan perintah ini?", "Allow this command to run?");
    case "edit":
      return t("Izinkan mengubah file ini?", "Allow this file to be changed?");
    case "delete":
      return t("Izinkan menghapus ini?", "Allow this to be deleted?");
    case "read":
      return t("Izinkan membaca ini?", "Allow this to be read?");
    case "fetch":
      return t("Izinkan mengakses jaringan?", "Allow network access?");
    default:
      return t("Izinkan tindakan ini?", "Allow this action?");
  }
}

function statusText(status?: string | null) {
  switch (status) {
    case "completed":
      return t("selesai", "done");
    case "failed":
      return t("gagal", "failed");
    case "cancelled":
      return t("dibatalkan", "cancelled");
    default:
      return t("berjalan", "running");
  }
}

async function copyText(text: string, i: number) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    return;
  }
  copied.value = i;
  setTimeout(() => copied.value === i && (copied.value = -1), 1500);
}

async function pickFolder() {
  const picked = await open({ title: t("Pilih folder kerja", "Choose the working folder"), multiple: false, directory: true, defaultPath: cwd.value || undefined });
  if (picked) cwd.value = picked;
}

/**
 * Hanya mengisi kotak tulis, tidak mengirim: ada perintah yang langsung berlaku tanpa konfirmasi
 * (mis. `/logout` di Codex). Baru terkirim dengan Enter berikutnya.
 */
function complete(command: AcpCommand) {
  const text = `/${command.name}`;
  setDraft(command.input ? `${text} ` : text);
  dismissed.value = draft.value;
}

/** Tombol untuk menu `/`; true = sudah ditangani. */
function onMenuKey(event: KeyboardEvent) {
  const count = matches.value.length;
  if (!count || event.shiftKey || event.ctrlKey || event.altKey || event.metaKey) return false;
  const command = matches.value[activeIndex.value];
  switch (event.key) {
    case "ArrowDown":
      active.value = (activeIndex.value + 1) % count;
      return true;
    case "ArrowUp":
      active.value = (activeIndex.value - 1 + count) % count;
      return true;
    case "Escape":
      dismissed.value = draft.value;
      return true;
    case "Enter":
      // Namanya sudah diketik lengkap: kirim.
      if (draft.value === `/${command.name}`) return false;
      complete(command);
      return true;
    case "Tab":
      complete(command);
      return true;
  }
  return false;
}

function onKey(event: KeyboardEvent) {
  // isComposing: tombol untuk memilih kata di keyboard IME, bukan untuk kotak tulis.
  if (event.isComposing) return;
  if (onMenuKey(event)) return event.preventDefault();
  if (event.key !== "Enter" || event.shiftKey) return;
  event.preventDefault();
  send();
}

function customCommand() {
  if (preset.value) command.value = "";
  document.getElementById("a-command")?.focus();
}

function setDraft(text: string) {
  draft.value = text;
  if (inputEl.value) inputEl.value.value = text;
  inputEl.value?.focus();
}

onMounted(async () => {
  const off = await listen<AcpEvent>("acp-event", (e) => handle(e.payload));
  if (unmounted) off();
  else unlisten = off;
});
onUnmounted(() => {
  unmounted = true;
  unlisten?.();
});
</script>

<template>
  <div class="relative mx-4 mb-4 flex min-h-0 flex-1 flex-col overflow-hidden bg-background" :class="chat && 'rounded-xl border shadow-sm'">
    <!-- Status agent -->
    <div v-if="chat" class="flex h-12 shrink-0 items-center gap-2.5 border-b px-4">
      <span class="size-2 shrink-0 rounded-full" :class="[running ? 'bg-success' : 'bg-label', busy && 'animate-pulse']" />
      <Button variant="ghost" size="sm" @click="chat=false">{{ t("Profil","Profiles") }}</Button>
      <strong class="truncate text-sm">{{ agentName }}</strong>
      <span v-if="info?.agent?.version" class="shrink-0 text-xs text-muted-foreground">{{ info.agent.version }}</span>
      <span class="flex min-w-0 items-center gap-1.5 rounded-md bg-secondary px-2 py-0.5 text-xs text-secondary-foreground" :title="info?.cwd">
        <FolderOpen class="size-3.5 shrink-0" /><span class="truncate font-mono">{{ info?.cwd }}</span>
      </span>
      <div class="ml-auto flex shrink-0 gap-1.5">
        <Button
          v-if="logs.length"
          variant="ghost"
          size="icon-sm"
          :aria-pressed="showLogs"
          :class="showLogs ? 'bg-accent' : 'text-muted-foreground'"
          :aria-label="t('Log agent', 'Agent log')"
          :title="t('Log agent', 'Agent log')"
          @click="showLogs = !showLogs"
        >
          <ScrollText />
        </Button>
        <Button v-if="running" variant="outline" size="sm" @click="stop"><Square /> {{ t("Hentikan", "Stop") }}</Button>
        <Button v-else size="sm" @click="newChat"><Plus /> {{ t("Obrolan baru", "New chat") }}</Button>
      </div>
    </div>

    <!-- Ruang scrollbar di kedua sisi: percakapan tetap sejajar dengan kotak tulis. -->
    <div ref="body" class="min-h-0 flex-1 overflow-auto [scrollbar-width:thin]" :class="chat && '[scrollbar-gutter:stable_both-edges]'" @scroll.passive="onScroll">
      <div ref="content" class="flex min-h-full w-full flex-col gap-4" :class="chat ? 'mx-auto max-w-3xl px-6 py-6' : 'py-2'">
        <!-- Pengaturan -->
        <template v-if="!chat">
          <div class="flex items-center justify-between">
            <h1 class="text-2xl font-bold">Agent</h1>
            <Button v-if="!editing" :disabled="running || connecting" @click="editProfile()"><Plus />{{ t("Tambah profil","Add profile") }}</Button>
          </div>
          <template v-if="!editing">
            <Tabs v-model="statusFilter" class="self-start"><TabsList><TabsTrigger v-for="f in ['all','running','stopped']" :key="f" :value="f">{{ f==='all'?t("Semua","All"):f==='running'?t("Berjalan","Running"):t("Berhenti","Stopped") }}</TabsTrigger></TabsList></Tabs>
            <div class="overflow-hidden rounded-[15px] border bg-card">
              <Table>
                <TableHeader class="bg-muted">
                  <TableRow class="text-[10px] tracking-[1.2px] uppercase hover:bg-transparent [&>th]:font-bold [&>th]:text-label">
                    <TableHead class="pl-5">{{ t("Profil", "Profile") }}</TableHead>
                    <TableHead class="hidden md:table-cell">{{ t("Perintah", "Command") }}</TableHead>
                    <TableHead>Status</TableHead>
                    <TableHead class="pr-5 text-right">{{ t("Aksi", "Actions") }}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  <TableRow v-for="p in shownProfiles" :key="p.id">
                    <TableCell class="py-3 pl-5">
                      <div class="flex items-center gap-3">
                        <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-violet-400"><Sparkles class="size-4" /></span>
                        <span class="font-semibold">{{ p.name }}</span>
                      </div>
                    </TableCell>
                    <TableCell class="hidden max-w-80 truncate font-mono text-xs text-muted-foreground md:table-cell" :title="p.command">{{ p.command }}</TableCell>
                    <TableCell>
                      <span class="inline-flex items-center gap-1.5 text-xs" :class="running && selectedId===p.id ? 'text-success' : 'text-muted-foreground'">
                        <span class="size-1.5 rounded-full bg-current" />{{ running && selectedId===p.id ? t("Berjalan","Running") : t("Berhenti","Stopped") }}
                      </span>
                    </TableCell>
                    <TableCell class="pr-5">
                      <div class="flex justify-end gap-2">
                        <template v-if="running && selectedId===p.id">
                          <Button variant="outline" @click="stop"><Square />{{ t("Hentikan","Stop") }}</Button>
                          <Button @click="chat=true">{{ t("Buka","Open") }}</Button>
                        </template>
                        <template v-else>
                          <Button variant="outline" :disabled="running || connecting" @click="editProfile(p)"><Pencil />Edit</Button>
                          <Button :disabled="running || connecting" @click="launch(p)"><Play />{{ t("Mulai","Start") }}</Button>
                        </template>
                      </div>
                    </TableCell>
                  </TableRow>
                  <TableEmpty v-if="!shownProfiles.length" :colspan="4">{{ t("Tidak ada profil.", "No profiles.") }}</TableEmpty>
                </TableBody>
              </Table>
            </div>
          </template>
          <form v-else class="grid gap-5 rounded-xl border bg-card p-6 shadow-sm" @submit.prevent="saveProfile">
            <Field><FieldLabel for="profile-name">{{ t("Nama profil","Profile name") }}</FieldLabel><Input id="profile-name" v-model="profileName" required /></Field>
            <div class="grid grid-cols-3 gap-3">
              <button
                v-for="p in PRESETS"
                :key="p.command"
                type="button"
                :disabled="connecting"
                :aria-pressed="preset === p"
                :title="p.command"
                class="min-w-0 rounded-lg border p-3 text-left transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50"
                :class="preset === p ? 'border-ring bg-accent text-accent-foreground' : 'hover:bg-accent/50'"
                @click="command = p.command"
              >
                <span class="flex items-center justify-between text-sm font-bold">
                  {{ p.name }} <Check v-if="preset === p" class="size-4" />
                </span>
                <span class="mt-0.5 block truncate font-mono text-xs text-muted-foreground">{{ p.command.replace(/^npx -y (@[^/]+\/)?/, "") }}</span>
              </button>
              <button
                type="button"
                :disabled="connecting"
                :aria-pressed="!preset"
                class="min-w-0 rounded-lg border border-dashed p-3 text-left transition-colors outline-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50"
                :class="!preset ? 'border-ring bg-accent text-accent-foreground' : 'hover:bg-accent/50'"
                @click="customCommand"
              >
                <span class="flex items-center justify-between text-sm font-bold">
                  {{ t("Lainnya", "Other") }} <Check v-if="!preset" class="size-4" />
                </span>
                <span class="mt-0.5 block truncate text-xs text-muted-foreground">{{ t("tulis perintahnya", "type a command") }}</span>
              </button>
            </div>
            <Field>
              <FieldLabel for="a-command">{{ t("Perintah", "Command") }}</FieldLabel>
              <Input id="a-command" v-model="command" :disabled="connecting" class="font-mono text-sm" placeholder="opencode acp" spellcheck="false" />
              <FieldDescription>
                {{
                  usesNpx
                    ? t("Butuh Node.js 22+. Adapternya diunduh dari npm saat pertama kali dipakai, bisa beberapa menit.", "Needs Node.js 22+. The adapter is downloaded from npm on first use, which can take a few minutes.")
                    : t("Agent lain yang mendukung ACP juga bisa dipakai.", "Any other agent that supports ACP works too.")
                }}
              </FieldDescription>
            </Field>
            <Field>
              <FieldLabel for="a-cwd">{{ t("Folder kerja", "Working folder") }}</FieldLabel>
              <div class="flex gap-2">
                <Input id="a-cwd" v-model="cwd" :disabled="connecting" class="min-w-0 flex-1 font-mono text-sm" :placeholder="t('~ (folder home)', '~ (home folder)')" spellcheck="false" />
                <Button type="button" variant="outline" :disabled="connecting" @click="pickFolder">{{ t("Pilih…", "Browse…") }}</Button>
              </div>
            </Field>
            <div class="flex gap-2">
              <Button type="submit" class="flex-1" :disabled="connecting || !command.trim() || !profileName.trim()">
                <LoaderCircle v-if="connecting" class="animate-spin" /><Play v-else />
                {{ t("Simpan profil","Save profile") }}
              </Button>
              <Button type="button" variant="outline" @click="editing=false">{{ t("Batal", "Cancel") }}</Button>
            </div>
          </form>
        </template>

        <!-- Percakapan -->
        <template v-else>
          <div v-if="!entries.length" class="my-auto text-center">
            <h2 class="text-xl font-bold">{{ t("Apa yang mau dikerjakan?", "What would you like to do?") }}</h2>
            <div class="mt-4 flex flex-wrap justify-center gap-2">
              <button
                v-for="s in [t('Jelaskan isi folder ini', 'Explain this folder'), t('Cari bug di proyek ini', 'Find bugs in this project'), t('Ringkas perubahan git terakhir', 'Summarize the latest git changes')]"
                :key="s"
                type="button"
                class="rounded-full border bg-card px-3.5 py-1.5 text-sm text-muted-foreground transition-colors hover:bg-accent hover:text-accent-foreground"
                @click="setDraft(s)"
              >
                {{ s }}
              </button>
            </div>
          </div>

          <template v-for="(entry, i) in entries" :key="i">
            <div v-if="entry.role === 'user'" class="max-w-[85%] self-end rounded-2xl rounded-br-md bg-accent px-4 py-2.5 text-sm break-words whitespace-pre-wrap text-accent-foreground">{{ entry.text }}</div>

            <div v-else-if="entry.role === 'agent'" class="group">
              <AgentMarkdown :text="entry.text" />
              <button
                type="button"
                class="mt-1.5 flex items-center gap-1.5 rounded-md text-xs text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100 hover:text-foreground focus-visible:opacity-100"
                @click="copyText(entry.text, i)"
              >
                <component :is="copied === i ? Check : Copy" class="size-3.5" />
                {{ copied === i ? t("Tersalin", "Copied") : t("Salin", "Copy") }}
              </button>
            </div>

            <details v-else-if="entry.role === 'thought'" class="group text-sm text-muted-foreground">
              <summary class="flex w-fit cursor-pointer list-none items-center gap-2 hover:text-foreground [&::-webkit-details-marker]:hidden">
                <Brain class="size-4" :class="busy && i === entries.length - 1 && 'animate-pulse'" />
                {{ busy && i === entries.length - 1 ? t("Sedang berpikir…", "Thinking…") : t("Pikiran agent", "Agent's thoughts") }}
                <ChevronRight class="size-3.5 transition-transform group-open:rotate-90" />
              </summary>
              <div class="mt-2 ml-2 border-l-2 pl-4 break-words whitespace-pre-wrap">{{ entry.text }}</div>
            </details>

            <details v-else-if="entry.role === 'tool'" class="group rounded-lg border bg-card">
              <summary class="flex cursor-pointer list-none items-center gap-2.5 px-3 py-2 [&::-webkit-details-marker]:hidden">
                <component :is="TOOL_ICONS[entry.tool.kind ?? ''] ?? Wrench" class="size-4 shrink-0 text-muted-foreground" />
                <span class="min-w-0 flex-1 truncate font-mono text-xs">{{ entry.tool.title || entry.tool.name || t("Alat", "Tool") }}</span>
                <span class="flex shrink-0 items-center gap-1.5 text-xs text-muted-foreground">
                  {{ statusText(entry.tool.status) }}
                  <CircleCheck v-if="entry.tool.status === 'completed'" class="size-4 text-success" />
                  <CircleX v-else-if="entry.tool.status === 'failed'" class="size-4 text-destructive" />
                  <CircleSlash v-else-if="entry.tool.status === 'cancelled'" class="size-4" />
                  <LoaderCircle v-else class="size-4 animate-spin text-warning" />
                </span>
                <ChevronRight class="size-3.5 shrink-0 text-muted-foreground transition-transform group-open:rotate-90" />
              </summary>
              <AgentToolDetail :tool="entry.tool" class="border-t p-3" />
            </details>

            <div v-else-if="entry.role === 'plan'" v-show="entry.plan.length" class="rounded-lg border bg-card p-3.5">
              <div class="flex items-center gap-2 text-xs font-semibold text-muted-foreground">
                <ListTodo class="size-4" /> {{ t("Rencana", "Plan") }}
                <span class="ml-auto font-normal">{{ entry.plan.filter((x) => x.status === "completed").length }}/{{ entry.plan.length }}</span>
              </div>
              <ul class="mt-2.5 grid gap-1.5 text-sm">
                <li v-for="(step, j) in entry.plan" :key="j" class="flex gap-2" :class="step.status === 'completed' && 'text-muted-foreground line-through'">
                  <CircleCheck v-if="step.status === 'completed'" class="mt-0.5 size-4 shrink-0 text-success" />
                  <ChevronRight v-else-if="step.status === 'in_progress'" class="mt-0.5 size-4 shrink-0 text-warning" />
                  <Circle v-else class="mt-0.5 size-4 shrink-0 text-label" />
                  <span class="min-w-0 break-words">{{ step.content }}</span>
                </li>
              </ul>
            </div>

            <div v-else class="flex items-center gap-3 text-xs text-muted-foreground before:h-px before:flex-1 before:bg-border after:h-px after:flex-1 after:bg-border">{{ entry.text }}</div>
          </template>

          <div v-if="busy && !request" class="flex items-center gap-2 text-sm text-muted-foreground" role="status">
            <LoaderCircle class="size-4 animate-spin" /> {{ t("Agent sedang bekerja…", "The agent is working…") }}
          </div>
        </template>

        <p v-if="error" role="alert" class="rounded-lg border border-destructive/40 bg-destructive/10 px-3.5 py-2.5 text-sm break-words whitespace-pre-wrap text-destructive">{{ error }}</p>
        <div v-if="showLogs && logs.length" class="grid gap-1.5 text-xs text-muted-foreground">
          <span class="font-semibold">{{ t("Log agent", "Agent log") }}</span>
          <pre class="max-h-48 overflow-auto rounded-lg border bg-muted p-3 font-mono break-words whitespace-pre-wrap">{{ logs.join("\n") }}</pre>
        </div>
      </div>
    </div>

    <!-- Izin dan kotak tulis: selalu terlihat, di mana pun posisi scroll. -->
    <div v-if="chat" class="relative mx-auto flex w-full max-w-3xl shrink-0 flex-col gap-3 px-6 pb-4">
      <Button
        v-if="!stick"
        variant="outline"
        size="icon-sm"
        class="absolute -top-11 left-1/2 -translate-x-1/2 rounded-full bg-card shadow-md dark:bg-card"
        :aria-label="t('Ke pesan terbaru', 'Jump to latest')"
        :title="t('Ke pesan terbaru', 'Jump to latest')"
        @click="toBottom"
      >
        <ArrowDown />
      </Button>

      <div v-if="request" role="alert" class="max-h-[50vh] overflow-auto rounded-xl border border-warning/50 bg-card p-4 shadow-md">
        <div class="flex items-center gap-2 text-sm font-bold">
          <ShieldAlert class="size-4 shrink-0 text-warning" /> {{ askTitle(request.tool.kind) }}
          <span v-if="requests.length > 1" class="ml-auto shrink-0 text-xs font-normal text-muted-foreground">
            {{ t(`${requests.length - 1} lagi menunggu`, `${requests.length - 1} more waiting`) }}
          </span>
        </div>
        <p v-if="request.tool.title" class="mt-1 font-mono text-xs break-all text-muted-foreground">{{ request.tool.title }}</p>
        <AgentToolDetail :tool="request.tool" class="mt-3" />
        <div class="mt-3 flex flex-wrap gap-2">
          <Button
            v-for="o in request.options"
            :key="o.optionId"
            size="sm"
            :variant="o.kind === 'allow_once' ? 'default' : 'outline'"
            :class="optionClass(o)"
            @click="answer(o.optionId)"
          >
            {{ o.name }}
          </Button>
          <!-- Hanya bila agent tidak menyediakan pilihan menolak sendiri. -->
          <Button v-if="!request.options.some(isReject)" size="sm" variant="outline" class="text-destructive hover:text-destructive" @click="answer(null)">
            {{ t("Tolak", "Reject") }}
          </Button>
        </div>
      </div>

      <div class="relative rounded-2xl border border-input bg-card p-2 shadow-sm transition-shadow focus-within:border-ring focus-within:ring-3 focus-within:ring-ring/30" :class="!running && 'opacity-60'">
        <!-- Menu perintah `/`. mousedown.prevent: fokus tetap di kotak tulis. -->
        <ul
          v-if="matches.length"
          id="agent-commands"
          role="listbox"
          :aria-label="t('Perintah agent', 'Agent commands')"
          class="absolute inset-x-0 bottom-full z-10 mb-2 max-h-72 overflow-auto rounded-xl border bg-popover p-1 text-popover-foreground shadow-md [scrollbar-width:thin]"
          @mousedown.prevent
        >
          <!-- mousemove, bukan mouseenter: menggulir dengan tombol panah tidak memindahkan sorotan ke kursor. -->
          <li
            v-for="(c, i) in matches"
            :id="`agent-command-${i}`"
            :key="c.name"
            role="option"
            :aria-selected="i === activeIndex"
            :title="c.description"
            class="flex cursor-pointer items-baseline gap-2 rounded-md px-2.5 py-1.5 text-sm"
            :class="i === activeIndex && 'bg-accent text-accent-foreground'"
            @mousemove="active = i"
            @click="complete(c)"
          >
            <span class="max-w-[50%] shrink-0 truncate font-mono text-xs font-semibold">/{{ c.name }}</span>
            <span v-if="c.input?.hint" class="max-w-[25%] shrink-0 truncate font-mono text-xs text-label">{{ c.input.hint }}</span>
            <span class="min-w-0 flex-1 truncate text-xs text-muted-foreground">{{ c.description }}</span>
          </li>
        </ul>
        <textarea
          ref="inputEl"
          role="combobox"
          aria-autocomplete="list"
          aria-controls="agent-commands"
          :aria-expanded="matches.length > 0"
          :aria-activedescendant="matches.length ? `agent-command-${activeIndex}` : undefined"
          :disabled="!running"
          :placeholder="running ? (commands.length ? t('Tulis pesan, atau / untuk perintah…', 'Write a message, or / for commands…') : t('Tulis pesan untuk agent…', 'Message the agent…')) : t('Agent tidak berjalan. Mulai obrolan baru.', 'The agent is not running. Start a new chat.')"
          :aria-label="t('Pesan untuk agent', 'Message for the agent')"
          rows="1"
          class="block max-h-48 w-full resize-none bg-transparent px-2 py-1.5 text-sm leading-relaxed outline-none placeholder:text-muted-foreground"
          @input="draft = ($event.target as HTMLTextAreaElement).value"
          @keydown="onKey"
        />
        <div class="flex items-end justify-between gap-2">
          <div class="flex min-w-0 flex-wrap items-center gap-0.5">
            <AgentOption v-for="o in selects" :key="o.id" :option="o" :disabled="!running || changing" @change="changeOption(o, $event)" />
          </div>
          <Button v-if="busy" size="icon-sm" variant="secondary" class="rounded-full" :aria-label="t('Batalkan giliran ini', 'Cancel this turn')" :title="t('Batalkan giliran ini', 'Cancel this turn')" @click="cancel">
            <Square class="size-3.5 fill-current" />
          </Button>
          <Button v-else size="icon-sm" class="rounded-full" :disabled="!running || !draft.trim()" :aria-label="t('Kirim', 'Send')" :title="t('Kirim', 'Send')" @click="send">
            <ArrowUp />
          </Button>
        </div>
      </div>
      <p class="-mt-1 truncate text-center text-[11px] text-label">
        {{
          matches.length
            ? t("↑↓ pilih · Enter atau Tab isi · Esc tutup", "↑↓ to select · Enter or Tab to fill in · Esc to close")
            : awaiting
              ? `/${awaiting.name} ${awaiting.input?.hint}`
              : t("Enter kirim · Shift+Enter baris baru", "Enter to send · Shift+Enter for a new line")
        }}
      </p>
    </div>
  </div>
</template>
