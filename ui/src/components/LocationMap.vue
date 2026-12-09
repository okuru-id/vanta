<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, ref, watch } from "vue";
import { useResizeObserver } from "@vueuse/core";
import { feature } from "topojson-client";
import land from "world-atlas/land-110m.json";
import { Laptop, LoaderCircle, Lock } from "@lucide/vue";
import { t } from "@/lib/i18n";
import { hostOf, manualPlaces, placeOf, selfPlace, type Place } from "@/lib/geo";
import type { Profile } from "@/types";

const props = defineProps<{ profiles: Profile[]; isOn: (p: Profile) => boolean }>();
const emit = defineEmits<{ go: [view: string] }>();

// Daratan dunia dengan proyeksi equirectangular: x = bujur + 180, y = 90 − lintang.
// Lompatan lebih dari 180° (melewati garis tanggal) memulai garis baru.
const landPath = (() => {
  const topo = land as any;
  const geo = feature(topo, topo.objects.land) as any;
  const features = geo.type === "FeatureCollection" ? geo.features : [geo];
  let d = "";
  for (const f of features) {
    const polys = f.geometry.type === "Polygon" ? [f.geometry.coordinates] : f.geometry.coordinates;
    for (const ring of polys.flat() as number[][][])
      ring.forEach(([lon, lat], i) => {
        const jump = i > 0 && Math.abs(lon - ring[i - 1][0]) > 180;
        d += `${i === 0 || jump ? "M" : "L"}${(lon + 180).toFixed(1)} ${(90 - lat).toFixed(1)}`;
      });
  }
  return d;
})();

/** Lokasi per profil: undefined = masih dicari, null = privat/tidak diketahui. */
const places = ref<Record<string, Place | null | undefined>>({});
const self = ref<Place | null>(null);
selfPlace().then((p) => (self.value = p)).catch(() => {});
watch(
  () => props.profiles.map((p) => `${p.id}|${hostOf(p)}|${manualPlaces.value[p.id] ?? ""}`).join(),
  () => {
    for (const p of props.profiles)
      placeOf(p)
        .then((x) => (places.value[p.id] = x))
        .catch(() => (places.value[p.id] = null));
  },
  { immediate: true },
);

const groups = computed(() => {
  const pins = new Map<string, { place: Place; total: number; on: number; names: string[] }>();
  const privat = { total: 0, on: 0, names: [] as string[] };
  let loading = 0;
  for (const p of props.profiles) {
    const x = places.value[p.id];
    if (x === undefined) {
      loading++;
      continue;
    }
    const key = x && `${x.city}|${x.country}`;
    const g = key ? (pins.get(key) ?? pins.set(key, { place: x!, total: 0, on: 0, names: [] }).get(key)!) : privat;
    g.total++;
    if (props.isOn(p)) g.on++;
    g.names.push(p.name);
  }
  return { pins: [...pins.values()], privat, loading };
});

const el = ref<HTMLElement | null>(null);
const size = ref({ w: 600, h: 240 });
useResizeObserver(el, ([e]) => (size.value = { w: e.contentRect.width || 600, h: e.contentRect.height || 240 }));
const xy = (p: Place) => [p.lon + 180, 90 - p.lat];
/** Area peta: semua titik dengan sedikit ruang, rasio mengikuti kotaknya. */
const view = computed(() => {
  const pts = [...groups.value.pins.map((g) => g.place), ...(self.value ? [self.value] : [])].map(xy);
  let [x0, y0, x1, y1] = pts.length
    ? [Math.min(...pts.map((p) => p[0])), Math.min(...pts.map((p) => p[1])), Math.max(...pts.map((p) => p[0])), Math.max(...pts.map((p) => p[1]))]
    : [0, 10, 360, 160];
  let w = Math.max(x1 - x0 + 30, 40);
  let h = Math.max(y1 - y0 + 20, 16);
  const ratio = size.value.w / size.value.h;
  if (w / h < ratio) w = h * ratio;
  else h = w / ratio;
  return { x: (x0 + x1) / 2 - w / 2, y: (y0 + y1) / 2 - h / 2, w, h };
});
const hub = computed(() => self.value ?? null);
const at = (p: Place) => {
  const [x, y] = xy(p);
  return { left: `${((x - view.value.x) / view.value.w) * 100}%`, top: `${((y - view.value.y) / view.value.h) * 100}%` };
};
const arc = (p: Place) => {
  const [ax, ay] = xy(hub.value!);
  const [bx, by] = xy(p);
  return `M${ax} ${ay} Q${(ax + bx) / 2} ${(ay + by) / 2 - Math.hypot(bx - ax, by - ay) * 0.3} ${bx} ${by}`;
};
</script>

<template>
  <div ref="el" class="overview-map relative mt-4 h-60 overflow-hidden rounded-xl">
    <svg class="absolute inset-0 size-full" :viewBox="`${view.x} ${view.y} ${view.w} ${view.h}`" preserveAspectRatio="none" aria-hidden="true">
      <path :d="landPath" fill="#18264a" stroke="#2d4170" stroke-width="0.8" vector-effect="non-scaling-stroke" />
      <template v-if="hub">
        <path
          v-for="g in groups.pins"
          :key="g.place.city + g.place.country"
          :d="arc(g.place)"
          fill="none"
          stroke-width="1.5"
          vector-effect="non-scaling-stroke"
          :class="{ 'topology-flow': g.on }"
          :stroke="g.on ? '#7bcdff' : '#4a5a80'"
        />
      </template>
    </svg>

    <AppTooltip v-if="hub" :text="t(`Lokasi Anda: ${hub.city}`, `Your location: ${hub.city}`)">
      <button
        type="button"
        class="absolute z-10 grid size-11 -translate-x-1/2 -translate-y-1/2 place-items-center rounded-full border-2 border-[#7bcdff] bg-[#101422] text-[#7bcdff] shadow-[0_0_20px_-4px_#7bcdff]"
        :style="at(hub)"
        :aria-label="t(`Lokasi Anda: ${hub.city}`, `Your location: ${hub.city}`)"
        @click="emit('go', 'connections')"
      >
        <Laptop class="size-5" />
      </button>
    </AppTooltip>

    <AppTooltip v-for="g in groups.pins" :key="g.place.city + g.place.country" :text="g.names.join(', ')">
      <button
        type="button"
        class="absolute flex -translate-x-[7px] -translate-y-1/2 items-center gap-2 text-xs font-semibold whitespace-nowrap text-white"
        :style="at(g.place)"
        @click="emit('go', 'connections')"
      >
        <span class="size-3.5 rounded-full border-2 border-[#101422]" :class="g.on ? 'bg-[#44db9d] shadow-[0_0_10px_#44db9d]' : 'bg-[#7a8aa0]'" />
        <span class="rounded-full border border-[#28334e] bg-[#10162bd9] px-2.5 py-1 backdrop-blur">
          {{ g.place.city }} <span class="text-[#bfcae2]">{{ g.on }}/{{ g.total }}</span>
        </span>
      </button>
    </AppTooltip>

    <span v-if="groups.privat.total" class="absolute bottom-3 left-3 flex items-center gap-1.5 rounded-full border border-[#28334e] bg-[#10162bd9] px-2.5 py-1 text-xs text-white">
      <Lock class="size-3 text-[#bfcae2]" />{{ t("Privat / mesh", "Private / mesh") }}
      <span class="text-[#bfcae2]">{{ groups.privat.on }}/{{ groups.privat.total }}</span>
    </span>
    <span v-if="groups.loading" class="absolute top-3 right-3 flex items-center gap-1.5 text-xs text-[#bfcae2]">
      <LoaderCircle class="size-3 animate-spin" />{{ t("Mencari lokasi…", "Locating…") }}
    </span>
    <p v-if="!profiles.length" class="absolute inset-x-0 bottom-4 text-center text-sm text-[#bfcae2]">{{ t("Belum ada koneksi tersimpan.", "No saved connections yet.") }}</p>
  </div>
</template>
