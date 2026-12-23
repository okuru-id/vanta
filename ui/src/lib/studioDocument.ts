import {
  layout, type AutoLayout, type ColorStyle, type Interaction, type Kind, type Layer, type PrototypeFlow, type Shadow, type Stroke,
  type StudioFile, type StudioImage, type StudioInstance, type StudioPage, type StudioProject, type StudioStyle, type TypographyStyle,
} from "./studio";
import { components } from "./studioLibrary";
import { projectImages } from "./studioMedia";
import { cleanFlow } from "./studioPrototype";
import { isShape, validImageSource } from "./studioStyle";

const FORMAT = "vanta-studio", VERSION = 1;
// Matches MAX_DOCUMENT in file_editor.rs, so every saved document can be opened again.
export const documentLimit = 100 * 1024 * 1024;

// The chosen file first, then the files that define components it uses.
export function documentFiles(project: StudioProject, id: string) {
  const owners = new Map(components(project).map(main => [main.root.id, main.fileId]));
  const files = new Map(project.files.map(file => [file.id, file]));
  const wanted = new Set([id]);
  for (const fileId of wanted) for (const page of files.get(fileId)!.pages) for (const item of page.layers) {
    const owner = item.instance && owners.get(item.instance.mainId);
    if (owner) wanted.add(owner);
  }
  return [...wanted].map(fileId => files.get(fileId)!);
}

export async function exportDocument(project: StudioProject, id: string, load: (images: StudioImage[]) => Promise<(string | undefined)[]>) {
  // Layer arrays are immutable. Copy their owners so edits made while assets load are left out.
  const files = documentFiles(project, id).map(file => ({ ...file, pages: file.pages.map(page => ({ ...page })) }));
  const used = new Set(files.flatMap(file => file.pages.flatMap(page => page.layers.flatMap(l => [l.colorStyleId, l.textStyleId]))));
  const styles = (project.styles ?? []).filter(style => used.has(style.id));
  const images = [...projectImages(files).values()];
  const sources = await load(images);
  const assets = Object.fromEntries(images.map((image, i) => {
    if (!sources[i]) throw new Error("asset");
    return [image.assetId, sources[i]];
  }));
  return { count: files.length, data: JSON.stringify({ format: FORMAT, version: VERSION, files, styles, assets }) };
}

type Read<T> = (value: unknown) => T;
type Schema<T> = { [K in keyof T]-?: Read<T[K]> };
const has = (value: object, key: string) => Object.prototype.hasOwnProperty.call(value, key);
function fail(): never { throw new Error("invalid"); }
function record(value: unknown) {
  return value && typeof value === "object" && !Array.isArray(value) ? value as Record<string, unknown> : fail();
}
const string: Read<string> = value => typeof value === "string" ? value : fail();
const flag: Read<boolean> = value => typeof value === "boolean" ? value : fail();
const number = (min = -1e9, max = 1e9): Read<number> =>
  value => typeof value === "number" && value >= min && value <= max ? value : fail();
const one = <T extends string>(...values: T[]): Read<T> => value => values.includes(value as T) ? value as T : fail();
const optional = <T>(read: Read<T>): Read<T | undefined> => value => value === undefined ? undefined : read(value);
const list = <T>(read: Read<T>): Read<T[]> => value => Array.isArray(value) ? value.map(item => read(item)) : fail();
// Copies only known fields. The mapped type makes a new Layer field a compile error until it is listed here.
const object = <T extends object>(schema: Schema<T>): Read<T> => value => {
  const source = record(value), result = {} as T;
  for (const key in schema) {
    const field = schema[key](has(source, key) ? source[key] : undefined);
    if (field !== undefined) result[key] = field;
  }
  return result;
};
// Colors go into CSS. Anything else could load a remote file.
const color: Read<string> = value => /^(transparent|#[0-9a-f]{3,8})$/i.test(string(value)) ? value as string : fail();
const kind: Read<Kind> = value =>
  isShape(value as Kind) || ["frame", "rectangle", "ellipse", "text", "group"].includes(string(value)) ? value as Kind : fail();
const size = number(0), percent = number(0, 100);
const stroke = object<Stroke>({ color, width: size, style: one("solid", "dashed", "dotted"), enabled: optional(flag) });
const shadow = object<Shadow>({ color, x: number(), y: number(), blur: size, opacity: percent, enabled: optional(flag) });
const autoLayout = object<AutoLayout>({
  direction: one("x", "y"), gap: number(), paddingX: size, paddingY: size, wrap: flag,
  justify: one("start", "center", "end", "space-between"), align: one("start", "center", "end"),
});
const colorFields: Schema<ColorStyle> = {
  fill: color, fillOpacity: optional(percent),
  gradient: optional(object<NonNullable<Layer["gradient"]>>({ type: one("linear", "radial"), end: color, angle: number() })),
};

// Validates everything before the project is touched. Every ID is replaced, so a document can be
// imported twice, or into the project it came from, without touching existing designs.
export function parseDocument(text: string, fonts: string[]) {
  let source: Record<string, unknown>;
  try { source = record(JSON.parse(text)); } catch { return fail(); }
  if (source.format !== FORMAT) fail();
  if (source.version !== VERSION) throw new Error("version");

  const ids = new Map<string, string>();
  const id: Read<string> = value => {
    const key = string(value) || fail();
    if (!ids.has(key)) ids.set(key, crypto.randomUUID());
    return ids.get(key)!;
  };
  // Slots of nested instances are paths of layer IDs.
  const slot: Read<string> = value => string(value).split("/").map(id).join("/");
  const map = <T>(key: Read<string>, read: Read<T>): Read<Record<string, T>> => value =>
    Object.fromEntries(Object.entries(record(value)).map(([k, v]) => [key(k), read(v)]));
  const fontFields: Omit<Schema<TypographyStyle>, "fontSize"> = {
    // A font from a newer version falls back to the default.
    fontFamily: value => value !== undefined && fonts.includes(string(value)) ? value as Layer["fontFamily"] : undefined,
    fontWeight: optional(number(1, 1000)), italic: optional(flag), underline: optional(flag),
    lineHeight: optional(size), letterSpacing: optional(number()), textAlign: optional(one("left", "center", "right", "justify")),
  };
  const sizeMode = optional(one("fixed", "hug", "fill"));
  const layerFields: Schema<Layer> = {
    ...colorFields, ...fontFields, fontSize: size,
    id, kind, name: string, text: string, parent: optional(id),
    x: number(), y: number(), width: size, height: size, rotation: optional(number()), radius: size,
    image: optional(object<StudioImage>({
      assetId: id, name: string, format: one("png", "jpeg", "webp", "svg", "lucide"), width: number(1), height: number(1),
      mode: one("fit", "cover", "crop"),
      crop: optional(object<NonNullable<StudioImage["crop"]>>({ zoom: number(1), x: percent, y: percent })),
    })),
    stroke: optional(stroke), shadow: optional(shadow), autoLayout: optional(autoLayout), widthMode: sizeMode, heightMode: sizeMode,
    locked: optional(flag), hidden: optional(flag), slot: optional(slot),
    component: optional(object<NonNullable<Layer["component"]>>({ family: id, variant: string })),
    instance: optional(object<StudioInstance>({
      mainId: id, texts: optional(map(slot, string)),
      overrides: optional(list(value => has(layerFields, string(value)) ? value as keyof Layer : fail())),
    })),
    colorStyleId: optional(id), textStyleId: optional(id),
  };
  const motion = { transition: one("instant", "fade", "left", "right", "up", "down"), duration: number(0, 60_000) };
  const interaction: Read<Interaction> = value => {
    switch (record(value).action) {
      case "navigate": return object<Extract<Interaction, { action: "navigate" }>>({ ...motion, action: one("navigate"), target: id })(value);
      case "overlay": return object<Extract<Interaction, { action: "overlay" }>>({
        ...motion, action: one("overlay"), target: id, position: one("center", "top", "bottom") })(value);
      case "back": return object<Extract<Interaction, { action: "back" }>>({ ...motion, action: one("back") })(value);
      default: return object<Extract<Interaction, { action: "close" }>>({ ...motion, action: one("close") })(value);
    }
  };
  const style: Read<StudioStyle> = value => record(value).kind === "color"
    ? object<Extract<StudioStyle, { kind: "color" }>>({ id, name: string, kind: one("color"), value: object<ColorStyle>(colorFields) })(value)
    : object<Extract<StudioStyle, { kind: "typography" }>>({ id, name: string, kind: one("typography"),
      value: object<TypographyStyle>({ ...fontFields, fontSize: size }) })(value);

  const files = list(object<StudioFile>({
    id, name: string, pageId: id,
    pages: list(object<StudioPage>({
      id, name: string, layers: list(object<Layer>(layerFields)),
      flow: optional(object<PrototypeFlow>({ start: optional(id), links: map(id, interaction) })),
    })),
  }))(source.files);
  const styles = list(style)(source.styles);
  if (!files.length || files.some(file => !file.pages.length)) fail();

  const pages = files.flatMap(file => file.pages), layers = pages.flatMap(page => page.layers);
  for (const items of [files, pages, layers, styles]) if (new Set(items.map(item => item.id)).size !== items.length) fail();
  const styleKinds = new Map(styles.map(item => [item.id, item.kind]));
  for (const item of layers) {
    // Values are stored on the layer too, so a deleted style only loses its link.
    if (item.colorStyleId && styleKinds.get(item.colorStyleId) !== "color") delete item.colorStyleId;
    if (item.textStyleId && styleKinds.get(item.textStyleId) !== "typography") delete item.textStyleId;
  }
  for (const file of files) if (!file.pages.some(page => page.id === file.pageId)) file.pageId = file.pages[0].id;
  for (const page of pages) {
    const containers = new Set(page.layers.filter(item => item.kind === "frame" || item.kind === "group").map(item => item.id));
    if (page.layers.some(item => item.parent && !containers.has(item.parent))) fail();
    let scene;
    try { scene = layout(page.layers); } catch { return fail(); }
    // layout() starts at the roots, so it never reaches a parent cycle.
    if (scene.length !== page.layers.length) fail();
    page.flow = cleanFlow(scene, page.flow);
  }

  const stored = record(source.assets);
  const sources = new Map(Object.entries(stored).map(([key, value]) => [ids.get(key), value]));
  const assets = [...projectImages(files).keys()].map(assetId => {
    const data = sources.get(assetId);
    return { assetId, source: typeof data === "string" && validImageSource(data) ? data : fail() };
  });
  return { files, styles, assets };
}

// Point freshly parsed layers at the rows and real dimensions of their stored assets.
export function linkAssets(files: StudioFile[], images: Map<string, StudioImage>) {
  for (const file of files) for (const page of file.pages) for (const { image } of page.layers) {
    if (!image) continue;
    const { assetId, format, width, height } = images.get(image.assetId)!;
    if (image.format === "lucide" && format !== "svg") fail();
    Object.assign(image, { assetId, width, height, format: image.format === "lucide" ? "lucide" : format });
  }
}
