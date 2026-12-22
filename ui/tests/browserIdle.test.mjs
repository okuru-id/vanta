import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import { effectScope, nextTick, ref } from "vue";
import { useIdleBrowserTabs } from "../src/lib/browserIdle.ts";

function setup(t, probe = async tab => tab.url) {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const scope = effectScope();
  t.after(() => scope.stop());
  const tabs = ref(["a", "b", "c"].map(id => ({
    id, url: "https://example.org/" + id, opened: true, loading: false, devtoolsOpen: false, tools: 0,
  })));
  const active = ref("a");
  const released = [];
  scope.run(() => useIdleBrowserTabs(tabs, tab => tab.id === active.value, probe, (tab, url) => {
    released.push([tab.id, url]);
    tab.opened = false;
  }));
  async function advance(ms) {
    await nextTick();
    t.mock.timers.tick(ms);
    await new Promise(resolve => setImmediate(resolve));
  }
  return { tabs: tabs.value, active, released, advance, scope };
}

test("switching tabs resets only the newly hidden tab's idle deadline", async t => {
  const { active, released, advance } = setup(t);
  await advance(59_999);
  assert.deepEqual(released, []);
  active.value = "b";
  await advance(1);
  assert.deepEqual(released, [["c", "https://example.org/c"]]);
  await advance(59_999);
  assert.deepEqual(released, [["c", "https://example.org/c"], ["a", "https://example.org/a"]]);
});

test("loading, DevTools and in-flight tools protect pages even in a hidden panel", async t => {
  const { tabs, active, released, advance } = setup(t);
  active.value = null;
  tabs[0].loading = tabs[1].devtoolsOpen = true;
  tabs[2].tools = 2;
  await advance(60_000);
  tabs[2].tools--;
  await advance(60_000);
  assert.deepEqual(released, []);
  tabs[2].tools--;
  await advance(60_000);
  assert.deepEqual(released, [["c", "https://example.org/c"]]);
});

test("cancel stale checks on reuse, removal and unmount", async t => {
  const replies = [];
  const { tabs, active, released, advance, scope } = setup(t, tab =>
    new Promise(resolve => replies.push(() => resolve(tab.url))));
  await advance(60_000);
  assert.equal(replies.length, 2);
  active.value = "b";
  tabs.pop();
  await nextTick();
  active.value = "a";
  await nextTick();
  replies.splice(0).forEach(reply => reply());
  await advance(60_000);
  assert.equal(replies.length, 1);
  scope.stop();
  replies[0]();
  await advance(60_000);
  assert.deepEqual(released, []);
});

test("only release with a restorable URL from a successful, up-to-date page check", async t => {
  const updated = "http://localhost:5173/route?q=ok#section";
  const { released, advance } = setup(t, async tab => {
    if (tab.id === "b") throw Error("bridge unavailable");
    return results.shift();
  });
  const results = [null, "about:blank", updated];
  await advance(60_000);
  await advance(60_000);
  assert.deepEqual(released, []);
  await advance(60_000);
  assert.deepEqual(released, [["c", updated]]);
});

const picker = readFileSync(new URL("../../src-tauri/src/browser_picker.js", import.meta.url), "utf8");

test("the native page guard keeps edits and playing media without sending form values", () => {
  for (const type of ["input", "change"]) {
    const window = new EventTarget();
    const media = { paused: false, ended: false };
    const document = { readyState: "loading", querySelectorAll: () => [media] };
    const location = { href: "https://example.org/start" };
    runInNewContext(picker, { __vantaBridgeKey: "testBridge", window, document, location });
    const probe = () => window.testBridge.startCmd("check", "idleUrl", {}).result;
    assert.equal(probe(), null);
    document.readyState = "complete";
    assert.equal(probe(), null);
    media.paused = true;
    location.href = "https://example.org/new#section";
    assert.equal(probe(), location.href);
    window.dispatchEvent(new Event(type));
    assert.equal(probe(), null);
  }
});

test("browser refreshes layout after load and each later font batch", async () => {
  const window = new EventTarget();
  const fonts = new EventTarget();
  const { promise, resolve } = Promise.withResolvers();
  fonts.ready = promise;
  const frames = [];
  let updates = 0;
  window.addEventListener("resize", () => updates++);
  runInNewContext(picker, {
    __vantaBridgeKey: "testBridge", window, document: { fonts }, Event,
    requestAnimationFrame: callback => frames.push(callback),
  });
  window.dispatchEvent(new Event("load"));
  fonts.dispatchEvent(new Event("loading"));
  assert.equal(frames.length, 1);
  const initial = frames.shift()();
  assert.equal(frames.length, 0);
  resolve();
  await initial;
  assert.equal(updates, 0);
  frames.shift()();
  assert.equal(updates, 1);

  // A lazy menu loads a new font after the first batch has finished.
  fonts.dispatchEvent(new Event("loading"));
  await frames.shift()();
  fonts.status = "loading";
  frames.shift()();
  assert.equal(updates, 1);
  fonts.status = "loaded";
  await frames.shift()();
  frames.shift()();
  assert.equal(updates, 2);
  assert.equal(frames.length, 0);
});
