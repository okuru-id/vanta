<script setup lang="ts">
import { computed, ref, shallowRef } from "vue";
import { useElementSize } from "@vueuse/core";
import { ArrowLeft, MousePointerClick, RotateCcw, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Separator } from "@/components/ui/separator";
import { t } from "@/lib/i18n";
import type { Interaction, Layer } from "@/lib/studio";
import { follow, goBack, startPlayback, type Playback, type PrototypeGraph } from "@/lib/studioPrototype";
import StudioScreen from "./StudioScreen.vue";

const props = defineProps<{ graph: PrototypeGraph; layers: Layer[]; start: string; page: string }>();
const emit = defineEmits<{ close: [] }>();
const stage = ref<HTMLElement>();
const { width, height } = useElementSize(stage);
const hints = ref(false);
const state = shallowRef(startPlayback(props.start));
const screen = computed(() => props.graph.screens.get(state.value.screen)!);
const overlay = computed(() => state.value.overlay && props.graph.screens.get(state.value.overlay.target));
const canBack = computed(() => !!overlay.value || state.value.history.length > 0);
const scale = computed(() => Math.min(1, width.value / screen.value.width, height.value / screen.value.height));
const modalScale = computed(() => overlay.value ? scale.value * Math.min(1,
  screen.value.width / overlay.value.width, screen.value.height / overlay.value.height) : 1);
const animation = computed(() => {
  const { transition, duration } = state.value.motion;
  return {
    '--duration': (transition === "instant" ? 0 : duration) + "ms",
    '--slide-x': transition === "left" ? "100%" : transition === "right" ? "-100%" : "0%",
    '--slide-y': transition === "up" ? "100%" : transition === "down" ? "-100%" : "0%",
  };
});

function display(next: Playback) {
  stage.value?.focus({ preventScroll: true });
  state.value = next;
}
function activate(link: Interaction) { display(follow(state.value, link)); }
function back() { display(goBack(state.value)); }
function restart() { display(startPlayback(props.start)); }
function leaving(element: Element) { element.setAttribute("inert", ""); }
function keydown(event: KeyboardEvent) {
  if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) return;
  const key = event.key.toLowerCase();
  if (key === "arrowleft" || key === "backspace") back();
  else if (key === "r") restart();
  else if (key === "h") hints.value = !hints.value;
  else return;
  event.preventDefault();
  event.stopPropagation();
}
function escape(event: KeyboardEvent) {
  if (!overlay.value) return;
  event.preventDefault();
  back();
}
</script>

<template>
  <Dialog :open="true" @update:open="!$event && emit('close')">
    <DialogContent :show-close-button="false" data-presentation
      class="flex h-[calc(100dvh-var(--app-header-height))] max-h-none w-screen max-w-none flex-col gap-0 overflow-hidden rounded-none! border-0 p-0 motion-reduce:animate-none! sm:max-w-none"
      @keydown="keydown" @escape-key-down="escape" @open-auto-focus.prevent="stage?.focus()">
      <div class="flex h-12 shrink-0 items-center gap-1 border-b px-2 sm:gap-2 sm:px-4">
        <Button variant="ghost" size="icon-sm" :disabled="!canBack" :aria-label="t('Kembali', 'Back')"
          :title="t('Kembali', 'Back') + ' (←)'" aria-keyshortcuts="ArrowLeft" @click="back"><ArrowLeft /></Button>
        <Button variant="ghost" size="icon-sm" :aria-label="t('Mulai ulang', 'Restart')" :title="t('Mulai ulang', 'Restart') + ' (R)'"
          aria-keyshortcuts="R" @click="restart"><RotateCcw /></Button>
        <DialogTitle class="min-w-0 flex-1 truncate px-1 text-center text-sm" aria-live="polite">
          <span class="hidden font-normal text-muted-foreground sm:inline">{{ page }} / </span>
          {{ screen.name }}<template v-if="overlay"> · {{ overlay.name }}</template>
        </DialogTitle>
        <DialogDescription class="sr-only">
          {{ t("Klik area interaktif. Tekan H untuk menandainya dan Esc untuk menutup overlay atau keluar.", "Click a hotspot. Press H to highlight hotspots and Esc to close an overlay or exit.") }}
        </DialogDescription>
        <Button variant="ghost" size="sm" :aria-pressed="hints" :aria-label="t('Area klik', 'Hotspots')" :class="{ 'bg-accent text-accent-foreground': hints }"
          :title="t('Area klik', 'Hotspots') + ' (H)'" aria-keyshortcuts="H" @click="hints = !hints">
          <MousePointerClick /><span class="hidden sm:inline">{{ t("Area klik", "Hotspots") }}</span>
        </Button>
        <Separator orientation="vertical" class="mx-1 data-[orientation=vertical]:h-5" />
        <Button variant="ghost" size="icon-sm" :aria-label="t('Keluar dari presentasi', 'Exit presentation')"
          :title="t('Keluar dari presentasi', 'Exit presentation') + ' (Esc)'" @click="emit('close')"><X /></Button>
      </div>
      <div class="flex min-h-0 flex-1 bg-muted/60 p-3 sm:p-6">
        <div ref="stage" tabindex="-1" class="flex min-h-0 min-w-0 flex-1 items-center justify-center outline-none select-none">
          <div v-if="scale" class="relative overflow-hidden shadow-2xl"
            :style="{ ...animation, width: screen.width * scale + 'px', height: screen.height * scale + 'px', borderRadius: screen.radius * scale + 'px' }">
            <Transition name="screen" @before-leave="leaving">
              <div :key="screen.id" class="absolute inset-0" :inert="!!overlay">
                <StudioScreen :layers="layers" :frame="screen" :graph="graph" :scale="scale" :hints="hints && !overlay"
                  :can-back="canBack" @activate="activate" />
              </div>
            </Transition>
            <Transition name="shade" @before-leave="leaving">
              <Button v-if="overlay" variant="ghost" class="absolute inset-0 size-full rounded-none bg-black/45 hover:bg-black/45 dark:hover:bg-black/45"
                :aria-label="t('Tutup latar overlay', 'Dismiss overlay')" @click="back" />
            </Transition>
            <Transition name="screen" @before-leave="leaving">
              <div v-if="overlay" :key="overlay.id" class="pointer-events-none absolute inset-0 flex justify-center"
                :class="state.overlay?.position === 'bottom' ? 'items-end' : state.overlay?.position === 'top' ? 'items-start' : 'items-center'">
                <StudioScreen overlay class="pointer-events-auto" :layers="layers" :frame="overlay" :graph="graph" :scale="modalScale"
                  :hints="hints" :can-back="canBack" @activate="activate" />
              </div>
            </Transition>
          </div>
        </div>
      </div>
    </DialogContent>
  </Dialog>
</template>

<style scoped>
[data-presentation] [data-slot="dialog-title"] { padding-right: 0; font-size: .9375rem; }
@media (prefers-reduced-motion: reduce) {
  [data-presentation] * { transition: none; }
}
@media (prefers-reduced-motion: no-preference) {
  .screen-enter-active, .screen-leave-active, .shade-enter-active, .shade-leave-active {
    transition: transform var(--duration) cubic-bezier(.2, .7, .2, 1), opacity var(--duration) ease;
  }
  .screen-enter-from { transform: translate(var(--slide-x), var(--slide-y)); opacity: 0; }
  .screen-leave-to { transform: translate(calc(-1 * var(--slide-x)), calc(-1 * var(--slide-y))); opacity: 0; }
  .shade-enter-from, .shade-leave-to { opacity: 0; }
}
</style>
