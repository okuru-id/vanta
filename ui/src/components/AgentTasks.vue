<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ArrowUp, ChevronDown, Circle, CircleCheck, CircleSlash, CircleX, ListChecks, LoaderCircle, Pencil, Square, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useDb } from "@/lib/db";
import { createReusableTemplate } from "@vueuse/core";
import { t } from "@/lib/i18n";
import type { AgentTask, AgentTaskStatus } from "@/types";

/** Task manager per folder kerja (tabel `tasks`, juga diakses agent lewat MCP `vanta-tasks`).
 *  Dalam panel sempit, daftar dibuka lewat popover. */
const props = defineProps<{ scope: string; narrow: boolean; /** Antrean chat ini: id task → teks pesan. */ queued?: Record<number, string>; /** Task giliran yang berjalan di chat ini. */ running?: number; canSend?: boolean }>();
const emit = defineEmits<{ loaded: [tasks: AgentTask[], queuedAtLoad: Record<number, string>]; send: [id: number]; rename: [id: number, text: string]; remove: [id: number]; stop: [] }>();
const isQueued = (id: number) => !!props.queued && id in props.queued;
/** Edit pesan antrean langsung di panel. */
const editing = ref<number>();
const editText = ref("");
function startEdit(id: number) {
  editing.value = id;
  editText.value = props.queued?.[id] ?? "";
}
function saveEdit() {
  if (editing.value !== undefined && editText.value.trim()) emit("rename", editing.value, editText.value);
  editing.value = undefined;
}
function onEditKey(e: KeyboardEvent) {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); saveEdit(); }
  else if (e.key === "Escape") { e.stopPropagation(); editing.value = undefined; }
}

const tasks = ref<AgentTask[]>([]);
const [DefineList, ReuseList] = createReusableTemplate();
const [DefineTask, TaskRow] = createReusableTemplate<{ task: AgentTask; hasChildren?: boolean }>();
const open = useDb("vanta-agent-tasks-open", true);

let loadSequence = 0;
async function load() {
  const sequence = ++loadSequence;
  const queuedAtLoad = props.queued ?? {};
  const result = props.scope ? await invoke<AgentTask[]>("task_list", { scope: props.scope }).catch(() => undefined) : [];
  if (!result || loadSequence !== sequence) return;
  tasks.value = result;
  emit("loaded", result, queuedAtLoad);
}
// task_add dapat memancarkan event sebelum ID-nya diterima chat.
watch([() => props.scope, () => Object.keys(props.queued ?? {}).join(",")], load, { immediate: true });
const off = listen<string>("tasks-changed", (e) => e.payload === props.scope && load());
onUnmounted(() => void off.then((f) => f()));

const ICON = { queued: Circle, running: LoaderCircle, done: CircleCheck, failed: CircleX, cancelled: CircleSlash };
const COLOR = { queued: "text-muted-foreground", running: "text-primary animate-spin", done: "text-success", failed: "text-destructive", cancelled: "text-muted-foreground" };
const finished = (s: AgentTaskStatus) => s === "done" || s === "failed" || s === "cancelled";
const doneCount = computed(() => tasks.value.filter((x) => finished(x.status)).length);
const active = computed(() => tasks.value.some((x) => x.status === "running"));
const groups = computed(() => {
  const children = new Map<number, AgentTask[]>();
  for (const task of tasks.value) {
    if (task.parentId == null) continue;
    const group = children.get(task.parentId) ?? [];
    group.push(task);
    children.set(task.parentId, group);
  }
  return tasks.value.filter(task => task.parentId == null)
    .sort((a, b) => +finished(a.status) - +finished(b.status) || a.id - b.id)
    .map(task => ({ task, children: children.get(task.id) ?? [] }));
});
const canClear = computed(() => groups.value.some(({ task, children }) => finished(task.status) && children.every(child => finished(child.status))));

const remove = (id?: number) => invoke("task_delete", { scope: props.scope, id: id ?? null }).catch(() => {});
</script>

<template>
  <DefineTask v-slot="{ task: x, hasChildren }">
    <div class="group/t flex items-start gap-2 rounded-md px-2 py-1.5 text-xs hover:bg-accent" :title="x.note || x.title">
      <component :is="ICON[x.status]" class="mt-px size-3.5 shrink-0" :class="COLOR[x.status]" />
      <div v-if="editing === x.id" class="min-w-0 flex-1">
        <Textarea v-model="editText" autofocus class="min-h-14 resize-none px-2 py-1 text-xs" @keydown="onEditKey" @blur="saveEdit" />
        <span class="mt-0.5 block text-[10px] text-muted-foreground">{{ t("Enter simpan · Esc batal", "Enter to save · Esc to cancel") }}</span>
      </div>
      <span v-else class="min-w-0 flex-1" :class="finished(x.status) && 'text-muted-foreground'">
        <span class="line-clamp-2" :class="finished(x.status) && 'line-through decoration-muted-foreground/40'">{{ x.title }}</span>
        <span v-if="x.note" class="mt-0.5 line-clamp-2 text-[11px] text-muted-foreground">{{ x.note }}</span>
      </span>
      <Button v-if="x.id === running && x.status === 'running'" size="icon-xs" variant="ghost" class="text-destructive hover:text-destructive" :aria-label="t('Hentikan', 'Stop')" :title="t('Hentikan task ini', 'Stop this task')" @click="emit('stop')"><Square class="fill-current" /></Button>
      <template v-if="isQueued(x.id) && editing !== x.id">
        <Button v-if="canSend" size="icon-xs" variant="ghost" :aria-label="t('Kirim sekarang', 'Send now')" :title="t('Kirim sekarang', 'Send now')" @click="emit('send', x.id)"><ArrowUp /></Button>
        <Button size="icon-xs" variant="ghost" :aria-label="t('Edit', 'Edit')" :title="t('Edit pesan', 'Edit message')" @click="startEdit(x.id)"><Pencil /></Button>
      </template>
      <Button v-if="editing !== x.id" size="icon-xs" variant="ghost" class="opacity-0 group-hover/t:opacity-100 focus-visible:opacity-100" :aria-label="hasChildren ? t('Hapus task dan subtugas', 'Delete task and subtasks') : t('Hapus task', 'Delete task')" @click="isQueued(x.id) ? emit('remove', x.id) : remove(x.id)"><X /></Button>
    </div>
  </DefineTask>

  <DefineList>
    <ul class="max-h-72 overflow-auto p-1">
      <li v-for="group in groups" :key="group.task.id">
        <TaskRow :task="group.task" :has-children="group.children.length > 0" />
        <ul v-if="group.children.length" class="mb-1 ml-3 border-l border-border pl-1.5" :aria-label="t('Subtugas', 'Subtasks')">
          <li v-for="child in group.children" :key="child.id"><TaskRow :task="child" /></li>
        </ul>
      </li>
    </ul>
    <div v-if="canClear" class="border-t p-1">
      <Button variant="ghost" size="sm" class="h-7 w-full text-xs" @click="remove()">{{ t("Bersihkan yang selesai", "Clear finished") }}</Button>
    </div>
  </DefineList>

  <template v-if="tasks.length">
    <Popover v-if="narrow">
      <PopoverTrigger as-child>
        <Button variant="outline" size="icon-sm" class="relative rounded-full bg-card/90 shadow-sm backdrop-blur" :aria-label="t('Task', 'Tasks')" :title="t('Task', 'Tasks')">
          <LoaderCircle v-if="active" class="animate-spin text-primary" />
          <ListChecks v-else />
          <span v-if="tasks.length > doneCount" class="absolute -top-1 -right-1 min-w-4 rounded-full bg-primary px-1 text-[10px] leading-4 font-semibold text-primary-foreground tabular-nums">{{ tasks.length - doneCount }}</span>
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" class="w-72 p-0"><ReuseList /></PopoverContent>
    </Popover>

    <div v-else class="w-64 overflow-hidden rounded-xl border bg-card/95 text-xs shadow-md backdrop-blur">
      <Button type="button" variant="ghost" class="h-auto w-full justify-start gap-2 rounded-none px-3 py-2 text-xs font-semibold hover:bg-accent/60" :aria-expanded="open" @click="open = !open">
        <LoaderCircle v-if="active" class="size-3.5 animate-spin text-primary" />
        <ListChecks v-else class="size-3.5 text-muted-foreground" />
        <span class="flex-1 text-left">{{ t("Task", "Tasks") }}</span>
        <span class="font-normal text-muted-foreground tabular-nums">{{ doneCount }}/{{ tasks.length }}</span>
        <ChevronDown class="size-3.5 text-muted-foreground transition-transform" :class="!open && '-rotate-90'" />
      </Button>
      <div v-if="open" class="border-t"><ReuseList /></div>
    </div>
  </template>
</template>
