import { ref } from "vue";
import type { AgentEntry } from "./agentThreads";

// Opt-in, per desktop window. Never persisted.
export const remoteSharedIds = ref<string[]>([]);
export const remoteWrites = ref(false);
export const telegramSharedIds = ref<string[]>([]);
export const telegramWrites = ref(false);

export type RemoteAction =
  | { action: "list" }
  | { action: "read"; thread: string }
  | { action: "cancel"; thread: string; operation: string }
  | { action: "reply"; thread: string; text: string }
  | { action: "approve" | "reject"; thread: string; proposal: string };

export function remoteTranscript(entries: readonly AgentEntry[]) {
  const messages: { role: string; text: string }[] = [];
  // Limit work and payload independently of the size of a thread.
  for (let i = entries.length - 1; i >= Math.max(0, entries.length - 250) && messages.length < 25; i--) {
    const item = entries[i];
    if ((item.role === "user" || item.role === "agent") && typeof item.text === "string") {
      messages.push({ role: item.role, text: item.text.length > 1800 ? item.text.slice(0, 1800) + "\n[…]" : item.text });
    }
  }
  return messages.reverse();
}
