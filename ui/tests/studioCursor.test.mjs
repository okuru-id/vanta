import assert from "node:assert/strict";
import { test } from "node:test";
import { layer } from "../src/lib/studio.ts";
import { layerActivity } from "../src/lib/studioCursor.ts";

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
