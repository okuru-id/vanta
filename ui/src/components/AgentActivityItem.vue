<script setup lang="ts">
import { computed, ref } from "vue";
import { CircleSlash, CircleX, ShieldAlert } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleTrigger, CollapsibleContent } from "@/components/ui/collapsible";
import { t } from "@/lib/i18n";
import { finished, type ActivityItem } from "@/lib/acpTimeline";
import AgentCategoryIcon from "./AgentCategoryIcon.vue";
import AgentMarkdown from "./AgentMarkdown.vue";
import { useToolDetails } from "@/lib/chatDetails";
import AgentToolDetail from "./AgentToolDetail.vue";

/** One 24px activity row; details mount only while expanded. */
const props = defineProps<{
  item: ActivityItem;
  permission: boolean;
  streaming?: boolean;
  cwd?: string;
  showCategory?: boolean;
  order?: number;
  visible?: boolean;
  reducedMotion?: boolean;
}>();
const open = defineModel<boolean>("open", { default: false });
const raw = ref(false);

const tool = computed(() => props.item.tool);
const active = computed(() => !props.permission && (!!props.streaming || (!!tool.value && !finished(tool.value.status))));
const title = computed(() => {
  if (tool.value) return tool.value.title || tool.value.name || tool.value.locations?.[0]?.path || tool.value.toolCallId;
  return props.item.thought?.trim().split("\n").find(Boolean)?.replace(/^[#*\s]+|\*+$/g, "") ?? "";
});
const state = computed(() => {
  if (props.permission) return { icon: ShieldAlert, text: t("Perlu izin", "Permission required"), class: "text-warning" };
  const status = tool.value?.status;
  if (!tool.value) return undefined;
  if (status === "failed") return { icon: CircleX, text: t("Gagal", "Failed"), class: "text-destructive" };
  if (status === "cancelled") return { icon: CircleSlash, text: t("Dibatalkan", "Cancelled"), class: "text-muted-foreground" };
  if (!finished(status)) return { icon: undefined, text: status === "pending" ? t("Menunggu", "Pending") : t("Berjalan", "Running"), class: "text-muted-foreground" };
  return undefined;
});
const { details, failed } = useToolDetails(() => open.value && tool.value ? [tool.value] : []);
const rawEvent = computed(() => raw.value && open.value ? JSON.stringify(details.value[0], null, 2) : "");
</script>

<template>
  <Collapsible v-model:open="open" class="min-w-0">
    <CollapsibleTrigger as-child>
      <Button variant="ghost" size="xs" class="h-6 w-full min-w-0 justify-start gap-1.5 px-1.5 font-normal text-muted-foreground hover:text-foreground"
        :data-activity-item="item.index">
        <span v-if="order" class="w-5 shrink-0 text-end text-[11px] tabular-nums opacity-60">{{ order }}</span>
        <component :is="state.icon" v-if="!showCategory && state?.icon" class="size-3 shrink-0" :class="state.class" />
        <AgentCategoryIcon
          v-else
          :category="item.category"
          :active="active"
          :visible="visible"
          :reduced-motion="reducedMotion"
          icon-class="size-3"
        />
        <span class="min-w-0 flex-1 truncate text-start" :class="tool && 'font-mono text-[11.5px]'" :title="title">{{ title || t("Pikiran agent", "Agent thought") }}</span>
        <span v-if="state" class="shrink-0 text-[11px]" :class="state.class">{{ state.text }}</span>
      </Button>
    </CollapsibleTrigger>
    <CollapsibleContent class="ml-2.5 grid min-w-0 gap-1 border-l py-1 pl-3">
      <AgentMarkdown v-if="item.thought !== undefined" class="text-[12.5px] text-muted-foreground" :text="item.thought" :streaming="streaming" :cwd="cwd" />
      <p v-else-if="failed" role="alert">{{ t("Gagal memuat detail.", "Could not load details.") }}</p>
      <template v-else-if="details[0]">
        <AgentToolDetail :tool="details[0]" class="min-w-0" />
        <Collapsible v-model:open="raw">
          <CollapsibleTrigger as-child>
            <Button variant="ghost" size="xs" class="h-6 px-1.5 text-[11px] text-muted-foreground">{{ raw ? t("Sembunyikan event ACP", "Hide ACP event") : t("Event ACP mentah", "Raw ACP event") }}</Button>
          </CollapsibleTrigger>
          <CollapsibleContent>
            <pre class="max-h-64 overflow-auto rounded-md bg-muted/50 p-2 font-mono text-[11px] leading-relaxed break-words whitespace-pre-wrap">{{ rawEvent }}</pre>
          </CollapsibleContent>
        </Collapsible>
      </template>
    </CollapsibleContent>
  </Collapsible>
</template>
