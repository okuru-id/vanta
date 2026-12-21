import type { CSSProperties } from "vue";
import type { Box, ColorStyle, Layer, MeasureText, StudioImage } from "./studio";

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
  const paint = fillPaint(item);
  const style = layerBoxStyle(item);
  if (shadow) {
    const offset = `${shadow.x}px ${shadow.y}px`;
    const color = withAlpha(shadow.color, shadow.opacity);
    if (item.kind === "text") style.filter = `drop-shadow(${offset} ${shadow.blur / 2}px ${color})`;
    else style.boxShadow = `${offset} ${shadow.blur}px ${color}`;
  }
  if (item.kind !== "text") {
    style.background = paint;
    if (item.image && source) {
      const image = `url("${source}") ${imagePosition(item, item.image)} no-repeat`;
      if (item.image.format === "lucide") style.mask = image;
      else style.background = image + ", " + paint;
    }
    if (stroke) {
      style.outline = `${stroke.width}px ${stroke.style} ${stroke.color}`;
      style.outlineOffset = -stroke.width + "px";
    }
    return style;
  }
  return {
    ...style, ...typography(item, fontFamily), textDecoration: item.underline ? "underline" : "none",
    textDecorationColor: item.gradient ? withAlpha(item.fill, item.fillOpacity) : undefined,
    color: item.gradient ? "transparent" : paint,
    backgroundImage: item.gradient ? paint : undefined, backgroundClip: item.gradient ? "text" : undefined,
    WebkitTextStroke: stroke ? `${stroke.width}px ${stroke.color}` : undefined,
    paintOrder: "stroke fill",
  };
}
