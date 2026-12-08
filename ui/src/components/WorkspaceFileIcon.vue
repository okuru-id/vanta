<script setup lang="ts">
import { computed } from "vue";
import associations from "@/lib/materialFileIcons.json";
import { isDark } from "@/lib/theme";

const props = defineProps<{ name: string; directory?: boolean }>();

// Official Material Icon Theme 5.41.0 SVGs, kept local and requested only when rendered.
const urls = import.meta.glob<string>("../assets/material-file-icons/*.svg", {
  eager: true,
  import: "default",
  query: "?no-inline",
});
type Associations = Record<string, string>;
function match(map: Associations, key: string) {
  return Object.prototype.hasOwnProperty.call(map, key) ? map[key] : undefined;
}
function resolve(map: Associations, light: Associations, key: string) {
  return (!isDark.value ? match(light, key) : undefined) ?? match(map, key);
}

const icon = computed(() => {
  const name = props.name.toLowerCase();
  const light = associations.light;
  if (props.directory) return resolve(associations.folderNames, light.folderNames, name) ?? "folder";

  // Special basenames override extensions, e.g. package.json gets the Node icon.
  const special = resolve(associations.fileNames, light.fileNames, name);
  if (special) return special;
  if (name.startsWith(".env.")) return "tune";
  if (name.startsWith("dockerfile.")) return "docker";

  // Try the longest matching suffix first, e.g. .d.ts before .ts.
  for (let dot = name.indexOf("."); dot >= 0; dot = name.indexOf(".", dot + 1)) {
    const file = resolve(associations.fileExtensions, light.fileExtensions, name.slice(dot + 1));
    if (file) return file;
  }
  return "file";
});
const url = computed(() => urls[`../assets/material-file-icons/${icon.value}.svg`]);
</script>

<template>
  <img
    :src="url"
    :data-material-icon="icon"
    alt=""
    aria-hidden="true"
    draggable="false"
    class="block size-4 shrink-0 object-contain"
  />
</template>
