import { diffLines } from "diff";
import type { AcpToolCall, AcpToolContent } from "../types";

type FileDiff = Extract<AcpToolContent, {type: "diff"}>;

export function changedFiles(tools: AcpToolCall[]) {
  const files = new Map<string, FileDiff[]>();
  for (const tool of tools) {
    if (tool.status !== "completed") continue;
    for (const path of tool.diffPaths ?? []) if (!files.has(path)) files.set(path, []);
    for (const d of tool.content ?? []) {
      if (d.type !== "diff") continue;
      const history = files.get(d.path) ?? [];
      const previous = history.at(-1);
      if (previous && previous.newText === d.oldText) history[history.length - 1] = { ...d, oldText: previous.oldText };
      else history.push(d);
      files.set(d.path, history);
    }
    if (["edit", "delete", "move"].includes(tool.kind ?? "")) {
      for (const {path} of tool.locations ?? []) if (!files.has(path)) files.set(path, []);
    }
  }
  return files;
}

export function previewDiff(d: FileDiff) {
  // Bound work on generated files. An unavailable count is preferable to an estimate.
  if ((d.oldText?.length ?? 0) + d.newText.length > 1_000_000) return;
  const parts = diffLines(d.oldText ?? "", d.newText, { timeout: 40 });
  if (!parts) return;
  let added = 0, removed = 0;
  const lines: string[] = [];
  for (const part of parts) {
    if (part.added) added += part.count;
    else if (part.removed) removed += part.count;
    const text = part.value.replace(/\n$/, "").split("\n");
    if (!part.added && !part.removed && text.length > 4) lines.push(...text.slice(0, 2).map(l => "  " + l), "…", ...text.slice(-2).map(l => "  " + l));
    else for (const line of text) lines.push((part.added ? "+ " : part.removed ? "- " : "  ") + line);
  }
  return { added, removed, text: lines.join("\n") };
}
