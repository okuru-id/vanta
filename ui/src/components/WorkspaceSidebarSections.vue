<script setup lang="ts">
import { computed } from "vue";
import { LayoutGrid, Sparkles, Terminal } from "@lucide/vue";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import AppTooltip from "@/components/AppTooltip.vue";
import { t } from "@/lib/i18n";

defineProps<{ mini: boolean }>();
const section = defineModel<string>({ required: true });
const sections = computed(() => [
  { value: "agent", icon: Sparkles, label: "Agent", title: "Agent" },
  { value: "tools", icon: LayoutGrid, label: "Tools", title: t("Alat ruang kerja", "Workspace tools") },
  { value: "local", icon: Terminal, label: "Terminal", title: "Terminal" },
]);
</script>

<template>
  <!-- Keep the thread Teleport target mounted across tab changes. -->
  <Tabs v-model="section" :unmount-on-hide="false" :orientation="mini ? 'vertical' : 'horizontal'" class="flex min-h-0 flex-1 flex-col">
    <TabsList :aria-label="t('Panel sidebar', 'Sidebar panels')"
      class="mb-2 h-auto w-full shrink-0 gap-0.5 rounded-none border-b bg-transparent px-1 py-1"
      :class="mini && 'flex-col gap-1'">
      <AppTooltip v-for="item in sections" :key="item.value" :text="item.title" :side="mini ? 'right' : 'bottom'">
        <TabsTrigger :value="item.value" :aria-label="item.title"
          :class="mini ? 'size-9 flex-none rounded-[9px] p-0' : 'h-5 flex-auto gap-1 rounded px-0.5 py-0 text-[11px] leading-4'"
          class="data-[state=active]:bg-accent data-[state=active]:shadow-none">
          <component :is="item.icon" :class="mini ? 'size-[18px]' : 'size-3'" aria-hidden="true" />
          <span v-if="!mini">{{ item.label }}</span>
        </TabsTrigger>
      </AppTooltip>
    </TabsList>
    <TabsContent value="agent" :tabindex="mini ? -1 : 0"
      class="flex min-h-0 flex-col hidden:hidden" :class="mini ? 'flex-none' : 'overflow-hidden'">
      <slot name="agent" />
    </TabsContent>
    <TabsContent value="tools" :tabindex="mini ? -1 : 0"
      class="flex min-h-0 flex-col hidden:hidden">
      <slot name="tools" />
    </TabsContent>
    <TabsContent value="local" class="flex min-h-0 flex-col gap-1 overflow-y-auto hidden:hidden"
      :class="mini ? 'items-center [scrollbar-width:thin] [scrollbar-gutter:stable_both-edges]' : 'overlay-scroll px-2'">
      <slot name="terminal" />
    </TabsContent>
  </Tabs>
</template>
