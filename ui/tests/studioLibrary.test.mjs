import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { reactive } from "vue";
import {
  cloneLayers, copyLayers, copyPage, defaultLayout, layer, layout, newFile, newPage, newProject,
  pasteLayers, patchLayer, roots, subtree,
} from "../src/lib/studio.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (context.parentURL?.endsWith("/lib/studioLibrary.ts") && specifier === "./studio") return next("./studio.ts", context);
    return next(specifier, context);
  },
});
const {
  addVariant, canApplyStyle, canCreateComponent, canMoveMains, captureStyle, components, detachInstance, editStyle, insertInstance,
  localPatch, makeComponent, recordOverrides, refreshLibrary, restoreLayers, stylePatch, wouldRecurse,
} = await import("../src/lib/studioLibrary.ts");
hooks.deregister();

function fixture() {
  const frame = { ...layer("frame", "Button", 20, 30), autoLayout: defaultLayout("x"), widthMode: "hug", heightMode: "hug" };
  const label = layer("text", "Label", 4, 8, frame.id);
  const project = newProject("Kit", "Components", [frame, label]);
  const source = project.files[0].pages[0];
  source.layers = makeComponent(source.layers, [frame.id], "Button", "Default").layers;
  const target = newPage("Screens");
  project.files.push(newFile("Product", target));
  refreshLibrary(project, source);
  const instance = insertInstance(components(project)[0], { x: 500, y: 350 });
  target.layers = [instance];
  refreshLibrary(project, target);
  return { project, source, target, frame, label, instance };
}

test("legacy projects have empty libraries and component creation preserves the page", () => {
  const a = layer("rectangle", "A", 10, 10);
  const b = layer("text", "B", 90, 20);
  const legacy = newProject("Design", "Page", [a, b]);
  const page = legacy.files[0].pages[0];
  const before = page.layers;
  refreshLibrary(legacy, page);
  assert.equal(page.layers, before);
  assert.deepEqual(components(legacy), []);
  const group = makeComponent(page.layers, [a.id, b.id], "Tile", "Default");
  assert.equal(before[0].parent, undefined);
  assert.deepEqual(layout(group.layers).slice(1).map(l => l.x), [10, 90]);
  assert.equal(canCreateComponent(group.layers, [a.id]), false);
  assert.equal(canCreateComponent(group.layers, [group.id]), false);
  assert.equal(canCreateComponent([a, { ...b, parent: a.id }], [a.id, b.id]), false);
});

test("live instances mirror structure across files and keep their own position, identity and selection boundary", () => {
  const { project, source, target, frame, label, instance } = fixture();
  const before = target.layers;
  source.layers = [
    { ...source.layers[0], x: 300, radius: 14 },
    layer("ellipse", "Dot", 0, 0, frame.id),
    { ...label, text: "New" },
  ];
  refreshLibrary(project, source);
  const [copy, dot, text] = target.layers;
  assert.equal(copy.id, instance.id);
  assert.equal(copy.x, instance.x);
  assert.equal(copy.radius, 14);
  assert.equal(text.id, before[1].id);
  assert.equal(text.text, "New");
  assert.equal(before[1].text, "Label");
  assert.equal(text.parent, copy.id);
  assert.equal(text.x, dot.x + dot.width + 12);
  assert.deepEqual(roots(layout(target.layers), [dot.id]), []);
  assert.deepEqual(roots(layout(target.layers), target.layers.map(l => l.id)), [copy.id]);
  source.layers = source.layers.filter(l => l.id !== label.id);
  refreshLibrary(project, source);
  assert.equal(target.layers.length, 2);
  assert.equal(target.layers[1].id, dot.id);
});

test("switching variants preserves text overrides by slot through rename, reorder and reload", () => {
  const { project, source, target, label, frame } = fixture();
  const variant = addVariant(source.layers, source.layers[0], "Compact");
  source.layers = variant.layers.map(item => item.id === variant.id ? { ...item, fill: "#002255" }
    : item.slot === label.id ? { ...item, name: "Caption", text: "Different" } : item);
  assert.equal(components(project).length, 2);
  const [first, child] = target.layers;
  target.layers[0] = { ...first, instance: { mainId: variant.id, texts: { [child.slot]: "Save" } } };
  refreshLibrary(project, target);
  assert.equal(target.layers[1].text, "Save");
  assert.equal(target.layers[1].name, "Caption");
  assert.equal(target.layers[0].fill, "#002255");
  const reloaded = JSON.parse(JSON.stringify(project));
  const screen = reloaded.files[1].pages[0];
  screen.layers[0].instance.mainId = frame.id;
  refreshLibrary(reloaded, screen);
  assert.equal(screen.layers[1].text, "Save");
  assert.equal(screen.layers[1].id, child.id);
  screen.layers[0].instance = { mainId: frame.id };
  refreshLibrary(reloaded, screen);
  assert.equal(screen.layers[1].text, "Label");
});

test("instance appearance overrides survive source edits until reset, reflow does not become an override", () => {
  const { project, source, target } = fixture();
  const next = patchLayer(target.layers, layout(target.layers), target.layers[0], { fill: "#111111", width: 120 });
  target.layers = recordOverrides(target.layers, next);
  refreshLibrary(project, target);
  source.layers = source.layers.map(l => ({ ...l, fill: "#eeeeee", radius: 21, height: 60 }));
  refreshLibrary(project, source);
  const local = target.layers[0];
  assert.equal(local.fill, "#111111");
  assert.equal(local.radius, 21);
  assert.equal(local.width, 120);
  assert.equal(local.height, 92);
  assert.equal(local.widthMode, undefined);
  target.layers[0] = { ...local, instance: { mainId: local.instance.mainId } };
  refreshLibrary(project, target);
  assert.equal(target.layers[0].fill, "#eeeeee");
  assert.equal(target.layers[0].widthMode, "hug");
});

test("plain group instances scale their child geometry without mutating the main", () => {
  const a = layer("ellipse", "A", 0, 0);
  const b = layer("ellipse", "B", 100, 0);
  const project = newProject("Kit", "Page", makeComponent([a, b], [a.id, b.id], "Pair", "Default").layers);
  const page = project.files[0].pages[0];
  const instance = insertInstance(components(project)[0], { x: 450, y: 100 });
  page.layers = [...page.layers, instance];
  refreshLibrary(project, page);
  assert.equal(page.layers.length, 6);
  const next = patchLayer(page.layers, layout(page.layers), page.layers.find(l => l.id === instance.id), { width: 400 });
  page.layers = recordOverrides(page.layers, next);
  refreshLibrary(project, page);
  assert.deepEqual(page.layers.filter(l => l.parent === instance.id).map(l => l.width), [200, 200]);
  assert.equal(page.layers.find(l => l.id === a.id).width, 100);
});

test("copies, pasted mains and duplicated pages produce independent instances", () => {
  const { project, source, target, frame } = fixture();
  const duplicate = copyPage(source, "Copy");
  project.files[0].pages.push(duplicate);
  const pasted = pasteLayers(target.layers, copyLayers(source.layers, [frame.id]));
  target.layers = pasted.layers;
  refreshLibrary(project, source);
  assert.equal(components(project).length, 1);
  assert.equal(duplicate.layers[0].instance.mainId, frame.id);
  assert.equal(target.layers[2].instance.mainId, frame.id);
  const ids = [...source.layers, ...target.layers, ...duplicate.layers].map(l => l.id);
  assert.equal(new Set(ids).size, 8);
  const cloned = cloneLayers(target.layers, [pasted.ids[0]]);
  assert.equal(cloned.copies[1].parent, cloned.ids[0]);
});

test("missing mains preserve the last rendered layers, undo reconnects and detach is permanent", () => {
  const { project, source, target, instance } = fixture();
  const saved = source.layers;
  const rendered = target.layers;
  source.layers = [];
  refreshLibrary(project, target);
  assert.deepEqual(target.layers, rendered);
  source.layers = [saved[0], { ...saved[1], text: "Back" }];
  refreshLibrary(project, source);
  assert.equal(target.layers[1].text, "Back");
  target.layers = detachInstance(target.layers, instance.id);
  source.layers = saved;
  refreshLibrary(project, source);
  assert.equal(target.layers[1].text, "Back");
  assert.equal(target.layers[0].instance, undefined);
  assert.equal(target.layers[1].slot, undefined);
  assert.equal(subtree(target.layers, [instance.id]).size, 2);
});

test("color and text style defaults clear old attributes after JSON round trips and never replace content", () => {
  const text = layer("text", "Body", 0, 0);
  const color = JSON.parse(JSON.stringify(captureStyle(text, "color", "Ink")));
  const type = JSON.parse(JSON.stringify(captureStyle(text, "typography", "Content")));
  const active = { ...text, text: "Hello", gradient: { type: "radial", end: "#111111", angle: 45 }, fillOpacity: 50,
    fontWeight: 700, italic: true, fontFamily: "lora", textAlign: "right", ...stylePatch(color), ...stylePatch(type) };
  assert.equal(active.text, "Hello");
  for (const key of ["fontFamily", "gradient", "italic", "fontWeight", "fillOpacity", "textAlign"]) assert.equal(active[key], undefined);
  assert.equal(canApplyStyle(layer("rectangle", "A", 5, 5), type.kind), false);
  assert.deepEqual(localPatch(active, { fontSize: 36 }), { fontSize: 36, textStyleId: undefined });
  assert.deepEqual(localPatch(active, { fillOpacity: 55 }), { fillOpacity: 55, colorStyleId: undefined });
  assert.deepEqual(localPatch(active, { text: "new" }), { text: "new" });
});

test("updating a linked style remeasures Hug text across files, including instance overrides", () => {
  const { project, source, target, label } = fixture();
  const style = captureStyle(label, "typography", "Title");
  project.styles = [style];
  source.layers[1] = { ...label, ...stylePatch(style), heightMode: "hug" };
  const measure = item => ({ width: 120, height: item.fontSize * item.text.length });
  target.layers[0].instance.texts = { [label.id]: "OK" };
  const update = captureStyle({ ...label, fontSize: 32 }, "typography", "Title", style.id);
  const undo = editStyle(project, { id: style.id, expected: style, value: update });
  refreshLibrary(project, target, measure, true);
  assert.equal(target.layers[0].height, 96);
  assert.equal(source.layers[0].height, 192);
  editStyle(project, undo);
  refreshLibrary(project, target, measure, true);
  assert.equal(target.layers[0].height, 80);
  assert.equal(source.layers[0].height, 152);
});

test("style undo is scoped to the affected style and protects newer changes on other pages", () => {
  const { project, source } = fixture();
  const state = reactive(project);
  const color = captureStyle(source.layers[0], "color", "Brand");
  const font = captureStyle(source.layers[1], "typography", "Body");
  const undo = editStyle(state, { id: color.id, value: color });
  editStyle(state, { id: font.id, value: font });
  const redo = editStyle(state, undo);
  assert.deepEqual(state.styles.map(s => s.name), ["Body"]);
  editStyle(state, redo);
  const current = state.styles.find(s => s.id === color.id);
  editStyle(state, { id: color.id, expected: current, value: { ...current, name: "New" } });
  assert.equal(editStyle(state, undo), undefined);
  assert.deepEqual(state.styles.map(s => s.name), ["Body", "New"]);
});

test("composed components refresh in dependency order and repeated buttons keep independent labels", () => {
  const { project, source, target, frame, label } = fixture();
  const card = { ...layer("frame", "Card", 0, 0), autoLayout: defaultLayout(), heightMode: "hug" };
  const main = components(project)[0];
  const buttons = [0, 1].map(() => insertInstance(main, { x: 0, y: 0 }, card.id));
  target.layers = makeComponent([card, ...buttons], [card.id], "Card", "Default").layers;
  project.files.reverse();
  refreshLibrary(project, target);
  const catalog = components(project);
  assert.equal(wouldRecurse(catalog, frame.id, [card.id]), true);
  assert.equal(wouldRecurse(catalog, card.id, [frame.id]), false);
  const screen = newPage("Checkout", [insertInstance(catalog[0], { x: 250, y: 250 })]);
  project.files[0].pages.push(screen);
  refreshLibrary(project, screen);
  const labels = screen.layers.filter(l => l.kind === "text");
  assert.equal(labels.length, 2);
  assert.notEqual(labels[0].slot, labels[1].slot);
  screen.layers[0].instance.texts = { [labels[0].slot]: "One" };
  const variant = addVariant(target.layers, target.layers[0], "Other");
  target.layers = variant.layers;
  screen.layers[0].instance.mainId = variant.id;
  source.layers = [source.layers[0], { ...label, text: "Two", height: 50 }];
  refreshLibrary(project, source);
  assert.deepEqual(screen.layers.filter(l => l.kind === "text").map(l => l.text), ["One", "Two"]);
  assert.equal(screen.layers[0].height, 2 * (50 + 32) + 32 + 12);
  assert.equal(screen.layers.filter(l => l.instance).length, 1);
  assert.equal(new Set(screen.layers.map(l => l.id)).size, 5);
  const copied = copyPage(target, "Duplicated kit");
  project.files[0].pages.push(copied);
  refreshLibrary(project, copied);
  assert.equal(copied.layers.length, 10);
  assert.equal(copied.layers.filter(l => l.instance).length, 2);
});

test("cycles from old history cannot expand forever", () => {
  const { project, source, frame } = fixture();
  const cyclic = insertInstance(components(project)[0], { x: 50, y: 50 }, frame.id);
  source.layers.push(cyclic);
  assert.equal(wouldRecurse(components(project), frame.id, [frame.id]), true);
  refreshLibrary(project, source);
  assert.equal(source.layers.length, 3);
});

test("cutting a main to another page reconnects instances and undo on the source cannot create duplicate IDs", () => {
  const { project, source, target, frame } = fixture();
  const original = source.layers;
  const clipboard = copyLayers(source.layers, [frame.id]);
  assert.equal(canMoveMains(project, clipboard.copies), false);
  source.layers = [];
  assert.equal(canMoveMains(project, clipboard.copies), true);
  const pasted = pasteLayers(target.layers, clipboard, undefined, true);
  assert.equal(pasted.ids[0], frame.id);
  target.layers = pasted.layers.map(l => l.id === frame.id ? { ...l, fill: "#222222" } : l);
  refreshLibrary(project, target);
  assert.equal(target.layers[0].fill, "#222222");
  assert.equal(canMoveMains(project, clipboard.copies), false);
  const restored = restoreLayers(project, source.id, original, [frame.id]);
  source.layers = restored.layers;
  refreshLibrary(project, source);
  assert.equal(components(project).length, 1);
  assert.deepEqual(restored.selection, [source.layers[0].id]);
  assert.equal(source.layers[0].instance.mainId, frame.id);
  assert.equal(new Set([...source.layers, ...target.layers].map(l => l.id)).size, 6);
});

test("copied components made from frames can be pasted inside another Auto Layout frame", () => {
  const { source, frame } = fixture();
  const card = { ...layer("frame", "Card", 0, 0), autoLayout: defaultLayout() };
  const pasted = pasteLayers([card], copyLayers(source.layers, [frame.id]), card);
  assert.equal(pasted.layers[1].parent, card.id);
  assert.equal(pasted.layers[1].instance.mainId, frame.id);
  assert.equal(pasted.layers[2].parent, pasted.ids[0]);
});
