import type { Box } from "./studio";

// Only clone the layer plane. The canvas also contains selections, guides and labels,
// and the application window may contain sensitive chat or terminal content.
export async function captureDesign(plane: HTMLElement, area: Box) {
  const { domToCanvas } = await import("modern-screenshot");
  const scale = Math.min(1, 1440 / Math.max(area.width, area.height));
  const width = Math.max(1, Math.ceil(area.width * scale));
  const height = Math.max(1, Math.ceil(area.height * scale));
  const host = document.createElement("div");
  host.setAttribute("aria-hidden", "true");
  host.style.cssText = "position:fixed;left:-2000px;top:0;pointer-events:none";
  const crop = document.createElement("div");
  Object.assign(crop.style, {
    position: "relative", overflow: "hidden", backgroundColor: "var(--background)",
    width: width + "px", height: height + "px",
  });
  const copy = plane.cloneNode(true) as HTMLElement;
  copy.style.removeProperty("zoom");
  copy.style.transform = `scale(${scale}) translate(${-area.x}px, ${-area.y}px)`;
  crop.append(copy);
  host.append(crop);
  document.body.append(host);
  try {
    await document.fonts.ready;
    const canvas = await domToCanvas(crop, { width, height, scale: 1, timeout: 4000 });
    const url = canvas.toDataURL("image/png");
    if (!url.startsWith("data:image/png;base64,") || url.length > 4_000_000) {
      throw new Error("Could not encode Studio image. Try a smaller layer.");
    }
    return url.split(",")[1];
  } finally {
    host.remove();
  }
}
