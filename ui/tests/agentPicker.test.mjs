import test from "node:test";
import assert from "node:assert/strict";
import {
  buildAllProviderSections,
  buildOfflineModelOption,
  findProviderForValue,
  formatAccountLabel,
  groupSwitcherProviders,
  normalizeKnownModels,
  providerIdentity,
} from "../src/lib/agentPicker.ts";

const sampleAgents = [
  { value: "Claude", name: "Claude", command: "npx -y @agentclientprotocol/claude-agent-acp", knownModels: [{ id: "claude-opus", label: "Claude Opus" }] },
  { value: "Codex", name: "Codex", command: "npx -y @agentclientprotocol/codex-acp", knownModels: [{ id: "gpt-5", label: "GPT-5" }] },
  { value: "Pi", name: "Pi", command: "npx -y pi-acp" },
  { value: "Antigravity", name: "Antigravity", command: "agy acp", knownModels: [{ id: "gemini-4", label: "Gemini 4 Neon" }] },
  { value: "agy-1", name: "Antigravity (kurobweb)", command: "agy acp", account: "kurobweb" },
  { value: "agy-2", name: "Antigravity (orbitmodems771)", command: "agy acp", account: "orbitmodems771", defaultModel: "gemini-4" },
  { value: "codex-1", name: "Codex (idkravent)", command: "npx -y @agentclientprotocol/codex-acp", account: "idkravent", knownModels: [{ id: "gpt-5", label: "GPT-5" }] },
  { value: "Vibe", name: "Vibe", command: "vibe-acp" },
  { value: "vibe-1", name: "Vibe (kurob1993)", command: "vibe-acp", account: "kurob1993" },
];

test("groups multiple accounts into a single provider entry per provider", () => {
  const { teams, providers } = groupSwitcherProviders([{ label: "", items: sampleAgents }], "Default", "Orchestrators");
  assert.equal(teams, null);
  assert.deepEqual(providers.map((p) => p.key), ["claude", "codex", "pi", "antigravity", "vibe"]);

  const agy = providers.find((p) => p.key === "antigravity");
  assert.equal(agy?.accounts.length, 3);
  assert.deepEqual(agy?.accounts.map((a) => a.accountLabel), ["Default", "kurobweb", "orbitmodems771"]);

  const codex = providers.find((p) => p.key === "codex");
  assert.equal(codex?.accounts.length, 2);
  assert.deepEqual(codex?.accounts.map((a) => a.accountLabel), ["Default", "idkravent"]);

  const vibe = providers.find((p) => p.key === "vibe");
  assert.equal(vibe?.accounts.length, 2);
  assert.deepEqual(vibe?.accounts.map((a) => a.accountLabel), ["Default", "kurob1993"]);
});

test("groups orchestrators separately and resolves active provider for any account", () => {
  const { teams, providers } = groupSwitcherProviders([
    { label: "Orchestrators", items: [{ value: "orchestrator:1", name: "Team A", team: true }, { value: "orchestrator:2", name: "Team B", team: true }] },
    { label: "Agents", items: sampleAgents },
  ]);
  assert.equal(teams?.accounts.length, 2);
  const all = [teams, ...providers];
  assert.equal(findProviderForValue(all, "agy-2")?.key, "antigravity");
  assert.equal(findProviderForValue(all, "orchestrator:2")?.key, "orchestrator");
});

test("groups custom commands with identical executable into one provider and formats account labels", () => {
  assert.deepEqual(providerIdentity({ name: "MyBot", command: "mybot --acp" }), { key: "cmd:mybot --acp", label: "MyBot" });
  assert.deepEqual(providerIdentity({ name: "MyBot (work)", command: "mybot --acp", account: "work" }), { key: "cmd:mybot --acp", label: "MyBot" });
  assert.equal(formatAccountLabel({ name: "Antigravity (kurobweb)" }, "Antigravity", "Default"), "kurobweb");
  assert.equal(formatAccountLabel({ name: "Antigravity Kerja", account: "kerja" }, "Antigravity", "Default"), "Antigravity Kerja");
});

test("builds All providers sections with live active models, deduplicated cached models, and search filtering", () => {
  const { providers } = groupSwitcherProviders([{ label: "", items: sampleAgents }]);
  const activeRows = [
    { value: "gemini-4", name: "Gemini 4 Neon", group: "", providers: [] },
    { value: "claude-opus-5", name: "Claude Opus 5.5", group: "", providers: [] },
  ];

  const all = buildAllProviderSections({
    allProviders: providers,
    activeValue: "agy-2",
    activeModelValue: "gemini-4",
    activeRows,
    activeDefaultModel: "gemini-4",
    query: "",
  });

  assert.equal(all.length, 5);
  const agySection = all.find((s) => s.provider.key === "antigravity");
  assert.equal(agySection?.active, true);
  assert.equal(agySection?.accounts.length, 3);
  assert.deepEqual(agySection?.models.map((m) => m.modelValue), ["gemini-4", "claude-opus-5"]);

  // Codex has 2 accounts both caching gpt-5 -> deduplicated to 1 model entry
  const codexSection = all.find((s) => s.provider.key === "codex");
  assert.equal(codexSection?.active, false);
  assert.equal(codexSection?.accounts.length, 2);
  assert.deepEqual(codexSection?.models.map((m) => m.modelValue), ["gpt-5"]);

  // Search across providers finds matching account name and matching models across providers
  const byAccount = buildAllProviderSections({
    allProviders: providers,
    activeValue: "agy-2",
    activeModelValue: "gemini-4",
    activeRows,
    activeDefaultModel: "gemini-4",
    query: "idkravent",
  });
  assert.deepEqual(byAccount.map((s) => s.provider.key), ["codex"]);
  assert.deepEqual(byAccount[0].accounts.map((a) => a.accountLabel), ["idkravent"]);

  const byModel = buildAllProviderSections({
    allProviders: providers,
    activeValue: "agy-2",
    activeModelValue: "gemini-4",
    activeRows,
    activeDefaultModel: "gemini-4",
    query: "opus",
  });
  assert.deepEqual(byModel.map((s) => s.provider.key), ["claude", "antigravity"]);
});

test("normalizeKnownModels keeps large Pi catalogs and always preserves the active pinned model", () => {
  const many = Array.from({ length: 180 }, (_, i) => ({
    id: i < 80 ? `google/model-${i}` : `kenari/model-${i}`,
    label: i < 80 ? `google/Model ${i}` : `kenari/Model ${i}`,
  }));
  const all = normalizeKnownModels(many, "kenari/model-179");
  assert.equal(all.length, 180);
  assert.equal(all.at(-1)?.id, "kenari/model-179");

  const capped = normalizeKnownModels(many, "kenari/model-179", 50);
  assert.equal(capped.length, 50);
  assert.ok(capped.some((m) => m.id === "kenari/model-179" && m.label === "kenari/Model 179"));
});

test("buildOfflineModelOption shows previously used thread model and cached models before reconnect", () => {
  const cached = [
    { id: "google/gemini-2.5-pro", label: "google/Gemini 2.5 Pro" },
    { id: "kenari/deepseek-v4-1-flash", label: "kenari/DeepSeek V4.1 Flash" },
  ];

  const fromThread = buildOfflineModelOption({
    name: "Model",
    threadModelId: "kenari/claude-opus-4-7",
    threadModelLabel: "kenari/Claude Opus 4.7",
    defaultModelId: "google/gemini-2.5-pro",
    knownModels: cached,
  });
  assert.equal(fromThread.currentValue, "kenari/claude-opus-4-7");
  assert.equal(fromThread.options[0].value, "kenari/claude-opus-4-7");
  assert.equal(fromThread.options[0].name, "kenari/Claude Opus 4.7");
  assert.equal(fromThread.options.length, 3);

  const fromDefault = buildOfflineModelOption({
    name: "Model",
    defaultModelId: "kenari/deepseek-v4-1-flash",
    knownModels: cached,
  });
  assert.equal(fromDefault.currentValue, "kenari/deepseek-v4-1-flash");
  assert.equal(fromDefault.options.length, 2);
});
