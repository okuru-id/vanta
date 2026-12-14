<script setup lang="ts">
import { computed, ref } from "vue";
import { CircleCheck, CircleHelp, CircleX, GitCompareArrows, ListChecks } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleTrigger, CollapsibleContent } from "@/components/ui/collapsible";
import { t } from "@/lib/i18n";
import { validationResults, type TurnActivity } from "@/lib/acpTimeline";
import { changedFiles, previewDiff } from "@/lib/acpDiff";
import AgentDiffPreview from "./AgentDiffPreview.vue";
import { useToolDetails } from "@/lib/chatDetails";
import AgentToolDetail from "./AgentToolDetail.vue";

/** End-of-turn result: files the provider reported as changed and validation commands it ran.
 *  Counts come only from reported diffs and exit codes; anything unknown is shown as unknown. */
const props = defineProps<{ turn: TurnActivity }>();
const reviewing = ref(false);
const checking = ref(false);
const { details, failed: loadFailed } = useToolDetails(() => reviewing.value
  ? props.turn.tools.filter(tool => tool.diffPaths?.length) : []);
const changesByPath = computed(() => {
  const full = new Map(details.value.map(tool => [tool.detailIndex, tool]));
  return changedFiles(props.turn.tools.map(tool => full.get(tool.detailIndex) ?? tool));
});
const files = computed(() => Array.from(changesByPath.value, ([path, changes]) => {
  const previews = reviewing.value ? changes.map(previewDiff) : [];
  const known = previews.length > 0 && previews.every(p => p !== undefined);
  return { path, previews, known, added: previews.reduce((n, p) => n + (p?.added ?? 0), 0), removed: previews.reduce((n, p) => n + (p?.removed ?? 0), 0) };
}));
const totals = computed(() => files.value.every(f => f.known)
  ? { added: files.value.reduce((n, f) => n + f.added, 0), removed: files.value.reduce((n, f) => n + f.removed, 0) } : undefined);
const checks = computed(() => validationResults(props.turn.tools));
const passed = computed(() => checks.value.filter(c => c.passed === true).length);
const failed = computed(() => checks.value.filter(c => c.passed === false).length);
const visible = computed(() => changesByPath.value.size > 0 || checks.value.length > 0);
</script>

<template>
  <section v-if="visible" class="flex min-w-0 flex-col text-xs text-muted-foreground">
    <Collapsible v-if="changesByPath.size" v-model:open="reviewing" class="min-w-0">
      <CollapsibleTrigger as-child>
        <Button size="xs" variant="ghost" class="-ml-1.5 h-6 max-w-full px-1.5 font-normal">
          <GitCompareArrows class="size-3.5" />
          {{ t(`${changesByPath.size} file diubah`, `${changesByPath.size} file${changesByPath.size === 1 ? "" : "s"} changed`) }}
          <template v-if="totals"><span class="text-success tabular-nums">+{{ totals.added }}</span><span class="text-destructive tabular-nums">−{{ totals.removed }}</span></template>
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent v-if="reviewing" class="ml-1.5 grid min-w-0 border-l pl-2">
        <p v-if="loadFailed" role="alert">{{ t("Gagal memuat diff.", "Could not load diff.") }}</p>
        <Collapsible v-for="f in files" :key="f.path" class="min-w-0">
          <CollapsibleTrigger as-child>
            <Button variant="ghost" size="xs" class="h-6 w-full min-w-0 justify-start px-1.5 font-normal">
              <span class="min-w-0 truncate font-mono text-[11.5px]" :title="f.path">{{ f.path }}</span>
              <template v-if="f.known"><span class="text-success tabular-nums">+{{ f.added }}</span><span class="text-destructive tabular-nums">−{{ f.removed }}</span></template>
            </Button>
          </CollapsibleTrigger>
          <CollapsibleContent class="grid gap-1 py-1">
            <p v-if="!f.known">{{ t("Pratinjau diff tidak tersedia untuk seluruh perubahan.", "A full diff preview is unavailable.") }}</p>
            <template v-for="(p, j) in f.previews" :key="j"><AgentDiffPreview v-if="p" :text="p.text" /></template>
          </CollapsibleContent>
        </Collapsible>
      </CollapsibleContent>
    </Collapsible>
    <Collapsible v-if="checks.length" v-model:open="checking" class="min-w-0">
      <CollapsibleTrigger as-child>
        <Button size="xs" variant="ghost" class="-ml-1.5 h-6 max-w-full px-1.5 font-normal">
          <ListChecks class="size-3.5" />
          {{ t(`${checks.length} validasi`, `${checks.length} check${checks.length === 1 ? "" : "s"}`) }}
          <span v-if="passed" class="text-success">· {{ t(`${passed} lulus`, `${passed} passed`) }}</span>
          <span v-if="failed" class="text-destructive">· {{ t(`${failed} gagal`, `${failed} failed`) }}</span>
          <span v-if="checks.length - passed - failed">· {{ t(`${checks.length - passed - failed} tanpa kode keluar`, `${checks.length - passed - failed} without exit code`) }}</span>
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent class="ml-1.5 grid min-w-0 border-l pl-2">
        <Collapsible v-for="c in checks" :key="c.tool.toolCallId" class="min-w-0">
          <CollapsibleTrigger as-child>
            <Button variant="ghost" size="xs" class="h-6 w-full min-w-0 justify-start px-1.5 font-normal">
              <component :is="c.passed === true ? CircleCheck : c.passed === false ? CircleX : CircleHelp" class="size-3 shrink-0"
                :class="c.passed === true ? 'text-success' : c.passed === false ? 'text-destructive' : ''" />
              <span class="min-w-0 truncate font-mono text-[11.5px]">{{ c.tool.title || c.tool.name || t("Validasi", "Validation") }}</span>
              <span class="ml-auto shrink-0 font-mono text-[11px]">{{ c.exit !== undefined ? "exit " + c.exit : c.tool.status || "—" }}</span>
            </Button>
          </CollapsibleTrigger>
          <CollapsibleContent class="py-1"><AgentToolDetail :tool="c.tool" /></CollapsibleContent>
        </Collapsible>
      </CollapsibleContent>
    </Collapsible>
  </section>
</template>
