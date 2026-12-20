<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import { Check, KeyRound, LoaderCircle, Pencil, Plus, RefreshCw, Trash2, X } from "@lucide/vue";
import PasswordInput from "@/components/PasswordInput.vue";
import SpinIcon from "@/components/SpinIcon.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { providerBaseUrl, providerKey as customProviderKey, providerModels, type AgentProvider } from "@/lib/agentProviders";
import { confirm } from "@/lib/confirm";
import { t } from "@/lib/i18n";
import {
  openCodeDefaultEnvKey,
  openCodeProvider,
  openCodeSdkLabel,
  type OpenCodeConfiguredProvider,
  type OpenCodeDiscoveredProvider,
  type OpenCodeFetchedModel,
  type OpenCodeModelDetails,
  type OpenCodeProviderConfig,
} from "@/lib/openCodeProviders";
import { formatPiContextWindow } from "@/lib/piProviders";

const props = defineProps<{
  profileId: string;
  cwd: string;
  defaultModel: string;
  env: { key: string; value: string }[];
  legacyProviders?: AgentProvider[];
}>();

const emit = defineEmits<{
  "update:defaultModel": [value: string];
  "set-env": [key: string, value: string];
  "form-open": [open: boolean];
  count: [count: number];
  run: [command: string];
  "clear-legacy": [];
}>();

const envMap = computed(() =>
  Object.fromEntries(props.env.filter((e) => e.key.trim()).map((e) => [e.key.trim(), e.value])),
);

const activeProvider = computed(() => openCodeProvider(props.defaultModel.trim()));
const config = ref<OpenCodeProviderConfig>();
const configError = ref("");
const loadingConfig = ref(false);
let loadSeq = 0;

const expandedProviders = ref<Record<string, boolean>>({});
const providerModelFilter = ref<Record<string, string>>({});

const SDK_DEFAULT = "__default__";
type FormMode = "add" | "edit" | null;
interface FormState {
  id: string;
  name: string;
  npm: string;
  baseUrl: string;
  models: string;
  modelDetails: Record<string, OpenCodeModelDetails>;
  auth: "profile" | "opencodeAuth" | "none" | "keep";
  apiKey: string;
  hadBaseUrl: boolean;
  hadCustomAuth: boolean;
  originalNpm: string | null;
}

const form = ref<FormState>({
  id: "",
  name: "",
  npm: "@ai-sdk/openai-compatible",
  baseUrl: "",
  models: "",
  modelDetails: {},
  auth: "profile",
  apiKey: "",
  hadBaseUrl: false,
  hadCustomAuth: false,
  originalNpm: null,
});

const formMode = ref<FormMode>(null);
const saving = ref(false);
const removingId = ref("");
const migratingLegacy = ref(false);
const formError = ref("");
const fetchingModels = ref(false);
const fetchedModels = ref<OpenCodeFetchedModel[]>([]);
const modelSearch = ref("");
const selectedModelSearch = ref("");
const fetchError = ref("");
const fetchNotice = ref("");

const configuredEntries = computed(() => {
  const discovered = config.value?.discoveredProviders ?? {};
  return Object.entries(config.value?.providers ?? {})
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([id, item]) => ({
      id,
      ...item,
      effectiveModels: item.models.length ? item.models : (discovered[id]?.models ?? []),
    }));
});

const discoveredEntries = computed(() => {
  const configured = config.value?.providers ?? {};
  return Object.entries(config.value?.discoveredProviders ?? {})
    .filter(([id]) => !configured[id])
    .sort(([a], [b]) => a.localeCompare(b))
    .map(([id, item]) => ({ id, ...item }));
});

const totalProviderCount = computed(() => configuredEntries.value.length + discoveredEntries.value.length);

watch(totalProviderCount, (count) => emit("count", count), { immediate: true });
watch(formMode, (mode) => emit("form-open", !!mode), { immediate: true });

const urlPlaceholder = computed(() => {
  if (form.value.npm === "@ai-sdk/anthropic") return "https://api.anthropic.com/v1";
  if (form.value.npm === "@ai-sdk/google") return "https://generativelanguage.googleapis.com/v1beta";
  return "https://api.example.com/v1";
});

const sdkOptions = computed(() => {
  const options: { value: string; label: string }[] = [];
  if (formMode.value === "edit" && !form.value.originalNpm && !form.value.hadBaseUrl) {
    options.push({ value: SDK_DEFAULT, label: t("Bawaan OpenCode", "OpenCode default") });
  }
  options.push(
    { value: "@ai-sdk/openai-compatible", label: "OpenAI Compatible (@ai-sdk/openai-compatible)" },
    { value: "@ai-sdk/openai", label: "OpenAI (@ai-sdk/openai)" },
    { value: "@ai-sdk/anthropic", label: "Anthropic (@ai-sdk/anthropic)" },
    { value: "@ai-sdk/google", label: "Google Generative AI (@ai-sdk/google)" },
  );
  const extra = form.value.originalNpm;
  if (extra && !options.some((opt) => opt.value === extra)) {
    options.push({ value: extra, label: extra });
  }
  return options;
});

const formEnvKey = computed(() => {
  const id = form.value.id.trim();
  if (!id) return "";
  if (formMode.value === "edit") {
    const existingEnv = config.value?.providers[id]?.apiKeyEnv;
    if (existingEnv) return existingEnv;
  }
  return openCodeDefaultEnvKey(id);
});

const selectedModelList = computed(() => providerModels(form.value.models));
const selectedModelSet = computed(() => new Set(selectedModelList.value));

const filteredSelectedModels = computed(() => {
  const q = selectedModelSearch.value.trim().toLowerCase();
  if (!q) return selectedModelList.value;
  return selectedModelList.value.filter((id) => id.toLowerCase().includes(q));
});

const filteredFetchedModels = computed(() => {
  const q = modelSearch.value.trim().toLowerCase();
  if (!q) return fetchedModels.value;
  return fetchedModels.value.filter(
    (model) => model.id.toLowerCase().includes(q) || !!model.name?.toLowerCase().includes(q),
  );
});

function configArgs() {
  return {
    cwd: props.cwd ?? "",
    configPath: envMap.value.OPENCODE_CONFIG ?? null,
    configDir: envMap.value.OPENCODE_CONFIG_DIR ?? null,
    xdgConfigHome: envMap.value.XDG_CONFIG_HOME ?? null,
    xdgDataHome: envMap.value.XDG_DATA_HOME ?? null,
  };
}

function applyConfig(next: OpenCodeProviderConfig) {
  config.value = {
    ...next,
    discoveredProviders: next.discoveredProviders ?? config.value?.discoveredProviders ?? {},
  };
}

async function reloadConfig(clearFirst = false) {
  const seq = ++loadSeq;
  if (clearFirst) config.value = undefined;
  configError.value = "";
  loadingConfig.value = true;
  try {
    const loaded = await invoke<OpenCodeProviderConfig>("opencode_provider_config", configArgs());
    if (seq === loadSeq) config.value = loaded;
  } catch (error) {
    if (seq === loadSeq) configError.value = String(error);
  } finally {
    if (seq === loadSeq) loadingConfig.value = false;
  }
}

function discoveredAuthLabel(item: OpenCodeDiscoveredProvider) {
  if (item.authStored) {
    return item.authType
      ? t(`Auth OpenCode (${item.authType})`, `OpenCode auth (${item.authType})`)
      : t("Auth OpenCode", "OpenCode auth");
  }
  return t("Terdeteksi", "Detected");
}

function isExpandedProvider(id: string) {
  return !!expandedProviders.value[id];
}

function toggleExpandedProvider(id: string) {
  const next = !expandedProviders.value[id];
  expandedProviders.value = { ...expandedProviders.value, [id]: next };
  if (!next && providerModelFilter.value[id]) {
    const copy = { ...providerModelFilter.value };
    delete copy[id];
    providerModelFilter.value = copy;
  }
}

function setProviderFilter(id: string, value: string | number) {
  providerModelFilter.value = { ...providerModelFilter.value, [id]: String(value) };
}

function visibleModelsFor(id: string, models: string[]) {
  if (expandedProviders.value[id]) {
    const q = (providerModelFilter.value[id] ?? "").trim().toLowerCase();
    return q ? models.filter((m) => m.toLowerCase().includes(q)) : models;
  }
  const preview = models.slice(0, 10);
  const current = props.defaultModel.trim();
  const prefix = `${id}/`;
  if (current.startsWith(prefix)) {
    const selectedId = current.slice(prefix.length);
    if (models.includes(selectedId) && !preview.includes(selectedId)) {
      return [selectedId, ...preview.slice(0, 9)];
    }
  }
  return preview;
}

function resetModelFetch() {
  fetchedModels.value = [];
  modelSearch.value = "";
  selectedModelSearch.value = "";
  fetchError.value = "";
  fetchNotice.value = "";
}

function cloneModelDetails(source?: Record<string, OpenCodeModelDetails>): Record<string, OpenCodeModelDetails> {
  const copy: Record<string, OpenCodeModelDetails> = {};
  for (const [id, detail] of Object.entries(source ?? {})) {
    copy[id] = { ...detail, ...(detail.input ? { input: [...detail.input] } : {}) };
  }
  return copy;
}

function setModelLimit(modelId: string, field: "contextWindow" | "maxTokens", value: string | number) {
  const digits = String(value).replace(/[^\d]/g, "");
  const current = { ...(form.value.modelDetails[modelId] ?? {}) };
  if (!digits) {
    delete current[field];
  } else {
    const parsed = Number.parseInt(digits, 10);
    if (Number.isSafeInteger(parsed) && parsed > 0) current[field] = parsed;
    else delete current[field];
  }
  form.value.modelDetails = { ...form.value.modelDetails, [modelId]: current };
}

function modelTooltip(item: OpenCodeConfiguredProvider, modelId: string) {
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

function authLabel(item: OpenCodeConfiguredProvider) {
  if (item.auth === "profile") return item.apiKeyEnv ? `$${item.apiKeyEnv}` : t("API key di profil", "Profile API key");
  if (item.auth === "opencodeAuth") return t("Auth OpenCode / env", "OpenCode auth / env");
  if (item.auth === "none") return t("Tanpa auth", "No auth");
  return t("Auth kustom", "Custom auth");
}

watch(
  () => props.profileId,
  () => {
    formMode.value = null;
    formError.value = "";
    expandedProviders.value = {};
    providerModelFilter.value = {};
    resetModelFetch();
  },
);

watch([() => form.value.baseUrl, () => form.value.npm], () => {
  fetchError.value = "";
});

watch(
  [
    () => props.profileId,
    () => props.cwd,
    () => envMap.value.OPENCODE_CONFIG,
    () => envMap.value.OPENCODE_CONFIG_DIR,
    () => envMap.value.XDG_CONFIG_HOME,
    () => envMap.value.XDG_DATA_HOME,
  ],
  () => {
    void reloadConfig(true);
  },
  { immediate: true },
);

function openAddForm() {
  form.value = {
    id: "",
    name: "",
    npm: "@ai-sdk/openai-compatible",
    baseUrl: "",
    models: "",
    modelDetails: {},
    auth: "profile",
    apiKey: "",
    hadBaseUrl: false,
    hadCustomAuth: false,
    originalNpm: null,
  };
  formMode.value = "add";
  formError.value = "";
  resetModelFetch();
}

function openEditForm(id: string) {
  const existing = config.value?.providers[id];
  if (!existing) return;
  const envKey = existing.apiKeyEnv || openCodeDefaultEnvKey(id);
  form.value = {
    id,
    name: existing.name ?? "",
    npm: existing.npm || (existing.baseUrl ? "@ai-sdk/openai-compatible" : SDK_DEFAULT),
    baseUrl: existing.baseUrl ?? "",
    models: existing.models.join("\n"),
    modelDetails: cloneModelDetails(existing.modelDetails),
    auth: existing.auth === "custom" ? "keep" : existing.auth,
    apiKey: props.env.find((e) => e.key.trim() === envKey)?.value ?? "",
    hadBaseUrl: !!existing.baseUrl,
    hadCustomAuth: existing.auth === "custom",
    originalNpm: existing.npm,
  };
  formMode.value = "edit";
  formError.value = "";
  resetModelFetch();
}

function closeForm() {
  if (saving.value) return;
  formMode.value = null;
  formError.value = "";
  resetModelFetch();
}

function toggleFetchedModel(modelId: string) {
  const current = providerModels(form.value.models);
  const next = current.includes(modelId)
    ? current.filter((id) => id !== modelId)
    : [...current, modelId];
  form.value.models = next.join("\n");
}

function selectAllFetchedModels() {
  const merged = [...new Set([...providerModels(form.value.models), ...filteredFetchedModels.value.map((m) => m.id)])];
  form.value.models = merged.join("\n");
}

function clearFormModels() {
  form.value.models = "";
}

async function fetchProviderModels() {
  const row = form.value;
  if (fetchingModels.value) return;
  const baseUrl = providerBaseUrl(row.baseUrl);
  if (!baseUrl) {
    fetchError.value = t("Isi URL dasar yang valid terlebih dahulu.", "Enter a valid base URL first.");
    return;
  }
  const npm = row.npm === SDK_DEFAULT ? null : row.npm;
  const key = row.auth === "profile" ? row.apiKey.trim() : "";
  fetchingModels.value = true;
  fetchError.value = "";
  fetchNotice.value = "";
  try {
    const models = await invoke<OpenCodeFetchedModel[]>("opencode_fetch_provider_models", {
      ...configArgs(),
      providerId: row.id.trim() || null,
      npm,
      baseUrl,
      apiKey: key || null,
    });
    if (form.value !== row || !formMode.value) return;
    if (!models.length) {
      fetchedModels.value = [];
      fetchError.value = t("API tidak mengembalikan daftar model.", "The API did not return any models.");
      return;
    }
    const nextDetails = { ...row.modelDetails };
    let detectedContextCount = 0;
    for (const model of models) {
      const prev = nextDetails[model.id] ?? {};
      const merged: OpenCodeModelDetails = {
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
    fetchedModels.value = models;
    modelSearch.value = "";
    if (!providerModels(row.models).length && models.length <= 20) {
      row.models = models.map((m) => m.id).join("\n");
    }
    fetchNotice.value = detectedContextCount > 0
      ? t(
        `${models.length} model ditemukan (${detectedContextCount} dengan info context window).`,
        `${models.length} models found (${detectedContextCount} with context window metadata).`,
      )
      : t(`${models.length} model ditemukan dari API.`, `${models.length} models found from API.`);
  } catch (error) {
    if (form.value === row) fetchError.value = String(error);
  } finally {
    fetchingModels.value = false;
  }
}

function useProvider(id: string, modelId?: string) {
  const configuredModels = config.value?.providers[id]?.models ?? [];
  const discoveredModels = config.value?.discoveredProviders?.[id]?.models ?? [];
  const models = configuredModels.length ? configuredModels : discoveredModels;
  const chosen = modelId ?? models[0];
  if (!chosen) return;
  emit("update:defaultModel", `${id}/${chosen}`);
}

function runOpenCodeAuth() {
  emit("run", "opencode auth login");
  toast.info(
    t(
      "Selesaikan login provider OpenCode di terminal.",
      "Complete OpenCode provider sign-in in the terminal.",
    ),
  );
}

async function saveForm() {
  const mode = formMode.value;
  const row = form.value;
  if (!mode || saving.value) return;
  const id = row.id.trim();
  const models = providerModels(row.models);
  const rawUrl = row.baseUrl.trim();
  const baseUrl = rawUrl ? providerBaseUrl(rawUrl) : "";
  if (mode === "add") {
    if (!id) {
      formError.value = t("Isi ID provider.", "Enter a provider ID.");
      return;
    }
    if (!baseUrl) {
      formError.value = t("Isi URL dasar yang valid (http:// atau https://).", "Enter a valid base URL (http:// or https://).");
      return;
    }
  } else if ((row.hadBaseUrl || rawUrl) && !baseUrl) {
    formError.value = t("URL dasar provider tidak valid.", "The provider base URL is invalid.");
    return;
  }

  const modelDetails: Record<string, OpenCodeModelDetails> = {};
  for (const modelId of models) {
    const entry = row.modelDetails[modelId];
    if (!entry) continue;
    const cleaned: OpenCodeModelDetails = {};
    if (entry.name?.trim()) cleaned.name = entry.name.trim();
    if (entry.contextWindow && entry.contextWindow > 0) cleaned.contextWindow = entry.contextWindow;
    if (entry.maxTokens && entry.maxTokens > 0) cleaned.maxTokens = entry.maxTokens;
    if (entry.reasoning !== undefined) cleaned.reasoning = entry.reasoning;
    if (entry.input?.length) cleaned.input = entry.input;
    if (Object.keys(cleaned).length) modelDetails[modelId] = cleaned;
  }

  const args = configArgs();
  saving.value = true;
  formError.value = "";
  try {
    const nextConfig = mode === "add"
      ? await invoke<OpenCodeProviderConfig>("opencode_add_provider", {
        ...args,
        provider: {
          id,
          name: row.name.trim() || null,
          npm: row.npm === SDK_DEFAULT ? null : row.npm,
          baseUrl,
          models,
          modelDetails,
          auth: row.auth,
        },
      })
      : await invoke<OpenCodeProviderConfig>("opencode_update_provider", {
        ...args,
        provider: {
          id,
          name: row.name.trim(),
          npm: row.npm === SDK_DEFAULT ? null : row.npm,
          baseUrl: baseUrl || null,
          models,
          modelDetails,
          auth: row.auth,
        },
      });
    applyConfig(nextConfig);
    const savedEnvKey = nextConfig.providers[id]?.apiKeyEnv;
    if (row.auth === "profile" && savedEnvKey) {
      emit("set-env", savedEnvKey, row.apiKey.trim());
    }
    if (mode === "add" && models.length) {
      useProvider(id, models[0]);
    } else if (mode === "edit" && activeProvider.value === id && models.length) {
      const currentModel = props.defaultModel.trim().slice(id.length + 1);
      if (!models.includes(currentModel)) emit("update:defaultModel", `${id}/${models[0]}`);
    }
    formMode.value = null;
    resetModelFetch();
    toast.success(
      mode === "add"
        ? t("Provider ditambahkan ke opencode.json.", "Provider added to opencode.json.")
        : t("Provider OpenCode diperbarui di opencode.json.", "OpenCode provider updated in opencode.json."),
    );
  } catch (error) {
    if (form.value === row) formError.value = String(error);
  } finally {
    saving.value = false;
  }
}

async function removeProvider(id: string) {
  if (removingId.value || saving.value) return;
  const ok = await confirm({
    title: t(`Hapus provider ${id}?`, `Remove provider ${id}?`),
    description: t(
      "Entri provider akan dihapus dari opencode.json. Profil lain yang memakai konfigurasi OpenCode ini juga terpengaruh.",
      "This provider entry will be removed from opencode.json. Other profiles using this OpenCode config will also be affected.",
    ),
    action: t("Hapus", "Remove"),
    destructive: true,
  });
  if (!ok) return;
  removingId.value = id;
  try {
    const nextConfig = await invoke<OpenCodeProviderConfig>("opencode_remove_provider", {
      ...configArgs(),
      id,
    });
    applyConfig(nextConfig);
    if (formMode.value === "edit" && form.value.id === id) {
      formMode.value = null;
      formError.value = "";
    }
    if (activeProvider.value === id) emit("update:defaultModel", "");
    toast.success(t("Provider dihapus dari opencode.json.", "Provider removed from opencode.json."));
  } catch (error) {
    toast.error(String(error));
  } finally {
    removingId.value = "";
  }
}

async function migrateLegacyProviders() {
  const legacy = props.legacyProviders ?? [];
  if (!legacy.length || !config.value || migratingLegacy.value) return;
  migratingLegacy.value = true;
  let migrated = 0;
  let skipped = 0;
  try {
    const args = configArgs();
    for (const item of legacy) {
      if (config.value.providers[item.id]) {
        skipped += 1;
        continue;
      }
      const envKey = customProviderKey("OPENCODE", item.id);
      const hasKey = !!envMap.value[envKey]?.trim();
      applyConfig(
        await invoke<OpenCodeProviderConfig>("opencode_add_provider", {
          ...args,
          provider: {
            id: item.id,
            name: item.id,
            npm: "@ai-sdk/openai-compatible",
            baseUrl: item.baseUrl,
            models: item.models,
            modelDetails: {},
            auth: hasKey ? "profile" : "opencodeAuth",
          },
        }),
      );
      migrated += 1;
    }
    emit("clear-legacy");
    toast.success(
      skipped > 0
        ? t(
          `${migrated} provider dipindahkan ke opencode.json (${skipped} sudah ada).`,
          `${migrated} providers migrated to opencode.json (${skipped} already existed).`,
        )
        : t(
          `${migrated} provider dipindahkan ke opencode.json.`,
          `${migrated} providers migrated to opencode.json.`,
        ),
    );
  } catch (error) {
    toast.error(String(error));
  } finally {
    migratingLegacy.value = false;
  }
}
</script>

<template>
  <div class="space-y-4">
    <p v-if="configError" role="status" class="rounded-md bg-destructive/10 px-3 py-2 text-xs text-destructive">
      {{ configError }}
    </p>

    <section v-if="formMode" class="space-y-3 rounded-lg border bg-card p-4">
      <div class="flex items-center justify-between gap-2">
        <p class="text-sm font-medium">
          {{ formMode === "add"
            ? t("Tambah provider OpenCode baru", "Add new OpenCode provider")
            : t(`Edit provider OpenCode: ${form.id}`, `Edit OpenCode provider: ${form.id}`) }}
        </p>
        <Button type="button" variant="ghost" size="icon-xs" :aria-label="t('Kembali ke daftar', 'Back to list')" :disabled="saving" @click="closeForm">
          <X />
        </Button>
      </div>

      <div class="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
        <Field class="gap-1.5">
          <FieldLabel for="oc-form-id">{{ t("ID provider", "Provider ID") }}</FieldLabel>
          <Input
            id="oc-form-id"
            v-model="form.id"
            class="font-mono"
            spellcheck="false"
            placeholder="my-provider"
            :disabled="formMode === 'edit'"
            @keydown.enter.prevent
          />
        </Field>
        <Field class="gap-1.5">
          <FieldLabel for="oc-form-name">{{ t("Nama tampilan (opsional)", "Display name (optional)") }}</FieldLabel>
          <Input
            id="oc-form-name"
            v-model="form.name"
            placeholder="My Provider"
            @keydown.enter.prevent
          />
        </Field>
        <Field class="gap-1.5 sm:col-span-2">
          <FieldLabel for="oc-form-npm">{{ t("Paket SDK", "SDK package") }}</FieldLabel>
          <Select v-model="form.npm">
            <SelectTrigger id="oc-form-npm" class="w-full"><SelectValue class="block! min-w-0 truncate" /></SelectTrigger>
            <SelectContent>
              <SelectItem v-for="opt in sdkOptions" :key="opt.value" :value="opt.value">{{ opt.label }}</SelectItem>
            </SelectContent>
          </Select>
        </Field>
        <Field class="gap-1.5 sm:col-span-2">
          <FieldLabel for="oc-form-url">{{ t("URL dasar", "Base URL") }}</FieldLabel>
          <Input
            id="oc-form-url"
            v-model="form.baseUrl"
            class="font-mono"
            spellcheck="false"
            :placeholder="formMode === 'edit' && !form.hadBaseUrl ? t('Opsional (gunakan URL bawaan OpenCode)', 'Optional (use OpenCode built-in URL)') : urlPlaceholder"
            @keydown.enter.prevent
          />
        </Field>
        <Field class="gap-1.5" :class="form.auth !== 'profile' && 'sm:col-span-2'">
          <FieldLabel for="oc-form-auth">{{ t("Autentikasi", "Authentication") }}</FieldLabel>
          <Select v-model="form.auth">
            <SelectTrigger id="oc-form-auth" class="w-full"><SelectValue class="block! min-w-0 truncate" /></SelectTrigger>
            <SelectContent>
              <SelectItem v-if="formMode === 'edit' && form.hadCustomAuth" value="keep">
                {{ t("Pertahankan autentikasi saat ini", "Keep current authentication") }}
              </SelectItem>
              <SelectItem value="profile">{{ t("API key di profil Vanta", "API key in Vanta profile") }}</SelectItem>
              <SelectItem value="opencodeAuth">{{ t("Auth / env OpenCode", "OpenCode auth / env") }}</SelectItem>
              <SelectItem value="none">{{ t("Endpoint tanpa autentikasi", "Endpoint without authentication") }}</SelectItem>
            </SelectContent>
          </Select>
        </Field>
        <Field v-if="form.auth === 'profile'" class="min-w-0 gap-1.5">
          <FieldLabel for="oc-form-api-key" class="block! max-w-full truncate">
            {{ formEnvKey || "API key" }}
          </FieldLabel>
          <PasswordInput
            id="oc-form-api-key"
            v-model="form.apiKey"
            autocomplete="off"
            :placeholder="t('Opsional (disimpan di profil)', 'Optional (saved in profile)')"
          />
        </Field>
        <Field class="gap-1.5 sm:col-span-2">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <FieldLabel for="oc-form-models">{{ t("ID model (opsional, satu per baris)", "Model IDs (optional, one per line)") }}</FieldLabel>
            <Button
              type="button"
              variant="outline"
              size="xs"
              :disabled="!providerBaseUrl(form.baseUrl) || fetchingModels || saving"
              @click="fetchProviderModels"
            >
              <LoaderCircle v-if="fetchingModels" class="animate-spin" />
              <RefreshCw v-else />
              {{ fetchingModels ? t("Mengambil…", "Fetching…") : t("Ambil model dari API", "Fetch models from API") }}
            </Button>
          </div>
          <Textarea
            id="oc-form-models"
            v-model="form.models"
            class="max-h-[calc(7*1.25rem+1rem+2px)] overflow-y-auto overscroll-contain font-mono leading-5"
            rows="3"
            spellcheck="false"
            :placeholder="t('Opsional — isi manual atau klik Ambil model dari API', 'Optional — enter manually or click Fetch models from API')"
          />
          <p v-if="fetchError" role="status" class="text-xs text-destructive">{{ fetchError }}</p>
          <div v-if="fetchedModels.length" class="space-y-2 rounded-md border bg-muted/20 p-2.5">
            <div class="flex flex-wrap items-center justify-between gap-1.5">
              <span class="text-xs font-medium text-muted-foreground">{{ fetchNotice }}</span>
              <div class="flex items-center gap-1">
                <Button type="button" variant="ghost" size="xs" @click="selectAllFetchedModels">
                  {{ t("Pilih semua", "Select all") }}
                </Button>
                <Button
                  v-if="selectedModelSet.size"
                  type="button"
                  variant="ghost"
                  size="xs"
                  @click="clearFormModels"
                >
                  {{ t("Kosongkan", "Clear") }}
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  :aria-label="t('Tutup daftar model', 'Close model list')"
                  @click="resetModelFetch"
                >
                  <X />
                </Button>
              </div>
            </div>
            <Input
              v-if="fetchedModels.length > 8"
              v-model="modelSearch"
              class="h-8 text-xs"
              :placeholder="t('Filter model…', 'Filter models…')"
              @keydown.enter.prevent
            />
            <div class="flex max-h-36 flex-wrap gap-1.5 overflow-y-auto overscroll-contain pr-0.5">
              <Button
                v-for="model in filteredFetchedModels"
                :key="model.id"
                type="button"
                size="xs"
                :variant="selectedModelSet.has(model.id) ? 'default' : 'outline'"
                class="h-6 max-w-full gap-1 px-2 font-mono text-[11px]"
                :title="model.contextWindow ? `${model.id} · ${t('Konteks', 'Context')}: ${model.contextWindow.toLocaleString()}` : model.id"
                @click="toggleFetchedModel(model.id)"
              >
                <Check v-if="selectedModelSet.has(model.id)" class="size-3 shrink-0" aria-hidden="true" />
                <span class="truncate">{{ model.id }}</span>
                <span v-if="model.contextWindow" class="shrink-0 opacity-70">{{ formatPiContextWindow(model.contextWindow) }}</span>
              </Button>
            </div>
          </div>
          <div v-if="selectedModelList.length" class="space-y-2 rounded-md border bg-muted/15 p-2.5">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <span class="text-xs font-medium text-muted-foreground">
                {{ t("Context window & max output per model", "Context window & max output per model") }}
              </span>
              <Input
                v-if="selectedModelList.length > 6"
                v-model="selectedModelSearch"
                class="h-7 w-44 text-xs"
                :placeholder="t('Filter model terpilih…', 'Filter selected models…')"
                @keydown.enter.prevent
              />
            </div>
            <div class="max-h-44 space-y-1.5 overflow-y-auto overscroll-contain pr-0.5">
              <div
                v-for="modelId in filteredSelectedModels"
                :key="modelId"
                class="grid grid-cols-[minmax(0,1fr)_6.5rem_6rem] items-center gap-2"
              >
                <span class="truncate font-mono text-xs" :title="modelId">{{ modelId }}</span>
                <Input
                  :model-value="form.modelDetails[modelId]?.contextWindow ?? ''"
                  type="text"
                  inputmode="numeric"
                  class="h-7 px-2 font-mono text-xs tabular-nums"
                  placeholder="128000"
                  :aria-label="t(`Context window untuk ${modelId}`, `Context window for ${modelId}`)"
                  @update:model-value="setModelLimit(modelId, 'contextWindow', $event)"
                  @keydown.enter.prevent
                />
                <Input
                  :model-value="form.modelDetails[modelId]?.maxTokens ?? ''"
                  type="text"
                  inputmode="numeric"
                  class="h-7 px-2 font-mono text-xs tabular-nums"
                  placeholder="16384"
                  :aria-label="t(`Max output token untuk ${modelId}`, `Max output tokens for ${modelId}`)"
                  @update:model-value="setModelLimit(modelId, 'maxTokens', $event)"
                  @keydown.enter.prevent
                />
              </div>
            </div>
            <p class="text-[11px] text-muted-foreground">
              {{ t("Kolom kiri: limit.context, kolom kanan: limit.output. Otomatis terisi saat Ambil model dari API jika server menyertakannya.", "Left: limit.context, right: limit.output. Auto-filled by Fetch models from API when provided by the server.") }}
            </p>
          </div>
        </Field>
      </div>

      <FieldDescription class="text-xs">
        {{ formMode === "add"
          ? t("Provider langsung ditambahkan ke opencode.json dan tersedia bagi sesi OpenCode yang memakai file ini.", "The provider is saved immediately to opencode.json and is available to OpenCode sessions using this config.")
          : t("Perubahan langsung disimpan ke opencode.json tanpa menghapus komentar atau pengaturan tambahan lain.", "Changes are saved directly to opencode.json while keeping comments and other custom settings intact.") }}
      </FieldDescription>
      <p v-if="formError" role="status" class="text-xs text-destructive">{{ formError }}</p>
      <div class="flex justify-end gap-2 pt-1">
        <Button type="button" size="sm" variant="outline" class="transition-colors" :disabled="saving" @click="closeForm">
          {{ t("Batal", "Cancel") }}
        </Button>
        <Button type="button" size="sm" class="transition-colors" :disabled="saving || !config" @click="saveForm">
          <span class="inline-grid place-items-center">
            <span class="col-start-1 row-start-1" :class="saving && 'invisible'">
              {{ formMode === "add" ? t("Simpan ke OpenCode", "Save to OpenCode") : t("Simpan perubahan", "Save changes") }}
            </span>
            <LoaderCircle v-if="saving" class="col-start-1 row-start-1 size-4 animate-spin" aria-hidden="true" />
          </span>
        </Button>
      </div>
    </section>

    <template v-else>
      <Field class="gap-1.5">
        <FieldLabel for="oc-default-model">{{ t("Model default", "Default model") }}</FieldLabel>
        <Input
          id="oc-default-model"
          :model-value="defaultModel"
          class="font-mono text-xs sm:text-sm"
          spellcheck="false"
          :placeholder="t('Ikuti pilihan OpenCode (mis. provider/model)', 'Use OpenCode default (e.g. provider/model)')"
          @update:model-value="emit('update:defaultModel', String($event))"
        />
        <FieldDescription class="text-xs">
          {{ t("Klik model di bawah untuk menjadikannya default, atau ketik ID model bawaan OpenCode.", "Click a model below to set it as default, or type a built-in OpenCode model ID.") }}
        </FieldDescription>
      </Field>

      <div v-if="discoveredEntries.length" class="space-y-3 border-t pt-4">
        <div class="flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0 space-y-0.5">
            <p class="text-sm font-medium">{{ t("Provider aktif di OpenCode", "Active OpenCode Providers") }}</p>
            <FieldDescription class="text-xs">
              {{ t("Terdeteksi dari akun tersimpan & CLI OpenCode (opencode models).", "Detected from stored OpenCode accounts & CLI (opencode models).") }}
            </FieldDescription>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <Button
              type="button"
              variant="outline"
              size="sm"
              @click="runOpenCodeAuth"
            >
              <KeyRound />{{ t("Login OpenCode", "OpenCode auth") }}
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="icon-sm"
              class="transition-colors"
              :aria-label="t('Muat ulang daftar provider OpenCode', 'Refresh OpenCode providers')"
              :disabled="loadingConfig"
              @click="reloadConfig()"
            >
              <SpinIcon :spinning="loadingConfig"><RefreshCw /></SpinIcon>
            </Button>
          </div>
        </div>

        <div class="space-y-2.5">
          <div
            v-for="item in discoveredEntries"
            :key="item.id"
            class="space-y-2 rounded-lg border bg-muted/20 p-3.5 transition-colors"
          >
            <div class="flex flex-wrap items-start justify-between gap-2">
              <div class="min-w-0 space-y-1">
                <div class="flex flex-wrap items-center gap-1.5">
                  <span class="font-mono text-sm font-semibold">{{ item.id }}</span>
                  <Badge v-if="activeProvider === item.id" variant="default" class="px-1.5 py-0 text-[10px]">
                    {{ t("Aktif", "Active") }}
                  </Badge>
                  <Badge variant="outline" class="px-1.5 py-0 font-mono text-[10px]">
                    {{ discoveredAuthLabel(item) }}
                  </Badge>
                  <Badge v-if="item.models.length" variant="secondary" class="px-1.5 py-0 font-mono text-[10px]">
                    {{ t(`${item.models.length} model`, `${item.models.length} models`) }}
                  </Badge>
                </div>
              </div>
              <div class="flex shrink-0 items-center gap-1">
                <Button
                  v-if="item.models.length && activeProvider !== item.id"
                  type="button"
                  variant="outline"
                  size="xs"
                  @click="useProvider(item.id)"
                >
                  {{ t("Gunakan", "Use") }}
                </Button>
              </div>
            </div>

            <div v-if="item.models.length" class="space-y-2">
              <Input
                v-if="isExpandedProvider(item.id) && item.models.length > 12"
                :model-value="providerModelFilter[item.id] ?? ''"
                class="h-7 text-xs"
                :placeholder="t(`Filter model di ${item.id}…`, `Filter models in ${item.id}…`)"
                @update:model-value="setProviderFilter(item.id, $event)"
                @keydown.enter.prevent
              />
              <div
                class="flex flex-wrap gap-1"
                :class="isExpandedProvider(item.id) && item.models.length > 12 && 'max-h-44 overflow-y-auto overscroll-contain pr-0.5'"
              >
                <Button
                  v-for="modelId in visibleModelsFor(item.id, item.models)"
                  :key="modelId"
                  type="button"
                  size="xs"
                  :variant="defaultModel.trim() === `${item.id}/${modelId}` ? 'default' : 'secondary'"
                  class="h-5 max-w-full gap-1 px-1.5 font-mono text-[11px] font-normal"
                  :title="t('Jadikan model default', 'Set as default model')"
                  @click="useProvider(item.id, modelId)"
                >
                  <span class="truncate">{{ modelId }}</span>
                </Button>
                <Button
                  v-if="item.models.length > 10"
                  type="button"
                  size="xs"
                  variant="outline"
                  class="h-5 px-1.5 font-mono text-[11px] font-normal text-muted-foreground"
                  @click="toggleExpandedProvider(item.id)"
                >
                  {{ isExpandedProvider(item.id)
                    ? t("Ringkas", "Show less")
                    : t(`+${item.models.length - 10} lainnya`, `+${item.models.length - 10} more`) }}
                </Button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <div class="space-y-3 border-t pt-4">
        <div class="flex flex-wrap items-start justify-between gap-2">
          <div class="min-w-0 space-y-0.5">
            <p class="text-sm font-medium">{{ t("Provider kustom (opencode.json)", "Custom Providers (opencode.json)") }}</p>
            <FieldDescription class="text-xs">
              {{ config
                ? t(`Disimpan di ${config.configPath} dan dibaca langsung oleh OpenCode.`, `Saved in ${config.configPath} and read directly by OpenCode.`)
                : t("Memuat konfigurasi provider dari OpenCode…", "Loading provider configuration from OpenCode…") }}
            </FieldDescription>
          </div>
          <div class="flex shrink-0 items-center gap-1.5">
            <Button
              v-if="!discoveredEntries.length"
              type="button"
              variant="outline"
              size="sm"
              @click="runOpenCodeAuth"
            >
              <KeyRound />{{ t("Login OpenCode", "OpenCode auth") }}
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              class="shrink-0"
              :disabled="!config || saving"
              @click="openAddForm"
            >
              <Plus />{{ t("Tambah provider", "Add provider") }}
            </Button>
            <Button
              v-if="!discoveredEntries.length"
              type="button"
              variant="ghost"
              size="icon-sm"
              class="transition-colors"
              :aria-label="t('Muat ulang daftar provider OpenCode', 'Refresh OpenCode providers')"
              :disabled="loadingConfig"
              @click="reloadConfig()"
            >
              <SpinIcon :spinning="loadingConfig"><RefreshCw /></SpinIcon>
            </Button>
          </div>
        </div>

        <div
          v-if="!configuredEntries.length && config"
          :class="discoveredEntries.length
            ? 'rounded-lg border border-dashed bg-muted/15 px-3.5 py-3 text-xs text-muted-foreground'
            : 'rounded-lg border border-dashed bg-muted/20 px-4 py-6 text-center text-xs text-muted-foreground'"
        >
          {{ discoveredEntries.length
            ? t("Belum ada provider kustom di opencode.json. Klik Tambah provider untuk menambahkan endpoint API kustom.", "No custom providers in opencode.json yet. Click Add provider to configure a custom API endpoint.")
            : t("Belum ada provider yang tersimpan di opencode.json atau akun OpenCode.", "No providers configured in opencode.json or OpenCode accounts yet.") }}
        </div>

        <div v-else-if="configuredEntries.length" class="space-y-2.5">
          <div
            v-for="item in configuredEntries"
            :key="item.id"
            class="space-y-2 rounded-lg border bg-muted/20 p-3.5 transition-colors"
          >
            <div class="flex flex-wrap items-start justify-between gap-2">
              <div class="min-w-0 space-y-1">
                <div class="flex flex-wrap items-center gap-1.5">
                  <span class="font-mono text-sm font-semibold">{{ item.id }}</span>
                  <span v-if="item.name && item.name !== item.id" class="truncate text-xs text-muted-foreground">
                    ({{ item.name }})
                  </span>
                  <Badge v-if="activeProvider === item.id" variant="default" class="px-1.5 py-0 text-[10px]">
                    {{ t("Aktif", "Active") }}
                  </Badge>
                  <Badge v-if="openCodeSdkLabel(item.npm)" variant="secondary" class="px-1.5 py-0 text-[10px]">
                    {{ openCodeSdkLabel(item.npm) }}
                  </Badge>
                  <Badge variant="outline" class="px-1.5 py-0 font-mono text-[10px]">
                    {{ authLabel(item) }}
                  </Badge>
                </div>
                <p v-if="item.baseUrl" class="truncate font-mono text-xs text-muted-foreground" :title="item.baseUrl">
                  {{ item.baseUrl }}
                </p>
              </div>
              <div class="flex shrink-0 items-center gap-1">
                <Button
                  v-if="item.auth === 'opencodeAuth'"
                  type="button"
                  variant="outline"
                  size="xs"
                  @click="runOpenCodeAuth"
                >
                  <KeyRound />{{ t("Login OpenCode", "OpenCode auth") }}
                </Button>
                <Button
                  v-if="item.effectiveModels.length && activeProvider !== item.id"
                  type="button"
                  variant="outline"
                  size="xs"
                  @click="useProvider(item.id)"
                >
                  {{ t("Gunakan", "Use") }}
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="xs"
                  :disabled="saving || !!removingId"
                  @click="openEditForm(item.id)"
                >
                  <Pencil />{{ t("Edit", "Edit") }}
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-xs"
                  class="text-muted-foreground hover:text-destructive"
                  :aria-label="t(`Hapus provider ${item.id}`, `Remove provider ${item.id}`)"
                  :disabled="saving || !!removingId"
                  @click="removeProvider(item.id)"
                >
                  <LoaderCircle v-if="removingId === item.id" class="animate-spin" />
                  <Trash2 v-else />
                </Button>
              </div>
            </div>

            <div v-if="item.effectiveModels.length" class="space-y-2">
              <Input
                v-if="isExpandedProvider(item.id) && item.effectiveModels.length > 12"
                :model-value="providerModelFilter[item.id] ?? ''"
                class="h-7 text-xs"
                :placeholder="t(`Filter model di ${item.id}…`, `Filter models in ${item.id}…`)"
                @update:model-value="setProviderFilter(item.id, $event)"
                @keydown.enter.prevent
              />
              <div
                class="flex flex-wrap gap-1"
                :class="isExpandedProvider(item.id) && item.effectiveModels.length > 12 && 'max-h-44 overflow-y-auto overscroll-contain pr-0.5'"
              >
                <Button
                  v-for="modelId in visibleModelsFor(item.id, item.effectiveModels)"
                  :key="modelId"
                  type="button"
                  size="xs"
                  :variant="defaultModel.trim() === `${item.id}/${modelId}` ? 'default' : 'secondary'"
                  class="h-5 max-w-full gap-1 px-1.5 font-mono text-[11px] font-normal"
                  :title="modelTooltip(item, modelId)"
                  @click="useProvider(item.id, modelId)"
                >
                  <span class="truncate">{{ modelId }}</span>
                  <span v-if="item.modelDetails?.[modelId]?.contextWindow" class="shrink-0 opacity-65">
                    {{ formatPiContextWindow(item.modelDetails[modelId]!.contextWindow) }}
                  </span>
                </Button>
                <Button
                  v-if="item.effectiveModels.length > 10"
                  type="button"
                  size="xs"
                  variant="outline"
                  class="h-5 px-1.5 font-mono text-[11px] font-normal text-muted-foreground"
                  @click="toggleExpandedProvider(item.id)"
                >
                  {{ isExpandedProvider(item.id)
                    ? t("Ringkas", "Show less")
                    : t(`+${item.effectiveModels.length - 10} lainnya`, `+${item.effectiveModels.length - 10} more`) }}
                </Button>
              </div>
            </div>
          </div>
        </div>

        <div
          v-if="legacyProviders?.length"
          class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber-500/30 bg-amber-500/5 px-3.5 py-2.5 text-xs"
        >
          <p class="min-w-0 flex-1 text-muted-foreground">
            {{ t(
              `Profil ini masih menyimpan ${legacyProviders.length} provider kustom lama di Vanta (OPENCODE_CONFIG_CONTENT).`,
              `This profile still stores ${legacyProviders.length} legacy custom providers in Vanta (OPENCODE_CONFIG_CONTENT).`,
            ) }}
          </p>
          <div class="flex shrink-0 items-center gap-1.5">
            <Button
              type="button"
              variant="outline"
              size="xs"
              :disabled="!config || migratingLegacy"
              @click="migrateLegacyProviders"
            >
              <LoaderCircle v-if="migratingLegacy" class="animate-spin" />
              {{ t("Pindahkan ke opencode.json", "Move to opencode.json") }}
            </Button>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              class="text-muted-foreground hover:text-destructive"
              :disabled="migratingLegacy"
              @click="emit('clear-legacy')"
            >
              {{ t("Hapus", "Clear") }}
            </Button>
          </div>
        </div>
      </div>
    </template>
  </div>
</template>
