import { shallowReactive } from "vue";
import type { StudioRequest } from "./studioAgent";

// KeepAlive retains one editor per project for the lifetime of AgentWorkspace.
// Closing a panel only changes visibility. Access still requires a live turn.
export function studioSessions<Editor extends { target: { project: string } }>() {
  const open = shallowReactive(new Set<string>());
  const editors = new Map<string, Editor>();

  function forTurn(request: StudioRequest | undefined, locked: boolean, expires: number) {
    const editor = request && editors.get(request.project);
    if (locked || !(Date.now() < expires) || !request || !editor || editor.target.project !== request.project) {
      throw new Error("Studio tools require an active Studio prompt in this thread and its original editor.");
    }
    return { request, editor };
  }

  return { open, editors, forTurn };
}
