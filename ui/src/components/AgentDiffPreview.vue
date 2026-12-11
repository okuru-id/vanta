<script setup lang="ts">
import { computed } from "vue";
import { t } from "@/lib/i18n";

const props = defineProps<{ text: string; wrap?: boolean }>();

const colors = {
  added: "bg-success/15 text-emerald-800 dark:text-emerald-200",
  removed: "bg-destructive/15 text-red-800 dark:text-red-200",
  context: "",
  skipped: "bg-muted/45 text-foreground",
};

// Keep adjacent lines of one kind in the same element, even for large edits.
const blocks = computed(() => {
  const result: { kind: keyof typeof colors; lines: string[] }[] = [];
  for (const line of props.text.split("\n")) {
    const kind = line.startsWith("+ ") ? "added" : line.startsWith("- ") ? "removed" : line === "…" ? "skipped" : "context";
    const previous = result.at(-1);
    if (previous?.kind === kind) previous.lines.push(line);
    else result.push({ kind, lines: [line] });
  }
  return result.map(({ kind, lines }) => ({ kind, text: lines.join("\n") }));
});
</script>

<template>
  <pre role="region" tabindex="0" :aria-label="t('Cuplikan diff', 'Diff preview')"
    class="max-h-64 min-w-0 overflow-auto rounded-md border border-border bg-card font-mono text-[11px] leading-4 text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset focus-visible:outline-none"><code
      class="block min-w-full py-1"
      :class="wrap ? 'whitespace-pre-wrap [overflow-wrap:anywhere]' : 'w-max whitespace-pre'"><span
        v-for="(block, i) in blocks" :key="i" :data-diff-kind="block.kind" :class="colors[block.kind]"
        class="block min-h-4 px-2">{{ block.text }}</span></code></pre>
</template>
