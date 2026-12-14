import type { HistoryEntry, Scope } from "./types";

export function remember(history: HistoryEntry[], key: string, scope: Scope, searched: boolean) {
  // Paths, key material, URLs, log references and transient terminal IDs never go to disk.
  if (!/^(pages|preferences|actions|ssh|vpn|agent|threads|snippets|orchestrators):/.test(key)) return history;
  const prev = history.find(h => h.key === key);
  return [{ key, scope, last: Date.now(), count: (prev?.count ?? 0) + 1, searched },
    ...history.filter(h => h.key !== key)].slice(0, 50);
}
