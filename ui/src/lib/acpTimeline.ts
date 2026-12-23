import type { AcpToolCall, AcpUpdate } from "../types";
import type { AgentEntry } from "./agentThreads";

/* ACP response presentation.
 *
 * `entries` stays the chronological event log: one entry per message, thought, plan, and tool call
 * (tool calls are updated in place by toolCallId). The view never renders that log directly. It is
 * split into turns, and every turn is folded into one `TurnActivity` summary that aggregates its
 * internal work regardless of arrival order. Assistant messages, plans, reports, notes, and tool
 * images stay as their own rows so real message boundaries survive. */

export type Activity = "exploring" | "reading" | "searching" | "editing" | "executing" | "validating";
export type ActivityCategory = "thinking" | "reading" | "searching" | "executing" | "editing";
export const CATEGORIES: readonly ActivityCategory[] = ["thinking", "reading", "searching", "executing", "editing"];

export function activityOf(tool: AcpToolCall): Activity {
  const raw = tool.rawInput as { command?: unknown; cmd?: unknown } | null;
  const command = raw?.command ?? raw?.cmd;
  const line = Array.isArray(command) ? command.join(" ") : typeof command === "string" ? command : tool.name || tool.title || "";
  const label = line.toLowerCase().trim().replace(/^(?:\S*\/)?(?:ba|z)?sh\s+-[a-z]*c\s+['"]?/, "");
  if (tool.kind === "execute" || !tool.kind || tool.kind === "other") {
    const program = label.replace(/^(?:\S+\/)/, "");
    const check = /^(?:(?:npm|pnpm|yarn|bun)\s+(?:--(?:prefix|dir)\s+\S+\s+)?(?:run\s+)?(?:build|typecheck|lint|test)|cargo\s+(?:test|check|build|clippy)|go test|pytest|vitest|tsc|vue-tsc)\b/;
    if (check.test(program)) return "validating";
    if (/^(?:rg|grep|search)(?:\b|_)/.test(program)) return "searching";
    if (/^(?:ls|find|tree|list|git status)(?:\b|_)/.test(program)) return "exploring";
    if (/^(?:cat|head|tail|read)(?:\b|_)/.test(program)) return "reading";
    if (/^(?:write|edit|delete|move|apply_patch)(?:\b|_)/.test(program)) return "editing";
    if (command != null) return "executing";
  }
  switch (tool.kind) {
    case "read": case "fetch": return "reading";
    case "search": return "searching";
    case "edit": case "delete": case "move": return "editing";
    case "execute": return "executing";
    default: return "exploring";
  }
}

/** Five user-facing categories. Exploring belongs to searching; validation commands are commands. */
export function categoryOf(tool: AcpToolCall): ActivityCategory {
  if (tool.kind === "think") return "thinking";
  switch (activityOf(tool)) {
    case "reading": return "reading";
    case "editing": return "editing";
    case "executing": case "validating": return "executing";
    default: return "searching";
  }
}

export function normalizeResponse(update?: AcpUpdate, protocolVersion = 1) {
  if (protocolVersion !== 1) return;
  switch (update?.sessionUpdate) {
    case "agent_message_chunk": case "agent_thought_chunk":
      if (update.content?.text) return { role: update.sessionUpdate === "agent_message_chunk" ? "agent" as const : "thought" as const, text: update.content.text, id: update.messageId };
      break;
    case "tool_call": case "tool_call_update":
      if (update.toolCallId) return { role: "tool" as const, tool: update };
  }
}

/** Merge a tool_call or tool_call_update into the current turn. Empty fields mean "unchanged";
 *  an update that arrives before its tool_call creates the entry, and the later tool_call fills it. */
export function upsertTool(entries: AgentEntry[], from: number, change: AcpToolCall): { index: number; tool: AcpToolCall } {
  const fields = Object.fromEntries(Object.entries(change).filter(([k, v]) =>
    v != null && !["sessionUpdate", "pendingCard", "detailIndex", "hasImage", "diffPaths", "contextLength"].includes(k),
  ));
  for (let i = entries.length - 1; i >= from; i--) {
    const e = entries[i];
    if (e.role === "tool" && e.tool.toolCallId === change.toolCallId) {
      return { index: i, tool: Object.assign(e.tool, fields) };
    }
  }
  const tool = { ...fields, toolCallId: change.toolCallId };
  entries.push({ role: "tool", tool });
  return { index: entries.length - 1, tool };
}

export const finished = (status?: string | null) => status === "completed" || status === "failed" || status === "cancelled";

export function toolHasImage(tool: AcpToolCall) {
  return tool.hasImage || (tool.content ?? []).some(b => b.type === "content" && b.content?.type === "image" && !!b.content.data);
}

/** Light card for a saved tool in the running turn, like `history_card` in db.rs. The id stays so
 *  a late update still finds it; the full result is read back through `detailIndex`. */
export function toolCard(tool: AcpToolCall, detailIndex: number, contextLength: number): AcpToolCall {
  const raw = tool.rawInput && typeof tool.rawInput === "object" ? tool.rawInput as Record<string, unknown> : {};
  const rawInput: Record<string, string> = {};
  for (const key of ["command", "cmd", "path", "file_path"]) {
    const value = Array.isArray(raw[key]) ? raw[key].slice(0, 12).join(" ") : raw[key];
    if (typeof value === "string") rawInput[key] = value.slice(0, 512);
  }
  const exitCode = validationExit(tool);
  const diffPaths = (tool.content ?? []).flatMap(b => b.type === "diff" ? [b.path] : []);
  return {
    toolCallId: tool.toolCallId, kind: tool.kind, name: tool.name, status: tool.status, locations: tool.locations,
    title: tool.title?.slice(0, 512), detailIndex, contextLength, hasImage: toolHasImage(tool),
    ...(Object.keys(rawInput).length && { rawInput }),
    ...(exitCode !== undefined && { rawOutput: { exitCode } }),
    ...(diffPaths.length && { diffPaths }),
  };
}

type Execution = Extract<AgentEntry, { role: "execution" }>;

/** A turn's range in `entries`: [start, end). `execution` is the completion record, when present. */
export interface TurnSegment {
  start: number;
  end: number;
  execution?: { entry: Execution; index: number };
}

/** Split the log into turns. A user message closes the previous turn; a turn starts after it, or
 *  at the start recorded by the completion entry (report-driven turns have no user message), or at
 *  the live turn's start. The completion entry closes its turn. Entries between turns (system
 *  notes, reports) form segments without activity. */
export function turnSegments(entries: AgentEntry[], liveStart = -1): TurnSegment[] {
  const starts = new Set<number>();
  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    if (e.role === "execution" && e.start <= i) starts.add(e.start);
  }
  if (liveStart >= 0) starts.add(liveStart);
  const segments: TurnSegment[] = [];
  let current: TurnSegment | undefined;
  const close = (at: number) => {
    if (current && (current.end = at) > current.start) segments.push(current);
    current = undefined;
  };
  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    if (e.role === "user") { close(i); continue; }
    if (starts.has(i) && current?.start !== i) close(i);
    current ??= { start: i, end: i };
    if (e.role === "execution") {
      current.execution = { entry: e, index: i };
      close(i + 1);
    }
  }
  close(entries.length);
  if (liveStart >= entries.length) segments.push({ start: liveStart, end: liveStart });
  return segments;
}

export interface ActivityItem {
  /** Entry index: stable identity for the chronological timeline and mention navigation. */
  index: number;
  category: ActivityCategory;
  tool?: AcpToolCall;
  thought?: string;
}

export interface TurnActivity extends TurnSegment {
  /** Session-scoped identity; expansion state is stored under this key. */
  key: string;
  live: boolean;
  /** Chronological order, independent of category. */
  items: ActivityItem[];
  categories: Record<ActivityCategory, ActivityItem[]>;
  tools: AcpToolCall[];
  running: number;
  failed: ActivityItem[];
  /** The newest unfinished tool, else the newest activity. */
  current?: ActivityItem;
  /** Role of the newest entry in the turn, used for the live "writing response" label. */
  lastRole?: AgentEntry["role"];
}

export function aggregateTurn(entries: AgentEntry[], segment: TurnSegment, scope: string, live = false): TurnActivity {
  const categories = Object.fromEntries(CATEGORIES.map(c => [c, [] as ActivityItem[]])) as Record<ActivityCategory, ActivityItem[]>;
  const items: ActivityItem[] = [];
  const tools: AcpToolCall[] = [];
  const failed: ActivityItem[] = [];
  let running = 0;
  let current: ActivityItem | undefined;
  let lastRole: AgentEntry["role"] | undefined;
  for (let i = segment.start; i < segment.end; i++) {
    const e = entries[i];
    if (e.role !== "execution") lastRole = e.role;
    let item: ActivityItem;
    if (e.role === "thought") {
      if (!e.text.trim()) continue;
      item = { index: i, category: "thinking", thought: e.text };
    } else if (e.role === "tool") {
      item = { index: i, category: categoryOf(e.tool), tool: e.tool };
      tools.push(e.tool);
      if (e.tool.status === "failed") failed.push(item);
      if (!finished(e.tool.status)) {
        running++;
        current = item;
      }
    } else continue;
    items.push(item);
    categories[item.category].push(item);
  }
  if (!running) current = items.at(-1);
  return { ...segment, key: `${scope}:${segment.start}`, live, items, categories, tools, running, failed, current, lastRole };
}

export type ConversationRow =
  | { kind: "turn"; key: string; turn: TurnActivity }
  | { kind: "entry"; key: string; entry: AgentEntry; i: number; turn?: TurnActivity };

/** Rows to render from `from`: a finished turn keeps its summary above the reply. The
 *  running turn shows it last, so auto-scroll always leaves the working status in view.
 *  Thoughts and tool calls are grouped in the
 *  summary, with tool images left inline. A turn cut by pagination is aggregated whole. */
export function conversationRows(entries: AgentEntry[], segments: TurnSegment[], options: { from?: number; to?: number; scope?: string; liveStart?: number } = {}) {
  const { from = 0, to = entries.length, scope = "", liveStart = -1 } = options;
  const rows: ConversationRow[] = [];
  // Segments are sorted and disjoint. Seek directly to the render window
  // instead of allocating a map of the full history on every stream update.
  let next = 0, high = segments.length;
  while (next < high) {
    const mid = Math.floor((next + high) / 2);
    if (segments[mid].start < from) next = mid + 1;
    else high = mid;
  }
  let turn: TurnActivity | undefined;
  const open = (segment: TurnSegment) => {
    turn = aggregateTurn(entries, segment, scope, segment.start === liveStart);
    if (!turn.items.length && !turn.execution && !turn.live) return;
    rows.push({ kind: "turn", key: `turn:${turn.key}`, turn });
  };
  const cut = segments[next - 1];
  if (cut && cut.end > from) open(cut);
  for (let i = from; i < to; i++) {
    if (turn && i >= turn.end) turn = undefined;
    if (segments[next]?.start === i) open(segments[next++]);
    const entry = entries[i];
    if (entry.role === "thought") continue;
    if (entry.role === "tool" && !toolHasImage(entry.tool)) continue;
    rows.push({ kind: "entry", key: String(i), entry, i, turn });
  }
  const pending = segments[next];
  if (pending?.start === entries.length && to === entries.length) open(pending);
  if (to === entries.length) {
    const live = rows.findIndex(row => row.kind === "turn" && row.turn.live);
    if (live >= 0) rows.push(...rows.splice(live, 1));
  }
  return rows;
}

function isVisibleEntry(entry: AgentEntry): boolean {
  if (entry.role === "thought") return false;
  if (entry.role === "tool") return toolHasImage(entry.tool);
  if (entry.role === "agent") return !!entry.text;
  if (entry.role === "plan") return entry.plan.length > 0;
  return true;
}

function segmentHasTurnHeader(entries: AgentEntry[], segment: TurnSegment, liveStart = -1): boolean {
  if (segment.execution || segment.start === liveStart) return true;
  for (let i = segment.start; i < segment.end; i++) {
    const e = entries[i];
    if (e.role === "tool" || (e.role === "thought" && !!e.text.trim())) return true;
  }
  return false;
}

/** Count visible conversation rows within `[from, to)` (turn activity headers + rendered entries). */
export function countVisibleRows(
  entries: AgentEntry[],
  segments: TurnSegment[],
  from = 0,
  to = entries.length,
  liveStart = -1,
): number {
  const start = Math.max(0, Math.min(from, entries.length));
  const end = Math.max(start, Math.min(to, entries.length));
  if (start >= end) return 0;
  let count = 0;
  for (const seg of segments) {
    if (seg.end <= start) continue;
    if (seg.start >= end) break;
    if (segmentHasTurnHeader(entries, seg, liveStart)) count++;
  }
  for (let i = start; i < end; i++) {
    if (isVisibleEntry(entries[i])) count++;
  }
  return count;
}

/** Walk backwards from `before` (exclusive) to find an entry index revealing at least `targetRows`
 *  visible rows, aligned to turn boundaries (except inside very long turns) so lazy loading never lands mid-turn with zero new
 *  visible rows or detaches a turn from its preceding user prompt. */
export function historyWindowStart(
  entries: AgentEntry[],
  segments: TurnSegment[],
  before: number,
  targetRows: number,
  liveStart = -1,
): number {
  let cursor = Math.max(0, Math.min(before, entries.length));
  if (cursor <= 0 || targetRows <= 0) return cursor;
  let segIdx = segments.length - 1;
  let count = 0;
  while (cursor > 0 && count < targetRows) {
    while (segIdx >= 0 && segments[segIdx].start >= cursor) segIdx--;
    const seg = segIdx >= 0 ? segments[segIdx] : undefined;
    if (seg && seg.start < cursor && cursor <= seg.end) {
      const segEnd = Math.min(seg.end, cursor);
      if (cursor >= seg.end && segmentHasTurnHeader(entries, seg, liveStart)) count++;
      const visible: number[] = [];
      for (let i = seg.start; i < segEnd; i++) {
        if (isVisibleEntry(entries[i])) visible.push(i);
      }
      // One turn can hold hundreds of messages. Cut it in whole pages counted from its start,
      // so the window moves once per page instead of on every streamed message.
      if (visible.length > targetRows * 2) return visible[(Math.ceil(visible.length / targetRows) - 2) * targetRows];
      count += visible.length;
      cursor = seg.start;
    } else {
      cursor--;
      if (isVisibleEntry(entries[cursor])) count++;
    }
  }
  if (cursor > 0 && entries[cursor - 1]?.role === "user") cursor--;
  return cursor;
}

/** Align an entry index to the start of its enclosing turn (including its preceding user prompt). */
export function turnStartFor(entries: AgentEntry[], segments: TurnSegment[], index: number): number {
  const clamped = Math.max(0, Math.min(index, entries.length));
  const seg = segments.find(s => s.start <= clamped && clamped < s.end);
  const start = seg ? seg.start : clamped;
  if (seg && start > 0 && entries[start - 1]?.role === "user") return start - 1;
  return start;
}

/** Scrollbar markers: each user message plus one marker per turn (its final assistant message).
 * Callers can read text separately to observe edits without subscribing to every log entry. */
export function turnMarks(entries: AgentEntry[], segments: TurnSegment[], textAt = (i: number) => {
  const entry = entries[i];
  return entry.role === "user" || entry.role === "agent" ? entry.text : "";
}) {
  const marks: { i: number; user: boolean; text: string }[] = [];
  let s = 0;
  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    if (e.role === "user") {
      const text = textAt(i).trim();
      if (text) marks.push({ i, user: true, text });
    }
    const segment = segments[s];
    if (segment && i === segment.end - 1) {
      for (let j = segment.end - 1; j >= segment.start; j--) {
        if (entries[j].role !== "agent") continue;
        const text = textAt(j).trim();
        if (!text) continue;
        marks.push({ i: j, user: false, text });
        break;
      }
      s++;
    }
  }
  return marks;
}

/** Most scroll frames stay in the same message. Only measure its boundaries
 * then fall back to a binary search for larger jumps. */
export function readingMarkIndex(
  marks: readonly { i: number }[], previous: number, from: number, to: number,
  passedLine: (entry: number) => boolean,
) {
  const passed = (index: number) => {
    const entry = marks[index].i;
    return entry < from || (entry < to && passedLine(entry));
  };
  let lo = 0, hi = marks.length;
  if (previous >= 0 && previous < hi) {
    if (!passed(previous)) hi = previous;
    else if (previous + 1 === hi || !passed(previous + 1)) return previous;
    else lo = previous + 2;
  }
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (passed(mid)) lo = mid + 1;
    else hi = mid;
  }
  return marks.length ? Math.max(0, lo - 1) : -1;
}

export function validationExit(tool: AcpToolCall) {
  const raw = tool.rawOutput as { exitCode?: unknown; exit_code?: unknown } | null;
  const code = raw?.exitCode ?? raw?.exit_code;
  return typeof code === "number" ? code : undefined;
}

/** Validation results as reported by the provider. Unknown stays unknown: no exit code and no
 *  terminal status means the check is not counted as passed. */
export function validationResults(tools: AcpToolCall[]) {
  return tools.filter(tool => activityOf(tool) === "validating").map(tool => {
    const exit = validationExit(tool);
    const passed = exit !== undefined ? exit === 0 : tool.status === "failed" ? false : undefined;
    return { tool, exit, passed };
  });
}

/** Mirror historyWindowStart without splitting a turn or leaving its user prompt alone. */
export function historyWindowEnd(entries: AgentEntry[], segments: TurnSegment[], from: number, targetRows: number, liveStart = -1) {
  let cursor = from;
  let count = 0;
  let s = 0;
  while (cursor < entries.length && count < targetRows) {
    while (s < segments.length && segments[s].end <= cursor) s++;
    const seg = segments[s];
    if (entries[cursor].role === "user") { count++; cursor++; }
    if (seg && seg.start <= cursor && cursor < seg.end) {
      if (segmentHasTurnHeader(entries, seg, liveStart)) count++;
      // Finish the turn, unless it is so long that later rows should wait for scrolling.
      while (cursor < seg.end && count < targetRows * 2) {
        if (isVisibleEntry(entries[cursor])) count++;
        cursor++;
      }
    } else if (cursor < entries.length && entries[cursor].role !== "user") {
      if (isVisibleEntry(entries[cursor])) count++;
      cursor++;
    }
  }
  return cursor;
}
