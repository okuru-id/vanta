<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { ChevronLeft, ChevronRight } from "@lucide/vue";
import { t } from "@/lib/i18n";

// Tab dalam satu baris. Bila tidak muat, geser dengan tombol < >, roda mouse, atau touchpad.
const props = defineProps<{
  /** Kunci tab yang aktif. Elemen tabnya ditandai `data-active="true"`. */
  active: number;
}>();

const strip = ref<HTMLElement | null>(null);
const list = ref<HTMLElement | null>(null);
/** Masih ada tab yang tersembunyi di kiri atau kanan. */
const left = ref(false);
const right = ref(false);

function update() {
  const el = strip.value;
  if (!el) return;
  // Selisih 1: posisi scroll bisa pecahan piksel.
  left.value = el.scrollLeft > 1;
  right.value = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
}

function scroll(dir: number) {
  strip.value?.scrollBy({ left: dir * strip.value.clientWidth * 0.8, behavior: "smooth" });
}

function onWheel(e: WheelEvent) {
  if (!e.deltaX) strip.value!.scrollLeft += e.deltaY;
}

function reveal() {
  list.value?.querySelector('[data-active="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

const observer = new ResizeObserver((entries) => {
  // Lebar baris berubah, mis. karena tombol < > muncul: jangan sampai menutupi tab yang aktif.
  if (entries.some((e) => e.target === strip.value)) reveal();
  update();
});
onMounted(() => {
  observer.observe(strip.value!);
  observer.observe(list.value!);
});
onUnmounted(() => observer.disconnect());
watch(() => props.active, () => nextTick(reveal));

const button =
  "grid size-6 shrink-0 place-items-center rounded-md border text-muted-foreground transition-colors hover:bg-accent/60 hover:text-foreground disabled:opacity-40 disabled:hover:bg-transparent disabled:hover:text-muted-foreground";
</script>

<template>
  <!-- mousedown.prevent: fokus tetap di terminal. -->
  <div class="flex min-w-0 gap-1" @mousedown.prevent>
    <AppTooltip v-if="left || right" :text="t('Geser tab ke kiri', 'Scroll tabs left')">
      <button
        type="button"
        :class="button"
        :disabled="!left"
        :aria-label="t('Geser tab ke kiri', 'Scroll tabs left')"
        @click="scroll(-1)"
      >
        <ChevronLeft class="size-3" />
      </button>
    </AppTooltip>
    <div
      ref="strip"
      class="min-w-0 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
      @scroll.passive="update"
      @wheel.passive="onWheel"
    >
      <div ref="list" class="flex w-max gap-1"><slot /></div>
    </div>
    <AppTooltip v-if="left || right" :text="t('Geser tab ke kanan', 'Scroll tabs right')">
      <button
        type="button"
        :class="button"
        :disabled="!right"
        :aria-label="t('Geser tab ke kanan', 'Scroll tabs right')"
        @click="scroll(1)"
      >
        <ChevronRight class="size-3" />
      </button>
    </AppTooltip>
  </div>
</template>
