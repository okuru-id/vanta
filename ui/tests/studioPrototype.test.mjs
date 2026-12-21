import { test } from "node:test";
import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import {
  cloneLayers, copyLayers, copyPage, layer, layout, newPage, newProject, pasteLayers, remapFlow,
} from "../src/lib/studio.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (specifier === "./studio" && /\/lib\/studio(Prototype|Library)\.ts$/.test(context.parentURL)) {
      return next("./studio.ts", context);
    }
    return next(specifier, context);
  },
});
const { cleanFlow, connect, frameAt, follow, goBack, port, prototypeGraph, setLink, startPlayback } =
  await import("../src/lib/studioPrototype.ts");
const { restoreLayers } = await import("../src/lib/studioLibrary.ts");
hooks.deregister();

function fixture() {
  const screen = layer("frame", "Home", 0, 40);
  const button = layer("frame", "Button", 20, 40, screen.id);
  const text = layer("text", "Sign in", 20, 10, button.id);
  const details = layer("frame", "Profile", 580, 60);
  const menu = layer("frame", "Settings", 1100, 0);
  const layers = [screen, button, text, details, menu];
  const flow = { start: screen.id, links: {
    [button.id]: connect("navigate", details.id),
    [details.id]: connect("overlay", menu.id),
    [menu.id]: connect("close", ""),
  } };
  return { layers, screen, button, text, details, menu, flow };
}

test("outermost frames are screens, with independent links on child layers and locked instances", () => {
  const { layers, screen, button, text, flow } = fixture();
  const outside = layer("text", "Outside", 0, 0);
  const graph = prototypeGraph(layout([...layers, outside]));
  assert.equal(graph.start, screen.id);
  assert.equal(graph.screens.size, 3);
  assert.equal(graph.owners.get(button.id), screen.id);
  assert.equal(graph.owners.get(text.id), screen.id);
  assert(!graph.sources.has(outside.id));
  const instance = { ...button, locked: true, instance: { mainId: "main" } };
  const next = prototypeGraph(layout(layers.map(l => l === button ? instance : l)), flow);
  assert(next.links.has(button.id));
  assert(!next.sources.has(text.id));
  assert.equal(prototypeGraph([]).start, undefined);
});

test("hidden destinations are dormant, deleted destinations prune both directions without mutating undo", () => {
  const { layers, screen, button, details, flow } = fixture();
  const hidden = layout(layers.map(l => l === details ? { ...l, hidden: true } : l));
  assert.equal(cleanFlow(hidden, flow), flow);
  assert.equal(prototypeGraph(hidden, flow).links.size, 1);
  assert.equal(prototypeGraph(hidden, { ...flow, start: details.id }).start, screen.id);
  const removed = layout(layers.filter(l => l !== details));
  const pruned = cleanFlow(removed, flow);
  assert.equal(pruned.links[button.id], undefined);
  assert.equal(pruned.links[details.id], undefined);
  assert.equal(pruned.start, screen.id);
  assert.equal(cleanFlow([], flow), undefined);
  assert.equal(prototypeGraph(layout(layers), flow).links.size, 3);
});

test("self navigation, a target nested in a frame and cross-page references are discarded", () => {
  const { layers, screen, button, details, menu, flow } = fixture();
  const scene = layout(layers);
  const self = setLink(flow, button.id, connect("navigate", screen.id));
  assert(!cleanFlow(scene, self).links[button.id]);
  const invalid = setLink(flow, details.id, connect("overlay", button.id));
  assert(!cleanFlow(scene, invalid).links[details.id]);
  const { copies, remap } = cloneLayers(layers, [screen.id]);
  const copied = remapFlow(flow, remap, true);
  assert.equal(cleanFlow(layout(copies), copied), undefined);
  assert.equal(cleanFlow(layout([...layers, ...copies]), copied).links[remap.get(button.id)].target, details.id);
  assert(!copied.links[menu.id]);
  assert.equal(copied.start, undefined);
});

test("duplicate page and clipboard remap connections within copied subtrees, including after JSON reload", () => {
  const { layers, screen, details, flow } = fixture();
  const page = copyPage({ ...newPage("App", layers), flow }, "Copy");
  const persisted = JSON.parse(JSON.stringify(page));
  const [home, button, , profile, menu] = persisted.layers;
  assert.notEqual(home.id, screen.id);
  assert.equal(persisted.flow.start, home.id);
  assert.equal(persisted.flow.links[button.id].target, profile.id);
  assert.equal(persisted.flow.links[profile.id].target, menu.id);
  assert.equal(persisted.flow.links[menu.id].action, "close");
  const pasted = pasteLayers([], copyLayers(layers, [screen.id, details.id]));
  const local = cleanFlow(layout(pasted.layers), remapFlow(flow, pasted.remap, true));
  assert.deepEqual(Object.keys(local.links), [pasted.layers[1].id]);
  assert.equal(local.links[pasted.layers[1].id].target, pasted.ids[1]);
});

test("undo after moving a main component remaps the restored frame and inbound links", () => {
  const { layers, details, button, flow } = fixture();
  details.component = { family: "profile", variant: "Default" };
  const project = newProject("File", "Source", []);
  const source = project.files[0].pages[0];
  project.files[0].pages.push(newPage("Target", [details]));
  const restored = restoreLayers(project, source.id, layers, [details.id], { ...flow, start: details.id });
  const copy = restored.selection[0];
  assert.notEqual(copy, details.id);
  assert.equal(restored.flow.start, copy);
  assert.equal(restored.flow.links[button.id].target, copy);
  assert.equal(restored.flow.links[copy].action, "overlay");
});

test("hit testing uses rotated frame bounds and the frontmost valid destination", () => {
  const { screen, details } = fixture();
  const rotated = { ...details, width: 120, height: 20, rotation: 90 };
  const graph = prototypeGraph(layout([screen, rotated]));
  assert.equal(frameAt(graph, screen.id, { x: 640, y: 118 }).id, rotated.id);
  assert.equal(frameAt(graph, screen.id, { x: 588, y: 70 }), undefined);
  assert.equal(frameAt(graph, screen.id, { x: 20, y: 90 }), undefined);
  assert.deepEqual(port(rotated), { x: 640, y: 130 });
  const top = { ...rotated, id: "front" };
  assert.equal(frameAt(prototypeGraph(layout([screen, rotated, top])), screen.id, { x: 640, y: 70 }).id, top.id);
});

test("navigation, reverse motion and overlay dismissal preserve the previous screen", () => {
  const home = startPlayback("home");
  const next = follow(home, { ...connect("navigate", "profile"), transition: "left", duration: 450 });
  const modal = follow(next, { ...connect("overlay", "menu"), transition: "up", position: "bottom" });
  assert.equal(modal.screen, "profile");
  assert.equal(modal.overlay.target, "menu");
  assert.equal(modal.history.length, 1);
  assert.equal(goBack(modal).motion.transition, "down");
  assert.equal(follow(modal, connect("close", "")).overlay, undefined);
  assert.equal(follow(modal, connect("back", "")).screen, "profile");
  assert.equal(goBack(next).screen, "home");
  assert.deepEqual(goBack(next).motion, { transition: "right", duration: 450 });
  assert.equal(goBack(home), home);
  assert.equal(follow(home, connect("close", "")), home);
  assert.equal(home.history.length, 0);
});

test("navigation from an overlay dismisses it and back returns to the underlying screen", () => {
  const modal = follow(startPlayback("home"), connect("overlay", "menu"));
  const next = follow(modal, connect("navigate", "settings"));
  assert(!next.overlay);
  assert.equal(next.screen, "settings");
  assert.equal(goBack(next).screen, "home");
  assert.equal(follow(modal, connect("navigate", "home")).history.length, 0);
  const updated = connect("overlay", "new", { ...modal.overlay, position: "top", duration: 900 });
  assert.equal(updated.position, "top");
  assert.equal(updated.duration, 900);
  assert(!("target" in connect("back", "", updated)));
});
