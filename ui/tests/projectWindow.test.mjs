import { test } from "node:test";
import assert from "node:assert/strict";
import { projectLayout, projectWindow } from "../src/lib/projectWindow.ts";

const projects = (count, size) => new Map(Array.from({ length: count }, (_, i) =>
  [String(i), Array.from({ length: size }, (_, j) => i * size + j)]));

test("sidebar mounts only nearby rows even for one project containing 1000 threads", () => {
  const layout = projectLayout(projects(1, 1000), () => true, 16);
  assert.equal(layout.height, 25031);
  const [start] = projectWindow(layout, 0, 300, null);
  assert.equal(start.rows[0], 0);
  const [end] = projectWindow(layout, layout.height, 300, null);
  assert.equal(end.rows.at(-1), 999);
  assert.equal(end.offset, end.rows[0] * layout.stride);
  assert.ok(end.rows.length < 20);
});

test("visible threads have no gaps at all font sizes or project boundaries", () => {
  const data = projects(100, 10);
  for (const rem of [14, 16, 17, 18]) {
    const layout = projectLayout(data, path => Number(path) % 4 !== 2, rem);
    for (let top = 0; top < layout.height; top += 133) {
      const groups = projectWindow(layout, top, 295, null);
      const rows = new Set(groups.flatMap(g => g.rows));
      assert.ok(rows.size <= 25);
      for (const block of layout.blocks) {
        for (let i = 0; i < block.count; i++) {
          const y = block.start + i * layout.stride;
          if (y < top + 295 && y + layout.stride > top) assert.ok(rows.has(block.families[i]));
        }
      }
      for (const group of groups) {
        if (!group.count) assert.deepEqual(group.rows, []);
      }
    }
  }
});

test("dragging keeps the source handle mounted without retaining its threads", () => {
  const layout = projectLayout(projects(100, 10), () => true, 16);
  assert.equal(layout.height, 28298);
  const tail = projectWindow(layout, layout.height, 295, "0");
  assert.deepEqual(tail.map(x => x.index), [0, 98, 99]);
  assert.deepEqual(tail[0].rows, []);
  assert.equal(tail.at(-1).rows.at(-1), 999);
  const head = projectWindow(layout, 0, 295, "99");
  assert.deepEqual(head.map(x => x.index), [0, 1, 99]);
  assert.deepEqual(head.at(-1).rows, []);
});

test("collapsing all groups clamps a stale scroll offset and preserves order", () => {
  const layout = projectLayout(projects(100, 10), () => false, 16);
  assert.equal(layout.height, 3398);
  const groups = projectWindow(layout, 32003, 295, null);
  assert.equal(groups.at(-1).path, "99");
  assert.ok(groups.every(g => !g.rows.length));
  assert.deepEqual(projectWindow(projectLayout(new Map(), () => true, 16), 0, 295, null), []);
});
