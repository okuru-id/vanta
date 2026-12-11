<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Bot, Power, ShieldCheck } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import type { AgentThread } from "@/lib/agentThreads";
import { telegramSharedIds, telegramWrites } from "@/lib/remoteAccess";

type Status = { enabled: boolean; username: string | null; error: string | null };
const status = ref<Status>({ enabled: false, username: null, error: null });
const token = ref("");
const owner = useDb("vanta-telegram-owner-id", "");
const ownerInput = ref(owner.value);
const busy = ref(false);
const error = ref("");
const threads = useDb<AgentThread[]>("vanta-agent-threads", []);
const candidates = computed(() => threads.value.filter(thread => !thread.parentId && thread.archivedAt == null));
let timer: ReturnType<typeof setInterval>;

function share(id: string, checked: boolean) {
  if (!checked) telegramSharedIds.value = telegramSharedIds.value.filter(other => other !== id);
  else if (telegramSharedIds.value.length < 30) telegramSharedIds.value = [...new Set([...telegramSharedIds.value, id])];
}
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
    telegramSharedIds.value = [];
    telegramWrites.value = false;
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
  <section class="grid gap-5 rounded-xl border bg-card p-5" aria-labelledby="telegram-access-title">
    <div class="grid gap-1">
      <h2 id="telegram-access-title" class="flex items-center gap-2 font-semibold"><Bot class="size-4" /> {{ t("Akses lewat bot Telegram", "Access via Telegram bot") }}</h2>
      <p class="text-sm text-muted-foreground">{{ t("Atur bot langsung di Vanta. Tidak ada pairing, QR, webhook, atau port masuk.", "Configure your bot in Vanta. No pairing, QR code, webhook, or inbound port.") }}</p>
    </div>

    <form v-if="!status.enabled" id="telegram-config" class="grid gap-4" @submit.prevent="start">
      <Field>
        <FieldLabel for="telegram-token">{{ t("Token bot Telegram", "Telegram bot token") }}</FieldLabel>
        <Input id="telegram-token" v-model="token" type="password" autocomplete="off" spellcheck="false" required :disabled="busy" maxlength="110" />
        <FieldDescription>{{ t("Gunakan token bot khusus dari @BotFather. Token hanya berada di memori selama bot aktif.", "Use a dedicated token from @BotFather. The token is only held in memory while the bot is running.") }}</FieldDescription>
      </Field>
      <Field>
        <FieldLabel for="telegram-owner">Telegram User ID</FieldLabel>
        <Input id="telegram-owner" v-model="ownerInput" inputmode="numeric" autocomplete="off" placeholder="123456789" maxlength="16" required :disabled="busy" />
        <FieldDescription>{{ t("Masukkan ID angka milik akunmu, bukan @username. Bot hanya melayani chat privat dari ID ini.", "Enter your numeric account ID, not your @username. The bot only handles private chats from this ID.") }}</FieldDescription>
      </Field>
    </form>
    <div v-else class="grid gap-1 text-sm">
      <p class="flex items-center gap-2"><ShieldCheck class="size-4" /> {{ t("Bot aktif:", "Bot active:") }} @{{ status.username }}</p>
      <p class="text-muted-foreground">{{ t("Buka chat privat bot di Telegram, lalu kirim /threads.", "Open the bot's private chat in Telegram and send /threads.") }}</p>
    </div>

    <div class="grid gap-2 border-y py-4">
      <h3 class="text-sm font-medium">{{ t("Thread yang dibagikan ke Telegram", "Threads shared to Telegram") }}</h3>
      <p class="text-xs text-muted-foreground">{{ t("Terpisah dari akses browser. Pesan yang diminta lewat bot diproses oleh Telegram. Jangan bagikan thread sensitif.", "Separate from browser access. Messages requested through the bot are processed by Telegram. Do not share sensitive threads.") }}</p>
      <p v-if="!candidates.length" class="text-sm text-muted-foreground">{{ t("Belum ada thread untuk dibagikan.", "No threads to share.") }}</p>
      <div v-else class="grid max-h-48 gap-1 overflow-auto">
        <label v-for="thread in candidates" :key="thread.id" class="flex min-h-9 items-center gap-3 rounded-md px-2 text-sm hover:bg-muted">
          <Checkbox :model-value="telegramSharedIds.includes(thread.id)" :disabled="telegramSharedIds.length >= 30 && !telegramSharedIds.includes(thread.id)" @update:model-value="v => share(thread.id, v === true)" />
          <span class="truncate">{{ thread.title }}</span>
        </label>
      </div>
      <label class="flex min-h-9 items-center gap-3 rounded-md px-2 text-sm hover:bg-muted"><Checkbox v-model="telegramWrites" />{{ t("Izinkan balas, tinjau delegasi, dan hentikan tugas", "Allow replies, delegation review, and task cancellation") }}</label>
    </div>

    <div class="flex gap-2">
      <Button v-if="!status.enabled" type="submit" form="telegram-config" :disabled="busy || !token.trim() || !ownerInput.trim()"><Power />{{ busy ? t("Menghubungkan…", "Connecting…") : t("Aktifkan bot", "Enable bot") }}</Button>
      <Button v-else variant="outline" :disabled="busy" @click="stop">{{ t("Matikan bot", "Disable bot") }}</Button>
    </div>
    <p v-if="error || status.error" role="alert" class="text-sm text-destructive">{{ error || status.error }}</p>
  </section>
</template>
