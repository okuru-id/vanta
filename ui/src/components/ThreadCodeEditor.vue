<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { bracketMatching, defaultHighlightStyle, indentOnInput, syntaxHighlighting, HighlightStyle, StreamLanguage } from "@codemirror/language";
import { tags } from "@lezer/highlight";
import { EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers, type Command } from "@codemirror/view";
import * as commands from "@codemirror/commands";
import { t } from "@/lib/i18n";
import ThreadLineBlame from "@/components/ThreadLineBlame.vue";
import type { ThreadFileTab } from "@/lib/threadFileTabs";
import { dartSource, dartProjectConfig } from "@/lib/dartFiles";
import { matchesShortcut, type ShortcutAction } from "@/lib/shortcuts";

const props = defineProps<{ file: ThreadFileTab; hideBlame?: boolean; inputLimit?: number }>();
const emit = defineEmits<{ save: []; ready: []; cursor: [line: number, column: number]; language: [name: string] }>();
const mount = ref<HTMLElement>();
const activeLine = ref(1);
const blame = ref<{ check: (line?: number) => Promise<void> }>();
let view: EditorView | undefined;

const codeCommands: [ShortcutAction, Command][] = [
  ["codeUndo", commands.undo], ["codeRedo", commands.redo],
  ["codeUndoSelection", commands.undoSelection], ["codeRedoSelection", commands.redoSelection],
  ["codeSyntaxLeft", commands.cursorSyntaxLeft], ["codeSyntaxRight", commands.cursorSyntaxRight],
  ["codeSelectSyntaxLeft", commands.selectSyntaxLeft], ["codeSelectSyntaxRight", commands.selectSyntaxRight],
  ["codeMoveUp", commands.moveLineUp], ["codeMoveDown", commands.moveLineDown],
  ["codeCopyUp", commands.copyLineUp], ["codeCopyDown", commands.copyLineDown],
  ["codeAddCursorUp", commands.addCursorAbove], ["codeAddCursorDown", commands.addCursorBelow],
  ["codeSimplifySelection", commands.simplifySelection], ["codeBlankLine", commands.insertBlankLine],
  ["codeSelectLine", commands.selectLine], ["codeSelectParent", commands.selectParentSyntax],
  ["codeIndentLess", commands.indentLess], ["codeIndentMore", commands.indentMore],
  ["codeIndent", commands.indentSelection], ["codeDeleteLine", commands.deleteLine],
  ["codeMatchingBracket", commands.cursorMatchingBracket], ["codeLineComment", commands.toggleComment],
  ["codeBlockComment", commands.toggleBlockComment], ["codeTabFocus", commands.toggleTabFocusMode],
];
const remappable = new Set(codeCommands.map(([, command]) => command));
const standardBindings = [...commands.defaultKeymap, ...commands.historyKeymap]
  .filter(binding => !binding.run || !remappable.has(binding.run));

type Grammar = [string, () => Promise<Extension>];
const yamlGrammar: Grammar = ["YAML", async () => (await import("@codemirror/lang-yaml")).yaml()];
const definitions: [RegExp, Grammar][] = [
  [dartSource, ["Dart", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).dart)]],
  [/\.vue$/i, ["Vue", async () => (await import("@codemirror/lang-vue")).vue()]],
  [/\.(?:tsx?|mts|cts)$/i, ["TypeScript", async () => (await import("@codemirror/lang-javascript")).javascript({ typescript: true, jsx: /\.tsx$/i.test(props.file.name) })]],
  [/\.(?:jsx?|mjs|cjs)$/i, ["JavaScript", async () => (await import("@codemirror/lang-javascript")).javascript({ jsx: /\.jsx$/i.test(props.file.name) })]],
  [/\.rs$/i, ["Rust", async () => (await import("@codemirror/lang-rust")).rust()]],
  [/\.pyi?$/i, ["Python", async () => (await import("@codemirror/lang-python")).python()]],
  [/\.json[c]?$/i, ["JSON", async () => (await import("@codemirror/lang-json")).json()]],
  [dartProjectConfig, yamlGrammar],
  [/\.ya?ml$/i, yamlGrammar],
  [/\.html?$/i, ["HTML", async () => (await import("@codemirror/lang-html")).html()]],
  [/\.css$/i, ["CSS", async () => (await import("@codemirror/lang-css")).css()]],
  [/\.(md|markdown)$/i, ["Markdown", async () => (await import("@codemirror/lang-markdown")).markdown()]],
  [/\.php$/i, ["PHP", async () => (await import("@codemirror/lang-php")).php()]],
];

const palette = HighlightStyle.define([
  { tag: [tags.keyword, tags.modifier, tags.controlKeyword], color: "var(--code-keyword)" },
  { tag: [tags.string, tags.special(tags.string)], color: "var(--code-string)" },
  { tag: [tags.number, tags.bool, tags.null], color: "var(--code-number)" },
  { tag: tags.comment, color: "var(--code-comment)", fontStyle: "italic" },
  { tag: [tags.definition(tags.variableName), tags.function(tags.variableName), tags.propertyName, tags.tagName, tags.heading], color: "var(--code-name)" },
  { tag: [tags.typeName, tags.className, tags.attributeName], color: "var(--code-type)" },
]);

function reportCursor(state: EditorState) {
  const head = state.selection.main.head;
  const line = state.doc.lineAt(head);
  activeLine.value = line.number;
  emit("cursor", line.number, head - line.from + 1);
}
function handleSave() {
  emit("save");
  return true;
}
function focus() { view?.focus(); }
function revealLine(line: number, endLine?: number) {
  if (!view || !Number.isFinite(line) || line < 1) return;
  const doc = view.state.doc;
  const start = doc.line(Math.min(Math.max(1, Math.floor(line)), doc.lines));
  const end = endLine && Number.isFinite(endLine) && endLine >= line
    ? doc.line(Math.min(Math.floor(endLine), doc.lines))
    : null;
  view.dispatch({
    selection: end ? { anchor: start.from, head: end.to } : { anchor: start.from },
    effects: EditorView.scrollIntoView(start.from, { y: "center" }),
  });
  view.focus();
}
defineExpose({ focus, revealLine });

onMounted(async () => {
  if (!mount.value) return;
  const file = props.file;
  const inputLimit = props.inputLimit;
  const language = new Compartment();
  // Cache editor state, not DOM. Undo and selection survive tab switches.
  // Reconfigure instance-specific callbacks each time the editor is mounted.
  const callbacks = new Compartment();
  let state = file.editorState;
  const behavior = [
    ...(inputLimit === undefined ? [] : [EditorState.changeFilter.of(({ newDoc, startState }) =>
      !file.saving && (newDoc.length <= inputLimit || newDoc.length <= startState.doc.length),
    )]),
    lineNumbers({
      domEventHandlers: {
        click(editor, block) {
          const line = editor.state.doc.lineAt(block.from);
          editor.dispatch({ selection: { anchor: line.from } });
          editor.focus();
          void blame.value?.check(line.number);
          return true;
        },
      },
    }),
    EditorView.domEventHandlers({
      keydown(event, editor) {
        if (matchesShortcut("fileSave", event)) return handleSave();
        const binding = codeCommands.find(([action]) => matchesShortcut(action, event));
        return binding ? binding[1](editor) : false;
      },
    }),
    keymap.of(standardBindings),
    EditorView.contentAttributes.of({
      "aria-label": t("Isi file", "File contents"),
      "aria-readonly": String(!!file.readonly),
      spellcheck: "false", "data-gramm": "false",
      ...(file.readonly ? { tabindex: "0" } : {}),
    }),
    EditorView.updateListener.of(update => {
      file.editorState = update.state;
      if (update.docChanged) {
        file.dirty = !file.baseline || !update.state.doc.eq(file.baseline);
        file.notice = "";
      }
      if (update.selectionSet || update.docChanged) reportCursor(update.state);
    }),
  ];
  const grammar = definitions.find(([pattern]) => pattern.test(file.name))?.[1];
  emit("language", grammar?.[0] ?? t("Teks biasa", "Plain text"));

  // Append fresh callbacks when switching tabs, replacing the old ones below.
  if (!state) {
    state = EditorState.create({
      doc: file.initial,
      extensions: [
        commands.history(), highlightActiveLineGutter(), highlightActiveLine(),
        indentOnInput(), bracketMatching(), EditorState.tabSize.of(4), EditorState.readOnly.of(!!file.readonly),
        EditorView.editable.of(!file.readonly), syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
        syntaxHighlighting(palette), language.of([]), callbacks.of(behavior),
      ],
    });
    file.baseline = state.doc;
    file.initial = "";
    reconfigure.set(file, { callbacks, language });
  } else {
    const sections = reconfigure.get(file);
    if (sections) state = state.update({ effects: sections.callbacks.reconfigure(behavior) }).state;
  }
  file.editorState = state;
  const instance = view = new EditorView({ state, parent: mount.value });
  reportCursor(instance.state);
  emit("ready");
  if (grammar) {
    const section = reconfigure.get(file)?.language;
    if (section && !highlighted.has(file)) {
      try {
        const extension = await grammar[1]();
        if (view === instance) {
          instance.dispatch({ effects: section.reconfigure(extension) });
          highlighted.add(file);
        }
      } catch {
        if (view === instance) emit("language", t("Teks biasa", "Plain text"));
      }
    }
  }
});

onBeforeUnmount(() => {
  const file = props.file;
  const callbacks = reconfigure.get(file)?.callbacks;
  if (view && callbacks) file.editorState = view.state.update({ effects: callbacks.reconfigure([]) }).state;
  view?.destroy();
  view = undefined;
});
</script>

<script lang="ts">
// Compartments stay keyed to the cached state, even when its view is replaced.
const highlighted = new WeakSet<ThreadFileTab>();
const reconfigure = new WeakMap<ThreadFileTab, { callbacks: Compartment; language: Compartment }>();
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 flex-col">
    <div ref="mount" data-thread-code-editor class="thread-code min-h-0 min-w-0 flex-1" />
    <ThreadLineBlame v-if="!hideBlame" ref="blame" :path="file.path" :line="activeLine" :revision="file.revision" :dirty="file.dirty" />
  </div>
</template>

<style>
.thread-code {
  --code-keyword: #7c3fa8;
  --code-string: #087650;
  --code-number: #a24c1e;
  --code-comment: #5e6b7a;
  --code-name: #205f9b;
  --code-type: #825a06;
}
.dark .thread-code {
  --code-keyword: #c4a4ff;
  --code-string: #a2d49c;
  --code-number: #f3bc89;
  --code-comment: #9aa9bf;
  --code-name: #8cc8ff;
  --code-type: #e3cd85;
}
.thread-code .cm-editor {
  height: 100%;
  color: var(--foreground);
  background: var(--background);
}
.thread-code .cm-editor.cm-focused { outline: none; }
.thread-code .cm-scroller {
  font: 13px/1.65 var(--app-mono-font, ui-monospace), SFMono-Regular, Consolas, "Liberation Mono", monospace;
  font-variant-ligatures: var(--app-font-ligatures, normal);
  scrollbar-width: thin;
}
.thread-code .cm-content { padding: 12px 0; caret-color: var(--foreground); }
.thread-code .cm-line { padding-inline: 12px; }
.thread-code .cm-gutters {
  background: var(--background);
  color: var(--muted-foreground);
  border-right: 1px solid var(--border);
}
.thread-code .cm-lineNumbers .cm-gutterElement { padding-inline: 12px 8px; cursor: pointer; }
.thread-code .cm-lineNumbers .cm-gutterElement:hover { color: var(--foreground); }
.thread-code .cm-activeLine, .thread-code .cm-activeLineGutter {
  background: color-mix(in oklab, var(--muted) 75%, transparent);
}
.thread-code .cm-content ::selection, .thread-code .cm-content::selection {
  background: color-mix(in oklab, var(--primary) 24%, transparent);
}
</style>
