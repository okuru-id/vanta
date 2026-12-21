import { test } from "node:test";
import assert from "node:assert/strict";
import { IMAGE_MAX_ZOOM, IMAGE_MIN_ZOOM, stepZoomLevel, wheelZoomLevel, zoomPanFor } from "../src/lib/imageZoom.ts";

test("stepZoomLevel snaps to 25% steps and clamps at bounds", () => {
  assert.equal(stepZoomLevel(100, 1), 125);
  assert.equal(stepZoomLevel(100, -1), 75);
  assert.equal(stepZoomLevel(137, 1), 150);
  assert.equal(stepZoomLevel(137, -1), 125);
  assert.equal(stepZoomLevel(IMAGE_MAX_ZOOM, 1), IMAGE_MAX_ZOOM);
  assert.equal(stepZoomLevel(IMAGE_MIN_ZOOM, -1), IMAGE_MIN_ZOOM);
});

test("wheelZoomLevel handles discrete mouse wheel and smooth trackpad deltas", () => {
  assert.equal(wheelZoomLevel(100, -100), 125);
  assert.equal(wheelZoomLevel(100, 100), 75);
  assert.ok(wheelZoomLevel(100, -10, true) > 100);
  assert.ok(wheelZoomLevel(100, 10, true) < 100);
  assert.equal(wheelZoomLevel(100, 0), 100);
});

test("zoomPanFor keeps anchored pixel stationary and resets pan at <= 100%", () => {
  // Unscaled image centered at (500, 400); cursor at (600, 450) -> dx=100, dy=50
  const rect = { left: 300, top: 200, width: 400, height: 400 };
  const p200 = zoomPanFor(100, 200, { x: 0, y: 0 }, { x: 600, y: 450 }, rect);
  assert.deepEqual(p200, { x: -100, y: -50 });

  // Returning to 100% or below snaps pan back to origin
  assert.deepEqual(zoomPanFor(200, 100, p200, { x: 600, y: 450 }), { x: 0, y: 0 });
  assert.deepEqual(zoomPanFor(100, 75, { x: 20, y: -10 }), { x: 0, y: 0 });
});
