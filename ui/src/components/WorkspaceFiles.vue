<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import { ArrowUp, Download, File, Folder, LoaderCircle, Plug, RefreshCw, Unplug, Upload } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { confirm } from "@/lib/confirm";
import { t } from "@/lib/i18n";
import type { Profile } from "@/types";
const props = defineProps<{ hosts: Profile[] }>();
type Side = "local" | "remote";
interface Item {
  path: string;
  name: string;
  directory: boolean;
}
interface Listing {
  path: string;
  parent: string | null;
  items: Item[];
}
const sides: Side[] = ["local", "remote"];
const server = ref("");
const host = computed(() => props.hosts.find((p) => p.id === server.value));
const listings = ref<Partial<Record<Side, Listing>>>({});
const selected = ref({ local: "", remote: "" });
const errors = ref({ local: "", remote: "" });
const loading = ref({ local: false, remote: false });
const version = { local: 0, remote: 0 };
/** Transfer yang sedang berjalan: "upload" atau "download"; kosong = tidak ada. */
const busy = ref<"" | "upload" | "download">("");
/** Kosongkan panel; permintaan yang masih berjalan diabaikan hasilnya. */
function reset(side: Side) {
  ++version[side];
  loading.value[side] = false;
  errors.value[side] = selected.value[side] = "";
  delete listings.value[side];
}
async function browse(side: Side, path = "") {
  reset(side);
  const request = version[side];
  if (side === "remote" && !server.value) return;
  loading.value[side] = true;
  try {
    const listing = await invoke<Listing>("browse_folder", { path, server: side === "remote" ? server.value : null });
    if (request === version[side]) listings.value[side] = listing;
  } catch (e) {
    if (request === version[side]) errors.value[side] = String(e);
  } finally {
    if (request === version[side]) loading.value[side] = false;
  }
}
// SFTP baru dibuka saat Sambungkan diklik, bukan saat halaman dibuka atau server dipilih.
watch(
  () => props.hosts.map((p) => p.id),
  (ids) => {
    if (!ids.includes(server.value)) server.value = "";
  },
);
watch(server, () => reset("remote"));
browse("local");
async function transfer(upload: boolean) {
  if (!host.value || !listings.value.local || !listings.value.remote) return;
  const sourceSide = upload ? "local" : "remote";
  const destSide = upload ? "remote" : "local";
  const item = listings.value[sourceSide]?.items.find((item) => item.path === selected.value[sourceSide]);
  if (!item) return;
  const serverProfile = host.value;
  const local = upload ? item.path : listings.value.local.path;
  const remote = upload ? listings.value.remote.path : item.path;
  if (
    listings.value[destSide]?.items.some((dest) => dest.name === item.name) &&
    !(await confirm({
      title: t("Timpa file tujuan?", "Overwrite destination?"),
      description: item.name,
      action: t("Transfer", "Transfer"),
      destructive: true,
    }))
  )
    return;
  // Berjalan di latar belakang, tanpa membuka terminal; login sama seperti SFTP-nya.
  busy.value = upload ? "upload" : "download";
  try {
    await invoke("scp_run", { id: serverProfile.id, transfer: { upload, literal: true, local: [local], remote } });
    toast.success(upload ? t(`${item.name} diunggah`, `${item.name} uploaded`) : t(`${item.name} diunduh`, `${item.name} downloaded`));
    if (server.value === serverProfile.id || !upload) browse(destSide, listings.value[destSide]?.path);
  } catch (e) {
    toast.error(t("Transfer gagal", "Transfer failed"), { description: String(e) });
  } finally {
    busy.value = "";
  }
}
</script>
<template>
  <div class="workspace-tool">
    <div class="flex flex-wrap items-center gap-2">
      <Select v-model="server" :disabled="!hosts.length">
        <SelectTrigger class="w-72" :aria-label="t('Server tujuan', 'Server')">
          <SelectValue :placeholder="t('Pilih server SSH', 'Choose an SSH server')" />
        </SelectTrigger>
        <SelectContent>
          <SelectItem v-for="p in hosts" :key="p.id" :value="p.id">{{ p.name }}</SelectItem>
        </SelectContent>
      </Select>
      <Button v-if="listings.remote || loading.remote" variant="outline" @click="reset('remote')">
        <Unplug /> {{ t("Putuskan", "Disconnect") }}
      </Button>
      <Button v-else :disabled="!server" @click="browse('remote')"><Plug /> {{ t("Sambungkan", "Connect") }}</Button>
    </div>
    <p v-if="!hosts.length">
      {{ t("Tambahkan profil SSH untuk membuka file server.", "Add an SSH profile to browse server files.") }}
    </p>
    <div class="grid grid-cols-2 gap-3">
      <section v-for="side in sides" :key="side" class="min-w-0 rounded-xl border bg-card p-3">
        <h2>{{ side === "local" ? t("Komputer ini", "This computer") : "SFTP" }}</h2>
        <div class="flex items-center gap-2 border-b py-2">
          <Button
            size="icon-xs"
            variant="ghost"
            aria-label="Parent directory"
            :disabled="!listings[side]?.parent"
            @click="browse(side, listings[side]?.parent || '')"
            ><ArrowUp
          /></Button>
          <span class="flex-1 truncate font-mono text-xs" :title="listings[side]?.path">{{ listings[side]?.path }}</span>
          <Button size="icon-xs" variant="ghost" aria-label="Refresh" :disabled="side === 'remote' && !listings.remote" @click="browse(side, listings[side]?.path)"
            ><RefreshCw
          /></Button>
        </div>
        <p v-if="errors[side]" role="alert">{{ errors[side] }}</p>
        <p v-else-if="loading[side]" class="flex items-center gap-2">
          <LoaderCircle class="size-4 animate-spin" />{{ side === "remote" ? t("Menyambung ke SFTP…", "Connecting to SFTP…") : t("Memuat…", "Loading…") }}
        </p>
        <p v-else-if="side === 'remote' && !listings.remote" class="py-6 text-center">
          {{ server ? t("Klik Sambungkan untuk membuka file server.", "Click Connect to browse server files.") : t("Pilih server SSH, lalu klik Sambungkan.", "Choose an SSH server, then click Connect.") }}
        </p>
        <div class="max-h-72 overflow-auto">
          <button
            v-for="item in listings[side]?.items"
            :key="item.path"
            class="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-sm hover:bg-accent"
            :class="selected[side] === item.path && 'bg-accent'"
            @click="selected[side] = item.path"
            @dblclick="item.directory && browse(side, item.path)"
            @keydown.enter.prevent="item.directory ? browse(side, item.path) : (selected[side] = item.path)"
          >
            <component :is="item.directory ? Folder : File" class="size-4 shrink-0 text-label" /><span class="truncate">{{
              item.name
            }}</span>
          </button>
        </div>
      </section>
    </div>
    <div class="flex gap-2">
      <Button :disabled="!!busy || !selected.local || !listings.remote" @click="transfer(true)">
        <LoaderCircle v-if="busy === 'upload'" class="animate-spin" /><Upload v-else />{{ t("Unggah ke server", "Upload to server") }}
      </Button>
      <Button variant="outline" :disabled="!!busy || !selected.remote || !listings.local" @click="transfer(false)">
        <LoaderCircle v-if="busy === 'download'" class="animate-spin" /><Download v-else />{{ t("Unduh ke komputer", "Download to computer") }}
      </Button>
    </div>
  </div>
</template>
