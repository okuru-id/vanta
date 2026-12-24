import type { HistoryEntry, Scope, SearchResult } from "./types";

export const prefixes: Record<string, Scope> = {
  ">": "actions", "@": "agent", "#": "vpn", "/": "files", ":": "snippets", "?": "help",
};
export function parseQuery(input: string, tab: Scope) {
  const value = input.trimStart();
  const prefix = prefixes[value[0]];
  const escaped = value[0] === "\\" && prefixes[value[1]];
  return { scope: prefix || tab, text: value.slice(prefix || escaped ? 1 : 0).trim(), prefix: prefix ? value[0] : "" };
}
export const keyOf = (r: SearchResult) => r.kind + ":" + r.id;
export const inScope = (scope: Scope, kind: string) =>
  scope === "all" || scope === kind || (scope === "agent" && kind === "threads") ||
  (scope === "actions" && (kind === "pages" || kind === "preferences"));

export const normalize = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
// Titles can originate in a thread prompt. Drop credential-like labels before indexing.
export function safeLabel(value: string) {
  if (/\b[A-Z_][A-Z_0-9]{2,}\s*=\s*\S/.test(value)) return false;
  if (/\b\w*(?:password|passwd|token|secret|api[_-]?key|private[_-]?key)\s*[:=]\s*\S/i.test(value)) return false;
  if (/\b(?:bearer|basic)\s+[a-z0-9._+/=-]{8,}|[a-z]+:\/\/[^\s/]+:[^\s/]+@/i.test(value)) return false;
  return !/-----BEGIN [A-Z ]*PRIVATE KEY-----|\b(?:sk-|gh[pousr]_|github_pat_)[a-z0-9_-]{12,}/i.test(value);
}
export function indexItem(item: SearchResult) {
  return { item, key: keyOf(item), fields: [item.title, item.subtitle, item.keywords]
    .filter((s): s is string => !!s).map(normalize) };
}

// Lower scores win. Fuzzy matches reward adjacent characters and short gaps.
function score(text: string, query: string, fuzzy = true) {
  if (text === query) return 0;
  const start = text.indexOf(query);
  if (start === 0) return 1000;
  if (start > 0) return 2000 + Math.min(start, 99);
  if (!fuzzy) return Infinity;
  let pos = 0, first = -1;
  for (const char of query) {
    const at = text.indexOf(char, pos);
    if (at < 0) return Infinity;
    if (first === -1) first = at;
    pos = at + char.length;
  }
  return 3000 + Math.min(299, pos - first - query.length);
}

export function highlight(value: string, query: string) {
  const text = normalize(value), needle = normalize(query);
  if (!needle || !Number.isFinite(score(text, needle))) return [{ text: value, match: false }];
  const hits = new Set<number>();
  let pos = Math.max(0, text.indexOf(needle));
  for (const char of needle) {
    const at = text.indexOf(char, pos);
    hits.add(at);
    pos = at + char.length;
  }
  const parts: { text: string; match: boolean }[] = [];
  let offset = 0;
  for (const char of value) {
    const length = normalize(char).length;
    const prev = parts[parts.length - 1];
    const match = length ? hits.has(offset) : !!prev?.match;
    if (prev?.match === match) prev.text += char;
    else parts.push({ text: char, match });
    offset += length;
  }
  return parts;
}

export function rank(index: ReturnType<typeof indexItem>[], query: string, scope: Scope, context: string, history: HistoryEntry[]) {
  const q = normalize(query);
  const usage = new Map(history.map(h => [h.key, h]));
  const matches = [];
  const seen = new Set<string>();
  for (const { item, key, fields } of index) {
    if (!inScope(scope, item.kind) || seen.has(key)) continue;
    let best = q ? Infinity : 0;
    if (q) for (let i = 0; i < fields.length; i++) {
      // Daftar kata kunci yang panjang cocok secara fuzzy dengan hampir semua kueri.
      best = Math.min(best, score(fields[i], q, i < 2) + i * 300);
    }
    if (!Number.isFinite(best)) continue;
    seen.add(key);
    const h = usage.get(key);
    matches.push({ item, key, best, count: h?.count ?? 0, last: Math.max(h?.last ?? 0, item.last ?? 0),
      local: Number(item.kind === context || (context === "agent" && item.kind === "threads")) });
  }
  if (!q && scope === "actions") {
    // Keep the established command order, followed by navigation and preferences.
    return matches.sort((a,b) => Number(b.item.kind === "actions") - Number(a.item.kind === "actions")).map(m => m.item);
  }
  return matches.sort((a, b) => a.best - b.best || b.count - a.count || b.last - a.last || b.local - a.local ||
    a.item.title.localeCompare(b.item.title) || a.key.localeCompare(b.key)).map(m => m.item);
}

export function groupResults(rows: SearchResult[], best: boolean) {
  const groups = new Map<string, SearchResult[]>();
  const first = best ? rows.find(r => !r.disabled) : undefined;
  if (first) groups.set("best", [first]);
  for (const row of rows) {
    if (row === first) continue;
    if (!groups.has(row.kind)) groups.set(row.kind, []);
    groups.get(row.kind)!.push(row);
  }
  return groups;
}

// Results are immutable projections. A changed source creates a new result object.
export function createIndexer() {
  const indexed = new WeakMap<SearchResult, ReturnType<typeof indexItem>>();
  return (item: SearchResult) => {
    const cached = indexed.get(item);
    if (cached) return cached;
    if (!safeLabel(item.title) || !safeLabel(item.subtitle ?? "") || !safeLabel(item.keywords ?? "")) return;
    const entry = indexItem(item);
    indexed.set(item, entry);
    return entry;
  };
}
