import assert from "node:assert/strict";
import test from "node:test";
import {
  browserScreenshots, inlineImages, delegationInstructions, fallbackPrefix, profileFallback, profileRequest,
  studioInstructions, taskInstructions, teamContext, teamPrefix,
} from "../src/lib/agentPrompt.ts";

test("ordinary chat has a bounded prefix and a single parent ID", () => {
  const delegation = delegationInstructions(false);
  const steps = taskInstructions(1722);
  assert.ok(delegation.length + steps.length <= 400);
  assert.ok(steps.length <= 185);
  assert.equal(steps.split("1722").length, 2);
  assert.match(delegation, /orchestrator_profiles/);
  assert.ok(delegation.includes(profileRequest));
});

test("fallback exposes only current profile IDs and names", () => {
  const profiles = Array.from({ length: 100 }, (_, i) => ({
    id: String(i), name: `Person "${i}"\n`, command: "private", cwd: "private", bypass: true,
  }));
  const fallback = profileFallback(profiles);
  assert.ok(fallback.startsWith(fallbackPrefix));
  assert.deepEqual(JSON.parse(fallback.slice(fallbackPrefix.length)), profiles.map(({ id, name }) => ({ id, name })));
});

test("team context tracks visible roles and dependencies without local settings", () => {
  const profiles = [{ id: "a", name: "A" }, { id: "b", name: "B" }];
  const team = {
    coordinatorId: "lead", coordinatorBrief: "Coordinate", workerBriefs: { a: "Check", removed: "private" },
    workflow: { lead: { role: "Lead" }, b: { dependsOn: ["a"], role: "Builder", modelId: "private" } },
  };
  const first = teamContext(team, profiles);
  assert.deepEqual(JSON.parse(first.slice(teamPrefix.length)), {
    role: "Lead", coordinatorBrief: "Coordinate",
    workers: [{ ...profiles[0], roleBrief: "Check" }, { ...profiles[1], role: "Builder", dependsOn: ["a"] }],
  });
  team.workflow.b.permission = "deny";
  assert.equal(teamContext(team, profiles), first);
  team.workflow.b.dependsOn = [];
  assert.notEqual(teamContext(team, profiles), first);
});

test("studio prompt binds a single-turn requestId to studio_read and studio_apply", () => {
  const prompt = studioInstructions("req-42");
  assert.match(prompt, /studio_read with requestId "req-42"/);
  assert.match(prompt, /studio_apply/);
  assert.ok(prompt.endsWith("\n\n"));
});

test("visual reviews ask for an actual image and keep changes off limits", () => {
  const prompt = studioInstructions("req", "review");
  assert.match(prompt, /studio_screenshot/);
  assert.match(prompt, /Do not use studio_apply, edit files/);
  assert.doesNotMatch(prompt, /inspect or edit project files/);
});

test("Studio chat supports project and mixed tasks without requiring canvas access for code", () => {
  const prompt = studioInstructions("req");
  assert.match(prompt, /project work, canvas work, or both/);
  assert.match(prompt, /inspect or edit project files/);
  assert.match(prompt, /Skip Studio tools/);
  assert.match(prompt, /design-only requests, leave project files unchanged/);
  assert.doesNotMatch(prompt, /Do not edit project files/);
});

test("implementation instructions are explicit and limited to the submitted design", () => {
  for (const format of ["html", "vue"]) {
    const prompt = studioInstructions("req", format);
    assert.ok(prompt.includes(`format "${format}"`));
    assert.match(prompt, /studio_export/);
    assert.match(prompt, /Do not change the canvas/);
  }
});

test("only Draw screenshots accompany quotes on image-capable agents", () => {
  const region = "data:image/png;base64,YQ==";
  const draw = "data:image/jpeg;base64,Yg==";
  const { shots, drawings } = browserScreenshots([
    { kind: "region", image: region }, { kind: "draw", image: draw }, { kind: "draw" },
  ], region.length);
  assert.deepEqual(shots, [region, "", ""]);
  assert.deepEqual(drawings, [draw]);
  assert.deepEqual(inlineImages(false, [region], drawings), []);
  assert.deepEqual(inlineImages(true, [region, undefined], drawings), [
    { mimeType: "image/png", data: "YQ==" },
    { mimeType: "image/jpeg", data: "Yg==" },
  ]);
  assert.deepEqual(inlineImages(true, [], ["data:image/svg+xml;base64,YQ==", "data:image/png;base64,", ""]), []);
});
