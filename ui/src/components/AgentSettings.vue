<script lang="ts">
import { reactive, ref } from "vue";

interface VersionInfo {
  installed: string | null;
  latest: string | null;
  updateAvailable: boolean;
  checkFailed: boolean;
  installable: boolean;
}

// State modul untuk tabel Settings: pembaruan berjalan saat berpindah tab Preferences.
// Blok <script> pertama tetap tanpa setup; state grup juga disimpan di sini supaya
// posisi lipatan bertahan saat komponen dibongkar (tab Preferences berganti).
const FOLD_KEY = "vanta-folded-agent-groups";
const versions = reactive(new Map<string, VersionInfo | null>());
const checkingVersions = reactive(new Set<string>());
const updating = ref("");
</script>

<script setup lang="ts">
import TableFilters from "@/components/TableFilters.vue";
import { useGroupFilter } from "@/lib/tableFilters";
import type { SearchTarget } from "@/lib/global-search/types";
import TableSearch from "@/components/TableSearch.vue";
import { useTableSearch } from "@/lib/tableSearch";
import { useSearchTarget } from "@/lib/global-search/target";
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useEventListener } from "@vueuse/core";
import { toast } from "vue-sonner";
import { ArrowUp, ChevronDown, ChevronRight, Download, Ellipsis, CircleUser, Folder, FolderOpen, KeyRound, LoaderCircle, LogIn, Pencil, RefreshCw, ShieldAlert, ShieldOff, Plus, Star, Trash2, X } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import AgentQuota from "@/components/AgentQuota.vue";
import GroupPicker from "@/components/GroupPicker.vue";
import AgentProviderFields from "@/components/AgentProviderFields.vue";
import SwitchField from "@/components/SwitchField.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";

import { Table, TableBody, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { dbGet, dbSet } from "@/lib/db";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { isPi, piApiKeys, piProvider, rememberPiModel, type PiProviders } from "@/lib/piProviders";
import { isJcode, isOpenCode, providerBaseUrl, providerKey as customProviderKey, providerModels, type AgentProvider, type AgentProviderDraft } from "@/lib/agentProviders";
import { knownAgentModels, agentProfiles as profiles, agyLoginCommand, agyNamedAccountMessage, agyNamedAccountsSupported, catalog, checkClaudeAuth, checkCommandAvailable, claudeAuthStatus, claudeLoginCommand, codexLoginCommand, isAgy, isClaude, isCodex, isDefaultMcode, isVibe, mcodeLoginCommand, readAgentEnv, vibeLoginCommand, verifyAgyAccount, writeAgentEnv, type AgentProfile } from "@/lib/agentThreads";
import { confirm } from "@/lib/confirm";
import { lang, t } from "@/lib/i18n";

const { query, matches } = useTableSearch();
const props = defineProps<{ target?: SearchTarget }>();
const emit = defineEmits<{ handled: []; run: [command: string] }>();

type ProviderAgent = "OPENCODE" | "JCODE";

interface Draft {
  id: string;
  name: string;
  command: string;
  cwd: string;
  defaultModel: string;
  piProviders: PiProviders;
  customProviders: Record<ProviderAgent, AgentProviderDraft[]>;
  jcodeDefaultRow: string;
  account: string;
  group: string;
  bypass: boolean;
  env: { key: string; value: string }[];
}
const draft = ref<Draft | null>(null);
const providerAgent = computed(() => {
  const command = draft.value?.command ?? "";
  return isOpenCode(command) ? "OPENCODE" : isJcode(command) ? "JCODE" : null;
});
const customProviderRows = computed(() => providerAgent.value && draft.value
  ? draft.value.customProviders[providerAgent.value] : []);
const testingPi = ref(false);
const piTestResult = ref<{ ok: boolean; text: string } | null>(null);
const piTestModel = computed(() => {
  const model = draft.value?.defaultModel.trim() ?? "";
  const provider = piProvider(model);
  return provider && model.slice(provider.length + 1).trim() ? model : "";
});
const draftEnv = computed(() => Object.fromEntries(
  draft.value?.env.filter((e) => e.key.trim()).map((e) => [e.key.trim(), e.value]) ?? [],
));
let piTestRevision = 0;
watch([draft, () => draft.value?.command, piTestModel, draftEnv], () => {
  piTestRevision++;
  piTestResult.value = null;
}, { flush: "sync" });

async function testPiConnection() {
  if (!piTestModel.value || testingPi.value) return;
  const revision = piTestRevision;
  testingPi.value = true;
  piTestResult.value = null;
  try {
    await invoke("pi_test_connection", { model: piTestModel.value, env: draftEnv.value });
    if (piTestRevision === revision) {
      piTestResult.value = { ok: true, text: t("Koneksi berhasil.", "Connection successful.") };
    }
  } catch (error) {
    if (piTestRevision === revision) {
      piTestResult.value = { ok: false, text: String(error) };
    }
  } finally {
    testingPi.value = false;
  }
}

const provider = computed(() => piProvider(draft.value?.defaultModel.trim()));
const providerChoices = computed(() => {
  const d = draft.value;
  if (!d) return [];
  return [...new Set([
    ...piApiKeys.keys(), ...Object.keys(d.piProviders), piProvider(d.defaultModel),
    ...(knownAgentModels.value[d.id] ?? []).map(m => piProvider(m.id)),
  ])].filter(Boolean).sort();
});
const providerKey = computed(() => piApiKeys.get(provider.value));
const apiKey = computed({
  get: () => draft.value?.env.find(e => e.key === providerKey.value)?.value ?? "",
  set(value: string) {
    const key = providerKey.value;
    const env = draft.value?.env;
    if (!env || !key) return;
    const index = env.findIndex(e => e.key === key);
    if (index < 0 && value) env.push({ key, value });
    else if (index >= 0 && !value) env.splice(index, 1);
    else if (index >= 0) env[index]!.value = value;
  },
});
function chooseProvider(value: unknown) {
  const d = draft.value;
  if (!d || typeof value !== "string" || !value) return;
  d.piProviders = rememberPiModel(d.piProviders, d.defaultModel.trim());
  d.defaultModel = value + "/" + (d.piProviders[value]?.model ?? "");
}
const thinking = computed({
  get: () => draft.value?.piProviders[provider.value]?.thinking || "auto",
  set(value: string) {
    if (!draft.value || !provider.value) return;
    const configs = draft.value.piProviders;
    draft.value.piProviders = { ...configs, [provider.value]: { ...configs[provider.value], thinking: value === "auto" ? undefined : value } };
  },
});
const isNew = ref(false);
const busy = ref(false);
const verifying = ref("");
const verifyUrls = reactive<Record<string, string>>({});
const refreshKey = reactive<Record<string, number>>({});
const pendingRefresh = new Set<string>();
// Grup yang dilipat; key "" berarti "Tanpa grup".
const foldedGroups = ref<string[]>([]);
try {
  const saved: unknown = JSON.parse(dbGet(FOLD_KEY) ?? "[]");
  if (Array.isArray(saved)) foldedGroups.value = saved.filter((g): g is string => typeof g === "string");
} catch {
  // Penyimpanan tidak tersedia: semua grup terbuka.
}

const versionKey = (command: string) => command.trim().replace(/\s+/g, " ");
const commands = computed(() => [...new Set(profiles.value.map(p => versionKey(p.command)))]);
const rows = computed(() => profiles.value.map(p => {
  const command = versionKey(p.command);
  return { p, command, version: versions.get(command) };
}));

// --- Grouping tabel (bebas dan keluarga akun) ---
const familyOf = (p: AgentProfile) =>
  isAgy(p.command) ? "Antigravity"
  : isCodex(p.command) ? "Codex"
  : isVibe(p.command) ? "Vibe"
  : undefined;
const groupName = (value: string) => value.trim().replace(/\s+/g, " ");
const familyCounts = computed(() => {
  const counts = new Map<string, number>();
  for (const p of profiles.value) {
    const family = familyOf(p);
    if (family) counts.set(family, (counts.get(family) ?? 0) + 1);
  }
  return counts;
});
const effectiveGroup = (p: AgentProfile) => {
  const manual = p.group ? groupName(p.group) : "";
  if (manual) return manual;
  const family = familyOf(p);
  return family && (familyCounts.value.get(family) ?? 0) > 1 ? family : "";
};
const groupNames = computed(() => [...new Set(profiles.value.map((p) => effectiveGroup(p)).filter(Boolean))]
  .sort((a, b) => a.localeCompare(b, lang.value, { numeric: true })));
const folder = useGroupFilter(() => groupNames.value);
const manualGroupCount = (value: string) => profiles.value.filter((p) => p.group?.trim() === value).length;
const autoFamily = (value: string) => !manualGroupCount(value) && (value === "Antigravity" || value === "Codex" || value === "Vibe");
const groupedRows = computed(() => rows.value
  .filter(({ p }) => matches(p.name, p.command, p.cwd, p.defaultModel, p.account, effectiveGroup(p)))
  .filter(({ p }) => folder.matches(effectiveGroup(p)))
  .map((row) => ({ ...row, grp: effectiveGroup(row.p) }))
  .sort((a, b) => groupOrder(a.grp).localeCompare(groupOrder(b.grp)) || a.p.name.localeCompare(b.p.name, lang.value)));
const hasGroups = computed(() => groupNames.value.length > 0);
const groupOrder = (value: string) => (value ? "0" + value.toLocaleLowerCase(lang.value) : "1");
const countGroup = (value: string) => groupedRows.value.filter((r) => r.grp === value).length;
type Item = typeof groupedRows.value[number] | { grp: string; folded: true };
const items = computed<Item[]>(() => {
  const out: Item[] = [];
  for (const row of groupedRows.value) {
    if (!hasGroups.value || !foldedGroups.value.includes(row.grp)) out.push(row);
    else if (out.at(-1)?.grp !== row.grp) out.push({ grp: row.grp, folded: true });
  }
  return out;
});
function toggleGroup(group: string) {
  foldedGroups.value = foldedGroups.value.includes(group) ? foldedGroups.value.filter((g) => g !== group) : [...foldedGroups.value, group];
  try { dbSet(FOLD_KEY, JSON.stringify(foldedGroups.value)); } catch { /* tetap berlaku untuk sesi ini */ }
}

async function checkVersion(command: string) {
  if (checkingVersions.has(command) || updating.value === command) return;
  checkingVersions.add(command);
  try {
    versions.set(command, await invoke<VersionInfo | null>("agent_version", { command }));
  } catch {
    versions.delete(command);
  } finally {
    checkingVersions.delete(command);
  }
}

watch(commands, (current) => {
  for (const command of current) {
    if (!versions.has(command)) void checkVersion(command);
  }
}, { immediate: true });

function refreshVersions() {
  for (const command of commands.value) void checkVersion(command);
  for (const p of profiles.value) {
    void checkClaudeAuth(p, true);
    void checkCommandAvailable(p, true);
  }
}

// Status login hanya diketahui untuk agent yang menyediakannya (Claude).
const needsLogin = (p: AgentProfile) => {
  const auth = claudeAuthStatus(p.id);
  return !!auth?.supported && !auth.loggedIn;
};

watch(() => profiles.value.map((p) => p.id), () => {
  for (const p of profiles.value) void checkClaudeAuth(p);
}, { immediate: true });

async function updateAgent(profile: AgentProfile, command: string) {
  const version = versions.get(command);
  if (updating.value || checkingVersions.has(command) || !(version?.updateAvailable || version?.installable)) return;
  updating.value = command;
  let failed = false;
  try {
    const result = await invoke<VersionInfo>("agent_install_update", { command });
    versions.set(command, result);
    for (const p of profiles.value) {
      if (versionKey(p.command) === command) void checkCommandAvailable(p, true);
    }
    toast.success(t(`${profile.name} sekarang di versi ${result.installed}`, `${profile.name} is now at version ${result.installed}`));
  } catch (error) {
    failed = true;
    toast.error(version?.installable ? t(`Gagal memasang ${profile.name}`, `Could not install ${profile.name}`) : t(`Gagal memperbarui ${profile.name}`, `Could not update ${profile.name}`), { description: String(error) });
  } finally {
    updating.value = "";
    if (failed) void checkVersion(command);
  }
}

function setVerify(id: string, url: string) {
  if (url) verifyUrls[id] = url;
  else delete verifyUrls[id];
}

// Setelah user menyelesaikan login atau verifikasi di browser/terminal, cek ulang saat kembali ke Vanta.
useEventListener(window, "focus", () => {
  if (!pendingRefresh.size) return;
  for (const id of pendingRefresh) {
    refreshKey[id] = (refreshKey[id] ?? 0) + 1;
    const p = profiles.value.find((x) => x.id === id);
    if (p) void checkClaudeAuth(p, true);
  }
  pendingRefresh.clear();
});

async function edit(p?: AgentProfile, preset?: (typeof catalog)[number], account = "") {
  isNew.value = !p;
  const saved = p ? await readAgentEnv(p.id) : {};
  const rows = (agent: ProviderAgent, providers: AgentProvider[] = []) => providers.map(provider => {
    const key = customProviderKey(agent, provider.id);
    const apiKey = saved[key] ?? "";
    delete saved[key];
    return { ...provider, rowId: crypto.randomUUID(), models: provider.models.join("\n"), apiKey };
  });
  const jcodeRows = rows("JCODE", p?.jcodeProviders);
  draft.value = {
    piProviders: { ...p?.piProviders },
    customProviders: { OPENCODE: rows("OPENCODE", p?.openCodeProviders), JCODE: jcodeRows },
    jcodeDefaultRow: jcodeRows.find(row => row.id === p?.jcodeDefaultProvider)?.rowId ?? "",
    id: p?.id || crypto.randomUUID(),
    name: p?.name || preset?.name || "",
    command: p?.command || preset?.command || "",
    cwd: p?.cwd || "",
    defaultModel: p?.defaultModel ?? "",
    account: p?.account || account,
    group: p?.group || "",
    bypass: !!p?.bypass,
    env: p ? Object.entries(saved).map(([key, value]) => ({ key, value })) : (preset?.env || []).map((key) => ({ key, value: "" })),
  };
}

async function pickFolder() {
  const dir = await open({ directory: true, multiple: false, defaultPath: draft.value?.cwd || undefined });
  if (dir && draft.value) draft.value.cwd = dir;
}

function addCustomProvider() {
  customProviderRows.value.push({ rowId: crypto.randomUUID(), id: "", baseUrl: "", models: "", apiKey: "" });
}

function setCustomDefault(row: AgentProviderDraft, model: string) {
  const d = draft.value;
  if (!d) return;
  if (providerAgent.value === "JCODE") {
    d.jcodeDefaultRow = row.rowId;
    d.defaultModel = model;
  } else {
    d.defaultModel = `${row.id.trim()}/${model}`;
  }
}

function removeCustomProvider(index: number) {
  const d = draft.value;
  const [row] = customProviderRows.value.splice(index, 1);
  if (!d || !row) return;
  const id = row.id.trim();
  if (providerAgent.value === "JCODE" && d.jcodeDefaultRow === row.rowId) {
    d.jcodeDefaultRow = "";
    if (providerModels(row.models).includes(d.defaultModel.trim())) d.defaultModel = "";
  } else if (providerAgent.value === "OPENCODE"
    && providerModels(row.models).some(model => `${id}/${model}` === d.defaultModel.trim())) {
    d.defaultModel = "";
  }
}

async function save() {
  const d = draft.value;
  if (!d || !d.name.trim() || !d.command.trim()) return;
  if (isAgy(d.command) && d.account.trim() && !agyNamedAccountsSupported) {
    toast.error(agyNamedAccountMessage());
    return;
  }
  const env = { ...draftEnv.value };
  let defaultModel = d.defaultModel.trim();
  const providerKind = providerAgent.value;
  const providers = customProviderRows.value.map(row => ({
    id: row.id.trim(),
    baseUrl: providerBaseUrl(row.baseUrl),
    models: providerModels(row.models),
  }));
  if (providers.some(provider => !/^[a-z0-9][a-z0-9-]*$/.test(provider.id) || !provider.baseUrl || !provider.models.length)) {
    toast.error(t(
      "Isi setiap provider dengan ID huruf kecil, angka atau tanda hubung, URL dasar HTTP(S), dan minimal satu model.",
      "Enter a lowercase provider ID using letters, numbers or hyphens, an HTTP(S) base URL, and at least one model.",
    ));
    return;
  }
  if (new Set(providers.map(provider => provider.id)).size !== providers.length) {
    toast.error(t("ID provider harus unik.", "Provider IDs must be unique."));
    return;
  }
  if (providerKind) {
    for (const row of customProviderRows.value) {
      const key = row.apiKey.trim();
      if (key) env[customProviderKey(providerKind, row.id.trim())] = key;
    }
  }
  if (isOpenCode(d.command)) {
    const oldProfile = profiles.value.find(profile => profile.id === d.id);
    const hadModel = oldProfile?.openCodeProviders?.some(provider =>
      provider.models.some(model => `${provider.id}/${model}` === defaultModel));
    const retainsModel = providers.some(provider =>
      provider.models.some(model => `${provider.id}/${model}` === defaultModel));
    if (hadModel && !retainsModel && defaultModel === oldProfile?.defaultModel) defaultModel = "";
  }
  const jcodeDefaultProvider = providerKind === "JCODE"
    ? customProviderRows.value.find(row => row.rowId === d.jcodeDefaultRow
      && providerModels(row.models).includes(defaultModel))?.id.trim()
    : undefined;
  if (isPi(d.command) && defaultModel.endsWith("/")) {
    toast.error(t("Lengkapi ID model Pi atau kosongkan model default.", "Complete the Pi model ID or clear the default model."));
    return;
  }
  busy.value = true;
  try {
    await writeAgentEnv(d.id, env);
    const account = hasAccount(d.command) ? d.account.trim() : "";
    const profile: AgentProfile = {
      id: d.id,
      name: d.name.trim(),
      command: d.command.trim(),
      cwd: d.cwd.trim(),
      envKeys: Object.keys(env),
      defaultOptions: profiles.value.find(p => p.id === d.id && p.command === d.command.trim())?.defaultOptions,
      ...(isPi(d.command) && { piProviders: rememberPiModel(d.piProviders, defaultModel) }),
      ...(providerKind === "OPENCODE" && providers.length && { openCodeProviders: providers }),
      ...(providerKind === "JCODE" && providers.length && { jcodeProviders: providers }),
      ...(jcodeDefaultProvider && { jcodeDefaultProvider }),
      ...(defaultModel && { defaultModel }),
      ...(account && { account }),
      ...(d.group.trim() && { group: groupName(d.group) }),
      ...(d.bypass && { bypass: true }),
    };
    const i = profiles.value.findIndex((p) => p.id === d.id);
    if (i < 0) profiles.value.push(profile);
    else profiles.value.splice(i, 1, profile);
    draft.value = null;
    toast.success(t(`Profil ${profile.name} disimpan`, `Profile ${profile.name} saved`));
  } catch (e) {
    toast.error(String(e));
  } finally {
    busy.value = false;
  }
}

const hasAccount = (command: string) => isAgy(command) || isCodex(command) || isVibe(command);

/** Akun baru (Antigravity atau Codex): profil dengan folder login sendiri. */
async function addAccount(name: string, is: (command: string) => boolean) {
  const n = profiles.value.filter((p) => is(p.command)).length + 1;
  await edit(undefined, catalog.find((c) => c.name === name), `akun-${n}`);
  if (draft.value) draft.value.name = `${name} (akun-${n})`;
}
async function login(p: AgentProfile) {
  if (isDefaultMcode(p.command)) {
    emit("run", mcodeLoginCommand());
    toast.info(t("Ikuti petunjuk di terminal untuk login MiniMax Code melalui browser.", "Follow the terminal instructions to sign in to MiniMax Code in your browser."));
    return;
  }
  if (isAgy(p.command) && p.account?.trim() && !agyNamedAccountsSupported) {
    toast.error(agyNamedAccountMessage());
    return;
  }
  pendingRefresh.add(p.id);
  if (isClaude(p.command)) {
    emit("run", claudeLoginCommand());
    toast.info(t("Login Claude di terminal; Vanta memeriksa ulang saat Anda kembali ke jendela ini.", "Sign in to Claude in the terminal; Vanta checks again when you return to this window."));
    return;
  }
  if (isCodex(p.command)) {
    emit("run", await codexLoginCommand(p.account || ""));
    toast.info(t("Login ChatGPT di terminal; Codex keluar sendiri setelah selesai.", "Sign in with ChatGPT in the terminal; Codex exits by itself when done."));
    return;
  }
  if (isVibe(p.command)) {
    emit("run", await vibeLoginCommand(p.account || ""));
    toast.info(t("Pilih login lewat browser di terminal; Vibe keluar sendiri setelah selesai.", "Choose browser sign-in in the terminal; Vibe exits by itself when done."));
    return;
  }
  emit("run", await agyLoginCommand(p.account || ""));
  toast.info(t("Login Google di terminal; agy keluar sendiri setelah selesai.", "Sign in with Google in the terminal; agy exits by itself when done."));
}

async function verify(p: AgentProfile) {
  verifying.value = p.id;
  try {
    const res = await verifyAgyAccount(p, verifyUrls[p.id]);
    if (res.verified) {
      delete verifyUrls[p.id];
      refreshKey[p.id] = (refreshKey[p.id] ?? 0) + 1;
      toast.success(t(`Akun ${p.name} sudah terverifikasi`, `Account ${p.name} is verified`));
    } else {
      verifyUrls[p.id] = res.url;
      pendingRefresh.add(p.id);
      toast.info(t("Selesaikan verifikasi di browser, lalu kembali ke Vanta.", "Complete verification in your browser, then return to Vanta."));
    }
  } catch (e) {
    toast.error(String(e));
  } finally {
    verifying.value = "";
  }
}

async function remove(p: AgentProfile) {
  if (!(await confirm({ title: t("Hapus profil agent?", "Delete agent profile?"), description: p.name, action: t("Hapus", "Delete"), destructive: true }))) return;
  delete verifyUrls[p.id];
  delete refreshKey[p.id];
  pendingRefresh.delete(p.id);
  profiles.value = profiles.value.filter((x) => x.id !== p.id);
  await writeAgentEnv(p.id, {}).catch(() => {});
}
const { highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  query.value = "";
  const index = profiles.value.findIndex(item => item.id === target.id);
  return index;
});

// Pencarian global melompat ke baris: buka grupnya (dan lepas filter) bila terlipat/disembunyikan.
watch(highlighted, (id) => {
  if (!id) return;
  const p = profiles.value.find((x) => x.id === id);
  if (!p) return;
  const grp = effectiveGroup(p);
  if (!folder.matches(grp)) folder.reset();
  if (foldedGroups.value.includes(grp)) toggleGroup(grp);
});
</script>

<template>
  <section class="grid min-w-0 gap-5">
    <div class="workspace-table">
      <div class="workspace-table-toolbar justify-between">
        <div class="flex min-w-0 flex-wrap items-center gap-2">
          <TableSearch v-model="query" :label="t('Cari agent', 'Search agents')" />
        </div>
        <div class="ms-auto flex flex-wrap items-center justify-end gap-2">
          <AppTooltip v-if="profiles.length" :text="t('Cek pembaruan agent', 'Check for agent updates')">
            <Button
              variant="ghost"
              size="icon"
              :disabled="checkingVersions.size > 0 || !!updating"
              :aria-label="t('Cek pembaruan agent', 'Check for agent updates')"
              @click="refreshVersions"
            ><RefreshCw :class="checkingVersions.size > 0 && 'animate-spin'" /></Button>
          </AppTooltip>
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="outline">{{ t("Dari preset", "From preset") }}<ChevronDown class="opacity-60" /></Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="min-w-56">
              <DropdownMenuItem v-for="c in catalog" :key="c.name" @select="edit(undefined, c)">
                <AgentLogo :name="c.name" :command="c.command" class="size-4" /><span class="font-medium">{{ c.name }}</span>
                <span class="ml-auto max-w-40 truncate font-mono text-xs text-muted-foreground">{{ c.command }}</span>
              </DropdownMenuItem>
              <DropdownMenuItem v-if="agyNamedAccountsSupported" @select="addAccount('Antigravity', isAgy)">
                <CircleUser /><span class="font-medium">{{ t("Antigravity — akun lain", "Antigravity — another account") }}</span>
              </DropdownMenuItem>
              <DropdownMenuItem @select="addAccount('Codex', isCodex)">
                <CircleUser /><span class="font-medium">{{ t("Codex — akun lain", "Codex — another account") }}</span>
              </DropdownMenuItem>
              <DropdownMenuItem @select="addAccount('Vibe', isVibe)">
                <CircleUser /><span class="font-medium">{{ t("Vibe — akun lain", "Vibe — another account") }}</span>
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
          <TableFilters :filters="[folder]" />
          <Button @click="edit()"><Plus />{{ t("Tambah agent", "Add agent") }}</Button>
        </div>
      </div>
    <Table class="table-fixed">
      <TableHeader>
        <TableRow>
          <TableHead>{{ t("Agent", "Agent") }}</TableHead>
          <TableHead class="w-[22%]">{{ t("Versi", "Version") }}</TableHead>
          <TableHead class="w-[35%]">{{ t("Sisa kuota", "Quota left") }}</TableHead>
          <TableHead class="w-16 text-right">{{ t("Aksi", "Actions") }}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <template v-for="(item, i) in items" :key="'p' in item ? item.p.id : 'group:' + item.grp">
        <TableRow v-if="hasGroups && (i === 0 || items[i - 1].grp !== item.grp)" class="bg-muted/40 hover:bg-muted/40">
          <TableCell colspan="4" class="p-0 text-xs font-semibold text-muted-foreground">
            <Button
              variant="ghost" size="sm"
              class="w-full justify-start gap-2 rounded-none pl-4 text-xs"
              :aria-expanded="!foldedGroups.includes(item.grp)"
              @click="toggleGroup(item.grp)"
            >
              <ChevronRight class="size-3.5 transition-transform" :class="!foldedGroups.includes(item.grp) && 'rotate-90'" />
              <Folder class="size-3.5" />{{ item.grp || t("Tanpa grup", "No group") }}
              <span class="font-normal">· {{ countGroup(item.grp) }}</span>
              <span v-if="autoFamily(item.grp)" class="font-normal text-muted-foreground">{{ t("grup otomatis per akun", "auto group per account") }}</span>
            </Button>
          </TableCell>
        </TableRow>
        <TableRow v-if="'p' in item" :data-search-destination="highlighted === item.p.id || undefined" tabindex="-1" :class="highlighted === item.p.id && 'bg-accent/50'">
          <TableCell class="whitespace-normal">
            <span class="flex items-center gap-3">
              <AppTooltip :text="item.version && !item.version.installed ? t('Belum terpasang', 'Not installed') : undefined"><span class="grid size-8 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground" :class="{ 'opacity-50 grayscale': item.version && !item.version.installed }"><AgentLogo :name="item.p.name" :command="item.p.command" class="size-[18px]" /></span></AppTooltip>
              <span class="grid min-w-0 gap-1">
                <strong class="truncate" :title="item.p.name">{{ item.p.name }}</strong>
                <AppTooltip :text="item.p.command">
                  <span class="truncate font-mono text-xs text-muted-foreground">{{ item.p.command }}</span>
                </AppTooltip>
                <AppTooltip v-if="item.p.cwd" :text="t('Folder kerja', 'Working folder') + ': ' + item.p.cwd">
                  <span class="flex min-w-0 items-center gap-1 text-xs text-muted-foreground">
                    <FolderOpen class="size-3.5 shrink-0" /><span class="truncate font-mono">{{ item.p.cwd }}</span>
                  </span>
                </AppTooltip>
                <AppTooltip v-if="item.p.defaultModel" :text="t('Model default', 'Default model') + ': ' + item.p.defaultModel">
                  <span class="flex min-w-0 items-center gap-1 text-xs text-muted-foreground">
                    <Star class="size-3.5 shrink-0" /><span class="truncate font-mono">{{ item.p.defaultModel }}</span>
                  </span>
                </AppTooltip>
                <span v-if="(item.p.account && hasAccount(item.p.command)) || effectiveGroup(item.p) || item.p.bypass || item.p.envKeys?.length" class="flex flex-wrap gap-1">
                  <Badge v-if="(item.p.account && hasAccount(item.p.command))" variant="outline"><CircleUser />{{ item.p.account }}</Badge>
                  <Badge v-if="effectiveGroup(item.p)" variant="secondary"><Folder />{{ effectiveGroup(item.p) }}</Badge>
                  <AppTooltip v-if="item.p.envKeys?.length" :text="t('Variabel lingkungan', 'Environment variables') + ': ' + item.p.envKeys.join(', ')"><Badge variant="outline"><KeyRound />{{ item.p.envKeys.length }} env</Badge></AppTooltip>
                  <AppTooltip v-if="item.p.bypass" :text="t('Semua aksi diizinkan otomatis', 'All actions auto-approved')"><Badge variant="outline" class="border-amber-500/40 text-amber-600 dark:text-amber-400"><ShieldOff />Bypass</Badge></AppTooltip>
                </span>
              </span>
            </span>
          </TableCell>
          <TableCell>
            <div class="grid justify-items-start gap-1 text-xs" aria-live="polite">
              <span v-if="item.version?.installed" class="font-mono tabular-nums">{{ item.version.installed }}</span>
              <span v-else-if="checkingVersions.has(item.command)" class="flex items-center gap-1.5 text-muted-foreground"><LoaderCircle class="size-3 animate-spin" />{{ t("Memeriksa…", "Checking…") }}</span>
              <span v-else class="text-muted-foreground">{{ item.version ? t("Belum terpasang", "Not installed") : t("Tidak tersedia", "Unavailable") }}</span>
              <Badge v-if="needsLogin(item.p)" variant="outline" class="border-amber-500/40 text-amber-600 dark:text-amber-400"><ShieldAlert />{{ t("Belum login", "Not signed in") }}</Badge>
              <Button
                v-if="item.version?.updateAvailable || updating === item.command"
                variant="outline"
                size="xs"
                :disabled="!!updating || checkingVersions.has(item.command)"
                :aria-label="t(`Perbarui ${item.p.name} ke ${item.version?.latest}`, `Update ${item.p.name} to ${item.version?.latest}`)"
                @click="updateAgent(item.p, item.command)"
              >
                <LoaderCircle v-if="updating === item.command" class="animate-spin" />
                <ArrowUp v-else />
                {{ updating === item.command ? (item.version?.installed ? t("Memperbarui…", "Updating…") : t("Memasang…", "Installing…")) : t(`Perbarui ke ${item.version?.latest}`, `Update to ${item.version?.latest}`) }}
              </Button>
              <Button
                v-else-if="item.version?.installable"
                variant="outline"
                size="xs"
                :disabled="!!updating || checkingVersions.has(item.command)"
                @click="updateAgent(item.p, item.command)"
              ><Download />{{ t("Pasang", "Install") }}</Button>
              <span v-else-if="item.version?.checkFailed" class="text-muted-foreground">{{ t("Cek pembaruan gagal", "Update check failed") }}</span>
            </div>
          </TableCell>
          <TableCell><AgentQuota :profile="item.p" :refresh="refreshKey[item.p.id]" dash @verify="(url) => setVerify(item.p.id, url)" /></TableCell>
          <TableCell class="text-right">
            <DropdownMenu>
              <DropdownMenuTrigger as-child>
                <Button variant="ghost" size="icon-sm" :aria-label="t(`Aksi untuk ${item.p.name}`, `Actions for ${item.p.name}`)"><Ellipsis /></Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem @select="edit(item.p)"><Pencil />{{ t("Edit agent", "Edit agent") }}</DropdownMenuItem>
                <DropdownMenuItem v-if="verifyUrls[item.p.id]" :disabled="verifying === item.p.id" @select="verify(item.p)">
                  <ShieldAlert />{{ t("Verifikasi akun", "Verify account") }}
                </DropdownMenuItem>
                <DropdownMenuItem v-if="isAgy(item.p.command) || (item.p.account && hasAccount(item.p.command)) || isVibe(item.p.command) || isDefaultMcode(item.command) || needsLogin(item.p)"
                  :disabled="isDefaultMcode(item.command) && (!item.version?.installed || updating === item.command)" @select="login(item.p)">
                  <LogIn />{{ t("Masuk", "Sign in") }}
                </DropdownMenuItem>
                <DropdownMenuItem variant="destructive" @select="remove(item.p)"><Trash2 />{{ t("Hapus agent", "Delete agent") }}</DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </TableCell>
        </TableRow>
        </template>
        <TableEmpty v-if="!profiles.length" :colspan="4">{{ t("Belum ada agent. Tambahkan dari preset atau buat sendiri.", "No agents yet. Add one from a preset or create your own.") }}</TableEmpty>
        <TableEmpty v-else-if="!items.length" :colspan="4">{{ t("Tidak ada agent yang cocok.", "No matching agents.") }}</TableEmpty>
      </TableBody>
    </Table>
    </div>

    <Dialog :open="!!draft" @update:open="(v) => v || (draft = null)">
      <DialogContent class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-xl">
        <form v-if="draft" class="grid gap-4" @submit.prevent="save">
          <DialogHeader>
            <DialogTitle>{{ isNew ? t("Tambah agent", "Add agent") : t("Edit agent", "Edit agent") }}</DialogTitle>
            <DialogDescription>{{ t("Agent harus mendukung Agent Client Protocol (ACP) lewat stdio.", "The agent must speak the Agent Client Protocol (ACP) over stdio.") }}</DialogDescription>
          </DialogHeader>
          <Field class="gap-1.5">
            <FieldLabel for="agent-name">{{ t("Nama", "Name") }}</FieldLabel>
            <Input id="agent-name" v-model="draft.name" required placeholder="Claude" />
          </Field>
          <Field class="gap-1.5">
            <FieldLabel for="agent-command">{{ t("Perintah", "Command") }}</FieldLabel>
            <Input id="agent-command" v-model="draft.command" required class="font-mono" spellcheck="false" placeholder="npx -y @agentclientprotocol/claude-agent-acp" />
          </Field>
          <Field class="gap-1.5">
            <FieldLabel for="agent-group">{{ t("Grup", "Group") }}</FieldLabel>
            <GroupPicker id="agent-group" v-model="draft.group" :groups="groupNames" />
            <FieldDescription class="text-xs">
              {{ t("Agent dengan grup yang sama dikelompokkan di tabel Settings. Kosongkan untuk mengelompokkan otomatis per keluarga akun (Antigravity, Codex, Vibe).", "Agents with the same group are grouped together in the Settings table. Leave empty to group automatically by account family (Antigravity, Codex, Vibe).") }}
            </FieldDescription>
          </Field>
          <Field v-if="hasAccount(draft.command)" class="gap-1.5">
            <FieldLabel for="agent-account">{{ isCodex(draft.command) ? t("Akun Codex", "Codex account") : isVibe(draft.command) ? t("Akun Vibe", "Vibe account") : t("Akun Antigravity", "Antigravity account") }}</FieldLabel>
            <Input id="agent-account" v-model="draft.account" spellcheck="false" :placeholder="isCodex(draft.command) ? t('Kosong = akun bawaan (~/.codex)', 'Empty = default account (~/.codex)') : isVibe(draft.command) ? t('Kosong = akun bawaan (~/.vibe)', 'Empty = default account (~/.vibe)') : t('Kosong = akun bawaan agy', 'Empty = agy default account')" />
            <FieldDescription class="text-xs">
              {{ isCodex(draft.command)
                ? t("Tiap nama akun punya login ChatGPT sendiri (CODEX_HOME terpisah, config.toml ikut ~/.codex). Setelah disimpan, klik Login di tabel untuk masuk.", "Each account name has its own ChatGPT sign-in (separate CODEX_HOME, config.toml follows ~/.codex). After saving, click Login in the table to sign in.")
                : isVibe(draft.command)
                ? t("Tiap nama akun punya login Mistral sendiri (VIBE_HOME terpisah, config.toml ikut ~/.vibe). Setelah disimpan, klik Login di tabel untuk masuk.", "Each account name has its own Mistral sign-in (separate VIBE_HOME, config.toml follows ~/.vibe). After saving, click Login in the table to sign in.")
                : !agyNamedAccountsSupported ? agyNamedAccountMessage()
                : t("Tiap nama akun punya login Google sendiri. Setelah disimpan, klik Login di tabel untuk masuk.", "Each account name has its own Google sign-in. After saving, click Login in the table to sign in.") }}
            </FieldDescription>
          </Field>
          <Field class="gap-1.5">
            <FieldLabel for="agent-cwd">{{ t("Folder kerja bawaan", "Default working folder") }}</FieldLabel>
            <div class="flex gap-2">
              <Input id="agent-cwd" v-model="draft.cwd" class="font-mono" spellcheck="false" :placeholder="t('Kosong = folder home', 'Empty = home folder')" />
              <Button type="button" variant="outline" @click="pickFolder"><FolderOpen />{{ t("Pilih", "Browse") }}</Button>
            </div>
          </Field>
          <div v-if="isPi(draft.command)" class="grid gap-3 rounded-md border p-3">
            <Field class="gap-1.5">
              <FieldLabel for="pi-provider">Provider Pi</FieldLabel>
              <Select :model-value="provider" @update:model-value="chooseProvider">
                <SelectTrigger id="pi-provider" class="w-full"><SelectValue :placeholder="t('Pilih provider', 'Choose provider')" /></SelectTrigger>
                <SelectContent>
                  <SelectItem v-for="id in providerChoices" :key="id" :value="id">{{ id }}</SelectItem>
                </SelectContent>
              </Select>
              <FieldDescription class="text-xs">{{ t("Provider yang dipilih menentukan model default sesi baru. Untuk provider lain, ketik provider/model di bawah.", "The selected provider sets the default model for new sessions. For another provider, enter provider/model below.") }}</FieldDescription>
            </Field>
            <Field v-if="provider && knownAgentModels[draft.id]?.some(m => piProvider(m.id) === provider)" class="gap-1.5">
              <FieldLabel for="pi-model">{{ t("Model dari sesi sebelumnya", "Models from previous sessions") }}</FieldLabel>
              <Select :model-value="draft.defaultModel" @update:model-value="v => { if (draft && typeof v === 'string' && v) draft.defaultModel = v }">
                <SelectTrigger id="pi-model" class="w-full"><SelectValue :placeholder="t('Pilih model', 'Choose model')" /></SelectTrigger>
                <SelectContent>
                  <SelectItem v-for="m in knownAgentModels[draft.id]?.filter(m => piProvider(m.id) === provider)" :key="m.id" :value="m.id">{{ m.id }}</SelectItem>
                </SelectContent>
              </Select>
            </Field>
            <Field v-if="providerKey" class="gap-1.5">
              <FieldLabel for="pi-key">{{ providerKey }}</FieldLabel>
              <Input id="pi-key" v-model="apiKey" type="password" autocomplete="off" :placeholder="t('Opsional bila sudah login di Pi', 'Optional if signed in to Pi')" />
            </Field>
            <Field v-if="provider" class="gap-1.5">
              <FieldLabel for="pi-thinking">{{ t("Tingkat berpikir", "Thinking level") }}</FieldLabel>
              <Select v-model="thinking">
                <SelectTrigger id="pi-thinking" class="w-full"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="auto">{{ t("Ikuti bawaan", "Use default") }}</SelectItem>
                  <SelectItem v-for="level in ['off', 'minimal', 'low', 'medium', 'high', 'xhigh']" :key="level" :value="level">{{ level }}</SelectItem>
                </SelectContent>
              </Select>
            </Field>
          </div>
          <Field class="gap-1.5">
            <FieldLabel for="agent-default-model">{{ t("Model default", "Default model") }}</FieldLabel>
            <Input id="agent-default-model" v-model="draft.defaultModel" class="font-mono" spellcheck="false" aria-describedby="agent-default-model-help" :placeholder="t('Ikuti pilihan agent', 'Use the agent default')" />
            <FieldDescription id="agent-default-model-help" class="text-xs">
              {{ t("Masukkan ID model untuk sesi baru, atau pilih model dan klik bintang di chat.", "Enter a model ID for new sessions, or choose a model and click the star in chat.") }}
            </FieldDescription>
            <div v-if="isPi(draft.command)" class="grid gap-1.5">
              <Button type="button" size="sm" variant="outline" class="justify-self-start" :disabled="!piTestModel || testingPi" @click="testPiConnection">
                <LoaderCircle v-if="testingPi" class="animate-spin" />
                {{ testingPi ? t("Menguji koneksi…", "Testing connection…") : t("Uji koneksi", "Test Connection") }}
              </Button>
              <FieldDescription v-if="!piTestModel" class="text-xs">
                {{ t("Isi model dengan format provider/model untuk menguji koneksi.", "Enter a model in provider/model format to test the connection.") }}
              </FieldDescription>
              <p v-if="piTestResult" role="status" class="text-sm" :class="piTestResult.ok ? 'text-muted-foreground' : 'text-destructive'">
                {{ piTestResult.text }}
              </p>
            </div>
          </Field>
          <div v-if="providerAgent" class="grid gap-3">
            <div>
              <p class="text-sm font-medium">
                {{ providerAgent === "JCODE" ? t("Provider kustom Jcode", "Custom Jcode providers") : t("Provider kustom OpenCode", "Custom OpenCode providers") }}
              </p>
              <FieldDescription class="text-xs">{{ t("Tambahkan endpoint yang kompatibel dengan OpenAI Chat Completions.", "Add OpenAI Chat Completions-compatible endpoints.") }}</FieldDescription>
              <FieldDescription v-if="providerAgent === 'JCODE' && customProviderRows.length" class="text-xs">
                {{ t("Untuk berpindah provider, jadikan model provider tersebut sebagai default lalu buka ulang sesi.", "To switch providers, set a model from that provider as the default and restart the session.") }}
              </FieldDescription>
            </div>
            <AgentProviderFields
              v-for="(row, index) in customProviderRows" :key="row.rowId"
              v-model="customProviderRows[index]!"
              :default-model="providerAgent === 'JCODE' && draft.jcodeDefaultRow === row.rowId ? draft.defaultModel.trim() : undefined"
              @remove="removeCustomProvider(index)"
              @set-default="setCustomDefault(row, $event)"
            />
            <Button type="button" variant="outline" size="sm" class="justify-self-start" @click="addCustomProvider">
              <Plus />{{ t("Tambah provider", "Add provider") }}
            </Button>
          </div>
          <Field class="gap-1.5">
            <FieldLabel>{{ t("Variabel lingkungan", "Environment variables") }}</FieldLabel>
            <FieldDescription class="text-xs">
              {{ t("Mis. API key atau base URL. Nilai disimpan di tabel rahasia vanta.db, terenkripsi bila master password dipasang.", "E.g. API keys or base URLs. Values are stored in the secrets table of vanta.db, encrypted when a master password is set.") }}
            </FieldDescription>
            <div v-for="(e, i) in draft.env" v-show="!isPi(draft.command) || e.key !== providerKey" :key="i" class="flex gap-2">
              <Input v-model="e.key" class="w-2/5 font-mono" spellcheck="false" placeholder="API_KEY" :aria-label="t('Nama variabel', 'Variable name')" />
              <Input v-model="e.value" type="password" class="flex-1 font-mono" autocomplete="off" :aria-label="t('Nilai', 'Value')" />
              <Button type="button" variant="ghost" size="icon" :aria-label="t('Hapus variabel', 'Remove variable')" @click="draft.env.splice(i, 1)"><X /></Button>
            </div>
            <Button type="button" variant="outline" size="sm" class="justify-self-start" @click="draft.env.push({ key: '', value: '' })"><Plus />{{ t("Tambah variabel", "Add variable") }}</Button>
          </Field>
          <SwitchField
            id="agent-bypass"
            v-model="draft.bypass"
            :label="t('Izinkan semua aksi (bypass)', 'Allow all actions (bypass)')"
            :description="t('Mode akses penuh agent diaktifkan (Claude, Codex, MiniMax Code, Qoder, agy) dan sisa permintaan izin disetujui otomatis. Pakai hanya di folder yang Anda percaya.', 'Turns on the agent full-access mode (Claude, Codex, MiniMax Code, Qoder, agy) and approves any remaining permission requests automatically. Use only in folders you trust.')"
          />
          <DialogFooter>
            <Button type="button" variant="outline" @click="draft = null">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="busy || !draft.name.trim() || !draft.command.trim()">
              <LoaderCircle v-if="busy" class="animate-spin" />{{ t("Simpan", "Save") }}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  </section>
</template>
