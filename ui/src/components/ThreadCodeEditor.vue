<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { bracketMatching, defaultHighlightStyle, ensureSyntaxTree, foldAll, foldGutter, foldKeymap, foldedRanges, indentOnInput, indentRange, language as activeLanguage, syntaxHighlighting, syntaxTree, HighlightStyle, StreamLanguage, unfoldAll, unfoldEffect } from "@codemirror/language";
import { tags } from "@lezer/highlight";
import { crosshairCursor, drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers, rectangularSelection, type Command } from "@codemirror/view";
import { autocompletion, closeBrackets, closeBracketsKeymap, completeAnyWord, completionKeymap, startCompletion } from "@codemirror/autocomplete";
import { closeSearchPanel, findNext, findPrevious, getSearchQuery, highlightSelectionMatches, openSearchPanel, replaceAll, replaceNext, search, SearchQuery, selectMatches, selectNextOccurrence, setSearchQuery } from "@codemirror/search";
import { forEachDiagnostic, linter, lintGutter, type Diagnostic } from "@codemirror/lint";
import * as commands from "@codemirror/commands";
import { ArrowDown, ArrowUp, CaseSensitive, Regex, WholeWord, X } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useDb } from "@/lib/db";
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
const lineWrap = useDb("vanta-thread-editor-wrap", false);
const wrapping = new Compartment();
const tool = ref<"find" | "goto" | "outline" | "problems" | "">("");
const toolInput = ref<InstanceType<typeof Input>>();
const problemsClose = ref<InstanceType<typeof Button>>();
const problems = ref<{ from: number; to: number; line: number; column: number; message: string }[]>([]);
const replacing = ref(false);
const term = ref("");
const replacement = ref("");
const caseSensitive = ref(false);
const regexp = ref(false);
const wholeWord = ref(false);
const resultCount = ref(0);
const searchQuery = computed(() => new SearchQuery({ search: term.value, replace: replacement.value,
  caseSensitive: caseSensitive.value, regexp: regexp.value, wholeWord: wholeWord.value }));
const lineInput = ref("");
const lineInvalid = ref(false);
const symbols = ref<{ title: string; position: number; line: number }[]>([]);
const symbolFilter = ref("");
const visibleSymbols = computed(() => symbols.value.filter(symbol => symbol.title.toLowerCase().includes(symbolFilter.value.trim().toLowerCase())));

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
  ["codeAddOccurrence", selectNextOccurrence], ["codeSuggest", startCompletion],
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
  [/\.(?:sh|bash|zsh)$|^\.(?:bashrc|zshrc|profile)$/i, ["Shell", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/shell")).shell)]],
  [/\.(?:ps1|psm1|psd1)$/i, ["PowerShell", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/powershell")).powerShell)]],
  [/\.sql$/i, ["SQL", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/sql")).standardSQL)]],
  [/\.toml$/i, ["TOML", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/toml")).toml)]],
  [/\.(?:xml|svg|xsl|xsd)$/i, ["XML", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/xml")).xml)]],
  [/^(?:dockerfile|containerfile)(?:\.|$)|\.dockerfile$/i, ["Dockerfile", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/dockerfile")).dockerFile)]],
  [/\.go$/i, ["Go", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/go")).go)]],
  [/\.rb$|^(?:Gemfile|Rakefile)$/i, ["Ruby", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/ruby")).ruby)]],
  [/\.[ch]$/i, ["C", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).c)]],
  [/\.(?:cpp|cc|cxx|hpp|hh|hxx)$/i, ["C++", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).cpp)]],
  [/\.cs$/i, ["C#", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).csharp)]],
  [/\.java$/i, ["Java", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).java)]],
  [/\.kts?$/i, ["Kotlin", async () => StreamLanguage.define((await import("@codemirror/legacy-modes/mode/clike")).kotlin)]],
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
function revealLine(line: number, endLine?: number, column?: number, endColumn?: number) {
  if (!view || !Number.isFinite(line) || line < 1) return;
  const doc = view.state.doc;
  const start = doc.line(Math.min(Math.max(1, Math.floor(line)), doc.lines));
  const end = endLine && Number.isFinite(endLine) && endLine >= line
    ? doc.line(Math.min(Math.floor(endLine), doc.lines))
    : null;
  const anchor = start.from + (column === undefined ? 0 : Math.min(start.length, Math.max(0, column - 1)));
  const head = endColumn === undefined ? end?.to ?? anchor : Math.min((end ?? start).to, (end ?? start).from + endColumn - 1);
  const unfolding: ReturnType<typeof unfoldEffect.of>[] = [];
  foldedRanges(view.state).between(start.from, (end ?? start).to, (from, to) => {
    if (from <= Math.max(anchor, head) && to > Math.min(anchor, head)) unfolding.push(unfoldEffect.of({ from, to }));
  });
  view.dispatch({
    selection: { anchor, head },
    effects: [...unfolding, EditorView.scrollIntoView(anchor, { y: "center" })],
  });
  view.focus();
}

function focusInput() {
  void nextTick(() => {
    const input = toolInput.value?.$el as HTMLInputElement | undefined;
    input?.focus();
    input?.select();
  });
}
function countMatches() {
  if (!view || !searchQuery.value.valid) { resultCount.value = 0; return; }
  const cursor = searchQuery.value.getCursor(view.state);
  let count = 0;
  while (count <= 5000 && !cursor.next().done) count++;
  resultCount.value = count;
}
function updateSearch() {
  if (view && !getSearchQuery(view.state).eq(searchQuery.value)) {
    view.dispatch({ effects: setSearchQuery.of(searchQuery.value) });
    countMatches();
  }
}
function openFind(replace = false) {
  if (!view) return;
  const { from, to } = view.state.selection.main;
  const selection = to - from <= 512 ? view.state.sliceDoc(from, to) : "";
  if (tool.value !== "find" && selection && !selection.includes("\n")) term.value = selection;
  tool.value = "find";
  replacing.value = replace && !props.file.readonly;
  openSearchPanel(view);
  updateSearch();
  countMatches();
  focusInput();
}
function closeTool(returnFocus = true) {
  if (view && tool.value === "find") closeSearchPanel(view);
  tool.value = "";
  if (returnFocus) focus();
}
function runSearch(command: Command) {
  if (!view || !searchQuery.value.valid) return;
  if ((command === replaceNext || command === replaceAll) && (props.file.readonly || props.file.saving)) return;
  command(view);
}
function searchKeys(event: KeyboardEvent) {
  if (event.isComposing || event.key !== "Enter") return;
  event.preventDefault();
  runSearch(event.shiftKey ? findPrevious : findNext);
}
function goToLine() {
  if (!view) return;
  const position = /^\s*(\d+)(?::(\d+))?\s*$/.exec(lineInput.value);
  const line = Number(position?.[1]);
  const column = Number(position?.[2] ?? 1);
  lineInvalid.value = !(Number.isInteger(line) && line >= 1 && line <= view.state.doc.lines
    && Number.isInteger(column) && column >= 1 && column <= view.state.doc.line(line).length + 1);
  if (lineInvalid.value) return;
  closeTool(false);
  revealLine(line, undefined, column);
}
function openGoTo() {
  closeTool(false);
  lineInput.value = String(activeLine.value);
  lineInvalid.value = false;
  tool.value = "goto";
  focusInput();
}

const symbolNodes = /^(?:Function(?:Declaration|Definition|Item)|Class(?:Declaration|Definition)|InterfaceDeclaration|TypeAliasDeclaration|Enum(?:Declaration|Item)|Method(?:Declaration|Definition)|(?:Struct|Trait|Type|Mod|Const|Static)Item|Property|ATXHeading[1-6]|SetextHeading[12])$/;
function openOutline() {
  if (!view) return;
  closeTool(false);
  const { state } = view;
  const tree = ensureSyntaxTree(state, state.doc.length, 40) ?? syntaxTree(state);
  const outline: typeof symbols.value = [];
  tree.iterate({ enter(node) {
    if (!symbolNodes.test(node.name) || outline.length >= 300) return;
    const line = state.doc.lineAt(node.from);
    const label = line.text.slice(node.from - line.from).trim().slice(0, 160);
    if (label) outline.push({ title: label, position: node.from, line: line.number });
  } });
  symbols.value = outline;
  symbolFilter.value = "";
  tool.value = "outline";
  focusInput();
}
function openSymbol(symbol: (typeof symbols.value)[number]) {
  if (!view) return;
  closeTool(false);
  revealLine(symbol.line, undefined, symbol.position - view.state.doc.line(symbol.line).from + 1);
}
function listProblems(state: EditorState) {
  const list: typeof problems.value = [];
  forEachDiagnostic(state, (diagnostic, from, to) => {
    const line = state.doc.lineAt(from);
    list.push({ from, to, line: line.number, column: from - line.from + 1, message: diagnostic.message });
  });
  problems.value = list;
}
function openProblems() {
  if (!view) return;
  closeTool(false);
  tool.value = "problems";
  listProblems(view.state);
  void nextTick(() => (problemsClose.value?.$el as HTMLElement | undefined)?.focus());
}
function openProblem(problem: (typeof problems.value)[number]) {
  if (!view) return;
  const end = view.state.doc.lineAt(problem.to);
  closeTool(false);
  revealLine(problem.line, end.number, problem.column, problem.to - end.from + 1);
}
function toggleWrap() { lineWrap.value = !lineWrap.value; }
function foldDocument(expand = false) { if (view) (expand ? unfoldAll : foldAll)(view); }
function reindent() {
  if (!view || view.state.readOnly || props.file.saving || !view.state.facet(activeLanguage)) return;
  const { state } = view;
  const { from, to, empty } = state.selection.main;
  const changes = indentRange(state, empty ? 0 : from, empty ? state.doc.length : to);
  if (!changes.empty) view.dispatch({ changes, userEvent: "input.indent" });
  focus();
}
function editorToolKeys(event: KeyboardEvent) {
  if (event.isComposing || props.hideBlame) return false;
  if (matchesShortcut("codeFind", event)) openFind();
  else if (matchesShortcut("codeReplace", event)) openFind(true);
  else if (matchesShortcut("codeGoToLine", event)) openGoTo();
  else if (matchesShortcut("codeWrap", event)) toggleWrap();
  else if (event.key === "F3" && searchQuery.value.valid) runSearch(event.shiftKey ? findPrevious : findNext);
  else return false;
  return true;
}
watch(searchQuery, updateSearch);
watch(lineWrap, wrap => view?.dispatch({ effects: wrapping.reconfigure(wrap ? EditorView.lineWrapping : []) }));
defineExpose({ focus, revealLine, openFind, openGoTo, openOutline, openProblems, foldDocument, reindent, toggleWrap });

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
    wrapping.of(lineWrap.value ? EditorView.lineWrapping : []),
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
        if (event.isComposing) return false;
        if (matchesShortcut("fileSave", event)) return handleSave();
        if (editorToolKeys(event)) return true;
        const binding = codeCommands.find(([action]) => matchesShortcut(action, event));
        return binding ? binding[1](editor) : false;
      },
    }),
    keymap.of(props.hideBlame ? standardBindings : [...closeBracketsKeymap,
      ...completionKeymap.filter(binding => binding.run !== startCompletion), ...foldKeymap, ...standardBindings, commands.indentWithTab]),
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
        if (tool.value === "find") countMatches();
      }
      if (update.selectionSet || update.docChanged) reportCursor(update.state);
      if (tool.value === "problems") listProblems(update.state);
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
        ...(props.hideBlame ? [] : threadExtensions),
        ...(!props.hideBlame && !/\.jsonc$|^(?:ts|js)config(?:\..+)?\.json$/i.test(file.name) ? syntaxLint : []),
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
  const instance = view = new EditorView({ state, parent: mount.value, scrollTo: scrollPositions.get(file) });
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
  if (view && callbacks) {
    closeTool(false);
    scrollPositions.set(file, view.scrollSnapshot());
    file.editorState = view.state.update({ effects: callbacks.reconfigure([]) }).state;
  }
  view?.destroy();
  view = undefined;
});
</script>

<script lang="ts">
function syntaxDiagnostics(view: EditorView): Diagnostic[] {
  const { state } = view;
  if (!state.facet(activeLanguage)) return [];
  const tree = ensureSyntaxTree(state, state.doc.length, 35) ?? syntaxTree(state);
  const diagnostics: Diagnostic[] = [];
  tree.iterate({ enter(node) {
    if (diagnostics.length >= 150) return false;
    if (node.type.isError) {
      diagnostics.push({ from: node.from, to: node.to, severity: "error", message: t("Sintaks tidak valid atau belum lengkap.", "Invalid or incomplete syntax.") });
    }
  } });
  return diagnostics;
}
const threadExtensions = [
  drawSelection(), EditorState.allowMultipleSelections.of(true), rectangularSelection(), crosshairCursor(),
  foldGutter(), closeBrackets(), autocompletion(),
  EditorState.languageData.of(() => [{ autocomplete: completeAnyWord }]),
  highlightSelectionMatches(), search({ createPanel: () => {
    const dom = document.createElement("div");
    dom.hidden = true;
    return { dom };
  } }),
];
const syntaxLint = [
  linter(syntaxDiagnostics, { needsRefresh: update => update.startState.facet(activeLanguage) !== update.state.facet(activeLanguage) }),
  lintGutter(),
];
// Compartments stay keyed to the cached state, even when its view is replaced.
const highlighted = new WeakSet<ThreadFileTab>();
const reconfigure = new WeakMap<ThreadFileTab, { callbacks: Compartment; language: Compartment }>();
const scrollPositions = new WeakMap<ThreadFileTab, ReturnType<EditorView["scrollSnapshot"]>>();
</script>

<template>
  <div class="flex min-h-0 min-w-0 flex-1 flex-col" @keydown="(event) => {
    if (!event.defaultPrevented && tool && event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); closeTool(); }
    else if (!event.defaultPrevented && tool && editorToolKeys(event)) { event.preventDefault(); event.stopPropagation(); }
  }">
    <section v-if="tool === 'find'" class="flex shrink-0 flex-col gap-1.5 border-b bg-card p-2" :aria-label="t('Cari di file', 'Find in file')">
      <div class="flex flex-wrap items-center gap-1">
        <Input ref="toolInput" v-model="term" class="h-7 min-w-24 flex-1 font-mono text-xs" maxlength="512" spellcheck="false"
          :aria-label="t('Cari teks', 'Find text')" :placeholder="t('Cari teks', 'Find text')" :aria-invalid="!!term && !searchQuery.valid" @keydown="searchKeys" />
        <Button variant="ghost" size="icon-xs" :aria-pressed="caseSensitive" :title="t('Cocokkan huruf besar/kecil', 'Match case')"
          :aria-label="t('Cocokkan huruf besar/kecil', 'Match case')" @click="caseSensitive = !caseSensitive"><CaseSensitive /></Button>
        <Button variant="ghost" size="icon-xs" :aria-pressed="wholeWord" :title="t('Kata utuh', 'Whole word')"
          :aria-label="t('Kata utuh', 'Whole word')" @click="wholeWord = !wholeWord"><WholeWord /></Button>
        <Button variant="ghost" size="icon-xs" :aria-pressed="regexp" :title="t('Ekspresi reguler', 'Regular expression')"
          :aria-label="t('Ekspresi reguler', 'Regular expression')" @click="regexp = !regexp"><Regex /></Button>
        <span v-if="searchQuery.valid" class="px-1 text-xs text-muted-foreground" role="status">{{ resultCount > 5000 ? '5000+' : resultCount }}</span>
        <Button variant="ghost" size="icon-xs" :disabled="!resultCount" :aria-label="t('Hasil sebelumnya', 'Previous match')" @click="runSearch(findPrevious)"><ArrowUp /></Button>
        <Button variant="ghost" size="icon-xs" :disabled="!resultCount" :aria-label="t('Hasil berikutnya', 'Next match')" @click="runSearch(findNext)"><ArrowDown /></Button>
        <Button variant="ghost" size="icon-xs" :aria-label="t('Tutup pencarian', 'Close find')" @click="closeTool()"><X /></Button>
      </div>
      <p v-if="term && !searchQuery.valid" role="status" class="text-xs text-destructive">{{ t("Ekspresi reguler tidak valid.", "Invalid regular expression.") }}</p>
      <div class="flex flex-wrap items-center gap-1">
        <Button v-if="!file.readonly" variant="ghost" size="xs" :aria-expanded="replacing" @click="replacing = !replacing">{{ t('Ganti', 'Replace') }}</Button>
        <Button variant="ghost" size="xs" :disabled="!resultCount || resultCount > 1000" @click="runSearch(selectMatches); closeTool()">{{ t('Pilih semua hasil', 'Select all matches') }}</Button>
      </div>
      <div v-if="replacing" class="flex flex-wrap items-center gap-1">
        <Input v-model="replacement" class="h-7 min-w-24 flex-1 font-mono text-xs" maxlength="256" spellcheck="false"
          :aria-label="t('Ganti dengan', 'Replace with')" :placeholder="t('Ganti dengan', 'Replace with')" @keydown.enter.prevent="runSearch(replaceNext)" />
        <Button variant="outline" size="xs" :disabled="!resultCount || file.saving" @click="runSearch(replaceNext)">{{ t('Ganti hasil', 'Replace match') }}</Button>
        <Button variant="outline" size="xs" :disabled="!resultCount || resultCount > 5000 || file.saving" @click="runSearch(replaceAll)">{{ t('Ganti semua', 'Replace all') }}</Button>
      </div>
    </section>
    <form v-else-if="tool === 'goto'" class="shrink-0 space-y-1 border-b bg-card p-2" @submit.prevent="goToLine">
      <div class="flex flex-wrap items-center gap-1">
        <Input ref="toolInput" v-model="lineInput" class="h-7 min-w-28 flex-1 font-mono text-xs" autocomplete="off"
          :aria-label="t('Baris:kolom', 'Line:column')" :placeholder="t('Baris:kolom', 'Line:column')" :aria-invalid="lineInvalid" @update:model-value="lineInvalid = false" />
        <Button type="submit" size="xs">{{ t('Ke baris', 'Go to line') }}</Button>
        <Button type="button" variant="ghost" size="icon-xs" :aria-label="t('Tutup', 'Close')" @click="closeTool()"><X /></Button>
      </div>
      <p v-if="lineInvalid" role="alert" class="text-xs text-destructive">{{ t('Baris atau kolom di luar file.', 'Line or column is outside the file.') }}</p>
    </form>
    <section v-else-if="tool === 'outline'" class="shrink-0 border-b bg-card p-2" :aria-label="t('Simbol dokumen', 'Document symbols')">
      <div class="flex items-center gap-1">
        <Input ref="toolInput" v-model="symbolFilter" class="h-7 flex-1 font-mono text-xs" spellcheck="false"
          :aria-label="t('Cari simbol di dokumen', 'Find document symbols')" :placeholder="t('Cari simbol di dokumen', 'Find document symbols')"
          @keydown.enter.prevent="visibleSymbols[0] && openSymbol(visibleSymbols[0])" />
        <Button variant="ghost" size="icon-xs" :aria-label="t('Tutup', 'Close')" @click="closeTool()"><X /></Button>
      </div>
      <div class="mt-1 max-h-40 overflow-y-auto">
        <Button v-for="symbol in visibleSymbols" :key="symbol.position" variant="ghost" size="xs"
          class="w-full min-w-0 justify-start text-left font-mono font-normal" @click="openSymbol(symbol)">
          <span class="shrink-0 text-muted-foreground">{{ symbol.line }}</span><span class="truncate">{{ symbol.title }}</span>
        </Button>
        <p v-if="!visibleSymbols.length" class="px-1 py-2 text-xs text-muted-foreground">{{ t('Tidak ada simbol.', 'No symbols found.') }}</p>
      </div>
    </section>
    <section v-else-if="tool === 'problems'" class="shrink-0 border-b bg-card p-2" :aria-label="t('Masalah sintaks', 'Syntax problems')">
      <div class="flex items-center justify-between gap-2 px-1 text-xs">
        <span>{{ t('Masalah sintaks', 'Syntax problems') }}</span>
        <Button ref="problemsClose" variant="ghost" size="icon-xs" :aria-label="t('Tutup', 'Close')" @click="closeTool()"><X /></Button>
      </div>
      <div class="mt-1 max-h-40 overflow-y-auto">
        <Button v-for="(problem, index) in problems" :key="index" variant="ghost" size="xs"
          class="w-full min-w-0 justify-start text-left font-normal" @click="openProblem(problem)">
          <span class="shrink-0 font-mono text-destructive">{{ problem.line }}:{{ problem.column }}</span><span class="truncate">{{ problem.message }}</span>
        </Button>
        <p v-if="!problems.length" role="status" class="px-1 py-2 text-xs text-muted-foreground">{{ t('Tidak ada masalah sintaks yang terdeteksi.', 'No syntax problems detected.') }}</p>
      </div>
    </section>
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
.thread-code .cm-searchMatch {
  background: color-mix(in oklab, var(--primary) 22%, transparent);
}
.thread-code .cm-searchMatch-selected {
  background: color-mix(in oklab, var(--primary) 35%, transparent);
  outline: 1px solid var(--ring);
}
</style>
