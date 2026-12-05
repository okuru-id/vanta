<script setup lang="ts">
import { computed, ref } from "vue";
import { Pencil, Plus, Trash2 } from "@lucide/vue";
import { toast } from "vue-sonner";
import AgentLogo from "@/components/AgentLogo.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { agentOrchestrators as orchestrators, agentProfiles as profiles, orchestratorWorkers, removeAgentOrchestrator, saveAgentOrchestrator, type AgentOrchestrator } from "@/lib/agentThreads";
import { confirm } from "@/lib/confirm";
import { t } from "@/lib/i18n";

const draft = ref<AgentOrchestrator | null>(null);
const editing = computed(() => !!draft.value?.id);
const saving = ref(false);
const rows = computed(() => orchestrators.value.map(orchestrator => ({
  orchestrator,
  coordinator: profiles.value.find(profile => profile.id === orchestrator.coordinatorId),
  workers: orchestratorWorkers(orchestrator, profiles.value),
})));
const canSave = computed(() => {
  const value = draft.value;
  return value && value.name.trim() && profiles.value.some(profile => profile.id === value.coordinatorId)
    && orchestratorWorkers(value, profiles.value).length > 0;
});

function edit(orchestrator?: AgentOrchestrator) {
  draft.value = orchestrator
    ? { ...orchestrator, workerIds: [...orchestrator.workerIds] }
    : { id: "", name: "", coordinatorId: profiles.value[0]?.id ?? "", workerIds: [] };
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
      workerIds: orchestratorWorkers(value, profiles.value).map(profile => profile.id),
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
  <section class="overflow-hidden rounded-[15px] border bg-card">
    <div class="flex flex-wrap items-center gap-3 py-2 pr-2 pl-4" :class="{ 'border-b': rows.length > 0 }">
      <div class="mr-auto grid">
        <h2 class="text-sm font-semibold">{{ t("Orkestrator", "Orchestrators") }}</h2>
        <p class="text-xs text-muted-foreground">
          {{ profiles.length < 2 ? t("Tambahkan dua profil agent untuk membuat tim.", "Add two agent profiles to create a team.") : t("Pilih orkestrator saat membuat thread proyek untuk membagi pekerjaan ke beberapa agent.", "Choose an orchestrator when starting a project thread to share work across agents.") }}
        </p>
      </div>
      <Button variant="outline" :disabled="profiles.length < 2" @click="edit()"><Plus />{{ t("Tambah orkestrator", "Add orchestrator") }}</Button>
    </div>
    <Table v-if="rows.length">
      <TableHeader>
        <TableRow>
          <TableHead class="pl-4">{{ t("Nama", "Name") }}</TableHead>
          <TableHead>{{ t("Koordinator", "Coordinator") }}</TableHead>
          <TableHead>{{ t("Worker", "Workers") }}</TableHead>
          <TableHead class="pr-4 text-right">{{ t("Aksi", "Actions") }}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow v-for="{ orchestrator, coordinator, workers } in rows" :key="orchestrator.id">
          <TableCell class="pl-4 font-medium">{{ orchestrator.name }}</TableCell>
          <TableCell>
            <span v-if="coordinator" class="flex items-center gap-2"><AgentLogo :name="coordinator.name" :command="coordinator.command" class="size-4" />{{ coordinator.name }}</span>
            <span v-else class="text-muted-foreground">{{ t("Profil tidak tersedia", "Profile unavailable") }}</span>
          </TableCell>
          <TableCell class="max-w-72 whitespace-normal text-muted-foreground">
            {{ workers.map(worker => worker.name).join(", ") || t("Profil tidak tersedia", "Profiles unavailable") }}
          </TableCell>
          <TableCell class="pr-4">
            <div class="flex justify-end gap-1">
              <Button variant="ghost" size="icon-sm" :aria-label="`Edit ${orchestrator.name}`" @click="edit(orchestrator)"><Pencil /></Button>
              <Button variant="ghost" size="icon-sm" :aria-label="t(`Hapus ${orchestrator.name}`, `Delete ${orchestrator.name}`)" @click="remove(orchestrator)"><Trash2 /></Button>
            </div>
          </TableCell>
        </TableRow>
      </TableBody>
    </Table>

    <Dialog :open="!!draft" @update:open="open => { if (!open && !saving) draft = null; }">
      <DialogContent class="max-h-[85vh] overflow-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{{ editing ? t("Edit orkestrator", "Edit orchestrator") : t("Tambah orkestrator", "Add orchestrator") }}</DialogTitle>
          <DialogDescription>{{ t("Koordinator membagi tugas dan merangkum laporan worker. Anda menyetujui tugas sebelum dijalankan di folder proyek.", "The coordinator assigns tasks and summarizes worker reports. You approve tasks before they run in the project folder.") }}</DialogDescription>
        </DialogHeader>
        <form v-if="draft" class="grid gap-4" @submit.prevent="save">
          <Field class="gap-1.5">
            <FieldLabel for="orchestrator-name">{{ t("Nama", "Name") }}</FieldLabel>
            <Input id="orchestrator-name" v-model="draft.name" required />
          </Field>
          <Field class="gap-1.5">
            <FieldLabel for="orchestrator-coordinator">{{ t("Koordinator", "Coordinator") }}</FieldLabel>
            <Select :model-value="draft.coordinatorId" @update:model-value="id => chooseCoordinator(String(id ?? ''))">
              <SelectTrigger id="orchestrator-coordinator" class="w-full"><SelectValue :placeholder="t('Pilih koordinator', 'Select a coordinator')" /></SelectTrigger>
              <SelectContent>
                <SelectItem v-for="profile in profiles" :key="profile.id" :value="profile.id"><AgentLogo :name="profile.name" :command="profile.command" class="size-4" />{{ profile.name }}</SelectItem>
              </SelectContent>
            </Select>
          </Field>
          <fieldset class="grid gap-1.5">
            <legend class="mb-2 text-sm font-medium">{{ t("Worker", "Workers") }}</legend>
            <div class="grid max-h-52 gap-1 overflow-auto rounded-md border p-1">
              <label v-for="profile in profiles.filter(p => p.id !== draft?.coordinatorId)" :key="profile.id" class="flex cursor-pointer items-center gap-2 rounded px-2 py-1.5 text-sm hover:bg-accent">
                <Checkbox :model-value="draft.workerIds.includes(profile.id)" @update:model-value="checked => chooseWorker(profile.id, checked === true)" />
                <AgentLogo :name="profile.name" :command="profile.command" class="size-4 shrink-0" /><span>{{ profile.name }}</span>
              </label>
            </div>
          </fieldset>
          <DialogFooter>
            <Button type="button" variant="outline" :disabled="saving" @click="draft = null">{{ t("Batal", "Cancel") }}</Button>
            <Button type="submit" :disabled="!canSave || saving">{{ t("Simpan", "Save") }}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  </section>
</template>
