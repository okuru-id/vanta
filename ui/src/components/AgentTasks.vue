<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { matchesShortcut, shortcutLabel } from "@/lib/shortcuts";
import { computed, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ArrowUp, Circle, CircleCheck, CirclePlay, CircleSlash, CircleX, ClipboardCheck, Folder, History, LoaderCircle, Pencil, Square, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Textarea } from "@/components/ui/textarea";
import { useDb } from "@/lib/db";
import { createReusableTemplate } from "@vueuse/core";
import { t } from "@/lib/i18n";
import { locked } from "@/lib/master";
import type { AgentScopeTasks, AgentTask, AgentTaskStatus } from "@/types";

/** Task manager semua project (tabel `tasks`, juga diakses agent lewat MCP `vanta-tasks`). */
const props = defineProps<{ scope: string; /** Antrean chat ini: id task → teks pesan. */ queued?: Record<number, string>; /** Task giliran yang berjalan di chat ini. */ running?: number; busy?: boolean; canSend?: boolean; sending?: number }>();
const open = defineModel<boolean>("open", { required: true });
const emit = defineEmits<{ loaded: [tasks: AgentTask[], queuedAtLoad: Record<number, string>]; send: [id: number]; rename: [id: number, text: string]; remove: [id: number]; stop: [] }>();
const isQueued = (id: number) => !!props.queued && id in props.queued;
/** Edit pesan antrean langsung di panel. */
const editing = ref<number>();
const editText = ref("");
const editKeys = computed(() => [
  [shortcutLabel("queueSave"), t("simpan", "to save")],
  [shortcutLabel("queueCancel"), t("batal", "to cancel")],
].filter(([key]) => key).map(([key, label]) => `${key} ${label}`).join(" · "));
function startEdit(id: number) {
  editing.value = id;
  editText.value = props.queued?.[id] ?? "";
}
function saveEdit() {
  if (editing.value !== undefined && editText.value.trim()) emit("rename", editing.value, editText.value);
  editing.value = undefined;
}
function onEditKey(e: KeyboardEvent) {
  if (matchesShortcut("queueSave", e)) { e.preventDefault(); saveEdit(); }
  else if (matchesShortcut("queueCancel", e)) { e.preventDefault(); e.stopPropagation(); editing.value = undefined; }
}

/** Baris task beserta scope asalnya: aksi (hapus) butuh scope, bukan hanya id. */
interface Row { task: AgentTask; scope: string }
interface Family { scope: string; task: AgentTask; children: AgentTask[] }
interface TaskFooter { active: number; total: number; running: boolean; tasks: AgentTask[] }
const rows = ref<Row[]>([]);
const summary = ref<TaskFooter>();
const [DefineTask, TaskRow] = createReusableTemplate<{ task: AgentTask; scope: string; hasChildren?: boolean }>();
const showFinished = useDb("vanta-agent-tasks-finished", false);
watch(locked, (value) => {
  if (value) open.value = false;
});
const finished = (s: AgentTaskStatus) => s === "done" || s === "failed" || s === "cancelled";
const shown = (s: AgentTaskStatus) => showFinished.value || !finished(s);
/** Scope = folder kerja, atau `folder#thread`. Grup project memakai foldernya. */
const projectOf = (scope: string) => scope.split("#")[0];
const projectName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() || path || "~";

let loadSequence = 0;
async function load() {
  const sequence = ++loadSequence;
  const scopeAtLoad = props.scope;
  const queuedAtLoad = props.queued ?? {};
  const [footer, all] = await Promise.all([
    invoke<TaskFooter>("task_footer", { scope: scopeAtLoad }).catch(() => undefined),
    open.value ? invoke<AgentScopeTasks[]>("task_list_all").catch(() => undefined) : [],
  ]);
  if (loadSequence !== sequence) return;
  if (all) rows.value = all.flatMap(({ scope, tasks }) => tasks.map((task) => ({ task, scope })));
  if (!footer) return;
  summary.value = footer;
  if (scopeAtLoad && scopeAtLoad === props.scope) {
    emit("loaded", footer.tasks, queuedAtLoad);
  }
}
// task_add dapat memancarkan event sebelum ID-nya diterima chat.
watch([() => props.scope, () => Object.keys(props.queued ?? {}).join(","), open], load, { immediate: true });
// Panel menampilkan semua project, jadi semua event `tasks-changed` memuat ulang daftar.
const off = listen<string>("tasks-changed", load);
onUnmounted(() => void off.then((f) => f()));

const ICON = { queued: Circle, running: CirclePlay, done: CircleCheck, failed: CircleX, cancelled: CircleSlash };
const COLOR = { queued: "text-muted-foreground", running: "text-primary", done: "text-success", failed: "text-destructive", cancelled: "text-muted-foreground" };
const activeCount = computed(() => summary.value?.active ?? 0);
const active = computed(() => summary.value?.running ?? false);
const triggerLabel = computed(() => {
  const base = t("Manajer task", "Task Manager");
  if (showFinished.value) return `${base} (${activeCount.value}/${summary.value?.total ?? 0})`;
  return activeCount.value > 0 ? `${base} (${activeCount.value})` : base;
});

/** Task induk + subtugasnya, hanya yang sedang berjalan (kecuali tombol "task selesai" dinyalakan). */
const families = computed<Family[]>(() => {
  const children = new Map<number, AgentTask[]>();
  for (const { task } of rows.value) {
    if (task.parentId == null) continue;
    const group = children.get(task.parentId) ?? [];
    group.push(task);
    children.set(task.parentId, group);
  }
  return rows.value.flatMap(({ task, scope }) => {
    if (task.parentId != null) return [];
    const list = (children.get(task.id) ?? []).filter(child => shown(child.status));
    return shown(task.status) || list.length ? [{ scope, task, children: list }] : [];
  });
});
/** Project dengan task aktif di atas, sisanya urut nama. */
const groups = computed(() => {
  const byPath = new Map<string, Family[]>();
  for (const family of families.value) {
    const path = projectOf(family.scope);
    byPath.set(path, [...(byPath.get(path) ?? []), family]);
  }
  return [...byPath].map(([path, list]) => ({
    path,
    name: projectName(path),
    active: list.reduce((n, { task, children }) => n + (finished(task.status) ? 0 : 1) + children.filter(child => !finished(child.status)).length, 0),
    families: [...list].sort((a, b) => +finished(a.task.status) - +finished(b.task.status) || a.task.id - b.task.id),
  })).sort((a, b) => +(b.active > 0) - +(a.active > 0) || a.name.localeCompare(b.name, undefined, { sensitivity: "base" }));
});
/** Hanya grup selesai yang semua subtugasnya selesai yang bisa dibersihkan. */
const canClear = computed(() => rows.value.some(({ task, scope }) => task.parentId == null && finished(task.status)
  && !rows.value.some((row) => row.scope === scope && row.task.parentId === task.id && !finished(row.task.status))));
const remove = (scope: string, id?: number) => invoke("task_delete", { scope, id: id ?? null }).catch(() => {});
/** Hapus task selesai di semua project yang tampil; task yang masih berjalan tidak disentuh. */
function clearFinished() {
  for (const scope of new Set(rows.value.map((row) => row.scope))) void remove(scope);
}
</script>

<template>
  <DefineTask v-slot="{ task: x, scope, hasChildren }">
    <AppTooltip :text="x.note || x.title">
      <div class="group/t flex items-start gap-2 rounded-md px-2 py-1.5 text-xs hover:bg-accent">
        <component :is="ICON[x.status]" class="mt-px size-3.5 shrink-0" :class="COLOR[x.status]" />
        <div v-if="editing === x.id" class="min-w-0 flex-1">
          <Textarea
            v-model="editText"
            class="min-h-14 resize-none px-2 py-1 text-xs"
            @vue:mounted="({ el }) => el?.focus()"
            @keydown="onEditKey"
            @blur="saveEdit"
          />
          <span v-if="editKeys" class="mt-0.5 block text-[10px] text-muted-foreground">{{ editKeys }}</span>
        </div>
        <span v-else class="min-w-0 flex-1" :class="finished(x.status) && 'text-muted-foreground'">
          <span class="line-clamp-2" :class="finished(x.status) && 'line-through decoration-muted-foreground/40'">{{ x.title }}</span>
          <span v-if="x.note" class="mt-0.5 line-clamp-2 text-[11px] text-muted-foreground">{{ x.note }}</span>
        </span>
        <AppTooltip v-if="x.id === running && x.status === 'running'" :text="t('Hentikan task ini', 'Stop this task')"><Button size="icon-xs" variant="ghost" class="text-destructive hover:text-destructive" :aria-label="t('Hentikan', 'Stop')" @click="emit('stop')"><Square class="fill-current" /></Button></AppTooltip>
        <template v-if="isQueued(x.id) && editing !== x.id">
          <AppTooltip v-if="canSend" :text="busy ? t('Hentikan giliran saat ini dan kirim langsung', 'Stop the current turn and send now') : t('Kirim sekarang', 'Send now')">
            <Button size="icon-xs" variant="ghost" :disabled="sending === x.id" :aria-label="busy ? t('Kirim langsung', 'Send now') : t('Kirim sekarang', 'Send now')" @click="emit('send', x.id)">
              <LoaderCircle v-if="sending === x.id" class="animate-spin" />
              <ArrowUp v-else />
            </Button>
          </AppTooltip>
          <AppTooltip :text="t('Edit pesan', 'Edit message')"><Button size="icon-xs" variant="ghost" :aria-label="t('Edit', 'Edit')" @click="startEdit(x.id)"><Pencil /></Button></AppTooltip>
        </template>
        <Button v-if="editing !== x.id" size="icon-xs" variant="ghost" class="opacity-0 group-hover/t:opacity-100 focus-visible:opacity-100" :aria-label="hasChildren ? t('Hapus task dan subtugas', 'Delete task and subtasks') : t('Hapus task', 'Delete task')" @click="isQueued(x.id) ? emit('remove', x.id) : remove(scope, x.id)"><X /></Button>
      </div>
    </AppTooltip>
  </DefineTask>

  <Popover v-model:open="open">
    <AppTooltip :text="triggerLabel">
      <PopoverTrigger as-child>
        <Button
          type="button"
          :variant="open ? 'secondary' : active && activeCount > 0 ? 'default' : activeCount > 0 ? 'secondary' : 'ghost'"
          :size="activeCount > 0 ? 'xs' : 'icon-sm'"
          class="h-7 shrink-0"
          :class="activeCount > 0
            ? [
                'gap-1 rounded-full border px-2 text-sm font-semibold tabular-nums has-[>svg]:px-2',
                active && !open ? 'border-transparent' : 'border-border/70',
              ]
            : [
                'size-7',
                open ? 'text-foreground' : active ? 'text-primary' : 'text-muted-foreground hover:text-foreground',
              ]"
          :disabled="locked"
          :aria-label="triggerLabel"
        >
          <ClipboardCheck class="size-4 shrink-0" aria-hidden="true" />
          <span
            v-if="activeCount > 0"
            aria-hidden="true"
            class="leading-none"
          >{{ activeCount > 99 ? "99+" : activeCount }}</span>
        </Button>
      </PopoverTrigger>
    </AppTooltip>
    <PopoverContent
      side="bottom" align="end" :collision-padding="8"
      :aria-label="t('Manajer task', 'Task Manager')"
      class="flex max-h-[min(28rem,var(--reka-popover-content-available-height))] w-96 max-w-[calc(100vw-1rem)] flex-col p-0"
    >
      <div class="flex shrink-0 items-center justify-between gap-2 border-b px-3 py-1.5">
        <h2 class="text-xs font-semibold">{{ t("Manajer task", "Task Manager") }}</h2>
        <AppTooltip :text="t('Tampilkan task selesai', 'Show finished tasks')">
          <Button
            type="button" variant="ghost" size="icon-xs" class="shrink-0 text-muted-foreground"
            :aria-pressed="showFinished"
            :class="showFinished && 'bg-accent text-foreground'"
            :aria-label="t('Tampilkan task selesai', 'Show finished tasks')"
            @click="showFinished = !showFinished"
          ><History /></Button>
        </AppTooltip>
      </div>
      <div class="overlay-scroll min-h-0 overflow-y-auto overscroll-contain">
        <p v-if="!groups.length" class="px-3 py-3 text-xs text-muted-foreground">
          {{ showFinished ? t("Belum ada task.", "No tasks yet.") : t("Tidak ada task aktif.", "No active tasks.") }}
        </p>
        <ul v-else class="py-1 ps-1">
          <li v-for="group in groups" :key="group.path" class="mb-1">
            <AppTooltip :text="group.path">
              <div class="flex items-center gap-1.5 px-2 pb-0.5 pt-1 text-[11px] font-medium text-muted-foreground">
                <Folder class="size-3 shrink-0" />
                <span class="min-w-0 flex-1 truncate">{{ group.name }}</span>
                <span v-if="group.active" class="shrink-0 tabular-nums">{{ group.active }}</span>
              </div>
            </AppTooltip>
            <ul>
              <li v-for="family in group.families" :key="family.task.id">
                <TaskRow :task="family.task" :scope="family.scope" :has-children="family.children.length > 0" />
                <ul v-if="family.children.length" class="mb-1 ml-3 border-l border-border pl-1.5" :aria-label="t('Subtugas', 'Subtasks')">
                  <li v-for="child in family.children" :key="child.id"><TaskRow :task="child" :scope="family.scope" /></li>
                </ul>
              </li>
            </ul>
          </li>
        </ul>
      </div>
      <div v-if="canClear && showFinished" class="shrink-0 border-t p-1">
        <AppTooltip :text="t('Hapus task selesai di semua project', 'Delete finished tasks in all projects')"><Button variant="ghost" size="sm" class="h-7 w-full text-xs" @click="clearFinished">{{ t("Bersihkan yang selesai", "Clear finished") }}</Button></AppTooltip>
      </div>
    </PopoverContent>
  </Popover>
</template>
