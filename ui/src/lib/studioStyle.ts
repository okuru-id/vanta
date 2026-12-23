import type { CSSProperties } from "vue";
import type { Box, Kind, ShapeKind, ColorStyle, Layer, MeasureText, StudioImage } from "./studio";

// Coordinates share a 100 × 100 viewBox for CSS fills and SVG outlines.
const polygons = {
  line: "0,0 100,0 100,100 0,100",
  arrow: arrowPoints(false, 100, 100),
  doubleArrow: arrowPoints(true, 100, 100),
  chevron: "0,0 52,0 100,50 52,100 0,100 48,50",
  triangle: "50,0 100,100 0,100",
  diamond: "50,0 100,50 50,100 0,50",
  pentagon: "50,0 100,38.2 80.9,100 19.1,100 0,38.2",
  hexagon: "25,0 75,0 100,50 75,100 25,100 0,50",
  octagon: "29.3,0 70.7,0 100,29.3 100,70.7 70.7,100 29.3,100 0,70.7 0,29.3",
  star: "50,0 64,35 100,38 72,62 81,100 50,79 19,100 28,62 0,38 36,35",
  cross: "33,0 67,0 67,33 100,33 100,67 67,67 67,100 33,100 33,67 0,67 0,33 33,33",
  tooltip: "0,0 100,0 100,80 56,80 50,100 44,80 0,80",
  tag: "0,50 20,0 100,0 100,100 20,100",
  bookmark: "0,0 100,0 100,100 50,74 0,100",
  ribbon: "0,0 100,0 88,50 100,100 0,100 12,50",
  callout: "0,0 100,0 100,78 40,78 16,100 16,78 0,78",
} satisfies Record<ShapeKind, string>;

export function isShape(kind: Kind): kind is ShapeKind {
  return Object.prototype.hasOwnProperty.call(polygons, kind);
}

// An open arrowhead scales with shaft thickness, independent of the length of the line.
function arrowPoints(double: boolean, width: number, height: number) {
  const head = Math.min(double ? 38 : 55, 55 * height / width);
  const x = (n: number) => Number(n.toFixed(5));
  const right = [[.44, 42], [1, 12], [.76, 0], [0, 50], [.76, 100], [1, 88], [.44, 58]];
  const end = right.map(([offset, y]) => `${x(100 - offset * head)},${y}`);
  const start = double ? right.map(([offset, y]) => `${x(offset * head)},${100 - y}`) : ["0,58", "0,42"];
  return [...end, ...start].join(" ");
}

export function shapePoints(kind: ShapeKind, box?: Pick<Box, "width" | "height">) {
  if (box && (kind === "arrow" || kind === "doubleArrow")) return arrowPoints(kind === "doubleArrow", box.width, box.height);
  return polygons[kind];
}

export function shapeClip(kind: Kind, box?: Pick<Box, "width" | "height">) {
  if (isShape(kind)) return "polygon(" + shapePoints(kind, box).split(" ").map(pair => pair.replace(",", "% ") + "%").join(", ") + ")";
}

export function shapeStroke(item: Layer) {
  const s = item.stroke;
  if (!isShape(item.kind) || !s || s.enabled === false) return;
  return {
    points: shapePoints(item.kind, item), fill: "none", stroke: s.color,
    "stroke-width": 2 * s.width, "vector-effect": "non-scaling-stroke",
    "stroke-linecap": s.style === "dotted" ? "round" : "butt",
    "stroke-dasharray": s.style === "dotted" ? `0 ${3 * s.width}` :
      s.style === "dashed" ? `${4 * s.width} ${2 * s.width}` : "none",
  } as const;
}

function withAlpha(color: string, opacity = 100) {
  if (opacity === 100) return color;
  return color + Math.round(255 * opacity / 100).toString(16).padStart(2, "0");
}

export function fillPaint(item: ColorStyle) {
  const start = withAlpha(item.fill, item.fillOpacity);
  const end = item.gradient && withAlpha(item.gradient.end, item.fillOpacity);
  if (item.gradient?.type === "linear") return `linear-gradient(${item.gradient.angle}deg, ${start}, ${end})`;
  if (item.gradient?.type === "radial") return `radial-gradient(ellipse, ${start}, ${end})`;
  return start;
}

function typography(item: Layer, fontFamily?: string) {
  return {
    fontFamily: fontFamily ?? "inherit", fontSize: item.fontSize + "px", fontWeight: item.fontWeight ?? 400,
    fontStyle: item.italic ? "italic" : "normal", letterSpacing: (item.letterSpacing ?? 0) + "px",
    lineHeight: (item.lineHeight ?? 125) / 100, textAlign: item.textAlign ?? "left",
  };
}

// Use the WebView's line breaking and actual fonts. A new width only needs a new
// measurement when it can change wrapping. Never measure a zoomed canvas node.
export function createTextMeasurer(family: (item: Layer) => string | undefined) {
  type Size = { width: number; height: number };
  const cache = new Map<string, Size>();
  function spec(item: Layer) {
    const width = item.widthMode === "hug" ? "max-content" : item.width + "px";
    const style = typography(item, family(item));
    return { width, style, key: JSON.stringify([width, style, item.text]) };
  }
  function probe(item: Layer, { width, style }: ReturnType<typeof spec>) {
    const element = document.createElement("div");
    element.className = "invisible pointer-events-none fixed left-0 top-0 overflow-hidden break-words whitespace-pre-wrap";
    Object.assign(element.style, style, { width });
    element.textContent = item.text || "\u200b";
    return element;
  }
  function read(element: HTMLElement) {
    const box = element.getBoundingClientRect();
    // Some font faces extend slightly beyond the nominal line height.
    return { width: Math.max(Math.ceil(box.width), element.scrollWidth),
      height: Math.max(Math.ceil(box.height), element.scrollHeight) };
  }
  // Insert all probes before reading any sizes so the browser lays them out together.
  let capacity = 512;
  function prime(items: Layer[], total = items.length) {
    capacity = Math.max(512, total * 2);
    const pending = new Map<string, HTMLElement>();
    const fragment = document.createDocumentFragment();
    for (const item of items) {
      const settings = spec(item);
      if (cache.has(settings.key) || pending.has(settings.key)) continue;
      const element = probe(item, settings);
      pending.set(settings.key, element);
      fragment.append(element);
    }
    document.body.append(fragment);
    try {
      for (const [key, element] of pending) cache.set(key, read(element));
    } finally {
      for (const element of pending.values()) element.remove();
    }
  }
  const measure: MeasureText = item => {
    const settings = spec(item);
    const hit = cache.get(settings.key);
    if (hit) return hit;
    const element = probe(item, settings);
    document.body.append(element);
    try {
      const size = read(element);
      if (cache.size >= capacity) cache.delete(cache.keys().next().value!);
      cache.set(settings.key, size);
      return size;
    } finally {
      element.remove();
    }
  };
  return { measure, prime, clear: () => cache.clear() };
}

export interface TextRun { text: string; x: number; y: number }

// Record where the WebView placed each line, so other renderers need no line breaking.
// Justified words and tabs are positioned separately. y is the alphabetic baseline.
export function textRuns(item: Layer, family?: string): TextRun[] {
  const element = document.createElement("div");
  element.className = "invisible pointer-events-none fixed left-0 top-0 break-words whitespace-pre-wrap";
  Object.assign(element.style, typography(item, family), { width: item.width + "px" });
  const marker = document.createElement("span");
  marker.style.cssText = "display:inline-block;width:0;height:0";
  const node = document.createTextNode(item.text);
  element.append(node);
  document.body.append(element);
  try {
    const origin = element.getBoundingClientRect();
    const range = document.createRange();
    const lines: (TextRun & { top: number; open: boolean })[] = [];
    let index = 0;
    for (const char of item.text) {
      const start = index;
      index += char.length;
      const line = lines.at(-1);
      if (/[\r\n\t]/.test(char) || item.textAlign === "justify" && char === " ") {
        if (line) line.open = false;
        continue;
      }
      range.setStart(node, start);
      range.setEnd(node, index);
      const boxes = [...range.getClientRects()];
      // A space at a wrap can report an empty box on the next line.
      const box = boxes.find(box => box.width) ?? (char === " " ? undefined : boxes[0]);
      if (!box) continue;
      const x = box.left - origin.left, top = box.top - origin.top;
      if (line?.open && Math.abs(line.top - top) < item.fontSize / 2) {
        line.text += char;
        line.x = Math.min(line.x, x);
      } else lines.push({ text: char, x, y: 0, top, open: true });
    }
    // Measure the baseline alone. A marker beside the text could change its wrapping.
    node.data = "x";
    element.style.width = "max-content";
    range.selectNodeContents(node);
    const top = range.getBoundingClientRect().top;
    element.append(marker);
    const baseline = marker.getBoundingClientRect().bottom - top;
    return lines.filter(line => line.text.trim()).map(line => ({ text: line.text.trimEnd(), x: line.x, y: line.top + baseline }));
  } finally {
    element.remove();
  }
}

export function layerBoxStyle(item: Layer): CSSProperties {
  return {
    left: item.x + "px", top: item.y + "px", width: item.width + "px", height: item.height + "px",
    transform: `rotate(${item.rotation ?? 0}deg)`,
    borderRadius: item.kind === "ellipse" ? "50%" : item.radius + "px",
  };
}

export const defaultCrop = { zoom: 100, x: 50, y: 50 };

export function validImageSource(src: string) {
  return /^data:image\/(?:png|jpeg|webp|svg\+xml);base64,[a-zA-Z0-9+/]+={0,2}$/.test(src);
}

export function imageSize(box: Pick<Box, "width" | "height">, image: StudioImage) {
  const ratios = [box.width / image.width, box.height / image.height];
  const factor = image.mode === "fit" ? Math.min(...ratios) :
    Math.max(...ratios) * (image.mode === "crop" ? (image.crop ?? defaultCrop).zoom / 100 : 1);
  return { width: image.width * factor, height: image.height * factor };
}

export function imagePosition(box: Pick<Box, "width" | "height">, image: StudioImage) {
  if (image.mode !== "crop") return image.mode === "fit" ? "center / contain" : "center / cover";
  const { x, y } = image.crop ?? defaultCrop;
  const size = imageSize(box, image);
  return `${x}% ${y}% / ${size.width / box.width * 100}% ${size.height / box.height * 100}%`;
}

export function layerStyle(item: Layer, fontFamily?: string, source?: string): CSSProperties {
  const stroke = item.stroke?.enabled === false ? undefined : item.stroke;
  const shadow = item.shadow?.enabled === false ? undefined : item.shadow;
  const style = layerBoxStyle(item);
  if (shadow) {
    const offset = `${shadow.x}px ${shadow.y}px`;
    const color = withAlpha(shadow.color, shadow.opacity);
    if (item.kind === "text" || isShape(item.kind)) style.filter = `drop-shadow(${offset} ${shadow.blur / 2}px ${color})`;
    else style.boxShadow = `${offset} ${shadow.blur}px ${color}`;
  }
  if (item.kind !== "text") {
    if (isShape(item.kind)) return style;
    Object.assign(style, backgroundStyle(item, source));
    if (stroke) {
      style.outline = `${stroke.width}px ${stroke.style} ${stroke.color}`;
      style.outlineOffset = -stroke.width + "px";
    }
    return style;
  }
  const paint = fillPaint(item);
  return {
    ...style, ...typography(item, fontFamily), textDecoration: item.underline ? "underline" : "none",
    textDecorationColor: item.gradient ? withAlpha(item.fill, item.fillOpacity) : undefined,
    color: item.gradient ? "transparent" : paint,
    backgroundImage: item.gradient ? paint : undefined, backgroundClip: item.gradient ? "text" : undefined,
    WebkitTextStroke: stroke ? `${stroke.width}px ${stroke.color}` : undefined,
    paintOrder: "stroke fill",
  };
}

export function backgroundStyle(item: Layer, source?: string): CSSProperties {
  const paint = fillPaint(item);
  const style: CSSProperties = { background: paint, clipPath: shapeClip(item.kind, item) };
  if (item.image && source) {
    const image = `url("${source}") ${imagePosition(item, item.image)} no-repeat`;
    if (item.image.format === "lucide") style.mask = image;
    else style.background = image + ", " + paint;
  }
  return style;
}
