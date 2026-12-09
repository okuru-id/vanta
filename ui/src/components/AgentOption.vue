<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Boxes, Check, ChevronDown, Cpu, Search, ShieldCheck, Star } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { t } from "@/lib/i18n";
import { matchesShortcut, modelPickActions, shortcutLabel } from "@/lib/shortcuts";
import type { AcpInfo, AcpOption } from "@/types";

const props = defineProps<{
  option: AcpOption; disabled: boolean; modelProviders?: AcpInfo["modelProviders"]; siblings?: AcpOption[];
  accessLabel?: string; defaultModel?: string; canSetDefault?: boolean;
}>();
const emit = defineEmits<{ change: [value: string]; changeSibling: [option: AcpOption, value: string]; toggleDefault: [value: string] }>();
const open = ref(false);
const query = ref("");
const provider = ref("");
const defaultOnly = ref(false);
const search = ref<InstanceType<typeof Input>>();
const list = ref<HTMLElement>();
const isModel = computed(() => (props.option.category ?? props.option.id) === "model");
const rows = computed(() => (props.option.options ?? []).flatMap(entry => {
  const group = "options" in entry ? entry.name : "";
  return ("options" in entry ? entry.options : [entry]).map(item => ({
    ...item, group, providers: props.modelProviders?.[item.value] ?? [],
  }));
}));
const providers = computed(() => [...new Set(rows.value.flatMap(row => row.providers))]);
const visible = computed(() => {
  const term = query.value.trim().toLowerCase();
  return rows.value.filter(row => (!provider.value || row.providers.includes(provider.value))
    && (!defaultOnly.value || row.value === props.defaultModel)
    && [row.name, row.value, row.group, ...row.providers].join(" ").toLowerCase().includes(term));
});
const current = computed(() => rows.value.find(row => row.value === props.option.currentValue)?.name ?? props.option.currentValue);
const panels = computed(() => (props.siblings ?? []).map(option => {
  const items = (option.options ?? []).flatMap(item => "options" in item ? item.options : [item]);
  return { option, items, current: items.find(item => item.value === option.currentValue)?.name ?? option.currentValue };
}));
const thinking = computed(() => panels.value.find(({ option }) => /thinking|reasoning|effort/i.test([option.category, option.id, option.name].join(" ")))?.current);
watch(open, () => { query.value = ""; provider.value = ""; defaultOnly.value = false; });
function select(value: string) {
  if (props.disabled) return;
  if (value !== props.option.currentValue) emit("change", value);
  open.value = false;
}
function onKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const index = isModel.value ? modelPickActions.findIndex(action => matchesShortcut(action, event)) : -1;
  if (index >= 0 && visible.value[index]) {
    event.preventDefault();
    event.stopPropagation();
    select(visible.value[index].value);
    return;
  }
  const buttons = Array.from(list.value?.querySelectorAll("button") ?? []);
  const focused = buttons.indexOf(document.activeElement as HTMLButtonElement);
  if (focused < 0 && document.activeElement !== search.value?.$el) return;
  if (event.key === "Enter" && focused < 0 && visible.value[0]) {
    event.preventDefault();
    select(visible.value[0].value);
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
        <Button variant="secondary" size="sm" class="h-6 min-w-0 max-w-full gap-1 rounded-md px-2 font-mono text-xs" :disabled="disabled" :aria-label="[option.name, current, thinking].filter(Boolean).join(' · ')">
          <Cpu v-if="isModel" class="size-3.5" /><span v-else>{{ option.name }}</span>
          <span class="truncate">{{ current }}</span><span v-if="thinking" class="truncate text-muted-foreground">{{ thinking }}</span>
          <ChevronDown class="size-3" />
        </Button>
      </PopoverTrigger>
    </AppTooltip>
    <PopoverContent side="top" align="end" :side-offset="5" :collision-padding="8"
      class="flex max-h-[min(24rem,var(--reka-popover-content-available-height))] flex-col overflow-hidden rounded-lg p-0 font-mono text-xs"
      :class="panels.length ? 'w-[32rem]' : 'w-80'" :aria-label="option.name"
      @open-auto-focus.prevent="search?.$el.focus()" @keydown="onKey">
      <div class="flex min-h-0 flex-1">
        <div v-if="isModel && (providers.length || defaultModel)" class="flex w-10 shrink-0 flex-col items-center gap-1 overflow-y-auto border-r bg-muted/30 py-1">
          <AppTooltip :text="t('Semua penyedia', 'All providers')"><Button size="icon-xs" variant="ghost" :aria-label="t('Semua penyedia', 'All providers')" :aria-pressed="!provider && !defaultOnly" :class="!provider && !defaultOnly && 'bg-accent'" @click="provider = ''; defaultOnly = false"><Boxes /></Button></AppTooltip>
          <AppTooltip v-if="defaultModel" :text="t('Tampilkan model default', 'Show default model')"><Button variant="ghost" size="icon-xs" :aria-label="t('Tampilkan model default', 'Show default model')" :aria-pressed="defaultOnly" :class="defaultOnly && 'bg-accent'" @click="provider = ''; defaultOnly = true"><Star class="text-warning" /></Button></AppTooltip>
          <AppTooltip v-for="p in providers" :key="p" :text="p"><Button size="icon-xs" variant="ghost" :aria-label="p" :aria-pressed="provider === p" :class="provider === p && 'bg-accent'" @click="provider = p; defaultOnly = false"><AgentLogo :name="p" command="" class="size-4" /></Button></AppTooltip>
        </div>
        <div class="flex min-w-0 flex-1 flex-col px-2 pb-2">
          <div class="mb-1 flex h-9 shrink-0 items-center gap-1 border-b text-muted-foreground focus-within:border-ring">
            <Search class="size-3.5 shrink-0" />
            <Input ref="search" v-model="query" :placeholder="isModel ? t('Cari model…', 'Search models…') : t('Cari…', 'Search…')" :aria-label="t('Cari', 'Search') + ' ' + option.name" class="h-8 border-0 bg-transparent px-0 text-xs shadow-none focus-visible:ring-0 md:text-xs dark:bg-transparent" />
          </div>
          <div ref="list" class="min-h-0 overflow-y-auto">
            <AppTooltip v-for="(row, index) in visible" :key="row.value" :text="row.description || row.name">
              <Button variant="ghost" :aria-pressed="row.value === option.currentValue" :disabled="disabled" class="h-8 w-full justify-start gap-1.5 rounded px-1.5 text-xs" :class="row.value === option.currentValue && 'bg-accent'" @click="select(row.value)">
                <AgentLogo v-if="isModel" :name="row.name" command="" class="size-3.5" />
                <span class="truncate">{{ row.name }}</span><span class="truncate text-[10px] text-muted-foreground">{{ row.providers.join(', ') || row.group }}</span>
                <Check v-if="row.value === option.currentValue" class="size-3" />
                <Star v-if="defaultModel === row.value" class="size-3 fill-current text-warning" />
                <kbd v-if="isModel && modelPickActions[index] && shortcutLabel(modelPickActions[index])" class="ml-auto rounded bg-muted px-1 text-[10px] text-muted-foreground">{{ shortcutLabel(modelPickActions[index]) }}</kbd>
              </Button>
            </AppTooltip>
            <p v-if="!visible.length" class="p-2 text-muted-foreground">{{ t("Tidak ditemukan.", "No results.") }}</p>
          </div>
        </div>
        <div v-if="panels.length" class="w-[34%] shrink-0 overflow-y-auto border-l px-2 pb-2">
          <section v-for="panel in panels" :key="panel.option.id">
            <div class="mb-1 flex h-9 items-center border-b text-muted-foreground"><span class="truncate">{{ panel.option.name }}</span></div>
            <Button v-for="item in panel.items" :key="item.value" variant="ghost" :disabled="disabled" :aria-pressed="item.value === panel.option.currentValue" class="h-8 w-full justify-between px-1 text-xs" @click="item.value !== panel.option.currentValue && emit('changeSibling', panel.option, item.value)">
              <span class="truncate">{{ item.name }}</span><Check v-if="item.value === panel.option.currentValue" class="size-3" />
            </Button>
          </section>
        </div>
      </div>
      <div v-if="isModel && (canSetDefault || accessLabel)" class="flex shrink-0 items-center justify-between border-t bg-muted/20 p-1">
        <Button v-if="canSetDefault && option.currentValue" variant="ghost" size="sm" class="h-7 min-w-0 text-xs" :disabled="disabled" :aria-pressed="defaultModel === option.currentValue" @click="emit('toggleDefault', option.currentValue)">
          <Star class="size-3" :class="defaultModel === option.currentValue && 'fill-current text-warning'" />{{ t("Model default profil", "Profile default model") }}
        </Button>
        <span v-if="accessLabel" class="ml-auto flex min-w-0 items-center gap-1 px-2 text-[10px] text-muted-foreground"><ShieldCheck class="size-3 shrink-0" /><span class="truncate">{{ accessLabel }}</span></span>
      </div>
    </PopoverContent>
  </Popover>
</template>
