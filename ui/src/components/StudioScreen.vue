<script setup lang="ts">
import StudioShape from "./StudioShape.vue";
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { layout, subtree, type Interaction, type Layer, type SceneItem } from "@/lib/studio";
import type { PrototypeGraph } from "@/lib/studioPrototype";
import { isShape, layerBoxStyle, layerStyle } from "@/lib/studioStyle";
import { useImageSource } from "@/lib/studioAssets";
import { FONTS } from "@/lib/theme";

const source = useImageSource();
const props = defineProps<{
  layers: Layer[];
  frame: SceneItem;
  graph: PrototypeGraph;
  scale: number;
  hints: boolean;
  canBack: boolean;
  overlay?: boolean;
}>();
const emit = defineEmits<{ activate: [link: Interaction] }>();

// Present in frame-local coordinates, independent of the canvas pan, zoom and rotation.
const items = computed(() => {
  const frame = props.frame;
  const ids = subtree(props.layers, [frame.id]);
  const layers = props.layers.filter(l => ids.has(l.id)).map(l => l.id === frame.id
    ? { ...l, parent: undefined, x: 0, y: 0, rotation: 0 } : l);
  return layout(layers).filter(l => !l.concealed);
});
const hotspots = computed(() => items.value.flatMap(item => {
  const link = props.graph.links.get(item.id);
  if (!link || (link.action === "close" && !props.overlay) || (link.action === "back" && !props.canBack)) return [];
  return [{ item, link }];
}));
</script>

<template>
  <div class="relative shrink-0 overflow-hidden shadow-2xl" :data-screen="frame.id"
    :style="{ width: frame.width * scale + 'px', height: frame.height * scale + 'px', borderRadius: frame.radius * scale + 'px' }">
    <div class="absolute top-0 left-0 origin-top-left" :style="{ transform: 'scale(' + scale + ')' }">
      <div v-for="item in items" :key="item.id" class="pointer-events-none absolute overflow-hidden break-words whitespace-pre-wrap"
        :style="layerStyle(item, item.fontFamily && FONTS[item.fontFamily]?.family, source(item.image))">
        <StudioShape v-if="isShape(item.kind)" :item="item" :source="source(item.image)" />
        <template v-else-if="item.kind === 'text'">{{ item.text }}</template>
        </div>
      <Button v-for="{ item, link } in hotspots" :key="item.id" variant="ghost" :data-hotspot="item.id" :aria-label="item.name"
        class="hotspot absolute cursor-pointer p-0" :class="{ hints }" :style="layerBoxStyle(item)" @click="emit('activate', link)" />
    </div>
  </div>
</template>

<style scoped>
.hotspot, .hotspot:hover { background: transparent; }
.hotspot.hints, .hotspot:focus-visible {
  background: rgb(45 135 255 / .25);
  box-shadow: inset 0 0 0 2px #3186ff, inset 0 0 0 3px #fffd;
}
.hotspot:active { background: rgb(45 135 255 / .15); }
</style>
