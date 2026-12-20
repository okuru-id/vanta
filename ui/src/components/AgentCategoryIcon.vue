<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch, type Component } from "vue";
import { animate, type JSAnimation } from "animejs/animation";
import { stagger } from "animejs/utils";
import { BookOpen, Brain, Pencil, Search, SquareTerminal } from "@lucide/vue";
import type { ActivityCategory } from "@/lib/acpTimeline";

const props = withDefaults(
  defineProps<{
    category: ActivityCategory;
    active?: boolean;
    visible?: boolean;
    reducedMotion?: boolean;
    count?: number;
    playOnMount?: boolean;
    mountDelay?: number;
    iconClass?: string;
  }>(),
  {
    active: false,
    visible: true,
    reducedMotion: false,
    playOnMount: false,
    mountDelay: 0,
    iconClass: "size-3.5",
  },
);

const ICONS: Record<ActivityCategory, Component> = {
  thinking: Brain,
  reading: BookOpen,
  searching: Search,
  executing: SquareTerminal,
  editing: Pencil,
};

const LOOP_FPS = 20;
const PULSE_FPS = 24;

const rootEl = ref<HTMLElement | null>(null);
const canAnimate = computed(() => props.visible && !props.reducedMotion);

let anims: JSAnimation[] = [];
let mode: "idle" | "loop" | "once" = "idle";
let activeRunId = 0;

function dispose() {
  activeRunId++;
  if (anims.length) {
    for (const anim of anims) anim.revert(false);
    anims = [];
  }
  mode = "idle";
}

function start(loop: boolean, delay = 0) {
  const el = rootEl.value;
  if (!el || props.reducedMotion) return;
  if (!loop && !props.visible) return;
  dispose();

  const runId = activeRunId;
  const frameRate = loop ? LOOP_FPS : PULSE_FPS;
  const autoplay = canAnimate.value;
  const created: JSAnimation[] = [];
  let remaining = 0;
  let ready = false;

  const onComplete = () => {
    if (loop || runId !== activeRunId) return;
    if (--remaining <= 0 && ready) dispose();
  };

  const push = (factory: () => JSAnimation) => {
    remaining++;
    created.push(factory());
  };

  if (props.category === "thinking") {
    push(() =>
      animate(el, {
        keyframes: {
          "0%": { scale: 1, rotate: 0 },
          "50%": { scale: 1.1, rotate: 0 },
          "100%": { scale: 1, rotate: 0 },
        },
        duration: loop ? 1150 : 760,
        delay,
        ease: "inOutSine",
        frameRate,
        composition: "none",
        autoplay,
        loop,
        onComplete,
      }),
    );
    const paths = el.querySelectorAll<SVGPathElement>("svg path");
    if (paths.length) {
      push(() =>
        animate(paths, {
          keyframes: {
            "0%": { opacity: 0.42 },
            "45%": { opacity: 1 },
            "100%": { opacity: 0.42 },
          },
          duration: loop ? 920 : 620,
          delay: stagger(loop ? 70 : 42, { from: "center", start: delay }),
          ease: "inOutSine",
          frameRate,
          composition: "none",
          autoplay,
          loop,
          onComplete,
        }),
      );
    }
  } else if (props.category === "reading") {
    push(() =>
      animate(el, {
        keyframes: {
          "0%": { rotate: 0, y: 0, scale: 1 },
          "30%": { rotate: -7, y: -0.75, scale: 1.06 },
          "70%": { rotate: 6, y: -0.5, scale: 1.06 },
          "100%": { rotate: 0, y: 0, scale: 1 },
        },
        duration: loop ? 1050 : 740,
        delay,
        ease: "inOutSine",
        frameRate,
        composition: "none",
        autoplay,
        loop,
        onComplete,
      }),
    );
    const spine = el.querySelector<SVGPathElement>("svg path");
    if (spine) {
      push(() =>
        animate(spine, {
          keyframes: {
            "0%": { opacity: 0.55 },
            "50%": { opacity: 1 },
            "100%": { opacity: 0.55 },
          },
          duration: loop ? 1050 : 740,
          delay,
          ease: "inOutSine",
          frameRate,
          composition: "none",
          autoplay,
          loop,
          onComplete,
        }),
      );
    }
  } else if (props.category === "searching") {
    push(() =>
      animate(el, {
        keyframes: {
          "0%": { x: 0, y: 0, rotate: 0, scale: 1 },
          "26%": { x: 1.3, y: -1.1, rotate: -11, scale: 1.06 },
          "56%": { x: -1.1, y: 0.9, rotate: 10, scale: 1.04 },
          "80%": { x: 0.6, y: 0.7, rotate: -4, scale: 1.02 },
          "100%": { x: 0, y: 0, rotate: 0, scale: 1 },
        },
        duration: loop ? 1200 : 820,
        delay,
        ease: "inOutSine",
        frameRate,
        composition: "none",
        autoplay,
        loop,
        onComplete,
      }),
    );
  } else if (props.category === "executing") {
    push(() =>
      animate(el, {
        keyframes: {
          "0%": { scale: 1, y: 0 },
          "35%": { scale: 1.06, y: -0.5 },
          "100%": { scale: 1, y: 0 },
        },
        duration: loop ? 880 : 680,
        delay,
        ease: "inOutSine",
        frameRate,
        composition: "none",
        autoplay,
        loop,
        onComplete,
      }),
    );
    const paths = el.querySelectorAll<SVGPathElement>("svg path");
    if (paths[0]) {
      push(() =>
        animate(paths[0], {
          keyframes: {
            "0%": { opacity: 0.55 },
            "50%": { opacity: 1 },
            "100%": { opacity: 0.55 },
          },
          duration: loop ? 760 : 640,
          delay,
          ease: "inOutSine",
          frameRate,
          composition: "none",
          autoplay,
          loop,
          onComplete,
        }),
      );
    }
    if (paths[1]) {
      push(() =>
        animate(paths[1], {
          keyframes: {
            "0%": { opacity: 1 },
            "42%": { opacity: 0.12 },
            "58%": { opacity: 0.12 },
            "100%": { opacity: 1 },
          },
          duration: loop ? 760 : 640,
          delay,
          ease: "inOutQuad",
          frameRate,
          composition: "none",
          autoplay,
          loop,
          onComplete,
        }),
      );
    }
  } else {
    push(() =>
      animate(el, {
        keyframes: {
          "0%": { rotate: 0, x: 0, y: 0 },
          "22%": { rotate: -14, x: 1.1, y: -0.5 },
          "46%": { rotate: -4, x: 0.3, y: 0.35 },
          "72%": { rotate: -15, x: 1.3, y: -0.4 },
          "100%": { rotate: 0, x: 0, y: 0 },
        },
        duration: loop ? 960 : 740,
        delay,
        ease: "inOutSine",
        frameRate,
        composition: "none",
        autoplay,
        loop,
        onComplete,
      }),
    );
  }

  anims = created;
  mode = loop ? "loop" : "once";
  ready = true;
  if (!loop && remaining <= 0) dispose();
}

function pulse(delay = 0) {
  if (!canAnimate.value || !rootEl.value || mode !== "idle") return;
  start(false, delay);
}

watch(
  [() => props.active, () => props.category, () => props.reducedMotion, rootEl],
  ([active, , reduced, el]) => {
    dispose();
    if (active && el && !reduced) {
      start(true, 0);
    }
  },
  { immediate: true, flush: "post" },
);

watch(canAnimate, ok => {
  if (mode === "once" && !ok) {
    dispose();
    return;
  }
  if (mode !== "loop") return;
  for (const anim of anims) {
    if (ok) anim.play();
    else anim.pause();
  }
});

watch(
  () => props.count,
  (next, prev) => {
    if (typeof next === "number" && typeof prev === "number" && next > prev) {
      pulse();
    }
  },
);

onMounted(() => {
  if (props.playOnMount && !props.active) {
    pulse(props.mountDelay);
  }
});

onUnmounted(dispose);

defineExpose({ pulse });
</script>

<template>
  <span
    ref="rootEl"
    class="category-icon"
    :class="[category === 'editing' && 'category-icon-editing', active && 'text-primary']"
    aria-hidden="true"
  >
    <component :is="ICONS[category]" class="shrink-0" :class="iconClass" />
  </span>
</template>

<style scoped>
.category-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  contain: layout style;
}
.category-icon-editing {
  transform-origin: 20% 85%;
}
</style>
