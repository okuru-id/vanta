<script setup lang="ts">
import { computed } from "vue";
import SettingRow from "./SettingRow.vue";
import SwitchField from "./SwitchField.vue";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import type { AgentThread } from "@/lib/agentThreads";

const props = defineProps<{ channel: "browser" | "telegram"; allThreads?: boolean }>();
const sharedIds = defineModel<string[]>("sharedIds", { required: true });
const writes = defineModel<boolean>("writes", { required: true });
const threads = useDb<AgentThread[]>("vanta-agent-threads", []);
const candidates = computed(() => threads.value.filter(thread => !thread.parentId && thread.archivedAt == null));
const limit = 30;
const atLimit = computed(() => props.channel === "browser" && sharedIds.value.length >= limit);

function share(id: string, checked: boolean) {
  if (!checked) sharedIds.value = sharedIds.value.filter(other => other !== id);
  else if (!atLimit.value && !sharedIds.value.includes(id)) sharedIds.value = [...sharedIds.value, id];
}
</script>

<template>
  <SettingRow
    v-if="!allThreads"
    :id="`${channel}-threads`"
    :label="t('Thread yang dibagikan', 'Shared threads')"
    :description="channel === 'telegram'
      ? t('Pilihan ini terpisah dari Browser HP. Telegram memproses pesan yang diminta lewat bot. Jangan bagikan thread sensitif.', 'This selection is separate from Phone browser. Telegram processes messages requested through the bot. Avoid sharing sensitive threads.')
      : t('HP yang dipasangkan dapat membaca riwayat teks thread induk yang Anda pilih.', 'The paired phone can read the text history of the parent threads you select.')"
  >
    <output :id="`${channel}-threads`" class="text-xs text-muted-foreground">
      {{ candidates.length
        ? channel === "telegram"
          ? t(`${sharedIds.length} dipilih`, `${sharedIds.length} selected`)
          : t(`${sharedIds.length} dipilih · Maksimal ${limit} thread`, `${sharedIds.length} selected · Up to ${limit} threads`)
        : t("Belum ada thread untuk dibagikan.", "No threads to share.") }}
    </output>
    <div v-if="candidates.length" class="mt-2 grid max-h-48 grid-cols-1 gap-1 overflow-auto rounded-md border p-1">
      <Label
        v-for="thread in candidates" :key="thread.id" :for="`${channel}-thread-${thread.id}`"
        class="min-h-9 min-w-0 rounded-sm px-2 font-normal hover:bg-muted has-disabled:opacity-50"
      >
        <Checkbox
          :id="`${channel}-thread-${thread.id}`"
          :model-value="sharedIds.includes(thread.id)"
          :disabled="atLimit && !sharedIds.includes(thread.id)"
          @update:model-value="v => share(thread.id, v === true)"
        />
        <span class="truncate leading-normal" :title="thread.title">{{ thread.title }}</span>
      </Label>
    </div>
  </SettingRow>
  <SwitchField
    :id="`${channel}-writes`" v-model="writes"
    :label="t('Izinkan tindakan jarak jauh', 'Allow remote actions')"
    :description="channel === 'telegram'
      ? t('Izinkan chat langsung, memulai sesi Agent, meninjau delegasi, dan menghentikan tugas. Jawaban Agent dikirim kembali ke Telegram.', 'Allow direct chat, starting agent sessions, delegation review, and task cancellation. Agent replies are sent back to Telegram.')
      : t('Izinkan HP membalas pesan, meninjau delegasi, dan menghentikan tugas. Balasan hanya dikirim ke agent yang siap di desktop. Aktifkan hanya untuk HP yang Anda kendalikan.', 'Allow replies, delegation review, and task cancellation from your phone. Replies only go to a ready desktop agent. Enable this only for a phone you control.')"
  />
</template>
