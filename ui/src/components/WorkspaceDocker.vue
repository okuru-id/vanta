<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Container, Ellipsis, RefreshCw, Server } from "@lucide/vue";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import { useTableSearch } from "@/lib/tableSearch";
import type { Profile } from "@/types";
import PaginatedTable from "@/components/PaginatedTable.vue";
import AppTooltip from "@/components/AppTooltip.vue";
import SpinIcon from "@/components/SpinIcon.vue";
import DockerPorts from "@/components/DockerPorts.vue";
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import TableSearch from "@/components/TableSearch.vue";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Input } from "@/components/ui/input";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { TableCell, TableRow } from "@/components/ui/table";

import { dockerPorts } from "@/lib/dockerPorts";
import { sortDockerRows, type DockerSection as Section } from "@/lib/dockerSort";
const section = ref<Section>("list");
const sections = computed(() => ({
  list: t("Kontainer", "Containers"), images: "Images", volumes: "Volumes",
  networks: t("Jaringan", "Networks"), stats: t("Statistik", "Stats"),
}));
const columns = computed(() => ({
  list: [t("Kontainer", "Container"), "Image", "Status", "Port"],
  images: ["Image", "Tag", t("Ukuran", "Size"), t("Dibuat", "Created")],
  volumes: ["Volume", "Driver", "Scope", "Mountpoint"],
  networks: [t("Jaringan", "Network"), "Driver", "Scope", t("Dibuat", "Created")],
  stats: [t("Kontainer", "Container"), "CPU", "RAM", "Net I/O", "Block I/O", "PIDs"],
})[section.value]);
const resources = computed(() => ({
  images: { create: "pull", remove: "removeImage", title: t("Tarik image", "Pull image"), example: "nginx:alpine" },
  volumes: { create: "createVolume", remove: "removeVolume", title: t("Buat volume", "Create volume"), example: "app-data" },
  networks: { create: "createNetwork", remove: "removeNetwork", title: t("Buat jaringan", "Create network"), example: "app-net" },
} as const));
const resource = computed(() => {
  const key = section.value;
  return key === "list" || key === "stats" ? undefined : resources.value[key];
});
const creating = ref(false);
const draft = ref("");

function formatRow(r: Record<string, string>) {
  const id = r.ID || r.Name;
  switch (section.value) {
    case "list": return { id, name: r.Names, state: r.State, port: dockerPorts(r.Ports || "")[0]?.mapping, cells: [r.Image, r.Status, r.Ports] };
    case "images": return { id, name: r.Repository, created: r.CreatedAt, cells: [r.Tag, r.Size, r.CreatedSince] };
    case "volumes": return { id, name: r.Name, cells: [r.Driver, r.Scope, r.Mountpoint] };
    case "networks": return { id, name: r.Name, cells: [r.Driver, r.Scope, r.CreatedAt] };
    case "stats": return { id, name: r.Name, cells: [r.CPUPerc, r.MemUsage + " (" + r.MemPerc + ")", r.NetIO, r.BlockIO, r.PIDs] };
  }
}
type Row = ReturnType<typeof formatRow>;
const props = defineProps<{ hosts: Profile[] }>();
const targets = computed(() => [
  { value: "local", label: t("Komputer ini", "This computer") },
  ...props.hosts.flatMap(p => p.kind === "ssh"
    ? [{ value: "ssh:" + p.id, label: p.name + " · " + p.user + "@" + p.host + ":" + p.port }]
    : []),
]);
const target = ref("local");
const label = computed(() => targets.value.find(h => h.value === target.value)?.label);
const rows = ref<Row[]>([]);
const busy = ref(false);
const error = ref("");
const page = ref(1);
const logs = ref<{ name: string; text: string }>();
const { query, matches } = useTableSearch();
const filtered = computed(() => rows.value.filter(r => matches(r.name, r.id, r.state, ...r.cells)));
const sortColumn = ref(-1);
const descending = ref(false);
const sorted = computed(() => sortDockerRows(filtered.value, section.value, sortColumn.value, descending.value));
function sortBy(column: number) {
  descending.value = sortColumn.value === column && !descending.value;
  sortColumn.value = column;
  page.value = 1;
}
watch(section, () => { sortColumn.value = -1; descending.value = false; });
const running = computed(() => rows.value.filter(r => r.state === "running").length);
const actions = computed(() => ({
  start: t("Mulai", "Start"), stop: t("Hentikan", "Stop"),
  pause: t("Jeda", "Pause"), unpause: t("Lanjutkan", "Resume"),
  removeImage: t("Hapus image", "Remove image"), removeVolume: t("Hapus volume", "Remove volume"),
  removeNetwork: t("Hapus jaringan", "Remove network"),
  restart: t("Mulai ulang", "Restart"), remove: t("Hapus", "Remove"),
}));
let disposed = false;
onBeforeUnmount(() => { disposed = true; });

async function run(action: keyof typeof actions.value | "list" | "logs" | "create", row?: Row) {
  if (busy.value || !label.value) return;
  busy.value = true;
  error.value = "";
  const host = target.value === "local" ? null : target.value.slice(4);
  const destination = label.value;
  try {
    if (action === "logs" && row) {
      const text = await invoke<string>("docker_run", { host, action, id: row.id });
      logs.value = { name: row.name, text };
      return;
    }
    if (action === "create" && resource.value && draft.value.trim()) {
      creating.value = false;
      await invoke("docker_run", { host, action: resource.value.create, id: draft.value.trim() });
    } else if (action !== "create" && action !== "list" && action !== "logs" && row) {
      const warning: Partial<Record<keyof typeof actions.value, string>> = {
        remove: t("Data di lapisan tulis kontainer akan hilang.", "Data in the container's writable layer will be lost."),
        removeVolume: t("Semua data dalam volume ini akan hilang permanen.", "All data in this volume will be permanently lost."),
        removeImage: t("Image akan dihapus berdasarkan ID, termasuk tag yang terkait.", "Removes the image by ID, including associated tags."),
      };
      const accepted = await confirm({
        title: action === "removeVolume" ? actions.value[action] + "?" : actions.value[action] + " " + row.name + "?",
        description: [destination, row.id, warning[action]].filter(Boolean).join("\n"),
        action: actions.value[action], destructive: action.startsWith("remove"),
      });
      if (!accepted || disposed || destination !== label.value) return;
      await invoke("docker_run", { host, action, id: row.id });
    }
    const output = await invoke<string>("docker_run", { host, action: section.value, id: "" });
    rows.value = output.split(/\r?\n/).filter(Boolean).map(line => formatRow(JSON.parse(line)));
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
watch([target, section], () => {
  query.value = "";
  page.value = 1;
  rows.value = [];
  void run("list");
}, { immediate: true });
</script>

<template>
  <div class="grid min-w-0 gap-5">
    <WorkspacePagePanel title="Docker" :description="section === 'stats' ? t('Muat ulang untuk mengambil sampel terbaru.', 'Refresh to sample current usage.') : label">
      <div><Container /><dt>{{ sections[section] }}</dt><dd>{{ rows.length }}</dd></div>
      <div v-if="section === 'list'"><dt>{{ t("Berjalan", "Running") }}</dt><dd>{{ running }}</dd></div>
      <template #tabs>
        <Tabs v-model="section" class="min-w-0 max-w-full overflow-x-auto">
          <TabsList aria-label="Docker">
            <TabsTrigger v-for="(title, key) in sections" :key="key" :value="key" :disabled="busy">{{ title }}</TabsTrigger>
          </TabsList>
        </Tabs>
      </template>
    </WorkspacePagePanel>
    <Alert v-if="error" variant="destructive">
      <AlertDescription class="max-h-32 overflow-auto break-all">{{ error }}</AlertDescription>
    </Alert>
    <PaginatedTable class="docker-table" :class="{ 'has-actions': section !== 'stats', containers: section === 'list' }" v-model="page" :items="sorted" :filter-key="query" label="Docker" caption="Docker"
      :sort="{ column: sortColumn, descending, count: columns.length }" @sort="sortBy"
      :columns="section === 'stats' ? columns : [...columns, t('Aksi','Actions')]">
      <template #toolbar>
        <TableSearch v-model="query" :label="t('Cari ', 'Search ') + sections[section]" />
        <div class="ms-auto flex min-w-0 max-w-full flex-wrap justify-end items-center gap-2">
          <Select v-model="target" :disabled="busy">
            <SelectTrigger class="min-w-0 max-w-80 truncate" aria-label="Host Docker"><Server /><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem v-for="h in targets" :key="h.value" :value="h.value">{{ h.label }}</SelectItem>
            </SelectContent>
          </Select>
          <Button variant="outline" class="px-3 transition-colors" :disabled="busy" @click="run('list')">
            <SpinIcon :spinning="busy"><RefreshCw /></SpinIcon>{{ t("Muat ulang", "Refresh") }}
          </Button>
          <Button v-if="resource" :disabled="busy" @click="draft = ''; creating = true">{{ resource.title }}</Button>
        </div>
      </template>
      <template #default="{ items }">
        <TableRow v-for="r in items" :key="r.id + ':' + r.name + ':' + r.cells[0]">
          <TableCell>
            <AppTooltip :text="r.name" content-class="max-w-xs break-all">
              <strong class="block truncate">{{ r.name }}</strong>
            </AppTooltip>
            <div v-if="r.id !== r.name" class="truncate font-mono text-xs text-muted-foreground">{{ r.id.replace('sha256:', '').slice(0, 12) }}</div>
          </TableCell>
          <TableCell v-for="(cell, index) in r.cells" :key="index">
            <DockerPorts v-if="section === 'list' && index === 2" :value="cell || ''" />
            <AppTooltip v-else :text="cell">
              <Badge v-if="section === 'list' && index === 1" variant="secondary" class="max-w-full">
                <span class="size-2 shrink-0 rounded-full" :class="r.state === 'running' ? 'bg-emerald-500' : 'bg-muted-foreground'" />
                <span class="truncate">{{ cell }}</span>
              </Badge>
              <span v-else class="block truncate">{{ cell || "—" }}</span>
            </AppTooltip>
          </TableCell>
          <TableCell v-if="section !== 'stats'" class="text-right">
            <Button v-if="resource" variant="ghost" size="sm" class="text-destructive"
              :disabled="busy || (section === 'networks' && ['host','none','bridge'].includes(r.name))"
              @click="run(resource.remove, r)">{{ actions.remove }}</Button>
            <DropdownMenu v-else>
              <DropdownMenuTrigger as-child>
                <Button variant="ghost" size="icon" :disabled="busy" :aria-label="t('Aksi ', 'Actions for ') + r.name"><Ellipsis /></Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem @select="run('logs', r)">{{ t("Lihat log", "View logs") }}</DropdownMenuItem>
                <DropdownMenuItem v-if="r.state === 'running'" @select="run('pause', r)">{{ actions.pause }}</DropdownMenuItem>
                <DropdownMenuItem v-if="r.state === 'paused'" @select="run('unpause', r)">{{ actions.unpause }}</DropdownMenuItem>
                <template v-if="r.state === 'running' || r.state === 'restarting'">
                  <DropdownMenuItem @select="run('restart', r)">{{ actions.restart }}</DropdownMenuItem>
                  <DropdownMenuItem @select="run('stop', r)">{{ actions.stop }}</DropdownMenuItem>
                </template>
                <template v-else-if="['exited', 'created', 'dead'].includes(r.state ?? '')">
                  <DropdownMenuItem v-if="r.state !== 'dead'" @select="run('start', r)">{{ actions.start }}</DropdownMenuItem>
                  <DropdownMenuItem variant="destructive" @select="run('remove', r)">{{ actions.remove }}</DropdownMenuItem>
                </template>
              </DropdownMenuContent>
            </DropdownMenu>
          </TableCell>
        </TableRow>
      </template>
      <template #empty>{{ busy ? t("Memuat…", "Loading…") : error ? "—" : t("Tidak ada data yang cocok.", "No matching results.") }}</template>
    </PaginatedTable>
    <Dialog v-if="resource" v-model:open="creating">
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{{ resource.title }}</DialogTitle>
          <DialogDescription>{{ label }}</DialogDescription>
        </DialogHeader>
        <form class="grid gap-4" @submit.prevent="run('create')">
          <Input v-model="draft" :placeholder="resource.example" :aria-label="resource.title" maxlength="255" />
          <DialogFooter>
            <Button type="submit" :disabled="busy || !draft.trim()">{{ resource.title }}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
    <Dialog :open="!!logs" @update:open="open => { if (!open) logs = undefined }">
      <DialogContent class="sm:max-w-3xl">
        <DialogHeader>
          <DialogTitle>{{ logs?.name }}</DialogTitle>
          <DialogDescription>{{ label }} · {{ t("200 baris terakhir", "Last 200 lines") }}</DialogDescription>
        </DialogHeader>
        <pre class="max-h-[60vh] min-w-0 overflow-auto rounded-md bg-muted p-3 text-xs select-text">{{ logs?.text || t("Log kosong", "Empty log") }}</pre>
      </DialogContent>
    </Dialog>
  </div>
</template>

<style scoped>
.docker-table :deep(table) { table-layout: fixed; }
.docker-table :deep(th) { overflow: hidden; text-overflow: ellipsis; }
.docker-table :deep(th:first-child) { width: 21%; }
.docker-table.containers :deep(th:nth-child(4)) { width: clamp(11rem, 26%, 19rem); }
.docker-table.has-actions :deep(th:last-child) { width: 6.5rem; }
</style>
