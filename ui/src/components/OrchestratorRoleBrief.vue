<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, ref, useId, watch } from "vue";
import { ChevronsUpDown, Sparkles } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import { Button } from "@/components/ui/button";
import { Combobox, ComboboxAnchor, ComboboxEmpty, ComboboxInput, ComboboxItem, ComboboxList, ComboboxTrigger, ComboboxViewport } from "@/components/ui/combobox";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { draftOrchestratorBrief, ORCHESTRATOR_ROLE_LIMIT } from "@/lib/orchestratorBrief";
import type { AgentProfile, OrchestratorWorkflowNode } from "@/lib/agentThreads";
import { t } from "@/lib/i18n";

const props = defineProps<{
  name: string;
  coordinator?: boolean;
  dependencies: string[];
  profileDefaultModel?: string;
  knownModels?: readonly { id: string; label: string }[];
  fallbackProfiles?: readonly AgentProfile[];
  saving?: boolean;
}>();
const role = defineModel<string>("role", { required: true });
const brief = defineModel<string>("brief", { required: true });
const permission = defineModel<NonNullable<OrchestratorWorkflowNode["permission"]>>("permission", { required: true });
const modelId = defineModel<string>("modelId");
const failoverProfileId = defineModel<string>("failoverProfileId");
const draft = ref("");
const id = useId();
const briefId = `${id}-brief`;
const length = computed(() => [...brief.value].length);
const customModel = ref(false);
const modelLength = computed(() => [...(modelId.value ?? "").trim()].length);
const modelChoice = computed(() => {
  if (customModel.value) return "custom";
  if (!modelId.value) return "default";
  return props.knownModels?.some(item => item.id === modelId.value) ? `known:${modelId.value}` : "custom";
});
function chooseModel(option: unknown) {
  if (typeof option !== "string") return;
  customModel.value = option === "custom";
  if (option === "default") modelId.value = "";
  else if (option.startsWith("known:")) modelId.value = option.slice("known:".length);
}
const fallbackOpen = ref(false);
const fallbackQuery = ref("");
const fallback = computed(() => props.fallbackProfiles?.find(profile => profile.id === failoverProfileId.value));
function openFallback(open: boolean) {
  fallbackOpen.value = open;
  fallbackQuery.value = "";
}
function pickFallback(value: unknown) {
  if (typeof value === "string" && props.fallbackProfiles?.some(profile => profile.id === value)) {
    failoverProfileId.value = value;
  }
}
watch([role, () => props.dependencies.join("\0")], () => { draft.value = ""; });
function generate() {
  draft.value = draftOrchestratorBrief(role.value, !!props.coordinator, props.dependencies);
}
</script>

<template>
  <fieldset class="grid min-w-0 gap-3" :class="coordinator && 'border-t pt-3'">
    <legend :class="coordinator ? 'pr-2 text-sm font-semibold' : 'sr-only'">{{ name }}</legend>
    <div class="grid gap-3 sm:grid-cols-2">
      <Field class="min-w-0 gap-1.5">
        <FieldLabel :for="`${id}-role`">{{ t(`Role: ${name}`, `Role: ${name}`) }}</FieldLabel>
        <Input :id="`${id}-role`" v-model="role" :maxlength="ORCHESTRATOR_ROLE_LIMIT" :placeholder="t('Contoh: QA', 'Example: QA')" />
      </Field>
      <Field class="min-w-0 gap-1.5">
        <FieldLabel :for="`${id}-permission`">{{ t(`Izin: ${name}`, `Permission: ${name}`) }}</FieldLabel>
        <Select :model-value="permission" :disabled="saving" @update:model-value="value => { if (value === 'ask' || value === 'deny') permission = value; }">
          <SelectTrigger :id="`${id}-permission`" class="w-full min-w-0" :aria-describedby="`${id}-permission-help`"><SelectValue /></SelectTrigger>
          <SelectContent align="start">
            <SelectItem value="ask">{{ t("Tanya dulu", "Ask first") }}</SelectItem>
            <SelectItem value="deny">{{ t("Tolak permintaan", "Deny requests") }}</SelectItem>
          </SelectContent>
        </Select>
        <p :id="`${id}-permission-help`" class="text-xs text-muted-foreground">{{ t("Berlaku untuk permintaan izin yang dikirim agent ke Vanta.", "Applies to permission requests the agent sends to Vanta.") }}</p>
      </Field>
    </div>
    <div v-if="!coordinator" class="grid gap-3 sm:grid-cols-2">
      <Field class="min-w-0 gap-1.5">
        <FieldLabel :for="`${id}-model`">{{ t("Model", "Model") }}</FieldLabel>
        <Select :model-value="modelChoice" :disabled="saving" @update:model-value="chooseModel">
          <SelectTrigger :id="`${id}-model`" class="w-full min-w-0" :aria-describedby="`${id}-model-help`"><SelectValue /></SelectTrigger>
          <SelectContent align="start" class="max-w-[calc(100vw-1rem)]">
            <SelectItem value="default">{{ t("Default profil", "Profile default") }}{{ profileDefaultModel ? ` · ${profileDefaultModel}` : "" }}</SelectItem>
            <SelectGroup v-if="knownModels?.length">
              <SelectLabel>{{ t("Terakhir terdeteksi dari provider", "Last detected from provider") }}</SelectLabel>
              <SelectItem v-for="item in knownModels" :key="item.id" :value="`known:${item.id}`"><AppTooltip :text="item.label || item.id"><span class="truncate">{{ item.label || item.id }}</span></AppTooltip></SelectItem>
            </SelectGroup>
            <SelectItem value="custom">{{ t("ID model kustom", "Custom model ID") }}</SelectItem>
          </SelectContent>
        </Select>
        <template v-if="modelChoice === 'custom'">
          <FieldLabel :for="`${id}-model-custom`" class="sr-only">{{ t("ID model kustom", "Custom model ID") }}</FieldLabel>
          <Input :id="`${id}-model-custom`" v-model="modelId" :disabled="saving" class="font-mono" placeholder="ACP model ID"
            :aria-describedby="`${id}-model-help`" :aria-invalid="modelLength > 200" autocomplete="off" spellcheck="false" />
        </template>
        <p :id="`${id}-model-help`" class="text-xs" :class="modelLength > 200 ? 'text-destructive' : 'text-muted-foreground'">
          {{ modelLength > 200
            ? t("ID model maksimal 200 karakter.", "The model ID limit is 200 characters.")
            : modelChoice === "custom"
              ? t("Masukkan ID model ACP yang persis. Kosong berarti default profil.", "Enter the exact ACP model ID. Leave blank for the profile default.")
              : knownModels?.length
                ? t("Daftar berasal dari sesi sebelumnya. Pengaturan ini tidak menjalankan agent.", "Choices come from past sessions. This setting does not start an agent.")
                : t("Belum ada model terdeteksi dari sesi sebelumnya. Default dan ID kustom tetap bisa dipakai.", "No models detected from past sessions yet. Default and custom IDs are still available.") }}
        </p>
      </Field>
      <Field class="min-w-0 gap-1.5">
        <div class="flex flex-wrap items-center justify-between gap-1">
          <FieldLabel :for="`${id}-fallback`">{{ t("Fallback kuota", "Quota fallback") }}</FieldLabel>
          <Button v-if="failoverProfileId" type="button" variant="ghost" size="xs" :disabled="saving" @click="failoverProfileId = ''">
            {{ t("Hapus fallback", "Clear fallback") }}
          </Button>
        </div>
        <Combobox :model-value="fallback?.id ?? null" :open="fallbackOpen" @update:open="openFallback" @update:model-value="pickFallback">
          <ComboboxAnchor as-child class="w-full min-w-0">
            <ComboboxTrigger as-child :aria-label="t(`Pilih fallback untuk ${name}`, `Choose fallback for ${name}`)">
              <Button :id="`${id}-fallback`" type="button" variant="outline" class="w-full min-w-0 justify-between font-normal"
                :disabled="saving || !fallbackProfiles?.length"
                :aria-describedby="`${id}-fallback-help`">
                <span class="min-w-0 truncate">{{ fallback?.name ?? t("Tanpa fallback", "No fallback") }}</span>
                <ChevronsUpDown class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
              </Button>
            </ComboboxTrigger>
          </ComboboxAnchor>
          <ComboboxList inline position-strategy="fixed" align="start" :collision-padding="8" class="z-40 w-64 max-h-[min(18rem,var(--reka-combobox-content-available-height))] max-w-[calc(100vw-1rem)]">
            <ComboboxInput v-model="fallbackQuery" auto-focus :display-value="() => ''" class="h-9 py-0"
              :aria-label="t('Cari profil fallback', 'Search fallback profiles')" :placeholder="t('Cari profil…', 'Search profiles…')" spellcheck="false" />
            <ComboboxViewport tabindex="-1" class="min-h-0 overflow-auto overscroll-contain p-1 [scrollbar-width:thin]">
              <ComboboxEmpty class="px-2 py-3 text-xs text-muted-foreground">{{ t("Tidak ada profil yang cocok.", "No matching profiles.") }}</ComboboxEmpty>
              <ComboboxItem v-for="item in fallbackProfiles" :key="item.id" :value="item.id" :text-value="item.name">
                <AgentLogo :name="item.name" :command="item.command" class="size-4 shrink-0" /><span class="min-w-0 truncate">{{ item.name }}</span>
              </ComboboxItem>
            </ComboboxViewport>
          </ComboboxList>
        </Combobox>
        <p :id="`${id}-fallback-help`" class="text-xs text-muted-foreground">
          {{ t("Hanya saat kuota habis sebelum ada efek samping, jika disetujui untuk batch ini. Fallback memakai model default profilnya sendiri.", "Only on quota exhaustion before any side effects, when approved for this batch. The fallback uses its own profile’s default model.") }}
          <span v-if="!fallbackProfiles?.length">{{ t(" Tidak ada profil di luar tim.", " No profiles outside this team.") }}</span>
        </p>
      </Field>
    </div>
    <Field class="gap-1.5">
      <div class="flex items-center justify-between gap-2">
        <FieldLabel :for="briefId">{{ coordinator ? t("Brief koordinator", "Coordinator brief") : t(`Brief worker: ${name}`, `Worker brief: ${name}`) }}</FieldLabel>
        <span :id="`${id}-counter`" class="shrink-0 text-[11px] tabular-nums" :class="length > 600 ? 'text-destructive' : 'text-muted-foreground'">{{ length }}/600</span>
      </div>
      <Textarea :id="briefId" v-model="brief" rows="2" class="max-h-32 min-h-14 [field-sizing:fixed]" :aria-describedby="`${id}-counter`" :aria-invalid="length > 600"
        :placeholder="t('Jelaskan fokus, hasil, dan batas pekerjaan.', 'Describe the focus, outcome, and limits.')" />
      <Button type="button" variant="outline" size="sm" class="mt-1 w-fit" :disabled="!role.trim()" @click="generate">
        <Sparkles />{{ t("Buat draf dari role", "Draft brief from role") }}
      </Button>
    </Field>
    <div v-if="draft" class="grid gap-2 border-l-2 border-primary/50 pl-3">
      <p class="text-xs font-medium">{{ t("Draf dari templat lokal", "Draft from local template") }}</p>
      <p class="text-xs text-muted-foreground" role="status">{{ draft }}</p>
      <div class="flex flex-wrap gap-2">
        <Button type="button" size="sm" variant="secondary" @click="brief = draft; draft = ''">{{ t("Gunakan draf", "Use draft") }}</Button>
        <Button type="button" size="sm" variant="ghost" @click="draft = ''">{{ t("Abaikan draf", "Discard draft") }}</Button>
      </div>
    </div>
  </fieldset>
</template>
