<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { CircleAlert, CircleCheck, LoaderCircle, Trash2 } from "@lucide/vue";
import PasswordInput from "@/components/PasswordInput.vue";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { t } from "@/lib/i18n";
import { providerBaseUrl, providerModels, type AgentProviderDraft } from "@/lib/agentProviders";

const draft = defineModel<AgentProviderDraft>({ required: true });
const props = defineProps<{ defaultModel?: string }>();
const emit = defineEmits<{ remove: []; setDefault: [model: string] }>();
const modelChoices = computed(() => providerModels(draft.value.models));
const selectedModel = ref("");
const model = computed(() => [selectedModel.value, props.defaultModel].find(
  (id): id is string => id !== undefined && modelChoices.value.includes(id),
) ?? modelChoices.value[0] ?? "");
const baseUrl = computed(() => providerBaseUrl(draft.value.baseUrl));
const testing = ref(false);
const result = ref<{ ok: boolean; text: string } | null>(null);
let revision = 0;
watch([baseUrl, model, () => draft.value.apiKey], () => {
  revision++;
  result.value = null;
}, { flush: "sync" });

async function testConnection() {
  if (!baseUrl.value || !model.value || testing.value) return;
  const started = revision;
  result.value = null;
  testing.value = true;
  try {
    await invoke("agent_provider_test_connection", { baseUrl: baseUrl.value, model: model.value, apiKey: draft.value.apiKey });
    if (revision === started) result.value = { ok: true, text: t("Koneksi berhasil.", "Connection successful.") };
  } catch (error) {
    if (revision === started) result.value = { ok: false, text: String(error) };
  } finally {
    testing.value = false;
  }
}
</script>

<template>
  <div class="space-y-3 rounded-lg border bg-muted/20 p-4">
    <div class="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto] sm:items-end">
      <Field class="gap-1.5">
        <FieldLabel :for="`provider-id-${draft.rowId}`">{{ t("ID provider", "Provider ID") }}</FieldLabel>
        <Input :id="`provider-id-${draft.rowId}`" v-model="draft.id" class="font-mono text-xs sm:text-sm" placeholder="my-provider" spellcheck="false" />
      </Field>
      <Field class="gap-1.5">
        <FieldLabel :for="`provider-key-${draft.rowId}`">API key</FieldLabel>
        <PasswordInput :id="`provider-key-${draft.rowId}`" v-model="draft.apiKey" autocomplete="off" :placeholder="t('Opsional', 'Optional')" />
      </Field>
      <Button
        type="button"
        variant="ghost"
        size="icon"
        class="justify-self-end text-muted-foreground hover:text-destructive"
        :aria-label="t('Hapus provider', 'Remove provider')"
        @click="emit('remove')"
      >
        <Trash2 class="size-4" />
      </Button>
    </div>

    <Field class="gap-1.5">
      <FieldLabel :for="`provider-url-${draft.rowId}`">{{ t("URL dasar", "Base URL") }}</FieldLabel>
      <Input :id="`provider-url-${draft.rowId}`" v-model="draft.baseUrl" class="font-mono text-xs sm:text-sm" placeholder="https://api.example.com/v1" spellcheck="false" />
    </Field>

    <Field class="gap-1.5">
      <FieldLabel :for="`provider-models-${draft.rowId}`">{{ t("ID model (satu per baris)", "Model IDs (one per line)") }}</FieldLabel>
      <Textarea :id="`provider-models-${draft.rowId}`" v-model="draft.models" class="font-mono text-xs sm:text-sm" rows="2" spellcheck="false" placeholder="vendor/model" />
    </Field>

    <Field v-if="modelChoices.length > 1" class="gap-1.5">
      <FieldLabel :for="`provider-model-${draft.rowId}`">{{ t("Model untuk aksi di bawah", "Model for the actions below") }}</FieldLabel>
      <Select :model-value="model" @update:model-value="value => { if (typeof value === 'string') selectedModel = value }">
        <SelectTrigger :id="`provider-model-${draft.rowId}`" class="w-full"><SelectValue class="block! min-w-0 truncate" /></SelectTrigger>
        <SelectContent>
          <SelectItem v-for="id in modelChoices" :key="id" :value="id">{{ id }}</SelectItem>
        </SelectContent>
      </Select>
    </Field>

    <div class="flex flex-wrap items-center gap-2 pt-0.5">
      <Button type="button" variant="outline" size="sm" :disabled="!baseUrl || !model || testing" @click="testConnection">
        <LoaderCircle v-if="testing" class="animate-spin" />
        {{ testing ? t("Menguji koneksi…", "Testing connection…") : t("Uji koneksi", "Test Connection") }}
      </Button>
      <Button type="button" variant="outline" size="sm" :disabled="!draft.id.trim() || !model || model === defaultModel" @click="emit('setDefault', model)">
        {{ model && model === defaultModel ? t("Model default", "Default model") : t("Jadikan model default", "Use as default model") }}
      </Button>
    </div>

    <p
      v-if="result"
      role="status"
      class="flex items-center gap-1.5 text-xs"
      :class="result.ok ? 'text-emerald-600 dark:text-emerald-400' : 'text-destructive'"
    >
      <CircleCheck v-if="result.ok" class="size-3.5 shrink-0" aria-hidden="true" />
      <CircleAlert v-else class="size-3.5 shrink-0" aria-hidden="true" />
      <span>{{ result.text }}</span>
    </p>
  </div>
</template>
