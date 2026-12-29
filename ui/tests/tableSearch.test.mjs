import test from "node:test";
import assert from "node:assert/strict";
import { effectScope } from "vue";
import { useTableSearch } from "../src/lib/tableSearch.ts";

const sleep = (ms) => new Promise(resolve => setTimeout(resolve, ms));

test("debounces rapid typing and applies the latest term once", async () => {
  const scope = effectScope();
  const { query, term, matches } = scope.run(() => useTableSearch(30));

  query.value = "p";
  assert.equal(term.value, "");
  assert.equal(matches("alpha"), true);

  query.value = "pr";
  query.value = "  Prod ";
  assert.equal(term.value, "");

  await sleep(50);
  assert.equal(term.value, "prod");
  assert.equal(matches("Production Server"), true);
  assert.equal(matches("Staging"), false);

  scope.stop();
});

test("clears immediately when query becomes empty so synchronous target reveal works", async () => {
  const scope = effectScope();
  const { query, term, matches } = scope.run(() => useTableSearch(40));

  query.value = "db";
  await sleep(60);
  assert.equal(term.value, "db");
  assert.equal(matches("web"), false);

  query.value = "";
  assert.equal(term.value, "");
  assert.equal(matches("web"), true);

  scope.stop();
});

test("cancels pending debounce timer when scope is disposed", async () => {
  const scope = effectScope();
  const { query, term } = scope.run(() => useTableSearch(30));

  query.value = "pending";
  scope.stop();

  await sleep(50);
  assert.equal(term.value, "");
});
