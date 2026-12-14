const pendingStreams = new Set<() => void>();

export function flushStreams() {
  for (const flush of pendingStreams) flush();
}

/** Coalesce adjacent text only. A boundary (tool, plan, permission, end)
 * must flush synchronously so the transcript retains the original order. */
export function textStream(commit: (role: "agent" | "thought", text: string, id?: string) => void) {
  let pending: { role: "agent" | "thought"; text: string; id?: string } | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;
  function flush() {
    if (!pending) return;
    pendingStreams.delete(flush);
    clearTimeout(timer);
    const { role, text, id } = pending;
    pending = undefined;
    commit(role, text, id);
  }
  function push(role: "agent" | "thought", text: string, id?: string) {
    if (pending && pending.role === role && pending.id === id) {
      pending.text += text;
      return;
    }
    flush();
    pending = { role, text, id };
    pendingStreams.add(flush);
    timer = setTimeout(flush, 50);
  }
  return { push, flush };
}
