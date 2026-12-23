import type { Box } from "./studio";

export interface PngExport { ids: Set<string>; scale: number }

// Keep the bitmap within what WebView canvases can allocate and encode.
export function pngSize(area: Box, scale: number) {
  const width = Math.max(1, Math.round(area.width * scale));
  const height = Math.max(1, Math.round(area.height * scale));
  return { width, height, valid: Math.max(width, height) <= 16_384 && width * height <= 40_000_000 };
}

// Only clone the layer plane. The canvas also contains selections, guides and labels,
// and the application window may contain sensitive chat or terminal content.
export async function captureDesign(plane: HTMLElement, area: Box, png?: PngExport) {
  const { domToCanvas } = await import("modern-screenshot");
  const scale = png?.scale ?? Math.min(1, 1440 / Math.max(area.width, area.height));
  const { width, height } = png ? pngSize(area, scale) : {
    width: Math.max(1, Math.ceil(area.width * scale)), height: Math.max(1, Math.ceil(area.height * scale)),
  };
  const host = document.createElement("div");
  host.setAttribute("aria-hidden", "true");
  host.style.cssText = `position:fixed;left:${-width - 2000}px;top:0;pointer-events:none`;
  const crop = document.createElement("div");
  Object.assign(crop.style, {
    position: "relative", overflow: "hidden", backgroundColor: png ? "transparent" : "var(--background)",
    width: width + "px", height: height + "px",
  });
  const copy = plane.cloneNode(true) as HTMLElement;
  copy.style.removeProperty("zoom");
  copy.style.transform = `scale(${scale}) translate(${-area.x}px, ${-area.y}px)`;
  if (png) for (const item of copy.querySelectorAll<HTMLElement>("[data-id]")) {
    if (!png.ids.has(item.dataset.id!)) item.remove();
    // The default frame shadow only separates artboards from the canvas.
    else item.classList.remove("shadow-md");
  }
  crop.append(copy);
  host.append(crop);
  document.body.append(host);
  try {
    await document.fonts.ready;
    const canvas = await domToCanvas(crop, { width, height, scale: 1, timeout: 4000 });
    const url = canvas.toDataURL("image/png");
    if (!url.startsWith("data:image/png;base64,") || !png && url.length > 4_000_000) {
      throw new Error("Could not encode Studio image. Try a smaller layer.");
    }
    return url.split(",")[1];
  } finally {
    host.remove();
  }
}
