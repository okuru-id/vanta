import type { Layer } from "./studio";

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
  actions: Map<string, CursorActivity>;
}
