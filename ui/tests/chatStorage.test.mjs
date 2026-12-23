import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

// Resolve Vite's extensionless local imports when running the composable in Node.
const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (context.parentURL?.endsWith("/lib/db.ts") && specifier.startsWith("./")) {
      return next(specifier + ".ts", context);
    }
    return next(specifier, context);
  },
});
globalThis.addEventListener = () => {};
const { useThreadChat, prepareForSleep, dbSet, useDb, flushDb } = await import("../src/lib/db.ts");
delete globalThis.addEventListener;
hooks.deregister();

test("completed tools release their payloads offscreen and reload only visible cards", async t => {
  const saved = [];
  const reads = [];
  let fail = true;
  globalThis.window = { __TAURI_INTERNALS__: { async invoke(cmd, args) {
    if (cmd === "kv_get") return null;
    if (cmd === "chat_history_save") {
      if (fail) throw new Error("save failed");
      for (const [i, json] of args.updates) saved[i] = JSON.parse(json);
      return;
    }
    assert.equal(cmd, "chat_history_page");
    const { before, visibleFrom: start = 0 } = args;
    if (before != null) reads.push([start, before]);
    return new TextEncoder().encode(JSON.stringify({ start, entries: saved.slice(start, before) })).buffer;
  } } };
  t.after(() => { delete globalThis.window; });
  const chat = useThreadChat("memory-test", () => {});
  await chat.load();
  const tool = i => ({ role: "tool", tool: { toolCallId: String(i), content: [
    { type: "content", content: { type: "image", data: "x".repeat(8192) } },
  ] } });
  chat.appendEntries(...Array.from({ length: 256 }, (_, i) => tool(i)));
  await assert.rejects(chat.compactSaved(256), /save failed/);
  assert.deepEqual(chat.entries.value[0], tool(0));
  fail = false;
  await chat.compactSaved(256);
  assert.deepEqual(reads, []);
  const preview = { role: "tool", tool: { toolCallId: "", hasImage: true, pendingCard: true } };
  assert.ok(chat.entries.value.every(e => e.tool.pendingCard && !e.tool.content));
  await chat.ensureCards(253, 256);
  assert.deepEqual(reads, [[253, 256]]);
  assert.deepEqual(chat.entries.value[255], tool(255));
  chat.appendEntries(tool(256));
  await chat.ensureCards(256, 257);
  await chat.compactSaved(257);
  assert.deepEqual(chat.entries.value[255], preview);
  assert.deepEqual(chat.entries.value[256], tool(256));
  await chat.ensureCards(0, 0);
  assert.deepEqual(chat.entries.value[256], preview);
  assert.deepEqual(saved[256], tool(256));
  await chat.release();
});

test("a running turn releases saved tool results and restores them for late updates", async t => {
  const saved = [];
  globalThis.window = { __TAURI_INTERNALS__: { async invoke(cmd, args) {
    if (cmd === "kv_get") return null;
    if (cmd === "chat_history_save") {
      for (const [i, json] of args.updates) saved[i] = JSON.parse(json);
      return;
    }
    const data = cmd === "chat_history_detail" ? saved[args.index] : { start: 0, entries: [] };
    return new TextEncoder().encode(JSON.stringify(data)).buffer;
  } } };
  t.after(() => { delete globalThis.window; });
  const errors = [];
  const chat = useThreadChat("live-test", e => errors.push(e));
  await chat.load();
  const text = "x".repeat(8192);
  const tool = (i, status = "completed") => ({ role: "tool", tool: { toolCallId: String(i), kind: "execute", status,
    rawInput: { command: "npm test" }, rawOutput: { exitCode: 0, stdout: text }, content: [{ type: "content", content: { type: "text", text } }] } });
  chat.appendEntries(tool(0), tool(1, "in_progress"), ...Array.from({ length: 8 }, (_, i) => tool(i + 2)));
  await flushDb();
  const card = chat.entries.value[0].tool;
  assert.deepEqual([card.toolCallId, card.detailIndex, card.contextLength, card.rawOutput], ["0", 0, 8200, { exitCode: 0 }]);
  assert.ok(!card.content);
  // Unfinished and recent tools may still change, so they stay whole.
  assert.ok(chat.entries.value[1].tool.content);
  assert.ok(chat.entries.value.slice(-6).every(e => e.tool.content));
  assert.deepEqual(saved[0], tool(0));

  const change = title => () => { chat.entries.value[0].tool.title = title; };
  await Promise.all([chat.changeCard(0, change("a")), chat.changeCard(0, change("b"))]);
  await flushDb();
  assert.equal(saved[0].tool.title, "b");
  assert.equal(saved[0].tool.content[0].content.text, text);
  assert.ok(!chat.entries.value[0].tool.content);

  await chat.compactSaved(10);
  assert.ok(chat.entries.value.every(e => e.tool.pendingCard));
  assert.deepEqual(errors, []);
  await chat.release();
});

test("long agent answers are stubbed offscreen and rehydrated when visible", async t => {
  const saved = [];
  const reads = [];
  globalThis.window = { __TAURI_INTERNALS__: { async invoke(cmd, args) {
    if (cmd === "kv_get") return null;
    if (cmd === "chat_history_save") {
      for (const [i, json] of args.updates) saved[i] = JSON.parse(json);
      return;
    }
    assert.equal(cmd, "chat_history_page");
    const { before, visibleFrom: start = 0 } = args;
    if (before != null) reads.push([start, before]);
    // Rust returns previews in the initial index and full text on explicit page reads.
    const entries = saved.slice(start, before);
    if (before == null) {
      for (let i = 0; i < entries.length - 128; i++) {
        const entry = entries[i];
        entries[i] = { ...entry, text: entry.text.slice(0, 160), pendingContent: true };
      }
    }
    return new TextEncoder().encode(JSON.stringify({ start, entries })).buffer;
  } } };
  t.after(() => { delete globalThis.window; });
  const long = i => ({ role: "agent", text: `answer ${i} ` + "x".repeat(5000), promptTokens: i });
  const first = useThreadChat("stub-test", () => {});
  await first.load();
  first.appendEntries(...Array.from({ length: 200 }, (_, i) => long(i)));
  await flushDb();
  await first.release();
  const chat = useThreadChat("stub-test", () => {});
  await chat.load();
  // Jawaban di luar 128 entri terakhir diringkas; sisanya tetap utuh.
  assert.ok(chat.entries.value[0].pendingContent && chat.entries.value[0].text.length < 200);
  assert.equal(chat.entries.value[0].promptTokens, 0);
  assert.equal(chat.entries.value[199].text, long(199).text);
  // Rentang yang terlihat diisi ulang dari database tanpa menimpa data tersimpan.
  await chat.ensureCards(0, 10);
  assert.deepEqual(reads, [[0, 10]]);
  assert.equal(chat.entries.value[0].text, long(0).text);
  assert.ok(!chat.entries.value[0].pendingContent);
  assert.equal(saved[0].text, long(0).text);
  await chat.ensureCards(0, 0);
  // Giliran baru yang panjang ikut diringkas setelah tersimpan, di luar rentang terlihat.
  chat.appendEntries(long(200));
  await flushDb();
  await chat.compactSaved(201);
  assert.ok(chat.entries.value[200].pendingContent && chat.entries.value[200].promptTokens === 200);
  assert.deepEqual(saved[200], long(200));
  await chat.release();
});

test("sleep awaits both direct and debounced writes and fails closed on save errors", async t => {
  let fail = true;
  const writes = [];
  globalThis.window = { __TAURI_INTERNALS__: { async invoke(cmd, { key }) {
    assert.equal(cmd, "kv_set");
    writes.push(key);
    if (fail) throw new Error("disk unavailable");
  } } };
  t.after(() => { delete globalThis.window; });
  const selection = useDb("vanta-test-selection", "");
  selection.value = "first";
  dbSet("vanta-test-sidebar", "open");
  assert.equal(await prepareForSleep(), false);
  assert.deepEqual(writes.sort(), ["vanta-test-selection", "vanta-test-sidebar"]);
  fail = false;
  selection.value = "second";
  assert.equal(await prepareForSleep(), false);
  dbSet("vanta-test-sidebar", "hidden");
  assert.equal(await prepareForSleep(), true);
});

test("immutable layer snapshots skip deep tracking but replacement and page edits persist", async t => {
  const { isReactive, markRaw, nextTick, toRaw } = await import("vue");
  const writes = [];
  globalThis.window = { __TAURI_INTERNALS__: { async invoke(cmd, { value }) {
    assert.equal(cmd, "kv_set");
    writes.push(JSON.parse(value));
  } } };
  t.after(() => { delete globalThis.window; });
  const key = "vanta-studio-v2:test";
  const project = useDb(key, { pages: [{ name: "A", layers: [{ x: 1 }] }] }, undefined, doc => {
    for (const page of doc.pages) markRaw(toRaw(page).layers);
  });
  const page = project.value.pages[0];
  assert.equal(isReactive(page.layers[0]), false);
  page.layers = [{ x: 2 }];
  await nextTick();
  await flushDb(key);
  assert.equal(isReactive(page.layers[0]), false);
  assert.deepEqual(writes[0].pages[0].layers, [{ x: 2 }]);
  page.name = "B";
  await nextTick();
  await flushDb(key);
  assert.equal(writes[1].pages[0].name, "B");
});
