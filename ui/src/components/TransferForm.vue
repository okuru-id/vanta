<script setup lang="ts">
import { computed, ref } from "vue";
import { downloadDir } from "@tauri-apps/api/path";
import { open } from "@tauri-apps/plugin-dialog";
import { Download, Upload } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { FieldGroup } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Tabs, TabsContent, TabsTrigger } from "@/components/ui/tabs";
import AnimatedTabsList from "@/components/AnimatedTabsList.vue";
import SettingRow from "@/components/SettingRow.vue";
import { t } from "@/lib/i18n";
import type { Transfer } from "@/types";

const emit = defineEmits<{ start: [transfer: Transfer] }>();

const mode = ref<"upload" | "download">("upload");
/** Yang dikirim, dan folder tujuannya di server. */
const files = ref<string[]>([]);
const target = ref("");
/** Yang diambil, dan folder tujuannya di komputer ini. */
const source = ref("");
const folder = ref("");
downloadDir().then((d) => (folder.value ||= d)).catch(() => {});

const ready = computed(() => (mode.value === "upload" ? files.value.length > 0 : !!source.value.trim() && !!folder.value));

async function pickFiles() {
  const picked = await open({ title: t("Pilih file", "Choose files"), multiple: true, directory: false });
  if (picked) files.value = picked;
}
async function pickFolders() {
  const picked = await open({ title: t("Pilih folder", "Choose folders"), multiple: true, directory: true });
  if (picked) files.value = picked;
}
async function pickTarget() {
  const picked = await open({ title: t("Simpan ke folder", "Save to folder"), multiple: false, directory: true, defaultPath: folder.value || undefined });
  if (picked) folder.value = picked;
}

function start() {
  if (!ready.value) return;
  emit(
    "start",
    mode.value === "upload"
      ? { upload: true, local: files.value, remote: target.value.trim() }
      : { upload: false, local: [folder.value], remote: source.value.trim() },
  );
}
</script>

<template>
  <form class="rounded-[15px] border bg-card p-6" @submit.prevent="start">
    <Tabs v-model="mode">
      <AnimatedTabsList>
        <TabsTrigger value="upload"><Upload /> Upload</TabsTrigger>
        <TabsTrigger value="download"><Download /> Download</TabsTrigger>
      </AnimatedTabsList>

      <TabsContent value="upload" class="mt-5">
        <FieldGroup class="gap-5">
          <SettingRow id="scp-files" :label="t('Dari komputer ini', 'From this computer')" :description="t('Beberapa file atau folder sekaligus.', 'One or more files or folders.')">
            <div class="flex flex-wrap gap-2">
              <!-- Tanpa id: label tidak boleh mengganti nama tombolnya. -->
              <Button type="button" variant="outline" @click="pickFiles">{{ t("Pilih file…", "Choose files…") }}</Button>
              <Button type="button" variant="outline" @click="pickFolders">{{ t("Pilih folder…", "Choose folders…") }}</Button>
            </div>
            <ul v-if="files.length" class="mt-2 grid max-h-40 gap-1 overflow-y-auto text-sm break-all text-muted-foreground">
              <li v-for="f in files" :key="f">{{ f }}</li>
            </ul>
          </SettingRow>
          <SettingRow id="scp-target" :label="t('Ke folder di server', 'To a folder on the server')" :description="t('Kosong = folder home.', 'Empty = home folder.')">
            <Input id="scp-target" v-model="target" placeholder="/var/www" spellcheck="false" autocomplete="off" />
          </SettingRow>
        </FieldGroup>
      </TabsContent>

      <TabsContent value="download" class="mt-5">
        <FieldGroup class="gap-5">
          <SettingRow
            id="scp-source"
            :label="t('File atau folder di server', 'File or folder on the server')"
            :description="t('Dari folder home bila tidak diawali /. Bisa memakai *, mis. logs/*.gz.', 'Relative to the home folder unless it starts with /. Wildcards work, e.g. logs/*.gz.')"
          >
            <Input id="scp-source" v-model="source" placeholder="/var/log/app.log" spellcheck="false" autocomplete="off" />
          </SettingRow>
          <SettingRow id="scp-folder" :label="t('Simpan ke folder', 'Save to folder')">
            <div class="flex items-center gap-3">
              <Button type="button" variant="outline" @click="pickTarget">{{ t("Pilih folder…", "Choose folder…") }}</Button>
              <span class="min-w-0 text-sm break-all text-muted-foreground">{{ folder }}</span>
            </div>
          </SettingRow>
        </FieldGroup>
      </TabsContent>
    </Tabs>

    <div class="mt-6 flex flex-wrap items-center gap-3">
      <span class="mr-auto text-sm text-muted-foreground">{{ t("File dengan nama yang sama akan ditimpa.", "Files with the same name will be overwritten.") }}</span>
      <Button type="submit" :disabled="!ready">{{ mode === "upload" ? t("Mulai upload", "Start upload") : t("Mulai download", "Start download") }}</Button>
    </div>
  </form>
</template>
