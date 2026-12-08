import { reactive, shallowReactive } from "vue";
import type { EditorState, Text } from "@codemirror/state";

export interface ThreadFileTab {
  path: string;
  name: string;
  loading: boolean;
  loaded: boolean;
  saving: boolean;
  dirty: boolean;
  error: string;
  notice: string;
  readonly: string;
  initial: string;
  baseline: Text | null;
  editorState: EditorState | null;
  revision: string;
  bom: boolean;
  crlf: boolean;
  mixed: boolean;
}

export interface ThreadFileTabs {
  tabs: ThreadFileTab[];
  active: string;
}

export function newThreadFileTabs(): ThreadFileTabs {
  return reactive({ tabs: [], active: "" });
}

export function newThreadFileTab(path: string, name: string): ThreadFileTab {
  return shallowReactive({
    path, name, loading: false, loaded: false, saving: false, dirty: false,
    error: "", notice: "", readonly: "", initial: "", baseline: null, editorState: null,
    revision: "", bom: false, crlf: false, mixed: false,
  });
}
