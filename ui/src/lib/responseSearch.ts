import { h } from "vue";

export interface TextMatch {
  start: number;
  end: number;
}

export interface ResponseHighlights {
  matches: readonly TextMatch[];
  activeStart?: number;
}

export function literalSearch(query: string): RegExp {
  return new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "giu");
}

export function textMatches(text: string, pattern: RegExp): TextMatch[] {
  return Array.from(text.matchAll(pattern), match => ({
    start: match.index,
    end: match.index + match[0].length,
  }));
}

export function firstIntersectingMatch(matches: readonly TextMatch[], offset: number): number {
  let start = 0;
  let end = matches.length;
  while (start < end) {
    const middle = Math.floor((start + end) / 2);
    if (matches[middle].end <= offset) start = middle + 1;
    else end = middle;
  }
  return start;
}

export function renderSearchText(text: string, offset: number, search: ResponseHighlights) {
  const first = firstIntersectingMatch(search.matches, offset);
  const end = offset + text.length;
  if (first === search.matches.length || search.matches[first].start >= end) return text;

  const parts = [];
  let cursor = 0;
  for (let i = first; i < search.matches.length && search.matches[i].start < end; i++) {
    const match = search.matches[i];
    const from = Math.max(0, match.start - offset);
    const to = Math.min(text.length, match.end - offset);
    if (from > cursor) parts.push(text.slice(cursor, from));
    parts.push(h("mark", {
      class: "agent-search-match",
      "data-chat-match": match.start,
      "data-active": match.start === search.activeStart ? "" : undefined,
    }, text.slice(from, to)));
    cursor = to;
  }
  if (cursor < text.length) parts.push(text.slice(cursor));
  return parts;
}

export const displayedCode = (code: string) => code.replace(/\n$/, "");
