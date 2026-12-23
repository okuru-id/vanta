import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { layer } from "../src/lib/studio.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    return next(context.parentURL?.endsWith("/studioSvg.ts") && specifier.startsWith("./") ? specifier + ".ts" : specifier, context);
  },
});
const { exportSvg } = await import("../src/lib/studioSvg.ts");
hooks.deregister();

const svgData = text => "data:image/svg+xml;base64," + Buffer.from(text).toString("base64");
const lucide = svgData('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" class="x"><path d="M5 12h14"/></svg>');
const icon = { assetId: "i", name: "Minus", format: "lucide", width: 24, height: 24, mode: "fit" };
const area = { x: 0, y: 0, width: 390, height: 844 };
const run = (layers, ids = [layers[0].id], options = {}) => exportSvg(layers, ids, area,
  { family: () => "'Inter Variable', sans-serif", source: () => lucide, runs: item => [{ text: item.text, x: 0, y: 20 }], ...options });

test("SVG contains only visible selected layers at world positions", () => {
  const root = layer("frame", "Root", 100, 50);
  const child = { ...layer("star", "Star", 10, 20, root.id), rotation: 30 };
  const hidden = { ...layer("rectangle", "Hidden", 0, 0, root.id), hidden: true };
  const svg = run([root, child, hidden, layer("ellipse", "Other", 0, 0)]);
  assert.match(svg, /^<svg [^>]*viewBox="0 0 390 844"/);
  assert.match(svg, /translate\(110 70\) rotate\(30 60 57\)/);
  assert.match(svg, /<polygon points="60,0 /);
  assert.doesNotMatch(svg, /Hidden|Other|foreignObject/);
});

test("SVG escapes text and names, and drops characters XML forbids", () => {
  const svg = run([{ ...layer("text", 'A"<b>', 0, 0), text: "a < b & c\u0001" }]);
  assert.match(svg, /data-name="A&quot;&lt;b&gt;"/);
  assert.match(svg, />a &lt; b &amp; c<\/tspan>/);
});

test("solid icons are inline vectors and gradient icons use a vector mask", () => {
  const item = { ...layer("rectangle", "Icon", 0, 0), width: 48, height: 48, radius: 0, fill: "#112233", image: icon };
  const solid = run([item]);
  assert.match(solid, /<svg x="0" y="0" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="#112233"><path/);
  assert.doesNotMatch(solid, /<image|currentColor|<mask/);
  const gradient = run([{ ...item, gradient: { type: "linear", angle: 90, end: "#445566" } }]);
  assert.match(gradient, /<mask [\s\S]*stroke="#ffffff"/);
  assert.match(gradient, /x1="0" y1="24" x2="48" y2="24"/);
});

test("cropped images are embedded and missing assets stop the export", () => {
  const png = "data:image/png;base64,AAAA";
  const item = { ...layer("rectangle", "Photo", 0, 0), width: 100, height: 100,
    image: { assetId: "p", name: "p", format: "png", width: 200, height: 100, mode: "crop", crop: { zoom: 200, x: 25, y: 100 } } };
  const svg = run([item], undefined, { source: () => png });
  assert.match(svg, /<image x="-75" y="-100" width="400" height="200" preserveAspectRatio="none" xlink:href="data:image\/png;base64,AAAA"/);
  assert.match(svg, /clip-path="url\(#v1\)"/);
  assert.throws(() => run([item], undefined, { source: () => undefined }), /missing/);
});
