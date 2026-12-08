<script setup lang="ts">
import { computed, ref } from "vue";
import { Pencil, Plus, Trash2, UsersRound } from "@lucide/vue";
import { toast } from "vue-sonner";
import AgentLogo from "@/components/AgentLogo.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import { agentOrchestrators as orchestrators, agentProfiles as profiles, orchestratorWorkers, removeAgentOrchestrator, saveAgentOrchestrator, type AgentOrchestrator } from "@/lib/agentThreads";
import { confirm } from "@/lib/confirm";
import { t } from "@/lib/i18n";

const draft = ref<AgentOrchestrator | null>(null);
const editing = computed(() => !!draft.value?.id);
const saving = ref(false);
const BRIEF_LIMIT = 600;
const briefLength = (text?: string) => [...(text ?? "")].length;
const selectedWorkers = computed(() => draft.value ? orchestratorWorkers(draft.value, profiles.value) : []);
const templateStatus = ref("");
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
  const suggestions = [
    t("Product Manager: rumuskan masalah, batas pekerjaan, dan kriteria penerimaan. Utamakan nilai bagi pengguna.", "Product Manager: define the problem, scope, and acceptance criteria. Prioritize user value."),
    t("UI/UX: tinjau alur, hierarki, dan aksesibilitas. Gunakan komponen yang sudah ada sebelum mengusulkan yang baru.", "UI/UX: review flow, hierarchy, and accessibility. Reuse existing components before proposing new ones."),
    t("QA: periksa kriteria penerimaan dan regresi; laporkan apa yang diuji dan apa yang belum bisa diverifikasi.", "QA: check acceptance criteria and regressions, reporting what was tested and what could not be verified."),
  ];
  selectedWorkers.value.forEach((worker, index) => {
    if (suggestions[index] && !briefFor(worker.id).trim()) setBrief(worker.id, suggestions[index]);
  });
  templateStatus.value = t("Templat diterapkan ke kolom kosong. Tinjau sebelum menyimpan.", "Template filled blank fields. Review before saving.");
}
const rows = computed(() => orchestrators.value.map(orchestrator => ({
  orchestrator,
  coordinator: profiles.value.find(profile => profile.id === orchestrator.coordinatorId),
  workers: orchestratorWorkers(orchestrator, profiles.value),
})));
const canSave = computed(() => {
  const value = draft.value;
  return value && value.name.trim() && profiles.value.some(profile => profile.id === value.coordinatorId)
    && selectedWorkers.value.length > 0
    && briefLength(value.coordinatorBrief) <= BRIEF_LIMIT
    && selectedWorkers.value.every(worker => briefLength(briefFor(worker.id)) <= BRIEF_LIMIT);
});

function edit(orchestrator?: AgentOrchestrator) {
  templateStatus.value = "";
  draft.value = orchestrator
    ? { ...orchestrator, workerIds: [...orchestrator.workerIds], workerBriefs: { ...orchestrator.workerBriefs } }
    : { id: "", name: "", coordinatorId: profiles.value[0]?.id ?? "", workerIds: [], coordinatorBrief: "", workerBriefs: {} };
}

function chooseCoordinator(id: string) {
  if (!draft.value) return;
  draft.value.coordinatorId = id;
  draft.value.workerIds = draft.value.workerIds.filter(worker => worker !== id);
}

function chooseWorker(id: string, checked: boolean) {
  if (!draft.value) return;
  draft.value.workerIds = checked ? [...new Set([...draft.value.workerIds, id])] : draft.value.workerIds.filter(worker => worker !== id);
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
      workerBriefs: Object.fromEntries(selectedWorkers.value.map(profile => [profile.id, briefFor(profile.id).trim()]).filter(([, brief]) => brief)),
    }, value.id || undefined);
    draft.value = null;
  } catch (error) {
    toast.error(t("Gagal menyimpan orkestrator", "Could not save orchestrator"), { description: String(error) });
  } finally {
    saving.value = false;
  }
}

async function remove(orchestrator: AgentOrchestrator) {
  if (!(await confirm({ title: t("Hapus orkestrator?", "Delete orchestrator?"), description: orchestrator.name, action: t("Hapus", "Delete"), destructive: true }))) return;
  try {
    await removeAgentOrchestrator(orchestrator.id);
  } catch (error) {
    toast.error(t("Gagal menghapus orkestrator", "Could not delete orchestrator"), { description: String(error) });
  }
}
</script>

<template>
  <section :aria-label="t('Tim orkestrator', 'Orchestrator teams')" class="flex min-w-0 flex-1 flex-col">
    <div v-if="rows.length" class="flex justify-end py-2">
      <Button size="sm" variant="outline" :disabled="profiles.length < 2" @click="edit()"><Plus />{{ t("Tambah orkestrator", "Add orchestrator") }}</Button>
    </div>

    <Table v-if="rows.length" class="mt-1 border-t">
      <TableHeader>
        <TableRow>
          <TableHead>{{ t("Nama", "Name") }}</TableHead>
          <TableHead>{{ t("Koordinator", "Coordinator") }}</TableHead>
          <TableHead>{{ t("Worker", "Workers") }}</TableHead>
          <TableHead class="text-right">{{ t("Aksi", "Actions") }}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow v-for="{ orchestrator, coordinator, workers } in rows" :key="orchestrator.id">
          <TableCell class="font-medium">{{ orchestrator.name }}</TableCell>
          <TableCell>
            <span v-if="coordinator" class="flex items-center gap-2"><AgentLogo :name="coordinator.name" :command="coordinator.command" class="size-4" />{{ coordinator.name }}</span>
            <span v-else class="text-muted-foreground">{{ t("Profil tidak tersedia", "Profile unavailable") }}</span>
          </TableCell>
          <TableCell class="max-w-72 whitespace-normal text-muted-foreground">
            {{ workers.map(worker => worker.name).join(", ") || t("Profil tidak tersedia", "Profiles unavailable") }}
          </TableCell>
          <TableCell>
            <div class="flex justify-end gap-1">
              <Button variant="ghost" size="icon-sm" :aria-label="`Edit ${orchestrator.name}`" @click="edit(orchestrator)"><Pencil /></Button>
              <Button variant="ghost" size="icon-sm" :aria-label="t(`Hapus ${orchestrator.name}`, `Delete ${orchestrator.name}`)" @click="remove(orchestrator)"><Trash2 /></Button>
            </div>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>
    <div v-else class="flex flex-1 flex-col items-center justify-center gap-2 py-6 text-center">
      <UsersRound class="mb-1 size-7 shrink-0 text-muted-foreground" aria-hidden="true" />
      <h2 class="text-sm font-semibold">{{ t("Belum ada tim", "No teams yet") }}</h2>
      <p class="text-xs text-muted-foreground">
        {{ profiles.length < 2
          ? t("Tambahkan minimal dua profil agent untuk membuat tim.", "Add at least two agent profiles to create a team.")
          : t("Buat tim, lalu pilih saat memulai thread proyek.", "Create a team, then select it when starting a project thread.") }}
      </p>
      <Button size="sm" variant="outline" class="mt-2" :disabled="profiles.length < 2" @click="edit()"><Plus />{{ t("Tambah orkestrator", "Add orchestrator") }}</Button>
    </div>

    <Dialog :open="!!draft" @update:open="open => { if (!open && !saving) draft = null; }">
      <DialogContent class="max-h-[85dvh] grid-rows-[auto_minmax(0,1fr)] overflow-hidden sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>{{ editing ? t("Edit orkestrator", "Edit orchestrator") : t("Tambah orkestrator", "Add orchestrator") }}</DialogTitle>
          <DialogDescription>{{ t("Koordinator membagi tugas dan merangkum laporan worker. Anda menyetujui tugas sebelum dijalankan di folder proyek.", "The coordinator assigns tasks and summarizes worker reports. You approve tasks before they run in the project folder.") }}</DialogDescription>
        </DialogHeader>
        <form v-if="draft" class="grid min-h-0 grid-rows-[minmax(0,1fr)_auto] gap-4" @submit.prevent="save">
          <div class="-mx-1 grid min-h-0 gap-4 overflow-auto px-1 py-1">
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
            <fieldset class="min-w-0">
              <legend class="mb-1.5 text-sm font-medium">{{ t("Worker", "Workers") }}</legend>
              <div class="grid max-h-36 gap-0.5 overflow-auto rounded-md border p-1">
                <label v-for="profile in profiles.filter(p => p.id !== draft?.coordinatorId)" :key="profile.id" class="flex min-w-0 cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-accent">
                  <Checkbox :model-value="draft.workerIds.includes(profile.id)" @update:model-value="checked => chooseWorker(profile.id, checked === true)" />
                  <AgentLogo :name="profile.name" :command="profile.command" class="size-4 shrink-0" /><span class="truncate">{{ profile.name }}</span>
                </label>
              </div>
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

            <div class="grid gap-3">
              <Field class="gap-1.5">
                <div class="flex items-center justify-between gap-2">
                  <FieldLabel for="orchestrator-coordinator-brief">{{ t("Brief koordinator", "Coordinator brief") }}</FieldLabel>
                  <span id="orchestrator-coordinator-counter" class="shrink-0 text-[11px] tabular-nums" :class="briefLength(draft.coordinatorBrief) > BRIEF_LIMIT ? 'text-destructive' : 'text-muted-foreground'">{{ briefLength(draft.coordinatorBrief) }}/{{ BRIEF_LIMIT }}</span>
                </div>
                <Textarea
                  id="orchestrator-coordinator-brief"
                  v-model="draft.coordinatorBrief"
                  rows="2"
                  class="max-h-32 min-h-14 [field-sizing:fixed]"
                  aria-describedby="orchestrator-coordinator-counter"
                  :aria-invalid="briefLength(draft.coordinatorBrief) > BRIEF_LIMIT"
                  :placeholder="t('Opsional. Contoh: bagi pekerjaan dan rangkum hasil.', 'Optional. Example: assign work and summarize results.')"
                />
              </Field>
              <Field v-for="(worker, index) in selectedWorkers" :key="worker.id" class="gap-1.5">
                <div class="flex items-center justify-between gap-2">
                  <FieldLabel :for="`orchestrator-worker-brief-${index}`" class="min-w-0">
                    <AgentLogo :name="worker.name" :command="worker.command" class="size-4 shrink-0" />
                    <span class="truncate">{{ t(`Brief worker: ${worker.name}`, `Worker brief: ${worker.name}`) }}</span>
                  </FieldLabel>
                  <span :id="`orchestrator-worker-counter-${index}`" class="shrink-0 text-[11px] tabular-nums" :class="briefLength(briefFor(worker.id)) > BRIEF_LIMIT ? 'text-destructive' : 'text-muted-foreground'">{{ briefLength(briefFor(worker.id)) }}/{{ BRIEF_LIMIT }}</span>
                </div>
                <Textarea
                  :id="`orchestrator-worker-brief-${index}`"
                  :model-value="briefFor(worker.id)"
                  rows="2"
                  class="max-h-32 min-h-14 [field-sizing:fixed]"
                  :aria-describedby="`orchestrator-worker-counter-${index}`"
                  :aria-invalid="briefLength(briefFor(worker.id)) > BRIEF_LIMIT"
                  :placeholder="t('Opsional. Tulis peran, fokus, atau batas pekerjaan.', 'Optional. Describe role, focus, or limits.')"
                  @update:model-value="brief => setBrief(worker.id, String(brief))"
                />
              </Field>
            </div>
          </div>
          <DialogFooter class="items-center border-t pt-3">
            <p class="mr-auto text-xs text-muted-foreground">{{ t("Menyimpan tim tidak menjalankan agent.", "Saving the team does not start any agents.") }}</p>
            <Button type="button" variant="outline" :disabled="saving" @click="draft = null">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="!canSave || saving">{{ t("Simpan", "Save") }}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  </section>
</template>
