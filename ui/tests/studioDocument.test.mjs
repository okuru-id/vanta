import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { defaultLayout, layer, layout, newFile, newPage, newProject } from "../src/lib/studio.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    return next(/\/lib\/studio\w*\.ts$/.test(context.parentURL) && specifier.startsWith("./") ? specifier + ".ts" : specifier, context);
  },
});
const { documentFiles, exportDocument, linkAssets, parseDocument } = await import("../src/lib/studioDocument.ts");
const { captureStyle, components, insertInstance, makeComponent, refreshLibrary, stylePatch } = await import("../src/lib/studioLibrary.ts");
const { dataFile } = await import("../src/lib/studioMedia.ts");
hooks.deregister();

const png = "data:image/png;base64,iVBORw0KGgo=";
const photo = { assetId: "photo", name: "Photo.png", format: "png", width: 40, height: 20, mode: "crop", crop: { zoom: 150, x: 20, y: 80 } };

// Kit defines a button used inside a card. Product uses the card, twice the same photo, a shared style and a prototype.
function fixture() {
  const button = { ...layer("frame", "Button", 0, 0), autoLayout: defaultLayout("x") };
  const label = layer("text", "Label", 4, 8, button.id);
  const project = newProject("Kit", "Components", makeComponent([button, label], [button.id], "Button", "Default").layers);
  const kit = project.files[0].pages[0];
  const card = layer("frame", "Card", 500, 0);
  const nested = insertInstance(components(project)[0], { x: 50, y: 50 }, card.id);
  kit.layers = makeComponent([...kit.layers, card, nested], [card.id], "Card", "Default").layers;
  refreshLibrary(project, kit);

  const style = captureStyle({ ...layer("rectangle", "Swatch", 0, 0), fill: "#123456" }, "color", "Brand");
  const unused = captureStyle(layer("rectangle", "Swatch", 0, 0), "color", "Unused");
  project.styles = [style, unused];
  const home = layer("frame", "Home", 0, 0), detail = layer("frame", "Detail", 500, 0);
  const image = { ...layer("rectangle", "Photo", 10, 10, home.id), image: photo };
  const copy = { ...layer("rectangle", "Photo 2", 10, 200, detail.id), image: { ...photo, mode: "fit" } };
  const block = { ...layer("rectangle", "Block", 10, 400, home.id), ...stylePatch(style) };
  const use = insertInstance(components(project).find(m => m.root.name === "Card"), { x: 100, y: 100 }, home.id);
  const page = newPage("Screens", [home, detail, image, copy, block, use]);
  const file = newFile("Product", page);
  file.pages.push(newPage("Notes", [layer("text", "Hello", 0, 0)]));
  project.files.push(file, newFile("Private", newPage("Secret")));
  refreshLibrary(project, page);
  const text = page.layers.find(l => l.kind === "text");
  page.layers = page.layers.map(l => l.id === use.id
    ? { ...l, instance: { ...l.instance, texts: { [text.slot]: "Buy" }, overrides: ["fill"] }, fill: "#abcdef" } : l);
  refreshLibrary(project, page);
  page.flow = { start: home.id, links: { [image.id]: { action: "navigate", target: detail.id, transition: "left", duration: 200 },
    [block.id]: { action: "back", transition: "fade", duration: 300 } } };
  return { project, file, page };
}
const save = async ({ project, file }) => (await exportDocument(project, file.id, async images => images.map(() => png))).data;
const names = scene => scene.map(({ name, kind, x, y, width, height, fill, text, depth, image }) =>
  ({ name, kind, x, y, width, height, fill, text, depth, crop: image?.crop, mode: image?.mode }));

test("a document keeps its design, library and prototype in another project", async () => {
  const source = fixture();
  assert.deepEqual(documentFiles(source.project, source.file.id).map(f => f.name), ["Product", "Kit"]);
  const data = await save(source);
  assert.equal(data.split(png).length, 2, "each asset is stored once");
  assert.ok(!data.includes("Private") && !data.includes("Unused"));

  const before = names(layout(source.page.layers));
  const doc = parseDocument(data, []);
  assert.deepEqual(doc.assets.map(a => a.source), [png]);
  linkAssets(doc.files, new Map([[doc.assets[0].assetId, { ...photo, assetId: "stored" }]]));
  const target = newProject("Mine", "Page", [layer("rectangle", "Existing", 0, 0)]);
  target.files.push(...doc.files);
  target.styles = doc.styles;
  const page = doc.files[0].pages[0];
  assert.deepEqual(names(layout(page.layers)), before);
  assert.deepEqual(page.layers.filter(l => l.image).map(l => l.image.assetId), ["stored", "stored"]);

  // The first refresh must resolve instances through remapped slots, keeping overrides and layer IDs.
  const ids = page.layers.map(l => l.id).sort();
  refreshLibrary(target, page);
  assert.deepEqual(page.layers.map(l => l.id).sort(), ids);
  assert.equal(page.layers.find(l => l.kind === "text").text, "Buy");
  assert.equal(page.layers.find(l => l.instance).fill, "#abcdef");

  // The library is still live: editing the main or style reaches the imported page.
  const kit = doc.files[1].pages[0];
  kit.layers = kit.layers.map(l => l.component?.variant && l.name === "Card" ? { ...l, radius: 33 } : l);
  target.styles = target.styles.map(style => ({ ...style, value: { ...style.value, fill: "#ff0000" } }));
  refreshLibrary(target, kit, undefined, true);
  assert.equal(page.layers.find(l => l.instance).radius, 33);
  assert.equal(page.layers.find(l => l.name === "Block").fill, "#ff0000");

  const at = name => page.layers.find(l => l.name === name).id;
  assert.equal(page.flow.start, at("Home"));
  assert.deepEqual(page.flow.links[at("Photo")], { action: "navigate", target: at("Detail"), transition: "left", duration: 200 });
  assert.equal(page.flow.links[at("Block")].action, "back");
});

test("importing the same document twice never reuses an ID", async () => {
  const source = fixture(), data = await save(source);
  const all = [source.project, parseDocument(data, []), parseDocument(data, [])].flatMap(({ files, styles }) =>
    [...files, ...styles, ...files.flatMap(f => f.pages), ...files.flatMap(f => f.pages.flatMap(p => p.layers))].map(item => item.id));
  assert.equal(new Set(all).size, all.length);
  const families = [source.project, parseDocument(data, [])].map(p => components(p)[0].root.component.family);
  assert.notEqual(...families);
});

test("export stops when an asset is missing", async () => {
  const { project, file } = fixture();
  await assert.rejects(exportDocument(project, file.id, async images => images.map(() => "")), /asset/);
});

test("damaged or unsafe documents are rejected", async () => {
  const data = await save(fixture());
  const broken = {
    "other format": d => { d.format = "figma"; },
    "no files": d => { d.files = []; },
    "no pages": d => { d.files[0].pages = []; },
    "duplicate layer": d => { const { layers } = d.files[0].pages[0]; layers.push(layers[0]); },
    "duplicate file": d => { d.files.push(d.files[0]); },
    "missing parent": d => { d.files[0].pages[0].layers[2].parent = "gone"; },
    "parent cycle": d => { const [a, b] = d.files[0].pages[0].layers; a.parent = b.id; b.parent = a.id; },
    "parent is not a container": d => { const { layers } = d.files[0].pages[0]; layers[1].parent = layers.find(l => l.name === "Photo").id; },
    "missing asset": d => { d.assets = {}; },
    "remote asset": d => { d.assets.photo = "https://example.com/a.png"; },
    "remote fill": d => { d.files[0].pages[0].layers[0].fill = "url(https://example.com/a.png)"; },
    "remote gradient": d => { d.files[0].pages[0].layers[0].gradient = { type: "linear", angle: 0, end: "red), url(//x)" }; },
    "null size": d => { d.files[0].pages[0].layers[0].width = null; },
    "unknown kind": d => { d.files[0].pages[0].layers[0].kind = "constructor"; },
    "unknown override": d => { d.files[0].pages[0].layers.find(l => l.instance).instance.overrides = ["__proto__"]; },
    "unknown action": d => { Object.values(d.files[0].pages[0].flow.links)[0].action = "open"; },
    "bad style": d => { d.styles[0].value.fill = 1; },
  };
  for (const [name, damage] of Object.entries(broken)) {
    const doc = JSON.parse(data);
    damage(doc);
    assert.throws(() => parseDocument(JSON.stringify(doc), []), /invalid/, name);
  }
  assert.throws(() => parseDocument(data.slice(0, -20), []), /invalid/);
  assert.throws(() => parseDocument(data.replace('"version":1', '"version":2'), []), /version/);
});

test("links that lost their target do not block an import", async () => {
  const doc = JSON.parse(await save(fixture()));
  const [file] = doc.files, { layers, flow } = file.pages[0];
  file.pageId = "gone";
  doc.styles = [];
  Object.values(flow.links)[0].target = "gone";
  layers[0].fontFamily = "future-font";
  layers[0].unknown = "x";
  const result = parseDocument(JSON.stringify(doc), ["inter"]).files[0];
  const page = result.pages[0];
  assert.equal(result.pageId, page.id);
  assert.equal(Object.keys(page.flow.links).length, 1);
  assert.equal(page.layers.find(l => l.name === "Block").fill, "#123456");
  assert.ok(page.layers.every(l => !l.colorStyleId && !l.fontFamily && !("unknown" in l)));
});

test("data URLs become files without fetch", async () => {
  const file = dataFile(png, "a.png");
  assert.equal(file.type, "image/png");
  assert.deepEqual([...new Uint8Array(await file.arrayBuffer()).subarray(0, 4)], [0x89, 0x50, 0x4e, 0x47]);
  assert.throws(() => dataFile("https://example.com/a.png", "a.png"));
});
