<script setup lang="ts">
import { computed } from "vue";
import { useClipboard } from "@vueuse/core";
import { Check, Copy } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import type { PickDetails } from "@/lib/browserPicks";
import { t } from "@/lib/i18n";

const props = defineProps<{ pick: PickDetails }>();
const { copy, copied, text } = useClipboard({ legacy: true });
const fields = computed(() => [
  { label: t("Jenis", "Type"), value: props.pick.kind },
  { label: t("Posisi dan ukuran", "Position and size"), value: props.pick.rect },
  { label: "URL", value: props.pick.url },
  { label: t("Selektor", "Selector"), value: props.pick.selector },
  { label: t("Teks elemen", "Element text"), value: props.pick.text, full: true },
].filter(field => field.value));
const snippets = computed(() => [
  { label: "HTML", value: props.pick.html ?? "" },
  { label: "CSS", value: props.pick.style ?? "" },
].filter(item => item.value));
</script>

<template>
  <section class="@container flex min-h-0 min-w-0 flex-col overflow-hidden rounded-lg border bg-background/30">
    <Tabs default-value="details" class="flex min-h-0 flex-1 flex-col">
      <div class="flex items-center justify-between gap-2 border-b p-2">
        <TabsList :aria-label="t('Detail pointing', 'Pointing details')">
          <TabsTrigger value="details">{{ t("Ringkasan", "Overview") }}</TabsTrigger>
          <TabsTrigger v-for="item in snippets" :key="item.label" :value="item.label">{{ item.label }}</TabsTrigger>
        </TabsList>
      </div>
      <TabsContent value="details" class="min-h-0 overflow-y-auto p-4 select-text">
        <dl class="grid gap-x-6 gap-y-4 text-sm leading-relaxed @xl:grid-cols-2">
          <div v-for="field in fields" :key="field.label" class="min-w-0" :class="{ 'col-span-full': field.full }">
            <dt class="mb-1 text-xs font-medium text-muted-foreground">{{ field.label }}</dt>
            <dd class="whitespace-pre-wrap [overflow-wrap:anywhere]">{{ field.value }}</dd>
          </div>
        </dl>
      </TabsContent>
      <TabsContent v-for="item in snippets" :key="item.label" :value="item.label" class="min-h-0 overflow-y-auto">
        <div class="sticky top-0 flex justify-end bg-card px-3 py-2">
          <Button variant="outline" size="xs" @click="copy(item.value)">
            <template v-if="copied && text === item.value"><Check />{{ t("Tersalin", "Copied") }}</template>
            <template v-else><Copy />{{ t("Salin", "Copy") }} {{ item.label }}</template>
          </Button>
        </div>
        <pre class="whitespace-pre-wrap px-4 pb-4 font-mono text-xs leading-relaxed select-text [overflow-wrap:anywhere]">{{ item.value }}</pre>
      </TabsContent>
    </Tabs>
  </section>
</template>
