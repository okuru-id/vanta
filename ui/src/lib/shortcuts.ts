import { useDb } from "@/lib/db";
import { isLinux, isMac } from "@/lib/os";
import { combo } from "@/lib/terminal";

const mod = isMac ? "Super" : "Ctrl";
const syntaxMod = isMac ? "Ctrl" : "Alt";

export const modelPickActions = ["pickModel1", "pickModel2", "pickModel3", "pickModel4", "pickModel5", "pickModel6"] as const;

const definitions = {
  pickModel1: ["modelPicker", "Ctrl+1"],
  pickModel2: ["modelPicker", "Ctrl+2"],
  pickModel3: ["modelPicker", "Ctrl+3"],
  pickModel4: ["modelPicker", "Ctrl+4"],
  pickModel5: ["modelPicker", "Ctrl+5"],
  pickModel6: ["modelPicker", "Ctrl+6"],

  switchWorkspace: ["global", "Ctrl+`"],
  sidebarSearch: ["global", `${mod}+K`],
  commandPalette: ["global", "Ctrl+Shift+P", ...(isMac ? ["Super+Shift+P"] : [])],
  sidebarNarrower: ["sidebar", "ArrowLeft"],
  sidebarWider: ["sidebar", "ArrowRight"],
  sidebarNarrowerFast: ["sidebar", "Shift+ArrowLeft"],
  sidebarWiderFast: ["sidebar", "Shift+ArrowRight"],
  sidebarMinimum: ["sidebar", "Home"],
  sidebarMaximum: ["sidebar", "End"],
  renameConfirm: ["rename", "Enter"],
  renameCancel: ["rename", "Escape"],
  chatFind: ["chat", ...(isMac ? ["Super+F", "Ctrl+F"] : ["Ctrl+F"])],
  chatSend: ["chat", "Enter"],
  chatStop: ["chat", "Escape"],
  chatNewline: ["chat", "Shift+Enter"],
  chatUndo: ["chat", `${mod}+Z`],
  chatRedo: ["chat", `${mod}+Shift+Z`, `${mod}+Y`],
  historyOlder: ["history", "ArrowUp"],
  historyNewer: ["history", "ArrowDown"],
  suggestionPrevious: ["suggestions", "ArrowUp"],
  suggestionNext: ["suggestions", "ArrowDown"],
  suggestionAccept: ["suggestions", "Enter", "Tab"],
  suggestionDismiss: ["suggestions", "Escape"],
  queueSave: ["queue", "Enter"],
  queueCancel: ["queue", "Escape"],
  threadDismiss: ["thread", "Escape"],
  filesUp: ["fileList", "ArrowUp"],
  filesDown: ["fileList", "ArrowDown"],
  filesExtendUp: ["fileList", "Shift+ArrowUp"],
  filesExtendDown: ["fileList", "Shift+ArrowDown"],
  filesToggle: ["fileList", "Space"],
  filesSelectAll: ["fileList", `${mod}+A`],
  filesOpen: ["fileList", "Enter"],
  filesParent: ["fileList", "Backspace"],
  filesFind: ["fileList", `${mod}+F`],
  filesClear: ["fileList", "Escape"],
  fileSearchSubmit: ["fileSearch", "Enter"],
  fileSearchClear: ["fileSearch", "Escape"],
  fileSave: ["save", `${mod}+S`],
  localEditorClose: ["localEditor", "Escape"],
  editorTabPrevious: ["editorTabs", "ArrowLeft"],
  editorTabNext: ["editorTabs", "ArrowRight"],
  editorTabFirst: ["editorTabs", "Home"],
  editorTabLast: ["editorTabs", "End"],
  editorTabClose: ["editorTabs", "Delete"],
  codeUndo: ["code", `${mod}+Z`],
  codeRedo: ["code", ...(isMac ? ["Super+Shift+Z"] : isLinux ? ["Ctrl+Y", "Ctrl+Shift+Z"] : ["Ctrl+Y"])],
  codeUndoSelection: ["code", `${mod}+U`],
  codeRedoSelection: ["code", isMac ? "Super+Shift+U" : "Alt+U"],
  codeSyntaxLeft: ["code", `${syntaxMod}+ArrowLeft`],
  codeSyntaxRight: ["code", `${syntaxMod}+ArrowRight`],
  codeSelectSyntaxLeft: ["code", `${syntaxMod}+Shift+ArrowLeft`],
  codeSelectSyntaxRight: ["code", `${syntaxMod}+Shift+ArrowRight`],
  codeMoveUp: ["code", "Alt+ArrowUp"],
  codeMoveDown: ["code", "Alt+ArrowDown"],
  codeCopyUp: ["code", "Alt+Shift+ArrowUp"],
  codeCopyDown: ["code", "Alt+Shift+ArrowDown"],
  codeAddCursorUp: ["code", `${mod}+Alt+ArrowUp`],
  codeAddCursorDown: ["code", `${mod}+Alt+ArrowDown`],
  codeSimplifySelection: ["code", "Escape"],
  codeBlankLine: ["code", `${mod}+Enter`],
  codeSelectLine: ["code", `${syntaxMod}+L`],
  codeSelectParent: ["code", `${mod}+I`],
  codeIndentLess: ["code", `${mod}+[`],
  codeIndentMore: ["code", `${mod}+]`],
  codeIndent: ["code", `${mod}+Alt+\\`],
  codeDeleteLine: ["code", `${mod}+Shift+K`],
  codeMatchingBracket: ["code", `${mod}+Shift+\\`],
  codeLineComment: ["code", `${mod}+/`],
  codeBlockComment: ["code", `${syntaxMod}+Shift+A`],
  codeTabFocus: ["code", isMac ? "Alt+Shift+M" : "Ctrl+M"],
  codeFind: ["code", `${mod}+F`],
  codeReplace: ["code", isMac ? "Super+Alt+F" : "Ctrl+H"],
  codeGoToLine: ["code", "Ctrl+G"],
  codeAddOccurrence: ["code", `${mod}+D`],
  codeSuggest: ["code", "Ctrl+Space"],
  codeWrap: ["code", "Alt+Z"],
  threadFileQuickOpen: ["code", `${mod}+P`],
  threadFileSearch: ["code", `${mod}+Shift+F`],
  browserCancel: ["browser", "Escape"],
  panelWider: ["panel", "ArrowLeft"],
  panelNarrower: ["panel", "ArrowRight"],
  panelReset: ["panel", "Enter", "Space"],
  workerPrevious: ["map", "ArrowUp"],
  workerNext: ["map", "ArrowDown"],
  diagramLeft: ["diagram", "ArrowLeft"],
  diagramRight: ["diagram", "ArrowRight"],
  diagramUp: ["diagram", "ArrowUp"],
  diagramDown: ["diagram", "ArrowDown"],
  diagramFineLeft: ["diagram", "Shift+ArrowLeft"],
  diagramFineRight: ["diagram", "Shift+ArrowRight"],
  diagramFineUp: ["diagram", "Shift+ArrowUp"],
  diagramFineDown: ["diagram", "Shift+ArrowDown"],
} satisfies Record<string, [string, ...string[]]>;

export type ShortcutAction = keyof typeof definitions;
type ShortcutScope = (typeof definitions)[ShortcutAction][0] | "terminal";
const actions = Object.keys(definitions) as ShortcutAction[];
const overrides = useDb<Partial<Record<ShortcutAction, string[]>>>("vanta-shortcuts", {});

// These app handlers accepted both Control and Meta before shortcuts were configurable.
const portable = new Set<ShortcutAction>(["sidebarSearch", "chatUndo", "chatRedo", "filesSelectAll", "filesFind", "fileSave"]);
const modifierOrder = ["Ctrl", "Alt", "Shift", "Super"];

function normalizeBinding(binding: string) {
  const keys = binding.split("+");
  const key = keys.pop();
  if (key === "") return binding; // The last key can itself be "+".
  return [...modifierOrder.filter(modifier => keys.includes(modifier)), key].join("+");
}

const defaults = Object.fromEntries(actions.map(action => [action, definitions[action].slice(1).map(normalizeBinding)]));

export function shortcutKeys(action: ShortcutAction) {
  return overrides.value[action] ?? defaults[action];
}

export function effectiveShortcutKeys(action: ShortcutAction) {
  const keys = shortcutKeys(action);
  if (overrides.value[action] || !portable.has(action)) return keys;
  const otherModifier = isMac ? "Ctrl" : "Super";
  return [...keys, ...keys.map(key => normalizeBinding(key.replace(mod, otherModifier)))];
}

export function matchesShortcut(action: ShortcutAction, event: KeyboardEvent) {
  if (event.isComposing || event.defaultPrevented || event.getModifierState("AltGraph")) return false;
  const key = combo(event);
  if (!key) return false;
  if (action === "switchWorkspace" && !overrides.value[action] && event.code === "Backquote") {
    return event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
  }
  return effectiveShortcutKeys(action).includes(key);
}

export function setShortcut(action: ShortcutAction, index: number, key: string) {
  const keys = [...shortcutKeys(action)];
  keys[index] = key;
  overrides.value = { ...overrides.value, [action]: keys };
}

export function resetAppShortcuts() {
  overrides.value = {};
}

const chatScopes = new Set(["chat", "history", "suggestions"]);
const editorScopes = new Set(["code", "save", "localEditor"]);
function overlaps(a: ShortcutScope, b: ShortcutScope) {
  if (a === "global") return !editorScopes.has(b);
  if (b === "global") return !editorScopes.has(a);
  return a === b
    || (chatScopes.has(a) && chatScopes.has(b))
    || (a === "save" && editorScopes.has(b)) || (b === "save" && editorScopes.has(a));
}

export function reservedShortcuts(action?: ShortcutAction, index?: number) {
  const scope = action ? definitions[action][0] : "terminal";
  const appKeys = actions.flatMap(other => {
    if (scope === "terminal" && other === "sidebarSearch") return [];
    if (action !== "commandPalette" && other !== "commandPalette" && !overlaps(scope, definitions[other][0])) return [];
    if (action !== other) return effectiveShortcutKeys(other);
    return shortcutKeys(other).filter((_, slot) => slot !== index);
  });
  const nativeClipboard = scope === "global" || chatScopes.has(scope) || editorScopes.has(scope)
    ? ["Ctrl", "Super"].flatMap(modifier => ["A", "C", "V", "X"].map(key => `${modifier}+${key}`)) : [];
  return [...appKeys, ...nativeClipboard];
}

export function isGlobalShortcut(action: ShortcutAction) {
  return definitions[action][0] === "global";
}

export function isRecordingShortcut(event: KeyboardEvent) {
  return event.target instanceof Element && !!event.target.closest("[data-shortcut-recording]");
}

export function formatShortcut(key: string) {
  return key.replace(/Super\+/g, isMac ? "Cmd+" : "Super+")
    .replace(/Arrow(Left|Right|Up|Down)/g, (_, direction: string) => ({ Left: "←", Right: "→", Up: "↑", Down: "↓" })[direction] ?? direction)
    .replace(/Escape$/, "Esc");
}

export function shortcutLabel(action: ShortcutAction) {
  return shortcutKeys(action).filter(Boolean).map(formatShortcut).join(" / ");
}

export function defaultShortcutLabel(action: ShortcutAction, index: number) {
  return formatShortcut(defaults[action][index] ?? "");
}

export function withShortcut(label: string, action: ShortcutAction) {
  const keys = shortcutLabel(action);
  return keys ? `${label} (${keys})` : label;
}

export function shortcutAria(action: ShortcutAction) {
  return effectiveShortcutKeys(action).filter(Boolean).map(key => key.replace(/Ctrl\+/g, "Control+").replace(/Super\+/g, "Meta+")).join(" ") || undefined;
}
