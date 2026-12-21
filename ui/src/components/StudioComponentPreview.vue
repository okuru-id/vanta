<script setup lang="ts">
import StudioShape from "./StudioShape.vue";
import { computed } from "vue";
import { bounds, layout } from "@/lib/studio";
import type { MainComponent } from "@/lib/studioLibrary";
import { isShape, layerStyle } from "@/lib/studioStyle";
import { useImageSource } from "@/lib/studioAssets";
import { FONTS } from "@/lib/theme";

const source = useImageSource();
const props = defineProps<{ main: MainComponent }>();
const preview = computed(() => {
  const [root, ...children] = props.main.layers;
  const items = layout([{ ...root, parent: undefined, x: 0, y: 0, hidden: false }, ...children]).filter(l => !l.concealed);
  const box = bounds(items);
  const scale = Math.min(36 / box.width, 30 / box.height);
  const x = 22 - (box.x + box.width / 2) * scale;
  const y = 19 - (box.y + box.height / 2) * scale;
  return { items, transform: `translate(${x}px, ${y}px) scale(${scale})` };
});
</script>

<template>
  <span aria-hidden="true" class="relative h-10 w-[46px] shrink-0 overflow-hidden rounded-md border bg-muted">
    <span class="absolute top-0 left-0 origin-top-left text-left font-normal" :style="{ transform: preview.transform }">
      <span v-for="item in preview.items" :key="item.id" class="absolute overflow-hidden break-words whitespace-pre-wrap"
        :style="layerStyle(item, item.fontFamily && FONTS[item.fontFamily]?.family, source(item.image))">
        <StudioShape v-if="isShape(item.kind)" :item="item" :source="source(item.image)" />
        <template v-else-if="item.kind === 'text'">{{ item.text }}</template>
        </span>
    </span>
  </span>
</template>
