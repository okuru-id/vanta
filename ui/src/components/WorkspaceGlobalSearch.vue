<script lang="ts">
export type SearchFilterView = "logs" | "orchestrators" | "proxy" | "snippets" | "vault";
</script>

<script setup lang="ts">
import { computed, ref, shallowRef, watch } from "vue";
import { X } from "@lucide/vue";
import { Combobox, ComboboxAnchor, ComboboxInput, ComboboxItem, ComboboxList, ComboboxViewport } from "@/components/ui/combobox";
import { InputGroupButton } from "@/components/ui/input-group";
import { invoke, type ActivityLogRow, type ConnectionLogLine } from "@/lib/activityIpc";
import { activityLogEntries } from "@/lib/activityLogEntries";
import { filterOrchestratorRows, threadSearchText, type AgentThread } from "@/lib/agentThreads";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { locked } from "@/lib/master";
import { ENDPOINTS_KEY, type ProxyRow } from "@/lib/proxy-apps";
import { shortcutAria, shortcutLabel } from "@/lib/shortcuts";
import { useSnippets } from "@/lib/snippets";
import { useVaultEntries } from "@/lib/vault";
import { endpoint, KINDS, type Profile } from "@/types";

interface MenuLink {
  id: string;
  label: string;
  open: () => void;
}
interface SearchOption {
  id: string;
  label: string;
  menu: string;
  detail?: string;
  open: () => void;
}
const props = defineProps<{
  threadMode: boolean;
  profiles: Profile[];
  threads: AgentThread[];
  connectionLogs: ConnectionLogLine[];
  menus: MenuLink[];
}>();
const emit = defineEmits<{
  focus: [];
  input: [];
  keydown: [event: KeyboardEvent];
  openProfile: [profile: Profile];
  openThread: [id: string];
  filter: [view: SearchFilterView, query: string];
}>();
const query = defineModel<string>({ required: true });
const anchor = ref<HTMLElement>();
const open = ref(false);
const term = computed(() => query.value.trim().toLowerCase());
const searching = computed(() => open.value && !!term.value && !locked.value);
const snippets = useSnippets();
const vault = useVaultEntries();
const proxies = useDb<ProxyRow[]>(ENDPOINTS_KEY, []);
const history = shallowRef<ActivityLogRow[]>([]);
const loadingLogs = ref(false);
const logEntries = computed(() => activityLogEntries(history.value, props.connectionLogs, props.profiles).reverse());
const MAX_RESULTS_PER_MENU = 5;

watch(locked, (active) => { if (active) open.value = false; });
watch(searching, (active, _, onCleanup) => {
  if (!active) {
    history.value = [];
    loadingLogs.value = false;
    return;
  }
  let current = true;
  onCleanup(() => { current = false; });
  loadingLogs.value = true;
  void invoke<ActivityLogRow[]>("activity_log_list").then(rows => {
    if (current) history.value = rows;
  }).catch(() => {}).finally(() => {
    if (current) loadingLogs.value = false;
  });
});

function matches(...parts: (string | undefined)[]) {
  return parts.join(" ").toLowerCase().includes(term.value);
}

function filterOption(view: SearchFilterView, menu: string, id: string, label: string, text: string, detail?: string): SearchOption {
  return { id: view + ":" + id, label, menu, detail, open: () => emit("filter", view, text) };
}

const options = computed<SearchOption[]>(() => {
  if (!searching.value) return [];

  const menuLinks = props.menus.filter(menu => matches(menu.label)).map(menu => ({
    id: "menu:" + menu.id, label: menu.label, menu: t("Menu", "Menu"), open: menu.open,
  }));
  const connections = props.profiles.filter(profile =>
    matches(profile.name, profile.group, endpoint(profile), KINDS[profile.kind].label),
  );
  function connectionOptions(ssh: boolean): SearchOption[] {
    return connections.filter(profile => (profile.kind === "ssh") === ssh).slice(0, MAX_RESULTS_PER_MENU).map(profile => ({
      id: "profile:" + profile.id,
      label: profile.name,
      menu: ssh ? "SSH" : "VPN",
      detail: [profile.group, endpoint(profile)].filter(Boolean).join(" · "),
      open: () => emit("openProfile", profile),
    }));
  }
  const threads = props.threads.filter(thread => matches(threadSearchText(thread), thread.repo)).slice(0, MAX_RESULTS_PER_MENU).map(thread => ({
    id: "thread:" + thread.id,
    label: thread.title,
    menu: "Agent",
    detail: thread.repo || thread.cwd,
    open: () => emit("openThread", thread.id),
  }));
  const orchestratorOptions = filterOrchestratorRows(query.value).slice(0, MAX_RESULTS_PER_MENU)
    .map(({ orchestrator, coordinator, workers }) => filterOption(
      "orchestrators", t("Orkestrator", "Orchestrators"), orchestrator.id, orchestrator.name, orchestrator.name,
      [coordinator?.name, ...workers.map(worker => worker.name)].filter(Boolean).join(" · "),
    ));
  const proxyOptions = proxies.value.filter(row => matches(row.url)).slice(0, MAX_RESULTS_PER_MENU)
    .map(({ url }) => filterOption("proxy", "Proxy", url, url, url));
  const snippetOptions = snippets.value.filter(row => matches(row.name, row.command)).slice(0, MAX_RESULTS_PER_MENU)
    .map(row => filterOption("snippets", "Snippets", row.id, row.name, row.name, row.tag));
  const vaultOptions = vault.value.filter(row => matches(row.name, row.kind)).slice(0, MAX_RESULTS_PER_MENU)
    .map(row => filterOption("vault", "Vault", row.id, row.name, row.name, row.kind));
  const logOptions = logEntries.value.filter(row => matches(row.label, row.text)).slice(0, MAX_RESULTS_PER_MENU)
    .map(row => filterOption("logs", "Log", row.key, row.text || row.label, query.value.trim(), row.label));

  return [...menuLinks, ...connectionOptions(true), ...connectionOptions(false), ...threads, ...orchestratorOptions, ...proxyOptions, ...snippetOptions, ...vaultOptions, ...logOptions];
});

function select(option: SearchOption) {
  open.value = false;
  option.open();
}

function focus() {
  const input = anchor.value?.querySelector("input");
  input?.focus();
  input?.select();
  open.value = true;
}

function clear() {
  query.value = "";
  focus();
}

defineExpose({ focus });
</script>

<template>
  <Combobox
    :open="searching"
    :disabled="locked"
    :reset-search-term-on-blur="false"
    :reset-search-term-on-select="false"
    class="w-1/3 min-w-36 max-w-72"
    ignore-filter
    open-on-focus
    open-on-click
    loop
    @update:open="open = $event"
  >
    <ComboboxAnchor as-child class="w-full">
      <div
        :id="threadMode ? 'agent-thread-search' : undefined"
        ref="anchor"
        data-window-no-drag
        class="relative h-8 rounded-md border border-input bg-card shadow-xs focus-within:border-ring focus-within:ring-3 focus-within:ring-ring/50 [&>[data-slot=command-input-wrapper]]:h-full [&>[data-slot=command-input-wrapper]]:gap-1.5 [&>[data-slot=command-input-wrapper]]:border-0 [&>[data-slot=command-input-wrapper]]:px-2"
      >
        <ComboboxInput
          v-model="query"
          :placeholder="t('Cari di Vanta…', 'Search Vanta…')"
          :aria-label="t('Pencarian global', 'Global search')"
          :aria-keyshortcuts="shortcutAria('sidebarSearch')"
          :class="query ? 'h-full min-w-0 py-0 pr-7 text-[13px]' : 'h-full min-w-0 py-0 pr-10 text-[13px]'"
          @focus="emit('focus')"
          @input="emit('input')"
          @keydown="emit('keydown', $event)"
        />
        <InputGroupButton v-if="query" class="absolute top-1/2 right-1 -translate-y-1/2" size="icon-xs"
          :aria-label="t('Hapus pencarian', 'Clear search')" @click="clear"><X /></InputGroupButton>
        <kbd v-else-if="shortcutLabel('sidebarSearch')" class="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 whitespace-nowrap rounded bg-secondary px-1 text-[10px]" aria-hidden="true">{{ shortcutLabel('sidebarSearch') }}</kbd>
      </div>
    </ComboboxAnchor>
    <ComboboxList v-if="searching" align="end" class="w-[min(26rem,calc(100vw-2rem))]">
      <ComboboxViewport class="max-h-[min(26rem,60vh)] p-1.5">
        <ComboboxItem v-for="option in options" :key="option.id" :value="option.id" class="gap-3" @select.prevent="select(option)">
          <span class="grid min-w-0 flex-1">
            <span class="truncate font-medium">{{ option.label }}</span>
            <span v-if="option.detail" class="truncate text-xs text-muted-foreground">{{ option.detail }}</span>
          </span>
          <span class="shrink-0 text-xs text-muted-foreground">{{ option.menu }}</span>
        </ComboboxItem>
        <p v-if="loadingLogs || !options.length" role="status" class="px-2 py-2 text-sm text-muted-foreground">
          {{ loadingLogs ? t("Memuat log…", "Loading logs…") : t("Tidak ada hasil.", "No results.") }}
        </p>
      </ComboboxViewport>
    </ComboboxList>
  </Combobox>
</template>
