import { shallowReactive } from "vue";
import type { IBuffer } from "@xterm/xterm";

export interface TerminalPasswordRequest {
  session: number;
  terminal: string;
  prompt: string;
  saved: boolean;
  send: (value: string, useSaved: boolean) => Promise<void>;
  focus: () => void;
}

export const passwordRequests = shallowReactive<TerminalPasswordRequest[]>([]);

export function dismissPasswordRequest(request: TerminalPasswordRequest) {
  const index = passwordRequests.indexOf(request);
  if (index >= 0) passwordRequests.splice(index, 1);
}

// Inspect the rendered input line, including soft wraps. ANSI color and cursor
// sequences have already been interpreted by xterm.
export function terminalPasswordPrompt(buffer: IBuffer) {
  if (buffer.type !== "normal") return "";
  let row = buffer.baseY + buffer.cursorY;
  let line = buffer.getLine(row);
  if (!line || line.translateToString(true, buffer.cursorX).trim()) return "";
  let text = line.translateToString(false, 0, buffer.cursorX);
  while (line?.isWrapped && row > 0 && text.length < 1024) {
    line = buffer.getLine(--row);
    text = (line?.translateToString(false) ?? "") + text;
  }
  text = text.trim();
  const prompt = /^(?:\[sudo[^\]]*\]\s*)?(?:(?:enter|masukkan|retype|confirm)\s+)?(?:(?:new|old|current|unix|login)\s+)*(?:password|passphrase|kata sandi|sandi)(?:\s+(?:for|untuk)\s+.+)?\s*:$/i;
  const ssh = /^[^\s']+(?:['’]s)\s+password\s*:$/i;
  return prompt.test(text) || ssh.test(text) ? text : "";
}
