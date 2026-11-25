<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "@lucide/vue";
import { t } from "@/lib/i18n";

// Tutup = sembunyikan ke tray (ditangani backend); VPN tetap berjalan.
const win = getCurrentWindow();
const btn = "grid h-8 w-10 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground";
</script>

<template>
  <div class="flex items-center gap-0.5">
    <button type="button" :class="btn" :aria-label="t('Kecilkan', 'Minimize')" @click="win.minimize()">
      <Minus class="size-4" />
    </button>
    <button type="button" :class="btn" :aria-label="t('Perbesar', 'Maximize')" @click="win.toggleMaximize()">
      <Square class="size-3.5" />
    </button>
    <button
      type="button"
      :class="btn"
      class="hover:bg-destructive hover:text-white"
      :aria-label="t('Tutup ke tray', 'Close to tray')"
      :title="t('Tutup ke tray', 'Close to tray')"
      @click="win.close()"
    >
      <X class="size-4" />
    </button>
  </div>
</template>
