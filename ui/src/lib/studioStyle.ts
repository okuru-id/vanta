import type { CSSProperties } from "vue";
import type { Box, Kind, ShapeKind, ColorStyle, Layer, MeasureText, StudioImage } from "./studio";

// Coordinates share a 100 × 100 viewBox for CSS fills and SVG outlines.
const polygons = {
  line: "0,0 100,0 100,100 0,100",
  arrow: "0,32 62,32 62,0 100,50 62,100 62,68 0,68",
  doubleArrow: "0,50 28,0 28,32 72,32 72,0 100,50 72,100 72,68 28,68 28,100",
  chevron: "0,0 52,0 100,50 52,100 0,100 48,50",
  triangle: "50,0 100,100 0,100",
  diamond: "50,0 100,50 50,100 0,50",
  pentagon: "50,0 100,38.2 80.9,100 19.1,100 0,38.2",
  hexagon: "25,0 75,0 100,50 75,100 25,100 0,50",
  octagon: "29.3,0 70.7,0 100,29.3 100,70.7 70.7,100 29.3,100 0,70.7 0,29.3",
  star: "50,0 64,35 100,38 72,62 81,100 50,79 19,100 28,62 0,38 36,35",
  cross: "33,0 67,0 67,33 100,33 100,67 67,67 67,100 33,100 33,67 0,67 0,33 33,33",
  callout: "0,0 100,0 100,78 40,78 16,100 16,78 0,78",
} satisfies Record<ShapeKind, string>;

export function isShape(kind: Kind): kind is ShapeKind {
  return Object.prototype.hasOwnProperty.call(polygons, kind);
}

export function shapeClip(kind: Kind) {
  if (isShape(kind)) return "polygon(" + polygons[kind].split(" ").map(pair => pair.replace(",", "% ") + "%").join(", ") + ")";
}

export function shapeStroke(item: Layer) {
  const s = item.stroke;
  if (!isShape(item.kind) || !s || s.enabled === false) return;
  return {
    points: polygons[item.kind], fill: "none", stroke: s.color,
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
  const cache = new Map<string, { key: string; width: number; height: number }>();
  const measure: MeasureText = item => {
    const width = item.widthMode === "hug" ? "max-content" : item.width + "px";
    const style = typography(item, family(item));
    const key = JSON.stringify([width, style, item.text]);
    const hit = cache.get(item.id);
    if (hit?.key === key) return hit;
    const element = document.createElement("div");
    element.className = "invisible pointer-events-none fixed left-0 top-0 overflow-hidden break-words whitespace-pre-wrap";
    Object.assign(element.style, style, { width });
    element.textContent = item.text || "\u200b";
    document.body.append(element);
    const box = element.getBoundingClientRect();
    // Some font faces extend slightly beyond the nominal line height.
    const size = { key, width: Math.max(Math.ceil(box.width), element.scrollWidth),
      height: Math.max(Math.ceil(box.height), element.scrollHeight) };
    element.remove();
    if (cache.size >= 512) cache.clear();
    cache.set(item.id, size);
    return size;
  };
  return { measure, clear: () => cache.clear() };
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
  const style: CSSProperties = { background: paint, clipPath: shapeClip(item.kind) };
  if (item.image && source) {
    const image = `url("${source}") ${imagePosition(item, item.image)} no-repeat`;
    if (item.image.format === "lucide") style.mask = image;
    else style.background = image + ", " + paint;
  }
  return style;
}
