import { listen } from "@tauri-apps/api/event";
import type { AcpEvent } from "@/types";

const receivers = new Map<number, (event: AcpEvent) => void>();
let ready: Promise<void> | undefined;

/** One Tauri subscription for the lifetime of this WebView. */
export function subscribeRun(run: number, handle: (event: AcpEvent) => void) {
  receivers.set(run, handle);
  ready ??= listen<AcpEvent>("acp-event", ({ payload }) => receivers.get(payload.run)?.(payload))
    .then(() => {}).catch(error => { ready = undefined; throw error; });
  return { ready, unsubscribe: () => receivers.delete(run) };
}
