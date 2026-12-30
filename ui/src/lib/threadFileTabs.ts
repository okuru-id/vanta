import { reactive, shallowReactive } from "vue";
import type { EditorState, Text } from "@codemirror/state";
import type { HtmlPreviewMode } from "@/lib/htmlPreview";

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
  htmlMode: HtmlPreviewMode;
}

export interface ThreadFileOpenRequest {
  path: string;
  line?: number;
  endLine?: number;
  isDir?: boolean;
  seq: number;
}

export interface ThreadFileTabs {
  tabs: ThreadFileTab[];
  active: string;
  split: string;
  pendingOpen: ThreadFileOpenRequest | null;
}

export interface ThreadSearchFile {
  path: string;
  relativePath: string;
  name: string;
}

export interface ThreadSearchMatch {
  file: ThreadSearchFile;
  line: number;
  column: number;
  endColumn: number;
  preview: string;
}

export interface ThreadSearchResults<T> {
  items: T[];
  truncated: boolean;
}

export function newThreadFileTabs(): ThreadFileTabs {
  return reactive({ tabs: [], active: "", split: "", pendingOpen: null });
}

export function newThreadFileTab(path: string, name: string): ThreadFileTab {
  return shallowReactive({
    path, name, loading: false, loaded: false, saving: false, dirty: false,
    error: "", notice: "", readonly: "", initial: "", baseline: null, editorState: null,
    revision: "", bom: false, crlf: false, mixed: false, htmlMode: "code",
  });
}
