import { test } from "node:test";
import assert from "node:assert/strict";
import { terminalThread, remotePath, sshInstructions } from "../src/lib/terminalAgent.ts";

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

test("legacy shared SSH folder still matches only its exact path", () => {
  assert.equal(pick(ssh, "one"), "remote");
  assert.equal(pick(home + "/code/SSH"), undefined);
  assert.equal(pick(ssh, "one", "remote"), undefined);
});

test("switching SSH targets or returning to local does not reuse the previous thread", () => {
  const vm = ssh + "/gcloud_vm-a";
  const all = [...threads, { id: "vm", cwd: vm }];
  const resolve = cwd => terminalThread(all, "vm", cwd, home, () => true)?.id;
  assert.equal(resolve(vm), "vm");
  assert.equal(resolve(ssh + "/gcloud_vm-b"), undefined);
  assert.equal(resolve(home + "/code"), "one");
});

test("OSC 7 is a remote hint only for the corresponding host", () => {
  const target = "gcloud vm project=p zone=a";
  assert.equal(remotePath("file://vm.internal/srv/my%20app", target), "/srv/my app");
  for (const uri of ["file://laptop/home/user", "file:///home", "file://vm/a%0ab", "https://vm/path", "file://vm/%zz"]) {
    assert.equal(remotePath(uri, target), undefined);
  }
  const context = { target, tab: 3, pane: 4, session: 5 };
  const prompt = sshInstructions(target, context, "file://vm/srv");
  assert.match(prompt, /"remoteDirectory":"\/srv"/);
  assert.match(prompt, /"pane":4/);
  assert.doesNotMatch(sshInstructions("ssh other", context, "file://vm/srv"), /pane|srv|gcloud/);
});
