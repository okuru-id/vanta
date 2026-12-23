import assert from "node:assert/strict";
import { test } from "node:test";
import { layer } from "../src/lib/studio.ts";
import { layerActivity, planSteps, typing } from "../src/lib/studioCursor.ts";

test("new layers show their drawing tool or component icon", () => {
  for (const kind of ["text", "rectangle", "ellipse", "frame", "group"]) {
    assert.equal(layerActivity(undefined, layer(kind, kind, 0, 0)), kind);
  }
  const frame = layer("frame", "Card", 0, 0);
  assert.equal(layerActivity(undefined, { ...frame, instance: { mainId: "card" } }), "component");
});

test("the cursor reflects the edit even on an existing text layer", () => {
  const label = layer("text", "Label", 0, 0);
  for (const [action, patch] of [
    ["text", { text: "Save" }], ["text", { italic: true }], ["move", { x: 45 }],
    ["resize", { width: label.width + 1 }], ["rotate", { rotation: 90 }],
    ["paint", { fill: "#ff0000" }], ["layout", { parent: "card" }], ["edit", { name: "Title" }],
  ]) {
    assert.equal(layerActivity(label, { ...label, ...patch }), action);
  }
});

test("steps follow the build order and carry instance contents and shifted siblings", () => {
  const box = (id, parent, x = 0) => ({ ...layer("rectangle", id, x, 0, parent), id });
  const items = [box("card"), box("title", "card"), box("chip", "card"), box("chip-text", "chip"), box("other", undefined, 40), box("still")];
  const before = new Map([["other", { ...items[4], x: 10 }], ["still", items[5]]]);
  const edit = { ids: ["card", "title", "chip", "gone"], added: ["card", "title", "chip", "chip-text"], actions: new Map(), before };
  assert.deepEqual(planSteps(edit, items), [
    { ids: ["card"], members: ["card", "other"] }, { ids: ["title"], members: ["title"] }, { ids: ["chip"], members: ["chip", "chip-text"] },
  ]);
  assert.deepEqual(planSteps(edit, items, 2).map(step => step.ids), [["card", "title"], ["chip"]]);
  assert.deepEqual(planSteps({ ...edit, ids: [] }, items), []);
});

test("typing reveals finished lines before the caret line", () => {
  assert.deepEqual([typing(.75, 2).x, typing(.75, 2).y], [.5, .75]);
  assert.match(typing(.75, 2).clip, /100% 50%, 50% 50%, 50% 100%, 0% 100%/);
  assert.equal(typing(1, 3).x, 1);
});
