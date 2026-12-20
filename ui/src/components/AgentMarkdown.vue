<script lang="ts">
import MarkdownIt from "markdown-it";
import AgentCodeBlock from "@/components/AgentCodeBlock.vue";
import AgentLocalImage, { joinLocalPath, resolveLocalImagePath } from "@/components/AgentLocalImage.vue";
import { displayedCode, firstIntersectingMatch, renderSearchText, type ResponseHighlights } from "@/lib/responseSearch";

export interface LocalFileLink {
  path: string;
  line?: number;
  endLine?: number;
  isDir?: boolean;
}

const LOCAL_FILE_URL_RE = /^file:\/\/(?:localhost)?(?:\/|[A-Za-z]:[\\/])/i;
const WINDOWS_ABS_RE = /^[A-Za-z]:[\\/]/;
const SCHEME_RE = /^[a-zA-Z][a-zA-Z\d+\-.]*:/;

/** Hanya menerima URL `file:///` atau `file://localhost/...` lokal, bukan host jaringan atau protokol berbahaya. */
export function isLocalFileUrl(raw: string): boolean {
  return LOCAL_FILE_URL_RE.test(raw.trim());
}

/** Mengurai tautan file lokal (`file:///...`, path absolut, atau relatif terhadap `baseDir`) beserta nomor baris opsional (`#L10-L20` / `:10`). */
export function resolveLocalFileTarget(raw: string, baseDir?: string): LocalFileLink | null {
  const trimmed = raw.trim();
  if (!trimmed || trimmed.startsWith("#") || trimmed.startsWith("//")) return null;

  let body = "";
  let isRelative = false;
  if (isLocalFileUrl(trimmed)) {
    body = trimmed.replace(/^file:\/\/(?:localhost)?/i, "");
  } else if (trimmed.startsWith("/")) {
    body = trimmed;
  } else if (WINDOWS_ABS_RE.test(trimmed)) {
    body = trimmed;
  } else if (baseDir && !SCHEME_RE.test(trimmed)) {
    body = trimmed;
    isRelative = true;
  } else {
    return null;
  }

  let line: number | undefined;
  let endLine: number | undefined;
  const hashIdx = body.indexOf("#");
  if (hashIdx >= 0) {
    const hash = body.slice(hashIdx + 1);
    body = body.slice(0, hashIdx);
    const match = /^L?(\d+)(?:C\d+)?(?:-L?(\d+)(?:C\d+)?)?$/i.exec(hash);
    if (match) {
      const start = Number(match[1]);
      if (Number.isFinite(start) && start > 0) {
        line = start;
        if (match[2]) {
          const end = Number(match[2]);
          if (Number.isFinite(end) && end >= start) endLine = end;
        }
      }
    }
  }

  const queryIdx = body.indexOf("?");
  if (queryIdx >= 0) body = body.slice(0, queryIdx);

  try {
    body = decodeURIComponent(body);
  } catch {
    return null;
  }
  if (/^\/[A-Za-z]:\//.test(body)) body = body.slice(1);

  if (line === undefined) {
    const colonMatch = /^(.*[^\\/]):(\d+)(?::\d+)?$/.exec(body);
    if (colonMatch && colonMatch[1] && !/^[A-Za-z]$/.test(colonMatch[1])) {
      const parsed = Number(colonMatch[2]);
      if (Number.isFinite(parsed) && parsed > 0) {
        body = colonMatch[1];
        line = parsed;
      }
    }
  }

  if (!body) return null;
  const isDir = body.endsWith("/") || body.endsWith("\\");
  if (isRelative) {
    if (!baseDir) return null;
    body = joinLocalPath(baseDir, body);
  }
  if (!body) return null;
  return { path: body, line, endLine, isDir };
}

function formatFileTooltip(target: LocalFileLink): string {
  if (!target.line) return target.path;
  if (target.endLine && target.endLine > target.line) return `${target.path}#L${target.line}-L${target.endLine}`;
  return `${target.path}#L${target.line}`;
}

interface CodeBlockEntry {
  code: string;
  lang: string;
}

interface MarkdownRenderEnv {
  [key: PropertyKey]: unknown;
  cwd?: string;
  codeBlocks?: CodeBlockEntry[];
}

type AlertKind = "note" | "tip" | "important" | "warning" | "caution";

const ALERT_RE = /^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]$/i;
const TASK_RE = /^\[([ xX])\](?:\s+|$)/;
const SAFE_BR_RE = /^<br\s*\/?>/i;
const SAFE_PAIR_RE = /^<(kbd|sub|sup|mark)>([^<>\n]{1,120})<\/\1>/i;

// Teks agent tidak tepercaya: HTML arbitrer tetap dimatikan, hanya tag inline aman tertentu dan gambar lokal/base64 yang dirender.
const md = new MarkdownIt({ html: false, linkify: true, breaks: true });
const defaultValidateLink = md.validateLink.bind(md);
md.validateLink = (url) => defaultValidateLink(url) || resolveLocalImagePath(url) !== null || isLocalFileUrl(url);
// Tanpa ini nama file seperti main.rs dan README.md ikut jadi tautan.
md.linkify.set({ fuzzyLink: false, fuzzyEmail: false });

// Tag inline aman (<br> di dalam tabel, <kbd>, <sub>, <sup>, <mark>) tanpa mengaktifkan HTML mentah.
md.inline.ruler.before("emphasis", "safe_inline_tags", (state, silent) => {
  const slice = state.src.slice(state.pos);
  if (slice.charCodeAt(0) !== 0x3c /* < */) return false;

  const br = SAFE_BR_RE.exec(slice);
  if (br) {
    if (!silent) state.push("hardbreak", "br", 0);
    state.pos += br[0].length;
    return true;
  }

  const pair = SAFE_PAIR_RE.exec(slice);
  if (pair) {
    const tag = pair[1].toLowerCase();
    if (!silent) {
      state.push(`safe_${tag}_open`, tag, 1);
      const text = state.push("text", "", 0);
      text.content = pair[2];
      state.push(`safe_${tag}_close`, tag, -1);
    }
    state.pos += pair[0].length;
    return true;
  }
  return false;
});

// GFM task list: `- [ ] ...` dan `- [x] ...`.
md.core.ruler.after("inline", "task_lists", (state) => {
  const tokens = state.tokens;
  for (let i = 0; i < tokens.length - 2; i++) {
    if (tokens[i].type !== "list_item_open") continue;
    if (tokens[i + 1].type !== "paragraph_open") continue;
    const inline = tokens[i + 2];
    if (inline.type !== "inline" || !inline.children?.length) continue;
    const first = inline.children[0];
    if (first.type !== "text") continue;
    const match = TASK_RE.exec(first.content);
    if (!match) continue;
    const checked = match[1].toLowerCase() === "x";
    first.content = first.content.slice(match[0].length);
    tokens[i].attrJoin("class", "task-list-item");
    const box = new state.Token("task_checkbox", "", 0);
    box.meta = { checked };
    inline.children.unshift(box);
  }
});

// GitHub alerts: `> [!NOTE]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!WARNING]`, `> [!CAUTION]`.
md.core.ruler.after("task_lists", "github_alerts", (state) => {
  const tokens = state.tokens;
  for (let i = 0; i < tokens.length - 2; i++) {
    if (tokens[i].type !== "blockquote_open") continue;
    if (tokens[i + 1].type !== "paragraph_open") continue;
    const inline = tokens[i + 2];
    if (inline.type !== "inline" || !inline.children?.length) continue;
    const first = inline.children[0];
    if (first.type !== "text") continue;
    const match = ALERT_RE.exec(first.content.trim());
    if (!match) continue;
    const second = inline.children[1];
    const hasOnlyMarker = inline.children.length === 1;
    const hasBreakAfter = second && (second.type === "softbreak" || second.type === "hardbreak");
    if (!hasOnlyMarker && !hasBreakAfter) continue;

    const kind = match[1].toLowerCase() as AlertKind;
    tokens[i].attrSet("data-alert", kind);
    if (hasOnlyMarker && tokens[i + 3]?.type === "paragraph_close") {
      tokens.splice(i + 1, 3);
    } else {
      inline.children.splice(0, 2);
    }
  }
});

md.renderer.rules.task_checkbox = (tokens, i) => {
  const checked = Boolean(tokens[i].meta?.checked);
  return `<span data-task-check="${checked ? "true" : "false"}"></span>`;
};

// Tanpa href, supaya klik apa pun (termasuk klik tengah dan menu klik kanan) tidak memindahkan halaman aplikasi.
md.renderer.rules.link_open = (tokens, i) => {
  const url = md.utils.escapeHtml(String(tokens[i].attrGet("href") ?? ""));
  return `<a role="link" tabindex="0" data-url="${url}">`;
};

md.renderer.rules.image = (tokens, i, options, env, self) => {
  const src = String(tokens[i].attrGet("src") ?? "");
  const alt = self.renderInlineAsText(tokens[i].children ?? [], options, env);
  const cwd = typeof env?.cwd === "string" ? env.cwd : undefined;
  const localPath = resolveLocalImagePath(src, cwd);
  if (localPath) {
    return `<span data-local-image="${md.utils.escapeHtml(localPath)}" data-alt="${md.utils.escapeHtml(alt)}"></span>`;
  }
  if (/^https?:\/\//i.test(src.trim())) {
    return `<span data-external-image="${md.utils.escapeHtml(src.trim())}" data-alt="${md.utils.escapeHtml(alt)}"></span>`;
  }
  return md.utils.escapeHtml(alt ? `![${alt}](${src})` : src);
};

// Simpan blok kode apa adanya agar dirender oleh AgentCodeBlock dengan syntax highlighting.
for (const rule of ["fence", "code_block"] as const) {
  md.renderer.rules[rule] = (tokens, i, _options, env) => {
    const token = tokens[i];
    const renderEnv = env as MarkdownRenderEnv | undefined;
    const list = renderEnv ? (renderEnv.codeBlocks ??= []) : [];
    const index = list.length;
    list.push({ code: token.content, lang: token.info ?? "" });
    return `<div data-code-index="${index}"></div>`;
  };
}

function prepareMarkdown(text: string, cwd?: string) {
  const env: MarkdownRenderEnv = { cwd, codeBlocks: [] };
  const template = document.createElement("template");
  template.innerHTML = md.render(text, env);
  return { content: template.content, codeBlocks: env.codeBlocks ?? [] };
}

const SEARCH_BLOCKS = new Set([
  "p", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "td", "th", "br", "hr",
]);

function searchableMarkdown({ content, codeBlocks }: ReturnType<typeof prepareMarkdown>, offsets?: Map<Node, number>) {
  const parts: string[] = [];
  let length = 0;
  function append(text: string, node?: Node) {
    if (node) offsets?.set(node, length);
    parts.push(text);
    length += text.length;
  }
  function boundary() {
    if (length && !parts.at(-1)?.endsWith("\n")) append("\n");
  }
  function visit(node: Node) {
    if (node instanceof Text) {
      // markdown-it inserts whitespace between block tags for HTML formatting.
      if (!/^\s*\n\s*$/.test(node.data)) append(node.data, node);
      return;
    }
    if (!(node instanceof HTMLElement)) return;

    const { codeIndex, externalImage, localImage } = node.dataset;
    if (codeIndex !== undefined) {
      boundary();
      append(displayedCode(codeBlocks[Number(codeIndex)].code), node);
      boundary();
      return;
    }
    const block = SEARCH_BLOCKS.has(node.localName);
    if (block || localImage !== undefined) boundary();
    if (externalImage !== undefined) append(node.dataset.alt?.trim() || externalImage, node);
    else node.childNodes.forEach(visit);
    if (block) boundary();
  }
  content.childNodes.forEach(visit);
  return parts.join("");
}

export function responseSearchText(text: string, cwd?: string) {
  return searchableMarkdown(prepareMarkdown(text, cwd));
}
</script>

<script setup lang="ts">
import { refThrottled, useDocumentVisibility, useMediaQuery } from "@vueuse/core";
import { computed, onUnmounted, ref, toRef, watch, h, type Component, type VNodeChild } from "vue";
import { animate, type JSAnimation } from "animejs/animation";
import { scrambleText } from "animejs/text";
import { stagger } from "animejs/utils";
import { invoke } from "@tauri-apps/api/core";
import { Check, CircleAlert, Image as ImageIcon, Info, Lightbulb, OctagonAlert, TriangleAlert } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { t } from "@/lib/i18n";

const props = defineProps<{
  text: string;
  streaming?: boolean;
  animate?: boolean;
  visible?: boolean;
  cwd?: string;
  mentionable?: boolean;
  runnable?: boolean;
  search?: ResponseHighlights;
}>();
const emit = defineEmits<{
  preview: [image: { name: string; path: string; url: string }];
  mentionImage: [image: { name: string; path: string; url: string }];
  openFile: [target: LocalFileLink];
  runCommand: [command: string];
}>();

const ALERT_META: Record<AlertKind, { icon: Component; label: () => string }> = {
  note: { icon: Info, label: () => t("Catatan", "Note") },
  tip: { icon: Lightbulb, label: () => t("Tips", "Tip") },
  important: { icon: CircleAlert, label: () => t("Penting", "Important") },
  warning: { icon: TriangleAlert, label: () => t("Peringatan", "Warning") },
  caution: { icon: OctagonAlert, label: () => t("Perhatian", "Caution") },
};

const BLOCK_FPS = 24;
const CHUNK_FPS = 60;
const BLOCK_DURATION = 240;
const CHUNK_DURATION = 220;
const MAX_WORD_DELAY = 44; // Kata terakhir mulai sebelum pembaruan berikutnya (48 ms).
const MAX_WORD_CHARS = 512;
const MAX_INITIAL_ANIMATED_BLOCKS = 6;
const MAX_ACTIVE_CHUNKS = 24;

interface StreamChunk {
  id: number;
  start: number;
  end: number;
  done: boolean;
}

const rootEl = ref<HTMLElement | null>(null);
const visibility = useDocumentVisibility();
const reducedMotion = useMediaQuery("(prefers-reduced-motion: reduce)");
const animEnabled = computed(
  () => !!props.animate && !props.search && props.visible !== false && visibility.value !== "hidden" && !reducedMotion.value,
);

const activeChunks = ref<StreamChunk[]>([]);
let nextChunkId = 0;
let lastTextLen = -1;
let initializedBlocks = false;
const seenBlocks = new WeakSet<HTMLElement>();
const seenChunks = new WeakSet<HTMLElement>();
const activeAnims = new Set<JSAnimation>();

function countTextLength(node: Node): number {
  if (node instanceof Text) return node.data.length;
  if (node instanceof HTMLElement) {
    if (
      node.dataset.codeIndex !== undefined ||
      node.dataset.localImage !== undefined ||
      node.dataset.externalImage !== undefined ||
      node.dataset.taskCheck !== undefined
    ) {
      return 0;
    }
  }
  let total = 0;
  for (let child = node.firstChild; child; child = child.nextSibling) {
    total += countTextLength(child);
  }
  return total;
}

function renderStreamChunks(text: string, start: number, chunks: readonly StreamChunk[]): VNodeChild {
  const end = start + text.length;
  if (!text || !chunks.length || end <= chunks[0].start || start >= chunks[chunks.length - 1].end) return text;
  const out: VNodeChild[] = [];
  let pos = start;
  for (const chunk of chunks) {
    if (chunk.end <= pos) continue;
    if (chunk.start >= end) break;
    const from = Math.max(pos, chunk.start);
    const to = Math.min(end, chunk.end);
    if (from > pos) out.push(text.slice(pos - start, from - start));
    if (to > from) {
      const slice = text.slice(from - start, to - start);
      // Batasi jumlah span untuk respons besar yang datang sekaligus.
      const parts = chunk.end - chunk.start <= MAX_WORD_CHARS ? slice.split(/(\s+)/) : [slice];
      let offset = from;
      for (const part of parts) {
        if (!part) continue;
        out.push(/\S/.test(part)
          ? h("span", {
              key: `sc-${chunk.id}-${offset}`,
              class: "md-stream-chunk",
              "data-chunk-id": String(chunk.id),
            }, part)
          : part);
        offset += part.length;
      }
    }
    pos = to;
    if (pos >= end) break;
  }
  if (pos < end) out.push(text.slice(pos - start));
  return out.length === 1 && typeof out[0] === "string" ? out[0] : out;
}

function collectBlocks(root: HTMLElement): HTMLElement[] {
  const blocks: HTMLElement[] = [];
  for (const child of Array.from(root.children)) {
    if (!(child instanceof HTMLElement)) continue;
    if (child.tagName === "UL" || child.tagName === "OL") {
      for (const li of child.querySelectorAll<HTMLElement>(":scope > li")) {
        blocks.push(li);
      }
    } else {
      blocks.push(child);
    }
  }
  return blocks;
}

function cleanupChunksIfIdle() {
  if (!animEnabled.value && activeAnims.size === 0 && activeChunks.value.length) {
    activeChunks.value = [];
  }
}

function disposeAnims() {
  for (const anim of activeAnims) {
    anim.revert(false);
  }
  activeAnims.clear();
  if (activeChunks.value.length) activeChunks.value = [];
}

function markChunksDone(chunkIds: Set<number>) {
  for (const chunk of activeChunks.value) {
    if (chunkIds.has(chunk.id)) chunk.done = true;
  }
}

const streamedText = refThrottled(toRef(props, "text"), 48);
const prepared = computed(() => prepareMarkdown(props.streaming ? streamedText.value : props.text, props.cwd));

watch(
  prepared,
  (val) => {
    if (!animEnabled.value) {
      lastTextLen = -1;
      return;
    }
    const len = countTextLength(val.content);
    if (!initializedBlocks && len <= MAX_WORD_CHARS) lastTextLen = 0;
    if (lastTextLen < 0) {
      lastTextLen = len;
      return;
    }
    const current = activeChunks.value;
    let firstActive = 0;
    while (firstActive < current.length && current[firstActive].done) {
      firstActive++;
    }
    if (len > lastTextLen) {
      const next = current.slice(firstActive);
      next.push({ id: ++nextChunkId, start: lastTextLen, end: len, done: false });
      activeChunks.value = next.length > MAX_ACTIVE_CHUNKS ? next.slice(next.length - MAX_ACTIVE_CHUNKS) : next;
    } else if (firstActive > 0) {
      activeChunks.value = current.slice(firstActive);
    }
    lastTextLen = len;
  },
  { immediate: true, flush: "sync" },
);

watch(
  () => Boolean(props.search) || reducedMotion.value || props.visible === false || visibility.value === "hidden",
  (blocked) => {
    if (!blocked) return;
    disposeAnims();
    lastTextLen = -1;
  },
);

watch(
  () => props.animate,
  (active) => {
    if (active) {
      lastTextLen = countTextLength(prepared.value.content);
      return;
    }
    lastTextLen = -1;
    cleanupChunksIfIdle();
  },
);

onUnmounted(disposeAnims);

const searchOffsets = computed(() => {
  if (!props.search) return undefined;
  const offsets = new Map<Node, number>();
  searchableMarkdown(prepared.value, offsets);
  return offsets;
});
const nodes = computed(() => {
  const { content, codeBlocks } = prepared.value;
  const offsets = searchOffsets.value;
  const search = props.search;
  const chunks = search ? [] : activeChunks.value;
  let imageIndex = 0;
  let cursor = 0;

  const renderNode = (node: Node): VNodeChild => {
    const offset = offsets?.get(node);
    if (node instanceof Text) {
      const start = cursor;
      cursor += node.data.length;
      if (search && offset !== undefined) return renderSearchText(node.data, offset, search);
      if (chunks.length) return renderStreamChunks(node.data, start, chunks);
      return node.data;
    }
    if (!(node instanceof HTMLElement)) return null;

    const codeIdx = node.dataset.codeIndex;
    if (codeIdx !== undefined) {
      const entry = codeBlocks[Number(codeIdx)];
      if (!entry) return null;
      const match = search && offset !== undefined
        ? search.matches[firstIntersectingMatch(search.matches, offset)]
        : undefined;
      return h(AgentCodeBlock, {
        key: `code#${codeIdx}`,
        code: entry.code,
        lang: entry.lang,
        runnable: props.runnable,
        search: match && offset !== undefined && match.start < offset + displayedCode(entry.code).length ? search : undefined,
        searchOffset: offset,
        onRun: (command: string) => emit("runCommand", command),
      });
    }

    const localImage = node.dataset.localImage;
    if (localImage !== undefined) {
      return h(AgentLocalImage, {
        key: `${localImage}#${imageIndex++}`,
        path: localImage,
        alt: node.dataset.alt ?? "",
        mentionable: props.mentionable,
        onPreview: (image: { name: string; path: string; url: string }) => emit("preview", image),
        onMention: (image: { name: string; path: string; url: string }) => emit("mentionImage", image),
      });
    }

    const externalImage = node.dataset.externalImage;
    if (externalImage !== undefined) {
      const label = node.dataset.alt?.trim() || externalImage;
      return h(AppTooltip, { text: externalImage }, () => h(
        "a",
        {
          role: "link",
          tabindex: 0,
          "data-url": externalImage,
          class: "inline-flex max-w-full items-center gap-1 rounded-md border border-border/70 bg-muted/50 px-1.5 py-0.5 align-middle text-xs no-underline",
        },
        [
          h(ImageIcon, { class: "size-3.5 shrink-0", "aria-hidden": "true" }),
          h("span", { class: "truncate" }, search && offset !== undefined ? renderSearchText(label, offset, search) : label),
        ],
      ));
    }

    const taskCheck = node.dataset.taskCheck;
    if (taskCheck !== undefined) {
      const checked = taskCheck === "true";
      return h(
        "span",
        {
          role: "checkbox",
          "aria-checked": checked ? "true" : "false",
          class: [
            "mr-1.5 inline-flex size-3.5 shrink-0 translate-y-[2px] items-center justify-center rounded-[3px] border align-baseline",
            checked
              ? "border-primary bg-primary text-primary-foreground"
              : "border-input bg-background/70",
          ],
        },
        checked ? [h(Check, { class: "size-2.5 stroke-[3]", "aria-hidden": "true" })] : [],
      );
    }

    const children = Array.from(node.childNodes).flatMap((child) => {
      const rendered = renderNode(child);
      return Array.isArray(rendered) ? rendered : rendered === null ? [] : [rendered];
    });

    const alertKind = node.dataset.alert as AlertKind | undefined;
    if (node.localName === "blockquote" && alertKind && alertKind in ALERT_META) {
      const meta = ALERT_META[alertKind];
      return h(
        "div",
        { class: `md-alert md-alert-${alertKind}`, role: "note" },
        [
          h("div", { class: "md-alert-title" }, [
            h(meta.icon, { class: "size-3.5 shrink-0", "aria-hidden": "true" }),
            h("span", meta.label()),
          ]),
          h("div", { class: "md-alert-body" }, children),
        ],
      );
    }

    const url = node.dataset.url;
    if (node.localName === "a" && url !== undefined) {
      if (/^(?:https?|mailto):/i.test(url)) {
        return h(AppTooltip, { text: url }, () => h("a", { role: "link", tabindex: 0, "data-url": url }, children));
      }
      const fileTarget = resolveLocalFileTarget(url, props.cwd);
      if (fileTarget) {
        return h(AppTooltip, { text: formatFileTooltip(fileTarget) }, () => h(
          "a",
          {
            role: "link",
            tabindex: 0,
            "data-file-path": fileTarget.path,
            ...(fileTarget.line ? { "data-file-line": String(fileTarget.line) } : {}),
            ...(fileTarget.endLine ? { "data-file-end-line": String(fileTarget.endLine) } : {}),
            ...(fileTarget.isDir ? { "data-file-dir": "true" } : {}),
          },
          children,
        ));
      }
      return h(AppTooltip, { text: url }, () => h("span", { class: "font-mono text-xs text-muted-foreground" }, children));
    }

    const attrs: Record<string, string> = {};
    for (const name of ["class", "start", "style"]) {
      const value = node.getAttribute(name);
      if (value !== null) attrs[name] = value;
    }
    return h(node.localName, attrs, children);
  };
  return Array.from(content.childNodes).flatMap((child) => {
    const rendered = renderNode(child);
    return Array.isArray(rendered) ? rendered : rendered === null ? [] : [rendered];
  });
});
const MarkdownContent = () => nodes.value;

watch(
  [nodes, rootEl, animEnabled],
  ([, el, enabled]) => {
    if (!el) return;
    const blocks = collectBlocks(el);
    if (!enabled) {
      for (const block of blocks) seenBlocks.add(block);
      initializedBlocks = true;
      return;
    }
    const freshBlocks: HTMLElement[] = [];
    for (const block of blocks) {
      if (seenBlocks.has(block)) continue;
      seenBlocks.add(block);
      if (!block.querySelector(".md-stream-chunk")) freshBlocks.push(block);
    }
    const isInitialMount = !initializedBlocks;
    initializedBlocks = true;
    const animateBlocks = isInitialMount && freshBlocks.length > MAX_INITIAL_ANIMATED_BLOCKS ? [] : freshBlocks;

    if (animateBlocks.length) {
      const anim = animate(animateBlocks, {
        opacity: [0, 1],
        y: [5, 0],
        duration: BLOCK_DURATION,
        delay: animateBlocks.length > 1 ? stagger(32) : 0,
        ease: "outCubic",
        frameRate: BLOCK_FPS,
        composition: "none",
        onComplete: (self) => {
          self.revert(false);
          activeAnims.delete(self);
          cleanupChunksIfIdle();
        },
      });
      activeAnims.add(anim);
    }

    const freshChunks: HTMLElement[] = [];
    const freshChunkIds = new Set<number>();
    const skippedChunkIds = new Set<number>();
    const renderedChunkIds = new Set<number>();
    for (const span of el.querySelectorAll<HTMLElement>(".md-stream-chunk")) {
      const id = Number(span.dataset.chunkId);
      if (Number.isFinite(id)) renderedChunkIds.add(id);
      if (seenChunks.has(span)) continue;
      seenChunks.add(span);
      freshChunks.push(span);
      if (Number.isFinite(id)) freshChunkIds.add(id);
    }
    for (const chunk of activeChunks.value) {
      if (!renderedChunkIds.has(chunk.id)) skippedChunkIds.add(chunk.id);
    }
    for (const id of freshChunkIds) skippedChunkIds.delete(id);
    if (skippedChunkIds.size) markChunksDone(skippedChunkIds);

    if (freshChunks.length) {
      // Acak hanya lapisan visual agar teks asli tetap bisa disalin selama streaming.
      const words = freshChunks.filter(span =>
        /^[a-zA-Z]{1,24}[.,!?]?$/u.test(span.textContent ?? "") && !span.closest("code, pre"),
      );
      for (const word of words) word.dataset.scramble = "";
      if (words.length) {
        const scramble = animate(words, {
          "data-scramble": scrambleText({
            chars: "lowercase",
            duration: CHUNK_DURATION,
            settleDuration: 75,
            settleRate: 24,
          }),
          composition: "none",
          onComplete: (self) => {
            for (const word of words) delete word.dataset.scramble;
            activeAnims.delete(self);
            cleanupChunksIfIdle();
          },
        });
        activeAnims.add(scramble);
      }
      const anim = animate(freshChunks, {
        opacity: [0, 1],

        delay: stagger(Math.min(18, MAX_WORD_DELAY / Math.max(1, freshChunks.length - 1))),
        duration: CHUNK_DURATION,
        ease: "outQuad",
        frameRate: CHUNK_FPS,
        composition: "none",
        onComplete: (self) => {
          self.revert(false);
          activeAnims.delete(self);
          markChunksDone(freshChunkIds);
          cleanupChunksIfIdle();
        },
      });
      activeAnims.add(anim);
    }
  },
  { immediate: true, flush: "post" },
);

function openLink(event: Event) {
  const target = event.target as HTMLElement;
  const fileLink = target.closest<HTMLElement>("a[data-file-path]");
  if (fileLink) {
    const path = fileLink.dataset.filePath;
    if (path) {
      const line = fileLink.dataset.fileLine ? Number(fileLink.dataset.fileLine) : undefined;
      const endLine = fileLink.dataset.fileEndLine ? Number(fileLink.dataset.fileEndLine) : undefined;
      const isDir = fileLink.dataset.fileDir === "true";
      emit("openFile", { path, line, endLine, isDir });
    }
    return;
  }
  const link = target.closest<HTMLElement>("a[data-url]");
  if (link) {
    const url = link.dataset.url;
    if (url) invoke("open_link", { url });
  }
}
</script>

<template>
  <div ref="rootEl" class="markdown text-sm leading-relaxed break-words" @click="openLink" @keydown.enter="openLink">
    <MarkdownContent />
  </div>
</template>

<style scoped>
.markdown :deep(.md-stream-chunk[data-scramble]) {
  position: relative;
  -webkit-text-fill-color: transparent;
}
.markdown :deep(.md-stream-chunk[data-scramble]::after) {
  content: attr(data-scramble) / "";
  position: absolute;
  inset: 0;
  overflow: hidden;
  white-space: nowrap;
  pointer-events: none;
  -webkit-text-fill-color: currentColor;
}
.markdown :deep(> * + *) { margin-top: 0.75rem; }
.markdown :deep(:is(h1, h2, h3, h4, h5, h6)) { font-weight: 700; line-height: 1.35; }
.markdown :deep(h1) { font-size: 1.2rem; }
.markdown :deep(h2) { font-size: 1.1rem; }
.markdown :deep(h3) { font-size: 1rem; }
.markdown :deep(h4) { font-size: 0.92rem; }
.markdown :deep(h5) { font-size: 0.85rem; }
.markdown :deep(h6) { font-size: 0.8rem; color: var(--muted-foreground); }
.markdown :deep(hr) { margin: 0.9rem 0; border: 0; border-top: 1px solid var(--border); }
.markdown :deep(:is(s, del)) { color: var(--muted-foreground); text-decoration: line-through; }
.markdown :deep(kbd) { padding: 0.08rem 0.35rem; border: 1px solid var(--border); border-bottom-width: 2px; border-radius: 5px; background: var(--secondary); font-family: ui-monospace, SFMono-Regular, Consolas, monospace; font-size: 0.8em; }
.markdown :deep(mark) { padding: 0.05rem 0.25rem; border-radius: 4px; background: color-mix(in oklab, var(--warning) 28%, transparent); color: inherit; }
.markdown :deep(.agent-search-match) { padding: 0; border-radius: 2px; background: color-mix(in oklab, var(--warning) 26%, var(--background)); color: var(--foreground); }
.markdown :deep(.agent-search-match[data-active]) { background: var(--warning); color: light-dark(var(--foreground), var(--background)); }
.markdown :deep(:is(sub, sup)) { font-size: 0.75em; line-height: 0; position: relative; vertical-align: baseline; }
.markdown :deep(sup) { top: -0.45em; }
.markdown :deep(sub) { bottom: -0.25em; }
.markdown :deep(:is(ul, ol)) { padding-left: 1.35rem; }
.markdown :deep(ul) { list-style: disc; }
.markdown :deep(ol) { list-style: decimal; }
.markdown :deep(li.task-list-item) { list-style: none; margin-left: -1.1rem; }
.markdown :deep(li + li), .markdown :deep(li > :is(ul, ol)) { margin-top: 0.25rem; }
.markdown :deep(li::marker) { color: var(--label); }
.markdown :deep(a) { color: var(--success); cursor: pointer; text-decoration: underline; text-underline-offset: 3px; pointer-events: auto; }
.markdown :deep(:not(pre) > code) { padding: 0.1rem 0.35rem; border-radius: 5px; background: var(--secondary); font-family: ui-monospace, SFMono-Regular, Consolas, monospace; font-size: 0.85em; }
.markdown :deep(blockquote) { padding-left: 0.9rem; border-left: 3px solid var(--border); color: var(--muted-foreground); }
.markdown :deep(blockquote > * + *) { margin-top: 0.45rem; }
.markdown :deep(.md-alert) { padding: 0.65rem 0.85rem; border: 1px solid var(--border); border-left-width: 3px; border-radius: var(--radius); background: color-mix(in oklab, var(--muted) 45%, transparent); }
.markdown :deep(.md-alert-title) { display: flex; align-items: center; gap: 0.4rem; font-size: 0.78rem; font-weight: 700; margin-bottom: 0.35rem; }
.markdown :deep(.md-alert-body > * + *) { margin-top: 0.4rem; }
.markdown :deep(.md-alert-note) { border-left-color: var(--primary); }
.markdown :deep(.md-alert-note .md-alert-title) { color: var(--primary); }
.markdown :deep(.md-alert-tip) { border-left-color: var(--success); }
.markdown :deep(.md-alert-tip .md-alert-title) { color: var(--success); }
.markdown :deep(.md-alert-important) { border-left-color: #8b5cf6; }
.markdown :deep(.md-alert-important .md-alert-title) { color: #8b5cf6; }
.markdown :deep(.md-alert-warning) { border-left-color: var(--warning); }
.markdown :deep(.md-alert-warning .md-alert-title) { color: var(--warning); }
.markdown :deep(.md-alert-caution) { border-left-color: var(--destructive); }
.markdown :deep(.md-alert-caution .md-alert-title) { color: var(--destructive); }
.markdown :deep(table) { display: block; width: max-content; max-width: 100%; overflow-x: auto; border-collapse: collapse; font-size: 0.85em; }
.markdown :deep(:is(th, td)) { padding: 0.35rem 0.7rem; border: 1px solid var(--border); text-align: left; }
.markdown :deep(th) { background: var(--muted); font-weight: 600; }
</style>
