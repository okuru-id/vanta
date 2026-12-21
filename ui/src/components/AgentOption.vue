<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Boxes, Check, ChevronDown, Cpu, Layers3, Search, ShieldCheck, Star } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  buildAllProviderSections,
  findProviderForValue,
  groupSwitcherProviders,
  type PickerAccount,
  type PickerChoice,
  type PickerModelRow,
  type PickerProvider,
} from "@/lib/agentPicker";
import { t } from "@/lib/i18n";
import { matchesShortcut, modelPickActions, shortcutLabel } from "@/lib/shortcuts";
import type { AcpInfo, AcpOption } from "@/types";

const props = defineProps<{
  option: AcpOption; disabled: boolean; modelProviders?: AcpInfo["modelProviders"]; siblings?: AcpOption[];
  accessLabel?: string; defaultModel?: string; canSetDefault?: boolean;
  switcher?: { value: string; current: PickerChoice; groups: { label: string; items: PickerChoice[] }[] };
  switchDisabled?: boolean; triggerDisabled?: boolean;
}>();
const emit = defineEmits<{
  change: [value: string];
  changeSibling: [option: AcpOption, value: string];
  toggleDefault: [value: string];
  switch: [value: string, modelId?: string];
}>();

const open = ref(false);
const query = ref("");
const rail = ref("all");
const subProvider = ref("");
const search = ref<InstanceType<typeof Input>>();
const list = ref<HTMLElement>();

const isModel = computed(() => (props.option.category ?? props.option.id) === "model");
const rows = computed<PickerModelRow[]>(() => (props.option.options ?? []).flatMap(entry => {
  const group = "options" in entry ? entry.name : "";
  return ("options" in entry ? entry.options : [entry]).map(item => ({
    ...item, group, providers: props.modelProviders?.[item.value] ?? [],
  }));
}));
const modelSubProviders = computed(() => [...new Set(rows.value.flatMap(row => row.providers))]);

const grouped = computed(() => props.switcher
  ? groupSwitcherProviders(props.switcher.groups, t("Bawaan", "Default"), t("Orkestrator", "Orchestrators"))
  : { teams: null as PickerProvider | null, providers: [] as PickerProvider[] });
const allProviders = computed<PickerProvider[]>(() => [
  ...(grouped.value.teams ? [grouped.value.teams] : []),
  ...grouped.value.providers,
]);
const activeProvider = computed(() => props.switcher ? findProviderForValue(allProviders.value, props.switcher.value) : undefined);
const activeProviderKey = computed(() => activeProvider.value?.key ?? "");
const selectedProvider = computed(() => allProviders.value.find(p => p.key === rail.value));
const isViewingActiveProvider = computed(() => props.switcher ? (!!activeProviderKey.value && rail.value === activeProviderKey.value) : rail.value === "all");

const hasAnyDefaultModel = computed(() => {
  if (props.defaultModel) return true;
  return allProviders.value.some(p => p.accounts.some(a => !!a.defaultModel));
});
const hasLeftRail = computed(() =>
  allProviders.value.length > 0 || (rows.value.length > 0 && isModel.value && (modelSubProviders.value.length > 0 || !!props.defaultModel)),
);
const showMiddle = computed(() => rows.value.length > 0 || allProviders.value.length > 0);

const visibleRows = computed(() => {
  const term = query.value.trim().toLowerCase();
  return rows.value.filter(row =>
    (!subProvider.value || row.providers.includes(subProvider.value))
    && [row.name, row.value, row.group, ...row.providers].join(" ").toLowerCase().includes(term),
  );
});

const selectedAccounts = computed<PickerAccount[]>(() => {
  const provider = selectedProvider.value;
  if (!provider) return [];
  const term = query.value.trim().toLowerCase();
  if (!term) return provider.accounts;
  return provider.accounts.filter(acc =>
    [acc.name, acc.accountLabel, acc.account ?? "", acc.defaultModel ?? ""].join(" ").toLowerCase().includes(term),
  );
});

const allSections = computed(() => buildAllProviderSections({
  allProviders: allProviders.value,
  activeValue: props.switcher?.value ?? "",
  activeModelValue: props.option.currentValue,
  activeRows: rows.value,
  activeDefaultModel: props.defaultModel,
  query: query.value,
}));

interface DefaultModelEntry {
  profileValue: string;
  profileName: string;
  command: string;
  modelValue: string;
  modelLabel: string;
  active: boolean;
  currentModel: boolean;
}
const defaultModelEntries = computed<DefaultModelEntry[]>(() => {
  const term = query.value.trim().toLowerCase();
  const entries: DefaultModelEntry[] = [];
  if (props.defaultModel) {
    const row = rows.value.find(r => r.value === props.defaultModel);
    const activeChoice = props.switcher?.current;
    entries.push({
      profileValue: props.switcher?.value ?? "",
      profileName: activeChoice?.name ?? "",
      command: activeChoice?.command ?? "",
      modelValue: props.defaultModel,
      modelLabel: row?.name ?? props.defaultModel,
      active: true,
      currentModel: props.option.currentValue === props.defaultModel,
    });
  }
  for (const provider of allProviders.value) {
    if (provider.team) continue;
    for (const acc of provider.accounts) {
      if (!acc.defaultModel || acc.value === props.switcher?.value) continue;
      const known = acc.knownModels?.find(m => m.id === acc.defaultModel);
      entries.push({
        profileValue: acc.value,
        profileName: acc.name,
        command: acc.command ?? "",
        modelValue: acc.defaultModel,
        modelLabel: known?.label || acc.defaultModel,
        active: false,
        currentModel: false,
      });
    }
  }
  if (!term) return entries;
  return entries.filter(e => [e.modelLabel, e.modelValue, e.profileName].join(" ").toLowerCase().includes(term));
});

const current = computed(() => rows.value.find(row => row.value === props.option.currentValue)?.name ?? props.option.currentValue);
const panels = computed(() => (props.siblings ?? []).map(option => {
  const items = (option.options ?? []).flatMap(item => "options" in item ? item.options : [item]);
  return { option, items, current: items.find(item => item.value === option.currentValue)?.name ?? option.currentValue };
}));
const panelCount = computed(() => panels.value.length);
const showRightPanel = computed(() => panelCount.value > 0 && isViewingActiveProvider.value);
const thinking = computed(() => panels.value.find(({ option }) => /thinking|reasoning|effort/i.test([option.category, option.id, option.name].join(" ")))?.current);

const searchPlaceholder = computed(() => {
  if (rail.value === "all" && allProviders.value.length) {
    return t("Cari penyedia, akun, atau model…", "Search providers, accounts, or models…");
  }
  if (selectedProvider.value && selectedProvider.value.accounts.length > 1) {
    return isViewingActiveProvider.value && isModel.value
      ? t("Cari akun atau model…", "Search accounts or models…")
      : t("Cari akun…", "Search accounts…");
  }
  return isModel.value ? t("Cari model…", "Search models…") : t("Cari…", "Search…");
});

function resetView() {
  query.value = "";
  subProvider.value = "";
  rail.value = props.switcher ? (activeProviderKey.value || "all") : "all";
}
watch(open, (isOpen) => {
  if (isOpen) resetView();
});

function defaultModelLabel(acc: PickerAccount) {
  if (!acc.defaultModel) return "";
  return acc.knownModels?.find(m => m.id === acc.defaultModel)?.label || acc.defaultModel;
}

function providerTooltip(provider: PickerProvider) {
  if (provider.accounts.length === 1) return provider.accounts[0].name;
  const unit = provider.team ? t("tim", "teams") : t("akun", "accounts");
  return `${provider.label} · ${provider.accounts.length} ${unit}`;
}

function select(value: string) {
  if (props.disabled) return;
  if (value !== props.option.currentValue) emit("change", value);
  open.value = false;
}

function pickSwitch(value: string, modelId?: string) {
  if (props.switchDisabled) return;
  if (value !== props.switcher?.value) emit("switch", value, modelId);
  else if (modelId && modelId !== props.option.currentValue && !props.disabled) emit("change", modelId);
  open.value = false;
}

function onProviderClick(provider: PickerProvider) {
  subProvider.value = "";
  if (provider.accounts.length === 1) {
    const only = provider.accounts[0];
    if (only.value === props.switcher?.value) {
      rail.value = provider.key;
      return;
    }
    pickSwitch(only.value);
    return;
  }
  rail.value = provider.key;
}

function onKey(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  const index = isModel.value && isViewingActiveProvider.value
    ? modelPickActions.findIndex(action => matchesShortcut(action, event))
    : -1;
  if (index >= 0 && visibleRows.value[index]) {
    event.preventDefault();
    event.stopPropagation();
    select(visibleRows.value[index].value);
    return;
  }
  const buttons = Array.from(list.value?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? []);
  const focused = buttons.indexOf(document.activeElement as HTMLButtonElement);
  if (focused < 0 && document.activeElement !== search.value?.$el) return;
  if (event.key === "Enter" && focused < 0) {
    if (isViewingActiveProvider.value && visibleRows.value[0]) {
      event.preventDefault();
      select(visibleRows.value[0].value);
    } else if (buttons[0]) {
      event.preventDefault();
      buttons[0].click();
    }
  } else if (buttons.length && ["ArrowUp", "ArrowDown"].includes(event.key)) {
    event.preventDefault();
    const next = event.key === "ArrowDown" ? focused + 1 : focused < 0 ? buttons.length - 1 : focused - 1;
    buttons[(next + buttons.length) % buttons.length].focus();
  }
}
</script>

<template>
  <Popover v-model:open="open">
    <AppTooltip :text="option.description || option.name">
      <PopoverTrigger as-child>
        <Button variant="ghost" size="sm" class="min-w-0 max-w-full gap-1.5 px-2 text-xs" :disabled="triggerDisabled ?? disabled" :aria-label="[switcher?.current.name, option.name, current, thinking].filter(Boolean).join(' · ')">
          <Layers3 v-if="switcher?.current.team" class="size-3.5 shrink-0" />
          <AgentLogo v-else-if="switcher" :name="switcher.current.name" :command="switcher.current.command ?? ''" class="size-3.5 shrink-0" />
          <Cpu v-else-if="isModel" class="size-3.5" /><span v-else>{{ option.name }}</span>
          <span class="truncate">{{ current || switcher?.current.name }}</span><span v-if="thinking" class="truncate text-muted-foreground">{{ thinking }}</span>
          <ChevronDown class="size-3 text-muted-foreground" />
        </Button>
      </PopoverTrigger>
    </AppTooltip>
    <PopoverContent side="top" align="end" :side-offset="5" :collision-padding="8"
      class="flex max-h-[min(24rem,var(--reka-popover-content-available-height))] flex-col overflow-hidden rounded-lg p-0 font-mono text-xs"
      :class="showMiddle ? (panelCount ? 'w-[32rem]' : 'w-80') : panelCount ? 'w-80' : 'w-auto'" :aria-label="option.name"
      @open-auto-focus.prevent="search?.$el.focus()" @keydown="onKey">
      <div class="flex min-h-0 flex-1 gap-1 bg-muted/40 p-1">
        <!-- Left rail: All providers, Default model filter, then ONE icon per provider -->
        <div v-if="hasLeftRail" class="flex w-10 shrink-0 flex-col items-center gap-1 overflow-y-auto overscroll-contain rounded-md bg-muted/60 py-1 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          <AppTooltip :text="t('Semua penyedia', 'All providers')">
            <Button
              size="icon-xs"
              variant="ghost"
              :aria-label="t('Semua penyedia', 'All providers')"
              :aria-pressed="rail === 'all' && !subProvider"
              :class="rail === 'all' && !subProvider && 'bg-accent'"
              @click="rail = 'all'; subProvider = ''"
            >
              <Boxes class="size-4" />
            </Button>
          </AppTooltip>
          <AppTooltip v-if="hasAnyDefaultModel && isModel" :text="t('Tampilkan model default', 'Show default model')">
            <Button
              variant="ghost"
              size="icon-xs"
              :aria-label="t('Tampilkan model default', 'Show default model')"
              :aria-pressed="rail === 'default'"
              :class="rail === 'default' && 'bg-accent'"
              @click="rail = 'default'; subProvider = ''"
            >
              <Star class="size-4 text-warning" />
            </Button>
          </AppTooltip>

          <template v-if="grouped.teams">
            <div class="my-0.5 h-px w-6 shrink-0 bg-border" />
            <AppTooltip :text="providerTooltip(grouped.teams)">
              <Button
                size="icon-xs"
                variant="ghost"
                class="relative"
                :disabled="grouped.teams.accounts.length === 1 && grouped.teams.accounts[0].value !== switcher?.value && switchDisabled"
                :aria-label="providerTooltip(grouped.teams)"
                :aria-pressed="rail === grouped.teams.key"
                :class="rail === grouped.teams.key && 'bg-accent'"
                @click="onProviderClick(grouped.teams)"
              >
                <Layers3 class="size-4" />
                <span v-if="activeProviderKey === grouped.teams.key && rail !== grouped.teams.key" class="pointer-events-none absolute right-0.5 bottom-0.5 size-1.5 rounded-full bg-primary" />
              </Button>
            </AppTooltip>
          </template>

          <template v-if="grouped.providers.length">
            <div class="my-0.5 h-px w-6 shrink-0 bg-border" />
            <AppTooltip v-for="group in grouped.providers" :key="group.key" :text="providerTooltip(group)">
              <Button
                size="icon-xs"
                variant="ghost"
                class="relative"
                :disabled="group.accounts.length === 1 && group.accounts[0].value !== switcher?.value && switchDisabled"
                :aria-label="providerTooltip(group)"
                :aria-pressed="rail === group.key"
                :class="rail === group.key && 'bg-accent'"
                @click="onProviderClick(group)"
              >
                <AgentLogo :name="group.label" :command="group.command" class="size-4" />
                <span v-if="activeProviderKey === group.key && rail !== group.key" class="pointer-events-none absolute right-0.5 bottom-0.5 size-1.5 rounded-full bg-primary" />
              </Button>
            </AppTooltip>
          </template>

          <!-- Standalone model sub-providers when switcher is absent -->
          <template v-if="!switcher && rows.length && isModel && modelSubProviders.length">
            <div class="my-0.5 h-px w-6 shrink-0 bg-border" />
            <AppTooltip v-for="p in modelSubProviders" :key="p" :text="p">
              <Button size="icon-xs" variant="ghost" :aria-label="p" :aria-pressed="rail === 'all' && subProvider === p" :class="rail === 'all' && subProvider === p && 'bg-accent'" @click="rail = 'all'; subProvider = p">
                <AgentLogo :name="p" command="" class="size-4" />
              </Button>
            </AppTooltip>
          </template>
        </div>

        <!-- Middle panel: Search + Accounts (for multi-account providers) + Models / All providers -->
        <div v-if="showMiddle" class="flex min-w-0 flex-1 flex-col rounded-md bg-popover pb-2 ps-2 text-popover-foreground">
          <div class="mb-1 flex h-9 shrink-0 items-center gap-1 pe-2 text-muted-foreground focus-within:border-ring">
            <Search class="size-3.5 shrink-0" />
            <Input ref="search" v-model="query" :placeholder="searchPlaceholder" :aria-label="t('Cari', 'Search') + ' ' + option.name" class="h-8 border-0 bg-transparent px-0 text-xs shadow-none focus-visible:ring-0 md:text-xs dark:bg-transparent" />
          </div>

          <div ref="list" class="overlay-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain">
            <!-- View A: All providers -->
            <template v-if="switcher && rail === 'all'">
              <div v-for="section in allSections" :key="section.provider.key" class="mb-2 last:mb-0">
                <!-- Single-account provider without models: one direct switch row -->
                <template v-if="section.provider.accounts.length === 1 && !section.models.length">
                  <AppTooltip :text="section.provider.accounts[0].name">
                    <Button
                      variant="ghost"
                      :disabled="switchDisabled && !section.active"
                      :aria-pressed="section.active"
                      class="h-8 w-full justify-start gap-1.5 rounded !px-1.5 text-xs"
                      :class="section.active && 'bg-accent'"
                      @click="section.active ? (rail = section.provider.key) : pickSwitch(section.provider.accounts[0].value)"
                    >
                      <Layers3 v-if="section.provider.team" class="size-3.5 shrink-0" />
                      <AgentLogo v-else :name="section.provider.label" :command="section.provider.command" class="size-3.5 shrink-0" />
                      <span class="truncate">{{ section.provider.accounts[0].name }}</span>
                      <span v-if="section.provider.accounts[0].defaultModel" class="ml-auto truncate text-[10px] text-muted-foreground">{{ defaultModelLabel(section.provider.accounts[0]) }}</span>
                      <Check v-if="section.active" class="size-3 shrink-0" :class="!section.provider.accounts[0].defaultModel && 'ml-auto'" />
                    </Button>
                  </AppTooltip>
                </template>

                <!-- Provider with models and/or multiple accounts -->
                <template v-else>
                  <div class="mb-1 flex items-center gap-1.5 px-1.5 pt-1 text-[10px] font-medium text-muted-foreground">
                    <Layers3 v-if="section.provider.team" class="size-3 shrink-0" />
                    <AgentLogo v-else :name="section.provider.label" :command="section.provider.command" class="size-3 shrink-0" />
                    <Button
                      v-if="section.provider.accounts.length === 1 && !section.active"
                      variant="ghost"
                      size="sm"
                      class="h-5 min-w-0 px-1 text-[10px] font-medium text-muted-foreground hover:text-foreground"
                      :disabled="switchDisabled"
                      @click="pickSwitch(section.provider.accounts[0].value)"
                    >
                      <span class="truncate">{{ section.provider.label }}</span>
                    </Button>
                    <span v-else class="truncate">{{ section.provider.label }}</span>
                    <span v-if="section.provider.accounts.length > 1" class="ml-auto shrink-0 opacity-75">
                      {{ section.provider.accounts.length }} {{ section.provider.team ? t("tim", "teams") : t("akun", "accounts") }}
                    </span>
                  </div>

                  <div v-if="section.provider.accounts.length > 1" class="mb-1 flex flex-wrap gap-1 px-1">
                    <AppTooltip v-for="acc in section.accounts" :key="acc.value" :text="acc.defaultModel ? `${acc.name} · ${defaultModelLabel(acc)}` : acc.name">
                      <Button
                        variant="ghost"
                        size="sm"
                        :disabled="switchDisabled && acc.value !== switcher.value"
                        :aria-pressed="acc.value === switcher.value"
                        class="h-6 max-w-full gap-1 rounded-md border px-2 text-[11px]"
                        :class="acc.value === switcher.value ? 'border-primary/40 bg-accent text-accent-foreground' : 'border-border/60 bg-muted/40 hover:bg-accent/70'"
                        @click="acc.value === switcher.value ? (rail = section.provider.key) : pickSwitch(acc.value)"
                      >
                        <Check v-if="acc.value === switcher.value" class="size-3 shrink-0" />
                        <span class="truncate">{{ acc.accountLabel }}</span>
                      </Button>
                    </AppTooltip>
                  </div>

                  <!-- Models of this provider -->
                  <AppTooltip v-for="model in section.models" :key="`${section.provider.key}:${model.modelValue}`" :text="model.description || model.name">
                    <Button
                      variant="ghost"
                      :aria-pressed="model.active"
                      :disabled="section.active ? disabled : switchDisabled"
                      class="h-8 w-full justify-start gap-1.5 rounded !px-1.5 text-xs"
                      :class="model.active && 'bg-accent'"
                      @click="section.active ? select(model.modelValue) : pickSwitch(model.profileValue, model.modelValue)"
                    >
                      <AgentLogo :name="model.name" command="" class="size-3.5 shrink-0" />
                      <span class="truncate">{{ model.name }}</span>
                      <span v-if="model.meta" class="truncate text-[10px] text-muted-foreground">{{ model.meta }}</span>
                      <Check v-if="model.active" class="size-3 shrink-0" />
                      <Star v-if="model.isDefault" class="size-3 shrink-0 fill-current text-warning" />
                    </Button>
                  </AppTooltip>
                </template>
              </div>
              <p v-if="!allSections.length" class="p-2 text-muted-foreground">{{ t("Tidak ditemukan.", "No results.") }}</p>
            </template>

            <!-- View B: Default models -->
            <template v-else-if="rail === 'default'">
              <AppTooltip v-for="entry in defaultModelEntries" :key="`${entry.profileValue}:${entry.modelValue}`" :text="entry.profileName ? `${entry.profileName} · ${entry.modelLabel}` : entry.modelLabel">
                <Button
                  variant="ghost"
                  :aria-pressed="entry.active && entry.currentModel"
                  :disabled="entry.active ? disabled : switchDisabled"
                  class="h-8 w-full justify-start gap-1.5 rounded !px-1.5 text-xs"
                  :class="entry.active && entry.currentModel && 'bg-accent'"
                  @click="entry.active ? select(entry.modelValue) : pickSwitch(entry.profileValue, entry.modelValue)"
                >
                  <AgentLogo :name="entry.modelLabel" :command="entry.command" class="size-3.5 shrink-0" />
                  <span class="truncate">{{ entry.modelLabel }}</span>
                  <span v-if="entry.profileName" class="truncate text-[10px] text-muted-foreground">{{ entry.profileName }}</span>
                  <Check v-if="entry.active && entry.currentModel" class="size-3 shrink-0" />
                  <Star class="ml-auto size-3 shrink-0 fill-current text-warning" />
                </Button>
              </AppTooltip>
              <p v-if="!defaultModelEntries.length" class="p-2 text-muted-foreground">{{ t("Belum ada model default.", "No default models set.") }}</p>
            </template>

            <!-- View C: Inactive multi-account provider -->
            <template v-else-if="selectedProvider && !isViewingActiveProvider">
              <div class="mb-1 flex items-center gap-1.5 px-1.5 py-1 text-[10px] font-medium text-muted-foreground">
                <Layers3 v-if="selectedProvider.team" class="size-3 shrink-0" />
                <AgentLogo v-else :name="selectedProvider.label" :command="selectedProvider.command" class="size-3 shrink-0" />
                <span class="truncate">{{ selectedProvider.label }}</span>
                <span class="ml-auto shrink-0 opacity-75">
                  {{ selectedProvider.accounts.length }} {{ selectedProvider.team ? t("tim", "teams") : t("akun", "accounts") }}
                </span>
              </div>
              <AppTooltip v-for="acc in selectedAccounts" :key="acc.value" :text="acc.name">
                <Button
                  variant="ghost"
                  :disabled="switchDisabled"
                  class="h-8 w-full justify-start gap-1.5 rounded !px-1.5 text-xs"
                  @click="pickSwitch(acc.value)"
                >
                  <Layers3 v-if="acc.team" class="size-3.5 shrink-0" />
                  <AgentLogo v-else :name="acc.name" :command="acc.command ?? ''" class="size-3.5 shrink-0" />
                  <span class="truncate">{{ acc.accountLabel }}</span>
                  <span v-if="acc.defaultModel" class="ml-auto truncate text-[10px] text-muted-foreground">{{ defaultModelLabel(acc) }}</span>
                </Button>
              </AppTooltip>
              <p v-if="!selectedAccounts.length" class="p-2 text-muted-foreground">{{ t("Tidak ditemukan.", "No results.") }}</p>
            </template>

            <!-- View D: Active provider accounts, sub-provider filter, and live models -->
            <template v-else>
              <div v-if="selectedProvider && selectedProvider.accounts.length > 1 && selectedAccounts.length" :class="Boolean(visibleRows.length || (switcher && isModel && modelSubProviders.length)) && 'mb-2 border-b border-border/60 pb-2'">
                <div class="mb-1 flex items-center gap-1.5 px-1 text-[10px] font-medium text-muted-foreground">
                  <span class="truncate">{{ selectedProvider.team ? t("Orkestrator", "Orchestrators") : t("Akun", "Accounts") }} · {{ selectedProvider.label }}</span>
                  <span class="ml-auto shrink-0 opacity-75">{{ selectedProvider.accounts.length }}</span>
                </div>
                <div class="flex flex-wrap gap-1 px-0.5">
                  <AppTooltip v-for="acc in selectedAccounts" :key="acc.value" :text="acc.defaultModel ? `${acc.name} · ${defaultModelLabel(acc)}` : acc.name">
                    <Button
                      variant="ghost"
                      size="sm"
                      :disabled="switchDisabled && acc.value !== switcher?.value"
                      :aria-pressed="acc.value === switcher?.value"
                      class="h-6 max-w-full gap-1 rounded-md border px-2 text-[11px]"
                      :class="acc.value === switcher?.value ? 'border-primary/40 bg-accent text-accent-foreground' : 'border-border/60 bg-muted/40 hover:bg-accent/70'"
                      @click="acc.value !== switcher?.value && pickSwitch(acc.value)"
                    >
                      <Check v-if="acc.value === switcher?.value" class="size-3 shrink-0" />
                      <span class="truncate">{{ acc.accountLabel }}</span>
                    </Button>
                  </AppTooltip>
                </div>
              </div>

              <!-- Model route sub-providers (e.g. Jcode's Anthropic/OpenAI/Google/OpenRouter) -->
              <div v-if="switcher && isModel && modelSubProviders.length" class="mb-1.5 flex flex-wrap gap-1 px-0.5">
                <Button
                  variant="ghost"
                  size="sm"
                  :aria-pressed="!subProvider"
                  class="h-6 rounded-md border px-2 text-[11px]"
                  :class="!subProvider ? 'border-primary/40 bg-accent text-accent-foreground' : 'border-border/60 bg-muted/40'"
                  @click="subProvider = ''"
                >
                  {{ t("Semua", "All") }}
                </Button>
                <Button
                  v-for="p in modelSubProviders"
                  :key="p"
                  variant="ghost"
                  size="sm"
                  :aria-pressed="subProvider === p"
                  class="h-6 gap-1 rounded-md border px-2 text-[11px]"
                  :class="subProvider === p ? 'border-primary/40 bg-accent text-accent-foreground' : 'border-border/60 bg-muted/40'"
                  @click="subProvider = p"
                >
                  <AgentLogo :name="p" command="" class="size-3 shrink-0" />
                  <span>{{ p }}</span>
                </Button>
              </div>

              <AppTooltip v-for="(row, index) in visibleRows" :key="row.value" :text="row.description || row.name">
                <Button variant="ghost" :aria-pressed="row.value === option.currentValue" :disabled="disabled" class="h-8 w-full justify-start gap-1.5 rounded !px-1.5 text-xs" :class="row.value === option.currentValue && 'bg-accent'" @click="select(row.value)">
                  <AgentLogo v-if="isModel" :name="row.name" command="" class="size-3.5 shrink-0" />
                  <span class="truncate">{{ row.name }}</span><span class="truncate text-[10px] text-muted-foreground">{{ row.providers.join(', ') || row.group }}</span>
                  <Check v-if="row.value === option.currentValue" class="size-3 shrink-0" />
                  <Star v-if="defaultModel === row.value" class="size-3 shrink-0 fill-current text-warning" />
                  <kbd v-if="isModel && modelPickActions[index] && shortcutLabel(modelPickActions[index])" class="ml-auto rounded bg-muted px-1 text-[10px] text-muted-foreground">{{ shortcutLabel(modelPickActions[index]) }}</kbd>
                </Button>
              </AppTooltip>
              <p v-if="!visibleRows.length && !(selectedProvider && selectedProvider.accounts.length > 1 && selectedAccounts.length)" class="p-2 text-muted-foreground">{{ t("Tidak ditemukan.", "No results.") }}</p>
            </template>
          </div>
        </div>

        <!-- Right panel: Sibling session options (Thinking Level, Mode, etc.) -->
        <div v-if="showRightPanel" class="overlay-scroll shrink-0 overflow-y-auto overscroll-contain rounded-md bg-muted/60 pb-2 ps-0.5" :class="showMiddle ? 'w-max max-w-[40%]' : 'min-w-0 flex-1'">
          <section v-for="(panel, pi) in panels" :key="panel.option.id" class="flex flex-col" :class="pi ? 'mt-2 pt-2' : ''">
            <div class="mb-1 flex h-9 items-center px-1.5 text-muted-foreground"><span class="truncate">{{ panel.option.name }}</span></div>
            <Button v-for="item in panel.items" :key="item.value" variant="ghost" :disabled="disabled" :aria-pressed="item.value === panel.option.currentValue" class="flex h-8 w-full justify-between gap-2 !px-1.5 text-xs" @click="item.value !== panel.option.currentValue && emit('changeSibling', panel.option, item.value)">
              <span class="min-w-0 truncate">{{ item.name }}</span><span class="grid size-3 shrink-0 place-items-center"><Check v-if="item.value === panel.option.currentValue" class="size-3" /></span>
            </Button>
          </section>
        </div>
      </div>
      <div v-if="isModel && (canSetDefault || accessLabel)" class="flex shrink-0 items-center justify-between bg-muted/40 p-1">
        <Button v-if="canSetDefault && option.currentValue" variant="ghost" size="sm" class="h-7 min-w-0 text-xs" :disabled="disabled" :aria-pressed="defaultModel === option.currentValue" @click="emit('toggleDefault', option.currentValue)">
          <Star class="size-3" :class="defaultModel === option.currentValue && 'fill-current text-warning'" />{{ t("Model default profil", "Profile default model") }}
        </Button>
        <span v-if="accessLabel" class="ml-auto flex min-w-0 items-center gap-1 px-2 text-[10px] text-muted-foreground"><ShieldCheck class="size-3 shrink-0" /><span class="truncate">{{ accessLabel }}</span></span>
      </div>
    </PopoverContent>
  </Popover>
</template>
