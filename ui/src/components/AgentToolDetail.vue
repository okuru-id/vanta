<script setup lang="ts">
import { computed } from "vue";
import type { AcpToolCall } from "@/types";

// Isi tool call: dipakai di percakapan dan di kartu izin, jadi yang disetujui selalu terlihat utuh.
const props = defineProps<{ tool: AcpToolCall }>();

/** Yang akan dijalankan: baris perintah bila ada, selain itu semua parameternya. */
const input = computed(() => {
  const raw = props.tool.rawInput;
  if (!raw || typeof raw !== "object") return raw ? String(raw) : "";
  const { command, ...rest } = raw as Record<string, unknown>;
  const line = Array.isArray(command) ? command.join(" ") : command;
  if (typeof line === "string") return [`$ ${line}`, ...Object.entries(rest).map(([k, v]) => `${k}: ${typeof v === "string" ? v : JSON.stringify(v)}`)].join("\n");
  return Object.keys(raw).length ? JSON.stringify(raw, null, 2) : "";
});

const lines = (text?: string | null) => (text ? text.split("\n") : []);
const mark = (sign: string, list: string[]) => list.map((x) => `${sign} ${x}`).join("\n");

/** Bagian yang berubah saja: awal dan akhir yang sama dipotong, disisakan dua baris konteks. */
function diff(oldText: string | null | undefined, newText: string) {
  const a = lines(oldText), b = lines(newText);
  let start = 0, end = 0;
  while (start < Math.min(a.length, b.length) && a[start] === b[start]) start++;
  while (end < Math.min(a.length, b.length) - start && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
  return [
    { text: mark(" ", a.slice(Math.max(0, start - 2), start)), tone: "text-muted-foreground" },
    { text: mark("-", a.slice(start, a.length - end)), tone: "bg-destructive/10 text-destructive" },
    { text: mark("+", b.slice(start, b.length - end)), tone: "bg-success/10 text-success" },
    { text: mark(" ", a.slice(a.length - end).slice(0, 2)), tone: "text-muted-foreground" },
  ].filter((x) => x.text);
}

const diffs = computed(() => (props.tool.content ?? []).filter((x) => x.type === "diff"));
const output = computed(() =>
  (props.tool.content ?? []).map((x) => (x.type === "content" ? (x.content.text ?? "") : "")).join("\n").trim(),
);
const box = "max-h-64 overflow-auto rounded-md border bg-muted p-2.5 font-mono text-xs leading-relaxed whitespace-pre-wrap break-words";
</script>

<template>
  <div class="grid gap-2">
    <pre v-if="input && !diffs.length" :class="box">{{ input }}</pre>
    <div v-for="(d, i) in diffs" :key="i" class="grid gap-1">
      <span class="font-mono text-[11px] break-all text-muted-foreground">{{ d.path }}</span>
      <pre :class="box"><span v-for="(part, j) in diff(d.oldText, d.newText)" :key="j" class="block rounded-sm px-1" :class="part.tone">{{ part.text }}</span></pre>
    </div>
    <pre v-if="output" :class="box">{{ output }}</pre>
    <span v-if="!input && !diffs.length && !output" class="font-mono text-[11px] break-all text-muted-foreground">
      {{ tool.locations?.map((x) => x.path).join("\n") || tool.title || tool.toolCallId }}
    </span>
  </div>
</template>
