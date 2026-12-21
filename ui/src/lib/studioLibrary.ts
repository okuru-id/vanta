import {
  bounds, cloneLayers, groupLayers, layout, reflow, remapFlow, subtree, transform,
  type Layer, type MeasureText, type Point, type PrototypeFlow, type StudioPage, type StudioProject, type StudioStyle,
} from "./studio";

const colorKeys = ["fill", "fillOpacity", "gradient"] as const;
const textKeys = ["fontFamily", "fontSize", "fontWeight", "italic", "underline", "lineHeight", "letterSpacing", "textAlign"] as const;
const colorFields = [...colorKeys, "colorStyleId"] as const;
const textFields = [...textKeys, "textStyleId"] as const;

function fields<T extends object, K extends keyof T>(item: T, keys: readonly K[]): Pick<T, K> {
  // Include undefined defaults too. JSON drops them, so reselect keys on application.
  return Object.fromEntries(keys.map(key => [key, item[key]])) as Pick<T, K>;
}

export function captureStyle(item: Layer, kind: StudioStyle["kind"], name: string, id: string = crypto.randomUUID()): StudioStyle {
  return kind === "color"
    ? { id, name, kind, value: fields(item, colorKeys) }
    : { id, name, kind, value: fields(item, textKeys) };
}

export function canApplyStyle(item: Layer | undefined, kind: StudioStyle["kind"]) {
  return !!item && (kind === "color" || item.kind === "text");
}

export function stylePatch(style: StudioStyle): Partial<Layer> {
  return style.kind === "color"
    ? { ...fields(style.value, colorKeys), colorStyleId: style.id }
    : { ...fields(style.value, textKeys), textStyleId: style.id };
}

export interface StyleEdit { id: string; value?: StudioStyle; expected?: StudioStyle }

// Keep history local to the page. Undoing a style edit must not revert a newer edit on another page.
export function editStyle(project: StudioProject, edit: StyleEdit): StyleEdit | undefined {
  const styles = project.styles ?? [];
  const previous = styles.find(style => style.id === edit.id);
  if (previous !== edit.expected) return;
  const next = styles.filter(style => style.id !== edit.id);
  if (edit.value) next.splice(previous ? styles.indexOf(previous) : next.length, 0, edit.value);
  project.styles = next;
  return { id: edit.id, value: previous, expected: project.styles.find(style => style.id === edit.id) };
}

// Direct edits are local. Updating a style across the project is a separate, explicit operation.
export function localPatch(item: Layer, change: Partial<Layer>) {
  if (item.colorStyleId && !("colorStyleId" in change) && colorKeys.some(key => key in change)) {
    change = { ...change, colorStyleId: undefined };
  }
  if (item.textStyleId && !("textStyleId" in change) && textKeys.some(key => key in change)) {
    change = { ...change, textStyleId: undefined };
  }
  return change;
}

export interface MainComponent {
  root: Layer & { component: NonNullable<Layer["component"]> };
  fileId: string;
  pageId: string;
  layers: Layer[];
}

// Definitions live on the canvas. The library is an index, never a second editable copy.
export function components(project: StudioProject): MainComponent[] {
  const result: MainComponent[] = [];
  for (const file of project.files) for (const page of file.pages) {
    const mains = page.layers.filter((item): item is MainComponent["root"] => !!item.component);
    if (!mains.length) continue;
    const members = new Map<string, Layer[]>();
    const byId = new Map(page.layers.map(item => [item.id, item]));
    for (const item of layout(page.layers)) {
      const group = item.component ? [] : item.parent && members.get(item.parent);
      if (!group) continue;
      group.push(byId.get(item.id)!);
      members.set(item.id, group);
    }
    for (const root of mains) {
      result.push({ root, pageId: page.id, fileId: file.id, layers: members.get(root.id)! });
    }
  }
  return result;
}

export function canCreateComponent(layers: Layer[], ids: string[]) {
  if (!ids.length) return false;
  const selected = layers.filter(item => ids.includes(item.id));
  if (selected.length !== ids.length || selected.some(l => l.parent !== selected[0].parent)) return false;
  if (selected.length === 1 && selected[0].instance) return false;
  const mains = layers.filter(l => l.component).map(l => l.id);
  const inside = subtree(layers, mains), contents = subtree(layers, ids);
  return !ids.some(id => inside.has(id)) && !mains.some(id => contents.has(id));
}

// Check the entire dependency chain before placing or swapping an instance in a main.
export function wouldRecurse(mains: MainComponent[], target: string, sources: string[]) {
  const owner = mains.find(main => main.layers.some(item => item.id === target));
  if (!owner) return false;
  const pending = new Set(sources);
  for (const id of pending) {
    const main = mains.find(m => m.root.id === id);
    if (!main) continue;
    if (main.root.component.family === owner.root.component.family) return true;
    for (const child of main.layers) if (child.instance) pending.add(child.instance.mainId);
  }
  return false;
}

// A cut definition can move with its original ID and reconnect existing instances.
export function canMoveMains(project: StudioProject, copies: Layer[]) {
  if (!copies.some(l => l.component)) return false;
  const ids = new Set(copies.map(l => l.id));
  return !project.files.some(file => file.pages.some(page => page.layers.some(l => ids.has(l.id))));
}

// Page-local undo can restore a cut subtree after it has already been pasted on another page.
// In that case restore it as a copy, leaving the moved definitions in charge of their instances.
export function restoreLayers(project: StudioProject, pageId: string, layers: Layer[], selection: string[], flow?: PrototypeFlow) {
  if (!layers.some(l => l.component)) return { layers, selection, flow };
  const occupied = new Set<string>();
  for (const file of project.files) for (const page of file.pages) {
    if (page.id !== pageId) for (const l of page.layers) occupied.add(l.id);
  }
  const conflicts = layers.filter(l => occupied.has(l.id)).map(l => l.id);
  if (!conflicts.length) return { layers, selection, flow };
  const { copies, remap } = cloneLayers(layers, conflicts);
  let index = 0;
  const restored = layers.map(item => {
    return remap.has(item.id) ? copies[index++] : item;
  });
  return { layers: restored, selection: selection.map(id => remap.get(id) ?? id), flow: remapFlow(flow, remap) };
}

export function makeComponent(layers: Layer[], ids: string[], name: string, variant: string) {
  if (!canCreateComponent(layers, ids)) return;
  const group = ids.length > 1 ? groupLayers(layers, ids, name) : undefined;
  const id = group?.id ?? ids[0];
  const component = { family: crypto.randomUUID(), variant };
  return { id, layers: (group?.layers ?? layers).map(l => l.id === id ? { ...l, name, component } : l) };
}

export function addVariant(layers: Layer[], source: Layer, variant: string) {
  if (!source.component) return;
  const ids = subtree(layers, [source.id]);
  const originals = layers.filter(l => ids.has(l.id));
  const plain = originals.map(l => l.id === source.id ? { ...l, component: undefined } : l);
  const { copies, ids: [id] } = cloneLayers(plain, [source.id]);
  const root = copies.find(l => l.id === id)!;
  root.component = { ...source.component, variant };
  root.x = Math.ceil(Math.max(...layers.filter(l => l.parent === source.parent)
    .map(item => { const box = bounds([item]); return box.x + box.width; })) + 40);
  for (const [index, item] of copies.entries()) {
    if (item !== root) item.slot = originals[index].slot ?? originals[index].id;
  }
  return { id, layers: [...layers, ...copies] };
}

export function insertInstance(main: MainComponent, center: Point, parent?: string): Layer {
  const { component, ...item } = main.root;
  return {
    ...item, id: crypto.randomUUID(), parent, locked: false, hidden: false,
    instance: { mainId: main.root.id },
    x: Math.round(center.x - item.width / 2), y: Math.round(center.y - item.height / 2),
  };
}

export function detachInstance(layers: Layer[], id: string) {
  const members = subtree(layers, [id]);
  return layers.map(item => {
    if (!members.has(item.id)) return item;
    const { instance, slot, ...plain } = item;
    return plain;
  });
}

const overrideGroups: readonly (readonly (keyof Layer)[])[] = [
  colorFields, textFields, ["width", "widthMode"], ["height", "heightMode"],
  ["name"], ["rotation"], ["radius"], ["text"], ["image"], ["shadow"], ["stroke"], ["autoLayout"],
];

// Record deliberate edits before Auto Layout measures or moves any children.
export function recordOverrides(previous: Layer[], next: Layer[]) {
  const before = new Map(previous.filter(l => l.instance).map(l => [l.id, l]));
  if (!before.size) return next;
  return next.map(item => {
    const old = before.get(item.id);
    if (!old || !item.instance || old === item || old.instance !== item.instance) return item;
    const overrides = new Set(item.instance.overrides);
    for (const group of overrideGroups) {
      if (group.some(key => key === "rotation" ? (item.rotation ?? 0) !== (old.rotation ?? 0) : item[key] !== old[key])) {
        for (const key of group) overrides.add(key);
      }
    }
    if (overrides.size === (item.instance.overrides?.length ?? 0)) return item;
    return { ...item, instance: { ...item.instance, overrides: [...overrides] } };
  });
}

export function componentSlots(main: MainComponent) {
  const scope = new Map<string, string>();
  const slots = new Map<string, string>();
  for (const item of main.layers.slice(1)) {
    // Two copies of the same nested button have independent label overrides.
    const prefix = scope.get(item.parent!) ?? "";
    const slot = prefix + (item.slot ?? item.id);
    scope.set(item.id, item.instance ? slot + "/" : prefix);
    slots.set(item.id, slot);
  }
  return slots;
}

function materialize(main: MainComponent, local: Layer, children: Layer[]) {
  const { component, ...base } = main.root;
  const { id, x, y, parent, locked, hidden, instance } = local;
  const root: Layer = { ...base, ...fields(local, instance!.overrides ?? []), id, x, y, parent, locked, hidden, instance, slot: local.slot };
  const slots = new Map(children.map(l => [l.slot, l.id]));
  const ids = new Map([[base.id, id]]);
  const sourceSlots = componentSlots(main);
  const copies = main.layers.slice(1).map(item => {
    const slot = sourceSlots.get(item.id)!;
    const childId = slots.get(slot) ?? crypto.randomUUID();
    ids.set(item.id, childId);
    return { ...item, instance: undefined, id: childId, slot, parent: ids.get(item.parent!)!,
      text: item.kind === "text" ? instance!.texts?.[slot] ?? item.text : item.text };
  });
  if (base.kind === "group" && !base.autoLayout && (root.width !== base.width || root.height !== base.height)) {
    // Scale a regular group in local space, including when its parent is rotated.
    const group = [{ ...base, id, parent: undefined }, ...copies];
    const scaled = transform(group, layout(group), new Map([[id, root]]));
    return [root, ...scaled.slice(1)];
  }
  return [root, ...copies];
}

// Persist the last rendered subtree too, so deleting a source page never erases a design.
// Missing definitions can be detached, or reconnected by undoing a deletion.
function syncInstances(layers: Layer[], mains: Map<string, MainComponent>) {
  if (!layers.some(l => l.instance && mains.has(l.instance.mainId))) return layers;
  const children = new Map<string, Layer[]>();
  const byId = new Map(layers.map(item => [item.id, item]));
  const replaced = new Set<string>();
  for (const item of layout(layers)) {
    if (!item.instanceRoot) continue;
    const root = byId.get(item.instanceRoot)!;
    if (!mains.has(root.instance!.mainId)) continue;
    if (!children.has(root.id)) children.set(root.id, []);
    children.get(root.id)!.push(byId.get(item.id)!);
    replaced.add(item.id);
  }
  const result: Layer[] = [];
  for (const item of layers) {
    if (replaced.has(item.id)) continue;
    const main = item.instance && mains.get(item.instance.mainId);
    if (main) result.push(...materialize(main, item, children.get(item.id) ?? []));
    else result.push(item);
  }
  return result;
}

function applyStyles(layers: Layer[], styles: Map<string, StudioStyle>) {
  return layers.map(item => {
    const color = item.colorStyleId && styles.get(item.colorStyleId);
    const typography = item.textStyleId && styles.get(item.textStyleId);
    if (!color && !typography) return item;
    return { ...item, ...color && stylePatch(color), ...typography && stylePatch(typography) };
  });
}

// Only replace layer arrays. Page history holds previous arrays and must remain immutable.
// Resolve styles and measure mains first, then propagate those definitions to every consumer.
export function refreshLibrary(project: StudioProject, active: StudioPage, measure?: MeasureText, allStyles = false) {
  const pages = project.files.flatMap(file => file.pages);
  const styles = new Map(project.styles?.map(style => [style.id, style]));
  for (const page of allStyles ? pages : [active]) {
    const layers = styles.size ? applyStyles(page.layers, styles) : page.layers;
    page.layers = reflow(layers, measure);
  }
  const changedMain = active.layers.some(l => l.component);
  if (!changedMain && !allStyles && !active.layers.some(l => l.instance)) return;
  // Refresh a button before the cards that contain it, regardless of file order.
  // A malformed cyclic dependency keeps its saved rendering instead of expanding forever.
  let mains = components(project);
  const remaining = new Set(mains.map(m => m.root.id));
  while (remaining.size) {
    const ready = new Map(mains.filter(main => remaining.has(main.root.id) &&
      !main.layers.some(l => l.instance && remaining.has(l.instance.mainId))).map(m => [m.root.id, m]));
    if (!ready.size) break;
    for (const id of ready.keys()) remaining.delete(id);
    for (const page of changedMain || allStyles ? pages : [active]) {
      const synced = syncInstances(page.layers, ready);
      if (synced !== page.layers) page.layers = reflow(synced, measure);
    }
    if (remaining.size) mains = components(project);
  }
}
