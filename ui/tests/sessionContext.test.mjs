import { test } from "node:test";
import assert from "node:assert/strict";
import { addContextTurn, contextBreakdown, emptyContext } from "../src/lib/sessionContext.ts";

test("counts a submitted prompt and visible tool text once, without retaining payloads", () => {
  const turn = addContextTurn(emptyContext(), { messages: 16, instructions: 24 }, [
    { role: "agent", text: "test" },
    { role: "thought", text: "thinking" },
    { role: "tool", tool: { kind: "execute", title: "bash", rawOutput: "sensitive", content: [
      { type: "content", content: { type: "text", text: "dump" } },
      { type: "content", content: { type: "image", data: "image bytes" } },
    ] } },
    { role: "tool", tool: { kind: "edit", content: [{ type: "diff", oldText: "old", newText: "newer" }] } },
    { role: "tool", tool: { kind: "read", locations: [{ path: "project/AGENTS.md" }], rawOutput: "rule" } },
    { role: "tool", tool: { kind: "read", locations: [{ path: "a/skill.md" }], rawOutput: "skill" } },
  ], 100);
  assert.deepEqual(turn.characters, { messages: 20, instructions: 24, thinking: 8, shell: 8, files: 8, rules: 4, skills: 5 });
  assert.equal(turn.points[0].dominant, "instructions");
  assert.doesNotMatch(JSON.stringify(turn), /sensitive|dump|image bytes|project|test/);
  assert.equal(contextBreakdown(turn.characters, 100).find(row => row.kind === "unknown").tokens, 80);
});

test("bounds categories by reported usage, including zero, and handles missing reports", () => {
  const lengths = { messages: 8, tools: 12, files: 20 };
  assert.deepEqual(contextBreakdown(lengths, 0), []);
  assert.deepEqual(contextBreakdown({}, 12), [{ kind: "unknown", tokens: 12 }]);
  assert.equal(contextBreakdown(lengths).reduce((sum, row) => sum + row.tokens, 0), 10);
  for (let used = 1; used < 20; used++) {
    assert.equal(contextBreakdown(lengths, used).reduce((sum, row) => sum + row.tokens, 0), used);
  }
});

test("session history preserves drops, unknown samples, and weighted cache reads", () => {
  let session = addContextTurn(emptyContext(), { messages: 20 }, [], 800, { input: 10, cacheRead: 90 });
  session = addContextTurn(session, { history: 24 }, [], 100, { input: 20, cacheRead: 0, cacheWrite: 30 });
  assert.deepEqual(session.characters, { history: 24 });
  assert.deepEqual(session.points.map(p => p.added), [800, -700]);
  assert.equal(session.cacheRead / session.cacheInput, 0.6);
  session = addContextTurn(session, {}, []);
  session = addContextTurn(session, { messages: 1 }, [], 140, undefined, true);
  assert.deepEqual(session.characters, { messages: 1 });
  assert.equal(session.points.at(-1).added, undefined);
  for (let i = 0; i < 150; i++) session = addContextTurn(session, {}, [], 250 + i);
  assert.equal(session.points.length, 128);
  assert.equal(session.points.at(-1).turn, 154);
  assert.equal(session.cacheRead, 90);
  assert.equal(emptyContext().points.length, 0);
});
