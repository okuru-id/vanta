// Drives the real editor for scripts/bench-studio.py. Not part of the app build.
import type { Layer, Kind, StudioImage } from "../src/lib/studio";

const query = new URLSearchParams(location.search);
const count = Number(query.get("layers")) || 1000;
const only = query.get("only") ?? "";
const post = (message: object) => (window as any).webkit.messageHandlers.bench.postMessage(JSON.stringify(message));
addEventListener("error", e => { if (!e.message.startsWith("ResizeObserver loop")) post({ error: e.message }); });
addEventListener("unhandledrejection", e => post({ error: String(e.reason) + " " + String(e.reason?.stack ?? "") }));

// Switching windows during a run must not cancel the gesture being measured.
addEventListener("blur", e => e.stopImmediatePropagation(), true);

const PROJECT = "vanta-studio-v2:bench";
const store = new Map<string, string>();
let callback = 1;
Object.assign(window, {
  __TAURI_INTERNALS__: {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    transformCallback: () => callback++, unregisterCallback() {}, convertFileSrc: (path: string) => path,
    async invoke(command: string, args: any) {
      if (command === "kv_load_settings") return Object.fromEntries([...store].filter(([key]) => key.startsWith("vanta-")));
      if (command === "kv_get") return store.get(args.key) ?? null;
      if (command === "kv_set") { if (args.value == null) store.delete(args.key); else store.set(args.key, args.value); }
      return null;
    },
  },
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
});
// Synthetic pointers have no native pointer to capture.
Element.prototype.setPointerCapture = Element.prototype.releasePointerCapture = () => {};
Element.prototype.hasPointerCapture = () => false;

// Four 1024 px photos and four SVGs shared by all image layers.
const images: StudioImage[] = [];
function addImage(format: "png" | "svg", source: string) {
  const assetId = `bench-${images.length}`;
  store.set(`studio-asset/${PROJECT}/${assetId}`, source);
  images.push({ assetId, name: assetId, format, width: 1024, height: 1024, mode: "cover" });
}
for (let n = 0; n < 4; n++) {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1024;
  const context = canvas.getContext("2d")!;
  for (let i = 0; i < 400; i++) {
    context.fillStyle = `hsl(${(i * 47 + n * 90) % 360} 60% 50% / .5)`;
    context.beginPath();
    context.arc((i * 137) % 1024, (i * 311) % 1024, 30 + i % 90, 0, 7);
    context.fill();
  }
  addImage("png", canvas.toDataURL("image/png"));
  const paths = Array.from({ length: 60 }, (_, i) => `<path fill="hsl(${i * 6 + n * 90} 70% 50%)" d="M${i * 17} 0C${i * 9} 400 ${1024 - i * 9} 600 ${i * 17} 1024h9z"/>`);
  addImage("svg", "data:image/svg+xml;base64," + btoa(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">${paths.join("")}</svg>`));
}

const frame = () => new Promise<number>(resolve => requestAnimationFrame(resolve));
const wait = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

async function start() {
  const { layer, newProject } = await import("../src/lib/studio");
  // Every screen is a frame with 24 layers, eight screens per row.
  const layers: Layer[] = [];
  const kinds: Kind[] = ["rectangle", "text", "ellipse", "text", "star", "text", "rectangle", "text"];
  for (let root: Layer | undefined, i = 0; i < count; i++) {
    const slot = i % 25, screen = Math.floor(i / 25);
    let item: Layer;
    if (!slot) item = root = layer("frame", `Screen ${screen}`, screen % 8 * 470, Math.floor(screen / 8) * 924);
    else {
      item = layer(kinds[i % 8], `Layer ${i}`, 20 + (slot - 1) % 3 * 120, 20 + Math.floor((slot - 1) / 3) * 100, root!.id);
      Object.assign(item, { width: 110, height: 84 });
      if (item.kind === "text") Object.assign(item, { fontSize: 15, text: `Layer ${i} with a few words of copy` });
      if (slot === 1) item.image = images[screen % 4 * 2];
      if (slot === 7) item.image = images[screen % 4 * 2 + 1];
      if (slot === 9) item.gradient = { type: "linear", end: "#f97316", angle: 45 };
      if (slot === 13) item.shadow = { x: 0, y: 6, blur: 18, color: "#000000", opacity: .3 };
      if (slot === 15) item.rotation = 20;
    }
    item.id = `l${i}`;
    layers.push(item);
  }
  store.set(PROJECT, JSON.stringify(newProject("Bench", "Page", layers)));

  await (await import("../src/lib/db")).initDb();
  const [{ createApp, h, nextTick }, { default: Studio }, { TooltipProvider }] = await Promise.all([
    import("vue"), import("../src/components/WorkspaceStudio.vue"), import("../src/components/ui/tooltip"), import("../src/style.css"),
  ]);
  const opened = performance.now();
  const app = createApp({
    render: () => h(TooltipProvider, null, { default: () =>
      h(Studio, { project: "bench", width: innerWidth, agents: [], panel: "design", chat: false, class: "min-w-0 flex-1" }) }),
  });
  app.config.errorHandler = error => post({ error: String((error as Error)?.stack ?? error) });
  app.mount("#app");
  let canvas: HTMLElement | null;
  do await frame(); while (!(canvas = document.querySelector<HTMLElement>("[aria-label=Canvas]")) ||
    document.querySelector("[role=status]")?.textContent?.includes("/") || !canvas.querySelector("[data-id]"));
  post({ name: "open", ms: performance.now() - opened });
  await wait(1000);

  const rect = canvas.getBoundingClientRect();
  if (rect.width < 600 || rect.height < 400) throw new Error(`Canvas is ${rect.width}x${rect.height}. Enlarge the window.`);
  const cx = rect.left + rect.width / 2, cy = rect.top + rect.height / 2;
  const nodes = () => canvas.querySelectorAll("[data-id]").length;
  const pointer = (type: string, x: number, y: number, button = 0, target: Element = canvas) =>
    target.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, button, clientX: x, clientY: y }));
  const wheel = (deltaY: number) => canvas.dispatchEvent(new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY, clientX: cx, clientY: cy }));
  // One input per frame, handled before our own callback. That splits a frame into
  // script, style with layout, and the rest (painting and compositing).
  // The tail includes the repaint after a gesture settles.
  async function measure(name: string, steps: number, step: (i: number) => void, tail = 400) {
    if (!name.includes(only)) return;
    await wait(400);
    post({ begin: name });
    const times: number[] = [], script: number[] = [], style: number[] = [];
    let last = await frame();
    for (let i = 0; i < steps; i++) {
      let begin = 0;
      requestAnimationFrame(() => { begin = performance.now(); });
      const before = performance.now();
      step(i);
      await nextTick();
      const input = performance.now() - before;
      const now = await frame();
      const ready = performance.now();
      void canvas!.offsetHeight;
      script.push(input + ready - begin);
      style.push(performance.now() - ready);
      times.push(now - last);
      last = now;
    }
    let settle = 0;
    for (const until = last + tail; last < until;) { const now = await frame(); settle = Math.max(settle, now - last); last = now; }
    const at = (list: number[], p: number) => list.sort((a, b) => a - b)[Math.min(list.length - 1, Math.floor(list.length * p))];
    post({ name, p50: at(times, .5), p95: at(times, .95), max: at(times, 1), script: at(script, .5), style: at(style, .5), settle, nodes: nodes() });
  }
  async function pan(name: string) {
    pointer("pointerdown", cx, cy, 1);
    await measure(name, 80, i => pointer("pointermove", cx + Math.sin(i / 7) * 500, cy + Math.sin(i / 11) * 350, 1), 0);
    pointer("pointerup", cx, cy, 1);
  }
  // Exact scale regardless of the initial fit: hit the 5% limit, then multiply.
  const zoomTo = async (scale: number) => { for (let i = 0; i < 4; i++) { wheel(1000); await frame(); } wheel(-Math.log(scale / .05) / .002); await wait(500); };

  await pan("pan fit");
  await zoomTo(1);
  await pan("pan 100%");
  await measure("zoom 5-600%", 72, i => wheel(i % 48 < 24 ? -100 : 100));
  await zoomTo(1);
  const visible = [...canvas.querySelectorAll<HTMLElement>('[data-layer="text"]')].map(element => ({ element, box: element.getBoundingClientRect() }))
    .sort((a, b) => Math.hypot(a.box.x - cx, a.box.y - cy) - Math.hypot(b.box.x - cx, b.box.y - cy))[0];
  const x = visible.box.x + 30, y = visible.box.y + 10;
  pointer("pointerdown", x, y, 0, visible.element);
  await measure("drag layer", 40, i => pointer("pointermove", x + 5 + Math.sin(i / 12) * 60, y + i));
  pointer("pointerup", x, y);
  await wait(500);
  const field = document.querySelector<HTMLTextAreaElement>("#studio-text");
  if (!field) throw new Error("Text layer was not selected");
  if (Math.abs(visible.element.getBoundingClientRect().y - visible.box.y) < 20) throw new Error("The dragged layer did not move");
  field.focus();
  await measure("type text", 12, i => { field.value += i % 4 ? "a" : " "; field.dispatchEvent(new Event("input", { bubbles: true })); });
  await wait(100);
  const shown = canvas.querySelector(`[data-id="${visible.element.dataset.id}"]`)?.textContent;
  if (shown !== field.value) throw new Error(`The canvas shows "${shown}" instead of "${field.value}"`);
  // Let the autosave finish before measuring the idle state.
  await wait(500);
  post({ done: true });
}
void start();
