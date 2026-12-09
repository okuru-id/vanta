<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, ref } from "vue";
import { ChevronDown, ChevronUp, X } from "@lucide/vue";
import { toast } from "vue-sonner";
import { t } from "@/lib/i18n";
import { termConfig } from "@/lib/terminal";
import { vimKeys } from "@/lib/vim";

const all = ref(false);
const keys = computed(vimKeys);

function hide() {
  termConfig.vimHelp = false;
  toast.info(t("Bantuan Vim dimatikan", "Vim help turned off"), {
    description: t("Nyalakan lagi di Pengaturan terminal.", "Turn it back on in Terminal settings."),
  });
}

const button = "grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground";
</script>

<template>
  <!-- mousedown.prevent: fokus tetap di terminal. -->
  <div
    role="note"
    :aria-label="t('Bantuan Vim', 'Vim help')"
    class="mt-2 flex shrink-0 gap-2 rounded-md border bg-card px-2 py-1 text-xs text-card-foreground"
    @mousedown.prevent
  >
    <div class="min-w-0 flex-1">
      <p v-if="all" class="pb-1 text-muted-foreground">
        {{ t("Tekan Esc dulu, baru ketik perintahnya. Perintah yang diawali : atau / dijalankan dengan Enter.", "Press Esc first, then type the command. Press Enter to run commands that start with : or /.") }}
      </p>
      <!-- Ringkas: tinggi satu baris, sisanya tersembunyi. -->
      <ul class="flex flex-wrap gap-x-4 overflow-hidden" :class="all ? 'max-h-36 overflow-y-auto' : 'h-6'">
        <li v-for="[key, label] in keys" :key="key" class="flex h-6 max-w-full items-center gap-1.5">
          <kbd class="shrink-0 rounded border bg-secondary px-1.5 font-mono">{{ key }}</kbd>
          <AppTooltip :text="label"><span class="truncate text-muted-foreground">{{ label }}</span></AppTooltip>
        </li>
      </ul>
    </div>
    <AppTooltip :text="all ? t('Ringkas', 'Show less') : t('Tampilkan semua', 'Show all')">
      <button
        type="button"
        :class="button"
        :aria-expanded="all"
        :aria-label="all ? t('Ringkas bantuan Vim', 'Show less Vim help') : t('Semua bantuan Vim', 'Show all Vim help')"
        @click="all = !all"
      >
        <component :is="all ? ChevronDown : ChevronUp" class="size-3.5" />
      </button>
    </AppTooltip>
    <AppTooltip :text="t('Matikan bantuan Vim', 'Turn off Vim help')">
      <button
        type="button"
        :class="button"
        :aria-label="t('Matikan bantuan Vim', 'Turn off Vim help')"
        @click="hide"
      >
        <X class="size-3.5" />
      </button>
    </AppTooltip>
  </div>
</template>
