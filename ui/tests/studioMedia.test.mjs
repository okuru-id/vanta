import assert from "node:assert/strict";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { cloneLayers, layer, layout } from "../src/lib/studio.ts";
import { imagePosition, imageSize, layerStyle } from "../src/lib/studioStyle.ts";

const hooks = registerHooks({
  resolve(specifier, context, next) {
    if (context.parentURL?.endsWith("/studioMedia.ts") && specifier === "./studio") return next("./studio.ts", context);
    return next(specifier, context);
  },
});
const { imageFormat, imageLimit, mediaContainer, placeImages, projectImages, readImage, replaceImage } =
  await import("../src/lib/studioMedia.ts");
hooks.deregister();

const photo = { name: "cover.jpg", width: 400, height: 200, mode: "cover", format: "jpeg", assetId: "photo" };
const icon = { name: "House.svg", width: 24, height: 24, mode: "fit", format: "lucide", assetId: "house" };

test("inspect image signatures and reject invalid or oversized inputs before decoding", async () => {
  assert.equal(imageFormat(Buffer.from("89504e470d0a1a0a", "hex")), "png");
  assert.equal(imageFormat(Buffer.from("ffd8ff", "hex")), "jpeg");
  assert.equal(imageFormat(Buffer.from("RIFF1234WEBP")), "webp");
  assert.equal(imageFormat(Buffer.from("\ufeff  <svg/>")), "svg");
  assert.equal(imageFormat(Buffer.from("RIFF1234WAVE")), undefined);
  await assert.rejects(readImage(new File(["wrong"], "fake.png", { type: "image/png" })), /invalid/);
  await assert.rejects(readImage({ size: imageLimit + 1 }), /too_large/);
});

test("drops choose the deepest visible editable frame and use its local coordinates", () => {
  const outer = { ...layer("frame", "A", 50, 80), width: 500, height: 500 };
  const inner = { ...layer("frame", "B", 100, 100, outer.id), width: 200, height: 100, rotation: 90 };
  const point = { x: 250, y: 270 };
  const { parent, center } = mediaContainer(layout([outer, inner]), point);
  assert.equal(parent.id, inner.id);
  assert.deepEqual(center, { x: 140, y: 50 });
  for (const flag of [{ hidden: true }, { locked: true }, { instance: { mainId: "x" } }]) {
    assert.equal(mediaContainer(layout([outer, { ...inner, ...flag }]), point).parent.id, outer.id);
  }
  assert.equal(mediaContainer(layout([outer]), { x: -10, y: 0 }).parent, undefined);
});

test("an imported row fits inside its frame, keeps aspect ratios and shares the asset across copies", () => {
  const frame = { ...layer("frame", "A", 50, 80), width: 412, height: 100 };
  const [a, b] = placeImages([photo, photo], { x: 206, y: 50 }, frame);
  assert.deepEqual([a.name, a.parent, a.x, a.y, a.width, a.height, b.x], ["cover", frame.id, 0, 0, 200, 100, 212]);
  a.image = { ...photo, mode: "crop", crop: { x: 60, y: 40, zoom: 150 } };
  const { copies } = cloneLayers([a], [a.id]);
  copies[0].image.crop.x = 10;
  assert.equal(a.image.crop.x, 60);
  assert.equal(projectImages([{ pages: [{ layers: [a, b] }, { layers: copies }] }]).size, 1);
});

test("Fit, Cover and Crop keep the same crop focal point after resize", () => {
  const box = { width: 100, height: 100 };
  assert.deepEqual(imageSize(box, { ...photo, mode: "fit" }), { width: 100, height: 50 });
  assert.deepEqual(imageSize(box, photo), { width: 200, height: 100 });
  const cropped = { ...photo, mode: "crop", crop: { x: 10, y: 75, zoom: 150 } };
  assert.equal(imagePosition(box, cropped), "10% 75% / 300% 150%");
  assert.equal(imagePosition({ width: 300, height: 300 }, cropped), imagePosition(box, cropped));
});

test("Lucide uses fill as ink and replacing an icon preserves custom and component names", () => {
  const [item] = placeImages([icon], { x: 50, y: 50 }, undefined, "#aa3456");
  const css = layerStyle(item, undefined, "house.svg");
  assert.equal(css.background, "#aa3456");
  assert.equal(css.mask, 'url("house.svg") center / contain no-repeat');
  const next = { ...icon, name: "Star.svg", assetId: "star" };
  assert.deepEqual(replaceImage(item, next), { image: next, name: "Star" });
  for (const change of [{ name: "Home" }, { component: { family: "A" } }, { instance: { mainId: "B" } }]) {
    assert.deepEqual(replaceImage({ ...item, ...change }, next), { image: next });
  }
});
