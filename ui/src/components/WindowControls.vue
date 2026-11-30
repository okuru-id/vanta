<script setup lang="ts">
import { computed } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Maximize2, Minus, X } from "@lucide/vue";
import { t } from "@/lib/i18n";

// Gaya "traffic light" macOS di semua OS; ikon muncul saat grup di-hover.
// Urutan macOS: tutup, kecilkan, perbesar. Linux dan Windows: kecilkan, perbesar, tutup.
const props = defineProps<{ mac: boolean }>();
const win = getCurrentWindow();

const buttons = computed(() => {
  // Tutup = sembunyikan ke tray (ditangani backend); VPN tetap berjalan.
  const close = { icon: X, label: t("Tutup ke tray", "Close to tray"), color: "bg-[#ff5f57]", run: () => win.close() };
  const others = [
    { icon: Minus, label: t("Kecilkan", "Minimize"), color: "bg-[#febc2e]", run: () => win.minimize() },
    { icon: Maximize2, label: t("Perbesar", "Maximize"), color: "bg-[#28c840]", run: () => win.toggleMaximize() },
  ];
  return props.mac ? [close, ...others] : [...others, close];
});
</script>

<template>
  <div class="group flex shrink-0 items-center gap-2.5 px-2">
    <button
      v-for="b in buttons"
      :key="b.label"
      type="button"
      class="grid size-3.5 place-items-center rounded-full text-black/60 shadow-[inset_0_0_0_0.5px_rgb(0_0_0/0.2)] [&>svg]:size-2.5 [&>svg]:stroke-[3] [&>svg]:opacity-0 group-hover:[&>svg]:opacity-100"
      :class="b.color"
      :aria-label="b.label"
      :title="b.label"
      @click="b.run"
    >
      <component :is="b.icon" />
    </button>
  </div>
</template>
