<script setup lang="ts">
import { computed, onDeactivated, ref, shallowRef } from "vue";
import { Check, ChevronDown, Copy, Ellipsis, FileDown, FilePlus2, FileUp, FileText, Files, Pencil, Plus, Sparkles, Trash2 } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuLabel,
  DropdownMenuSeparator, DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Separator } from "@/components/ui/separator";
import { copyPage, newFile, newPage, type StudioFile, type StudioPage, type StudioProject } from "@/lib/studio";
import { t } from "@/lib/i18n";

const project = defineModel<StudioProject>({ required: true });
const props = defineProps<{ file: StudioFile; page: StudioPage; busy: Set<string>; transferring: boolean }>();
const emit = defineEmits<{ removed: [ids: string[]]; export: []; import: [file: File] }>();
const input = shallowRef<InstanceType<typeof Input>>();
const inputKey = ref(0);
function picked(event: Event) {
  const file = (event.target as HTMLInputElement).files?.[0];
  // Recreate the field so choosing the same file again fires change.
  inputKey.value++;
  if (file) emit("import", file);
}
type Entry = "file" | "page";
type Action = "new" | "rename" | "delete";
const dialog = ref<{ entry: Entry; action: Action; title: string }>();
const name = ref("");
const titles = computed(() => ({
  file: {
    new: t("File desain baru", "New design file"), rename: t("Ubah nama file", "Rename file"), delete: t("Hapus file", "Delete file"),
  },
  page: {
    new: t("Halaman baru", "New page"), rename: t("Ubah nama halaman", "Rename page"), delete: t("Hapus halaman", "Delete page"),
  },
}));

function promptFor(entry: Entry, action: Action) {
  name.value = action === "new" ? entry === "file" ? t("Desain ", "Design ") + (project.value.files.length + 1)
    : t("Halaman ", "Page ") + (props.file.pages.length + 1) : props[entry].name;
  dialog.value = { entry, action, title: titles.value[entry][action] };
}
function updateFile(change: Partial<StudioFile>) {
  project.value = { ...project.value, files: project.value.files.map(f => f.id === props.file.id ? { ...f, ...change } : f) };
}
function addPage(page: StudioPage) {
  updateFile({ pageId: page.id, pages: [...props.file.pages, page] });
}
function submit() {
  if (!dialog.value) return;
  const { entry, action } = dialog.value;
  const label = name.value.trim();
  if (action !== "delete" && !label) return;
  if (entry === "file") {
    const list = project.value.files;
    if (action === "new") {
      const file = newFile(label, newPage(t("Halaman 1", "Page 1")));
      project.value = { ...project.value, fileId: file.id, files: [...list, file] };
    } else if (action === "rename") updateFile({ name: label });
    else if (list.length > 1) {
      const files = list.filter(f => f.id !== props.file.id);
      emit("removed", props.file.pages.map(page => page.id));
      project.value = { ...project.value, files, fileId: files[0].id };
    }
  } else {
    const list = props.file.pages;
    if (action === "new") addPage(newPage(label));
    else if (action === "rename") updateFile({ pages: list.map(p => p.id === props.page.id ? { ...p, name: label } : p) });
    else if (list.length > 1) {
      const pages = list.filter(p => p.id !== props.page.id);
      emit("removed", [props.page.id]);
      updateFile({ pages, pageId: pages[0].id });
    }
  }
  dialog.value = undefined;
}
onDeactivated(() => { dialog.value = undefined; });
</script>

<template>
  <div class="flex min-h-0 max-h-[45%] shrink-0 flex-col">
    <div class="p-1.5">
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button variant="ghost" size="sm" class="w-full justify-start" :aria-label="t('File desain', 'Design files')" :title="file.name">
            <Files data-icon="inline-start" /><span class="min-w-0 flex-1 truncate text-left">{{ file.name }}</span><ChevronDown data-icon="inline-end" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" class="w-56">
          <DropdownMenuGroup>
            <DropdownMenuLabel>{{ t("File desain", "Design files") }}</DropdownMenuLabel>
            <DropdownMenuItem v-for="f in project.files" :key="f.id" @select="project = { ...project, fileId: f.id }">
              <FileText /><span class="flex-1 truncate">{{ f.name }}</span><Sparkles v-if="busy.has(f.id)" class="text-primary" :aria-label="t('Agent bekerja di sini', 'Agent working here')" /><Check v-if="f.id === file.id" />
            </DropdownMenuItem>
          </DropdownMenuGroup>
          <DropdownMenuSeparator />
          <DropdownMenuGroup>
            <DropdownMenuItem @select="promptFor('file', 'new')"><FilePlus2 />{{ titles.file.new }}</DropdownMenuItem>
            <DropdownMenuItem @select="promptFor('file', 'rename')"><Pencil />{{ titles.file.rename }}</DropdownMenuItem>
            <DropdownMenuItem variant="destructive" :disabled="project.files.length === 1" @select="promptFor('file', 'delete')">
              <Trash2 />{{ titles.file.delete }}
            </DropdownMenuItem>
          </DropdownMenuGroup>
          <DropdownMenuSeparator />
          <DropdownMenuGroup>
            <DropdownMenuItem :disabled="transferring" @select="emit('export')"><FileDown />{{ t("Ekspor file (JSON)", "Export file (JSON)") }}</DropdownMenuItem>
            <DropdownMenuItem :disabled="transferring" @select="input?.$el.click()"><FileUp />{{ t("Impor file (JSON)", "Import file (JSON)") }}</DropdownMenuItem>
          </DropdownMenuGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
    <Separator />
    <div class="flex items-center px-2 pt-2 pb-1">
      <h3 class="mr-auto pl-1 text-xs font-semibold">{{ t("Halaman", "Pages") }}</h3>
      <Button variant="ghost" size="icon-xs" :title="titles.page.new" :aria-label="titles.page.new" @click="promptFor('page','new')"><Plus /></Button>
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button variant="ghost" size="icon-xs" :aria-label="t('Opsi halaman', 'Page options')"><Ellipsis /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuGroup>
            <DropdownMenuItem @select="promptFor('page','rename')"><Pencil />{{ titles.page.rename }}</DropdownMenuItem>
            <DropdownMenuItem @select="addPage(copyPage(page, page.name + t(' salinan', ' copy')))">
              <Copy />{{ t("Duplikat halaman", "Duplicate page") }}
            </DropdownMenuItem>
            <DropdownMenuItem variant="destructive" :disabled="file.pages.length === 1" @select="promptFor('page','delete')">
              <Trash2 />{{ titles.page.delete }}
            </DropdownMenuItem>
          </DropdownMenuGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
    <div class="flex min-h-0 flex-col gap-0.5 overflow-auto px-2 pb-2">
      <Button v-for="p in file.pages" :key="p.id" size="xs" class="w-full justify-start" :title="p.name"
        :variant="p.id === page.id ? 'secondary' : 'ghost'" :aria-current="p.id === page.id ? 'page' : undefined"
        @click="updateFile({ pageId: p.id })" @dblclick="promptFor('page', 'rename')">
        <FileText data-icon="inline-start" /><span class="truncate">{{ p.name }}</span>
        <Sparkles v-if="busy.has(p.id)" class="ml-auto text-primary motion-safe:animate-pulse" role="img" :aria-label="t('Agent bekerja di sini', 'Agent working here')" />
      </Button>
    </div>
  </div>
  <Input :key="inputKey" ref="input" type="file" class="hidden" accept=".json,application/json" tabindex="-1"
    :aria-label="t('Pilih dokumen JSON', 'Choose a JSON document')" @change="picked" />
  <Separator />
  <Dialog :open="!!dialog" @update:open="!$event && (dialog = undefined)">
    <DialogContent v-if="dialog" class="sm:max-w-sm">
      <DialogHeader>
        <DialogTitle>{{ dialog.title }}</DialogTitle>
        <DialogDescription :class="{ 'sr-only': dialog.action !== 'delete' }">
          {{ dialog.action === "delete" ? t(`Hapus “${name}” beserta isinya? Tindakan ini tidak dapat dibatalkan.`,
            `Delete “${name}” and its contents? This cannot be undone.`) : file.name }}
        </DialogDescription>
      </DialogHeader>
      <form class="flex flex-col gap-4" @submit.prevent="submit">
        <Field v-if="dialog.action !== 'delete'" class="gap-2">
          <FieldLabel for="studio-document-name">{{ t("Nama", "Name") }}</FieldLabel>
          <Input id="studio-document-name" v-model="name" maxlength="120" @focus="$event.target.select()" />
        </Field>
        <DialogFooter>
          <Button type="button" variant="outline" @click="dialog = undefined">{{ t("Batal", "Cancel") }}</Button>
          <Button v-if="dialog.action === 'delete'" type="submit" variant="destructive">{{ t("Hapus", "Delete") }}</Button>
          <Button v-else type="submit" :disabled="!name.trim()">{{ t("Simpan", "Save") }}</Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
