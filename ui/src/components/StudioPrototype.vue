<script setup lang="ts">
import { computed } from "vue";
import { ArrowRight, CornerUpLeft, Frame, Layers2, Maximize, MousePointerClick, Plus, Trash2, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Separator } from "@/components/ui/separator";
import { t } from "@/lib/i18n";
import type { Interaction, Layer, PrototypeFlow, TransitionKind } from "@/lib/studio";
import { connect, type PrototypeGraph } from "@/lib/studioPrototype";
import StudioNumberField from "./StudioNumberField.vue";
import StudioSelect from "./StudioSelect.vue";

const props = defineProps<{ active?: Layer; graph: PrototypeGraph; flow?: PrototypeFlow }>();
const emit = defineEmits<{
  start: [id: string];
  link: [id: string, link?: Interaction];
  frame: [];
  fit: [];
  select: [id: string];
}>();
const frames = computed(() => [...props.graph.screens.values()].map((frame, i) => [frame.id, (i + 1) + " · " + frame.name] as const));
const owner = computed(() => props.active && props.graph.owners.get(props.active.id));
const destinations = computed(() => frames.value.filter(([id]) => id !== owner.value));
const link = computed(() => props.active && props.flow?.links[props.active.id]);
const actions = computed(() => {
  const options: [Interaction["action"] | "none", string][] = [["none", t("Tanpa aksi", "None")]];
  if (destinations.value.length || link.value && "target" in link.value) {
    options.push(["navigate", t("Buka frame", "Navigate to")], ["overlay", t("Buka overlay", "Open overlay")]);
  }
  options.push(["back", t("Kembali", "Go back")], ["close", t("Tutup overlay", "Close overlay")]);
  return options;
});
const motions = computed(() => [
  ["instant", t("Langsung", "Instant")], ["fade", t("Pudar", "Fade")],
  ["left", t("Geser ke kiri", "Slide left")], ["right", t("Geser ke kanan", "Slide right")],
  ["up", t("Geser ke atas", "Slide up")], ["down", t("Geser ke bawah", "Slide down")],
] as const);
const positions = computed(() => [
  ["center", t("Tengah", "Center")], ["top", t("Atas", "Top")], ["bottom", t("Bawah", "Bottom")],
] as const);
const targets = computed(() => {
  const item = link.value;
  if (!item || !("target" in item) || props.graph.screens.has(item.target)) return destinations.value;
  return [...destinations.value, [item.target, t("Frame tersembunyi", "Hidden frame")] as const];
});
function setAction(action: Interaction["action"] | "none", destination?: string) {
  if (!props.active) return;
  const old = link.value;
  const target = destination ?? (old && "target" in old ? old.target : destinations.value[0]?.[0]);
  if ((action === "navigate" || action === "overlay") && !target) return;
  emit("link", props.active.id, action === "none" ? undefined : connect(action, target ?? "", old));
}
function motion(change: { duration?: number; transition?: TransitionKind }) {
  if (props.active && link.value) emit("link", props.active.id, { ...link.value, ...change });
}
const routes = computed(() => [...props.graph.links].map(([id, action]) => {
  const source = props.graph.sources.get(id)!;
  const screen = props.graph.screens.get(props.graph.owners.get(id)!)!;
  const description = "target" in action ? props.graph.screens.get(action.target)!.name
    : action.action === "back" ? t("Kembali", "Go back") : t("Tutup overlay", "Close overlay");
  return { id, source, screen, description, icon: { overlay: Layers2, navigate: ArrowRight, back: CornerUpLeft, close: X }[action.action] };
}));
</script>

<template>
  <aside class="min-h-0 min-w-0 overflow-y-auto text-xs">
    <div class="flex flex-col gap-3 p-3">
      <Field v-if="graph.start" class="gap-1.5">
        <div class="flex items-center justify-between">
          <FieldLabel for="studio-start">{{ t("Frame awal", "Starting frame") }}</FieldLabel>
          <Button size="icon-xs" variant="ghost" :aria-label="t('Lihat seluruh alur', 'Fit flow')" :title="t('Lihat seluruh alur', 'Fit flow')" @click="emit('fit')"><Maximize /></Button>
        </div>
        <StudioSelect id="studio-start" :label="t('Frame awal', 'Starting frame')" :options="frames" :value="graph.start" @change="emit('start', $event)" />
      </Field>
      <template v-if="frames.length < 2">
        <p class="leading-relaxed text-muted-foreground">
          {{ t("Tambahkan dua frame untuk membuat alur navigasi.", "Add two frames to create a navigation flow.") }}
        </p>
        <Button variant="outline" size="sm" @click="emit('frame')"><Plus />{{ t("Tambah frame", "Add frame") }}</Button>
      </template>
      <Separator v-if="graph.start" />
      <template v-if="active && owner">
        <div class="flex items-center gap-1.5">
          <MousePointerClick class="size-4 shrink-0 text-muted-foreground" />
          <span class="min-w-0 flex-1 truncate font-semibold" :title="active.name">{{ active.name }}</span>
          <Button v-if="link" variant="ghost" size="icon-xs" :aria-label="t('Hapus interaksi', 'Remove interaction')"
            :title="t('Hapus interaksi', 'Remove interaction')" @click="setAction('none')"><Trash2 /></Button>
        </div>
        <Field class="gap-1">
          <FieldLabel for="studio-click">{{ t("Saat diklik", "On click") }}</FieldLabel>
          <StudioSelect id="studio-click" :label="t('Saat diklik', 'On click')" :options="actions" :value="link?.action ?? 'none'" @change="setAction" />
        </Field>
        <template v-if="link">
          <Field v-if="'target' in link" class="gap-1">
            <FieldLabel for="studio-destination">{{ t("Tujuan", "Destination") }}</FieldLabel>
            <StudioSelect id="studio-destination" :label="t('Tujuan', 'Destination')" :options="targets"
              :value="link.target" @change="setAction(link.action, $event)" />
          </Field>
          <Field v-if="link.action === 'overlay'" class="gap-1">
            <FieldLabel for="studio-position">{{ t("Posisi overlay", "Overlay position") }}</FieldLabel>
            <StudioSelect id="studio-position" :label="t('Posisi overlay', 'Overlay position')" :options="positions"
              :value="link.position" @change="emit('link', active.id, { ...link, position: $event })" />
          </Field>
          <Field class="gap-1">
            <FieldLabel for="studio-motion">{{ t("Transisi", "Transition") }}</FieldLabel>
            <StudioSelect id="studio-motion" :label="t('Transisi', 'Transition')" :options="motions" :value="link.transition"
              @change="motion({ transition: $event })" />
          </Field>
          <StudioNumberField v-if="link.transition !== 'instant'" id="studio-duration" :label="t('Durasi (ms)', 'Duration (ms)')"
            :value="link.duration" :min="100" :max="2000" @change="motion({ duration: Math.round($event) })" />
        </template>
        <p v-else-if="destinations.length" class="leading-relaxed text-muted-foreground">
          {{ t("Pilih aksi atau seret titik biru ke frame tujuan.", "Choose an action or drag the blue dot to a destination frame.") }}
        </p>
      </template>
      <div v-else-if="graph.start" class="flex gap-2 leading-relaxed text-muted-foreground">
        <Frame class="mt-0.5 size-4 shrink-0" />
        {{ t("Pilih satu frame atau layer di dalam frame untuk mengatur aksi klik.", "Select a frame or a layer inside one to set its click action.") }}
      </div>
      <template v-if="routes.length">
        <Separator />
        <h3 class="font-semibold">{{ t("Interaksi", "Interactions") }} <span class="ml-1 font-normal text-muted-foreground">{{ routes.length }}</span></h3>
        <div class="flex flex-col gap-1">
          <Button v-for="route in routes" :key="route.id" size="sm" :variant="active?.id === route.id ? 'secondary' : 'ghost'"
            :disabled="route.source.blocked" class="h-auto w-full justify-start gap-1.5 px-2 py-1.5 text-left text-xs" :title="route.screen.name + ' · ' + route.source.name + ' → ' + route.description"
            @click="emit('select', route.id)">
            <span class="min-w-0 flex-1 truncate">{{ route.source.name }}</span>
            <component :is="route.icon" class="size-3.5! text-muted-foreground" />
            <span class="min-w-0 flex-1 truncate text-muted-foreground">{{ route.description }}</span>
          </Button>
        </div>
      </template>
    </div>
  </aside>
</template>
