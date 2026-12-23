import { center, layer, rotate, type Layer, type Point, type SceneItem, type StudioImage } from "./studio";

export const imageTypes = "image/png,image/jpeg,image/webp,image/svg+xml,.png,.jpg,.jpeg,.webp,.svg";
export const imageLimit = 10 * 1024 * 1024;
export const imageBatchLimit = 16;
export interface ImportedImage { image: StudioImage; source: string }

export function imageFormat(bytes: Uint8Array): Exclude<StudioImage["format"], "lucide"> | undefined {
  if (bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return "jpeg";
  const head = String.fromCharCode(...bytes.subarray(0, 12));
  if (head.startsWith("\x89PNG\r\n\x1a\n")) return "png";
  if (head.startsWith("RIFF") && head.slice(8) === "WEBP") return "webp";
  if (new TextDecoder().decode(bytes.subarray(0, 256)).trimStart().startsWith("<")) return "svg";
}

// Keep SVG as a scalable, self-contained image. Never mount imported markup in the app DOM.
function svgImage(text: string) {
  if (/<!ENTITY/i.test(text)) throw new Error("invalid");
  const doc = new DOMParser().parseFromString(text, "image/svg+xml");
  const root = doc.documentElement;
  if (root.localName !== "svg" || doc.querySelector("parsererror")) throw new Error("invalid");
  const namespace = "http://www.w3.org/2000/svg";
  if (!root.namespaceURI) root.setAttribute("xmlns", namespace);
  else if (root.namespaceURI !== namespace) throw new Error("invalid");
  const external = /@import|\\|url\(\s*(?!["']?#)/i;
  for (const el of [root, ...root.querySelectorAll("*")]) {
    if (el.namespaceURI !== root.namespaceURI ||
        /^(script|foreignobject|animate.*|set|discard|iframe|audio|video|metadata)$/i.test(el.localName) ||
        (el.localName === "style" && external.test(el.textContent ?? ""))) {
      el.remove();
      continue;
    }
    for (const attr of [...el.attributes]) {
      if (/^on|^base$/i.test(attr.localName) || external.test(attr.value) ||
          (/^(href|src)$/i.test(attr.localName) && !attr.value.startsWith("#"))) el.removeAttributeNode(attr);
    }
  }
  // A viewBox-only logo otherwise gets a different default viewport in each WebView.
  const box = root.getAttribute("viewBox")?.trim().split(/[\s,]+/).map(Number);
  if (box?.length === 4 && box.every(Number.isFinite) && box[2] > 0 && box[3] > 0) {
    const size = (key: string) => {
      const v = root.getAttribute(key);
      return v && /^\d*\.?\d+(px)?$/.test(v) ? parseFloat(v) : 0;
    };
    const width = size("width"), height = size("height");
    root.setAttribute("width", String(width || (height ? height * box[2] / box[3] : box[2])));
    root.setAttribute("height", String(height || (width ? width * box[3] / box[2] : box[3])));
  }
  return new XMLSerializer().serializeToString(root);
}

function dataUrl(blob: Blob) {
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = reader.onabort = () => reject(new Error("invalid"));
    reader.readAsDataURL(blob);
  });
}

// The app's CSP blocks fetch() on data URLs.
export function dataFile(url: string, name: string) {
  const [, type, data] = /^data:([^;,]+);base64,(.+)$/s.exec(url) ?? [];
  if (!data) throw new Error("invalid");
  return new File([decodeBase64(data)], name, { type });
}
export function decodeBase64(data: string) {
  const bin = atob(data);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return bytes;
}

export async function readImage(file: File, icon = false): Promise<ImportedImage> {
  if (file.size > imageLimit) throw new Error("too_large");
  const format = imageFormat(new Uint8Array(await file.slice(0, 256).arrayBuffer()));
  if (!format || (icon && format !== "svg")) throw new Error("invalid");
  const blob = format === "svg" ? new Blob([svgImage(await file.text())], { type: "image/svg+xml" })
    : file.slice(0, file.size, "image/" + format);
  const source = await dataUrl(blob);
  const img = new Image();
  await new Promise<void>((resolve, reject) => {
    img.onload = () => resolve();
    img.onerror = () => reject(new Error("invalid"));
    img.src = source;
  });
  const { naturalWidth: width, naturalHeight: height } = img;
  if (!width || !height) throw new Error("invalid");
  if (width * height > 40_000_000 || Math.max(width, height) > 16384) throw new Error("dimensions");
  await img.decode();
  return { source, image: {
    assetId: crypto.randomUUID(), name: file.name || "Image", format: icon ? "lucide" : format, width, height,
    mode: icon || format === "svg" ? "fit" : "cover",
  } };
}

export function projectImages(files: { pages: { layers: Layer[] }[] }[]) {
  const byId = new Map<string, StudioImage>();
  for (const file of files) for (const page of file.pages) for (const item of page.layers) {
    if (item.image) byId.set(item.image.assetId, item.image);
  }
  return byId;
}

export function mediaContainer(scene: SceneItem[], point: Point) {
  for (let i = scene.length - 1; i >= 0; i--) {
    const item = scene[i];
    if (item.blocked || item.concealed || item.instanceRoot || item.instance || !(item.kind === "frame" || item.autoLayout)) continue;
    const c = center(item);
    const delta = rotate({ x: point.x - c.x, y: point.y - c.y }, -(item.rotation ?? 0));
    if (Math.abs(delta.x) <= item.width / 2 && Math.abs(delta.y) <= item.height / 2) {
      return { parent: item, center: { x: item.width / 2 + delta.x, y: item.height / 2 + delta.y } };
    }
  }
  return { center: point, parent: undefined };
}

function imageName(image: StudioImage) {
  return image.name.replace(/\.(png|jpe?g|webp|svg)$/i, "") || image.name;
}

// Keep a custom label (or a component family's name) when swapping icons.
export function replaceImage(item: Layer, image: StudioImage): Partial<Layer> {
  if (image.format === "lucide" && item.image?.format === "lucide" && !item.component && !item.instance &&
      item.name === imageName(item.image)) return { image, name: imageName(image) };
  return { image };
}

// Import a batch in one edit, respecting the selected frame's local coordinates.
export function placeImages(images: StudioImage[], mid: Point, parent?: Layer, ink = "#1e293b") {
  const gap = 12;
  const columns = Math.ceil(Math.sqrt(images.length)), rows = Math.ceil(images.length / columns);
  const maxWidth = Math.max(...images.map(image => image.width));
  const maxHeight = Math.max(...images.map(image => image.height));
  const scale = parent ? Math.min(1, Math.max(1, parent.width - gap * (columns - 1)) / columns / maxWidth,
    Math.max(1, parent.height - gap * (rows - 1)) / rows / maxHeight) : 1;
  const dx = maxWidth * scale + gap, dy = maxHeight * scale + gap;
  return images.map((image, index) => {
    const width = Math.max(1, image.width * scale), height = Math.max(1, image.height * scale);
    const x = mid.x + (index % columns - (columns - 1) / 2) * dx - width / 2;
    const y = mid.y + (Math.floor(index / columns) - (rows - 1) / 2) * dy - height / 2;
    return {
      ...layer("rectangle", imageName(image), parent ? Math.max(0, Math.min(parent.width - width, x)) : x,
        parent ? Math.max(0, Math.min(parent.height - height, y)) : y, parent?.id),
      width, height, image, fill: image.format === "lucide" ? ink : "transparent", radius: 0,
    };
  });
}
