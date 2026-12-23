import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { layer } from "../src/lib/studio.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (/\/lib\/studio(Agent|Library|Export)\.ts$/.test(context.parentURL) && ["./studio", "./studioLibrary", "./studioExport", "./studioStyle"].includes(specifier)) {
      return next(specifier + ".ts", context);
    }
    return next(specifier, context);
  },
});
const { createStudioTools } = await import("../src/lib/studioAgent.ts");
hooks.deregister();

function setup(importImages) {
  const tools = createStudioTools();
  const request = { project: "p", fileId: "f", pageId: "pg", file: "Design", page: "Page 1", selection: [], requestId: "r1" };
  const view = {
    target: request, layers: [], mains: [], styles: [], fonts: [],
    fontFamily: () => undefined,
    screenshot: async () => "",
    importImages,
  };
  return { tools, request, view };
}

test("studio_image inserts at the read revision and spends it", async () => {
  const item = layer("rectangle", "Photo", 0, 0);
  const inserted = { layers: [item], selected: [item.id] };
  let received;
  const { tools, request, view } = setup(async input => { received = input; return inserted; });
  const commits = [];
  const commit = (layers, selected) => { commits.push({ layers, selected }); };
  const { revision } = await tools(view, request, "studio_read", { requestId: "r1" });
  const result = await tools(view, request, "studio_image", { revision, path: "/tmp/photo.png" }, commit);
  assert.deepEqual(received, { path: "/tmp/photo.png", data: undefined, mimeType: undefined, name: undefined });
  assert.deepEqual(result, { inserted: 1, layerIds: [item.id], revision: undefined });
  assert.deepEqual(commits, [inserted]);
  assert.throws(() => tools(view, request, "studio_image", { revision, path: "/tmp/photo.png" }, commit), /studio_read/);
});

test("studio_image validates its source and revision", async () => {
  const { tools, request, view } = setup(async () => ({ layers: [], selected: [] }));
  const commit = () => assert.fail("must not commit");
  const { revision } = await tools(view, request, "studio_read", { requestId: "r1" });
  assert.throws(() => tools(view, request, "studio_image", { revision, path: "/a.png", data: "AA==", mimeType: "image/png" }, commit), /not both/);
  assert.throws(() => tools(view, request, "studio_image", { revision, data: "AA==" }, commit), /mimeType/);
  assert.throws(() => tools(view, request, "studio_image", { revision }, commit), /not both/);
  assert.throws(() => tools(view, request, "studio_image", { path: "/a.png" }, commit), /Missing studio_image/);
  assert.throws(() => tools(view, request, "studio_image", { revision, path: "/a.png", extra: 1 }, commit), /Unknown field/);
  assert.throws(() => tools(view, request, "studio_image", { revision: "stale", path: "/a.png" }, commit), /Design changed/);
});

test("studio_image keeps the revision when the import fails", async () => {
  let fail = true;
  const item = layer("rectangle", "Photo", 0, 0);
  const { tools, request, view } = setup(async () => {
    if (fail) throw new Error("invalid");
    return { layers: [item], selected: [item.id] };
  });
  const commits = [];
  const commit = (layers, selected) => commits.push({ layers, selected });
  const { revision } = await tools(view, request, "studio_read", { requestId: "r1" });
  await assert.rejects(tools(view, request, "studio_image", { revision, path: "/a.png" }, commit), /invalid/);
  assert.equal(commits.length, 0);
  fail = false;
  const result = await tools(view, request, "studio_image", { revision, data: "AA==", mimeType: "image/png", name: "Pixel" }, commit);
  assert.equal(result.inserted, 1);
  assert.equal(commits.length, 1);
});

test("studio_image rejects a stale revision before reading any image", () => {
  let called = false;
  const { tools, request, view } = setup(async () => { called = true; return { layers: [], selected: [] }; });
  assert.throws(() => tools(view, request, "studio_image", { revision: "stale", path: "/a.png" }, () => {}), /Design changed/);
  assert.equal(called, false);
});
