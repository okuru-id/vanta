// Jawaban untuk tool MCP `ui_activity` (vanta-resources): apa yang membuat UI terus bekerja.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Timer berulang yang aktif (id → jeda), dicatat sejak app mulai. */
const intervals = new Map<number, { delay: number; source: string }>();
let timeouts = 0;
let intervalRuns = 0;
const caller = () => (new Error().stack ?? "").split("\n").find((l, i) => i > 2 && !l.includes("uiActivity"))?.trim().slice(0, 120) ?? "";
const origSetInterval = window.setInterval.bind(window);
const origClearInterval = window.clearInterval.bind(window);
const origSetTimeout = window.setTimeout.bind(window);
window.setInterval = ((fn: TimerHandler, delay?: number, ...rest: unknown[]) => {
  const wrapped = typeof fn === "function" ? (...a: unknown[]) => { intervalRuns++; return (fn as (...x: unknown[]) => unknown)(...a); } : fn;
  const id = origSetInterval(wrapped, delay, ...rest);
  intervals.set(id, { delay: delay ?? 0, source: caller() });
  return id;
}) as typeof window.setInterval;
window.clearInterval = ((id?: number) => {
  if (id != null) intervals.delete(id);
  origClearInterval(id);
}) as typeof window.clearInterval;
window.setTimeout = ((fn: TimerHandler, ...rest: [number?, ...unknown[]]) => {
  timeouts++;
  return origSetTimeout(fn, ...rest);
}) as typeof window.setTimeout;

function describe(el: Element | null | undefined) {
  if (!el) return "";
  const cls = el.getAttribute("class")?.split(/\s+/).filter((c) => /animate|spin|pulse|ping|pet|flow/.test(c)).join(".") ?? "";
  const label = el.closest("[title],[aria-label]");
  return `${el.localName}${cls ? "." + cls : ""}${label ? ` (${(label.getAttribute("title") || label.getAttribute("aria-label") || "").slice(0, 60)})` : ""}`;
}

async function measure(seconds: number) {
  const ms = seconds * 1000;
  const t0 = performance.now();
  const timeouts0 = timeouts, runs0 = intervalRuns;
  let frames = 0, slowFrames = 0, last = t0, mutations = 0;
  const observer = new MutationObserver((list) => (mutations += list.length));
  observer.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
  await new Promise<void>((done) => {
    const tick = (now: number) => {
      frames++;
      if (now - last > 50) slowFrames++;
      last = now;
      if (now - t0 < ms) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    // rAF berhenti saat jendela tersembunyi; selesai tetap tepat waktu.
    origSetTimeout(done, ms);
  });
  observer.disconnect();
  const secs = (performance.now() - t0) / 1000;
  const animations = document.getAnimations()
    .filter((a) => a.playState === "running")
    .map((a) => {
      const target = (a.effect as KeyframeEffect | null)?.target as Element | null;
      const visible = !!target && target.getClientRects().length > 0;
      return { name: (a as CSSAnimation).animationName || a.constructor.name, element: describe(target), visible };
    });
  const byDelay = [...intervals.values()].reduce<Record<string, { count: number; source: string }>>((acc, x) => {
    const key = `${x.delay}ms`;
    acc[key] ??= { count: 0, source: x.source };
    acc[key].count++;
    return acc;
  }, {});
  return {
    seconds: Math.round(secs * 10) / 10,
    windowVisible: !document.hidden,
    framesPerSecond: Math.round(frames / secs),
    slowFrames,
    domMutationsPerSecond: Math.round(mutations / secs),
    domElements: document.getElementsByTagName("*").length,
    runningAnimations: animations.length,
    visibleAnimations: animations.filter((a) => a.visible).length,
    animations: animations.slice(0, 30),
    activeIntervals: intervals.size,
    intervalsByDelay: byDelay,
    intervalRunsPerSecond: Math.round(((intervalRuns - runs0) / secs) * 10) / 10,
    timeoutsPerSecond: Math.round(((timeouts - timeouts0) / secs) * 10) / 10,
  };
}

listen<{ id: number; seconds: number }>("ui-activity", async ({ payload }) => {
  const reply = (ok: boolean, result: unknown) => invoke("browser_tool_result", { id: payload.id, ok, result }).catch(() => {});
  try {
    await reply(true, await measure(payload.seconds));
  } catch (e) {
    await reply(false, e instanceof Error ? e.message : String(e));
  }
}).catch(() => {});
