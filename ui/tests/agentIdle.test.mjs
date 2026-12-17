import { test } from "node:test";
import assert from "node:assert/strict";
import { idleCandidates } from "../src/lib/agentIdle.ts";

test("only the two most recently idle background chats survive until the timeout", () => {
  const since = new Map([["closed", 0], ["older", 1], ["oldest", 0]]);
  const opened = new Set(["current", "parent", "pinned", "older", "oldest", "recent"]);
  const keep = new Set(["pinned"]);
  const family = new Set(["current", "parent"]);
  const trim = now => idleCandidates(since, opened, keep, family, false, false, now);
  assert.deepEqual(trim(500), ["oldest"]);
  assert.equal(since.has("closed"), false);
  opened.delete("oldest");
  assert.deepEqual(trim(120000), []);
  assert.deepEqual(trim(120001), ["older"]);
  assert.deepEqual(trim(120500), ["older", "recent"]);
});

test("tray sleep protects active work and resets idle time after wake", () => {
  const since = new Map();
  const opened = new Set(["current", "parent"]);
  const keep = new Set(["parent"]);
  const trim = (now, tray, deep) => idleCandidates(since, opened, keep, opened, tray, deep, now);
  assert.deepEqual(trim(0, true, false), []);
  assert.deepEqual(trim(250000, true, false), []);
  assert.deepEqual(trim(300000, true, true), ["current"]);
  assert.deepEqual(trim(301000, false, false), []);
  assert.equal(since.size, 0);
  keep.clear();
  assert.deepEqual(trim(310000, true, true), []);
  assert.deepEqual(trim(430000, true, true), ["current", "parent"]);
});

test("only one disposable background CLI stays warm, and expires after one minute", () => {
  const since = new Map([["recent", 100], ["older", 0]]);
  const opened = new Set(["current", "busy", "recent", "older"]);
  const keep = new Set(["busy"]);
  const trim = now => idleCandidates(since, opened, keep, new Set(["current"]), false, false, now, () => true);
  assert.deepEqual(trim(200), ["older"]);
  opened.delete("older");
  assert.deepEqual(trim(60099), []);
  assert.deepEqual(trim(60100), ["recent"]);
  assert.deepEqual([...since.keys()], ["recent"]);
});

test("reading history can share the cache with one warm CLI without shortening the history timeout", () => {
  const since = new Map();
  const opened = new Set(["history", "session"]);
  const trim = now => idleCandidates(since, opened, new Set(), new Set(), false, false, now, id => id === "session");
  assert.deepEqual(trim(0), []);
  assert.deepEqual(trim(60000), ["session"]);
  opened.delete("session");
  assert.deepEqual(trim(119999), []);
  assert.deepEqual(trim(120000), ["history"]);
});
