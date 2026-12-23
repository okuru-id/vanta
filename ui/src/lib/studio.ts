import type { FONTS } from "./theme";

export type ShapeKind = "line" | "arrow" | "doubleArrow" | "chevron" | "triangle" | "diamond" | "pentagon" | "hexagon" | "octagon" | "star" | "cross" | "callout" | "tooltip" | "tag" | "bookmark" | "ribbon";
export type Kind = ShapeKind | "frame" | "rectangle" | "ellipse" | "text" | "group";
export interface Point { x: number; y: number }
export interface Box extends Point { width: number; height: number; rotation?: number }
export interface View extends Point { scale: number }
export type SizeMode = "fixed" | "hug" | "fill";
export type MeasureText = (item: Layer) => { width: number; height: number };
export type Alignment = "start" | "center" | "end";
export interface AutoLayout {
  direction: Axis;
  gap: number;
  paddingX: number;
  paddingY: number;
  justify: Alignment | "space-between";
  align: Alignment;
  wrap: boolean;
}
export interface Stroke { color: string; width: number; style: "solid" | "dashed" | "dotted"; enabled?: boolean }
export interface Shadow extends Point { color: string; blur: number; opacity: number; enabled?: boolean }
export interface StudioImage {
  assetId: string;
  name: string;
  format: "png" | "jpeg" | "webp" | "svg" | "lucide";
  width: number;
  height: number;
  mode: "fit" | "cover" | "crop";
  // Zoom relative to Cover and position within the available overflow, in percent.
  crop?: { zoom: number; x: number; y: number };
}
export interface StudioInstance {
  mainId: string;
  overrides?: (keyof Layer)[];
  texts?: Record<string, string>;
}
export interface Layer extends Box {
  id: string;
  kind: Kind;
  name: string;
  fill: string;
  image?: StudioImage;
  fillOpacity?: number;
  gradient?: { type: "linear" | "radial"; end: string; angle: number };
  stroke?: Stroke;
  shadow?: Shadow;
  radius: number;
  fontSize: number;
  fontFamily?: keyof typeof FONTS;
  fontWeight?: number;
  italic?: boolean;
  underline?: boolean;
  lineHeight?: number;
  letterSpacing?: number;
  textAlign?: "left" | "center" | "right" | "justify";
  text: string;
  autoLayout?: AutoLayout;
  widthMode?: SizeMode;
  heightMode?: SizeMode;
  parent?: string;
  locked?: boolean;
  hidden?: boolean;
  component?: { family: string; variant: string };
  instance?: StudioInstance;
  // Same child across variants and instance refreshes, independent of its canvas ID.
  slot?: string;
  colorStyleId?: string;
  textStyleId?: string;
}
export type ColorStyle = Pick<Layer, "fill" | "gradient" | "fillOpacity">;
export type TypographyStyle = Pick<Layer, "fontSize" | "fontFamily" | "fontWeight" | "italic" | "underline" |
  "lineHeight" | "letterSpacing" | "textAlign">;
export type StudioStyle = { id: string; name: string } & (
  { kind: "color"; value: ColorStyle } | { kind: "typography"; value: TypographyStyle }
);
export interface SceneItem extends Layer {
  depth: number;
  blocked: boolean;
  concealed: boolean;
  inFlow: boolean;
  outerGroup?: string;
  instanceRoot?: string;
}
export type Axis = "x" | "y";
export type Handle = "nw" | "n" | "ne" | "e" | "se" | "s" | "sw" | "w";
export interface Guides { x?: number; y?: number }

export function layer(kind: Kind, name: string, x: number, y: number, parent?: string): Layer {
  const [width, height, fill] = ({
    frame: [390, 844, "#ffffff"],
    rectangle: [160, 88, "#6366f1"],
    line: [160, 2, "#6366f1"],
    arrow: [160, 12, "#6366f1"],
    doubleArrow: [180, 12, "#6366f1"],
    chevron: [96, 112, "#6366f1"],
    triangle: [120, 104, "#6366f1"],
    diamond: [112, 112, "#6366f1"],
    pentagon: [116, 110, "#6366f1"],
    hexagon: [120, 104, "#6366f1"],
    octagon: [112, 112, "#6366f1"],
    star: [120, 114, "#6366f1"],
    cross: [104, 104, "#6366f1"],
    tooltip: [160, 64, "#334155"],
    tag: [112, 48, "#6366f1"],
    bookmark: [48, 76, "#6366f1"],
    ribbon: [160, 48, "#6366f1"],
    callout: [160, 112, "#6366f1"],
    ellipse: [100, 100, "#14b8a6"],
    text: [180, 40, "#222538"],
    group: [1, 1, "transparent"],
  } as const)[kind];
  return { id: crypto.randomUUID(), kind, name, x, y, parent, width, height, fill,
    radius: kind === "rectangle" ? 12 : 0, fontSize: 24, text: name };
}

export const center = (box: Box) => ({ x: box.x + box.width / 2, y: box.y + box.height / 2 });
const round = (n: number) => Math.round(n * 10000) / 10000;
export const angle = (degrees: number) => ((round(degrees) % 360) + 360) % 360;
export function rotate(point: Point, degrees: number): Point {
  const rad = degrees * Math.PI / 180;
  const cos = Math.cos(rad), sin = Math.sin(rad);
  return { x: point.x * cos - point.y * sin, y: point.x * sin + point.y * cos };
}

function around(point: Point, pivot: Point, degrees: number) {
  const d = rotate({ x: point.x - pivot.x, y: point.y - pivot.y }, degrees);
  return { x: pivot.x + d.x, y: pivot.y + d.y };
}

// Stored positions are relative to the parent's unrotated top-left. CSS rotates about the center.
function toWorld(box: Box, parent: Box): Box {
  const c = around(center({ ...box, x: box.x + parent.x, y: box.y + parent.y }), center(parent), parent.rotation ?? 0);
  return { x: c.x - box.width / 2, y: c.y - box.height / 2, width: box.width, height: box.height,
    rotation: angle((box.rotation ?? 0) + (parent.rotation ?? 0)) };
}

export function drawingBox(kind: Kind, a: Point, b: Point, constrain = false, scale = 1): Box {
  let dx = b.x - a.x, dy = b.y - a.y;
  if (kind === "line" || kind === "arrow" || kind === "doubleArrow") {
    const width = Math.max(1, Math.hypot(dx, dy));
    const direction = Math.atan2(dy, dx) * 180 / Math.PI;
    const rotation = constrain ? Math.round(direction / 45) * 45 : direction;
    const delta = rotate({ x: width, y: 0 }, rotation);
    // Keep the shaft visible when starting a drawing on a zoomed-out canvas.
    const thickness = Math.max(2, 1 / scale);
    const height = kind === "line" ? thickness : Math.max(1, Math.min(6 * thickness, width * .8));
    return { x: a.x + (delta.x - width) / 2, y: a.y + (delta.y - height) / 2,
      width, height, rotation };
  }
  if (constrain) {
    const side = Math.max(Math.abs(dx), Math.abs(dy));
    dx = dx < 0 ? -side : side;
    dy = dy < 0 ? -side : side;
  }
  return { x: a.x + Math.min(0, dx), y: a.y + Math.min(0, dy),
    width: Math.max(1, Math.abs(dx)), height: Math.max(1, Math.abs(dy)) };
}

export function toLocal(box: Box, parent?: Box): Box {
  const c = parent ? around(center(box), center(parent), -(parent.rotation ?? 0)) : center(box);
  return {
    x: round(c.x - (parent?.x ?? 0) - box.width / 2), y: round(c.y - (parent?.y ?? 0) - box.height / 2),
    width: round(box.width), height: round(box.height), rotation: angle((box.rotation ?? 0) - (parent?.rotation ?? 0)),
  };
}

export function childrenOf(layers: Layer[]) {
  const children = new Map<string | undefined, Layer[]>();
  for (const item of layers) {
    if (!children.has(item.parent)) children.set(item.parent, []);
    children.get(item.parent)!.push(item);
  }
  return children;
}

export function layout(layers: Layer[], frontFirst = false) {
  const children = childrenOf(layers);
  const result: SceneItem[] = [];
  function visit(parent?: SceneItem) {
    const siblings = children.get(parent?.id);
    if (!siblings) return;
    if (frontFirst && !parent?.autoLayout) siblings.reverse();
    for (const item of siblings) {
      const placed: SceneItem = {
        ...item, ...(parent && toWorld(item, parent)),
        depth: parent ? parent.depth + 1 : 0,
        blocked: !!(parent?.blocked || item.locked),
        concealed: !!(parent?.concealed || item.hidden),
        inFlow: !!parent?.autoLayout,
        outerGroup: parent?.outerGroup ?? (parent?.kind === "group" && !parent.autoLayout ? parent.id : undefined),
        instanceRoot: parent?.instanceRoot ?? (parent?.instance ? parent.id : undefined),
      };
      result.push(placed);
      visit(placed);
    }
  }
  visit();
  return result;
}

// Every edit rebuilds the scene. Keep the previous object for layers that look the
// same, so only the changed ones render again.
export function reuseItems(next: SceneItem[], previous: SceneItem[] = []) {
  const known = new Map(previous.map(item => [item.id, item]));
  return next.map(item => {
    const old = known.get(item.id);
    if (!old) return item;
    for (const key in item) if (item[key as keyof SceneItem] !== old[key as keyof SceneItem]) return item;
    for (const key in old) if (!(key in item)) return item;
    return old;
  });
}

export function bounds(items: Box[]): Box {
  let left = Infinity, top = Infinity, right = -Infinity, bottom = -Infinity;
  for (const item of items) {
    const { x, y } = center(item);
    const rad = (item.rotation ?? 0) * Math.PI / 180;
    const c = Math.abs(Math.cos(rad)), s = Math.abs(Math.sin(rad));
    const dx = (c * item.width + s * item.height) / 2, dy = (s * item.width + c * item.height) / 2;
    left = Math.min(left, x - dx);
    top = Math.min(top, y - dy);
    right = Math.max(right, x + dx);
    bottom = Math.max(bottom, y + dy);
  }
  return { x: left, y: top, width: right - left, height: bottom - top };
}

// Include each subtree only once, even when a parent and child are both hit.
export function subtree(layers: Layer[], ids: string[]) {
  const set = new Set(ids);
  const children = childrenOf(layers);
  for (const id of set) for (const child of children.get(id) ?? []) set.add(child.id);
  return set;
}

export function roots(scene: SceneItem[], ids: string[]) {
  const wanted = new Set(ids);
  const result: string[] = [];
  let skipDepth = Infinity;
  for (const item of scene) {
    if (item.depth > skipDepth) continue;
    skipDepth = Infinity;
    if (wanted.has(item.id) && !item.concealed && !item.blocked && !item.instanceRoot) {
      result.push(item.id);
      skipDepth = item.depth;
    }
  }
  return result;
}

export function marquee(scene: SceneItem[], area: Box) {
  const hits = scene.filter(item => {
    if (item.outerGroup || item.instanceRoot) return false;
    const box = bounds([item]);
    const inside = box.x >= area.x && box.y >= area.y && box.x + box.width <= area.x + area.width &&
      box.y + box.height <= area.y + area.height;
    // A partial intersection with a frame selects its contents instead of the entire frame.
    return item.kind === "frame" || item.autoLayout ? inside : box.x < area.x + area.width && box.y < area.y + area.height &&
      box.x + box.width > area.x && box.y + box.height > area.y;
  });
  return roots(scene, hits.map(item => item.id));
}

export function reorderAt(layers: Layer[], id: string, target: string, above: boolean) {
  const item = layers.find(l => l.id === id), other = layers.find(l => l.id === target);
  if (!item || !other || item === other || item.parent !== other.parent) return layers;
  const next = layers.filter(l => l !== item);
  next.splice(next.indexOf(other) + Number(above), 0, item);
  return next;
}

export function reorder(layers: Layer[], item: Layer, direction: -1 | 1) {
  const siblings = layers.filter(l => l.parent === item.parent);
  const other = siblings[siblings.findIndex(l => l.id === item.id) + direction];
  return other ? reorderAt(layers, item.id, other.id, direction > 0) : layers;
}

// Dragging a managed child exchanges its slot with the closest sibling, even inside a rotated parent.
export function reorderInFlow(layers: Layer[], item: Layer, parent: Box, pointer: Point) {
  const local = around(pointer, center(parent), -(parent.rotation ?? 0));
  const siblings = layers.filter(l => l.parent === item.parent && !l.hidden);
  let distance = Infinity;
  let target = item;
  for (const child of siblings) {
    const x = local.x - parent.x - child.x, y = local.y - parent.y - child.y;
    const d = Math.hypot(Math.max(0, -x, x - child.width), Math.max(0, -y, y - child.height));
    if (d < distance) {
      target = child;
      distance = d;
    }
  }
  return reorderAt(layers, item.id, target.id, siblings.indexOf(target) > siblings.findIndex(l => l.id === item.id));
}

export function cloneLayers(layers: Layer[], ids: string[], offset = 0, into?: string) {
  const all = subtree(layers, ids);
  const remap = new Map<string, string>([...all].map(id => [id, crypto.randomUUID()]));
  const originals = layers.filter(item => all.has(item.id));
  const definitions = subtree(originals, originals.filter(item => item.component).map(item => item.id));
  const instances = subtree(originals, originals.filter(item => item.instance).map(item => item.id));
  const copies = originals.map(item => {
    const nested = item.parent && remap.get(item.parent);
    const copy: Layer = { ...item, id: remap.get(item.id)!, parent: nested || into || item.parent,
      autoLayout: item.autoLayout && { ...item.autoLayout }, gradient: item.gradient && { ...item.gradient },
      image: item.image && { ...item.image, crop: item.image.crop && { ...item.image.crop } },
      stroke: item.stroke && { ...item.stroke }, shadow: item.shadow && { ...item.shadow },
      x: item.x + (nested ? 0 : offset), y: item.y + (nested ? 0 : offset) };
    // Copying a main, including as part of a page, must not create a second definition.
    if (item.component) {
      delete copy.component;
      copy.instance = { mainId: item.id };
    } else if (definitions.has(item.id)) delete copy.instance;
    if (!instances.has(item.id) || item.instance) delete copy.slot;
    return copy;
  });
  return { copies, ids: ids.map(id => remap.get(id)!), remap };
}

export function duplicate(layers: Layer[], item: Layer) {
  const result = cloneLayers(layers, [item.id], 20);
  return { layers: [...layers, ...result.copies], id: result.ids[0] };
}

// Clipboard roots keep local coordinates when transferring between frames.
export function copyLayers(layers: Layer[], ids: string[]) {
  const selected = new Set(ids), all = subtree(layers, ids);
  const scene = layout(layers).filter(l => selected.has(l.id));
  const commonParent = scene.every(l => l.parent === scene[0].parent);
  const world = new Map(scene.map(item => [item.id, item]));
  const copies = layers.filter(l => all.has(l.id)).map(l => selected.has(l.id)
    ? { ...l, ...(commonParent ? {} : toLocal(world.get(l.id)!)), parent: undefined } : l);
  return { copies, ids, parent: commonParent ? scene[0]?.parent : undefined };
}

export function pasteLayers(layers: Layer[], clipboard: ReturnType<typeof copyLayers>, frame?: Layer, move = false) {
  const target = clipboard.copies.some(l => !l.parent && l.kind === "frame" && !l.component && !l.instance) ? undefined : frame;
  const { copies, ids, remap } = move
    ? { copies: clipboard.copies.map(l => ({ ...l, parent: l.parent ?? target?.id })), ids: clipboard.ids,
      remap: new Map(clipboard.copies.map(l => [l.id, l.id])) }
    : cloneLayers(clipboard.copies, clipboard.ids, target?.id === clipboard.parent ? 20 : 0, target?.id);
  const box = bounds(copies.filter(l => ids.includes(l.id)));
  if (target && (box.x < 0 || box.y < 0 || box.x + box.width > target.width || box.y + box.height > target.height)) {
    for (const item of copies) if (ids.includes(item.id)) {
      item.x += (target.width - box.width) / 2 - box.x;
      item.y += (target.height - box.height) / 2 - box.y;
    }
  }
  return { layers: [...layers, ...copies], ids, remap };
}

export function groupLayers(layers: Layer[], ids: string[], name: string, auto = false) {
  const members = layers.filter(l => ids.includes(l.id));
  if (members.length < (auto ? 1 : 2) || !members.every(l => l.parent === members[0].parent)) return;
  const box = bounds(members);
  const group: Layer = { ...layer("group", name, box.x, box.y, members[0].parent), ...box };
  if (auto) {
    const parent = layers.find(item => item.id === group.parent);
    const direction = members.length > 1 ? parent?.autoLayout?.direction : undefined;
    group.autoLayout = defaultLayout(direction ?? (box.width > box.height ? "x" : "y"));
    // A Hug wrapper would force its Fill children to Fixed and overflow the parent by its padding.
    group.widthMode = canFill(parent, "x") && members.some(item => item.widthMode === "fill") ? "fill" : "hug";
    group.heightMode = canFill(parent, "y") && members.some(item => item.heightMode === "fill") ? "fill" : "hug";
    group.x -= group.autoLayout.paddingX;
    group.y -= group.autoLayout.paddingY;
  }
  const next = layers.map(item => ids.includes(item.id)
    ? { ...item, parent: group.id, x: item.x - box.x, y: item.y - box.y } : item);
  next.splice(layers.indexOf(members[members.length - 1]), 0, group);
  return { layers: next, id: group.id };
}

export function ungroup(layers: Layer[], group: Layer) {
  const members = layers.filter(l => l.parent === group.id)
    .map(l => ({ ...l, ...toWorld(l, group), parent: group.parent }));
  const next = layers.filter(l => l.parent !== group.id);
  next.splice(next.findIndex(l => l.id === group.id), 1, ...members);
  return { layers: next, ids: members.map(l => l.id) };
}

export function defaultLayout(direction: Axis = "y"): AutoLayout {
  return { direction, gap: 12, paddingX: 16, paddingY: 16, justify: "start", align: "start", wrap: false };
}

export function canFill(parent: Layer | undefined, axis: Axis) {
  const flow = parent?.autoLayout;
  // A wrapping line has no predetermined cross size. Hug and Fill cannot depend on each other.
  return !!flow && (axis === "x" ? parent.widthMode : parent.heightMode) !== "hug" &&
    (!flow.wrap || flow.direction === axis);
}

export function hugsText(item: Layer) {
  return item.kind === "text" && (item.widthMode === "hug" || item.heightMode === "hug");
}

const alignOffset = (space: number, alignment: AutoLayout["justify"]) =>
  alignment === "center" ? space / 2 : alignment === "end" ? space : 0;

// Resolve local boxes before world transforms. Fixed and hugging children establish
// line breaks. Fill children then split the remaining space on their own line.
function flowChildren(parent: Layer, children: Layer[], fit: (child: Layer) => boolean) {
  const flow = parent.autoLayout!;
  const { direction, gap, align, justify } = flow;
  const row = direction === "x";
  const cross = row ? "y" : "x";
  const mainSize = row ? "width" : "height", crossSize = row ? "height" : "width";
  const mainMode = row ? "widthMode" : "heightMode", crossMode = row ? "heightMode" : "widthMode";
  const pad = row ? flow.paddingX : flow.paddingY, inset = row ? flow.paddingY : flow.paddingX;
  const hug = parent[mainMode] === "hug";
  const available = Math.max(1, parent[mainSize] - 2 * pad);
  const newLine = () => ({ items: [] as Layer[], used: 0, extent: 0, fills: 0 });
  let line = newLine();
  const lines = [line];
  for (const item of children) {
    if (item.hidden) {
      fit(item);
      continue;
    }
    if (item[crossMode] === "fill") item[crossSize] = Math.max(1, parent[crossSize] - 2 * inset);
    const fill = item[mainMode] === "fill";
    if (!fill && !fit(item)) continue;
    const size = fill ? 1 : item[mainSize];
    if (flow.wrap && !hug && line.items.length && line.used + gap + size > available) {
      line = newLine();
      lines.push(line);
    }
    if (line.items.length) line.used += gap;
    line.items.push(item);
    line.used += size;
    if (fill) line.fills++;
  }

  if (hug) parent[mainSize] = Math.max(1, line.used + 2 * pad);
  let total = 0;
  for (const current of lines) {
    const extra = Math.max(0, available - current.used);
    for (const child of current.items) {
      if (child[mainMode] === "fill") {
        child[mainSize] = 1 + extra / current.fills;
        fit(child);
      }
      current.extent = Math.max(current.extent, child[crossSize]);
    }
    total += current.extent;
  }
  total += gap * (lines.length - 1);
  if (parent[crossMode] === "hug") parent[crossSize] = Math.max(1, total + 2 * inset);
  let offset = inset + alignOffset(Math.max(0, parent[crossSize] - 2 * inset - total), align);
  for (const current of lines) {
    const remaining = hug || current.fills ? 0 : Math.max(0, available - current.used);
    const spacing = gap + (justify === "space-between" && current.items.length > 1 ? remaining / (current.items.length - 1) : 0);
    let cursor = pad + alignOffset(remaining, justify);
    for (const child of current.items) {
      child[direction] = cursor;
      child[cross] = offset + alignOffset(current.extent - child[crossSize], align);
      cursor += child[mainSize] + spacing;
    }
    offset += current.extent + gap;
  }
}

// Only the new geometry is mutable. The saved page, undo history and drag origin
// must be independent of intermediate resize and reordering previews.
export function reflow(layers: Layer[], measure?: MeasureText) {
  if (!layers.some(l => l.kind === "group" || l.autoLayout || l.widthMode || l.heightMode)) return layers;
  const next = layers.map(l => ({ ...l }));
  const children = childrenOf(next);
  const removed = new Set<string>();
  function fit(item: Layer): boolean {
    if (measure && hugsText(item)) {
      const size = measure(item);
      if (item.widthMode === "hug") item.width = Math.max(1, size.width);
      if (item.heightMode === "hug") item.height = Math.max(1, size.height);
      return true;
    }
    const members = children.get(item.id) ?? [];
    if (item.autoLayout) {
      flowChildren(item, members, fit);
      return true;
    }
    const fitted = members.filter(fit);
    if (item.kind !== "group") return true;
    if (!fitted.length) {
      // A newly inserted instance gets its children from the library after the first pass.
      if (item.instance) return true;
      removed.add(item.id);
      return false;
    }
    // Ordinary groups follow their children without shifting them in world space.
    const box = bounds(fitted);
    Object.assign(item, toWorld(box, item));
    for (const child of fitted) {
      child.x -= box.x;
      child.y -= box.y;
    }
    return true;
  }
  const byId = new Map(next.map(l => [l.id, l]));
  for (const item of next) {
    const parent = item.parent ? byId.get(item.parent) : undefined;
    for (const axis of ["x", "y"] as const) {
      const key = axis === "x" ? "widthMode" : "heightMode";
      if (item[key] === "hug" && !item.autoLayout && item.kind !== "text" ||
          item[key] === "fill" && (!canFill(parent, axis) || (item.kind === "group" && !item.autoLayout))) {
        delete item[key];
      }
    }
  }
  for (const root of children.get(undefined) ?? []) fit(root);
  // Reuse unaffected layers across the page's undo snapshots.
  let changed = false;
  for (const [i, item] of next.entries()) {
    const prev = layers[i];
    if (item.x === prev.x && item.y === prev.y && item.width === prev.width && item.height === prev.height &&
        item.rotation === prev.rotation && item.widthMode === prev.widthMode && item.heightMode === prev.heightMode) {
      next[i] = prev;
    } else changed = true;
  }
  if (removed.size) return next.filter(l => !removed.has(l.id));
  return changed ? next : layers;
}

export { reflow as refitGroups };

export function resizeBox(box: Box, handle: Handle, delta: Point): Box {
  const { x, y } = rotate(delta, -(box.rotation ?? 0));
  const sx = handle.includes("w") ? -1 : handle.includes("e") ? 1 : 0;
  const sy = handle.includes("n") ? -1 : handle.includes("s") ? 1 : 0;
  const width = Math.max(1, box.width + sx * x), height = Math.max(1, box.height + sy * y);
  const shift = rotate({ x: sx * (width - box.width) / 2, y: sy * (height - box.height) / 2 }, box.rotation ?? 0);
  return { x: box.x + shift.x + (box.width - width) / 2, y: box.y + shift.y + (box.height - height) / 2,
    width, height, rotation: box.rotation };
}

// Scale ordinary groups. Auto Layout containers will place their children in reflow().
export function transform(layers: Layer[], scene: SceneItem[], changes: Map<string, Box>) {
  const byId = new Map(scene.map(l => [l.id, l]));
  const children = childrenOf(layers);
  const replacements = new Map<string, Box>();
  function replace(item: Layer, box: Box) {
    replacements.set(item.id, box);
    if (item.kind !== "group" || item.autoLayout || (box.width === item.width && box.height === item.height)) return;
    const sx = box.width / item.width, sy = box.height / item.height;
    for (const child of children.get(item.id) ?? []) {
      replace(child, { x: child.x * sx, y: child.y * sy, width: Math.max(1, child.width * sx),
        height: Math.max(1, child.height * sy) });
    }
  }
  for (const [id, box] of changes) {
    const item = byId.get(id)!;
    replace(item, toLocal(box, item.parent ? byId.get(item.parent) : undefined));
  }
  return layers.map(item => replacements.has(item.id) ? { ...item, ...replacements.get(item.id) } : item);
}

export function moveLayers(layers: Layer[], scene: SceneItem[], selected: SceneItem[], delta: Point) {
  if (selected.some(l => l.inFlow)) return layers;
  return transform(layers, scene, new Map(selected.map(l => [l.id, { ...l, x: l.x + delta.x, y: l.y + delta.y }])));
}

export function rotateLayers(layers: Layer[], scene: SceneItem[], selected: SceneItem[], degrees: number) {
  const pivot = center(bounds(selected));
  return transform(layers, scene, new Map(selected.map(item => {
    const pos = around(center(item), pivot, degrees);
    return [item.id, { ...item, x: pos.x - item.width / 2, y: pos.y - item.height / 2, rotation: angle((item.rotation ?? 0) + degrees) }];
  })));
}

export function resizeLayers(layers: Layer[], scene: SceneItem[], selected: SceneItem[], handle: Handle, delta: Point) {
  const box = selected.length === 1 ? selected[0] : bounds(selected);
  const next = resizeBox(box, handle, delta);
  const sx = next.width / box.width, sy = next.height / box.height;
  const changes = selected.length === 1 ? new Map([[selected[0].id, next]]) : new Map(selected.map(l => [l.id, {
    ...l, x: next.x + (l.x - box.x) * sx, y: next.y + (l.y - box.y) * sy,
    width: Math.max(1, l.width * sx), height: Math.max(1, l.height * sy),
  }]));
  return transform(layers, scene, changes).map(item => {
    if (!changes.has(item.id)) return item;
    if (sx !== 1) delete item.widthMode;
    if (sy !== 1) delete item.heightMode;
    return item;
  });
}

export function arrange(layers: Layer[], scene: SceneItem[], selected: SceneItem[], axis: Axis, mode: 0 | .5 | 1 | "space") {
  // A single layer aligns to its container.
  const container = selected.length === 1 ? scene.find(l => l.id === selected[0].parent) : undefined;
  if (selected.length < (mode === "space" ? 3 : container ? 1 : 2) || selected.some(l => l.inFlow)) return layers;
  const size = axis === "x" ? "width" : "height";
  const boxes = selected.map(item => ({ item, box: bounds([item]) })).sort((a, b) => a.box[axis] - b.box[axis]);
  const area = bounds(container ? [container] : selected);
  const gap = (area[size] - boxes.reduce((sum, l) => sum + l.box[size], 0)) / (boxes.length - 1);
  let cursor = area[axis];
  const changes = new Map<string, Box>();
  for (const { item, box } of boxes) {
    const pos = mode === "space" ? cursor : area[axis] + (area[size] - box[size]) * mode;
    changes.set(item.id, { ...item, [axis]: item[axis] + pos - box[axis] });
    cursor += box[size] + gap;
  }
  return transform(layers, scene, changes);
}

export function snapDelta(box: Box, delta: Point, targets: Box[], tolerance: number, grid: number, handle?: Handle) {
  const guides: Guides = {};
  const adjusted = { ...delta };
  for (const axis of ["x", "y"] as const) {
    const size = axis === "x" ? "width" : "height";
    const [start, end] = axis === "x" ? ["w", "e"] : ["n", "s"];
    const edges = handle ? (handle.includes(start) ? [0] : handle.includes(end) ? [1] : []) : [0, .5, 1];
    if (!edges.length) continue;
    const pos = box[axis] + delta[axis];
    let best = Infinity;
    for (const target of targets) for (const fraction of [0, .5, 1]) {
      const line = target[axis] + target[size] * fraction;
      for (const edge of edges) {
        const diff = line - pos - box[size] * edge;
        if (Math.abs(diff) <= tolerance && Math.abs(diff) < Math.abs(best)) {
          best = diff;
          guides[axis] = line;
        }
      }
    }
    if (grid && Math.abs(best) > grid / 2) {
      const edge = pos + box[size] * edges[0];
      best = Math.round(edge / grid) * grid - edge;
      delete guides[axis];
    }
    if (Number.isFinite(best)) adjusted[axis] += best;
  }
  return { delta: adjusted, guides };
}

export const MIN_ZOOM = 0.05;
export const MAX_ZOOM = 6;
export function zoomAt(view: View, factor: number, x: number, y: number) {
  const scale = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, view.scale * factor));
  return { scale, x: x - (x - view.x) * scale / view.scale, y: y - (y - view.y) * scale / view.scale };
}

export type TransitionKind = "instant" | "fade" | "left" | "right" | "up" | "down";
export type Interaction = {
  transition: TransitionKind;
  duration: number;
} & (
  { action: "navigate"; target: string } |
  { action: "overlay"; target: string; position: "center" | "top" | "bottom" } |
  { action: "back" } | { action: "close" }
);
// Page-local connections never propagate through a shared component definition.
export interface PrototypeFlow { start?: string; links: Record<string, Interaction> }
export interface StudioPage { id: string; name: string; layers: Layer[]; flow?: PrototypeFlow }
export interface StudioFile { id: string; name: string; pages: StudioPage[]; pageId: string }
export interface StudioProject { files: StudioFile[]; fileId: string; styles?: StudioStyle[]; assetIds?: string[] }

export function newPage(name: string, layers: Layer[] = []): StudioPage {
  return { id: crypto.randomUUID(), name, layers };
}

export function remapFlow(flow: PrototypeFlow | undefined, ids: Map<string, string>, copiedOnly = false) {
  if (!flow) return;
  const links: PrototypeFlow["links"] = {};
  for (const [source, link] of Object.entries(flow.links)) {
    if (copiedOnly && !ids.has(source)) continue;
    links[ids.get(source) ?? source] = "target" in link ? { ...link, target: ids.get(link.target) ?? link.target } : { ...link };
  }
  return { start: !copiedOnly && flow.start ? ids.get(flow.start) ?? flow.start : undefined, links };
}

export function copyPage(page: StudioPage, name: string) {
  const roots = page.layers.filter(l => !l.parent).map(l => l.id);
  const { copies, remap } = cloneLayers(page.layers, roots);
  const copy = newPage(name, copies);
  if (page.flow) copy.flow = remapFlow(page.flow, remap);
  return copy;
}

export function newFile(name: string, page: StudioPage): StudioFile {
  return { id: crypto.randomUUID(), name, pages: [page], pageId: page.id };
}

export function newProject(fileName: string, pageName: string, legacy: Layer[]): StudioProject {
  const file = newFile(fileName, newPage(pageName, legacy));
  return { files: [file], fileId: file.id };
}

export interface CanvasOptions {
  showNames?: boolean;
  rulers: boolean;
  grid: boolean;
  spacing: number;
  snapGrid: boolean;
  snapObjects: boolean;
}

export function pick(scene: SceneItem[], ids: string[], id: string, extend: boolean) {
  if (!extend) return [id];
  if (ids.includes(id)) return ids.filter(key => key !== id);
  // When drilling into a selected container, keep the new child instead of the ancestor.
  const parents = new Set<string>();
  let parent = scene.find(l => l.id === id)?.parent;
  while (parent) {
    parents.add(parent);
    parent = scene.find(l => l.id === parent)?.parent;
  }
  return roots(scene, [...ids.filter(key => !parents.has(key)), id]);
}

export function patchLayer(layers: Layer[], scene: SceneItem[], item: Layer, change: Partial<Layer>) {
  const updated = { ...item, ...change };
  if (change.width !== undefined) delete updated.widthMode;
  if (change.height !== undefined) delete updated.heightMode;
  if (item.kind === "group" && !item.autoLayout && (change.width !== undefined || change.height !== undefined)) {
    const parent = scene.find(l => l.id === item.parent);
    return transform(layers, scene, new Map([[item.id, parent ? toWorld(updated, parent) : updated]]));
  }
  return layers.map(l => l.id === item.id ? updated : l);
}
