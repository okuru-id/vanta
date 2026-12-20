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
import { useElementSize, useEventListener } from "@vueuse/core";
import { toast } from "vue-sonner";
import { ArrowUp, Check, ChevronDown, ChevronRight, CircleUser, Cpu, Download, Ellipsis, Eye, EyeOff, Folder, FolderOpen, KeyRound, LoaderCircle, LogIn, Pencil, Plus, RefreshCw, Server, Settings2, Shield, ShieldAlert, ShieldOff, Star, Trash2, X } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import AgentQuota from "@/components/AgentQuota.vue";
import GroupPicker from "@/components/GroupPicker.vue";
import AgentProviderFields from "@/components/AgentProviderFields.vue";
import OpenCodeProvidersTab from "@/components/OpenCodeProvidersTab.vue";
import PasswordInput from "@/components/PasswordInput.vue";
import SpinIcon from "@/components/SpinIcon.vue";
import SwitchField from "@/components/SwitchField.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Textarea } from "@/components/ui/textarea";

import { Table, TableBody, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { dbGet, dbSet } from "@/lib/db";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { formatPiContextWindow, isPi, piProvider, rememberPiModel, type PiConfiguredProvider, type PiFetchedModel, type PiModelDetails, type PiProviderConfig, type PiProviders } from "@/lib/piProviders";
import { posixQuote, psQuote } from "@/lib/agentCommands";
import { isWindows } from "@/lib/os";
import { isJcode, isOpenCode, providerBaseUrl, providerKey as customProviderKey, providerModels, type AgentProvider, type AgentProviderDraft } from "@/lib/agentProviders";
import { agentProfiles as profiles, agyLoginCommand, agyNamedAccountMessage, agyNamedAccountsSupported, catalog, checkClaudeAuth, checkCommandAvailable, claudeAuthStatus, claudeLoginCommand, codexLoginCommand, isAgy, isClaude, isCodex, isDefaultMcode, isVibe, mcodeLoginCommand, readAgentEnv, vibeLoginCommand, verifyAgyAccount, writeAgentEnv, type AgentProfile } from "@/lib/agentThreads";
import { confirm } from "@/lib/confirm";
import { lang, t } from "@/lib/i18n";

const { query, matches } = useTableSearch();
const props = defineProps<{ target?: SearchTarget }>();
const emit = defineEmits<{ handled: []; run: [command: string] }>();
const agentTable = ref<HTMLElement | null>(null);
const { width: agentTableWidth } = useElementSize(agentTable);
const showInlineActions = computed(() => agentTableWidth.value >= 1088);

type ProviderAgent = "JCODE";

interface Draft {
  id: string;
  name: string;
  command: string;
  cwd: string;
  defaultModel: string;
  piProviders: PiProviders;
  legacyOpenCodeProviders: AgentProvider[];
  customProviders: Record<ProviderAgent, AgentProviderDraft[]>;
  jcodeDefaultRow: string;
  account: string;
  group: string;
  bypass: boolean;
  env: { key: string; value: string }[];
}
const draft = ref<Draft | null>(null);
const activeTab = ref<string | number>("general");
const revealedEnv = reactive(new Set<number>());
const providerAgent = computed<ProviderAgent | null>(() => {
  const command = draft.value?.command ?? "";
  return isJcode(command) ? "JCODE" : null;
});
const editingOpenCode = computed(() => !!draft.value && isOpenCode(draft.value.command));
const openCodeProviderCount = ref(0);
const openCodeFormOpen = ref(false);
const runtimeLabel = computed(() => {
  const cmd = draft.value?.command ?? "";
  if (!cmd.trim()) return "";
  if (isPi(cmd)) return "Pi";
  if (isClaude(cmd)) return "Claude";
  if (isCodex(cmd)) return "Codex";
  if (isVibe(cmd)) return "Vibe";
  if (isAgy(cmd)) return "Antigravity";
  if (isOpenCode(cmd)) return "OpenCode";
  if (isJcode(cmd)) return "Jcode";
  return "";
});
const customProviderRows = computed(() => providerAgent.value && draft.value
  ? draft.value.customProviders[providerAgent.value] : []);
const draftEnv = computed(() => Object.fromEntries(
  draft.value?.env.filter((e) => e.key.trim()).map((e) => [e.key.trim(), e.value]) ?? [],
));

const provider = computed(() => piProvider(draft.value?.defaultModel.trim()));
const piConfig = ref<PiProviderConfig>();
const piConfigError = ref("");
const PI_API_DEFAULT = "__default__";
type PiProviderFormMode = "add" | "edit" | null;
interface PiProviderFormState {
  id: string;
  api: string;
  baseUrl: string;
  models: string;
  modelDetails: Record<string, PiModelDetails>;
  auth: "profile" | "piLogin" | "none" | "keep";
  apiKey: string;
  hadBaseUrl: boolean;
  hadModels: boolean;
  hadCustomAuth: boolean;
  originalApi: string | null;
}
const piProviderForm = ref<PiProviderFormState>({
  id: "",
  api: "openai-completions",
  baseUrl: "",
  models: "",
  modelDetails: {},
  auth: "profile",
  apiKey: "",
  hadBaseUrl: false,
  hadModels: false,
  hadCustomAuth: false,
  originalApi: null,
});
const piProviderUrlPlaceholder = computed(() => {
  if (piProviderForm.value.api === "anthropic-messages") return "https://api.example.com";
  if (piProviderForm.value.api === "google-generative-ai") return "https://generativelanguage.googleapis.com/v1beta";
  return "https://api.example.com/v1";
});
const piProviderApiOptions = computed(() => {
  const options: { value: string; label: string }[] = [];
  if (piProviderFormMode.value === "edit" && !piProviderForm.value.originalApi && !piProviderForm.value.hadBaseUrl) {
    options.push({ value: PI_API_DEFAULT, label: t("Bawaan Pi", "Pi default") });
  }
  options.push(
    { value: "openai-completions", label: "OpenAI Chat Completions" },
    { value: "anthropic-messages", label: "Anthropic Messages" },
    { value: "google-generative-ai", label: "Google Generative AI" },
  );
  const extra = piProviderForm.value.originalApi;
  if (extra && !options.some((option) => option.value === extra)) {
    options.push({ value: extra, label: extra });
  }
  return options;
});
const piProviderFormMode = ref<PiProviderFormMode>(null);
const savingPiProvider = ref(false);
const removingPiProviderId = ref("");
const piProviderFormError = ref("");
const fetchingPiModels = ref(false);
const fetchedPiModels = ref<PiFetchedModel[]>([]);
const piModelSearch = ref("");
const piSelectedModelSearch = ref("");
const piFetchError = ref("");
const piFetchNotice = ref("");
const editingPi = computed(() => !!draft.value && isPi(draft.value.command));
const piConfiguredEntries = computed(() =>
  Object.entries(piConfig.value?.providers ?? {})
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([id, config]) => ({ id, ...config })),
);
const piFormEnvKey = computed(() => {
  const id = piProviderForm.value.id.trim();
  if (!id) return "";
  if (piProviderFormMode.value === "edit") {
    const existingEnv = piConfig.value?.providers[id]?.apiKeyEnv;
    if (existingEnv) return existingEnv;
  }
  return `VANTA_PI_KEY_${id.toUpperCase().replace(/[^A-Z0-9]/g, "_")}`;
});
function setDraftEnvVar(key: string, value: string) {
  const env = draft.value?.env;
  if (!env || !key) return;
  const index = env.findIndex(e => e.key.trim() === key);
  if (index < 0 && value) env.push({ key, value });
  else if (index >= 0 && !value) env.splice(index, 1);
  else if (index >= 0) env[index]!.value = value;
}
async function persistDraftEnvVar(key: string, value: string) {
  const d = draft.value;
  if (!d || !key) return;
  setDraftEnvVar(key, value);
  if (!isNew.value) {
    const persisted = await readAgentEnv(d.id);
    if (value) persisted[key] = value;
    else delete persisted[key];
    await writeAgentEnv(d.id, persisted);
    const idx = profiles.value.findIndex(p => p.id === d.id);
    if (idx >= 0) {
      const existingProfile = profiles.value[idx]!;
      profiles.value.splice(idx, 1, { ...existingProfile, envKeys: Object.keys(persisted) });
    }
  }
}
const piFormSelectedModelList = computed(() => providerModels(piProviderForm.value.models));
const piFormSelectedModels = computed(() => new Set(piFormSelectedModelList.value));
const filteredSelectedPiModels = computed(() => {
  const q = piSelectedModelSearch.value.trim().toLowerCase();
  if (!q) return piFormSelectedModelList.value;
  return piFormSelectedModelList.value.filter(id => id.toLowerCase().includes(q));
});
const filteredFetchedPiModels = computed(() => {
  const q = piModelSearch.value.trim().toLowerCase();
  if (!q) return fetchedPiModels.value;
  return fetchedPiModels.value.filter(model =>
    model.id.toLowerCase().includes(q) || !!model.name?.toLowerCase().includes(q),
  );
});
function resetPiModelFetch() {
  fetchedPiModels.value = [];
  piModelSearch.value = "";
  piSelectedModelSearch.value = "";
  piFetchError.value = "";
  piFetchNotice.value = "";
}
function clonePiModelDetails(source?: Record<string, PiModelDetails>): Record<string, PiModelDetails> {
  const copy: Record<string, PiModelDetails> = {};
  for (const [id, detail] of Object.entries(source ?? {})) {
    copy[id] = { ...detail, ...(detail.input ? { input: [...detail.input] } : {}) };
  }
  return copy;
}
function setPiModelLimit(modelId: string, field: "contextWindow" | "maxTokens", value: string | number) {
  const digits = String(value).replace(/[^\d]/g, "");
  const current = { ...(piProviderForm.value.modelDetails[modelId] ?? {}) };
  if (!digits) {
    delete current[field];
  } else {
    const parsed = Number.parseInt(digits, 10);
    if (Number.isSafeInteger(parsed) && parsed > 0) current[field] = parsed;
    else delete current[field];
  }
  piProviderForm.value.modelDetails = { ...piProviderForm.value.modelDetails, [modelId]: current };
}
function piModelTooltip(item: PiConfiguredProvider, modelId: string) {
  const details = item.modelDetails?.[modelId];
  const parts = [t("Jadikan model default", "Set as default model")];
  if (details?.contextWindow) {
    parts.push(`${t("Konteks", "Context")}: ${details.contextWindow.toLocaleString()}`);
  }
  if (details?.maxTokens) {
    parts.push(`${t("Maks output", "Max output")}: ${details.maxTokens.toLocaleString()}`);
  }
  return parts.join(" · ");
}
watch(editingPi, (active) => {
  if (active && activeTab.value === "model") activeTab.value = "pi-providers";
  else if (!active && activeTab.value === "pi-providers") activeTab.value = "model";
});
watch(editingOpenCode, (active) => {
  if (active && activeTab.value === "model") activeTab.value = "opencode-providers";
  else if (!active && activeTab.value === "opencode-providers") activeTab.value = "model";
  if (!active) {
    openCodeProviderCount.value = 0;
    openCodeFormOpen.value = false;
  }
});
watch([editingPi, () => draft.value?.id], () => {
  piProviderFormMode.value = null;
  piProviderFormError.value = "";
  resetPiModelFetch();
});
watch([() => piProviderForm.value.baseUrl, () => piProviderForm.value.api], () => {
  piFetchError.value = "";
});
watch([editingPi, () => draft.value?.id, () => draft.value?.cwd, () => draftEnv.value.PI_CODING_AGENT_DIR],
  async ([active, , cwd, agentDir], _, onCleanup) => {
    let stale = false;
    onCleanup(() => { stale = true; });
    piConfig.value = undefined;
    piConfigError.value = "";
    if (!active) return;
    try {
      const config = await invoke<PiProviderConfig>("pi_provider_config", { cwd: cwd ?? "", agentDir: agentDir ?? null });
      if (!stale) piConfig.value = config;
    } catch (error) {
      if (!stale) piConfigError.value = String(error);
    }
  },
);
const visibleEnvCount = computed(() => draft.value?.env.length ?? 0);
function toggleEnvReveal(index: number) {
  if (revealedEnv.has(index)) revealedEnv.delete(index);
  else revealedEnv.add(index);
}
function removeEnvVar(index: number) {
  draft.value?.env.splice(index, 1);
  const next = [...revealedEnv].filter((i) => i !== index).map((i) => (i > index ? i - 1 : i));
  revealedEnv.clear();
  for (const i of next) revealedEnv.add(i);
}
function configurePiAuth(id: string) {
  const config = piConfig.value;
  if (!config || !id || id.startsWith("-")) return;
  const executable = draftEnv.value.PI_ACP_PI_COMMAND || (isWindows ? "pi.cmd" : "pi");
  if ([id, executable, config.agentDir].some(value => /[\x00-\x1f\x7f]/.test(value))) return;
  const quote = isWindows ? psQuote : posixQuote;
  const hasApiKey = config.providers[id]?.hasApiKey;
  const args = `auth login ${quote(id)}${hasApiKey ? " --api-key" : ""}`;
  emit("run", isWindows
    ? `& ${quote(executable)} --agent-dir ${quote(config.agentDir)} ${args}`
    : `${quote(executable)} --agent-dir ${quote(config.agentDir)} ${args}`);
}
function piApiLabel(api: string | null) {
  if (api === "openai-completions") return "OpenAI";
  if (api === "anthropic-messages") return "Anthropic";
  if (api === "google-generative-ai") return "Google";
  return api || "";
}
function piAuthLabel(item: PiConfiguredProvider) {
  if (item.auth === "profile") return item.apiKeyEnv ? `$${item.apiKeyEnv}` : t("API key di profil", "Profile API key");
  if (item.auth === "piLogin") return t("Login / key di Pi", "Pi sign-in / key");
  if (item.auth === "none") return t("Tanpa auth", "No auth");
  return t("Auth kustom", "Custom auth");
}
function openAddPiProviderForm() {
  piProviderForm.value = {
    id: "",
    api: "openai-completions",
    baseUrl: "",
    models: "",
    modelDetails: {},
    auth: "profile",
    apiKey: "",
    hadBaseUrl: false,
    hadModels: false,
    hadCustomAuth: false,
    originalApi: null,
  };
  piProviderFormMode.value = "add";
  piProviderFormError.value = "";
  resetPiModelFetch();
  if (activeTab.value !== "pi-providers") activeTab.value = "pi-providers";
}
function openEditPiProviderForm(id: string) {
  const existing = piConfig.value?.providers[id];
  if (!existing) return;
  const envKey = existing.apiKeyEnv || `VANTA_PI_KEY_${id.toUpperCase().replace(/[^A-Z0-9]/g, "_")}`;
  piProviderForm.value = {
    id,
    api: existing.api || (existing.baseUrl ? "openai-completions" : PI_API_DEFAULT),
    baseUrl: existing.baseUrl ?? "",
    models: existing.models.join("\n"),
    modelDetails: clonePiModelDetails(existing.modelDetails),
    auth: existing.auth === "custom" ? "keep" : existing.auth,
    apiKey: draft.value?.env.find(e => e.key.trim() === envKey)?.value ?? "",
    hadBaseUrl: !!existing.baseUrl,
    hadModels: existing.models.length > 0,
    hadCustomAuth: existing.auth === "custom",
    originalApi: existing.api,
  };
  piProviderFormMode.value = "edit";
  piProviderFormError.value = "";
  resetPiModelFetch();
  if (activeTab.value !== "pi-providers") activeTab.value = "pi-providers";
}
function closePiProviderForm() {
  if (savingPiProvider.value) return;
  piProviderFormMode.value = null;
  piProviderFormError.value = "";
  resetPiModelFetch();
}
function toggleFetchedPiModel(modelId: string) {
  const current = providerModels(piProviderForm.value.models);
  const next = current.includes(modelId)
    ? current.filter(id => id !== modelId)
    : [...current, modelId];
  piProviderForm.value.models = next.join("\n");
}
function selectAllFetchedPiModels() {
  const merged = [...new Set([...providerModels(piProviderForm.value.models), ...filteredFetchedPiModels.value.map(m => m.id)])];
  piProviderForm.value.models = merged.join("\n");
}
function clearPiFormModels() {
  piProviderForm.value.models = "";
}
async function fetchPiProviderModels() {
  const d = draft.value;
  const row = piProviderForm.value;
  if (!d || fetchingPiModels.value) return;
  const baseUrl = providerBaseUrl(row.baseUrl);
  if (!baseUrl) {
    piFetchError.value = t("Isi URL dasar yang valid terlebih dahulu.", "Enter a valid base URL first.");
    return;
  }
  const cwd = d.cwd;
  const agentDir = draftEnv.value.PI_CODING_AGENT_DIR ?? piConfig.value?.agentDir ?? null;
  const api = row.api === PI_API_DEFAULT ? null : row.api;
  const key = row.auth === "profile" ? row.apiKey.trim() : "";
  fetchingPiModels.value = true;
  piFetchError.value = "";
  piFetchNotice.value = "";
  try {
    const models = await invoke<PiFetchedModel[]>("pi_fetch_provider_models", {
      cwd,
      agentDir,
      providerId: row.id.trim() || null,
      api,
      baseUrl,
      apiKey: key || null,
    });
    if (piProviderForm.value !== row || !piProviderFormMode.value) return;
    if (!models.length) {
      fetchedPiModels.value = [];
      piFetchError.value = t("API tidak mengembalikan daftar model.", "The API did not return any models.");
      return;
    }
    const nextDetails = { ...row.modelDetails };
    let detectedContextCount = 0;
    for (const model of models) {
      const prev = nextDetails[model.id] ?? {};
      const merged: PiModelDetails = {
        ...prev,
        ...(model.name ? { name: model.name } : {}),
        ...(model.contextWindow ? { contextWindow: model.contextWindow } : {}),
        ...(model.maxTokens ? { maxTokens: model.maxTokens } : {}),
        ...(model.reasoning !== undefined ? { reasoning: model.reasoning } : {}),
        ...(model.input?.length ? { input: [...model.input] } : {}),
      };
      if (model.contextWindow) detectedContextCount += 1;
      if (Object.keys(merged).length) nextDetails[model.id] = merged;
    }
    row.modelDetails = nextDetails;
    fetchedPiModels.value = models;
    piModelSearch.value = "";
    if (!providerModels(row.models).length && models.length <= 20) {
      row.models = models.map(m => m.id).join("\n");
    }
    piFetchNotice.value = detectedContextCount > 0
      ? t(
        `${models.length} model ditemukan (${detectedContextCount} dengan info context window).`,
        `${models.length} models found (${detectedContextCount} with context window metadata).`,
      )
      : t(`${models.length} model ditemukan dari API.`, `${models.length} models found from API.`);
  } catch (error) {
    if (piProviderForm.value === row) piFetchError.value = String(error);
  } finally {
    fetchingPiModels.value = false;
  }
}
function usePiProvider(id: string, modelId?: string) {
  const d = draft.value;
  if (!d) return;
  const models = piConfig.value?.providers[id]?.models ?? [];
  const chosen = modelId ?? (d.piProviders[id]?.model && models.includes(d.piProviders[id].model!) ? d.piProviders[id].model : models[0]);
  if (!chosen) return;
  d.piProviders = rememberPiModel(d.piProviders, d.defaultModel.trim());
  d.defaultModel = `${id}/${chosen}`;
}
async function savePiProviderForm() {
  const mode = piProviderFormMode.value;
  const row = piProviderForm.value;
  const d = draft.value;
  if (!mode || !d || savingPiProvider.value) return;
  const id = row.id.trim();
  const models = providerModels(row.models);
  const rawUrl = row.baseUrl.trim();
  const baseUrl = rawUrl ? providerBaseUrl(rawUrl) : "";
  if (mode === "add") {
    if (!id) {
      piProviderFormError.value = t("Isi ID provider.", "Enter a provider ID.");
      return;
    }
    if (!baseUrl) {
      piProviderFormError.value = t("Isi URL dasar yang valid (http:// atau https://).", "Enter a valid base URL (http:// or https://).");
      return;
    }
  } else if ((row.hadBaseUrl || rawUrl) && !baseUrl) {
    piProviderFormError.value = t("URL dasar provider tidak valid.", "The provider base URL is invalid.");
    return;
  }
  const modelDetails: Record<string, PiModelDetails> = {};
  for (const modelId of models) {
    const entry = row.modelDetails[modelId];
    if (!entry) continue;
    const cleaned: PiModelDetails = {};
    if (entry.name?.trim()) cleaned.name = entry.name.trim();
    if (entry.contextWindow && entry.contextWindow > 0) cleaned.contextWindow = entry.contextWindow;
    if (entry.maxTokens && entry.maxTokens > 0) cleaned.maxTokens = entry.maxTokens;
    if (entry.reasoning !== undefined) cleaned.reasoning = entry.reasoning;
    if (entry.input?.length) cleaned.input = entry.input;
    if (Object.keys(cleaned).length) modelDetails[modelId] = cleaned;
  }
  const cwd = d.cwd;
  const configuredDir = draftEnv.value.PI_CODING_AGENT_DIR ?? null;
  const agentDir = configuredDir ?? piConfig.value?.agentDir ?? null;
  savingPiProvider.value = true;
  piProviderFormError.value = "";
  try {
    const config = mode === "add"
      ? await invoke<PiProviderConfig>("pi_add_provider", {
        cwd,
        agentDir,
        piCommand: draftEnv.value.PI_ACP_PI_COMMAND ?? null,
        provider: { id, baseUrl, models, modelDetails, api: row.api, auth: row.auth },
      })
      : await invoke<PiProviderConfig>("pi_update_provider", {
        cwd,
        agentDir,
        provider: {
          id,
          api: row.api === PI_API_DEFAULT ? null : row.api,
          baseUrl: baseUrl || null,
          models,
          modelDetails,
          auth: row.auth,
        },
      });
    if (draft.value === d && d.cwd === cwd && (draftEnv.value.PI_CODING_AGENT_DIR ?? null) === configuredDir && isPi(d.command)) {
      piConfig.value = config;
      const savedEnvKey = config.providers[id]?.apiKeyEnv;
      if (row.auth === "profile" && savedEnvKey) {
        const nextKey = row.apiKey.trim();
        setDraftEnvVar(savedEnvKey, nextKey);
        if (!isNew.value) {
          const persisted = await readAgentEnv(d.id);
          if (nextKey) persisted[savedEnvKey] = nextKey;
          else delete persisted[savedEnvKey];
          await writeAgentEnv(d.id, persisted);
          const idx = profiles.value.findIndex(p => p.id === d.id);
          if (idx >= 0) {
            const existingProfile = profiles.value[idx]!;
            profiles.value.splice(idx, 1, { ...existingProfile, envKeys: Object.keys(persisted) });
          }
        }
      }
      if (mode === "add" && models.length) {
        usePiProvider(id, models[0]);
      } else if (mode === "edit" && provider.value === id && models.length) {
        const currentModel = d.defaultModel.trim().slice(id.length + 1);
        if (!models.includes(currentModel)) d.defaultModel = `${id}/${models[0]}`;
      }
      piProviderFormMode.value = null;
      resetPiModelFetch();
    }
    toast.success(mode === "add"
      ? t("Provider ditambahkan ke konfigurasi Pi.", "Provider added to Pi configuration.")
      : t("Provider Pi diperbarui di models.json.", "Pi provider updated in models.json."));
  } catch (error) {
    if (piProviderForm.value === row) piProviderFormError.value = String(error);
  } finally {
    savingPiProvider.value = false;
  }
}
async function removePiProvider(id: string) {
  const d = draft.value;
  if (!d || removingPiProviderId.value || savingPiProvider.value) return;
  const ok = await confirm({
    title: t(`Hapus provider ${id}?`, `Remove provider ${id}?`),
    description: t("Entri provider akan dihapus dari models.json Pi. Profil lain yang memakai folder Pi ini juga terpengaruh.", "This provider entry will be removed from Pi models.json. Other profiles using this Pi folder will also be affected."),
    action: t("Hapus", "Remove"),
    destructive: true,
  });
  if (!ok) return;
  const cwd = d.cwd;
  const configuredDir = draftEnv.value.PI_CODING_AGENT_DIR ?? null;
  const agentDir = configuredDir ?? piConfig.value?.agentDir ?? null;
  removingPiProviderId.value = id;
  try {
    const config = await invoke<PiProviderConfig>("pi_remove_provider", { cwd, agentDir, id });
    if (draft.value === d && d.cwd === cwd && (draftEnv.value.PI_CODING_AGENT_DIR ?? null) === configuredDir && isPi(d.command)) {
      piConfig.value = config;
      if (piProviderFormMode.value === "edit" && piProviderForm.value.id === id) {
        piProviderFormMode.value = null;
        piProviderFormError.value = "";
      }
      if (provider.value === id) d.defaultModel = "";
    }
    toast.success(t("Provider dihapus dari models.json Pi.", "Provider removed from Pi models.json."));
  } catch (error) {
    toast.error(String(error));
  } finally {
    removingPiProviderId.value = "";
  }
}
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
  activeTab.value = "general";
  revealedEnv.clear();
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
    legacyOpenCodeProviders: [...(p?.openCodeProviders ?? [])],
    customProviders: { JCODE: jcodeRows },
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
  d.jcodeDefaultRow = row.rowId;
  d.defaultModel = model;
}

function removeCustomProvider(index: number) {
  const d = draft.value;
  const [row] = customProviderRows.value.splice(index, 1);
  if (!d || !row) return;
  if (providerAgent.value === "JCODE" && d.jcodeDefaultRow === row.rowId) {
    d.jcodeDefaultRow = "";
    if (providerModels(row.models).includes(d.defaultModel.trim())) d.defaultModel = "";
  }
}

async function save() {
  const d = draft.value;
  if (!d || !d.name.trim() || !d.command.trim()) return;
  if (isAgy(d.command) && d.account.trim() && !agyNamedAccountsSupported) {
    activeTab.value = "general";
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
    activeTab.value = "model";
    toast.error(t(
      "Isi setiap provider dengan ID huruf kecil, angka atau tanda hubung, URL dasar HTTP(S), dan minimal satu model.",
      "Enter a lowercase provider ID using letters, numbers or hyphens, an HTTP(S) base URL, and at least one model.",
    ));
    return;
  }
  if (new Set(providers.map(provider => provider.id)).size !== providers.length) {
    activeTab.value = "model";
    toast.error(t("ID provider harus unik.", "Provider IDs must be unique."));
    return;
  }
  if (providerKind) {
    for (const row of customProviderRows.value) {
      const key = row.apiKey.trim();
      if (key) env[customProviderKey(providerKind, row.id.trim())] = key;
    }
  }
  const jcodeDefaultProvider = providerKind === "JCODE"
    ? customProviderRows.value.find(row => row.rowId === d.jcodeDefaultRow
      && providerModels(row.models).includes(defaultModel))?.id.trim()
    : undefined;
  if (isPi(d.command) && defaultModel.endsWith("/")) {
    defaultModel = "";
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
      ...(isOpenCode(d.command) && d.legacyOpenCodeProviders.length && { openCodeProviders: d.legacyOpenCodeProviders }),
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

function rowActions(profile: AgentProfile, command: string, installed?: string | null) {
  return [
    { key: "edit", label: t("Edit agent", "Edit agent"), icon: Pencil, run: () => edit(profile) },
    ...(verifyUrls[profile.id] ? [{
      key: "verify", label: t("Verifikasi akun", "Verify account"), icon: ShieldAlert,
      disabled: verifying.value === profile.id, run: () => verify(profile),
    }] : []),
    ...(isAgy(profile.command) || (profile.account && hasAccount(profile.command)) || isVibe(profile.command) || isDefaultMcode(profile.command) || needsLogin(profile) ? [{
      key: "login", label: t("Masuk", "Sign in"), icon: LogIn,
      disabled: isDefaultMcode(profile.command) && (!installed || updating.value === command), run: () => login(profile),
    }] : []),
    { key: "delete", label: t("Hapus agent", "Delete agent"), icon: Trash2, destructive: true, run: () => remove(profile) },
  ];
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
    <div ref="agentTable" class="workspace-table">
      <div class="workspace-table-toolbar justify-between">
        <div class="flex min-w-0 flex-wrap items-center gap-2">
          <TableSearch v-model="query" :label="t('Cari agent', 'Search agents')" />
        </div>
        <div class="ms-auto flex flex-wrap items-center justify-end gap-2">
          <AppTooltip v-if="profiles.length" :text="t('Cek pembaruan agent', 'Check for agent updates')">
            <Button
              variant="ghost"
              size="icon"
              class="transition-colors"
              :disabled="checkingVersions.size > 0 || !!updating"
              :aria-label="t('Cek pembaruan agent', 'Check for agent updates')"
              @click="refreshVersions"
            ><SpinIcon :spinning="checkingVersions.size > 0"><RefreshCw /></SpinIcon></Button>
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
          <TableHead :class="showInlineActions ? 'w-[14%]' : 'w-[22%]'">{{ t("Versi", "Version") }}</TableHead>
          <TableHead :class="showInlineActions ? 'w-[28%]' : 'w-[38%]'">{{ t("Sisa kuota", "Quota left") }}</TableHead>
          <TableHead class="pe-5 text-right" :class="showInlineActions ? 'w-[22rem]' : 'w-20'">{{ t("Aksi", "Actions") }}</TableHead>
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
            <span class="flex items-start gap-3">
              <AppTooltip :text="item.version && !item.version.installed ? t('Belum terpasang', 'Not installed') : undefined"><span class="mt-0.5 grid size-8 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground" :class="{ 'opacity-50 grayscale': item.version && !item.version.installed }"><AgentLogo :name="item.p.name" :command="item.p.command" class="size-[18px]" /></span></AppTooltip>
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
                <span v-if="(item.p.account && hasAccount(item.p.command)) || effectiveGroup(item.p) || item.p.bypass || item.p.envKeys?.length" class="mt-0.5 flex flex-wrap gap-1">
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
          <TableCell class="py-2.5"><AgentQuota :profile="item.p" :refresh="refreshKey[item.p.id]" dash @verify="(url) => setVerify(item.p.id, url)" /></TableCell>
          <TableCell class="pe-5 text-right">
            <div v-if="showInlineActions" class="flex flex-wrap items-center justify-end gap-2">
              <Button
                v-for="action in rowActions(item.p, item.command, item.version?.installed)" :key="action.key"
                type="button" variant="outline" size="sm"
                :class="action.destructive && 'text-destructive hover:text-destructive'"
                :disabled="action.disabled"
                :aria-label="`${action.label} · ${item.p.name}`"
                @click="action.run"
              >
                <component :is="action.icon" />{{ action.label }}
              </Button>
            </div>
            <DropdownMenu v-else>
              <DropdownMenuTrigger as-child>
                <Button variant="ghost" size="icon-sm" :aria-label="t(`Aksi untuk ${item.p.name}`, `Actions for ${item.p.name}`)"><Ellipsis /></Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem
                  v-for="action in rowActions(item.p, item.command, item.version?.installed)" :key="action.key"
                  :variant="action.destructive ? 'destructive' : 'default'"
                  :disabled="action.disabled" @select="action.run"
                >
                  <component :is="action.icon" />{{ action.label }}
                </DropdownMenuItem>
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
      <DialogContent
        :aria-describedby="undefined"
        class="[--dialog-top:calc(var(--app-header-height)+1.5rem)] max-h-[calc(100dvh-var(--app-header-height)-3rem)] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-2xl"
      >
        <form v-if="draft" class="flex max-h-[calc(100dvh-var(--app-header-height)-3rem-2px)] min-w-0 flex-col" @submit.prevent="save">
          <DialogHeader class="shrink-0 flex-row items-center gap-3 border-b px-6 pt-4 pr-14 pb-3 text-left">
            <span class="grid size-9 shrink-0 place-items-center rounded-lg border bg-muted/40">
              <AgentLogo :name="draft.name || 'Agent'" :command="draft.command" class="size-5" />
            </span>
            <div class="flex min-w-0 flex-wrap items-center gap-2">
              <DialogTitle class="p-0!">{{ isNew ? t("Tambah agent", "Add agent") : t("Edit agent", "Edit agent") }}</DialogTitle>
              <Badge v-if="runtimeLabel" variant="secondary" class="px-2 py-0.5 text-[11px] font-medium">
                {{ runtimeLabel }}
              </Badge>
            </div>
          </DialogHeader>

          <Tabs v-model="activeTab" class="flex min-h-0 flex-1 flex-col">
            <div class="shrink-0 border-b bg-muted/20 px-6 py-2.5">
              <TabsList class="grid w-full grid-cols-3">
                <TabsTrigger value="general" class="gap-1.5 text-xs sm:text-sm">
                  <Settings2 class="size-3.5" aria-hidden="true" />
                  <span>{{ t("Umum", "General") }}</span>
                </TabsTrigger>
                <TabsTrigger v-if="!editingPi && !editingOpenCode" value="model" class="gap-1.5 text-xs sm:text-sm">
                  <Cpu class="size-3.5" aria-hidden="true" />
                  <span>{{ t("Model & Provider", "Model & Provider") }}</span>
                  <Badge
                    v-if="providerAgent && customProviderRows.length"
                    variant="secondary"
                    class="ml-0.5 h-4 min-w-4 px-1 text-[10px]"
                  >
                    {{ customProviderRows.length }}
                  </Badge>
                </TabsTrigger>
                <TabsTrigger v-if="editingPi" value="pi-providers" class="gap-1.5 text-xs sm:text-sm">
                  <Server class="size-3.5" aria-hidden="true" />
                  <span>{{ t("Provider Pi", "Pi Providers") }}</span>
                  <Badge
                    v-if="piConfiguredEntries.length"
                    variant="secondary"
                    class="ml-0.5 h-4 min-w-4 px-1 text-[10px]"
                  >
                    {{ piConfiguredEntries.length }}
                  </Badge>
                </TabsTrigger>
                <TabsTrigger v-if="editingOpenCode" value="opencode-providers" class="gap-1.5 text-xs sm:text-sm">
                  <Server class="size-3.5" aria-hidden="true" />
                  <span>{{ t("Provider OpenCode", "OpenCode Providers") }}</span>
                  <Badge
                    v-if="openCodeProviderCount"
                    variant="secondary"
                    class="ml-0.5 h-4 min-w-4 px-1 text-[10px]"
                  >
                    {{ openCodeProviderCount }}
                  </Badge>
                </TabsTrigger>
                <TabsTrigger value="advanced" class="gap-1.5 text-xs sm:text-sm">
                  <Shield class="size-3.5" aria-hidden="true" />
                  <span>{{ t("Lanjutan", "Advanced") }}</span>
                  <Badge
                    v-if="visibleEnvCount"
                    variant="secondary"
                    class="ml-0.5 h-4 min-w-4 px-1 text-[10px]"
                  >
                    {{ visibleEnvCount }}
                  </Badge>
                  <span
                    v-if="draft.bypass"
                    class="size-1.5 rounded-full bg-amber-500"
                    :aria-label="t('Bypass aktif', 'Bypass enabled')"
                  />
                </TabsTrigger>
              </TabsList>
            </div>

            <div class="min-h-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain px-6 pt-4 pb-5 wrap-anywhere">
              <TabsContent value="general" class="mt-0 space-y-4">
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  <Field class="gap-1.5">
                    <FieldLabel for="agent-name">{{ t("Nama", "Name") }}</FieldLabel>
                    <Input id="agent-name" v-model="draft.name" required placeholder="Claude" />
                  </Field>
                  <Field class="gap-1.5">
                    <FieldLabel for="agent-group">{{ t("Grup", "Group") }}</FieldLabel>
                    <GroupPicker id="agent-group" v-model="draft.group" :groups="groupNames" />
                    <FieldDescription v-if="hasAccount(draft.command)" class="text-xs">
                      {{ t("Kosongkan untuk grup otomatis.", "Leave empty for automatic grouping.") }}
                    </FieldDescription>
                  </Field>
                </div>

                <Field class="gap-1.5">
                  <FieldLabel for="agent-command">{{ t("Perintah", "Command") }}</FieldLabel>
                  <Input
                    id="agent-command"
                    v-model="draft.command"
                    required
                    class="font-mono text-xs sm:text-sm"
                    spellcheck="false"
                    :aria-describedby="isNew ? 'agent-command-help' : undefined"
                    placeholder="npx -y @agentclientprotocol/claude-agent-acp"
                  />
                  <FieldDescription v-if="isNew" id="agent-command-help" class="text-xs">
                    {{ t("Perintah ACP lewat stdio.", "ACP command over stdio.") }}
                  </FieldDescription>
                </Field>

                <Field class="gap-1.5">
                  <FieldLabel for="agent-cwd">{{ t("Folder kerja bawaan", "Default working folder") }}</FieldLabel>
                  <div class="flex gap-2">
                    <Input id="agent-cwd" v-model="draft.cwd" class="font-mono text-xs sm:text-sm" spellcheck="false" :placeholder="t('Kosong = folder home', 'Empty = home folder')" />
                    <Button type="button" variant="outline" class="shrink-0" @click="pickFolder">
                      <FolderOpen />{{ t("Pilih", "Browse") }}
                    </Button>
                  </div>
                </Field>

                <div v-if="hasAccount(draft.command)" class="rounded-lg border bg-muted/20 p-3.5">
                  <Field class="gap-1.5">
                    <FieldLabel for="agent-account" class="gap-1.5">
                      <CircleUser class="size-3.5 text-muted-foreground" aria-hidden="true" />
                      {{ isCodex(draft.command) ? t("Akun Codex", "Codex account") : isVibe(draft.command) ? t("Akun Vibe", "Vibe account") : t("Akun Antigravity", "Antigravity account") }}
                    </FieldLabel>
                    <Input
                      id="agent-account"
                      v-model="draft.account"
                      spellcheck="false"
                      :placeholder="isCodex(draft.command) ? t('Kosong = akun bawaan (~/.codex)', 'Empty = default account (~/.codex)') : isVibe(draft.command) ? t('Kosong = akun bawaan (~/.vibe)', 'Empty = default account (~/.vibe)') : t('Kosong = akun bawaan agy', 'Empty = agy default account')"
                    />
                    <FieldDescription class="text-xs">
                      {{ isCodex(draft.command)
                        ? t("Tiap nama akun punya login ChatGPT sendiri (CODEX_HOME terpisah, config.toml ikut ~/.codex). Setelah disimpan, klik Login di tabel untuk masuk.", "Each account name has its own ChatGPT sign-in (separate CODEX_HOME, config.toml follows ~/.codex). After saving, click Login in the table to sign in.")
                        : isVibe(draft.command)
                        ? t("Tiap nama akun punya login Mistral sendiri (VIBE_HOME terpisah, config.toml ikut ~/.vibe). Setelah disimpan, klik Login di tabel untuk masuk.", "Each account name has its own Mistral sign-in (separate VIBE_HOME, config.toml follows ~/.vibe). After saving, click Login in the table to sign in.")
                        : !agyNamedAccountsSupported ? agyNamedAccountMessage()
                        : t("Tiap nama akun punya login Google sendiri. Setelah disimpan, klik Login di tabel untuk masuk.", "Each account name has its own Google sign-in. After saving, click Login in the table to sign in.") }}
                    </FieldDescription>
                  </Field>
                </div>
              </TabsContent>

              <TabsContent v-if="!editingPi && !editingOpenCode" value="model" class="mt-0 space-y-4">
                <Field class="gap-1.5">
                  <FieldLabel for="agent-default-model">{{ t("Model default", "Default model") }}</FieldLabel>
                  <Input
                    id="agent-default-model"
                    v-model="draft.defaultModel"
                    class="font-mono text-xs sm:text-sm"
                    spellcheck="false"
                    aria-describedby="agent-default-model-help"
                    :placeholder="t('Ikuti pilihan agent', 'Use the agent default')"
                  />
                  <FieldDescription id="agent-default-model-help" class="text-xs">
                    {{ t("Gunakan ID model atau klik bintang di chat.", "Use a model ID or click the star in chat.") }}
                  </FieldDescription>
                </Field>

                <div v-if="providerAgent" class="space-y-3 border-t pt-4">
                  <div class="flex flex-wrap items-start justify-between gap-2">
                    <div class="space-y-0.5">
                      <p class="text-sm font-medium">{{ t("Provider kustom Jcode", "Custom Jcode providers") }}</p>
                      <FieldDescription class="text-xs">{{ t("Tambahkan endpoint yang kompatibel dengan OpenAI Chat Completions.", "Add OpenAI Chat Completions-compatible endpoints.") }}</FieldDescription>
                      <FieldDescription v-if="customProviderRows.length" class="text-xs">
                        {{ t("Untuk berpindah provider, jadikan model provider tersebut sebagai default lalu buka ulang sesi.", "To switch providers, set a model from that provider as the default and restart the session.") }}
                      </FieldDescription>
                    </div>
                    <Button type="button" variant="outline" size="sm" @click="addCustomProvider">
                      <Plus />{{ t("Tambah provider", "Add provider") }}
                    </Button>
                  </div>
                  <div
                    v-if="!customProviderRows.length"
                    class="rounded-lg border border-dashed bg-muted/20 px-4 py-5 text-center text-xs text-muted-foreground"
                  >
                    {{ t("Belum ada provider kustom.", "No custom providers yet.") }}
                  </div>
                  <div v-else class="space-y-3">
                    <AgentProviderFields
                      v-for="(row, index) in customProviderRows" :key="row.rowId"
                      v-model="customProviderRows[index]!"
                      :default-model="draft.jcodeDefaultRow === row.rowId ? draft.defaultModel.trim() : undefined"
                      @remove="removeCustomProvider(index)"
                      @set-default="setCustomDefault(row, $event)"
                    />
                  </div>
                </div>
              </TabsContent>

              <TabsContent
                v-if="editingOpenCode"
                value="opencode-providers"
                force-mount
                class="mt-0 space-y-4 data-[state=inactive]:hidden"
              >
                <OpenCodeProvidersTab
                  :profile-id="draft.id"
                  :cwd="draft.cwd"
                  :default-model="draft.defaultModel"
                  :env="draft.env"
                  :legacy-providers="draft.legacyOpenCodeProviders"
                  @update:default-model="draft.defaultModel = $event"
                  @set-env="(key, value) => void persistDraftEnvVar(key, value)"
                  @form-open="openCodeFormOpen = $event"
                  @count="openCodeProviderCount = $event"
                  @run="emit('run', $event)"
                  @clear-legacy="draft.legacyOpenCodeProviders = []"
                />
              </TabsContent>

              <TabsContent v-if="editingPi" value="pi-providers" class="mt-0 space-y-4">
                <p v-if="piConfigError" role="status" class="rounded-md bg-destructive/10 px-3 py-2 text-xs text-destructive">
                  {{ piConfigError }}
                </p>

                <section v-if="piProviderFormMode" class="space-y-3 rounded-lg border bg-card p-4">
                  <div class="flex items-center justify-between gap-2">
                    <p class="text-sm font-medium">
                      {{ piProviderFormMode === "add"
                        ? t("Tambah provider Pi baru", "Add new Pi provider")
                        : t(`Edit provider Pi: ${piProviderForm.id}`, `Edit Pi provider: ${piProviderForm.id}`) }}
                    </p>
                    <Button type="button" variant="ghost" size="icon-xs" :aria-label="t('Kembali ke daftar', 'Back to list')" :disabled="savingPiProvider" @click="closePiProviderForm">
                      <X />
                    </Button>
                  </div>
                  <div class="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
                    <Field class="gap-1.5">
                      <FieldLabel for="pi-form-id">{{ t("ID provider", "Provider ID") }}</FieldLabel>
                      <Input
                        id="pi-form-id"
                        v-model="piProviderForm.id"
                        class="font-mono"
                        spellcheck="false"
                        placeholder="my-provider"
                        :disabled="piProviderFormMode === 'edit'"
                        @keydown.enter.prevent
                      />
                    </Field>
                    <Field class="gap-1.5">
                      <FieldLabel for="pi-form-api">{{ t("Protokol API", "API protocol") }}</FieldLabel>
                      <Select v-model="piProviderForm.api">
                        <SelectTrigger id="pi-form-api" class="w-full"><SelectValue class="block! min-w-0 truncate" /></SelectTrigger>
                        <SelectContent>
                          <SelectItem v-for="opt in piProviderApiOptions" :key="opt.value" :value="opt.value">{{ opt.label }}</SelectItem>
                        </SelectContent>
                      </Select>
                    </Field>
                    <Field class="gap-1.5 sm:col-span-2">
                      <FieldLabel for="pi-form-url">{{ t("URL dasar", "Base URL") }}</FieldLabel>
                      <Input
                        id="pi-form-url"
                        v-model="piProviderForm.baseUrl"
                        class="font-mono"
                        spellcheck="false"
                        :placeholder="piProviderFormMode === 'edit' && !piProviderForm.hadBaseUrl ? t('Opsional (gunakan URL bawaan Pi)', 'Optional (use Pi built-in URL)') : piProviderUrlPlaceholder"
                        @keydown.enter.prevent
                      />
                    </Field>
                    <Field class="gap-1.5" :class="piProviderForm.auth !== 'profile' && 'sm:col-span-2'">
                      <FieldLabel for="pi-form-auth">{{ t("Autentikasi", "Authentication") }}</FieldLabel>
                      <Select v-model="piProviderForm.auth">
                        <SelectTrigger id="pi-form-auth" class="w-full"><SelectValue class="block! min-w-0 truncate" /></SelectTrigger>
                        <SelectContent>
                          <SelectItem v-if="piProviderFormMode === 'edit' && piProviderForm.hadCustomAuth" value="keep">
                            {{ t("Pertahankan autentikasi saat ini", "Keep current authentication") }}
                          </SelectItem>
                          <SelectItem value="profile">{{ t("API key di profil Vanta", "API key in Vanta profile") }}</SelectItem>
                          <SelectItem value="piLogin">{{ t("API key di Pi", "API key in Pi") }}</SelectItem>
                          <SelectItem value="none">{{ t("Endpoint tanpa autentikasi", "Endpoint without authentication") }}</SelectItem>
                        </SelectContent>
                      </Select>
                    </Field>
                    <Field v-if="piProviderForm.auth === 'profile'" class="min-w-0 gap-1.5">
                      <FieldLabel for="pi-form-api-key" class="block! max-w-full truncate">
                        {{ piFormEnvKey || "API key" }}
                      </FieldLabel>
                      <PasswordInput
                        id="pi-form-api-key"
                        v-model="piProviderForm.apiKey"
                        autocomplete="off"
                        :placeholder="t('Opsional (disimpan di profil)', 'Optional (saved in profile)')"
                      />
                    </Field>
                    <Field class="gap-1.5 sm:col-span-2">
                      <div class="flex flex-wrap items-center justify-between gap-2">
                        <FieldLabel for="pi-form-models">{{ t("ID model (opsional, satu per baris)", "Model IDs (optional, one per line)") }}</FieldLabel>
                        <Button
                          type="button"
                          variant="outline"
                          size="xs"
                          :disabled="!providerBaseUrl(piProviderForm.baseUrl) || fetchingPiModels || savingPiProvider"
                          @click="fetchPiProviderModels"
                        >
                          <LoaderCircle v-if="fetchingPiModels" class="animate-spin" />
                          <RefreshCw v-else />
                          {{ fetchingPiModels ? t("Mengambil…", "Fetching…") : t("Ambil model dari API", "Fetch models from API") }}
                        </Button>
                      </div>
                      <Textarea
                        id="pi-form-models"
                        v-model="piProviderForm.models"
                        class="max-h-[calc(7*1.25rem+1rem+2px)] overflow-y-auto overscroll-contain font-mono leading-5"
                        rows="3"
                        spellcheck="false"
                        :placeholder="t('Opsional — isi manual atau klik Ambil model dari API', 'Optional — enter manually or click Fetch models from API')"
                      />
                      <p v-if="piFetchError" role="status" class="text-xs text-destructive">{{ piFetchError }}</p>
                      <div v-if="fetchedPiModels.length" class="space-y-2 rounded-md border bg-muted/20 p-2.5">
                        <div class="flex flex-wrap items-center justify-between gap-1.5">
                          <span class="text-xs font-medium text-muted-foreground">{{ piFetchNotice }}</span>
                          <div class="flex items-center gap-1">
                            <Button type="button" variant="ghost" size="xs" @click="selectAllFetchedPiModels">
                              {{ t("Pilih semua", "Select all") }}
                            </Button>
                            <Button
                              v-if="piFormSelectedModels.size"
                              type="button"
                              variant="ghost"
                              size="xs"
                              @click="clearPiFormModels"
                            >
                              {{ t("Kosongkan", "Clear") }}
                            </Button>
                            <Button
                              type="button"
                              variant="ghost"
                              size="icon-xs"
                              :aria-label="t('Tutup daftar model', 'Close model list')"
                              @click="resetPiModelFetch"
                            >
                              <X />
                            </Button>
                          </div>
                        </div>
                        <Input
                          v-if="fetchedPiModels.length > 8"
                          v-model="piModelSearch"
                          class="h-8 text-xs"
                          :placeholder="t('Filter model…', 'Filter models…')"
                          @keydown.enter.prevent
                        />
                        <div class="flex max-h-36 flex-wrap gap-1.5 overflow-y-auto overscroll-contain pr-0.5">
                          <Button
                            v-for="model in filteredFetchedPiModels"
                            :key="model.id"
                            type="button"
                            size="xs"
                            :variant="piFormSelectedModels.has(model.id) ? 'default' : 'outline'"
                            class="h-6 max-w-full gap-1 px-2 font-mono text-[11px]"
                            :title="model.contextWindow ? `${model.id} · ${t('Konteks', 'Context')}: ${model.contextWindow.toLocaleString()}` : model.id"
                            @click="toggleFetchedPiModel(model.id)"
                          >
                            <Check v-if="piFormSelectedModels.has(model.id)" class="size-3 shrink-0" aria-hidden="true" />
                            <span class="truncate">{{ model.id }}</span>
                            <span v-if="model.contextWindow" class="shrink-0 opacity-70">{{ formatPiContextWindow(model.contextWindow) }}</span>
                          </Button>
                        </div>
                      </div>
                      <div v-if="piFormSelectedModelList.length" class="space-y-2 rounded-md border bg-muted/15 p-2.5">
                        <div class="flex flex-wrap items-center justify-between gap-2">
                          <span class="text-xs font-medium text-muted-foreground">
                            {{ t("Context window & max output per model", "Context window & max output per model") }}
                          </span>
                          <Input
                            v-if="piFormSelectedModelList.length > 6"
                            v-model="piSelectedModelSearch"
                            class="h-7 w-44 text-xs"
                            :placeholder="t('Filter model terpilih…', 'Filter selected models…')"
                            @keydown.enter.prevent
                          />
                        </div>
                        <div class="max-h-44 space-y-1.5 overflow-y-auto overscroll-contain pr-0.5">
                          <div
                            v-for="modelId in filteredSelectedPiModels"
                            :key="modelId"
                            class="grid grid-cols-[minmax(0,1fr)_6.5rem_6rem] items-center gap-2"
                          >
                            <span class="truncate font-mono text-xs" :title="modelId">{{ modelId }}</span>
                            <Input
                              :model-value="piProviderForm.modelDetails[modelId]?.contextWindow ?? ''"
                              type="text"
                              inputmode="numeric"
                              class="h-7 px-2 font-mono text-xs tabular-nums"
                              placeholder="128000"
                              :aria-label="t(`Context window untuk ${modelId}`, `Context window for ${modelId}`)"
                              @update:model-value="setPiModelLimit(modelId, 'contextWindow', $event)"
                              @keydown.enter.prevent
                            />
                            <Input
                              :model-value="piProviderForm.modelDetails[modelId]?.maxTokens ?? ''"
                              type="text"
                              inputmode="numeric"
                              class="h-7 px-2 font-mono text-xs tabular-nums"
                              placeholder="16384"
                              :aria-label="t(`Max output token untuk ${modelId}`, `Max output tokens for ${modelId}`)"
                              @update:model-value="setPiModelLimit(modelId, 'maxTokens', $event)"
                              @keydown.enter.prevent
                            />
                          </div>
                        </div>
                        <p class="text-[11px] text-muted-foreground">
                          {{ t("Kolom kiri: context window (default Pi 128000), kolom kanan: max output tokens (default Pi 16384). Otomatis terisi saat Ambil model dari API jika server menyertakannya.", "Left: context window (Pi default 128000), right: max output tokens (Pi default 16384). Auto-filled by Fetch models from API when provided by the server.") }}
                        </p>
                      </div>
                    </Field>
                  </div>
                  <FieldDescription class="text-xs">
                    {{ piProviderFormMode === "add"
                      ? t("Provider langsung ditambahkan ke models.json dan tersedia bagi profil yang memakai folder Pi ini.", "The provider is saved immediately to models.json and is available to profiles using this Pi directory.")
                      : t("Perubahan langsung disimpan ke models.json tanpa menghapus komentar atau pengaturan tambahan lain.", "Changes are saved directly to models.json while keeping comments and other custom settings intact.") }}
                  </FieldDescription>
                  <p v-if="piProviderFormError" role="status" class="text-xs text-destructive">{{ piProviderFormError }}</p>
                  <div class="flex justify-end gap-2 pt-1">
                    <Button type="button" size="sm" variant="outline" class="transition-colors" :disabled="savingPiProvider" @click="closePiProviderForm">
                      {{ t("Batal", "Cancel") }}
                    </Button>
                    <Button type="button" size="sm" class="transition-colors" :disabled="savingPiProvider || !piConfig" @click="savePiProviderForm">
                      <span class="inline-grid place-items-center">
                        <span class="col-start-1 row-start-1" :class="savingPiProvider && 'invisible'">
                          {{ piProviderFormMode === "add" ? t("Simpan ke Pi", "Save to Pi") : t("Simpan perubahan", "Save changes") }}
                        </span>
                        <LoaderCircle v-if="savingPiProvider" class="col-start-1 row-start-1 size-4 animate-spin" aria-hidden="true" />
                      </span>
                    </Button>
                  </div>
                </section>

                <template v-else>
                  <div class="flex flex-wrap items-start justify-between gap-2">
                    <div class="min-w-0 space-y-0.5">
                      <p class="text-sm font-medium">{{ t("Provider Pi (models.json)", "Pi Providers (models.json)") }}</p>
                      <FieldDescription class="text-xs">
                        {{ piConfig
                          ? t(`Disimpan di ${piConfig.agentDir}/models.json dan tersedia bagi profil yang memakai folder Pi ini.`, `Saved in ${piConfig.agentDir}/models.json and shared with profiles using this Pi folder.`)
                          : t("Memuat konfigurasi provider dari folder Pi…", "Loading provider configuration from the Pi folder…") }}
                      </FieldDescription>
                    </div>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      class="shrink-0"
                      :disabled="!piConfig || savingPiProvider"
                      @click="openAddPiProviderForm"
                    >
                      <Plus />{{ t("Tambah provider", "Add provider") }}
                    </Button>
                  </div>

                  <div
                    v-if="!piConfiguredEntries.length && piConfig"
                    class="rounded-lg border border-dashed bg-muted/20 px-4 py-6 text-center text-xs text-muted-foreground"
                  >
                    {{ t("Belum ada provider yang tersimpan di models.json Pi.", "No providers configured in Pi models.json yet.") }}
                  </div>

                  <div v-else-if="piConfiguredEntries.length" class="space-y-2.5">
                    <div
                      v-for="item in piConfiguredEntries"
                      :key="item.id"
                      class="space-y-2 rounded-lg border bg-muted/20 p-3.5 transition-colors"
                    >
                      <div class="flex flex-wrap items-start justify-between gap-2">
                        <div class="min-w-0 space-y-1">
                          <div class="flex flex-wrap items-center gap-1.5">
                            <span class="font-mono text-sm font-semibold">{{ item.id }}</span>
                            <Badge v-if="provider === item.id" variant="default" class="px-1.5 py-0 text-[10px]">
                              {{ t("Aktif", "Active") }}
                            </Badge>
                            <Badge v-if="piApiLabel(item.api)" variant="secondary" class="px-1.5 py-0 text-[10px]">
                              {{ piApiLabel(item.api) }}
                            </Badge>
                            <Badge variant="outline" class="px-1.5 py-0 font-mono text-[10px]">
                              {{ piAuthLabel(item) }}
                            </Badge>
                          </div>
                          <p v-if="item.baseUrl" class="truncate font-mono text-xs text-muted-foreground" :title="item.baseUrl">
                            {{ item.baseUrl }}
                          </p>
                        </div>
                        <div class="flex shrink-0 items-center gap-1">
                          <Button
                            v-if="item.auth === 'piLogin' && !item.id.startsWith('-')"
                            type="button"
                            variant="outline"
                            size="xs"
                            @click="configurePiAuth(item.id)"
                          >
                            <KeyRound />{{ t("Login Pi", "Pi auth") }}
                          </Button>
                          <Button
                            v-if="item.models.length && provider !== item.id"
                            type="button"
                            variant="outline"
                            size="xs"
                            @click="usePiProvider(item.id)"
                          >
                            {{ t("Gunakan", "Use") }}
                          </Button>
                          <Button
                            type="button"
                            variant="outline"
                            size="xs"
                            :disabled="savingPiProvider || !!removingPiProviderId"
                            @click="openEditPiProviderForm(item.id)"
                          >
                            <Pencil />{{ t("Edit", "Edit") }}
                          </Button>
                          <Button
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            class="text-muted-foreground hover:text-destructive"
                            :aria-label="t(`Hapus provider ${item.id}`, `Remove provider ${item.id}`)"
                            :disabled="savingPiProvider || !!removingPiProviderId"
                            @click="removePiProvider(item.id)"
                          >
                            <LoaderCircle v-if="removingPiProviderId === item.id" class="animate-spin" />
                            <Trash2 v-else />
                          </Button>
                        </div>
                      </div>

                      <div v-if="item.models.length" class="flex flex-wrap gap-1">
                        <Button
                          v-for="modelId in item.models.slice(0, 10)"
                          :key="modelId"
                          type="button"
                          size="xs"
                          :variant="draft.defaultModel.trim() === `${item.id}/${modelId}` ? 'default' : 'secondary'"
                          class="h-5 max-w-full gap-1 px-1.5 font-mono text-[11px] font-normal"
                          :title="piModelTooltip(item, modelId)"
                          @click="usePiProvider(item.id, modelId)"
                        >
                          <span class="truncate">{{ modelId }}</span>
                          <span v-if="item.modelDetails?.[modelId]?.contextWindow" class="shrink-0 opacity-65">
                            {{ formatPiContextWindow(item.modelDetails[modelId]!.contextWindow) }}
                          </span>
                        </Button>
                        <Badge
                          v-if="item.models.length > 10"
                          variant="outline"
                          class="h-5 px-1.5 font-mono text-[11px] font-normal text-muted-foreground"
                          :title="t(`Total ${item.models.length} model`, `${item.models.length} models total`)"
                        >
                          10+
                        </Badge>
                      </div>
                    </div>
                  </div>
                </template>
              </TabsContent>

              <TabsContent value="advanced" class="mt-0 space-y-5">
                <section class="space-y-2.5">
                  <div class="flex items-center justify-between gap-2">
                    <div class="flex items-center gap-2">
                      <h3 class="text-sm font-medium">{{ t("Variabel lingkungan", "Environment variables") }}</h3>
                      <Badge v-if="visibleEnvCount" variant="secondary" class="px-1.5 py-0 text-[11px]">
                        {{ visibleEnvCount }}
                      </Badge>
                    </div>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      aria-describedby="agent-env-help"
                      @click="draft.env.push({ key: '', value: '' })"
                    >
                      <Plus />{{ t("Tambah variabel", "Add variable") }}
                    </Button>
                  </div>

                  <div
                    v-if="!visibleEnvCount"
                    class="rounded-lg border border-dashed bg-muted/20 px-4 py-4 text-center"
                  >
                    <p class="text-xs text-muted-foreground">
                      {{ t("Belum ada variabel lingkungan.", "No environment variables configured.") }}
                    </p>
                    <p id="agent-env-help" class="mt-0.5 text-xs text-muted-foreground/80">
                      {{ t("Nilai dienkripsi jika kata sandi utama diatur.", "Values are encrypted when a master password is set.") }}
                    </p>
                  </div>

                  <div v-else class="space-y-2">
                    <div class="hidden grid-cols-[minmax(0,2fr)_minmax(0,3fr)_2.25rem] gap-2 px-1 text-[11px] font-medium text-muted-foreground sm:grid">
                      <span>{{ t("Nama", "Name") }}</span>
                      <span>{{ t("Nilai", "Value") }}</span>
                      <span />
                    </div>
                    <div
                      v-for="(e, i) in draft.env"
                      :key="i"
                      class="grid grid-cols-1 gap-2 sm:grid-cols-[minmax(0,2fr)_minmax(0,3fr)_2.25rem] sm:items-center"
                    >
                      <Input
                        v-model="e.key"
                        class="font-mono text-xs sm:text-sm"
                        spellcheck="false"
                        placeholder="API_KEY"
                        :aria-label="t('Nama variabel', 'Variable name')"
                      />
                      <div class="flex items-center gap-2 sm:contents">
                        <InputGroup class="min-w-0 flex-1">
                          <InputGroupInput
                            v-model="e.value"
                            :type="revealedEnv.has(i) ? 'text' : 'password'"
                            class="font-mono text-xs sm:text-sm"
                            autocomplete="off"
                            :placeholder="t('Nilai', 'Value')"
                            :aria-label="t('Nilai', 'Value')"
                          />
                          <InputGroupAddon align="inline-end">
                            <InputGroupButton
                              type="button"
                              size="icon-xs"
                              :aria-label="revealedEnv.has(i) ? t('Sembunyikan nilai', 'Hide value') : t('Tampilkan nilai', 'Show value')"
                              @click="toggleEnvReveal(i)"
                            >
                              <EyeOff v-if="revealedEnv.has(i)" />
                              <Eye v-else />
                            </InputGroupButton>
                          </InputGroupAddon>
                        </InputGroup>
                        <Button
                          type="button"
                          variant="ghost"
                          size="icon"
                          class="shrink-0 text-muted-foreground hover:text-destructive"
                          :aria-label="t('Hapus variabel', 'Remove variable')"
                          @click="removeEnvVar(i)"
                        >
                          <Trash2 class="size-4" />
                        </Button>
                      </div>
                    </div>
                    <FieldDescription id="agent-env-help" class="text-xs">
                      {{ t("Nilai dienkripsi jika kata sandi utama diatur.", "Values are encrypted when a master password is set.") }}
                    </FieldDescription>
                  </div>
                </section>

                <section
                  class="rounded-lg border p-3.5 transition-colors"
                  :class="draft.bypass ? 'border-amber-500/40 bg-amber-500/5' : 'bg-muted/20'"
                >
                  <SwitchField
                    id="agent-bypass"
                    v-model="draft.bypass"
                    :label="t('Izinkan semua aksi (bypass)', 'Allow all actions (bypass)')"
                    :description="t('Aktifkan akses penuh jika didukung dan setujui izin otomatis. Gunakan hanya di folder tepercaya.', 'Enable full access where supported and auto-approve permissions. Use only in trusted folders.')"
                  />
                </section>
              </TabsContent>
            </div>
          </Tabs>

          <DialogFooter v-if="!(activeTab === 'pi-providers' && piProviderFormMode) && !(activeTab === 'opencode-providers' && openCodeFormOpen)" class="m-0! shrink-0 items-center py-2!">
            <Badge
              v-if="draft.bypass"
              variant="outline"
              class="gap-1 border-amber-500/40 bg-amber-500/10 text-amber-600 sm:mr-auto dark:text-amber-400"
            >
              <ShieldAlert class="size-3" aria-hidden="true" />
              {{ t("Bypass aktif", "Bypass enabled") }}
            </Badge>
            <Button type="button" variant="outline" size="sm" class="min-h-8! transition-colors" @click="draft = null">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" size="sm" class="min-h-8! transition-colors" :disabled="busy || !draft.name.trim() || !draft.command.trim()">
              <span class="inline-grid place-items-center">
                <span class="col-start-1 row-start-1" :class="busy && 'invisible'">{{ t("Simpan", "Save") }}</span>
                <LoaderCircle v-if="busy" class="col-start-1 row-start-1 size-4 animate-spin" aria-hidden="true" />
              </span>
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  </section>
</template>
