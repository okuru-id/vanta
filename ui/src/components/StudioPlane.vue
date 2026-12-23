<script setup lang="ts">
import StudioShape from "./StudioShape.vue";
import { FONTS } from "@/lib/theme";
import { useImageSource } from "@/lib/studioAssets";
import { isShape, layerStyle } from "@/lib/studioStyle";
import type { SceneItem } from "@/lib/studio";

// Pan and zoom only change the parent transform, never the layer list.
defineProps<{ items: SceneItem[]; saved: SceneItem[] }>();
const source = useImageSource();
</script>

<template>
  <!-- Only artboards get a default shadow. Drafts only change geometry and order. Committed edits invalidate saved. -->
  <div v-for="item in items" :key="item.id"
    v-memo="[saved, item.x, item.y, item.width, item.height, item.rotation, source(item.image)]"
    :data-id="item.id" :data-layer="item.kind"
    class="absolute overflow-hidden break-words whitespace-pre-wrap"
    :class="{ 'shadow-md': item.kind === 'frame' && !item.depth && (!item.shadow || item.shadow.enabled === false) && item.fillOpacity !== 0,
      'pointer-events-none': item.blocked || (item.kind === 'group' && !item.autoLayout) }"
    :style="layerStyle(item, item.fontFamily && FONTS[item.fontFamily]?.family, source(item.image))">
    <StudioShape v-if="isShape(item.kind)" :item="item" :source="source(item.image)" />
    <template v-else-if="item.kind === 'text'">{{ item.text }}</template>
  </div>
</template>
