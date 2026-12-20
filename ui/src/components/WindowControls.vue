<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

// Gaya "traffic light" macOS di semua OS; ikon muncul saat grup di-hover.
// Urutan macOS: tutup, kecilkan, perbesar. Linux dan Windows: kecilkan, perbesar, tutup.
const props = defineProps<{ mac: boolean; closeLabel?: string }>();
const win = getCurrentWindow();

const buttons = computed(() => {
  // Tutup = sembunyikan ke tray (ditangani backend); VPN tetap berjalan.
  const close = { path: "M5 5L11 11M11 5L5 11", label: props.closeLabel ?? t("Tutup ke tray", "Close to tray"), color: "#ff5f57", run: () => win.close() };
  const others = [
    { path: "M4 8h8", label: t("Kecilkan", "Minimize"), color: "#febc2e", run: () => win.minimize() },
    { path: "M8 4H12V8M4 8V12H8M5 11L11 5", label: t("Perbesar", "Maximize"), color: "#28c840", run: () => win.toggleMaximize() },
  ];
  return props.mac ? [close, ...others] : [...others, close];
});
</script>

<template>
  <div
    data-window-controls
    class="pointer-events-auto group flex shrink-0 items-center gap-0.5 px-[3px]"
    @pointerdown.stop
  >
    <AppTooltip v-for="b in buttons" :key="b.label" :text="b.label">
      <Button
        type="button"
        variant="ghost"
        size="icon"
        class="size-7 rounded-full p-0 hover:bg-current/5 focus-visible:ring-[1.5px] dark:hover:bg-current/5"
        :aria-label="b.label"
        @mousedown.prevent
        @click="b.run"
      >
        <svg class="size-4" width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="8" cy="8" r="7.5" :fill="b.color" stroke="black" stroke-opacity=".22" />
          <path :d="b.path" fill="none" stroke="#26221f" stroke-width="1.5" stroke-linejoin="round"
            transform="translate(8 8) scale(0.75) translate(-8 -8)"
            class="opacity-0 group-hover:opacity-100 group-focus-within:opacity-100" />
        </svg>
      </Button>
    </AppTooltip>
  </div>
</template>
