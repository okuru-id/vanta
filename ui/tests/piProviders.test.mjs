import { test } from "node:test";
import assert from "node:assert/strict";
import { isPi, piProvider, piThinking, rememberPiModel } from "../src/lib/piProviders.ts";

test("only Pi ACP commands enable provider settings", () => {
  for (const cmd of ["npx -y pi-acp", "pi-acp", "/bin/pi-acp", "npx pi-acp@latest"]) assert.ok(isPi(cmd));
  for (const cmd of ["pi", "npx other-pi-acp", "pi-acp-helper"]) assert.ok(!isPi(cmd));
});

test("switching providers preserves nested model IDs and separate thinking settings", () => {
  const original = { openrouter: { thinking: "high" }, openai: { thinking: "low" } };
  const first = rememberPiModel(original, "openrouter/vendor/model");
  const second = rememberPiModel(first, "openai/other");
  assert.equal(piProvider("openrouter/vendor/model"), "openrouter");
  assert.equal(second.openrouter.model, "vendor/model");
  assert.equal(second.openai.model, "other");
  assert.equal(piThinking(second, "openrouter/vendor/new"), "high");
  assert.equal(piThinking(second, "openai/other"), "low");
  assert.equal(piThinking(second, "custom/model"), undefined);
  assert.equal(original.openrouter.model, undefined);
});

test("legacy IDs and unfinished selections leave saved models intact", () => {
  const saved = rememberPiModel(undefined, "google/model");
  for (const id of ["", "legacy", "google/"]) assert.equal(rememberPiModel(saved, id), saved);
});
