import type { AgentEntry } from "./agentThreads";
import type { AcpToolCall } from "../types";
import type { UsageReport } from "./tokenUsage";

export type ContextKind = "shell" | "files" | "tools" | "thinking" | "messages" | "history"
  | "instructions" | "skills" | "rules" | "unknown";
type Counts = Partial<Record<ContextKind, number>>;

export interface ContextPoint {
  turn: number;
  used?: number;
  added?: number;
  usage?: UsageReport;
  dominant?: ContextKind;
}

export interface SessionContext {
  turns: number;
  points: ContextPoint[];
  characters: Counts;
  cacheRead: number;
  cacheInput: number;
}

export function emptyContext(): SessionContext {
  return { turns: 0, points: [], characters: {}, cacheRead: 0, cacheInput: 0 };
}

function toolKind(tool: AcpToolCall): ContextKind {
  const input = tool.rawInput as { command?: unknown; path?: unknown; file_path?: unknown } | null;
  const paths = Array.isArray(tool.locations) ? tool.locations.map(l => l?.path) : [];
  const refs = [tool.title, tool.name, input?.path, input?.file_path, input?.command, ...paths];
  if (refs.some(ref => typeof ref === "string" && /\bSKILL\.md\b/i.test(ref))) return "skills";
  if (refs.some(ref => typeof ref === "string" && /\bAGENTS\.md\b/i.test(ref))) return "rules";
  if (tool.kind === "execute" || input?.command || /^(shell|bash|terminal|exec_command)\b/i.test(tool.name || tool.title || "")) return "shell";
  if (["read", "edit", "delete", "move", "search"].includes(tool.kind ?? "") || paths.length || input?.path || input?.file_path) return "files";
  return "tools";
}

// Count text while full tool results are still mounted. Never retain commands,
// attachment bytes, file paths, prompts, or the agent's private metadata.
export function toolLength(tool: AcpToolCall) {
  if (tool.contextLength !== undefined) return tool.contextLength;
  let length = 0;
  for (const part of Array.isArray(tool.content) ? tool.content : []) {
    if (part?.type === "content") length += part.content?.text?.length ?? 0;
    if (part?.type === "diff") length += (part.oldText?.length ?? 0) + (part.newText?.length ?? 0);
  }
  const input = tool.rawInput as { command?: unknown } | null;
  const command = typeof input?.command === "string" ? input.command : tool.title;
  return (command?.length ?? 0) + (length || (typeof tool.rawOutput === "string" ? tool.rawOutput.length : 0));
}

export function addContextTurn(session: SessionContext, prompt: Counts, replies: AgentEntry[],
  used?: number, usage?: UsageReport, reset = false): SessionContext {
  const turn = session.turns + 1;
  const previous = session.points.at(-1)?.used;
  const added = used === undefined || (session.turns && previous === undefined) ? undefined : used - (previous ?? 0);
  const delta = { ...prompt };
  for (const entry of replies) {
    if (entry.role === "tool") {
      const kind = toolKind(entry.tool);
      delta[kind] = (delta[kind] ?? 0) + toolLength(entry.tool);
    } else if (entry.role === "agent" || entry.role === "thought") {
      const kind = entry.role === "agent" ? "messages" : "thinking";
      delta[kind] = (delta[kind] ?? 0) + entry.text.length;
    }
  }
  // When a provider drops context we don't know which older parts survived.
  const characters: Counts = reset || (added ?? 0) < 0 ? {} : { ...session.characters };
  let dominant: ContextKind | undefined;
  for (const key of Object.keys(delta) as ContextKind[]) {
    const length = delta[key] ?? 0;
    if (!length) continue;
    if (!dominant || length > delta[dominant]!) dominant = key;
    characters[key] = (characters[key] ?? 0) + length;
  }
  let { cacheInput, cacheRead } = session;
  if (usage?.cacheRead !== undefined && usage.input !== undefined) {
    // ACP reports uncached input, cache reads, and writes separately.
    cacheRead += usage.cacheRead;
    cacheInput += usage.input + usage.cacheRead + (usage.cacheWrite ?? 0);
  }
  const point = { turn, used, added, usage, dominant };
  return { turns: turn, characters, cacheInput, cacheRead, points: [...session.points.slice(-127), point] };
}

export function contextBreakdown(characters: Counts, used?: number) {
  const weights = (Object.keys(characters) as ContextKind[]).filter(key => characters[key]! > 0);
  const length = weights.reduce((total, key) => total + characters[key]!, 0);
  const estimate = Math.ceil(length / 4);
  const total = used ?? estimate;
  const known = Math.min(total, estimate);
  const rows: { kind: ContextKind; tokens: number }[] = [];
  let cumulative = 0, allocated = 0;
  for (const kind of weights) {
    cumulative += characters[kind]!;
    const next = Math.round(known * cumulative / length);
    if (next > allocated) rows.push({ kind, tokens: next - allocated });
    allocated = next;
  }
  if (total > known) rows.push({ kind: "unknown", tokens: total - known });
  return rows.sort((a, b) => b.tokens - a.tokens);
}
