import { test } from "node:test";
import assert from "node:assert/strict";
import { terminalThread } from "../src/lib/terminalAgent.ts";

const home = "/home/user";
const ssh = home + "/.local/share/id.okuru.vanta/SSH";
const threads = [
  { id: "worker", parentId: "one", cwd: "~/code" },
  { id: "one", cwd: "~/code/" },
  { id: "two", cwd: "code" },
  { id: "remote", cwd: ssh },
  { id: "home", cwd: "" },
];
const pick = (cwd, selected = "remote", blocked = "") =>
  terminalThread(threads, selected, cwd, home, id => id !== blocked)?.id;

test("terminal uses exact working folder, including home and relative paths", () => {
  assert.equal(pick(home), "home");
  assert.equal(pick(home + "/code"), "one");
  assert.equal(pick(home + "/code/sub"), undefined);
  assert.equal(pick(home + "/Code"), undefined);
  assert.equal(pick(""), undefined);
});

test("prefers selected matching thread, skips workers and unavailable threads", () => {
  assert.equal(pick(home + "/code", "two"), "two");
  assert.equal(pick(home + "/code", "worker"), "one");
  assert.equal(pick(home + "/code", "one", "one"), "two");
});

test("SSH matches only the shared local directory", () => {
  assert.equal(pick(ssh, "one"), "remote");
  assert.equal(pick(home + "/code/SSH"), undefined);
  assert.equal(pick(ssh, "one", "remote"), undefined);
});
