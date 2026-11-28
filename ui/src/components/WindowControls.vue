<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Maximize2, Minus, X } from "@lucide/vue";
import { t } from "@/lib/i18n";

// Gaya "traffic light" macOS; ikon muncul saat grup di-hover.
// Tutup = sembunyikan ke tray (ditangani backend); VPN tetap berjalan.
const win = getCurrentWindow();
const btn =
  "grid size-3.5 place-items-center rounded-full text-black/60 shadow-[inset_0_0_0_0.5px_rgb(0_0_0/0.2)] [&>svg]:size-2.5 [&>svg]:stroke-[3] [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100";
</script>

<template>
  <div class="group flex items-center gap-2.5 px-2">
    <button
      type="button"
      :class="btn"
      class="bg-[#ff5f57]"
      :aria-label="t('Tutup ke tray', 'Close to tray')"
      :title="t('Tutup ke tray', 'Close to tray')"
      @click="win.close()"
    >
      <X />
    </button>
    <button type="button" :class="btn" class="bg-[#febc2e]" :aria-label="t('Kecilkan', 'Minimize')" @click="win.minimize()">
      <Minus />
    </button>
    <button type="button" :class="btn" class="bg-[#28c840]" :aria-label="t('Perbesar', 'Maximize')" @click="win.toggleMaximize()">
      <Maximize2 />
    </button>
  </div>
</template>
