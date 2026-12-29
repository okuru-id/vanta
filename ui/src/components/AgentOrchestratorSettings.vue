<script setup lang="ts">
import { useTableRoot } from "@/lib/tableActions";
import TableActions from "@/components/TableActions.vue";
import TableAction from "@/components/TableAction.vue";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, nextTick, ref, watch } from "vue";
import { ArrowDown, ArrowDownUp, ArrowUp, ChevronLeft, ChevronRight, Pencil, Plus, Trash2, UsersRound, X } from "@lucide/vue";
import { toast } from "vue-sonner";
import AgentLogo from "@/components/AgentLogo.vue";
import OrchestratorRoleBrief from "@/components/OrchestratorRoleBrief.vue";
import OrchestratorWorkflowDiagram from "@/components/OrchestratorWorkflowDiagram.vue";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Combobox, ComboboxAnchor, ComboboxEmpty, ComboboxInput, ComboboxItem, ComboboxList, ComboboxTrigger, ComboboxViewport } from "@/components/ui/combobox";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCaption, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { agentProfiles as profiles, knownAgentModels, orchestratorRows as rows, removeAgentOrchestrator, saveAgentOrchestrator, workflowHasCycle, workflowNode, type AgentOrchestrator, type OrchestratorWorkflowNode } from "@/lib/agentThreads";
import { confirm } from "@/lib/confirm";
import TableSearch from "@/components/TableSearch.vue";
import { useTableSearch } from "@/lib/tableSearch";
import { useSearchTarget } from "@/lib/global-search/target";
import type { SearchTarget } from "@/lib/global-search/types";
import { locked } from "@/lib/master";
import { lang, t } from "@/lib/i18n";

const { query, term, matches } = useTableSearch();
const props = defineProps<{ target?: SearchTarget }>();
const emit = defineEmits<{ handled: []; needsUi: [active: boolean] }>();
const draft = ref<AgentOrchestrator | null>(null);
const editing = computed(() => !!draft.value?.id);
const saving = ref(false);
const page = ref<HTMLElement | null>(null);

const deleting = ref(false);
watch(() => !!draft.value || saving.value || deleting.value, active => emit("needsUi", active));

async function focusList(id?: string, action = "edit") {
  await nextTick();
  const buttons = Array.from(page.value?.querySelectorAll<HTMLButtonElement>("[data-team-id]") ?? []);
  (buttons.find(el => el.dataset.teamId === id && el.dataset.teamAction === action)
    ?? buttons.find(el => el.dataset.teamId === id && el.dataset.teamAction === "menu")
    ?? buttons.find(el => el.dataset.teamAction === "add"))?.focus();
}

function cancelEditor() {
  if (saving.value) return;
  const id = draft.value?.id;
  draft.value = null;
  void focusList(id);
}


const BRIEF_LIMIT = 600;
const briefLength = (text?: string) => [...(text ?? "")].length;
const selectedWorkers = computed(() => {
  if (!draft.value) return [];
  const byId = new Map(profiles.value.map(profile => [profile.id, profile]));
  return draft.value.workerIds.flatMap(id => {
    const profile = byId.get(id);
    return profile && id !== draft.value?.coordinatorId ? [profile] : [];
  });
});
const availableWorkers = computed(() => {
  const team = draft.value;
  if (!team) return [];
  const used = new Set([team.coordinatorId, ...team.workerIds]);
  return profiles.value.filter(profile => !used.has(profile.id));
});
const workerPickerOpen = ref(false);
const workerQuery = ref("");
function openWorkerPicker(open: boolean) {
  workerPickerOpen.value = open;
  workerQuery.value = "";
}
function addWorker(id: unknown) {
  if (typeof id !== "string" || !availableWorkers.value.some(profile => profile.id === id)) return;
  chooseWorker(id, true);
  openWorkerPicker(false);
}
async function removeWorker(id: string) {
  chooseWorker(id, false);
  await nextTick();
  page.value?.querySelector<HTMLButtonElement>("#orchestrator-add-worker")?.focus();
}
const templateStatus = ref("");
const editorTab = ref("team");
const workflowError = ref("");
const diagramNodes = computed(() => selectedWorkers.value.map(profile => ({
  ...nodeFor(profile.id), id: profile.id, name: profile.name,
})));
function nodeFor(id: string): OrchestratorWorkflowNode {
  return draft.value ? workflowNode(draft.value, id) ?? {} : {};
}
function modelsForWorker(id: string) {
  const value = knownAgentModels.value[id];
  return Array.isArray(value) ? value : undefined;
}
function updateNode(id: string, patch: Partial<OrchestratorWorkflowNode>) {
  if (!draft.value || saving.value) return;
  draft.value.workflow = { ...draft.value.workflow, [id]: { ...nodeFor(id), ...patch } };
}
function dependency(worker: string, prerequisite: string, enabled: boolean) {
  const team = draft.value;
  if (!team || saving.value || worker === prerequisite || !team.workerIds.includes(worker) || !team.workerIds.includes(prerequisite)) return;
  const node = nodeFor(worker);
  const dependsOn = enabled ? [...new Set([...(node.dependsOn ?? []), prerequisite])]
    : (node.dependsOn ?? []).filter(id => id !== prerequisite);
  const workflow = { ...team.workflow, [worker]: { ...node, dependsOn } };
  if (workflowHasCycle({ ...team, workflow })) {
    workflowError.value = t("Hubungan ini membuat siklus. Pilih worker yang tidak saling menunggu.", "That link creates a cycle. Choose workers that do not wait on each other.");
    return;
  }
  team.workflow = workflow;
  workflowError.value = "";
}
function pruneWorkflow(team: AgentOrchestrator) {
  const workers = new Set(team.workerIds);
  const available = new Set(profiles.value.filter(profile => profile.id !== team.coordinatorId && !workers.has(profile.id)).map(profile => profile.id));
  return Object.fromEntries(Object.entries(team.workflow ?? {}).flatMap<[string, OrchestratorWorkflowNode]>(([id, node]) => {
    if (id === team.coordinatorId) return [[id, { role: node.role, permission: node.permission }]];
    if (!workers.has(id)) return [];
    return [[id, {
      ...node,
      dependsOn: node.dependsOn?.filter(dep => workers.has(dep)),
      modelId: node.modelId?.trim() || undefined,
      failoverProfileId: node.failoverProfileId && available.has(node.failoverProfileId) ? node.failoverProfileId : undefined,
    }]];
  }));
}
function briefFor(id: string) {
  const briefs = draft.value?.workerBriefs;
  return briefs && Object.prototype.hasOwnProperty.call(briefs, id) ? briefs[id] : "";
}
function setBrief(id: string, brief: string) {
  if (draft.value) draft.value.workerBriefs = { ...draft.value.workerBriefs, [id]: brief };
}
function applyProductTeam() {
  const value = draft.value;
  if (!value || saving.value) return;
  if (!value.name.trim()) value.name = t("Tim Produk", "Product Team");
  if (!value.coordinatorBrief?.trim()) {
    value.coordinatorBrief = t(
      "Lead: pahami tujuan pengguna, bagi pekerjaan tanpa tumpang tindih, lalu rangkum hasil dan keputusan yang masih terbuka.",
      "Lead: clarify the user's goal, assign non-overlapping work, then summarize results and open decisions.",
    );
  }
  if (!nodeFor(value.coordinatorId).role) updateNode(value.coordinatorId, { role: "Lead" });
  const roles = ["Product Manager", "UI/UX", "QA"];
  const suggestions = [
    t("Product Manager: rumuskan masalah, batas pekerjaan, dan kriteria penerimaan. Utamakan nilai bagi pengguna.", "Product Manager: define the problem, scope, and acceptance criteria. Prioritize user value."),
    t("UI/UX: tinjau alur, hierarki, dan aksesibilitas. Gunakan komponen yang sudah ada sebelum mengusulkan yang baru.", "UI/UX: review flow, hierarchy, and accessibility. Reuse existing components before proposing new ones."),
    t("QA: periksa kriteria penerimaan dan regresi; laporkan apa yang diuji dan apa yang belum bisa diverifikasi.", "QA: check acceptance criteria and regressions, reporting what was tested and what could not be verified."),
  ];
  selectedWorkers.value.forEach((worker, index) => {
    if (roles[index] && !nodeFor(worker.id).role) updateNode(worker.id, { role: roles[index] });
    if (suggestions[index] && !briefFor(worker.id).trim()) setBrief(worker.id, suggestions[index]);
  });
  templateStatus.value = t("Templat diterapkan ke kolom kosong. Tinjau sebelum menyimpan.", "Template filled blank fields. Review before saving.");
}
type SortKey = "name" | "coordinator" | "workers";
const sortColumns = computed<{ key: SortKey; label: string }[]>(() => [
  { key: "name", label: t("Nama", "Name") },
  { key: "coordinator", label: t("Koordinator", "Coordinator") },
  { key: "workers", label: t("Worker", "Workers") },
]);
const sortKey = ref<SortKey>("name");
const descending = ref(false);
const tablePage = ref(1);
const PAGE_SIZE = 10;
const collator = computed(() => new Intl.Collator(lang.value, { numeric: true, sensitivity: "base" }));
type TeamRow = (typeof rows.value)[number];
function sortValue(row: TeamRow) {
  if (sortKey.value === "coordinator") return row.coordinator?.name ?? "";
  if (sortKey.value === "workers") return row.workers.map(worker => worker.name).join(", ");
  return row.orchestrator.name;
}
watch(term, () => { tablePage.value = 1; });
const sortedRows = computed(() => rows.value
  .filter(row => matches(row.orchestrator.name, row.coordinator?.name, ...row.workers.map(worker => worker.name)))
  .sort((a, b) => (descending.value ? -1 : 1)
  * (collator.value.compare(sortValue(a), sortValue(b)) || collator.value.compare(a.orchestrator.name, b.orchestrator.name))));
const totalPages = computed(() => Math.max(1, Math.ceil(sortedRows.value.length / PAGE_SIZE)));
const pageLimit = computed(() => Math.min(tablePage.value, totalPages.value));
const firstTeam = computed(() => (pageLimit.value - 1) * PAGE_SIZE);
const visibleRows = computed(() => sortedRows.value.slice(firstTeam.value, firstTeam.value + PAGE_SIZE));
watch(totalPages, count => { tablePage.value = Math.min(tablePage.value, count); });
const { highlighted } = useSearchTarget(props, () => emit("handled"), async target => {
  query.value = "";
  if (!rows.value.some(row => row.orchestrator.id === target.id)) return -1;
  if (draft.value) {
    if (saving.value) return;
    const accepted = await confirm({
      title: t("Beralih dari formulir?", "Leave this form?"),
      description: t("Perubahan yang belum disimpan dapat hilang.", "Unsaved changes may be lost."),
      action: t("Lanjutkan", "Continue"),
    });
    if (!accepted || props.target !== target || locked.value) return;
    draft.value = null;
  }
  return sortedRows.value.findIndex(row => row.orchestrator.id === target.id);
}, { root: () => page.value, reveal: index => { tablePage.value = Math.floor(index / PAGE_SIZE) + 1; } });
function sortBy(key: SortKey) {
  descending.value = key === sortKey.value ? !descending.value : false;
  sortKey.value = key;
  tablePage.value = 1;
}

const canSave = computed(() => {
  const value = draft.value;
  return value && value.name.trim() && profiles.value.some(profile => profile.id === value.coordinatorId)
    && selectedWorkers.value.length > 0 && !workflowHasCycle(value)
    && briefLength(value.coordinatorBrief) <= BRIEF_LIMIT
    && selectedWorkers.value.every(worker => briefLength(briefFor(worker.id)) <= BRIEF_LIMIT
      && briefLength(nodeFor(worker.id).modelId?.trim()) <= 200);
});

async function edit(orchestrator?: AgentOrchestrator) {
  if (deleting.value) return;
  openWorkerPicker(false);
  templateStatus.value = "";
  workflowError.value = "";
  editorTab.value = "team";
  draft.value = orchestrator
    ? { ...orchestrator, workerIds: [...orchestrator.workerIds], workerBriefs: { ...orchestrator.workerBriefs }, workflow: pruneWorkflow(orchestrator) }
    : { id: "", name: "", coordinatorId: profiles.value[0]?.id ?? "", workerIds: [], coordinatorBrief: "", workerBriefs: {} };
  await nextTick();
  page.value?.querySelector<HTMLInputElement>("#orchestrator-name")?.focus();
}

function chooseCoordinator(id: string) {
  if (!draft.value) return;
  draft.value.coordinatorId = id;
  draft.value.workerIds = draft.value.workerIds.filter(worker => worker !== id);
  draft.value.workflow = pruneWorkflow(draft.value);
  workflowError.value = "";
}

function chooseWorker(id: string, checked: boolean) {
  if (!draft.value) return;
  draft.value.workerIds = checked ? [...new Set([...draft.value.workerIds, id])] : draft.value.workerIds.filter(worker => worker !== id);
  draft.value.workflow = pruneWorkflow(draft.value);
  workflowError.value = "";
}

async function save() {
  const value = draft.value;
  if (!value || !canSave.value || saving.value) return;
  saving.value = true;
  try {
    await saveAgentOrchestrator({
      name: value.name.trim(),
      coordinatorId: value.coordinatorId,
      workerIds: selectedWorkers.value.map(profile => profile.id),
      coordinatorBrief: value.coordinatorBrief?.trim() ?? "",
      workflow: pruneWorkflow({ ...value, workerIds: selectedWorkers.value.map(profile => profile.id) }),
      workerBriefs: Object.fromEntries(selectedWorkers.value.map(profile => [profile.id, briefFor(profile.id).trim()]).filter(([, brief]) => brief)),
    }, value.id || undefined);
    draft.value = null;
    await focusList(value.id);
  } catch (error) {
    toast.error(t("Gagal menyimpan orkestrator", "Could not save orchestrator"), { description: String(error) });
  } finally {
    saving.value = false;
  }
}

async function remove(orchestrator: AgentOrchestrator) {
  if (deleting.value) return;
  const approved = await confirm({
    title: t(`Hapus tim “${orchestrator.name}”?`, `Delete team “${orchestrator.name}”?`),
    description: t("Thread yang sudah dibuat tetap tersimpan.", "Existing threads are kept."),
    action: t("Hapus tim", "Delete team"),
    destructive: true,
  });
  if (!approved) {
    void focusList(orchestrator.id, "delete");
    return;
  }
  if (deleting.value) return;
  deleting.value = true;
  try {
    await removeAgentOrchestrator(orchestrator.id);
  } catch (error) {
    toast.error(t("Gagal menghapus orkestrator", "Could not delete orchestrator"), { description: String(error) });
  } finally {
    deleting.value = false;
  }
  await focusList(orchestrator.id, "delete");
}
const tableRoot = useTableRoot();
</script>

<template>
  <section ref="page" :aria-label="t('Tim orkestrator', 'Orchestrator teams')" class="flex min-w-0 flex-1 flex-col">
    <div v-if="!draft" class="grid min-w-0 gap-5">
      <WorkspacePagePanel :title="t('Orkestrator', 'Orchestrators')"
        :description="t('Susun tim agent dan pilih tim saat memulai thread proyek.', 'Configure agent teams and select one when starting a project thread.')">
        <div><UsersRound aria-hidden="true" /><dt>{{ t("Tim", "Teams") }}</dt><dd>{{ rows.length }}</dd></div>
      </WorkspacePagePanel>
      <div ref="tableRoot" class="workspace-table">
        <div class="workspace-table-toolbar justify-between">
          <TableSearch v-model="query" :label="t('Cari tim', 'Search teams')" />
          <Button type="button" :disabled="profiles.length < 2 || deleting" data-team-id="" data-team-action="add" @click="edit()"><Plus />{{ t("Tambah orkestrator", "Add orchestrator") }}</Button>
        </div>
        <Table>
          <TableCaption class="sr-only">{{ t("Daftar tim orkestrator", "Orchestrator teams list") }}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead v-for="column in sortColumns" :key="column.key" scope="col" :aria-sort="sortKey === column.key ? (descending ? 'descending' : 'ascending') : undefined">
                <Button type="button" size="sm" variant="ghost" class="max-w-full gap-1 px-0 has-[>svg]:px-0 text-[11px] font-bold tracking-[1px] uppercase hover:bg-transparent dark:hover:bg-transparent hover:text-accent-foreground" @click="sortBy(column.key)">
                  {{ column.label }}
                  <component :is="sortKey !== column.key ? ArrowDownUp : descending ? ArrowDown : ArrowUp" class="size-3.5 shrink-0" :class="sortKey !== column.key && 'text-muted-foreground'" aria-hidden="true" />
                </Button>
              </TableHead>
              <TableHead class="text-right">{{ t("Aksi", "Actions") }}</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            <TableRow v-for="{ orchestrator, coordinator, workers } in visibleRows" :key="orchestrator.id"
              :data-search-destination="highlighted === orchestrator.id || undefined" tabindex="-1"
              :class="highlighted === orchestrator.id && 'bg-accent/50'">
              <TableCell class="w-1/4 max-w-0 truncate font-medium" :title="orchestrator.name">{{ orchestrator.name }}</TableCell>
              <TableCell class="w-1/4 max-w-0 truncate">
                <span v-if="coordinator" class="flex items-center gap-2"><AgentLogo :name="coordinator.name" :command="coordinator.command" class="size-4" /><span class="truncate" :title="coordinator.name">{{ coordinator.name }}</span></span>
                <span v-else class="text-muted-foreground">{{ t("Profil tidak tersedia", "Profile unavailable") }}</span>
              </TableCell>
              <TableCell class="w-1/3 max-w-0 truncate text-muted-foreground" :title="workers.map(worker => worker.name).join(', ')">
                {{ workers.map(worker => worker.name).join(", ") || t("Profil tidak tersedia", "Profiles unavailable") }}
              </TableCell>
              <TableCell>
                <TableActions :name="orchestrator.name" :data-team-id="orchestrator.id" data-team-action="menu">
                  <TableAction icon-only :label="`Edit ${orchestrator.name}`" :data-team-id="orchestrator.id" data-team-action="edit" :disabled="deleting" @run="edit(orchestrator)"><Pencil /></TableAction>
                  <TableAction icon-only :label="t(`Hapus ${orchestrator.name}`, `Delete ${orchestrator.name}`)" :data-team-id="orchestrator.id" destructive data-team-action="delete" :disabled="deleting" @run="remove(orchestrator)"><Trash2 /></TableAction>
                </TableActions>
              </TableCell>
            </TableRow>
            <TableEmpty v-if="rows.length && !sortedRows.length" :colspan="4">{{ t("Tidak ditemukan", "No matches") }}</TableEmpty>
            <TableEmpty v-else-if="!rows.length" :colspan="4" class="text-center whitespace-normal text-muted-foreground">
              {{ profiles.length < 2
                ? t("Tambahkan minimal dua profil agent untuk membuat tim.", "Add at least two agent profiles to create a team.")
                : t("Belum ada tim. Klik Tambah orkestrator untuk mulai.", "No teams yet. Click Add orchestrator to start.") }}
            </TableEmpty>
          </TableBody>
        </Table>
        <div v-if="sortedRows.length" class="workspace-pagination justify-between">
          <p aria-live="polite">{{ t(
            `${firstTeam + 1}–${firstTeam + visibleRows.length} dari ${sortedRows.length} tim`,
            `${firstTeam + 1}–${firstTeam + visibleRows.length} of ${sortedRows.length} teams`,
          ) }}</p>
          <nav v-if="totalPages > 1" class="flex items-center gap-2" :aria-label="t('Halaman daftar tim', 'Teams pagination')">
            <Button type="button" variant="outline" size="icon-xs" :aria-label="t('Halaman sebelumnya', 'Previous page')" :disabled="pageLimit <= 1" @click="tablePage = pageLimit - 1"><ChevronLeft /></Button>
            <span>{{ t(`Halaman ${pageLimit} dari ${totalPages}`, `Page ${pageLimit} of ${totalPages}`) }}</span>
            <Button type="button" variant="outline" size="icon-xs" :aria-label="t('Halaman berikutnya', 'Next page')" :disabled="pageLimit >= totalPages" @click="tablePage = pageLimit + 1"><ChevronRight /></Button>
          </nav>
        </div>
      </div>
    </div>

    <form v-else class="mx-auto flex w-full max-w-5xl min-w-0 flex-1 flex-col gap-4 pt-2" aria-labelledby="orchestrator-editor-title" @submit.prevent="save">
        <header class="flex flex-wrap items-start justify-between gap-3">
          <div class="min-w-0">
            <h2 id="orchestrator-editor-title" class="text-sm font-semibold">{{ editing ? t("Edit orkestrator", "Edit orchestrator") : t("Tambah orkestrator", "Add orchestrator") }}</h2>
            <p class="mt-1 text-xs text-muted-foreground">{{ t("Atur tim, izin, dan alur kerja sebelum menjalankan delegasi.", "Set up the team, permissions, and workflow before delegating.") }}</p>
          </div>
        </header>
        <Tabs v-model="editorTab" class="flex min-w-0 flex-col gap-4">
          <TabsList :aria-label="t('Bagian pengaturan tim', 'Team settings sections')">
            <TabsTrigger value="team" class="px-3">{{ t("Tim dan izin", "Team and permissions") }}</TabsTrigger>
            <TabsTrigger value="workflow" class="px-3">Workflow</TabsTrigger>
          </TabsList>
          <TabsContent value="team" class="min-w-0 gap-4 data-[state=active]:grid">
            <div class="grid gap-3 sm:grid-cols-2">
              <Field class="min-w-0 gap-1.5">
                <FieldLabel for="orchestrator-name">{{ t("Nama tim", "Team name") }}</FieldLabel>
                <Input id="orchestrator-name" v-model="draft.name" required />
              </Field>
              <Field class="min-w-0 gap-1.5">
                <FieldLabel for="orchestrator-coordinator">{{ t("Koordinator", "Coordinator") }}</FieldLabel>
                <Select :model-value="draft.coordinatorId" @update:model-value="id => chooseCoordinator(String(id ?? ''))">
                  <SelectTrigger id="orchestrator-coordinator" class="w-full"><SelectValue :placeholder="t('Pilih koordinator', 'Select a coordinator')" /></SelectTrigger>
                  <SelectContent>
                    <SelectItem v-for="profile in profiles" :key="profile.id" :value="profile.id"><AgentLogo :name="profile.name" :command="profile.command" class="size-4" />{{ profile.name }}</SelectItem>
                  </SelectContent>
                </Select>
              </Field>
            </div>
            <fieldset class="min-w-0 space-y-2">
              <legend class="text-sm font-medium">{{ t("Worker", "Workers") }}</legend>
              <div class="flex flex-wrap items-center gap-2">
                <Combobox :model-value="null" :open="workerPickerOpen" @update:open="openWorkerPicker" @update:model-value="addWorker">
                  <ComboboxAnchor as-child class="w-auto">
                    <ComboboxTrigger as-child :aria-label="t('Tambah worker', 'Add worker')">
                      <Button id="orchestrator-add-worker" type="button" size="sm" variant="outline" :disabled="saving || !availableWorkers.length">
                        <Plus />{{ t("Tambah worker", "Add worker") }}
                      </Button>
                    </ComboboxTrigger>
                  </ComboboxAnchor>
                  <ComboboxList inline position-strategy="fixed" align="start" :collision-padding="8" class="z-40 w-64 max-h-[min(18rem,var(--reka-combobox-content-available-height))] max-w-[calc(100vw-1rem)]">
                    <ComboboxInput v-model="workerQuery" auto-focus :display-value="() => ''" type="text" class="h-9 py-0"
                      :aria-label="t('Cari agent worker', 'Search worker agents')" :placeholder="t('Cari nama agent…', 'Search agents…')" spellcheck="false" />
                    <ComboboxViewport tabindex="-1" class="min-h-0 overflow-y-auto overscroll-contain p-1 [scrollbar-width:thin]">
                      <ComboboxEmpty class="px-2 py-3 text-xs text-muted-foreground">{{ t("Tidak ada agent yang cocok.", "No matching agents.") }}</ComboboxEmpty>
                      <ComboboxItem v-for="profile in availableWorkers" :key="profile.id" :value="profile.id" :text-value="profile.name">
                        <AgentLogo :name="profile.name" :command="profile.command" class="size-4 shrink-0" />
                        <span class="min-w-0 truncate">{{ profile.name }}</span>
                      </ComboboxItem>
                    </ComboboxViewport>
                  </ComboboxList>
                </Combobox>
              </div>
              <p v-if="!selectedWorkers.length" class="text-xs text-muted-foreground">{{ t("Tambahkan minimal satu worker.", "Add at least one worker.") }}</p>
              <p v-else-if="!availableWorkers.length" class="text-xs text-muted-foreground">{{ t("Semua profil yang tersedia sudah dipilih.", "All available profiles are already selected.") }}</p>
            </fieldset>

            <div class="flex flex-wrap items-start justify-between gap-2 rounded-md border bg-muted/40 px-3 py-2">
              <div class="min-w-0 flex-1">
                <p class="text-xs font-medium">{{ t("Templat tim produk", "Product team template") }}</p>
                <p class="mt-0.5 text-xs text-muted-foreground">{{ t("Pilih worker dulu, lalu isi brief kosong dengan contoh Product Manager, UI/UX, dan QA.", "Select workers, then fill blank briefs with Product Manager, UI/UX, and QA examples.") }}</p>
              </div>
              <Button type="button" size="sm" variant="outline" :disabled="saving || !selectedWorkers.length" @click="applyProductTeam">
                <UsersRound />{{ t("Pakai templat", "Use template") }}
              </Button>
              <p v-if="templateStatus" class="w-full text-xs text-muted-foreground" role="status">{{ templateStatus }}</p>
            </div>

            <OrchestratorRoleBrief
              v-if="draft.coordinatorId"
              :key="draft.coordinatorId"
              :name="profiles.find(p => p.id === draft?.coordinatorId)?.name ?? draft.coordinatorId"
              coordinator
              :dependencies="[]"
              :role="nodeFor(draft.coordinatorId).role ?? ''"
              :brief="draft.coordinatorBrief ?? ''"
              :permission="nodeFor(draft.coordinatorId).permission ?? 'ask'"
              @update:role="role => updateNode(draft!.coordinatorId, { role })"
              @update:brief="brief => draft && (draft.coordinatorBrief = brief)"
              @update:permission="permission => updateNode(draft!.coordinatorId, { permission })"
            />
            <ul v-if="selectedWorkers.length" class="grid min-w-0 gap-3" :aria-label="t('Worker terpilih', 'Selected workers')">
              <li v-for="worker in selectedWorkers" :key="worker.id" class="min-w-0">
                <Card class="min-w-0 gap-3 py-3">
                  <CardHeader class="items-center gap-2 px-3">
                    <CardTitle class="flex min-w-0 items-center gap-2 text-sm">
                      <AgentLogo :name="worker.name" :command="worker.command" class="size-4 shrink-0" />
                      <AppTooltip :text="worker.name"><span class="truncate">{{ worker.name }}</span></AppTooltip>
                    </CardTitle>
                    <CardAction>
                      <Button type="button" size="icon-xs" variant="ghost" class="shrink-0 text-muted-foreground" :disabled="saving"
                        :aria-label="t(`Keluarkan ${worker.name} dari worker`, `Remove ${worker.name} from workers`)" @click="removeWorker(worker.id)"><X /></Button>
                    </CardAction>
                  </CardHeader>
                  <CardContent class="px-3">
                    <OrchestratorRoleBrief
                      :name="worker.name"
                      :dependencies="nodeFor(worker.id).dependsOn ?? []"
                      :role="nodeFor(worker.id).role ?? ''"
                      :brief="briefFor(worker.id)"
                      :permission="nodeFor(worker.id).permission ?? 'ask'"
                      :profile-default-model="worker.defaultModel"
                      :known-models="modelsForWorker(worker.id)"
                      :fallback-profiles="availableWorkers"
                      :model-id="nodeFor(worker.id).modelId ?? ''"
                      :failover-profile-id="nodeFor(worker.id).failoverProfileId ?? ''"
                      :saving="saving"
                      @update:role="role => updateNode(worker.id, { role })"
                      @update:brief="brief => setBrief(worker.id, brief)"
                      @update:permission="permission => updateNode(worker.id, { permission })"
                      @update:model-id="modelId => updateNode(worker.id, { modelId })"
                      @update:failover-profile-id="failoverProfileId => updateNode(worker.id, { failoverProfileId })"
                    />
                  </CardContent>
                </Card>
              </li>
            </ul>
          </TabsContent>
          <TabsContent value="workflow" class="min-w-0 gap-4 data-[state=active]:grid">
              <p class="text-xs text-muted-foreground">{{ t("Worker menunggu hasil prasyarat dalam batch yang disetujui. Worker independen bisa berjalan bersamaan.", "Workers wait for prerequisites within the approved batch. Independent workers can run in parallel.") }}</p>
              <OrchestratorWorkflowDiagram
                :nodes="diagramNodes"
                @move="(id, x, y) => updateNode(id, { x: Math.max(0, Math.min(10000, Math.round(x))), y: Math.max(0, Math.min(10000, Math.round(y))) })"
                @dependency="dependency"
              />
              <p v-if="workflowError" role="alert" class="text-xs text-destructive">{{ workflowError }}</p>
          </TabsContent>
        </Tabs>
        <footer class="sticky bottom-0 z-10 mt-auto flex flex-wrap items-center justify-end gap-2 border-t bg-background py-3">
          <p class="mr-auto text-xs text-muted-foreground">{{ t("Menyimpan tim tidak menjalankan agent.", "Saving the team does not start any agents.") }}</p>
          <Button type="button" variant="outline" :disabled="saving" @click="cancelEditor">{{ t("Batal", "Cancel") }}</Button>
          <Button type="submit" :disabled="!canSave || saving">{{ t("Simpan", "Save") }}</Button>
        </footer>
    </form>
  </section>
</template>
