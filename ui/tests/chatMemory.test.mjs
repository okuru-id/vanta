import { test } from "node:test";
import assert from "node:assert/strict";
import { ByteCache } from "../src/lib/byteCache.ts";
import { flushStreams, textStream } from "../src/lib/acpStream.ts";
import { historyWindowStart, historyWindowEnd, turnSegments, conversationRows, validationResults } from "../src/lib/acpTimeline.ts";
import { changedFiles } from "../src/lib/acpDiff.ts";

test("stream batches thousands of fragments and preserves role, message and tool boundaries", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const output = [];
  const stream = textStream((...args) => output.push(args));
  for (let i = 0; i < 5000; i++) stream.push("agent", "x", "a");
  t.mock.timers.tick(49);
  assert.equal(output.length, 0);
  t.mock.timers.tick(1);
  assert.deepEqual(output.shift(), ["agent", "x".repeat(5000), "a"]);
  stream.push("agent", "first", "b");
  stream.push("agent", "second", "c");
  stream.push("thought", "third");
  flushStreams();
  output.push("tool");
  t.mock.timers.tick(100);
  assert.deepEqual(output, [["agent", "first", "b"], ["agent", "second", "c"], ["thought", "third", undefined], "tool"]);
});

test("shared image and detail budget evicts oldest idle references exactly once", () => {
  const lru = new ByteCache(32);
  const a = {}, b = {}, c = {};
  const freed = [];
  lru.keep(a, 16, () => freed.push("a"));
  lru.keep(b, 16, () => freed.push("b"));
  lru.keep(a, 16, () => freed.push("a"));
  lru.keep(c, 16, () => freed.push("c"));
  assert.deepEqual(freed, ["b"]);
  lru.remove(a);
  lru.keep({}, 33, () => freed.push("large"));
  lru.clear();
  assert.deepEqual(freed, ["b", "c", "large"]);
});

test("moving the render window preserves absolute indices, whole turns and live summary", () => {
  const entries = [];
  for (let i = 0; i < 120; i++) {
    const start = entries.length + 1;
    entries.push({ role: "user", text: "ask" }, { role: "tool", tool: { toolCallId: String(i), status: "completed" } },
      { role: "agent", text: "answer" }, { role: "execution", start, duration: 42, status: "done" });
  }
  const segments = turnSegments(entries, entries.length);
  const from = historyWindowStart(entries, segments, entries.length, 24);
  assert.equal(from, 456);
  const to = historyWindowEnd(entries, segments, 20, 72);
  assert.equal(to, 92);
  const rows = conversationRows(entries, segments, { from: 20, to, liveStart: entries.length });
  assert.equal(rows.length, 72);
  assert.equal(rows[0].i, 20);
  assert.equal(rows.at(-1).i, 91);
  assert.equal(rows.some(row => row.turn?.live), false);
  assert.equal(conversationRows(entries, segments, { from, liveStart: entries.length }).at(-1).turn.live, true);
});

test("deferred tools keep images, changed files and exit codes in the timeline", () => {
  const tool = { toolCallId: "a", status: "completed", detailIndex: 0, rawInput: { command: "npm test" },
    rawOutput: { exitCode: 2 }, hasImage: true, diffPaths: ["src/app.ts"] };
  const entries = [{ role: "tool", tool }];
  const rows = conversationRows(entries, turnSegments(entries));
  assert.equal(rows[1].i, 0);
  assert.equal(validationResults([tool])[0].passed, false);
  assert.deepEqual([...changedFiles([tool]).keys()], ["src/app.ts"]);
});
