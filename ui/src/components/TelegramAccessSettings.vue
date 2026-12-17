<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Power, ShieldCheck } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import RemoteThreadSettings from "./RemoteThreadSettings.vue";
import SettingRow from "./SettingRow.vue";
import { FieldGroup, FieldSeparator } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import SwitchField from "./SwitchField.vue";
import {
  clearTelegramAccess, telegramAllThreads, telegramProfile, telegramProfileId, telegramProfiles, telegramSharedIds, telegramWrites,
} from "@/lib/remoteAccess";

const agentChoice = computed({
  get: () => telegramProfileId.value === null ? "disabled" : telegramProfile.value?.id || "choose",
  set: (value: string) => {
    telegramProfileId.value = value === "disabled" ? null : value === "choose" ? "" : value;
  },
});

type Status = { enabled: boolean; username: string | null; error: string | null };
const status = ref<Status>({ enabled: false, username: null, error: null });
const token = ref("");
const owner = useDb("vanta-telegram-owner-id", "");
const ownerInput = ref(owner.value);
const busy = ref(false);
const error = ref("");
let timer: ReturnType<typeof setInterval>;

async function refresh() {
  status.value = await invoke<Status>("telegram_status");
}
async function start() {
  if (busy.value || !token.value.trim() || !ownerInput.value.trim()) return;
  busy.value = true;
  error.value = "";
  try {
    await invoke("telegram_start", { token: token.value.trim(), owner: ownerInput.value.trim() });
    owner.value = ownerInput.value.trim();
    token.value = "";
    await refresh();
  } catch (e) {
    error.value = String(e);
  } finally { busy.value = false; }
}
async function stop() {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await invoke("telegram_stop");
    clearTelegramAccess();
    await refresh();
  } catch (e) {
    error.value = String(e);
  } finally { busy.value = false; }
}
onMounted(() => {
  void refresh().catch(e => { error.value = String(e); });
  timer = setInterval(() => {
    if (status.value.enabled && !busy.value && !document.hidden) void refresh().catch(() => {});
  }, 3500);
});
onUnmounted(() => { clearInterval(timer); token.value = ""; });
</script>

<template>
  <FieldGroup class="gap-6">
    <form v-if="!status.enabled" id="telegram-config" class="grid gap-6" @submit.prevent="start">
      <SettingRow
        id="telegram-token" :label="t('Token bot Telegram', 'Telegram bot token')"
        :description="t('Gunakan token bot khusus dari @BotFather. Token hanya berada di memori selama bot aktif.', 'Use a dedicated token from @BotFather. The token is only held in memory while the bot is running.')"
      >
        <Input id="telegram-token" v-model="token" type="password" autocomplete="off" spellcheck="false" required :disabled="busy" maxlength="110" />
      </SettingRow>
      <SettingRow
        id="telegram-owner" :label="t('ID pengguna Telegram', 'Telegram user ID')"
        :description="t('Masukkan ID numerik akun Anda. Bot hanya merespons chat pribadi dari ID ini.', 'Enter your numeric account ID. The bot only responds to private chats from this ID.')"
      >
        <Input id="telegram-owner" v-model="ownerInput" inputmode="numeric" autocomplete="off" placeholder="123456789" maxlength="16" required :disabled="busy" />
      </SettingRow>
    </form>
    <SettingRow
      v-else id="telegram-status" :label="t('Status bot', 'Bot status')"
      :description="t('Buka chat pribadi dengan bot di Telegram, lalu kirim /threads.', 'Open a private chat with the bot in Telegram and send /threads.')"
    >
      <output id="telegram-status" class="flex items-center gap-2 text-sm">
        <ShieldCheck class="size-4 shrink-0 text-success" />
        <span class="break-all">@{{ status.username }} · {{ t("Aktif", "Active") }}</span>
      </output>
    </SettingRow>

    <FieldSeparator />
    <SwitchField
      id="telegram-all-threads" v-model="telegramAllThreads"
      :label="t('Bagikan semua thread induk', 'Share all parent threads')"
      :description="t('Termasuk thread baru dan yang dipulihkan dari arsip. Telegram dapat membaca riwayatnya. Thread worker dan arsip tetap dikecualikan.', 'Includes new and restored threads. Telegram can read their history. Workers and archived threads stay excluded.')"
    />
    <RemoteThreadSettings channel="telegram" :all-threads="telegramAllThreads" v-model:shared-ids="telegramSharedIds" v-model:writes="telegramWrites" />
    <SettingRow
      v-if="telegramWrites" id="telegram-agent" :label="t('Agent untuk thread baru', 'Agent for new threads')"
      :description="t('Pilih Agent di sini atau lewat /agent di Telegram. Perintah /new memakai folder bawaan profil dan membagikan thread baru ke Telegram.', 'Choose an agent here or with /agent in Telegram. The /new command uses its default folder and shares the new thread with Telegram.')"
    >
      <Select v-model="agentChoice">
        <SelectTrigger id="telegram-agent" class="w-full"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="choose">{{ t("Pilih lewat /agent", "Choose with /agent") }}</SelectItem>
          <SelectItem value="disabled">{{ t("Nonaktifkan /agent dan /new", "Disable /agent and /new") }}</SelectItem>
          <SelectItem v-for="profile in telegramProfiles" :key="profile.id" :value="profile.id">{{ profile.name }}</SelectItem>
        </SelectContent>
      </Select>
      <p v-if="telegramProfile" class="mt-2 break-all font-mono text-xs text-muted-foreground">{{ telegramProfile.cwd || "~" }}</p>
    </SettingRow>
    <FieldSeparator />

    <SettingRow
      id="telegram-access" :label="t('Bot Telegram', 'Telegram bot')"
      :description="t('Gunakan /threads lalu /use 1 untuk melanjutkan chat. Untuk thread baru, pilih Agent lewat /agent lalu kirim /new.', 'Use /threads and /use 1 to resume a chat. For a new thread, choose an agent with /agent and send /new.')"
    >
      <Button v-if="!status.enabled" id="telegram-access" type="submit" form="telegram-config" class="justify-self-start" :disabled="busy || !token.trim() || !ownerInput.trim()">
        <Power />{{ busy ? t("Menghubungkan…", "Connecting…") : t("Aktifkan bot", "Enable bot") }}
      </Button>
      <Button v-else id="telegram-access" variant="outline" class="justify-self-start" :disabled="busy" @click="stop">
        {{ t("Matikan bot", "Disable bot") }}
      </Button>
      <p v-if="error || status.error" role="alert" class="mt-2 break-words text-sm text-destructive">{{ error || status.error }}</p>
    </SettingRow>
  </FieldGroup>
</template>
