import { effectScope, nextTick, ref } from "vue";
import { useRegistry } from "../src/lib/global-search/registry.ts";
import { test } from "node:test";
import assert from "node:assert/strict";
import { createIndexer, groupResults, highlight, indexItem, keyOf, normalize, parseQuery, rank, safeLabel } from "../src/lib/global-search/ranking.ts";
import { remember } from "../src/lib/global-search/history.ts";

const item = (kind, title, id = title) => ({ kind, title, id });
const search = (rows, q, scope = "all", context = "", history = []) =>
  rank(rows.map(indexItem), q, scope, context, history);

test("exact, prefix, substring and fuzzy have strict priority over use and context", () => {
  const rows = [item("vpn","P-ro-d"), item("ssh","A prod"), item("agent","Production"), item("pages","prod")];
  const frequent = [{ key: keyOf(rows[0]), count: 1000, last: Date.now() }];
  assert.deepEqual(search(rows, "PROD", "all", "vpn", frequent), rows.slice().reverse());
  assert.equal(search(rows, "drop").length, 0);
  assert.equal(search(rows, "prod", "vpn").length, 1);
});

test("long keyword lists match whole substrings, not scattered characters", () => {
  const row = { ...item("preferences", "General"), subtitle: "Preferences", keywords: "backup database language" };
  assert.equal(search([row], "backup").length, 1);
  assert.equal(search([row], "bkpdb").length, 0);
});

test("stable tie breaking, duplicate removal and best match exclusion", () => {
  const a = item("ssh","A","2"), b = item("ssh","A","1"), c = item("vpn","A");
  const rows = search([a, b, a, c], "a", "all","vpn");
  assert.deepEqual(rows, [c, b, a]);
  assert.deepEqual([...groupResults(rows,true)], [["best",[c]],["ssh",[b,a]]]);
  assert.deepEqual(search([a,b,c],"a","all","vpn",[{ key: keyOf(a), count: 2, last: 1 }]), [a,c,b]);
});

test("normalization and fuzzy highlighting preserve original Unicode text", () => {
  assert.equal(normalize("Café"),"cafe");
  const parts = highlight("🧪 Café + Dev", "cfd");
  assert.equal(parts.map(p => p.text).join(""), "🧪 Café + Dev");
  assert.equal(parts.filter(p => p.match).map(p => p.text).join(""), "CfD");
  assert.equal(highlight("<tag>", "not-found")[0].match, false);
});

test("prefix, literal prefix, blank query, and combined agent scope", () => {
  for (const [prefix,scope] of Object.entries({">":"actions","@":"agent","#":"vpn","/":"files",":":"snippets","?":"help"})) {
    assert.deepEqual(parseQuery(" "+prefix+" web ","all"),{prefix,scope,text:"web"});
    assert.equal(parseQuery("\\"+prefix+"web","all").text,prefix+"web");
  }
  assert.equal(parseQuery("","keys").scope,"keys");
  assert.equal(parseQuery("web@office","all").scope,"all");
  assert.equal(search([item("threads","A"),item("agent","A"),item("local","A")],"a","agent").length,2);
});

test("history is bounded, counts repeats, and omits sensitive or transient IDs", () => {
  let history = [];
  for (let i=0;i<70;i++) history=remember(history,"ssh:"+i,"all",true);
  history=remember(history,"ssh:69","ssh",true);
  assert.equal(history.length,50);
  assert.equal(history[0].count,2);
  assert.deepEqual(Object.keys(history[0]).sort(),["count","key","last","scope","searched"]);
  for (const kind of ["files","vault","keys","local","logs","proxy"])
    assert.equal(remember(history,kind+":private","all",true),history);
});

test("credential-like values in free-form labels are not indexed", () => {
  for (const value of ["MY_SERVICE=example","https://u:pass@host","password: abc","-----BEGIN OPENSSH PRIVATE KEY-----","Bearer abcdefghi","token=abcd"])
    assert.equal(safeLabel(value),false,value);
  for (const value of ["SSH · host.example.com:22","Password","API Token","C:\\workspace\\test.ts"])
    assert.equal(safeLabel(value),true,value);
});

test("failed providers are isolated and retry does not reload successful sources", async () => {
  const scope = effectScope();
  let calls = 0, failing = true;
  const registry = scope.run(() => useRegistry([
    { kind: "ssh", search() { calls++; return [item("ssh", "Office"), item("ssh", "api_key=private")]; } },
    { kind: "files", search() {
      if (failing) return Promise.reject(new Error("not available"));
      return [item("files", "README")];
    } },
  ], ref(true), createIndexer()));
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(registry.index.value.map(x => x.item.title), ["Office"]);
  assert.equal(registry.errors.value[0].kind, "files");
  failing = false;
  registry.errors.value[0].retry();
  await nextTick();
  assert.equal(calls, 1);
  assert.equal(registry.errors.value.length, 0);
  assert.equal(registry.index.value.length, 2);
  scope.stop();
});

test("changing query or locking cancels pending work and stale results never publish", async () => {
  const scope = effectScope(), enabled = ref(true), query = ref("web");
  const pending = [];
  const registry = scope.run(() => useRegistry([{
    kind: "files", search(signal) {
      const title = query.value;
      return new Promise(resolve => pending.push({ signal, finish: () => resolve([item("files", title)]) }));
    },
  }], enabled, createIndexer()));
  assert.deepEqual(registry.pending.value, ["files"]);
  query.value = "office";
  await nextTick();
  assert.ok(pending[0].signal.aborted);
  pending[1].finish();
  await nextTick();
  pending[0].finish();
  await nextTick();
  assert.equal(registry.index.value[0].item.title, "office");
  query.value = "hidden";
  await nextTick();
  enabled.value = false;
  await nextTick();
  pending[2].finish();
  await nextTick();
  assert.ok(pending[2].signal.aborted);
  assert.deepEqual(registry.index.value, []);
  assert.deepEqual(registry.pending.value, []);
  scope.stop();
});
