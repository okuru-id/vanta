import { test } from "node:test";
import assert from "node:assert/strict";
import { idleCandidates } from "../src/lib/agentIdle.ts";

test("only the most recently idle background chat survives until the timeout", () => {
  const since = new Map([["closed", 0], ["older", 1], ["oldest", 0]]);
  const opened = new Set(["current", "parent", "pinned", "older", "oldest", "recent"]);
  const keep = new Set(["pinned"]);
  const family = new Set(["current", "parent"]);
  const trim = now => idleCandidates(since, opened, keep, family, false, false, now);
  assert.deepEqual(trim(500), ["oldest", "older"]);
  assert.equal(since.has("closed"), false);
  opened.delete("oldest");
  opened.delete("older");
  assert.deepEqual(trim(45499), []);
  assert.deepEqual(trim(45500), ["recent"]);
});

test("tray sleep protects active work and resets idle time after wake", () => {
  const since = new Map();
  const opened = new Set(["current", "parent"]);
  const keep = new Set(["parent"]);
  const trim = (now, tray, deep) => idleCandidates(since, opened, keep, opened, tray, deep, now);
  assert.deepEqual(trim(0, true, false), []);
  assert.deepEqual(trim(100000, true, false), []);
  assert.deepEqual(trim(120000, true, true), ["current"]);
  assert.deepEqual(trim(121000, false, false), []);
  assert.equal(since.size, 0);
  keep.clear();
  assert.deepEqual(trim(130000, true, true), []);
  assert.deepEqual(trim(175000, true, true), ["current", "parent"]);
});

test("only one disposable background CLI stays warm, and expires after 30 seconds", () => {
  const since = new Map([["recent", 100], ["older", 0]]);
  const opened = new Set(["current", "busy", "recent", "older"]);
  const keep = new Set(["busy"]);
  const trim = now => idleCandidates(since, opened, keep, new Set(["current"]), false, false, now, () => true);
  assert.deepEqual(trim(200), ["older"]);
  opened.delete("older");
  assert.deepEqual(trim(30099), []);
  assert.deepEqual(trim(30100), ["recent"]);
  assert.deepEqual([...since.keys()], ["recent"]);
});

test("history and CLI sessions keep distinct idle timeouts within the 1-chat cache", () => {
  const since = new Map();
  const opened = new Set(["history"]);
  const trim = now => idleCandidates(since, opened, new Set(), new Set(), false, false, now, id => id === "session");
  assert.deepEqual(trim(0), []);
  assert.deepEqual(trim(44999), []);
  assert.deepEqual(trim(45000), ["history"]);
  opened.clear();
  opened.add("session");
  assert.deepEqual(trim(50000), []);
  assert.deepEqual(trim(79999), []);
  assert.deepEqual(trim(80000), ["session"]);
});
