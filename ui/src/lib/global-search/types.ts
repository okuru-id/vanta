import type { Component } from "vue";
import type { Profile, Phase } from "@/types";
import type { AgentThread } from "@/lib/agentThreads";
import type { TermTab } from "@/lib/split";

export type Kind = "pages" | "ssh" | "vpn" | "local" | "agent" | "threads" | "files" | "snippets" | "vault" | "keys" | "preferences" | "actions" | "orchestrators" | "proxy" | "logs";
export type Scope = Kind | "all" | "help";
export type Operation = "open" | "edit" | "duplicate" | "copy" | "connect" | "disconnect" | "new" | "resume" | "workspace" | "reveal" | "run" | "filter" | "more" | "clear";
export interface FileItem {
  name: string;
  path: string;
  directory?: boolean;
  size?: number;
  modified?: number;
  server?: string;
}
export type FileSide = "local" | "remote";
export interface FileSearchFolder {
  side: FileSide;
  path: string;
  server?: string;
  hidden: boolean;
  token: symbol;
}
export interface FileContext {
  local?: FileSearchFolder;
  remote?: FileSearchFolder;
  items: FileItem[];
}
export interface FileSearchBatch {
  folder: FileSearchFolder;
  items: FileItem[];
  limited: boolean;
}
export interface SearchResult {
  kind: Kind;
  id: string;
  title: string;
  subtitle?: string;
  keywords?: string;
  status?: string;
  online?: boolean;
  icon?: Component;
  primary?: Operation;
  actions?: Operation[];
  disabled?: boolean;
  preview?: Record<string, string | undefined>;
  file?: FileItem;
  scope?: Scope;
  last?: number;
}
export interface Command {
  id: string;
  label: string;
  icon: Component;
  keywords?: string;
  page?: boolean;
  scope?: Scope;
  disabled?: boolean;
  run?: () => void;
}
export interface Resources {
  commands: Command[];
  profiles: Profile[];
  terms: TermTab[];
  threads: AgentThread[];
  currentThread?: AgentThread;
  running: string[];
  preferences: Record<string, string>;
  phase: (profile: Profile) => Phase;
  duration: (id: string) => string;
  lastUsed: Record<string, number>;
  files: FileContext;
  context: string;
}
export interface SearchProvider {
  kind: Kind;
  search: (signal: AbortSignal) => SearchResult[] | Promise<SearchResult[]>;
}
export interface HistoryEntry {
  key: string;
  scope: Scope;
  last: number;
  count: number;
  searched: boolean;
}
export type SearchTarget = { id: string; operation: Operation };
