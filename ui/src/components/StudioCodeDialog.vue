<script setup lang="ts">
import { computed, onDeactivated, ref } from "vue";
import { Check, Download, Sparkles } from "@lucide/vue";
import { useTimeoutFn } from "@vueuse/core";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";
import type { Layer } from "@/lib/studio";
import { useImageSource } from "@/lib/studioAssets";
import { exportStudio, type StudioFormat } from "@/lib/studioExport";
import AgentCodeBlock from "./AgentCodeBlock.vue";

const props = defineProps<{ layers: Layer[]; active: Layer; fontFamily: (item: Layer) => string | undefined }>();
const emit = defineEmits<{ implement: [format: StudioFormat] }>();
const open = defineModel<boolean>({ required: true });
const formats = { vue: "Vue 3 · Tailwind", html: "HTML · CSS" };
const format = ref<StudioFormat>("vue");
const saving = ref(false);
const saved = ref<StudioFormat>();
const source = useImageSource();
const { start: clearSaved } = useTimeoutFn(() => { saved.value = undefined; }, 2000, { immediate: false });
const output = computed(() => {
  if (!open.value) return;
  try { return exportStudio(props.layers, props.active.id, format.value, props.fontFamily, source); }
  catch { return undefined; }
});
const preview = computed(() => output.value?.code.replace(/(url\(&quot;data:image\/[\w+]+;base64,)[\w+/]+=*(?=&quot;\))/g, "$1…"));
const tooLarge = computed(() => !!output.value && new Blob([output.value.code]).size > 1024 * 1024);

async function save() {
  if (!output.value || saving.value) return;
  const requested = format.value;
  saving.value = true;
  try {
    if (await invoke<boolean>("save_studio_code", output.value)) {
      saved.value = requested;
      clearSaved();
    }
  } catch (error) {
    if (error === "already_exists") toast.error(t("File sudah ada. Pilih nama baru.", "File exists. Choose a new name."));
    else if (error === "invalid_name") toast.error(t(`Gunakan ekstensi .${format.value}`, `Use the .${format.value} extension`));
    else if (error === "too_large") toast.error(t("Kode melebihi 1 MiB.", "Code exceeds 1 MiB."));
    else toast.error(t("Gagal menyimpan kode", "Could not save code"));
  } finally { saving.value = false; }
}
function implement() {
  open.value = false;
  emit("implement", format.value);
}
onDeactivated(() => { open.value = false; });
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-3xl">
      <DialogHeader>
        <DialogTitle>{{ t("Ekspor kode", "Export code") }}</DialogTitle>
        <DialogDescription class="flex min-w-0 items-center gap-2">
          <span class="truncate">{{ active.name }}</span>
          <span class="shrink-0 tabular-nums">{{ Math.round(active.width) }} × {{ Math.round(active.height) }}</span>
        </DialogDescription>
      </DialogHeader>
      <Tabs v-model="format" class="flex min-w-0 flex-col gap-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <TabsList :aria-label="t('Format kode', 'Code format')">
            <TabsTrigger v-for="(label, key) in formats" :key="key" :value="key">{{ label }}</TabsTrigger>
          </TabsList>
          <span class="min-w-0 truncate font-mono text-xs text-muted-foreground">{{ output?.filename }}</span>
        </div>
        <TabsContent v-for="(_, key) in formats" :key="key" :value="key" class="min-w-0">
          <AgentCodeBlock v-if="output && preview" :lang="key" :code="preview" :copy-text="output.code" class="source select-text" />
          <p v-else-if="open" role="alert" class="text-sm text-destructive">{{ t("Layer ini tidak dapat diekspor.", "Cannot export this layer.") }}</p>
        </TabsContent>
      </Tabs>
      <p class="text-xs leading-relaxed text-muted-foreground">
        {{ format === "vue" ? t("Frame dan grup bernama Button, Tombol, atau Badge memakai shadcn-vue.", "Frames and groups named Button, Tombol, or Badge use shadcn-vue.") : t("HTML mandiri dengan CSS inline.", "Standalone HTML with inline CSS.") }}
        {{ t("Font tidak disertakan. Studio AI menyiapkan permintaan untuk Anda kirim.", "Fonts are not embedded. Studio AI prepares a request for you to send.") }}
        <span v-if="preview !== output?.code">{{ t("Salin dan Simpan menyertakan gambar asli. Pratinjau menyingkat data gambar. Studio AI memakai referensi berkas.", "Copy and Save embed original images. Previews abbreviate image data. Studio AI uses file references.") }}</span>
        <span v-if="tooLarge">{{ t("Kode melebihi batas simpan 1 MiB. Gunakan Salin.", "Code exceeds the 1 MiB save limit. Use Copy.") }}</span>
      </p>
      <DialogFooter>
        <Button variant="outline" :disabled="!output || saving" @click="implement">
          <Sparkles data-icon="inline-start" />{{ t("Terapkan via Studio AI", "Implement with Studio AI") }}
        </Button>
        <Button :disabled="!output || saving || tooLarge" aria-live="polite" @click="save">
          <template v-if="saved === format"><Check data-icon="inline-start" />{{ t("Tersimpan", "Saved") }}</template>
          <template v-else><Download data-icon="inline-start" />{{ t("Simpan file", "Save file") }}</template>
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<style scoped>
.source :deep(pre) { max-height: clamp(8rem, 100dvh - 26rem, 46dvh); overflow-y: auto; white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
