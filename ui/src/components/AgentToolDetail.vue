<script setup lang="ts">
import { useToolDetails } from "@/lib/chatDetails";
import { previewDiff } from "@/lib/acpDiff";
import { t } from "@/lib/i18n";
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import type { AcpToolCall } from "@/types";
import AgentDiffPreview from "./AgentDiffPreview.vue";

// Isi tool call: dipakai di percakapan dan di kartu izin, jadi yang disetujui selalu terlihat utuh.
const props = defineProps<{ tool: AcpToolCall }>();
const { details, failed } = useToolDetails(() => [props.tool]);
const full = computed(() => details.value[0] ?? props.tool);

/** Yang akan dijalankan: baris perintah bila ada, selain itu semua parameternya. */
const input = computed(() => {
  const raw = full.value.rawInput;
  if (!raw || typeof raw !== "object") return raw ? String(raw) : "";
  const { command, ...rest } = raw as Record<string, unknown>;
  const line = Array.isArray(command) ? command.join(" ") : command;
  if (typeof line === "string") return [`$ ${line}`, ...Object.entries(rest).map(([k, v]) => `${k}: ${typeof v === "string" ? v : JSON.stringify(v)}`)].join("\n");
  return Object.keys(raw).length ? JSON.stringify(raw, null, 2) : "";
});

const diffs = computed(() => (full.value.content ?? []).filter(x => x.type === "diff").map(d => ({ ...d, preview: previewDiff(d) })));
const rawOutput = computed(() => {
  const raw = full.value.rawOutput;
  if (raw == null || raw === "") return "";
  return typeof raw === "string" ? raw : JSON.stringify(raw, null, 2);
});
const output = computed(() =>
  (full.value.content ?? []).map((x) => (x.type === "content" ? (x.content.text ?? "") : "")).join("\n").trim(),
);
const box = "max-h-64 overflow-auto rounded-md bg-muted/50 p-2.5 font-mono text-xs leading-relaxed whitespace-pre-wrap break-words";
</script>

<template>
  <p v-if="failed" role="alert">{{ t("Gagal memuat detail.", "Could not load details.") }}</p>
  <div v-else class="grid gap-2">
    <pre v-if="input" :class="box">{{ input }}</pre>
    <div v-for="(d, i) in diffs" :key="i" class="grid gap-1">
      <span class="font-mono text-[11px] break-all text-muted-foreground">{{ d.path }}</span>
      <AgentDiffPreview v-if="d.preview" :text="d.preview.text" wrap />
      <Collapsible v-else>
        <CollapsibleTrigger as-child><Button variant="ghost" size="xs">{{ t("Lihat isi sebelum dan sesudah", "Show before and after") }}</Button></CollapsibleTrigger>
        <CollapsibleContent>
          <p>{{ t("Sebelum", "Before") }}</p><pre :class="box">{{ d.oldText }}</pre>
          <p>{{ t("Sesudah", "After") }}</p><pre :class="box">{{ d.newText }}</pre>
        </CollapsibleContent>
      </Collapsible>
    </div>
    <pre v-if="output" :class="box">{{ output }}</pre>
    <pre v-if="rawOutput && rawOutput !== output" :class="box">{{ rawOutput }}</pre>
    <span v-if="full.locations?.length || (!input && !diffs.length && !output && !rawOutput)" class="font-mono text-[11px] break-all text-muted-foreground">
      {{ full.locations?.map((x) => x.path).join("\n") || full.title || full.toolCallId }}
    </span>
  </div>
</template>
