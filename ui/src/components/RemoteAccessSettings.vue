<script setup lang="ts">
import { onMounted, onUnmounted, ref, computed } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { QrCode, Copy, ShieldCheck, Power } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { FieldGroup, FieldSeparator } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import AnimatedTabsList from "./AnimatedTabsList.vue";
import RemoteThreadSettings from "./RemoteThreadSettings.vue";
import SettingRow from "./SettingRow.vue";
import TelegramAccessSettings from "./TelegramAccessSettings.vue";
import { Tabs, TabsTrigger, TabsContent } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";
import { remoteSharedIds, remoteWrites } from "@/lib/remoteAccess";

const activeTab = defineModel<"browser" | "telegram">({ default: "browser" });
const origin = ref("");
const status = ref({ enabled: false, paired: false });
const waiting = ref(false);
const error = ref("");
const copied = ref(false);
const pair = ref<{ url: string; qr: string }>();
const qr = computed(() => pair.value ? "data:image/svg+xml;charset=utf-8," + encodeURIComponent(pair.value.qr) : "");
let timer: ReturnType<typeof setInterval>;
let expire: ReturnType<typeof setTimeout>;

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
  <Tabs v-model="activeTab" class="grid min-w-0 gap-6 rounded-[15px] border bg-card p-6">
    <AnimatedTabsList :aria-label="t('Akses HP', 'Phone access')">
      <TabsTrigger value="browser">{{ t("Browser HP", "Phone browser") }}</TabsTrigger>
      <TabsTrigger value="telegram">Telegram</TabsTrigger>
    </AnimatedTabsList>

    <TabsContent value="browser" force-mount class="min-w-0 data-[state=inactive]:hidden">
      <FieldGroup class="gap-6">
        <SettingRow
          v-if="!status.enabled" id="remote-origin"
          :label="t('URL HTTPS Tailscale Serve', 'Tailscale Serve HTTPS URL')"
          :description="t('Hubungkan komputer dan HP ke Tailscale. Jalankan perintah ini di komputer, lalu masukkan URL yang muncul. Jangan gunakan Funnel.', 'Connect both devices to Tailscale. Run this command on your computer, then enter the URL it displays. Do not use Funnel.')"
        >
          <Input id="remote-origin" v-model="origin" placeholder="https://komputer.tailnet.ts.net:8443" type="url" autocomplete="off" spellcheck="false" />
          <code class="mt-2 break-all rounded-md bg-muted px-3 py-2 text-xs">tailscale serve --bg --https=8443 http://127.0.0.1:48731</code>
        </SettingRow>
        <SettingRow v-else id="remote-status" :label="t('Status koneksi', 'Connection status')">
          <output id="remote-status" class="flex items-center gap-2 text-sm">
            <ShieldCheck class="size-4 shrink-0 text-success" />
            {{ status.paired ? t("HP terhubung", "Phone paired") : t("Akses aktif, belum ada HP yang terhubung", "Access is on, no phone paired") }}
          </output>
        </SettingRow>

        <FieldSeparator />
        <RemoteThreadSettings channel="browser" v-model:shared-ids="remoteSharedIds" v-model:writes="remoteWrites" />
        <FieldSeparator />

        <SettingRow
          id="remote-access" :label="t('Akses browser', 'Browser access')"
          :description="t('Buka thread yang dibagikan di browser HP. Terminal, file, dan persetujuan alat agent tidak tersedia di browser.', 'Open shared threads in your phone browser. Terminal, files, and agent tool approvals are unavailable in the browser.')"
        >
          <div class="flex flex-wrap gap-2">
            <Button v-if="!status.enabled" id="remote-access" :disabled="waiting || !origin.trim()" @click="start">
              <Power />{{ t("Aktifkan akses", "Enable access") }}
            </Button>
            <template v-else>
              <Button id="remote-access" class="h-auto whitespace-normal" :disabled="waiting" @click="pairPhone">
                <QrCode />{{ status.paired ? t("Putuskan dan pasangkan ulang", "Disconnect and pair again") : t("Pasangkan HP", "Pair phone") }}
              </Button>
              <Button variant="outline" :disabled="waiting" @click="stop">{{ t("Matikan akses", "Disable access") }}</Button>
            </template>
          </div>
          <p v-if="error" role="alert" class="mt-2 break-words text-sm text-destructive">{{ error }}</p>
        </SettingRow>
        <SettingRow
          v-if="pair" id="remote-copy" :label="t('Pasangkan HP', 'Pair phone')"
          :description="t('Pindai kode QR atau salin tautan ke HP. Tautan hanya bisa digunakan sekali selama 2 menit.', 'Scan the QR code or copy the link to your phone. The link is single-use and expires in two minutes.')"
        >
          <div class="grid w-fit max-w-full justify-items-center gap-2">
            <img :src="qr" width="240" height="240" :alt="t('Kode QR pairing Vanta', 'Vanta pairing QR code')" class="rounded-lg bg-white" />
            <Button id="remote-copy" variant="outline" size="sm" @click="copyLink">
              <Copy />{{ copied ? t("Tersalin", "Copied") : t("Salin tautan pairing", "Copy pairing link") }}
            </Button>
          </div>
        </SettingRow>
      </FieldGroup>
    </TabsContent>
    <TabsContent value="telegram" class="min-w-0">
      <TelegramAccessSettings />
    </TabsContent>
  </Tabs>
</template>
