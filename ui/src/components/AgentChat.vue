<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { t } from "@/lib/i18n";
import type { AcpEvent, AcpPermissionOption } from "@/types";

/** Satu baris percakapan; `id` dipakai untuk menyambung chunk dan memperbarui tool call. */
interface Entry {
  role: "user" | "agent" | "thought" | "tool" | "system";
  text: string;
  id?: string;
  status?: string;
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
const running = ref(false);
const busy = ref(false);
const sessionId = ref("");
const error = ref("");
const inputEl = ref<HTMLTextAreaElement | null>(null);
/** Cermin isi textarea untuk status tombol kirim; textarea sendiri uncontrolled. */
const draft = ref("");
const entries = ref<Entry[]>([]);
const logs = ref<string[]>([]);
const request = ref<{ requestId: number; title: string; options: AcpPermissionOption[] } | null>(null);
const body = ref<HTMLElement | null>(null);
let unlisten: (() => void) | null = null;

watch([command, cwd], () => {
  try {
    localStorage.setItem(KEY, JSON.stringify({ command: command.value, cwd: cwd.value }));
  } catch {
    // Penyimpanan tidak tersedia: hanya berlaku untuk sesi ini.
  }
});

async function scroll() {
  await nextTick();
  body.value?.scrollTo({ top: body.value.scrollHeight });
}

function add(role: Entry["role"], text: string, id?: string, status?: string) {
  entries.value.push({ role, text, id, status });
  scroll();
}

/** Sambung potongan teks agent yang datang berurutan, atau mulai baris baru. */
function chunk(role: Entry["role"], text: string, messageId?: string) {
  if (!text) return;
  const last = entries.value[entries.value.length - 1];
  if (last && last.role === role && last.id === messageId) {
    last.text += text;
    scroll();
  } else {
    add(role, text, messageId);
  }
}

function tool(id: string, title: string, status?: string, first = false) {
  const entry = entries.value.find((x) => x.id === id);
  if (!entry || first) {
    if (entry) Object.assign(entry, { text: title || entry.text, status: status ?? entry.status });
    else add("tool", title, id, status);
    scroll();
    return;
  }
  entry.text = title || entry.text;
  entry.status = status ?? entry.status;
  scroll();
}

function updatePlan(list: { content: string }[]) {
  if (!list.length) return;
  const text = list.map((x) => `• ${x.content}`).join("\n");
  const entry = entries.value.find((x) => x.id === "__plan");
  if (entry) entry.text = text;
  else add("tool", text, "__plan");
  scroll();
}

function handle(e: AcpEvent) {
  switch (e.kind) {
    case "log":
      logs.value.push(e.line);
      if (logs.value.length > 300) logs.value.shift();
      return;
    case "exit":
      running.value = false;
      busy.value = false;
      request.value = null;
      add("system", t("Agent berhenti.", "Agent stopped."));
      return;
    case "permission":
      request.value = {
        requestId: e.requestId,
        title: e.params?.toolCall?.title || t("Agent meminta izin", "Agent asks for permission"),
        options: e.params?.options ?? [],
      };
      return;
  }
  const update = e.params?.update;
  if (!update) return;
  switch (update.sessionUpdate) {
    case "agent_message_chunk":
      chunk("agent", update.content?.text ?? "", update.messageId);
      break;
    case "agent_thought_chunk":
      chunk("thought", update.content?.text ?? "", update.messageId);
      break;
    case "tool_call":
      tool(update.toolCallId ?? "", update.title || update.name || update.kind || t("alat", "tool"), update.status, true);
      break;
    case "tool_call_update":
      tool(update.toolCallId ?? "", update.title ?? "", update.status);
      break;
    case "plan":
      updatePlan(update.entries ?? []);
      break;
  }
}

async function start() {
  error.value = "";
  busy.value = true;
  entries.value = [];
  logs.value = [];
  try {
    const info = await invoke<{ sessionId: string }>("acp_start", { command: command.value, cwd: cwd.value });
    sessionId.value = info.sessionId;
    running.value = true;
    add("system", `${t("Terhubung ke", "Connected to")} ${command.value}`);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function stop() {
  await invoke("acp_stop").catch(() => {});
  running.value = false;
  busy.value = false;
  request.value = null;
}

async function send() {
  const text = (inputEl.value?.value ?? "").trim();
  if (!text || busy.value || !running.value) return;
  if (inputEl.value) inputEl.value.value = "";
  draft.value = "";
  add("user", text);
  busy.value = true;
  error.value = "";
  try {
    const result = await invoke<{ stopReason?: string }>("acp_prompt", { text });
    if (result?.stopReason && result.stopReason !== "end_turn") {
      add("system", `(${result.stopReason})`);
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function cancel() {
  await invoke("acp_cancel").catch((e) => (error.value = String(e)));
}

async function answer(optionId: string | null) {
  const pending = request.value;
  if (!pending) return;
  request.value = null;
  await invoke("acp_permission", { requestId: pending.requestId, optionId }).catch((e) => (error.value = String(e)));
}

function onKey(event: KeyboardEvent) {
  if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault();
    send();
  }
}

const connected = computed(() => running.value && !!sessionId.value);

onMounted(() => {
  listen<AcpEvent>("acp-event", (e) => handle(e.payload)).then((stop) => (unlisten = stop));
});
onUnmounted(() => unlisten?.());
</script>

<template>
  <div class="mr-2 mb-2 flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border bg-background shadow-sm">
    <!-- Pengaturan agent: hanya bisa diubah saat belum berjalan. -->
    <div class="flex flex-wrap items-center gap-2 border-b p-3">
      <Input v-model="command" :disabled="running" class="h-9 w-56 font-mono text-xs" :title="t('Mis. opencode acp atau gemini --acp', 'e.g. opencode acp or gemini --acp')" :placeholder="t('opencode acp · gemini --acp', 'opencode acp · gemini --acp')" />
      <Input v-model="cwd" :disabled="running" class="h-9 w-64 font-mono text-xs" :placeholder="t('folder kerja (kosong = home)', 'working folder (empty = home)')" />
      <Button v-if="!running" class="h-9 rounded-[9px] px-4 font-bold" :disabled="busy || !command.trim()" @click="start">
        {{ busy ? t("Menyambung…", "Connecting…") : t("Mulai", "Start") }}
      </Button>
      <template v-else>
        <Button variant="outline" class="h-9 rounded-[9px] px-4 font-bold" :disabled="!busy" @click="cancel">
          {{ t("Batalkan", "Cancel") }}
        </Button>
        <Button variant="outline" class="h-9 rounded-[9px] px-4 font-bold" @click="stop">
          {{ t("Hentikan", "Stop") }}
        </Button>
      </template>
      <span class="ml-auto text-xs" :class="connected ? 'text-success' : 'text-muted-foreground'">
        {{ connected ? t("tersambung", "connected") : t("belum berjalan", "not running") }}
      </span>
    </div>

    <!-- Percakapan -->
    <div ref="body" class="min-h-0 flex-1 space-y-3 overflow-auto p-4">
      <p v-if="!entries.length" class="text-sm text-muted-foreground">
        {{ t("Jalankan agent ACP (mis. gemini --acp), lalu kirim pertanyaan. Semua tool call yang butuh izin akan ditanya di sini.", "Start an ACP agent (e.g. gemini --acp), then send a prompt. Tool calls that need approval are asked here.") }}
      </p>
      <div v-for="(entry, i) in entries" :key="i" class="flex flex-col gap-1">
        <div
          v-if="entry.role !== 'system'"
          class="text-[11px] font-semibold tracking-wide uppercase"
          :class="entry.role === 'user' ? 'text-primary' : 'text-muted-foreground'"
        >
          {{ entry.role === "user" ? t("Anda", "You") : entry.role === "agent" ? "Agent" : entry.role === "thought" ? t("Pikiran", "Thought") : t("Alat", "Tool") }}
          <span v-if="entry.status" class="ml-1 font-normal normal-case">· {{ entry.status }}</span>
        </div>
        <div
          class="max-w-full rounded-lg whitespace-pre-wrap break-words px-3 py-2 text-sm"
          :class="{
            'bg-primary/10': entry.role === 'user',
            'bg-secondary': entry.role === 'agent',
            'border border-dashed text-muted-foreground italic': entry.role === 'thought',
            'border font-mono text-xs': entry.role === 'tool',
            'text-xs text-muted-foreground': entry.role === 'system',
          }"
        >
          {{ entry.text }}
        </div>
      </div>

      <!-- Izin tool call: muncul sampai dijawab, karena agent menunggu. -->
      <div v-if="request" class="rounded-lg border border-primary/40 bg-accent p-3">
        <p class="text-sm font-semibold">{{ request.title }}</p>
        <div class="mt-2 flex flex-wrap gap-2">
          <Button v-for="o in request.options" :key="o.optionId" class="h-8 rounded-[9px] px-3 text-xs font-bold" @click="answer(o.optionId)">
            {{ o.name }}
          </Button>
          <Button variant="outline" class="h-8 rounded-[9px] px-3 text-xs font-bold" @click="answer(null)">
            {{ t("Tolak", "Reject") }}
          </Button>
        </div>
      </div>

      <p v-if="error" class="rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-xs text-destructive">{{ error }}</p>

      <details v-if="logs.length" class="text-xs text-muted-foreground">
        <summary class="cursor-pointer">{{ t("Log agent", "Agent log") }} ({{ logs.length }})</summary>
        <pre class="mt-2 max-h-48 overflow-auto whitespace-pre-wrap">{{ logs.join("\n") }}</pre>
      </details>
    </div>

    <!-- Kotak tulis -->
    <div class="flex items-end gap-2 border-t p-3">
      <textarea
        ref="inputEl"
        :disabled="!running"
        :placeholder="running ? t('Tulis pesan… (Enter kirim, Shift+Enter baris baru)', 'Write a message… (Enter sends, Shift+Enter for a new line)') : t('Mulai agent dulu', 'Start the agent first')"
        rows="2"
        class="min-h-9 w-full resize-none rounded-md border bg-transparent px-3 py-2 text-sm outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 disabled:opacity-50"
        @input="draft = ($event.target as HTMLTextAreaElement).value"
        @keydown="onKey"
      />
      <Button class="h-9 rounded-[9px] px-4 font-extrabold" :disabled="!connected || busy || !draft.trim()" @click="send">
        {{ busy ? "…" : t("Kirim", "Send") }}
      </Button>
    </div>
  </div>
</template>
