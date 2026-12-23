import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { reactive } from "vue";
import { studioSessions } from "../src/lib/studioSessions.ts";
import { layer, newProject, layout } from "../src/lib/studio.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (/\/lib\/studio(Agent|Library|Export)\.ts$/.test(context.parentURL) && ["./studio", "./studioLibrary", "./studioExport", "./studioStyle"].includes(specifier)) {
      return next(specifier + ".ts", context);
    }
    return next(specifier, context);
  },
});
const { createStudioTools } = await import("../src/lib/studioAgent.ts");
const { captureStyle, components, insertInstance, makeComponent, recordOverrides, refreshLibrary } = await import("../src/lib/studioLibrary.ts");
hooks.deregister();

function fixture(layers = [], styles = []) {
  const project = reactive({ ...newProject("UI", "Page", layers), styles });
  const page = project.files[0].pages[0];
  const target = { project: "/test", fileId: project.fileId, pageId: page.id, file: "UI", page: "Page", selection: [] };
  const request = { ...target, requestId: crypto.randomUUID() };
  const view = { target, layers: page.layers, styles: project.styles, fonts: ["manrope"], selection: [], mains: components(project) };
  const previous = [];
  const invoke = createStudioTools();
  const exec = (name, args, turn = request) => invoke(view, turn, name, args, (next, selected) => {
    previous.push(page.layers);
    page.layers = recordOverrides(page.layers, next);
    refreshLibrary(project, page);
    Object.assign(view, { layers: page.layers, selection: selected, mains: components(project) });
    return view;
  });
  const read = (offset = 0) => exec("studio_read", { requestId: request.requestId, offset });
  const apply = (operations, revision = read().revision) => exec("studio_apply", { revision, operations });
  return { exec, request, view, page, read, apply, previous };
}

const frame = { op: "create", kind: "frame", ref: "screen", props: { name: "Welcome", width: 320, height: 480 } };
const title = { op: "create", kind: "text", parent: "screen", props: { name: "Heading", text: "Welcome", fontFamily: "manrope" } };

test("one batch creates nested layers with Auto Layout and project styles in one undo step", () => {
  const color = captureStyle({ fill: "#c18725" }, "color", "Brand");
  const font = captureStyle({ fontSize: 28, fontWeight: 700 }, "typography", "Title");
  const { apply, previous, read, page } = fixture([], [color, font]);
  const result = apply([
    { ...frame, props: { ...frame.props, autoLayout: { direction: "y", paddingY: 20 } } },
    { ...title, props: { text: "Start", widthMode: "fill", textStyleId: font.id, colorStyleId: color.id } },
  ]);
  const [card, heading] = page.layers;
  assert.equal(result.applied[0].id, card.id);
  assert.equal(heading.parent, card.id);
  assert.deepEqual([heading.width, heading.x, heading.y, heading.text, heading.fontSize, heading.fill], [288, 16, 20, "Start", 28, "#c18725"]);
  assert.deepEqual(previous, [[]]);
  assert.equal(read().styles.length, 2);
  apply([{ op: "update", id: heading.id, props: { text: "Done", fill: "#333333" } }]);
  assert.equal(page.layers[1].colorStyleId, undefined);
  assert.equal(page.layers[1].textStyleId, font.id);
  assert.equal(previous[1][1].text, "Start");
  apply([{ op: "delete", id: card.id }]);
  assert.deepEqual(page.layers, []);
  assert.equal(previous[2].length, 2);
});

test("two Studio threads keep separate revisions and can both add artboards", () => {
  const { read, exec, apply, request, previous } = fixture();
  const other = { ...request, requestId: crypto.randomUUID() };
  const readOther = () => exec("studio_read", { requestId: other.requestId }, other);
  const first = read().revision;
  const second = readOther().revision;
  assert.notEqual(first, second);
  assert.equal(read().revision, first);
  assert.equal(readOther().revision, second);
  assert.throws(() => apply([frame], second), /changed/);
  apply([frame], first);
  exec("studio_apply", { revision: second, operations: [frame] }, other);
  assert.equal(previous.length, 2);
  const [a, b] = read().layers;
  assert.ok(b.x >= a.x + a.width);
});

test("reads are paged and revisions are scoped to one request and page", () => {
  const { read, exec, apply, view, request, previous } = fixture(Array.from({ length: 55 }, () => layer("ellipse", "dot", 0, 0)));
  const first = read(), last = read(first.nextOffset);
  assert.equal(first.layers.length + last.layers.length, 55);
  assert.equal(last.revision, first.revision);
  assert.equal(last.nextOffset, undefined);
  assert.throws(() => exec("studio_read", { requestId: "other" }), /no longer active/);
  for (const key of ["project", "fileId", "pageId"]) {
    assert.throws(() => exec("studio_read", { requestId: request.requestId }, { ...request, [key]: "elsewhere" }), /page has changed/);
  }
  assert.throws(() => exec("studio_apply", { revision: first.revision, operations: [frame] }, { ...request, requestId: "other" }), /changed/);
  view.layers = view.layers.map((item, index) => index ? item : { ...item, fill: "#000000" });
  assert.throws(() => apply([{ op: "update", id: view.layers[0].id, props: { x: 5 } }], first.revision), /"dot" was edited/);
  const fresh = read();
  apply([frame], fresh.revision);
  assert.throws(() => apply([frame], fresh.revision), /changed/);
  assert.equal(previous.length, 1);
});

test("a bad operation leaves the document and history intact, including nested settings", () => {
  const { read, apply, previous, page } = fixture();
  const { revision } = read();
  const original = page.layers;
  const failures = [
    frame, { ...title, parent: "missing" }, { op: "delete", id: "absent" },
    ...[{ fill: "url(https://example.org)" }, { width: NaN }, { fontFamily: "unknown" }, { height: -1 },
      { stroke: { color: "#ffffff", style: "inset", width: 2 } }, { instance: { mainId: "foreign" } },
      { parent: "screen" }, { id: "mine" }, { hidden: true }, { constructor: {} }, JSON.parse('{"__proto__":{"kind":"text"}}'),
      { colorStyleId: "other-project" }, { autoLayout: { direction: "y" } }].map(props => ({ ...title, props })),
  ];
  for (const failure of failures) assert.throws(() => apply([frame, failure], revision), JSON.stringify(failure));
  assert.throws(() => apply(Array(101).fill(frame), revision));
  assert.equal(previous.length, 0);
  assert.equal(page.layers, original);
  assert.equal(page.layers.length, 0);
});

test("locked subtrees and instance children cannot be silently replaced", () => {
  const parent = layer("frame", "Page", 0, 0);
  const locked = { ...layer("group", "Guard", 1, 1, parent.id), locked: true };
  const child = layer("text", "Child", 2, 2, locked.id);
  const { apply, previous } = fixture([parent, locked, child]);
  assert.throws(() => apply([{ op: "delete", id: parent.id }]), /locked/);
  assert.throws(() => apply([{ op: "update", id: child.id, props: { text: "change" } }]), /locked/);
  assert.throws(() => apply([{ ...title, parent: locked.id }]), /locked/);
  assert.equal(previous.length, 0);
});

test("instances follow the library and keep their own text and fill through a source change", () => {
  const card = layer("frame", "Button", 0, 0);
  const label = layer("text", "Label", 0, 0, card.id);
  const main = makeComponent([card, label], [card.id], "Button", "Primary");
  const { read, apply, page } = fixture(main.layers);
  const component = read().components[0];
  const op = { op: "instance", componentId: component.id, texts: [{ slot: component.texts[0].slot, text: "Save" }], props: { x: 480, fill: "#121212" } };
  assert.throws(() => apply([{ ...op, parent: card.id }]), /Circular/);
  assert.throws(() => apply([{ ...op, texts: [{ slot: "foreign", text: "Save" }] }]), /slot/);
  apply([op]);
  const copy = page.layers.find(l => l.instance);
  const inner = page.layers.find(l => l.parent === copy.id);
  assert.equal(inner.text, "Save");
  assert.throws(() => apply([{ op: "delete", id: inner.id }]), /instance/);
  assert.throws(() => apply([{ ...title, parent: copy.id }]), /parent/);
  apply([{ op: "update", id: card.id, props: { width: 240, fill: "#000000" } }]);
  const updated = page.layers.find(l => l.instance);
  assert.deepEqual([updated.x, updated.width, updated.fill], [480, 240, "#121212"]);
  assert.equal(page.layers.find(l => l.parent === copy.id).text, "Save");
});

test("a queued review stays bound to the submitted selection and cannot edit", async () => {
  const layers = Array.from({ length: 43 }, () => layer("ellipse", "dot", 0, 0));
  const parent = Object.assign(layer("frame", "card", 100, 50), { width: 150, height: 90 });
  const label = Object.assign(layer("text", "title", 18, 10, parent.id), { width: 60, height: 20, rotation: 90 });
  const { view, request, read, exec, apply, previous } = fixture([...layers, parent, label]);
  request.action = "review";
  request.selection = [label];
  view.target.selection = [parent];
  const { selection, selectedLayers, revision } = read();
  assert.deepEqual(selection, [label.id]);
  assert.equal(selectedLayers[0].offset, 40);
  const crops = [];
  view.screenshot = async area => { crops.push(area); return "PNG"; };
  const shot = await exec("studio_screenshot", { revision });
  assert.equal(shot.__mcp_image.mimeType, "image/png");
  assert.equal(shot.__mcp_image.data, "PNG");
  assert.deepEqual(crops[0], { x: 138, y: 40, width: 20, height: 60 });
  await exec("studio_screenshot", { revision, layerId: parent.id });
  assert.deepEqual(crops[1], { x: 100, y: 50, width: 150, height: 90 });
  await exec("studio_screenshot", { revision, page: true });
  assert.deepEqual(crops[2], { x: 0, y: 0, width: 250, height: 140 });
  assert.throws(() => apply([frame], revision), /read-only/);
  assert.equal(previous.length, 0);
});

test("screenshots reject stale revisions, unrelated DOM, hidden content and missing selections", async () => {
  const hidden = { ...layer("frame", "hidden", 0, 0), hidden: true };
  const child = layer("text", "secret", 0, 0, hidden.id);
  const { read, exec, request } = fixture([hidden, child, layer("text", "other", 0, 0)]);
  request.selection = [{ id: "deleted" }];
  const { revision, selectedLayers } = read();
  assert.ok(selectedLayers[0].missing);
  assert.throws(() => exec("studio_screenshot", { revision, selector: "body" }), /Unknown field/);
  assert.throws(() => exec("studio_screenshot", { revision, page: true, layerId: child.id }), /not both/);
  for (const args of [{}, { layerId: child.id }, { layerId: "elsewhere" }]) {
    await assert.rejects(exec("studio_screenshot", { revision, ...args }), /visible/);
  }
  read();
  assert.throws(() => exec("studio_screenshot", { revision: "stale" }), /changed/);
});

test("studio_export returns the submitted instance with overrides, never writes or changes the selection", () => {
  const card = layer("frame", "Button", 30, 50);
  const label = layer("text", "Label", 6, 8, card.id);
  const main = makeComponent([card, label], [card.id], "Button", "Primary");
  const { read, apply, page, exec, request, previous } = fixture(main.layers);
  const component = read().components[0];
  apply([{ op: "instance", componentId: component.id, texts: [{ slot: component.texts[0].slot, text: "Send" }] }]);
  request.selection = [page.layers.find(l => l.instance)];
  request.action = "vue";
  const { revision } = read();
  const result = exec("studio_export", { revision, format: "vue" });
  assert.equal(result.layerId, request.selection[0].id);
  assert.match(result.code, /<Button /);
  assert.match(result.code, /Send/);
  assert.equal(previous.length, 1);
  assert.throws(() => apply([frame], revision), /read-only/);
  assert.throws(() => exec("studio_export", { revision, format: "vue", path: "file.vue" }), /Unknown field/);
  assert.throws(() => exec("studio_export", { revision, format: "tsx" }), /Invalid/);
  assert.throws(() => exec("studio_export", { revision: "old", format: "html" }), /changed/);
});

test("studio_export chunks reassemble exactly and never split a unicode pair", () => {
  const text = { ...layer("text", "line", 0, 0), text: "🎨".repeat(20000) };
  const { read, exec } = fixture([text]);
  const { revision } = read();
  assert.throws(() => exec("studio_export", { revision, format: "html" }), /single layerId/);
  let offset = 0;
  let code = "";
  do {
    const result = exec("studio_export", { revision, format: "html", layerId: text.id, offset });
    assert.ok(result.code.length <= 16000 && result.code.isWellFormed());
    code += result.code;
    offset = result.nextOffset;
  } while (offset);
  assert.ok(code.includes(text.text));
});

test("variant clones the selected main with its slot identity and validates the whole batch", () => {
  const card = layer("frame", "Card", 20, 30);
  const label = layer("text", "Label", 10, 8, card.id);
  const main = makeComponent([card, label], [card.id], "Card", "Default");
  const { apply, page, previous, read } = fixture(main.layers);
  const op = { op: "variant", id: card.id, variant: "Muted", props: { fill: "#aaaaaa" } };
  assert.throws(() => apply([{ ...op, id: label.id }]), /main component/);
  assert.throws(() => apply([{ ...op, variant: " default " }]), /already in use/);
  assert.throws(() => apply([op, op]), /already in use/);
  assert.throws(() => apply([{ ...op, variant: undefined }]));
  assert.throws(() => apply([{ ...op, op: "update" }]), /variant/);
  assert.equal(previous.length, 0);
  assert.equal(page.layers.length, 2);
  const { applied } = apply([op]);
  const variant = page.layers.find(item => item.id === applied[0].id);
  assert.equal(previous.length, 1);
  assert.deepEqual(variant.component, { family: main.layers[0].component.family, variant: "Muted" });
  assert.equal(variant.fill, op.props.fill);
  assert.equal(page.layers[0].fill, card.fill);
  const [first, second] = read().components;
  assert.equal(first.texts[0].slot, second.texts[0].slot);
});

test("Studio creates all extra shapes in two stages and preserves their geometry on read", () => {
  const kinds = ["line", "arrow", "doubleArrow", "chevron", "triangle", "diamond", "pentagon", "hexagon", "octagon", "star", "cross", "callout", "tooltip", "tag", "bookmark", "ribbon"];
  const { apply, previous, read } = fixture();
  const operations = kinds.map(kind => ({ op: "create", kind, props: { fill: "#3388cc", rotation: 30 } }));
  const { revision } = apply(operations.slice(0, 12));
  apply(operations.slice(12), revision);
  assert.equal(previous.length, 2);
  const { layers } = read();
  assert.deepEqual(layers.map(item => item.kind), kinds);
  assert.ok(layers.every(item => item.width > 0 && item.height > 0 && item.rotation === 30));
});

test("component promotes an existing frame in place and exposes its slots for instances", () => {
  const card = layer("frame", "Card", 32, 48);
  const label = layer("text", "Title", 4, 8, card.id);
  const { apply, read, page, previous } = fixture([card, label]);
  assert.equal(read().components.length, 0);
  apply([{ op: "component", id: card.id, props: { name: "Base card" } }]);
  const [main] = read().components;
  assert.deepEqual([main.id, main.name, main.variant], [card.id, "Base card", "Default"]);
  assert.equal(page.layers[1].parent, card.id);
  assert.equal(previous[0][0].component, undefined);
  assert.equal(previous[0][0].name, "Card");
  apply([{ op: "instance", componentId: main.id, texts: [{ slot: main.texts[0].slot, text: "Sales" }] }]);
  const copy = page.layers.find(l => l.instance);
  assert.equal(copy.instance.mainId, card.id);
  assert.equal(copy.instance.texts[main.texts[0].slot], "Sales");
  for (const id of [card.id, label.id, copy.id]) {
    assert.throws(() => apply([{ op: "component", id }]), /main component/);
  }
});

test("component accepts a create ref and rejects locked or nested targets atomically", () => {
  const { apply, read, previous } = fixture();
  const base = { op: "component", id: "screen", variant: " Light " };
  apply([frame, title, base, { op: "variant", id: "screen", variant: "Dark" }]);
  assert.deepEqual(read().components.map(c => c.variant), ["Light", "Dark"]);
  assert.deepEqual(previous, [[]]);

  const parent = layer("frame", "Parent", 0, 0);
  const child = layer("frame", "Child", 0, 0, parent.id);
  const nested = fixture([parent, child]);
  assert.throws(() => nested.apply([{ ...base, id: child.id }, { ...base, id: parent.id }]), /main component/);
  assert.equal(nested.previous.length, 0);
  assert.equal(nested.read().components.length, 0);
  const locked = fixture([{ ...parent, locked: true }, child]);
  assert.throws(() => locked.apply([{ ...base, id: child.id }]), /locked/);
});

test("closing Studio between read and apply keeps the original turn and revision across projects", async () => {
  const { open, editors, forTurn } = studioSessions();
  const { request, view, exec, page } = fixture();
  const expires = Date.now() + 60_000;
  const route = (name, args) => {
    const turn = forTurn(request, false, expires);
    return turn.editor.exec(name, args, turn.request);
  };
  open.add(request.project);
  editors.set(request.project, { target: view.target, exec });
  const { revision } = route("studio_read", { requestId: request.requestId });
  open.delete(request.project);
  open.add("/other");
  editors.set("/other", { target: { project: "/other" }, exec: () => assert.fail("wrong project") });
  route("studio_apply", { revision, operations: [frame, title] });
  assert.equal(page.layers.length, 2);
  const next = route("studio_read", { requestId: request.requestId });
  view.screenshot = async () => "image-data";
  const capture = await route("studio_screenshot", { revision: next.revision, layerId: page.layers[0].id });
  assert.equal(capture.__mcp_image.data, "image-data");
  assert.equal(open.has(request.project), false);
  open.add(request.project);
  assert.equal(route("studio_read", { requestId: request.requestId }).revision, next.revision);
});

test("cached editors deny missing, locked, expired and mismatched Studio turns", () => {
  const { editors, forTurn } = studioSessions();
  const { request, view } = fixture();
  const expires = Date.now() + 60_000;
  editors.set(request.project, { target: view.target });
  assert.throws(() => forTurn(undefined, false, expires), /active Studio prompt/);
  assert.throws(() => forTurn(request, true, expires), /active Studio prompt/);
  assert.throws(() => forTurn(request, false, 0), /active Studio prompt/);
  assert.throws(() => forTurn({ ...request, project: "/unknown" }, false, expires), /active Studio prompt/);
  view.target.project = "/other";
  assert.throws(() => forTurn(request, false, expires), /active Studio prompt/);
});

test("a staged build continues from the revision returned by its own edit", () => {
  const { apply, exec, request, page } = fixture();
  const first = apply([frame]);
  const second = apply([{ ...title, parent: first.applied[0].id }], first.revision);
  assert.equal(page.layers.length, 2);
  assert.throws(() => apply([frame], first.revision), /changed/);
  const other = { ...request, requestId: crypto.randomUUID() };
  const { revision } = exec("studio_read", { requestId: other.requestId }, other);
  exec("studio_apply", { revision, operations: [{ op: "update", id: first.applied[0].id, props: { name: "Renamed" } }] }, other);
  assert.throws(() => apply([{ ...title, parent: first.applied[0].id }], second.revision), /changed/);
});

test("agents on separate frames never block each other, but shared layers do", async () => {
  const left = layer("frame", "Left", 0, 0), right = layer("frame", "Right", 500, 0);
  const label = layer("text", "Label", 10, 10, right.id);
  const { exec, request, page, view } = fixture([left, right, label]);
  const other = { ...request, requestId: crypto.randomUUID() };
  let mine = exec("studio_read", { requestId: request.requestId }).revision;
  let theirs = exec("studio_read", { requestId: other.requestId }, other).revision;
  const me = operations => { mine = exec("studio_apply", { revision: mine, operations }).revision; };
  const them = operations => { theirs = exec("studio_apply", { revision: theirs, operations }, other).revision; };
  const text = (parent, props = {}) => ({ op: "create", kind: "text", parent, props: { text: "Hi", ...props } });
  me([text(left.id)]);
  them([text(right.id), { op: "update", id: label.id, props: { text: "Theirs" } }]);
  me([text(left.id)]);
  them([text(right.id)]);
  assert.equal(page.layers.filter(item => item.parent === left.id).length, 2);
  assert.equal(page.layers.filter(item => item.parent === right.id).length, 3);
  // Own edits must not hide what the other agent changed before them.
  const count = page.layers.length;
  assert.throws(() => me([{ op: "update", id: label.id, props: { text: "Mine" } }]), /"Label" was edited/);
  assert.throws(() => me([{ op: "delete", id: right.id }]), /edited by the user or another agent/);
  assert.throws(() => me([text(right.id)]), /edited by/);
  assert.throws(() => exec("studio_export", { revision: mine, layerId: right.id, format: "html" }), /edited by/);
  assert.equal(page.layers.length, count);
  exec("studio_export", { revision: mine, layerId: left.id, format: "html" });
  view.screenshot = async () => "PNG";
  assert.match((await exec("studio_screenshot", { revision: mine, layerId: left.id })).__mcp_image.caption, /newer changes/);
  mine = exec("studio_read", { requestId: request.requestId }).revision;
  me([{ op: "update", id: label.id, props: { text: "Mine" } }]);
  assert.equal(page.layers.find(item => item.id === label.id).text, "Mine");
  assert.throws(() => them([{ op: "update", id: label.id, props: { x: 1 } }]), /edited by/);
});

test("a whole design in one call is refused without changes, while bulk edits still work", () => {
  const { apply, page } = fixture(Array.from({ length: 20 }, () => layer("ellipse", "dot", 0, 0)));
  const dots = Array.from({ length: 13 }, () => ({ op: "create", kind: "ellipse" }));
  assert.throws(() => apply(dots), /at most 12 new layers/);
  assert.equal(page.layers.length, 20);
  apply(page.layers.map(({ id }) => ({ op: "update", id, props: { fill: "#112233" } })));
  apply(dots.slice(1));
  assert.equal(page.layers.length, 32);
});
