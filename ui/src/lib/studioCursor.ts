import type { Box, Layer, SceneItem } from "./studio";

export function layerActivity(before: Layer | undefined, after: Layer) {
  if (!before) return after.instance || after.component ? "component" : after.kind;
  if (before.text !== after.text || before.instance?.texts !== after.instance?.texts ||
      before.fontSize !== after.fontSize || before.fontFamily !== after.fontFamily ||
      before.fontWeight !== after.fontWeight || before.italic !== after.italic || before.underline !== after.underline ||
      before.lineHeight !== after.lineHeight || before.letterSpacing !== after.letterSpacing || before.textAlign !== after.textAlign) return "text";
  if (before.autoLayout !== after.autoLayout || before.parent !== after.parent) return "layout";
  if (before.width !== after.width || before.height !== after.height) return "resize";
  if (before.x !== after.x || before.y !== after.y) return "move";
  if (before.rotation !== after.rotation) return "rotate";
  if (before.fill !== after.fill || before.stroke !== after.stroke || before.gradient !== after.gradient ||
      before.shadow !== after.shadow || before.fillOpacity !== after.fillOpacity) return "paint";
  return "edit";
}

export type CursorActivity = ReturnType<typeof layerActivity> | "delete" | "read" | "capture" | "code" | "working";
export interface CursorEdit {
  ids: string[];
  added: string[];
  // World geometry and paint before the batch, for layers that already existed.
  before: Map<string, SceneItem>;
  actions: Map<string, CursorActivity>;
}

const moved = (a: Box, b: Box) => a.x !== b.x || a.y !== b.y || a.width !== b.width || a.height !== b.height ||
  (a.rotation ?? 0) !== (b.rotation ?? 0);

// One step per edited layer, containers first. Instance contents and layers shifted
// by the edit play with their closest edited ancestor. Large batches share steps.
export interface CursorStep { ids: string[]; members: string[] }
export function planSteps(edit: CursorEdit, items: SceneItem[], limit = 40): CursorStep[] {
  const scene = new Map(items.map(item => [item.id, item]));
  const ids = edit.ids.filter(id => scene.has(id));
  if (!ids.length) return [];
  const size = Math.ceil(ids.length / limit);
  const steps: CursorStep[] = [];
  const owner = new Map<string, CursorStep>();
  ids.forEach((id, index) => {
    if (index % size === 0) steps.push({ ids: [], members: [] });
    const step = steps[steps.length - 1];
    step.ids.push(id);
    owner.set(id, step);
  });
  const added = new Set(edit.added);
  for (const item of items) {
    const before = edit.before.get(item.id);
    if (!owner.has(item.id) && !added.has(item.id) && (!before || !moved(before, item))) continue;
    let ancestor: SceneItem | undefined = item;
    while (ancestor && !owner.has(ancestor.id)) ancestor = ancestor.parent ? scene.get(ancestor.parent) : undefined;
    (ancestor ? owner.get(ancestor.id)! : steps[0]).members.push(item.id);
  }
  return steps;
}

// Text appears line by line. Returns the caret and the visible area, as fractions of the box.
export function typing(progress: number, lines: number) {
  const total = Math.max(0, Math.min(1, progress)) * lines;
  const row = Math.min(lines - 1, Math.floor(total));
  const x = total - row, top = row / lines, bottom = (row + 1) / lines;
  const pc = (n: number) => Number((n * 100).toFixed(3)) + "%";
  return { x, y: (top + bottom) / 2,
    clip: `polygon(0% 0%, 100% 0%, 100% ${pc(top)}, ${pc(x)} ${pc(top)}, ${pc(x)} ${pc(bottom)}, 0% ${pc(bottom)})` };
}
