import { test } from "node:test";
import assert from "node:assert/strict";
import {
  drawingBox, toLocal, copyPage, duplicate, layer, layout, newFile, newPage, newProject, reorder, zoomAt,
  arrange, bounds, center, copyLayers, groupLayers, marquee, moveLayers, pasteLayers, pick, refitGroups,
  reorderAt, resizeBox, resizeLayers, rotate, rotateLayers, snapDelta, subtree, ungroup,
  defaultLayout, reflow, reorderInFlow, patchLayer, reuseItems,
} from "../src/lib/studio.ts";
import { createTextMeasurer, fillPaint, layerStyle } from "../src/lib/studioStyle.ts";

test("moving a frame preserves local positions and previous snapshots", () => {
  const frame = layer("frame", "Mobile", 20, 30);
  const text = layer("text", "Title", 7, 8, frame.id);
  const moved = layout([{ ...frame, x: -100 }, text]);
  assert.deepEqual([moved[1].x, moved[1].y], [-93, 38]);
  assert.equal(text.x, 7);
  assert.equal(frame.x, 20);
});

test("an edit keeps the scene objects of layers that look the same", () => {
  const frame = layer("frame", "Mobile", 20, 30);
  const text = layer("text", "Title", 7, 8, frame.id);
  const other = { ...layer("rectangle", "Other", 500, 0), shadow: { x: 0, y: 4, blur: 8, color: "#000000", opacity: 25 } };
  const before = layout([frame, text, other]);
  const edited = reuseItems(layout([frame, { ...text, text: "New" }, { ...other }]), before);
  assert.deepEqual(edited.map((item, i) => item === before[i]), [true, false, true]);
  assert.equal(edited[1].text, "New");
  // Children move with their frame. Removed properties count as a change.
  const { shadow, ...flat } = other;
  const moved = layout([{ ...frame, x: 0 }, text, flat]);
  assert.deepEqual(reuseItems(moved, before), moved);
  assert.ok(reuseItems(moved, before).every((item, i) => item !== before[i]));
});

test("duplicate gives the frame independent children and keeps stacking scoped", () => {
  const frame = layer("frame", "Desktop", 0, 0);
  const a = layer("ellipse", "A", 0, 0, frame.id);
  const b = layer("rectangle", "B", 1, 1, frame.id);
  const { layers, id } = duplicate([frame, a, b], frame);
  assert.equal(new Set(layers.map(l => l.id)).size, 6);
  assert.equal(layers[4].parent, id);
  assert.equal(reorder(layers, b, 1), layers);
  assert.deepEqual(layout(reorder(layers, b, -1)).map(l => l.name), ["Desktop", "B", "A", "Desktop", "A", "B"]);
});

test("zoom keeps the point under the cursor fixed even at limits", () => {
  for (const factor of [0.001, 1.25, 100]) {
    const v = zoomAt({ x: -20, y: 10, scale: 2 }, factor, 80, 50);
    assert.equal(v.x + 50 * v.scale, 80);
    assert.equal(v.y + 20 * v.scale, 50);
    assert.ok(v.scale >= .05 && v.scale <= 6);
  }
});

function close(actual, expected) {
  assert.ok(Math.abs(actual - expected) < .001, `${actual} != ${expected}`);
}

test("nested groups preserve absolute positions on rotate, child edits and ungroup", () => {
  const frame = { ...layer("frame", "F", 50, 100), rotation: 30 };
  const a = layer("rectangle", "A", 0, 10, frame.id);
  const b = layer("ellipse", "B", 100, 180, frame.id);
  const c = layer("text", "C", 80, 300, frame.id);
  const inner = groupLayers([frame, a, b, c], [a.id, b.id], "inner");
  const outer = groupLayers(inner.layers, [inner.id, c.id], "outer");
  assert.equal(groupLayers(outer.layers, [a.id, c.id], "invalid"), undefined);
  const scene = layout(outer.layers);
  const rotated = rotateLayers(outer.layers, scene, [scene[1]], 90);
  const children = layout(rotated).filter(l => l.outerGroup === outer.id);
  const next = moveLayers(rotated, layout(rotated), [children.find(l => l.id === a.id)], { x: 65, y: -9 });
  const fitted = refitGroups(next);
  const released = ungroup(fitted, fitted.find(l => l.id === outer.id));
  const all = ungroup(released.layers, released.layers.find(l => l.id === inner.id));
  for (const item of layout(all.layers).slice(1)) {
    const before = children.find(l => l.id === item.id);
    close(item.x, before.x + (item.id === a.id ? 65 : 0));
    close(item.y, before.y + (item.id === a.id ? -9 : 0));
    close(item.rotation, 120);
    assert.equal(item.parent, frame.id);
  }
  assert.deepEqual(refitGroups(outer.layers.filter(l => ![a.id, b.id, c.id].includes(l.id))), [frame]);
});

test("all eight resize handles preserve the opposite anchor on a rotated layer", () => {
  const box = { x: 45, y: 100, width: 180, height: 120, rotation: 48 };
  for (const handle of ["nw", "n", "ne", "e", "se", "s", "sw", "w"]) {
    function opposite(b) {
      const d = rotate({ x: (handle.includes("w") ? 1 : handle.includes("e") ? -1 : 0) * b.width / 2,
        y: (handle.includes("n") ? 1 : handle.includes("s") ? -1 : 0) * b.height / 2 }, b.rotation);
      return { x: center(b).x + d.x, y: center(b).y + d.y };
    }
    const next = resizeBox(box, handle, { x: 58, y: 33 });
    close(opposite(box).x, opposite(next).x);
    close(opposite(box).y, opposite(next).y);
    assert.notDeepEqual(next, box);
  }
});

test("group resizing scales children, frame resizing preserves their local positions", () => {
  const a = layer("rectangle", "A", 0, 0), b = layer("ellipse", "B", 180, 0);
  const group = groupLayers([a, b], [a.id, b.id], "Pair");
  const scene = layout(group.layers);
  const resized = resizeLayers(group.layers, scene, [scene[0]], "e", { x: 280, y: 0 });
  assert.equal(layout(resized)[2].x, 360);
  assert.equal(layout(resized)[1].width, 320);
  const frame = layer("frame", "F", 50, 60);
  const layers = [frame, { ...a, parent: frame.id }];
  assert.equal(resizeLayers(layers, layout(layers), [frame], "nw", { x: 30, y: 0 })[1], layers[1]);
});

test("marquee respects hidden and locked ancestors and avoids double selection", () => {
  const f = layer("frame", "F", 20, 10);
  const a = layer("text", "A", 30, 50, f.id);
  const b = { ...layer("rectangle", "B", 30, 45, f.id), locked: true };
  const area = { x: 45, y: 45, width: 100, height: 90 };
  assert.deepEqual(marquee(layout([f, a, b]), area), [a.id]);
  assert.deepEqual(marquee(layout([f, a, b]), f), [f.id]);
  for (const flag of ["locked", "hidden"]) assert.deepEqual(marquee(layout([{ ...f, [flag]: true }, a]), area), []);
});

test("copying a group between frames preserves local coordinates and assigns new IDs", () => {
  const f = layer("frame", "F", 20, 20), g = layer("frame", "G", 520, 20);
  const a = layer("rectangle", "A", 12, 12, f.id), b = layer("text", "B", 22, 22, f.id);
  const group = groupLayers([f, g, a, b], [a.id, b.id], "Pair");
  const clip = copyLayers(group.layers, [group.id]);
  const pasted = pasteLayers(group.layers, clip, g);
  const ids = subtree(pasted.layers, pasted.ids);
  assert.equal(ids.size, 3);
  assert.equal(new Set(pasted.layers.map(l => l.id)).size, 8);
  const placed = layout(pasted.layers).filter(l => ids.has(l.id));
  assert.equal(placed[0].parent, g.id);
  assert.equal(placed[1].x, 532);
  assert.equal(placed[2].parent, placed[0].id);
});

test("alignment uses visual bounds, distributes equal gaps and snaps in canvas units", () => {
  const layers = [layer("ellipse", "A", 0, 30), { ...layer("rectangle", "B", 109, 0), rotation: 90 }, layer("text", "C", 320, 45)];
  const scene = layout(layers);
  const aligned = arrange(layers, scene, scene, "y", 0);
  for (const item of aligned) close(bounds([item]).y, -36);
  const [a, b, c] = arrange(layers, scene, scene, "x", "space").map(item => bounds([item]));
  close(b.x - a.width, c.x - b.x - b.width);
  assert.deepEqual(snapDelta(a, { x: 218, y: 10 }, [c], 6, 0).guides, { x: 320, y: 45 });
  assert.deepEqual(snapDelta(a, { x: 11, y: 6 }, [], 0, 8).delta, { x: 8, y: 10 });
  assert.deepEqual(snapDelta(a, { x: 219, y: 0 }, [c], 5, 0, "e").guides, { x: 320 });
  assert.deepEqual(layout(reorderAt(layers, layers[2].id, layers[0].id, false)).map(l => l.name), ["C", "A", "B"]);
});

test("legacy projects start with one page, duplicated pages have independent layer trees", () => {
  const f = layer("frame", "Mobile", 5, 5);
  const items = [f, layer("text", "Title", 10, 10, f.id)];
  const project = newProject("Design 1", "Page 1", items);
  const file = project.files[0];
  assert.equal(file.id, project.fileId);
  assert.deepEqual(file.pages[0].layers, items);
  const copy = copyPage(file.pages[0], "Page 2");
  file.pages.push(copy);
  file.pageId = copy.id;
  copy.layers[0].x = 100;
  assert.notEqual(copy.layers[0].id, f.id);
  assert.equal(copy.layers[1].parent, copy.layers[0].id);
  assert.equal(f.x, 5);
  project.files.push(newFile("Design 2", newPage("Page 1")));
  assert.equal(project.files[1].pages[0].layers.length, 0);
  assert.deepEqual(JSON.parse(JSON.stringify(project)).files[0].pageId, copy.id);
});

test("shift selection switches from parent to children without moving them twice", () => {
  const f = layer("frame", "F", 0, 0);
  const a = layer("text", "A", 10, 10, f.id);
  const b = layer("text", "B", 110, 110, f.id);
  const scene = layout([f, a, b]);
  assert.deepEqual(pick(scene, [f.id], a.id, true), [a.id]);
  assert.deepEqual(pick(scene, [a.id], b.id, true), [a.id, b.id]);
  assert.deepEqual(pick(scene, [a.id, b.id], b.id, true), [a.id]);
  assert.deepEqual(pick(scene, [a.id, b.id], f.id, true), [f.id]);
});

test("copying multiple layers across parents into a smaller frame keeps relative spacing", () => {
  const f = layer("frame", "F", 0, 0);
  const g = layer("frame", "G", 0, 150);
  const a = layer("ellipse", "A", 280, 20, f.id);
  const b = layer("ellipse", "B", 280, 20, g.id);
  const target = { ...layer("frame", "Target", 0, 0), width: 200, height: 300 };
  const clipboard = copyLayers([f, g, a, b], [a.id, b.id]);
  const { layers } = pasteLayers([target], clipboard, target);
  assert.deepEqual(layers.slice(1).map(l => [l.parent, l.x, l.y]), [[target.id, 50, 25], [target.id, 50, 175]]);
});

test("legacy layers have solid fills, unchanged text metrics and free positioning", () => {
  const f = layer("frame", "F", 0, 0);
  const t = layer("text", "T", 44, 55, f.id);
  const original = [f, t];
  assert.equal(reflow(original), original);
  assert.equal(layerStyle(f).background, "#ffffff");
  assert.equal(layerStyle(t).color, t.fill);
  assert.equal(layerStyle(t).lineHeight, 1.25);
  assert.equal(layerStyle(t).filter, undefined);
});

test("gradient, stroke and translucent shadow survive duplicating a page without sharing settings", () => {
  const f = { ...layer("frame", "Frame", 5, 40), autoLayout: defaultLayout(),
    gradient: { type: "linear", angle: 42, end: "#00ff00" }, fillOpacity: 50,
    stroke: { color: "#000000", width: 2, style: "dashed" },
    shadow: { x: -3, y: 8, blur: 16, opacity: 25, color: "#abcdef" } };
  const style = layerStyle(f);
  assert.equal(style.background, "linear-gradient(42deg, #ffffff80, #00ff0080)");
  assert.equal(style.outline, "2px dashed #000000");
  assert.equal(style.outlineOffset, "-2px");
  assert.equal(style.boxShadow, "-3px 8px 16px #abcdef40");
  const [copy] = copyPage(newPage("One", [f]), "Two").layers;
  for (const key of ["gradient", "stroke", "shadow", "autoLayout"]) assert.notEqual(copy[key], f[key]);
  copy.autoLayout.gap = 42;
  copy.gradient.type = "radial";
  assert.equal(f.autoLayout.gap, 12);
  assert.equal(fillPaint(copy), "radial-gradient(ellipse, #ffffff80, #00ff0080)");
  assert.equal(fillPaint(f), style.background);
  assert.deepEqual(layerStyle(JSON.parse(JSON.stringify(copy))), layerStyle(copy));
});

test("text styles apply to glyphs while the layer bounds stay fixed", () => {
  const text = { ...layer("text", "Headline", 10, 10), gradient: { type: "linear", angle: 20, end: "#22ffaa" },
    fontWeight: 700, italic: true, underline: true, lineHeight: 145, letterSpacing: -1.5, textAlign: "center",
    shadow: { x: -1, y: 2, blur: 8, opacity: 60, color: "#112233" },
    stroke: { color: "#112233", width: 1, style: "solid" } };
  const style = layerStyle(text, "Lora Variable");
  assert.equal(style.fontFamily, "Lora Variable");
  assert.equal(style.fontWeight, 700);
  assert.equal(style.lineHeight, 1.45);
  assert.equal(style.fontStyle, "italic");
  assert.equal(style.textDecoration, "underline");
  assert.equal(style.letterSpacing, "-1.5px");
  assert.equal(style.textAlign, "center");
  assert.equal(style.backgroundClip, "text");
  assert.equal(style.filter, "drop-shadow(-1px 2px 4px #11223399)");
  assert.equal(style.WebkitTextStroke, "1px #112233");
  assert.equal(style.width, "180px");
});

test("auto layout distributes Fill, skips hidden layers and keeps locked items in the flow", () => {
  const f = { ...layer("frame", "F", 0, 0), width: 420, height: 120,
    autoLayout: { ...defaultLayout("x"), gap: 10, paddingX: 20, paddingY: 10, align: "center" } };
  const a = { ...layer("ellipse", "A", 0, 0, f.id), width: 60, height: 60, locked: true };
  const b = { ...layer("rectangle", "B", 0, 0, f.id), widthMode: "fill", heightMode: "fill" };
  const c = { ...layer("text", "C", 0, 0, f.id), widthMode: "fill" };
  const hidden = { ...layer("ellipse", "Hidden", 99, 80, f.id), hidden: true };
  const before = [f, a, b, hidden, c];
  const result = reflow(before);
  assert.deepEqual(result.slice(1).map(l => [l.x, l.y, l.width, l.height]),
    [[20,30,60,60], [90,10,150,100], [99,80,100,100], [250,40,150,40]]);
  assert.equal(b.width, 160);
  assert.equal(a.x, 0);
  const scene = layout(result);
  const wider = reflow(resizeLayers(result, scene, [scene[0]], "e", { x: 80, y: 0 }));
  assert.equal(wider[2].width, 190);
  assert.equal(wider[4].x, 290);
  assert.equal(wider[2].heightMode, "fill");
  assert.deepEqual(reflow(wider), wider);
  assert.equal(moveLayers(result, scene, [scene[2]], { x: 60, y: 0 }), result);
});

test("nested auto groups hug contents, fill their parent, and wrap while resizing", () => {
  const f = { ...layer("frame", "F", 100, 80), width: 300, autoLayout: defaultLayout(), heightMode: "hug" };
  const g = { ...layer("group", "G", 0, 0, f.id), widthMode: "fill", heightMode: "hug",
    autoLayout: { ...defaultLayout("x"), gap: 8, wrap: true, paddingX: 4, paddingY: 6 } };
  const items = [1,2,3].map(n => layer("ellipse", String(n), 0, 0, g.id));
  const footer = layer("text", "Footer", 0, 0, f.id);
  const result = reflow([f, g, ...items, footer]);
  assert.deepEqual(result.map(l => [l.x, l.y, l.width, l.height]), [
    [100,80,300,304], [16,16,268,220], [4,6,100,100], [112,6,100,100], [4,114,100,100], [16,248,180,40],
  ]);
  assert.equal(layout(result)[2].outerGroup, undefined);
  const wide = reflow(patchLayer(result, layout(result), result[0], { width: 400 }));
  assert.equal(wide[1].height, 112);
  assert.equal(wide[0].height, 196);
  assert.equal(wide[4].x, 220);
  assert.equal(wide[5].y, 140);
  assert.equal(wide[4].y, 6);
  assert.deepEqual(reflow(wide), wide);
});

test("space-between, cross alignment, axis changes and removing Auto Layout preserve usable geometry", () => {
  const f = { ...layer("frame", "F", 0, 0), width: 360, height: 240,
    autoLayout: { ...defaultLayout(), justify: "space-between", align: "end" } };
  const a = layer("ellipse", "A", 15, 41, f.id);
  const b = layer("text", "B", 0, 0, f.id);
  const col = reflow([f, a, b]);
  assert.deepEqual(col.slice(1).map(l => [l.x, l.y]), [[244,16], [164,184]]);
  const row = reflow([{ ...f, autoLayout: { ...f.autoLayout, direction: "x" } }, a, b]);
  assert.deepEqual(row.slice(1).map(l => [l.x, l.y]), [[16,124], [164,184]]);
  const free = reflow([{ ...f, autoLayout: undefined }, ...row.slice(1)]);
  assert.deepEqual(free.slice(1), row.slice(1));
});

test("invalid Fill/Hug dependencies and manual resizes resolve per axis", () => {
  const f = { ...layer("frame", "F", 0, 0), autoLayout: defaultLayout(), widthMode: "hug" };
  const a = { ...layer("rectangle", "A", 0, 0, f.id), widthMode: "fill", heightMode: "fill" };
  const initial = reflow([f, a]);
  assert.equal(initial[1].widthMode, undefined);
  assert.equal(initial[0].width, 192);
  const scene = layout(initial);
  const sized = reflow(resizeLayers(initial, scene, [scene[1]], "s", { x: 0, y: -5 }));
  assert.equal(sized[1].height, 807);
  assert.equal(sized[1].heightMode, undefined);
  assert.equal(initial[1].heightMode, "fill");
  const fixed = reflow(patchLayer(initial, scene, initial[0], { width: 400 }));
  assert.equal(fixed[0].widthMode, undefined);
  assert.equal(fixed[0].width, 400);
  assert.equal(reflow([{ ...a, parent: undefined }])[0].heightMode, undefined);
});

test("drag order uses local coordinates inside a rotated auto frame", () => {
  const f = { ...layer("frame", "F", 110, 50), rotation: 90, autoLayout: defaultLayout() };
  const before = reflow([f, ...["A","B","C"].map(name => layer("ellipse", name, 0, 0, f.id))]);
  const scene = layout(before);
  const after = reflow(reorderInFlow(before, scene[1], scene[0], center(scene[3])));
  assert.deepEqual(layout(after, true).map(l => l.name), ["F", "B", "C", "A"]);
  assert.equal(after[3].y, 240);
  assert.equal(before[1].name, "A");
  assert.equal(before[1].y, 16);
});

test("hugging text is measured at its allocated width before sizing the parent", () => {
  const frame = { ...layer("frame", "F", 0, 0), autoLayout: defaultLayout(), width: 220, heightMode: "hug" };
  const text = { ...layer("text", "Title", 0, 0, frame.id), widthMode: "fill", heightMode: "hug" };
  const below = layer("ellipse", "Avatar", 0, 0, frame.id);
  const measured = [];
  const measure = item => {
    measured.push(item.width);
    return { width: 320, height: 24 * Math.ceil(320 / item.width) };
  };
  const result = reflow([frame, text, below], measure);
  assert.deepEqual(measured, [188]);
  assert.equal(result[1].height, 48);
  assert.equal(result[2].y, 76);
  assert.equal(result[0].height, 192);
  const larger = reflow([{ ...frame, width: 400 }, text, below], measure);
  assert.equal(larger[0].height, 168);
  assert.equal(larger[1].height, 24);
  assert.equal(larger[2].y, 52);
  assert.equal(reflow(larger, measure), larger);
});

test("Shift+A can wrap one layer and ungroup without losing styling or moving the text", () => {
  const text = { ...layer("text", "Label", 64, 42), fontWeight: 600, widthMode: "hug", heightMode: "hug" };
  const measure = () => ({ width: 55, height: 30 });
  const auto = groupLayers([text], [text.id], "Auto Layout", true);
  const wrapped = reflow(auto.layers, measure);
  assert.deepEqual(wrapped.map(l => [l.x, l.y, l.width, l.height]), [[48,26,87,62], [16,16,55,30]]);
  const scene = layout(wrapped);
  assert.equal(scene[1].x, 64);
  assert.equal(scene[1].y, 42);
  const plain = reflow(ungroup(wrapped, wrapped[0]).layers, measure);
  assert.equal(plain[0].fontWeight, 600);
  assert.equal(plain[0].width, 55);
  assert.equal(plain[0].x, 64);
  assert.equal(plain[0].y, 42);
});

test("Shift+A preserves Fill for a responsive paragraph inside a hugging card", () => {
  const card = { ...layer("frame", "Card", 0, 0), autoLayout: defaultLayout(), width: 340, heightMode: "hug" };
  const text = { ...layer("text", "Caption", 0, 0, card.id), widthMode: "fill", heightMode: "hug" };
  const button = layer("rectangle", "Button", 0, 0, card.id);
  const measure = item => ({ width: 510, height: 24 * Math.ceil(510 / item.width) });
  const original = reflow([card, text, button], measure);
  const group = groupLayers(original, [text.id], "Auto Layout", true);
  const wide = reflow(group.layers, measure);
  assert.deepEqual(wide.slice(1, 3).map(l => [l.widthMode, l.width, l.height]),
    [["fill", 308, 80], ["fill", 276, 48]]);
  const narrow = reflow(patchLayer(wide, layout(wide), wide[0], { width: 240 }), measure);
  assert.deepEqual(narrow.slice(1, 3).map(l => [l.width, l.height]), [[208, 104], [176, 72]]);
  assert.equal(narrow[3].y, wide[3].y + 24);
  assert.equal(narrow[0].height, wide[0].height + 24);
  const restored = reflow(ungroup(wide, wide[1]).layers, measure);
  assert.deepEqual(layout(restored), layout(original));
});

test("grouping a column of wide Fill layers keeps their order and both sizing axes", () => {
  const card = { ...layer("frame", "Card", 0, 0), autoLayout: defaultLayout(), width: 420, height: 220 };
  const items = ["A", "B"].map(name => ({
    ...layer("rectangle", name, 0, 0, card.id), widthMode: "fill", heightMode: "fill",
  }));
  const before = reflow([card, ...items]);
  const group = groupLayers(before, items.map(item => item.id), "Stack", true);
  const [, stack, first, second] = layout(reflow(group.layers));
  assert.equal(stack.autoLayout.direction, "y");
  assert.deepEqual([stack.width, stack.height], [388, 188]);
  assert.deepEqual([first.name, first.x, first.y, first.width, first.height], ["A", 32, 32, 356, 72]);
  assert.deepEqual([second.name, second.x, second.y, second.width, second.height], ["B", 32, 116, 356, 72]);
});

test("shape drag normalizes reverse corners and preserves world bounds in a rotated frame", () => {
  const box = drawingBox("star", { x: 150, y: 170 }, { x: 80, y: 60 });
  assert.deepEqual(box, { x: 80, y: 60, width: 70, height: 110 });
  const frame = { ...layer("frame", "Frame", 20, 30), width: 200, height: 200, rotation: 90 };
  const star = { ...layer("star", "Star", 0, 0, frame.id), ...toLocal(box, frame) };
  const [, placed] = layout([frame, star]);
  assert.deepEqual(center(placed), center(box));
  assert.equal(placed.rotation, 0);
});

test("line and arrows follow drag direction", () => {
  for (const kind of ["line", "arrow", "doubleArrow"]) {
    const box = drawingBox(kind, { x: 10, y: 90 }, { x: 10, y: 10 });
    assert.equal(box.width, 80);
    assert.equal(box.rotation, -90);
    assert.deepEqual(center(box), { x: 10, y: 50 });
  }
});

test("Shift constrains shapes in either drag direction and keeps the line start fixed", () => {
  for (const kind of ["rectangle", "ellipse"]) {
    assert.deepEqual(drawingBox(kind, { x: 40, y: 20 }, { x: 5, y: 30 }, true),
      { x: 5, y: 20, width: 35, height: 35 });
  }
  const box = drawingBox("arrow", { x: 10, y: 20 }, { x: 90, y: 25 }, true);
  assert.equal(box.rotation, 0);
  assert.equal(box.x, 10);
  assert.equal(center(box).y, 20);
});

test("line thickness and arrowhead stay independent of drag distance at 5% and 100%", () => {
  for (const scale of [.05, 1]) {
    const draw = (kind, length) => drawingBox(kind, { x: 0, y: 0 }, { x: length / scale, y: 0 }, false, scale);
    assert.equal(draw("line", 270).height * scale, scale === 1 ? 2 : 1);
    for (const kind of ["arrow", "doubleArrow"]) {
      assert.equal(draw(kind, 270).height, draw(kind, 900).height);
      assert.equal(draw(kind, 270).height * scale, scale === 1 ? 12 : 6);
    }
  }
});

test("text probes share one layout pass and reuse sizes across equivalent layers", t => {
  const attached = new Set();
  let reads = 0;
  globalThis.document = {
    createDocumentFragment: () => ({ children: [], append(node) { this.children.push(node); } }),
    createElement: () => ({
      style: {}, scrollWidth: 12, scrollHeight: 18,
      getBoundingClientRect() {
        reads++;
        assert.equal(attached.size, reads <= 2 ? 2 : 1);
        return { width: 11.5, height: 17.5 };
      },
      remove() { attached.delete(this); },
    }),
    body: { append(node) { for (const child of node.children ?? [node]) attached.add(child); } },
  };
  t.after(() => { delete globalThis.document; });
  const metrics = createTextMeasurer(() => undefined);
  const item = { ...layer("text", "Label", 0, 0), heightMode: "hug", text: "Hello" };
  const copy = { ...item, id: "copy" };
  metrics.prime([item, copy, { ...item, text: "World" }]);
  assert.equal(attached.size, 0);
  assert.deepEqual(metrics.measure(copy), { width: 12, height: 18 });
  assert.equal(reads, 2);
  metrics.measure({ ...item, width: 90 });
  metrics.clear();
  metrics.measure(item);
  assert.equal(reads, 4);
  assert.equal(attached.size, 0);
});

test("a single layer aligns to its container, and top-level layers stay put", () => {
  const frame = { ...layer("frame", "Frame", 50, 40), width: 400, height: 300 };
  const box = { ...layer("rectangle", "Box", 10, 10, frame.id), width: 100, height: 60 };
  const layers = [frame, box];
  const scene = layout(layers);
  const right = arrange(layers, scene, [scene[1]], "x", 1);
  assert.equal(right[1].x, 300);
  assert.equal(arrange(right, layout(right), [layout(right)[1]], "y", .5)[1].y, 120);
  assert.equal(arrange(layers, scene, [scene[1]], "x", "space"), layers);
  assert.equal(arrange(layers, scene, [scene[0]], "x", 0), layers);
});
