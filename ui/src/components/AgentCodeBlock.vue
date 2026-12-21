<script lang="ts">
import type { LanguageSupport } from "@codemirror/language";
import { classHighlighter, highlightTree } from "@lezer/highlight";

type Loader = () => Promise<LanguageSupport>;

const LANGUAGE_ALIASES: Record<string, string> = {
  js: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  jsx: "jsx",
  ts: "typescript",
  mts: "typescript",
  cts: "typescript",
  tsx: "tsx",
  rs: "rust",
  py: "python",
  pyi: "python",
  jsonc: "json",
  yml: "yaml",
  htm: "html",
  xml: "html",
  svg: "html",
  scss: "css",
  less: "css",
  md: "markdown",
  sh: "shell",
  bash: "shell",
  zsh: "shell",
  fish: "shell",
  shell: "shell",
  console: "shell",
  terminal: "shell",
  patch: "diff",
};

const RUNNABLE_LANGS = new Set([
  "sh",
  "bash",
  "zsh",
  "fish",
  "shell",
  "console",
  "terminal",
  "pwsh",
  "powershell",
  "ps1",
  "cmd",
  "bat",
]);

const LANGUAGE_LOADERS: Record<string, Loader> = {
  javascript: async () => (await import("@codemirror/lang-javascript")).javascript(),
  jsx: async () => (await import("@codemirror/lang-javascript")).javascript({ jsx: true }),
  typescript: async () => (await import("@codemirror/lang-javascript")).javascript({ typescript: true }),
  tsx: async () => (await import("@codemirror/lang-javascript")).javascript({ typescript: true, jsx: true }),
  rust: async () => (await import("@codemirror/lang-rust")).rust(),
  python: async () => (await import("@codemirror/lang-python")).python(),
  json: async () => (await import("@codemirror/lang-json")).json(),
  yaml: async () => (await import("@codemirror/lang-yaml")).yaml(),
  html: async () => (await import("@codemirror/lang-html")).html(),
  css: async () => (await import("@codemirror/lang-css")).css(),
  vue: async () => (await import("@codemirror/lang-vue")).vue(),
  markdown: async () => (await import("@codemirror/lang-markdown")).markdown(),
  php: async () => (await import("@codemirror/lang-php")).php(),
};

const loadedParsers = new Map<string, Promise<LanguageSupport | null>>();

function normalizeLang(raw: string): string {
  const token = raw.trim().split(/[\s{:,]/)[0]?.toLowerCase() ?? "";
  return LANGUAGE_ALIASES[token] ?? token;
}

function loadLanguage(lang: string): Promise<LanguageSupport | null> {
  const loader = LANGUAGE_LOADERS[lang];
  if (!loader) return Promise.resolve(null);
  let pending = loadedParsers.get(lang);
  if (!pending) {
    pending = loader().catch(() => null);
    loadedParsers.set(lang, pending);
  }
  return pending;
}

interface HighlightSegment {
  text: string;
  cls?: string;
}

function highlightWithLezer(code: string, support: LanguageSupport): HighlightSegment[] {
  const tree = support.language.parser.parse(code);
  const segments: HighlightSegment[] = [];
  let cursor = 0;
  highlightTree(tree, classHighlighter, (from, to, classes) => {
    if (from > cursor) segments.push({ text: code.slice(cursor, from) });
    if (to > from) segments.push({ text: code.slice(from, to), cls: classes });
    cursor = to;
  });
  if (cursor < code.length) segments.push({ text: code.slice(cursor) });
  return segments;
}

function highlightDiff(code: string): HighlightSegment[] {
  const lines = code.split("\n");
  const out: HighlightSegment[] = [];
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    let cls: string | undefined;
    if (line.startsWith("+++") || line.startsWith("---")) cls = "md-diff-meta";
    else if (line.startsWith("@@")) cls = "md-diff-hunk";
    else if (line.startsWith("+")) cls = "md-diff-add";
    else if (line.startsWith("-")) cls = "md-diff-del";
    if (line) out.push({ text: line, cls });
    if (i < lines.length - 1) out.push({ text: "\n" });
  }
  return out;
}

const SHELL_TOKEN = /(#[^\n]*)|('(?:[^'\\]|\\.)*'|"(?:[^"\\]|\\.)*")|\b(if|then|else|elif|fi|for|in|do|done|while|until|case|esac|function|return|exit|export|local|readonly|unset|set|true|false)\b|(\$\{?[A-Za-z_]\w*\}?|\$[0-9@*#?$!-])|((?:^|[\s;|&(])--?[A-Za-z0-9][\w-]*)/gm;

function highlightShell(code: string): HighlightSegment[] {
  const out: HighlightSegment[] = [];
  let last = 0;
  for (const match of code.matchAll(SHELL_TOKEN)) {
    const index = match.index ?? 0;
    if (index > last) out.push({ text: code.slice(last, index) });
    const text = match[0];
    if (match[1]) out.push({ text, cls: "tok-comment" });
    else if (match[2]) out.push({ text, cls: "tok-string" });
    else if (match[3]) out.push({ text, cls: "tok-keyword" });
    else if (match[4]) out.push({ text, cls: "tok-variableName" });
    else if (match[5]) {
      const lead = text.match(/^[\s;|&(]+/)?.[0] ?? "";
      if (lead) out.push({ text: lead });
      out.push({ text: text.slice(lead.length), cls: "tok-propertyName" });
    } else {
      out.push({ text });
    }
    last = index + text.length;
  }
  if (last < code.length) out.push({ text: code.slice(last) });
  return out;
}
</script>

<script setup lang="ts">
import { computed, h, onUnmounted, ref, shallowRef, watch } from "vue";
import { toast } from "vue-sonner";
import { Check, Copy, Play } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { displayedCode, renderSearchText, type ResponseHighlights } from "@/lib/responseSearch";

const props = defineProps<{
  code: string;
  copyText?: string;
  lang?: string;
  runnable?: boolean;
  search?: ResponseHighlights;
  searchOffset?: number;
}>();
const emit = defineEmits<{ run: [command: string] }>();

const copied = ref(false);
const ran = ref(false);
let copyTimer: ReturnType<typeof setTimeout> | undefined;
let runTimer: ReturnType<typeof setTimeout> | undefined;

const rawLabel = computed(() => props.lang?.trim().split(/[\s{:,]/)[0] ?? "");
const normalized = computed(() => normalizeLang(props.lang ?? ""));
const cleanedCode = computed(() => displayedCode(props.code));
const canRun = computed(() => {
  if (!props.runnable || !cleanedCode.value.trim()) return false;
  return normalized.value === "shell" || RUNNABLE_LANGS.has(rawLabel.value.toLowerCase());
});
const support = shallowRef<LanguageSupport | null>(null);

let loadSeq = 0;
watch(
  normalized,
  async (lang) => {
    const seq = ++loadSeq;
    support.value = null;
    if (!lang || !LANGUAGE_LOADERS[lang]) return;
    const loaded = await loadLanguage(lang);
    if (seq === loadSeq) support.value = loaded;
  },
  { immediate: true },
);

const segments = computed<HighlightSegment[] | null>(() => {
  const code = cleanedCode.value;
  if (!code || code.length > 50_000) return null;
  if (normalized.value === "diff") return highlightDiff(code);
  if (normalized.value === "shell") return highlightShell(code);
  if (support.value) return highlightWithLezer(code, support.value);
  return null;
});

function RenderedCode() {
  const search = props.search;
  let offset = props.searchOffset ?? 0;
  const rendered = segments.value?.flatMap<string | ReturnType<typeof h>>(segment => {
    const text = search ? renderSearchText(segment.text, offset, search) : segment.text;
    offset += segment.text.length;
    if (segment.cls) return [h("span", { class: segment.cls }, text)];
    return typeof text === "string" ? [text] : text;
  });
  return h("code", rendered ?? (search ? renderSearchText(cleanedCode.value, offset, search) : cleanedCode.value));
}

async function copy() {
  try { await navigator.clipboard.writeText(props.copyText ?? cleanedCode.value); }
  catch { toast.error(t("Gagal menyalin kode", "Could not copy code")); return; }
  copied.value = true;
  clearTimeout(copyTimer);
  copyTimer = setTimeout(() => {
    copied.value = false;
  }, 1500);
}

function run() {
  const command = cleanedCode.value.trim();
  if (!command) return;
  emit("run", command);
  ran.value = true;
  clearTimeout(runTimer);
  runTimer = setTimeout(() => {
    ran.value = false;
  }, 1500);
}

onUnmounted(() => {
  clearTimeout(copyTimer);
  clearTimeout(runTimer);
});
</script>

<template>
  <div class="md-code-block group relative overflow-hidden rounded-[var(--radius)] border border-border bg-muted">
    <div
      v-if="rawLabel"
      class="flex items-center justify-between gap-2 border-b border-border/70 bg-secondary/45 px-3 py-1 text-[11px] text-muted-foreground"
    >
      <span class="truncate font-mono lowercase">{{ rawLabel }}</span>
      <div class="flex items-center gap-0.5">
        <AppTooltip v-if="canRun" :text="ran ? t('Dikirim ke terminal', 'Sent to terminal') : t('Jalankan di terminal', 'Run in terminal')">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            class="size-5 text-muted-foreground hover:text-foreground"
            :aria-label="ran ? t('Dikirim ke terminal', 'Sent to terminal') : t('Jalankan di terminal', 'Run in terminal')"
            @click="run"
          >
            <Check v-if="ran" class="text-success" />
            <Play v-else />
          </Button>
        </AppTooltip>
        <AppTooltip :text="copied ? t('Tersalin', 'Copied') : t('Salin', 'Copy')">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            class="size-5 text-muted-foreground hover:text-foreground"
            :aria-label="copied ? t('Tersalin', 'Copied') : t('Salin', 'Copy')"
            @click="copy"
          >
            <Check v-if="copied" class="text-success" />
            <Copy v-else />
          </Button>
        </AppTooltip>
      </div>
    </div>
    <AppTooltip v-else :text="copied ? t('Tersalin', 'Copied') : t('Salin', 'Copy')">
      <Button
        type="button"
        variant="ghost"
        size="icon-xs"
        class="absolute top-1.5 right-1.5 z-10 bg-muted/90 text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100 hover:text-foreground focus-visible:opacity-100"
        :class="copied && 'opacity-100'"
        :aria-label="copied ? t('Tersalin', 'Copied') : t('Salin', 'Copy')"
        @click="copy"
      >
        <Check v-if="copied" class="text-success" />
        <Copy v-else />
      </Button>
    </AppTooltip>
    <pre class="md-code-pre m-0 overflow-x-auto px-3.5 py-2.5 text-[0.8rem] leading-[1.55]"><RenderedCode /></pre>
  </div>
</template>

<style scoped>
.md-code-block {
  --code-keyword: #7c3fa8;
  --code-string: #087650;
  --code-number: #a24c1e;
  --code-comment: #5e6b7a;
  --code-name: #205f9b;
  --code-type: #825a06;
}
.dark .md-code-block {
  --code-keyword: #c4a4ff;
  --code-string: #a2d49c;
  --code-number: #f3bc89;
  --code-comment: #9aa9bf;
  --code-name: #8cc8ff;
  --code-type: #e3cd85;
}
.md-code-pre {
  font-family: ui-monospace, SFMono-Regular, Consolas, "Liberation Mono", monospace;
}
.md-code-pre code {
  padding: 0;
  background: none;
  font-size: inherit;
}
.md-code-pre :deep(.tok-keyword),
.md-code-pre :deep(.tok-operatorKeyword) { color: var(--code-keyword); }
.md-code-pre :deep(.tok-string),
.md-code-pre :deep(.tok-string2) { color: var(--code-string); }
.md-code-pre :deep(.tok-number),
.md-code-pre :deep(.tok-bool),
.md-code-pre :deep(.tok-atom) { color: var(--code-number); }
.md-code-pre :deep(.tok-comment) { color: var(--code-comment); font-style: italic; }
.md-code-pre :deep(.tok-variableName),
.md-code-pre :deep(.tok-propertyName),
.md-code-pre :deep(.tok-heading) { color: var(--code-name); }
.md-code-pre :deep(.tok-typeName),
.md-code-pre :deep(.tok-className),
.md-code-pre :deep(.tok-meta),
.md-code-pre :deep(.tok-macroName) { color: var(--code-type); }
.md-code-pre :deep(.md-diff-add) {
  display: inline-block;
  width: 100%;
  background: color-mix(in oklab, var(--success) 16%, transparent);
  color: var(--success);
}
.md-code-pre :deep(.md-diff-del) {
  display: inline-block;
  width: 100%;
  background: color-mix(in oklab, var(--destructive) 16%, transparent);
  color: var(--destructive);
}
.md-code-pre :deep(.md-diff-hunk) { color: var(--code-keyword); font-weight: 600; }
.md-code-pre :deep(.md-diff-meta) { color: var(--muted-foreground); font-weight: 600; }
</style>
