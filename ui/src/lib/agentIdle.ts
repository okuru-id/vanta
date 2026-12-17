const IDLE_MS = 120_000;
const MAX_IDLE = 2;
const SESSION_IDLE_MS = 60_000;

/** Track only disposable chats. The selected family has its own tray grace period. */
export function idleCandidates(
  since: Map<string, number>, opened: Set<string>, protectedIds: Set<string>,
  selectedFamily: Set<string>, inTray: boolean, deepSleep: boolean, now: number,
  running: (id: string) => boolean = () => false,
) {
  const background: string[] = [];
  const release: string[] = [];
  for (const id of since.keys()) if (!opened.has(id)) since.delete(id);
  for (const id of opened) {
    const selected = selectedFamily.has(id);
    if (protectedIds.has(id) || (selected && !inTray)) {
      since.delete(id);
      continue;
    }
    if (!since.has(id)) since.set(id, now);
    if (selected && !deepSleep) continue;
    const timeout = !selected && running(id) ? SESSION_IDLE_MS : IDLE_MS;
    if (now - since.get(id)! >= timeout) release.push(id);
    else if (!selected) background.push(id);
  }
  background.sort((a, b) => since.get(a)! - since.get(b)!);
  // Retain at most one warm CLI within the existing two-chat cache.
  const recent = background.slice(-MAX_IDLE);
  return release.concat(background.slice(0, -MAX_IDLE), recent.filter(running).slice(0, -1));
}
