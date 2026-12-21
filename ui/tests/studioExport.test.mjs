import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { compileScript, compileTemplate, parse } from "vue/compiler-sfc";
import { defaultLayout, layer, reflow } from "../src/lib/studio.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (context.parentURL?.endsWith("/studioExport.ts") && ["./studio", "./studioStyle"].includes(specifier)) {
      return next(specifier + ".ts", context);
    }
    return next(specifier, context);
  },
});
const { exportStudio } = await import("../src/lib/studioExport.ts");
hooks.deregister();

function compileVue({ code, filename }) {
  const { descriptor, errors } = parse(code, { filename });
  assert.deepEqual(errors, []);
  const id = "studio";
  const bindings = descriptor.scriptSetup && compileScript(descriptor, { id }).bindings;
  const result = compileTemplate({ source: descriptor.template.content, id, filename, compilerOptions: { bindingMetadata: bindings } });
  assert.deepEqual(result.errors, []);
  return result.code;
}

test("Vue exports compile with shadcn-vue buttons and badges in a nested Auto Layout", () => {
  const card = { ...layer("frame", "Call to action", 450, 390), autoLayout: defaultLayout("y") };
  const button = { ...layer("frame", "Tombol / Primary", 0, 0, card.id), widthMode: "fill",
    autoLayout: { ...defaultLayout("x"), align: "center", justify: "space-between", wrap: true } };
  const text = { ...layer("text", "Label", 0, 0, button.id), text: "Continue", widthMode: "hug" };
  const badge = layer("group", "Badge", 0, 0, button.id);
  const count = layer("text", "3", 0, 0, badge.id);
  const layers = reflow([card, button, text, badge, count]);
  const result = exportStudio(layers, card.id, "vue");
  compileVue(result);
  assert.equal(result.filename, "StudioCallToAction.vue");
  assert.match(result.code, /import { Button } from "@\/components\/ui\/button"/);
  assert.match(result.code, /import { Badge } from "@\/components\/ui\/badge"/);
  assert.match(result.code, /flex-row items-center content-center justify-between flex-wrap/);
  assert.match(result.code, /width: 100%/);
  assert.match(result.code, /width: max-content/);
  assert.doesNotMatch(result.code, /left: 450px|top: 390px/);
  const html = exportStudio(layers, card.id, "html");
  assert.match(html.code, /display: flex/);
  assert.match(html.code, /flex-direction: column/);
  assert.match(html.code, /flex-wrap: wrap/);
  assert.doesNotMatch(html.code, /<Button|<Badge|class=|<script/);
});

test("nested export uses local positions, visible descendants, rotation, gradients, outlines and shadows", () => {
  const root = layer("frame", "Outer", 90, 20);
  const inner = { ...layer("frame", "Inner", 120, 144, root.id), rotation: 10 };
  const oval = { ...layer("ellipse", "Oval", 18, 44, inner.id), gradient: { type: "linear", angle: 45, end: "#ff00ff" },
    stroke: { width: 3, color: "#000000", style: "dashed" }, shadow: { x: 1, y: 2, blur: 3, opacity: 100, color: "#111111" } };
  const hidden = { ...layer("group", "Secret", 0, 0, inner.id), hidden: true };
  const label = layer("text", "Invisible", 0, 0, hidden.id);
  const layers = [root, inner, oval, hidden, label];
  const before = structuredClone(layers);
  for (const format of ["vue", "html"]) {
    const result = exportStudio(layers, inner.id, format);
    assert.match(result.code, /left: 18px; top: 44px/);
    assert.match(result.code, /border-radius: 50%/);
    assert.match(result.code, /rotate\(10deg\)/);
    assert.match(result.code, /linear-gradient\(45deg/);
    assert.match(result.code, /outline: 3px dashed #000000/);
    assert.match(result.code, /box-shadow: 1px 2px 3px #111111/);
    assert.doesNotMatch(result.code, /Outer|Invisible|Secret|left: 120px/);
    assert.throws(() => exportStudio(layers, label.id, format), /visible/);
  }
  assert.deepEqual(layers, before);
});

test("name and text stay literal even with Vue expressions, HTML, apostrophes and newlines", () => {
  const text = { ...layer("text", '../" @click="run()" </title><script>', 0, 0),
    text: '{{ danger() }}\n   "Hello" & </template><script>\'test\'</script>', underline: true };
  const vue = exportStudio([text], text.id, "vue", () => "'DM Sans Variable', system-ui");
  assert.match(vue.filename, /^Studio\w+\.vue$/);
  const render = compileVue(vue);
  assert.doesNotMatch(render, /_ctx\.danger|onClick/);
  assert.match(render, /danger\(\)/);
  assert.doesNotMatch(vue.code, /<script>/);
  const html = exportStudio([text], text.id, "html");
  assert.doesNotMatch(html.code, /<script>|@click="/);
  assert.match(html.code, /&lt;script&gt;/);
  assert.match(html.code, /text-decoration: underline/);
  assert.throws(() => exportStudio([{ ...text, fill: "url(https://example.org)" }], text.id, "html"), /Invalid/);
});

test("local code embeds validated assets, agent code only references them by ID", () => {
  const photo = { ...layer("frame", "Card", 0, 0), image: {
    assetId: "card-1", name: "private.png", format: "png", width: 100, height: 80, mode: "cover",
  } };
  const icon = { ...layer("rectangle", "Mark", 30, 30, photo.id), image: {
    assetId: "icon-2", name: "Star.svg", format: "lucide", width: 24, height: 24, mode: "fit",
  } };
  const layers = [photo, icon];
  const source = img => img.format === "png" ? "data:image/png;base64,AAAA" : "data:image/svg+xml;base64,PHN2Zy8+";
  for (const format of ["vue", "html"]) {
    const local = exportStudio(layers, photo.id, format, undefined, source);
    assert.ok(local.code.includes(source(photo.image)));
    assert.ok(local.code.includes(source(icon.image)));
    if (format === "vue") assert.match(compileVue(local), /base64,PHN2Zy8\+/);
    const agent = exportStudio(layers, photo.id, format).code;
    assert.match(agent, /background: url\(&quot;\.\/assets\/card-1\.png/);
    assert.match(agent, /mask: url\(&quot;\.\/assets\/icon-2\.svg/);
    assert.doesNotMatch(agent, /base64|private\.png/);
    for (const invalid of [undefined, "https://example.org/test", "data:image/png;base64,AAAA)"]) {
      assert.throws(() => exportStudio(layers, photo.id, format, undefined, () => invalid), /Invalid/);
    }
  }
});

test("polygon exports preserve the fill, outline and shadow at any aspect ratio", () => {
  const star = { ...layer("star", "Star", 0, 0), width: 190,
    stroke: { width: 3, style: "dashed", color: "#123456" },
    shadow: { x: 1, y: 2, blur: 8, opacity: 100, color: "#000000" } };
  for (const format of ["vue", "html"]) {
    const { code } = exportStudio([star], star.id, format);
    assert.match(code, /clip-path: polygon\(50% 0%, 64% 35%/);
    assert.match(code, /stroke-dasharray="12 6"/);
    assert.match(code, /filter: drop-shadow/);
    assert.match(code, /preserveAspectRatio="none"/);
    if (format === "vue") assert.deepEqual(compileTemplate({ source: parse(code).descriptor.template.content, filename: "Star.vue", id: "star" }).errors, []);
  }
});

test("long arrows use matching compact heads for the fill and SVG outline", () => {
  for (const kind of ["arrow", "doubleArrow"]) {
    const item = { ...layer(kind, "Arrow", 0, 0), width: 1200, height: 12,
      stroke: { width: 1, style: "solid", color: "#000000" } };
    for (const format of ["html", "vue"]) {
      const { code } = exportStudio([item], item.id, format);
      assert.match(code, /99\.45% 12%/);
      assert.match(code, /99\.45,12/);
    }
  }
});
