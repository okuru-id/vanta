<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { useEventListener, useTimeoutFn } from "@vueuse/core";
import { Check, EyeOff, RotateCcw, Settings2 } from "@lucide/vue";
import { toast } from "vue-sonner";
import AppTooltip from "@/components/AppTooltip.vue";
import CodexPetSprite from "@/components/CodexPetSprite.vue";
import ContextActions from "@/components/ContextActions.vue";
import vantaCatSheet from "@/assets/vanta-cat.webp";
import vantaRobotCatSheet from "@/assets/vanta-robot-cat.webp";
import type { MenuEntry } from "@/lib/context-menu";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { locked } from "@/lib/master";
import {
  PET_SIZES,
  PET_SPEEDS,
  onPetSignal,
  petSheet,
  type CodexPose,
  type PetSize,
  type PetSpeed,
} from "@/lib/pets";

const props = defineProps<{
  busy: boolean;
  waiting: boolean;
  robot: boolean;
  processing: boolean;
  browserRightInset: number;
  footerHeight: number;
  studioShown: boolean;
}>();
const emit = defineEmits<{ openSettings: [] }>();

const petShown = useDb("vanta-pet", false);
const petSize = useDb<PetSize>("vanta-pet-size", "medium");
const petNap = useDb<number>("vanta-pet-nap", 60);
const petAnimate = useDb("vanta-pet-animate", true);
const petSpeed = useDb<PetSpeed>("vanta-pet-speed", 1);
const petSkin = useDb<string>("vanta-pet-skin", "");
const petPosition = useDb<{ x: number; y: number } | null>("vanta-pet-position", null);

const petRate = computed(() => PET_SPEEDS.includes(petSpeed.value) ? petSpeed.value : 1);
const petSheetUrl = ref("");
watch(petSkin, (id) => {
  if (!id) return void (petSheetUrl.value = "");
  petSheet(id).then((url) => { if (petSkin.value === id) petSheetUrl.value = url; }).catch((e) => {
    console.warn("pet", e);
    if (petSkin.value === id) petSheetUrl.value = "";
  });
}, { immediate: true });

const petWave = useTimeoutFn(() => {}, () => 1600 / petRate.value, { immediate: false });
const petJump = useTimeoutFn(() => {}, () => 600 / petRate.value, { immediate: false });
const petFailure = useTimeoutFn(() => {}, () => 1800 / petRate.value, { immediate: false });
const petReview = useTimeoutFn(() => {}, () => 1800 / petRate.value, { immediate: false });
const editAction = ref<"typing" | "deleting">("typing");
const editPulse = useTimeoutFn(() => {}, 650, { immediate: false });
const logPulse = useTimeoutFn(() => {}, 1500, { immediate: false });
const napDelay = useTimeoutFn(() => {}, () => Math.max(1, petNap.value) * 1000, { immediate: false });

const petActivity = computed(() => {
  if (editPulse.isPending.value) return editAction.value;
  return props.processing || logPulse.isPending.value ? "processing" : "idle";
});

function resetPetStandby() {
  if (petActivity.value === "idle") napDelay.start();
  else napDelay.stop();
}

watch([petActivity, petNap], resetPetStandby, { immediate: true });
watch(() => props.busy, (busy) => {
  if (busy) petReview.stop();
  else {
    resetPetStandby();
    petReview.start();
  }
});

const stopSignals = onPetSignal((signal) => {
  if (signal === "log") {
    logPulse.start();
  } else {
    resetPetStandby();
    petFailure.start();
  }
});
onUnmounted(stopSignals);

const displayedPetSheet = computed(() => petSheetUrl.value || (props.robot ? vantaRobotCatSheet : vantaCatSheet));
const petStyle = computed(() => ({
  "--pet-size": `${PET_SIZES[petSize.value]?.rem ?? 6}rem`,
  "--pet-speed": petRate.value,
  ...(petPosition.value
    ? {
        left: `clamp(0px, ${petPosition.value.x}px, max(0px, calc(100vw - ${props.browserRightInset}px - var(--pet-size) - ${props.browserRightInset ? "8px" : "0px"})))`,
        top: `clamp(0px, ${petPosition.value.y}px, calc(100vh - var(--pet-size)))`,
      }
    : props.studioShown
    ? { "--pet-size": "2.75rem", right: "3.5rem", top: "calc(var(--app-header-height) + 0.25rem)" }
    : {
        right: props.browserRightInset ? `calc(${props.browserRightInset}px + 1rem)` : "1rem",
        bottom: `calc(${props.footerHeight}px + 1rem)`,
      }),
}));

let petDrag: { id: number; startX: number; startY: number; lastX: number; offsetX: number; offsetY: number } | null = null;
const petDirection = ref<"running-left" | "running-right" | null>(null);
let petMoved = false;

function startPetDrag(event: PointerEvent) {
  if (!event.isPrimary || event.button !== 0) return;
  const button = event.currentTarget as HTMLButtonElement;
  const bounds = button.getBoundingClientRect();
  petMoved = false;
  petDrag = {
    id: event.pointerId, startX: event.clientX, startY: event.clientY, lastX: event.clientX,
    offsetX: event.clientX - bounds.left, offsetY: event.clientY - bounds.top,
  };
  button.setPointerCapture(event.pointerId);
}

function movePet(event: PointerEvent) {
  if (petDrag?.id !== event.pointerId) return;
  if (!petMoved && Math.hypot(event.clientX - petDrag.startX, event.clientY - petDrag.startY) < 5) return;
  petMoved = true;
  if (event.clientX !== petDrag.lastX) {
    petDirection.value = event.clientX < petDrag.lastX ? "running-left" : "running-right";
    petDrag.lastX = event.clientX;
  }
  const button = event.currentTarget as HTMLButtonElement;
  petPosition.value = {
    x: Math.max(0, Math.min(window.innerWidth - button.offsetWidth, event.clientX - petDrag.offsetX)),
    y: Math.max(0, Math.min(window.innerHeight - button.offsetHeight, event.clientY - petDrag.offsetY)),
  };
}

function endPetDrag() {
  petDrag = null;
  petDirection.value = null;
  if (petMoved) resetPetStandby();
}

const petState = computed(() =>
  petActivity.value === "idle" && petNap.value > 0 && !napDelay.isPending.value ? "napping" : petActivity.value,
);
const codexPose = computed<CodexPose>(() => {
  if (petDirection.value) return petDirection.value;
  if (petJump.isPending.value) return "jumping";
  if (petWave.isPending.value) return "waving";
  if (petFailure.isPending.value) return "failed";
  if (props.waiting) return "waiting";
  // Kucing Vanta: baris "waving" = cakar bergantian menekan keyboard.
  const busyPose = petSheetUrl.value ? "running" : "waving";
  if (petState.value === "typing") return petSheetUrl.value ? "running-right" : busyPose;
  if (petState.value === "deleting") return petSheetUrl.value ? "running-left" : busyPose;
  if (petState.value === "processing") return busyPose;
  if (petReview.isPending.value || (petState.value === "idle" && petSheetUrl.value && props.robot)) return "review";
  return petState.value === "napping" ? "waiting" : "idle";
});
const builtInPetSleeping = computed(() => !petSheetUrl.value && petState.value === "napping"
  && codexPose.value === "waiting" && !props.waiting);

function petClick() {
  if (!petMoved) {
    resetPetStandby();
    petWave.start();
  }
}

function petDoubleClick() {
  if (petMoved) return;
  petWave.stop();
  petJump.start();
}

function hidePet() {
  petShown.value = false;
  toast(t("Pet disembunyikan", "Pet hidden"), {
    description: t("Tampilkan lagi di Pengaturan > Tampilan.", "Show it again in Settings > Appearance."),
    action: { label: t("Batalkan", "Undo"), onClick: () => (petShown.value = true) },
  });
}

function petMenu(): MenuEntry[] {
  return [
    {
      label: t("Ukuran", "Size"),
      children: (Object.keys(PET_SIZES) as PetSize[]).map((key) => ({
        label: t(PET_SIZES[key].label[0], PET_SIZES[key].label[1]), icon: petSize.value === key ? Check : undefined, action: () => (petSize.value = key),
      })),
    },
    { label: t("Animasi", "Animation"), icon: petAnimate.value ? Check : undefined, action: () => (petAnimate.value = !petAnimate.value) },
    { label: t("Kembalikan ke pojok", "Back to the corner"), icon: RotateCcw, disabled: !petPosition.value, action: () => (petPosition.value = null) },
    "-",
    { label: t("Pengaturan pet…", "Pet settings…"), icon: Settings2, action: () => emit("openSettings") },
    { label: t("Sembunyikan pet", "Hide pet"), icon: EyeOff, action: hidePet },
  ];
}

function onPetInput(event: Event) {
  if (locked.value || !(event instanceof InputEvent)) return;
  editAction.value = event.inputType?.startsWith("delete") ? "deleting" : "typing";
  editPulse.start();
}

function onPetKeydown(event: KeyboardEvent) {
  if (locked.value) return;
  resetPetStandby();
  const target = event.target;
  if (!(target instanceof HTMLElement)) return;
  const terminal = target.closest(".xterm");
  if (event.key === "Backspace" || event.key === "Delete") {
    if (!terminal && !target.matches("input, textarea") && !target.isContentEditable) return;
    editAction.value = "deleting";
  } else if (terminal && event.key.length === 1) {
    editAction.value = "typing";
  } else {
    return;
  }
  editPulse.start();
}

useEventListener(window, "pointerdown", () => { if (!locked.value) resetPetStandby(); }, { capture: true, passive: true });
useEventListener(window, "input", onPetInput, { passive: true });
useEventListener(window, "keydown", onPetKeydown, { capture: true, passive: true });
</script>

<template>
  <ContextActions :items="petMenu">
    <AppTooltip :text="t('Geser untuk memindah, klik dua kali untuk melompat, klik kanan untuk pengaturan', 'Drag to move, double-click to jump, right-click for settings')">
      <button
        type="button"
        class="pet-button fixed z-40 flex touch-none select-none items-center justify-center rounded-lg bg-transparent"
        :class="{ 'pet-still': !petAnimate }"
        :style="petStyle"
        @pointerdown="startPetDrag"
        @pointermove="movePet"
        @lostpointercapture="endPetDrag"
        @click="petClick"
        @dblclick="petDoubleClick"
        aria-hidden="true"
        tabindex="-1"
      >
        <span v-if="builtInPetSleeping" aria-hidden="true" class="pet-nap size-full" :class="{ 'robot-nap': robot }" />
        <CodexPetSprite v-else :sheet="displayedPetSheet" :pose="codexPose" :animate="petAnimate" :speed="petRate" />
      </button>
    </AppTooltip>
  </ContextActions>
</template>

<style scoped>
.pet-button {
  --pet-size: 6rem;
  width: var(--pet-size);
  height: var(--pet-size);
  cursor: grab;
}
.pet-button:active { cursor: grabbing; }
.pet-still .pet-nap, .pet-still .pet-nap::before, .pet-still .pet-nap::after { animation: none !important; }
.pet-nap {
  background: url("../assets/terminal-cat-nap.png") center bottom / contain no-repeat;
  transform-origin: center bottom;
}
.robot-nap {
  background: url("../assets/terminal-cat-robot-nap.png") 0 bottom / 200% 100% no-repeat;
}
@keyframes robot-tail-sway {
  50% { background-position-x: 100%; }
}
@keyframes pet-tail-sway {
  0%, 100% { transform: rotate(0); }
  50% { transform: rotate(13deg) translateX(-1%); }
}
@keyframes pet-breathe {
  50% { transform: scaleY(.96); }
}
@media (prefers-reduced-motion: no-preference) {
  .pet-nap:not(.robot-nap) {
    position: relative;
    background: none;
    animation: pet-breathe calc(3s / var(--pet-speed)) ease-in-out infinite;
  }
  .pet-nap:not(.robot-nap)::before,
  .pet-nap:not(.robot-nap)::after {
    content: "";
    position: absolute;
    inset: auto 0 0;
    aspect-ratio: 144 / 78;
    background: url("../assets/terminal-cat-nap.png") center / contain no-repeat;
  }
  /* Follow the dark outline between the haunch and the curled tail. */
  .pet-nap:not(.robot-nap)::before {
    clip-path: polygon(0 0, 80% 0, 80% 28%, 84% 40%, 87% 59%, 83% 57%, 79% 59%, 76% 65%, 76% 74%, 80% 84%, 80% 100%, 0 100%);
    z-index: 1;
  }
  .pet-nap:not(.robot-nap)::after {
    clip-path: polygon(79% 0, 100% 0, 100% 100%, 79% 100%, 79% 84%, 75% 74%, 75% 65%, 78% 59%, 82% 56%, 86% 58%, 83% 40%, 79% 28%);
    transform-origin: 81% 32%;
    animation: pet-tail-sway calc(2.4s / var(--pet-speed)) ease-in-out infinite;
  }
  .robot-nap {
    animation: pet-breathe calc(3s / var(--pet-speed)) ease-in-out infinite, robot-tail-sway calc(2.4s / var(--pet-speed)) step-end infinite;
  }
}
</style>
