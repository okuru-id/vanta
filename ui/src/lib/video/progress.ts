// Langkah kerja AI yang ditampilkan selama naskah dan musik dibuat.
export interface Step { id: string; label: string; state: "wait" | "run" | "done" | "fail"; detail: string; from: number; took: number }
/** `ready` = agent tersambung, `think` = isi pikirannya, `write` = jawaban yang sudah masuk. */
export type Activity = (kind: "ready" | "think" | "write", text: string) => void;

/** Adegan dan kalimat terakhir yang sudah utuh di jawaban JSON yang belum selesai. */
export function readPartial(text: string) {
  const scene = Number([...text.matchAll(/"adegan(\d+)"\s*:\s*\{/g)].at(-1)?.[1] ?? 0);
  const raw = [...text.matchAll(/"(?:sudut|suasana|narasi[12])"\s*:\s*("(?:[^"\\]|\\.)*")/g)].at(-1)?.[1];
  let quote = "";
  try { quote = raw ? String(JSON.parse(raw)) : ""; } catch { /* jawaban rusak diperiksa setelah selesai */ }
  return { scene, quote };
}

/** Ujung pikiran agent, dipotong di awal kata. */
export function tail(text: string, most = 140) {
  const clean = text.replace(/[*_`#]+/g, "").replace(/\s+/g, " ").trim();
  return clean.length <= most ? clean : "…" + clean.slice(-most).replace(/^\S*\s/, "");
}

export const running = (steps: Step[]) => steps.find(s => s.state === "run");
/** Tutup langkah yang berjalan, lalu mulai `id`; langkah tambahan (misalnya perbaikan) disisipkan sesudahnya. */
export function begin(steps: Step[], id: string, label: string, detail = "", now = Date.now()) {
  const current = running(steps);
  if (current?.id === id) return;
  end(steps, "done", "", now);
  let next = steps.find(s => s.id === id);
  if (!next) {
    next = { id, label, state: "wait", detail: "", from: 0, took: 0 };
    steps.splice(current ? steps.indexOf(current) + 1 : steps.length, 0, next);
  }
  Object.assign(next, { state: "run", detail, from: now });
}
export function end(steps: Step[], state: "done" | "fail", detail = "", now = Date.now()) {
  const current = running(steps);
  if (current) Object.assign(current, { state, took: now - current.from, detail });
}
