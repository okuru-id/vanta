import tools from "./studioTools.json" with { type: "json" };
import { exportStudio, type StudioFormat } from "./studioExport";
import {
  bounds, defaultLayout, layer, layout, patchLayer, subtree, type Box, type Kind, type Layer, type StudioStyle,
} from "./studio";
import {
  addVariant, componentSlots, insertInstance, localPatch, makeComponent, recordOverrides, stylePatch, wouldRecurse, type MainComponent,
} from "./studioLibrary";

export interface StudioTarget {
  project: string;
  fileId: string;
  pageId: string;
  file: string;
  page: string;
  selection: Pick<Layer, "id" | "name" | "kind" | "width" | "height" | "component">[];
}
export interface StudioRequest extends StudioTarget { requestId: string; action?: "review" | StudioFormat }
// An agent working on a page of this project. The name tells parallel agents apart.
export interface StudioAgentPresence { request: StudioRequest; name: string }
export interface StudioImageInput {
  path?: string;
  data?: string;
  mimeType?: "image/png" | "image/jpeg" | "image/webp" | "image/svg+xml";
  name?: string;
}
interface StudioView {
  target: StudioTarget;
  layers: Layer[];
  screenshot: (area: Box) => Promise<string>;
  importImages: (input: StudioImageInput) => Promise<{ layers: Layer[]; selected: string[] }>;
  fontFamily: (item: Layer) => string | undefined;
  mains: MainComponent[];
  styles: StudioStyle[];
  fonts: string[];
}
interface Operation {
  op: "create" | "component" | "instance" | "variant" | "update" | "delete";
  variant?: string;
  ref?: string;
  id?: string;
  kind?: Kind;
  componentId?: string;
  parent?: string;
  props?: Partial<Layer>;
  texts?: { slot: string; text: string }[];
}

// Only the fields in the catalog sent to ACP may enter the document. In particular,
// agents cannot supply their own layer IDs, instance metadata or arbitrary CSS.
interface Field {
  type: string;
  properties?: Record<string, Field | undefined>;
  required?: string[];
  items?: Field;
  minItems?: number;
  maxItems?: number;
  minimum?: number;
  maximum?: number;
  enum?: string[];
  pattern?: string;
  minLength?: number;
  maxLength?: number;
}
function check(field: Field, value: unknown, path: string): void {
  switch (field.type) {
    case "object": {
      if (!value || typeof value !== "object" || Array.isArray(value)) break;
      for (const key of field.required ?? []) {
        if (!Object.prototype.hasOwnProperty.call(value, key)) throw new Error(`Missing ${path}.${key}.`);
      }
      for (const [key, child] of Object.entries(value)) {
        const schema = field.properties;
        if (!schema || !Object.prototype.hasOwnProperty.call(schema, key)) throw new Error(`Unknown field ${path}.${key}.`);
        check(schema[key]!, child, path + "." + key);
      }
      return;
    }
    case "array":
      if (!Array.isArray(value) || value.length < (field.minItems ?? 0) || value.length > field.maxItems!) break;
      value.forEach((item, i) => check(field.items!, item, `${path}[${i}]`));
      return;
    case "string":
      if (typeof value !== "string" || value.trim().length < (field.minLength ?? 0) ||
          value.length > (field.maxLength ?? 128) || field.enum && !field.enum.includes(value) ||
          field.pattern && !new RegExp(field.pattern).test(value)) break;
      return;
    case "integer":
    case "number":
      if (typeof value !== "number" || !Number.isFinite(value) || field.type === "integer" && !Number.isInteger(value) ||
          value < field.minimum! || value > field.maximum!) break;
      return;
    case "boolean":
      if (typeof value === "boolean") return;
  }
  throw new Error(`Invalid ${path}. Check the Studio tool schema.`);
}

function textSlots(main: MainComponent) {
  const slots = componentSlots(main);
  return main.layers.slice(1).flatMap(item => item.kind === "text"
    ? [{ slot: slots.get(item.id)!, text: item.text.slice(0, 160) }] : []);
}

function readPage(view: StudioView, selection: string[], revision: string, offset: number) {
  const { layers, mains, styles, fonts, target } = view;
  const end = offset + 40;
  const indices = new Map(layers.map((item, index) => [item.id, index]));
  return {
    revision, file: target.file, page: target.page, selection, fonts,
    selectedLayers: selection.map(id => {
      const index = indices.get(id);
      if (index === undefined) return { id, missing: true };
      const { name, kind, width, height } = layers[index];
      return { id, name, kind, width, height, offset: Math.floor(index / 40) * 40 };
    }),
    totals: { layers: layers.length, components: mains.length, styles: styles.length },
    nextOffset: Math.max(layers.length, mains.length, styles.length) > end ? end : undefined,
    layers: layers.slice(offset, end).map(({ instance, text, ...item }) => ({
      ...item, componentId: instance?.mainId,
      ...(item.kind === "text" && { text: text.slice(0, 4096), truncated: text.length > 4096 || undefined }),
    })),
    components: mains.slice(offset, end).map(main => ({
      id: main.root.id, name: main.root.name, variant: main.root.component.variant,
      width: main.root.width, height: main.root.height, texts: textSlots(main).slice(0, 50),
    })),
    styles: styles.slice(offset, end),
  };
}

async function screenshot(view: StudioView, ids: string[], shared: boolean) {
  const visible = layout(view.layers).filter(item => !item.concealed);
  const wanted = new Set(ids);
  const items = ids.length ? visible.filter(item => wanted.has(item.id)) : visible;
  if (!items.length || items.length < wanted.size) throw new Error("No visible content or selected layer missing.");
  const area = bounds(items);
  const data = await view.screenshot(area);
  return { __mcp_image: {
    mimeType: "image/png", data,
    caption: `Studio crop at (${Math.round(area.x)}, ${Math.round(area.y)}), ${Math.round(area.width)} × ${Math.round(area.height)} design pixels.` +
      (shared ? " The page also contains newer changes by the user or another agent." : ""),
  } };
}

function properties(view: StudioView, item: Layer, props: Partial<Layer>) {
  const changes = { ...props };
  if (props.fontFamily && !view.fonts.includes(props.fontFamily)) throw new Error("Unknown fontFamily.");
  if (item.kind !== "text" && ["text", "fontFamily", "fontSize", "fontWeight", "lineHeight", "letterSpacing",
    "textAlign", "italic", "underline", "textStyleId"].some(key => key in changes)) {
    throw new Error("Typography and text require a text layer.");
  }
  if (props.autoLayout) {
    if (item.kind !== "frame" && item.kind !== "group") throw new Error("Auto Layout requires a frame or group.");
    changes.autoLayout = { ...defaultLayout(), ...item.autoLayout, ...props.autoLayout };
  }
  if (props.fill && !props.gradient) changes.gradient = undefined;
  for (const [id, kind] of [[props.colorStyleId, "color"], [props.textStyleId, "typography"]] as const) {
    if (!id) continue;
    const style = view.styles.find(s => s.id === id && s.kind === kind);
    if (!style) throw new Error(`Unknown ${kind} style.`);
    Object.assign(changes, stylePatch(style));
  }
  return localPatch(item, changes);
}

// Build a detached array. No edits or undo entries are published if any operation fails.
function editPage(view: StudioView, operations: Operation[]) {
  let layers = view.layers.slice();
  const refs = new Map<string, string>();
  const touched = new Set<string>();
  const removed = new Set<string>();
  const lookup = (key?: string) => {
    const item = key && layers.find(l => l.id === (refs.get(key) ?? key));
    if (!item) throw new Error("Unknown layer id or ref.");
    return item;
  };
  function editable(item: Layer) {
    let owner = item;
    for (let depth = 0; ; depth++) {
      if (depth >= 64) throw new Error("Too many nested layers.");
      if (owner.locked) throw new Error("Layer is locked.");
      if (!owner.parent) return;
      owner = lookup(owner.parent);
      if (owner.instance) throw new Error("Use texts on the instance to override its labels.");
    }
  }
  const results = operations.map(({ op, ref, id, kind, componentId, parent, variant, props = {}, texts }) => {
    const creating = op === "create" || op === "instance";
    if (op !== "component" && !!variant !== (op === "variant")) throw new Error("Invalid variant name for this operation.");
    if (creating ? id || !!kind !== (op === "create") || !!componentId !== (op === "instance")
      : !id || ref || kind || componentId || parent) throw new Error(`Invalid fields for ${op}.`);
    if (ref && (refs.has(ref) || view.layers.some(l => l.id === ref))) throw new Error("Duplicate ref.");
    const container = parent ? lookup(parent) : undefined;
    if (container) {
      editable(container);
      if (container.instance || !["frame", "group"].includes(container.kind)) throw new Error("Invalid parent.");
    }
    let item: Layer;
    if (op === "instance") {
      const main = view.mains.find(m => m.root.id === componentId);
      if (!main || removed.has(main.root.id)) throw new Error("Unknown componentId.");
      for (let ancestor = container; ancestor; ancestor = ancestor.parent ? lookup(ancestor.parent) : undefined) {
        if (ancestor.component && wouldRecurse(view.mains, ancestor.id, [main.root.id])) throw new Error("Circular component reference.");
      }
      item = insertInstance(main, { x: main.root.width / 2, y: main.root.height / 2 }, container?.id);
    } else if (op === "create") {
      item = layer(kind!, props.name ?? props.text?.slice(0, 64) ?? kind!, 0, 0, container?.id);
      if (kind === "frame" && !parent && props.x === undefined && layers.length) {
        const box = bounds(layout(layers));
        item.x = Math.ceil(box.x + box.width) + 64;
      }
    } else {
      item = lookup(id);
      editable(item);
    }
    if (op === "component") {
      const result = makeComponent(layers, [item.id], item.name, variant?.trim() ?? "Default");
      if (!result) throw new Error("Cannot convert an instance or nested main component into a main component.");
      layers = result.layers;
      item = lookup(result.id);
    }
    if (op === "variant") {
      const family = item.component?.family;
      if (!family) throw new Error("Select a main component on this page to create a variant.");
      const name = variant!.trim();
      const duplicate = (layer: Layer) => layer.component?.family === family &&
        layer.component.variant.toLowerCase() === name.toLowerCase();
      if (layers.some(duplicate) || view.mains.some(main => duplicate(main.root))) {
        throw new Error("Variant name already in use.");
      }
      const result = addVariant(layers, item, name)!;
      layers = result.layers;
      item = lookup(result.id);
    }
    if (op === "delete") {
      if (Object.keys(props).length || texts) throw new Error("Delete accepts only an id.");
      const ids = subtree(layers, [item.id]);
      if (layers.some(l => ids.has(l.id) && l.locked)) throw new Error("Cannot delete locked descendants.");
      ids.forEach(key => removed.add(key));
      layers = layers.filter(l => !ids.has(l.id));
      return { op, id: item.id, deleted: ids.size };
    }
    if (op === "update" && !texts?.length && !Object.keys(props).length) throw new Error("Empty update.");
    if (creating) {
      layers.push(item);
      editable(item);
      if (ref) refs.set(ref, item.id);
    }
    const patch = properties(view, item, props);
    // Preserve explicitly requested sizing modes even if the same change sets the initial size.
    const resizeGroup = item.kind === "group" && !item.autoLayout && !creating &&
      (patch.width !== undefined || patch.height !== undefined);
    if (resizeGroup) {
      layers = patchLayer(layers, layout(layers), item, { width: patch.width ?? item.width, height: patch.height ?? item.height });
    }
    let updated = { ...lookup(item.id), ...patch };
    if (patch.width !== undefined && !patch.widthMode) delete updated.widthMode;
    if (patch.height !== undefined && !patch.heightMode) delete updated.heightMode;
    if (item.instance) {
      updated = recordOverrides([item], [updated])[0];
      if (texts) {
        const main = view.mains.find(m => m.root.id === item.instance!.mainId);
        if (!main) throw new Error("Missing component source.");
        const slots = new Set(textSlots(main).map(t => t.slot));
        const labels = { ...item.instance.texts };
        for (const { slot, text } of texts) {
          if (!slots.has(slot)) throw new Error("Unknown component text slot.");
          labels[slot] = text;
        }
        updated.instance = { ...updated.instance!, texts: labels };
      }
    } else if (texts) throw new Error("Only instances accept texts.");
    layers[layers.findIndex(l => l.id === item.id)] = updated;
    touched.add(item.id);
    return { op, id: item.id, ref };
  });
  const selected = [...touched].filter(id => !removed.has(id));
  for (const id of selected) {
    const item = lookup(id);
    if (item.kind === "group" && !item.autoLayout && !item.instance && !layers.some(l => l.parent === id)) {
      throw new Error("An ordinary group needs at least one child.");
    }
  }
  return { layers, selected, results };
}

const stageLimit = 12;
type Library = Pick<StudioView, "layers" | "mains" | "styles">;
const same = (a?: Layer, b?: Layer) => a === b || !!a && !!b && JSON.stringify(a) === JSON.stringify(b);
const byId = (layers: Layer[]) => new Map(layers.map(item => [item.id, item]));

// Layers added, edited or removed by the user or another agent since this agent read them.
function foreignLayers(known: Layer[], layers: Layer[]) {
  const foreign = new Set<string>();
  if (known === layers) return foreign;
  const before = byId(known), after = byId(layers);
  for (const id of new Set([...before.keys(), ...after.keys()])) if (!same(before.get(id), after.get(id))) foreign.add(id);
  return foreign;
}
// Parallel work is safe as long as nobody else changed the layers an operation builds on.
function rejectConflicts(known: Layer[], layers: Layer[], foreign: Set<string>, operations: Operation[]) {
  if (!foreign.size) return;
  const before = byId(known), after = byId(layers);
  const childOf = (parent?: string) => (item: Layer) => item.parent === parent;
  for (const { op, id, parent, props } of operations) {
    let ids: string[] = [];
    if (op === "update") ids = [id!];
    else if (id) ids = [...subtree(known, [id]), ...subtree(layers, [id])];
    // New content must not land on siblings the agent has never seen. Roots without x get free space.
    else if (parent ? before.has(parent) || after.has(parent) : props?.x !== undefined) {
      ids = [...parent ? [parent] : [], ...[...known, ...layers].filter(childOf(parent)).map(item => item.id)];
    }
    const conflict = ids.find(key => foreign.has(key));
    if (conflict) {
      const name = (after.get(conflict) ?? before.get(conflict))!.name;
      throw new Error(`Design changed: layer "${name}" was edited by the user or another agent. Nothing was applied. Call studio_read again.`);
    }
  }
}
export function createStudioTools() {
  // Concurrent turns can read the same page. Release their snapshots with the turn.
  // known holds the layers as this agent last saw them, which can lag behind the page.
  const snapshots = new WeakMap<StudioRequest, Library & { known: Layer[]; revision: string }>();
  function advance(request: StudioRequest, known: Layer[], foreign: Set<string>, next: Library | void) {
    snapshots.delete(request);
    if (!next) return;
    const revision = crypto.randomUUID();
    snapshots.set(request, { ...next, revision, known: foreign.size
      ? [...next.layers.filter(item => !foreign.has(item.id)), ...known.filter(item => foreign.has(item.id))] : next.layers });
    return revision;
  }
  return (view: StudioView, request: StudioRequest, name: string, input: unknown, commit: (layers: Layer[], selected: string[]) => Library | void) => {
    const { target, layers, mains, styles } = view;
    if (request.project !== target.project || request.fileId !== target.fileId || request.pageId !== target.pageId) {
      throw new Error("The Studio page has changed. Return to the original page and send a new request.");
    }
    const tool = tools.find(tool => tool.name === name);
    if (!tool) throw new Error("Unknown Studio tool.");
    check(tool.inputSchema, input, name);
    const snapshot = snapshots.get(request);
    const current = snapshot && snapshot.layers === layers && snapshot.known === layers &&
      snapshot.mains === mains && snapshot.styles === styles;
    const selection = request.selection.map(item => item.id);
    if (name === "studio_read") {
      const { requestId, offset = 0 } = input as { requestId: string; offset?: number };
      if (requestId !== request.requestId) throw new Error("This Studio request is no longer active.");
      const revision = current ? snapshot.revision : crypto.randomUUID();
      if (!current) snapshots.set(request, { layers, mains, styles, revision, known: layers });
      return readPage(view, selection, revision, offset);
    }
    const { revision, operations } = input as { revision: string; operations: Operation[] };
    if (!snapshot || revision !== snapshot.revision) throw new Error("Design changed. Call studio_read again.");
    const { known } = snapshot;
    const foreign = foreignLayers(known, layers);
    if (name === "studio_screenshot") {
      const { layerId, page } = input as { layerId?: string; page?: boolean };
      if (page && layerId) throw new Error("Specify page or layerId, not both.");
      return screenshot(view, page ? [] : layerId ? [layerId] : selection, foreign.size > 0);
    }
    if (name === "studio_export") {
      const { layerId, format, offset = 0 } = input as { layerId?: string; format: StudioFormat; offset?: number };
      if (!layerId && selection.length !== 1) throw new Error("Provide a single layerId to export.");
      const id = layerId ?? selection[0];
      rejectConflicts(known, layers, foreign, [{ op: "component", id }]);
      const { filename, code } = exportStudio(layers, id, format, view.fontFamily);
      if (offset >= code.length) throw new Error("Invalid code offset.");
      let end = offset + 16000;
      // Keep UTF-16 surrogate pairs together across JSON replies.
      if (/[\uD800-\uDBFF]/.test(code[end - 1])) end--;
      return { layerId: id, filename, code: code.slice(offset, end), nextOffset: end < code.length ? end : undefined };
    }
    if (name === "studio_image") {
      const { path, data, mimeType, name: imageName } = input as StudioImageInput;
      if (!!path === !!data) throw new Error("Provide path or data, not both.");
      if (data && !mimeType) throw new Error("data requires mimeType.");
      // importImages appends to the layers present once the file has been stored.
      // Other tools stay synchronous; only this one returns a Promise.
      return view.importImages({ path, data, mimeType, name: imageName }).then(result => {
        const next = commit(result.layers, result.selected);
        // Other agents may have edited the page while the file was loading.
        const added = new Set(result.selected);
        const changed = foreignLayers(known, result.layers.filter(item => !added.has(item.id)));
        return { inserted: result.selected.length, layerIds: result.selected, revision: advance(request, known, changed, next) };
      });
    }
    if (name !== "studio_apply" || request.action) throw new Error("This Studio action is read-only.");
    // The user watches the canvas. Refuse a whole design in one call, but keep bulk edits.
    if (operations.filter(({ op }) => op === "create" || op === "instance").length > stageLimit) {
      throw new Error(`Nothing was applied. Build in stages: at most ${stageLimit} new layers per studio_apply. Send the frame and main containers first, then one section per call using the returned revision and layer IDs.`);
    }
    rejectConflicts(known, layers, foreign, operations);
    const edit = editPage(view, operations);
    const next = commit(edit.layers, edit.selected);
    // A staged build continues from its own edit and still notices everyone else's.
    return { applied: edit.results, layerCount: edit.layers.length, revision: advance(request, known, foreign, next) };
  };
}
