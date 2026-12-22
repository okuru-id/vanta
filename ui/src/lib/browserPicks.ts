export const PICKS = "\n\n<browser-elements>";

export interface PickDetails {
  label: string;
  url: string;
  kind: string;
  text?: string;
  selector?: string;
  rect?: string;
  html?: string;
  style?: string;
}

export function pickGroupKey(p: Partial<PickDetails>) {
  return `${p.kind ?? "select"}\n${p.label}\n${p.url ?? ""}\n${p.text ?? ""}`;
}

export function formatPick(p: PickDetails) {
  return [
    `- ${p.label} @ ${p.url}`,
    `  kind: ${p.kind}`,
    p.selector && `  selector: ${p.selector}`,
    p.rect && `  rect: ${p.rect}`,
    p.text && `  text: ${p.text.replace(/\s+/g, " ")}`,
    p.html && `  html: ${p.html}`,
    p.style && `  style: ${p.style}`,
  ].filter(Boolean).join("\n");
}

// Keep original positions for raw screenshots, and group order for older threads.
export function splitPicks(text: string) {
  const at = text.indexOf(PICKS);
  const groups = new Map<string, { label: string; count: number; indexes: number[] }>();
  const raw: PickDetails[] = [];
  if (at >= 0) {
    const block = text.slice(at + PICKS.length).split("\n</browser-elements>", 1)[0];
    let cur: PickDetails | undefined;
    let inHtml = false;
    for (const line of block.split("\n")) {
      if (line.startsWith("- ") && (!inHtml || line.includes(" @ "))) {
        const rest = line.slice(2);
        const sep = rest.lastIndexOf(" @ ");
        cur = { label: sep < 0 ? rest : rest.slice(0, sep), url: sep < 0 ? "" : rest.slice(sep + 3), kind: "select" };
        raw.push(cur);
        inHtml = false;
      } else if (cur) {
        const field = /^  (kind|selector|rect|text|html|style):\s*(.*)$/.exec(line);
        if (field && (!inHtml || field[1] === "style")) {
          cur[field[1] as keyof PickDetails] = field[2];
          inHtml = field[1] === "html";
        } else if (inHtml) {
          cur.html += "\n" + line;
        }
      }
    }
    raw.forEach((pick, i) => {
      const key = pickGroupKey(pick);
      const group = groups.get(key);
      if (group) { group.count++; group.indexes.push(i); }
      else groups.set(key, { label: pick.label, count: 1, indexes: [i] });
    });
  }
  return { text: at < 0 ? text : text.slice(0, at), chips: [...groups.values()], raw };
}

export function historyPickChips(entry: { text: string; picks?: string[]; pickIndex?: "raw" }) {
  const { chips, raw } = splitPicks(entry.text);
  return chips.map((chip, index) => {
    const byPosition = entry.pickIndex === "raw";
    const position = byPosition ? chip.indexes.find(i => entry.picks?.[i]) ?? chip.indexes[0] : chip.indexes[0];
    return { ...chip, pick: raw[position], image: entry.picks?.[byPosition ? position : index] };
  });
}
