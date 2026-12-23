import { layout, subtree, type Box, type Layer, type StudioImage } from "./studio";
import { defaultCrop, imageSize, isShape, shapePoints, shapeStroke, validImageSource, type TextRun } from "./studioStyle";

export interface SvgOptions {
  family: (item: Layer) => string | undefined;
  source: (image: StudioImage) => string | undefined;
  runs: (item: Layer) => TextRun[];
}

const n = (value: number) => String(Math.round(value * 10000) / 10000 || 0);
function escape(value: string) {
  return value.replace(/[\0-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]/g, "").replace(/&/g, "&amp;").replace(/</g, "&lt;")
    .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}
function attrs(values: Record<string, string | number | undefined>) {
  return Object.entries(values).map(([key, value]) => value === undefined ? "" :
    ` ${key}="${typeof value === "number" ? n(value) : escape(value)}"`).join("");
}
const alpha = (opacity = 100) => opacity === 100 ? undefined : opacity / 100;

// Standalone vector output for other editors. No foreignObject, external files or app state.
export function exportSvg(layers: Layer[], ids: string[], area: Box, options: SvgOptions) {
  const wanted = subtree(layers, ids);
  const defs: string[] = [];
  function define(tag: string, values: Record<string, string | number | undefined>, body: string) {
    const id = "v" + (defs.length + 1);
    defs.push(`<${tag} id="${id}"${attrs(values)}>${body}</${tag}>`);
    return `url(#${id})`;
  }

  function paint(item: Layer) {
    const { width: w, height: h, gradient } = item;
    const color = (value: string) => value === "transparent" ? "none" : value;
    if (!gradient) return { fill: color(item.fill), "fill-opacity": alpha(item.fillOpacity) };
    const stops = [item.fill, gradient.end].map((value, i) => `<stop${attrs({ offset: i,
      "stop-color": value === "transparent" ? "#000000" : value, "stop-opacity": value === "transparent" ? 0 : alpha(item.fillOpacity) })}/>`).join("");
    if (gradient.type === "radial") {
      // CSS ellipses reach the farthest corner of the box.
      return { fill: define("radialGradient", { gradientUnits: "userSpaceOnUse", cx: 0, cy: 0, r: 1,
        gradientTransform: `translate(${n(w / 2)} ${n(h / 2)}) scale(${n(w * Math.SQRT1_2)} ${n(h * Math.SQRT1_2)})` }, stops) };
    }
    const rad = gradient.angle * Math.PI / 180, sin = Math.sin(rad), cos = Math.cos(rad);
    const half = (Math.abs(w * sin) + Math.abs(h * cos)) / 2;
    return { fill: define("linearGradient", { gradientUnits: "userSpaceOnUse", x1: w / 2 - sin * half, y1: h / 2 + cos * half,
      x2: w / 2 + sin * half, y2: h / 2 - cos * half }, stops) };
  }

  function rect(item: Layer, inset = 0) {
    const { width: w, height: h } = item;
    const radius = Math.max(0, Math.min(item.radius, w / 2, h / 2) - inset);
    const oval = item.kind === "ellipse";
    return { x: inset || undefined, y: inset || undefined, width: w - 2 * inset, height: h - 2 * inset,
      rx: oval ? w / 2 - inset : radius || undefined, ry: oval ? h / 2 - inset : radius || undefined };
  }
  function outline(item: Layer) {
    const s = item.stroke;
    if (!s || s.enabled === false || !s.width) return "";
    // The CSS outline is drawn inside the box, so thin boxes become solid.
    if (2 * s.width >= Math.min(item.width, item.height)) return `<rect${attrs({ ...rect(item), fill: s.color })}/>`;
    return `<rect${attrs({ ...rect(item, s.width / 2), fill: "none", stroke: s.color, "stroke-width": s.width,
      "stroke-linecap": s.style === "dotted" ? "round" : undefined,
      "stroke-dasharray": s.style === "dotted" ? `0 ${n(2 * s.width)}` : s.style === "dashed" ? `${n(2 * s.width)} ${n(s.width)}` : undefined })}/>`;
  }

  function placement(item: Layer, image: StudioImage) {
    const { width, height } = imageSize(item, image);
    const { x, y } = image.mode === "crop" ? image.crop ?? defaultCrop : defaultCrop;
    return { x: (item.width - width) * x / 100, y: (item.height - height) * y / 100, width, height };
  }
  function imageData(image: StudioImage) {
    const url = options.source(image);
    if (!url || !validImageSource(url)) throw new Error("Invalid or missing Studio image.");
    return url;
  }
  // Lucide files are sanitized on import. Inline them so icons stay editable paths.
  function icon(item: Layer, image: StudioImage, color: string) {
    const bytes = Uint8Array.from(atob(imageData(image).split(",")[1]), c => c.charCodeAt(0));
    const match = new TextDecoder().decode(bytes).match(/^\s*<svg\b([^>]*)>([\s\S]*)<\/svg>\s*$/);
    if (!match) throw new Error("Invalid Studio icon.");
    const root = match[1].replace(/\s(?:xmlns|x|y|width|height|class|style|aria-hidden)="[^"]*"/g, "");
    return `<svg${attrs(placement(item, image))}${root}>${match[2]}</svg>`.replace(/currentColor/g, color);
  }

  function shadowFilter(item: Layer) {
    const s = item.shadow!;
    const left = 1.5 * s.blur + Math.abs(s.x) + 1, top = 1.5 * s.blur + Math.abs(s.y) + 1;
    return define("filter", { filterUnits: "userSpaceOnUse", x: -left, y: -top, width: item.width + 2 * left, height: item.height + 2 * top,
      "color-interpolation-filters": "sRGB" },
    `<feGaussianBlur in="SourceAlpha"${attrs({ stdDeviation: s.blur / 2 })}/><feOffset${attrs({ dx: s.x, dy: s.y })} result="o"/>` +
      `<feFlood${attrs({ "flood-color": s.color, "flood-opacity": s.opacity / 100 })}/><feComposite in2="o" operator="in"/>` +
      '<feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge>');
  }
  // CSS box shadows never show through a translucent box.
  function boxShadow(item: Layer) {
    const s = item.shadow!;
    const left = 1.5 * s.blur + Math.abs(s.x) + 1, top = 1.5 * s.blur + Math.abs(s.y) + 1;
    const region = { x: -left, y: -top, width: item.width + 2 * left, height: item.height + 2 * top };
    const mask = define("mask", { maskUnits: "userSpaceOnUse", ...region },
      `<rect${attrs({ ...region, fill: "#ffffff" })}/><rect${attrs({ ...rect(item), fill: "#000000" })}/>`);
    const filter = s.blur ? define("filter", { filterUnits: "userSpaceOnUse", ...region, "color-interpolation-filters": "sRGB" },
      `<feGaussianBlur${attrs({ stdDeviation: s.blur / 2 })}/>`) : undefined;
    return `<g${attrs({ mask })}><g${attrs({ filter })}><rect${attrs({ ...rect(item), transform: `translate(${n(s.x)} ${n(s.y)})`,
      fill: s.color, "fill-opacity": alpha(s.opacity) })}/></g></g>`;
  }

  function text(item: Layer) {
    const { fill, ...opacity } = paint(item) as { fill: string; "fill-opacity"?: number };
    const stroke = item.stroke?.enabled === false ? undefined : item.stroke;
    const lines = options.runs(item).map(run =>
      `<tspan${attrs({ x: run.x, y: run.y, fill: item.gradient ? fill : undefined })}>${escape(run.text)}</tspan>`).join("");
    if (!lines) return "";
    const clip = define("clipPath", {}, `<rect${attrs(rect(item))}/>`);
    return `<g${attrs({ "clip-path": clip })}><text${attrs({
      "font-family": options.family(item) ?? "sans-serif", "font-size": item.fontSize, "font-weight": item.fontWeight ?? 400,
      "font-style": item.italic ? "italic" : undefined, "letter-spacing": item.letterSpacing || undefined,
      "text-decoration": item.underline ? "underline" : undefined,
      // An underline uses the paint of the element that declares it, like on the canvas.
      fill: item.gradient ? item.fill : fill, ...opacity,
      stroke: stroke?.width ? stroke.color : undefined, "stroke-width": stroke?.width || undefined,
      // Gradient glyphs are a CSS background, below the text stroke.
      "paint-order": stroke?.width && !item.gradient ? "stroke" : undefined, style: "white-space:pre",
    })} xml:space="preserve">${lines}</text></g>`;
  }

  function surface(item: Layer) {
    const shape = shapeStroke(item);
    const points = isShape(item.kind) ? shapePoints(item.kind, item).split(" ").map(pair => {
      const [x, y] = pair.split(",").map(Number);
      return n(x * item.width / 100) + "," + n(y * item.height / 100);
    }).join(" ") : undefined;
    const tag = points ? "polygon" : "rect";
    const geometry = points ? { points } : rect(item);
    const clip = () => define("clipPath", {}, `<${tag}${attrs(geometry)}/>`);
    const { image } = item;
    const lucide = image?.format === "lucide" ? image : undefined;
    const stroked = !!item.stroke && item.stroke.enabled !== false && item.stroke.width > 0;
    if (lucide && !item.gradient && !stroked) {
      if (item.fill === "transparent") return "";
      const place = placement(item, lucide);
      const overflows = points || place.width > item.width + .001 || place.height > item.height + .001 || item.radius || item.kind === "ellipse";
      return `<g${attrs({ "clip-path": overflows ? clip() : undefined, opacity: alpha(item.fillOpacity) })}>${icon(item, lucide, item.fill)}</g>`;
    }
    const fill = paint(item);
    let body = fill.fill === "none" ? "" : `<${tag}${attrs({ ...geometry, ...fill })}/>`;
    let clipped = "";
    if (image && !lucide) {
      clipped += `<image${attrs({ ...placement(item, image), preserveAspectRatio: "none", "xlink:href": imageData(image) })}/>`;
    }
    if (shape && stroked) clipped += `<polygon${attrs({ ...shape, "vector-effect": undefined, points })}/>`;
    if (clipped) body += `<g${attrs({ "clip-path": clip() })}>${clipped}</g>`;
    if (!points) body += outline(item);
    if (!lucide) return body;
    const mask = define("mask", { maskUnits: "userSpaceOnUse", x: 0, y: 0, width: item.width, height: item.height }, icon(item, lucide, "#ffffff"));
    return `<g${attrs({ mask })}>${body}</g>`;
  }

  const body = layout(layers).filter(item => wanted.has(item.id) && !item.concealed).map(item => {
    let content = item.kind === "text" ? text(item) : surface(item);
    const shadow = item.shadow && item.shadow.enabled !== false;
    if (shadow && (item.kind === "text" || isShape(item.kind))) {
      if (content) content = `<g${attrs({ filter: shadowFilter(item) })}>${content}</g>`;
    } else if (shadow && item.image?.format !== "lucide") content = boxShadow(item) + content;
    if (!content) return "";
    const spin = item.rotation ? ` rotate(${n(item.rotation)} ${n(item.width / 2)} ${n(item.height / 2)})` : "";
    return `<g${attrs({ transform: `translate(${n(item.x)} ${n(item.y)})${spin}`, "data-name": item.name })}>${content}</g>\n`;
  }).join("");
  return `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"${attrs({ width: area.width, height: area.height,
    viewBox: [area.x, area.y, area.width, area.height].map(n).join(" ") })}>\n${defs.length ? `<defs>${defs.join("\n")}</defs>\n` : ""}${body}</svg>\n`;
}
