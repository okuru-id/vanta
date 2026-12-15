<script setup lang="ts">
import { onMounted, onUnmounted, ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Smartphone, QrCode, Copy, ShieldCheck, Power } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useDb } from "@/lib/db";
import TelegramAccessSettings from "./TelegramAccessSettings.vue";
import { Tabs, TabsList, TabsTrigger, TabsContent } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";
import type { AgentThread } from "@/lib/agentThreads";
import { remoteSharedIds, remoteWrites } from "@/lib/remoteAccess";

const activeTab = defineModel<"browser" | "telegram">({ default: "browser" });
const threads = useDb<AgentThread[]>("vanta-agent-threads", []);
const candidates = computed(() => threads.value.filter(x => !x.parentId && x.archivedAt == null));
const origin = ref("");
const status = ref({ enabled: false, paired: false });
const waiting = ref(false);
const error = ref("");
const copied = ref(false);
const pair = ref<{ url: string; qr: string }>();
const qr = computed(() => pair.value ? "data:image/svg+xml;charset=utf-8," + encodeURIComponent(pair.value.qr) : "");
let timer: ReturnType<typeof setInterval>;
let expire: ReturnType<typeof setTimeout>;

function share(id: string, on: boolean) {
  if (!on) remoteSharedIds.value = remoteSharedIds.value.filter(x => x !== id);
  else if (remoteSharedIds.value.length < 30) remoteSharedIds.value = [...new Set([...remoteSharedIds.value, id])];
}
async function refresh() {
  status.value = await invoke<typeof status.value>("remote_status");
  if (status.value.paired || !status.value.enabled) pair.value = undefined;
}
function hidePair() {
  pair.value = undefined;
  copied.value = false;
  clearTimeout(expire);
}
async function run(action: () => Promise<void>) {
  if (waiting.value) return;
  waiting.value = true;
  error.value = "";
  try { await action(); await refresh(); }
  catch (e) { error.value = String(e); }
  finally { waiting.value = false; }
}
function start() { return run(() => invoke<void>("remote_start", { origin: origin.value })); }
function stop() {
  return run(async () => {
    await invoke<void>("remote_stop");
    hidePair();
    remoteWrites.value = false;
    remoteSharedIds.value = [];
  });
}
function pairPhone() {
  return run(async () => {
    hidePair();
    pair.value = await invoke<{ url: string; qr: string }>("remote_pairing");
    expire = setTimeout(hidePair, 120_000);
  });
}
async function copyLink() {
  if (!pair.value) return;
  try { await navigator.clipboard.writeText(pair.value.url); copied.value = true; }
  catch { error.value = t("Gagal menyalin. Pindai kode QR.", "Could not copy. Scan the QR code."); }
}
onMounted(() => {
  void refresh().catch(e => { error.value = String(e); });
  timer = setInterval(() => { if (status.value.enabled && !waiting.value) void refresh().catch(() => {}); }, 2500);
});
onUnmounted(() => { clearInterval(timer); hidePair(); });
</script>

<template>
  <Tabs v-model="activeTab" class="max-w-3xl">
    <TabsList class="w-fit">
      <TabsTrigger value="browser">{{ t("Browser HP", "Phone browser") }}</TabsTrigger>
      <TabsTrigger value="telegram">Telegram</TabsTrigger>
    </TabsList>
    <TabsContent value="browser" force-mount class="data-[state=inactive]:hidden">
  <section class="grid max-w-3xl gap-6 rounded-xl border bg-card p-5" aria-labelledby="remote-title">
    <div class="grid gap-1">
      <h2 id="remote-title" class="flex items-center gap-2 font-semibold"><Smartphone class="size-4" />{{ t("Akses dari HP", "Phone access") }}</h2>
      <p class="text-sm text-muted-foreground">{{ t("Buka thread agent yang kamu bagikan lewat browser HP. Terminal, file, dan izin alat agent tidak tersedia dari sini.", "Open shared agent threads in your phone browser. Terminal, files, and agent tool approvals are not available here.") }}</p>
    </div>
    <Field v-if="!status.enabled">
      <FieldLabel for="remote-origin">{{ t("URL HTTPS Tailscale Serve", "Tailscale Serve HTTPS URL") }}</FieldLabel>
      <Input id="remote-origin" v-model="origin" placeholder="https://komputer.tailnet.ts.net:8443" type="url" autocomplete="off" spellcheck="false" />
      <FieldDescription>{{ t("Hubungkan HP dan komputer ke Tailscale, lalu jalankan perintah ini di komputer. Jangan gunakan Funnel.", "Connect both devices to Tailscale, then run this command on the computer. Do not use Funnel.") }}</FieldDescription>
      <code class="block break-all rounded-md bg-muted px-3 py-2 text-xs">tailscale serve --bg --https=8443 http://127.0.0.1:48731</code>
    </Field>
    <div v-else class="flex items-center gap-2 text-sm"><ShieldCheck class="size-4 text-success" />{{ status.paired ? t("HP terhubung", "Phone paired") : t("Akses aktif, belum ada HP yang terhubung", "Access is on, no phone paired") }}</div>

    <div class="grid gap-2 border-y py-4">
      <h3 class="text-sm font-medium">{{ t("Thread yang dibagikan", "Shared threads") }}</h3>
      <p class="text-xs text-muted-foreground">{{ t("Pilih maksimal 30 thread induk. Riwayat teksnya bisa dibaca HP yang dipasangkan.", "Choose up to 30 parent threads. The paired phone can read their text history.") }}</p>
      <p v-if="!candidates.length" class="text-sm text-muted-foreground">{{ t("Belum ada thread untuk dibagikan.", "No threads to share.") }}</p>
      <div v-else class="grid max-h-52 gap-1 overflow-auto">
        <label v-for="thread in candidates" :key="thread.id" class="flex min-h-9 items-center gap-3 rounded-md px-2 text-sm hover:bg-muted">
          <Checkbox :model-value="remoteSharedIds.includes(thread.id)" :disabled="remoteSharedIds.length >= 30 && !remoteSharedIds.includes(thread.id)" @update:model-value="v => share(thread.id, v === true)" />
          <span class="truncate">{{ thread.title }}</span>
        </label>
      </div>
      <label class="flex min-h-9 items-center gap-3 rounded-md px-2 text-sm hover:bg-muted"><Checkbox v-model="remoteWrites" />{{ t("Izinkan balas, tinjau delegasi, dan hentikan tugas dari HP", "Allow replies, delegation review, and task cancellation from phone") }}</label>
      <p class="text-xs text-muted-foreground">{{ t("Balasan hanya dikirim ke agent yang sudah berjalan dan siap di desktop. Aktifkan opsi ini hanya untuk HP yang kamu kendalikan.", "Replies only go to an already running, ready desktop agent. Enable this only for a phone you control.") }}</p>
    </div>

    <div class="flex flex-wrap gap-2">
      <Button v-if="!status.enabled" :disabled="waiting || !origin.trim()" @click="start"><Power />{{ t("Aktifkan akses", "Enable access") }}</Button>
      <template v-else>
        <Button :disabled="waiting" @click="pairPhone"><QrCode />{{ status.paired ? t("Putuskan dan pasangkan ulang", "Disconnect and pair again") : t("Pasangkan HP", "Pair phone") }}</Button>
        <Button variant="outline" :disabled="waiting" @click="stop">{{ t("Matikan akses", "Disable access") }}</Button>
      </template>
    </div>
    <div v-if="pair" class="grid w-fit justify-items-center gap-2">
      <img :src="qr" width="240" height="240" :alt="t('Kode QR pairing Vanta', 'Vanta pairing QR code')" class="rounded-lg bg-white" />
      <p class="text-xs text-muted-foreground">{{ t("Sekali pakai, berlaku 2 menit.", "Single use, expires after two minutes.") }}</p>
      <Button variant="outline" size="sm" @click="copyLink"><Copy />{{ copied ? t("Tersalin", "Copied") : t("Salin tautan pairing", "Copy pairing link") }}</Button>
    </div>
    <p v-if="error" role="alert" class="text-sm text-destructive">{{ error }}</p>
  </section>
    </TabsContent>
    <TabsContent value="telegram"><TelegramAccessSettings /></TabsContent>
  </Tabs>
</template>
