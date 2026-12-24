// Emoji digambar dari satu set ikon (Fluent Emoji), bukan font sistem, supaya sama di semua OS.
// `?raw` menjaga TypeScript tidak memeriksa JSON 8 MB; berkasnya baru dimuat saat menu Video dibuka.
import { svg, type Gambar } from "./gambar.js";
import type { Naskah } from "./skema.js";

type IconSet = { icons: Record<string, { body: string; width?: number; height?: number }>; aliases?: Record<string, { parent: string }>; width?: number; height?: number };
let data: Promise<[IconSet, Record<string, string>]> | undefined;
const cache = new Map<string, HTMLImageElement>();

export async function loadIcons(list: string[]) {
  data ??= Promise.all([import("@iconify-json/fluent-emoji-flat/icons.json?raw"), import("@iconify-json/fluent-emoji-flat/chars.json?raw")])
    .then(([icons, chars]) => [JSON.parse(icons.default), JSON.parse(chars.default)]);
  const [set, chars] = await data;
  await Promise.all(list.filter(emoji => !cache.has(emoji)).map(async emoji => {
    const codes = [...emoji.replace(/\d*[AB]$/, "")].map(c => c.codePointAt(0)!.toString(16)), plain = codes.filter(c => c !== "fe0f");
    const name = chars[codes.join("-")] || chars[plain.join("-")] || chars[plain[0]] || "sparkles";
    const icon = set.icons[name] || set.icons[set.aliases?.[name]?.parent ?? ""] || set.icons.sparkles;
    const image = new Image();
    image.src = "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="768" height="768" viewBox="0 0 ${icon.width || set.width || 16} ${icon.height || set.height || 16}">${icon.body}</svg>`);
    await image.decode();
    cache.set(emoji, image);
  }));
  return cache;
}

let drawn = new Map<string, HTMLCanvasElement>();
/** SVG dilukis sekali ke kanvas: menggambar ulang vektor di setiap bingkai terlalu berat. Lebar latar tegak dipotong sampai batas geser kamera. */
async function raster(body: string, scene: boolean, quality: number, wide: boolean) {
  const image = new Image();
  image.src = "data:image/svg+xml," + encodeURIComponent(svg(body, scene, quality));
  await image.decode();
  const canvas = document.createElement("canvas");
  canvas.height = image.naturalHeight;
  canvas.width = scene && !wide ? Math.round(canvas.height * 1720 / 1920) : image.naturalWidth;
  canvas.getContext("2d")!.drawImage(image, (canvas.width - image.naturalWidth) / 2, 0);
  return canvas;
}
/** Semua gambar yang dipakai pelukis: ilustrasi AI bila ada, selain itu emoji. `quality` = piksel per satuan latar. */
export async function loadPictures(script: Naskah, names: string[], art: Gambar, wide: boolean, quality = .6) {
  const icons = await loadIcons(names), pictures = new Map<string, HTMLImageElement | HTMLCanvasElement>(names.map(name => [name, icons.get(name)!]));
  const wanted: [name: string, body: string, scene: boolean][] = names.filter(name => art.benda[name]).map(name => [name, art.benda[name], false]);
  script.adegan.forEach((_, i) => { const scene = art.latar[i]; if (scene && typeof scene === "object") wanted.push([`latar:${i}:jauh`, scene.jauh, true], [`latar:${i}:dekat`, scene.dekat, true]); });
  const used = new Map<string, HTMLCanvasElement>();
  await Promise.all(wanted.map(async ([name, body, scene]) => {
    const key = `${scene && wide}:${quality}:${body}`;
    // Gambar yang gagal dibuka memakai emoji atau latar bawaan.
    try { const canvas = drawn.get(key) ?? await raster(body, scene, scene ? quality : 1.8, wide); used.set(key, canvas); pictures.set(name, canvas); } catch { /* cadangan */ }
  }));
  // Pratinjau hanya menyimpan yang sedang dipakai; ukuran penuh untuk render tidak disimpan.
  if (quality === .6) drawn = used;
  return pictures;
}
