import assert from "node:assert/strict";
import { test } from "node:test";
import { pngSize } from "../src/lib/studioScreenshot.ts";

test("PNG size follows the design area and scale, without float drift", () => {
  assert.deepEqual(pngSize({ x: -5, y: 9, width: 390, height: 844 }, 2), { width: 780, height: 1688, valid: true });
  assert.equal(pngSize({ x: 0, y: 0, width: 100.0000001, height: .1 }, 1).width, 100);
  assert.equal(pngSize({ x: 0, y: 0, width: 100, height: .1 }, 1).height, 1);
});

test("PNG size rejects bitmaps the WebView cannot allocate", () => {
  assert.equal(pngSize({ x: 0, y: 0, width: 10_000, height: 10 }, 2).valid, false);
  assert.equal(pngSize({ x: 0, y: 0, width: 4000, height: 4000 }, 2).valid, false);
});
