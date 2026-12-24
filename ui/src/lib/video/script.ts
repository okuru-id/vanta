// Naskah dari AI: jawaban diperiksa kode, pelanggaran dikembalikan ke AI paling banyak dua kali.
import { buatPerintahMusik, musikBawaan, rapikanMusik } from "./musik.js";
import { ambilJSON, bacaRencana, buatPerintah, buatRencana, buatSkema, rapikan, type Hasil, type Kerangka, type Naskah, type Rencana, type Topik } from "./skema.js";

export type Message = { role: "user" | "assistant"; content: string };
export type Ask = (system: string, messages: Message[], schema: unknown) => Promise<string>;

/** Naskah dengan kolom kosong ditolak; pelanggaran ringan dirapikan dan sisanya jadi catatan. */
export function accept(answer: unknown, frame: Kerangka, rencana?: Rencana) {
  const checked = rapikan(ambilJSON(answer), frame, { rencana });
  if (checked.fatal.length) throw new Error("Naskah belum lengkap: " + checked.fatal.slice(0, 4).join("; "));
  return rapikan(checked.naskah, frame, { paksa: true }).naskah;
}

export async function writeScript(topic: Topik, ask: Ask, report: (attempt: number) => void) {
  // Kerangka otomatis: AI memilih adegan dulu, jadi skema naskahnya tetap sederhana untuk semua penyedia.
  let opening: Message[] = [], rencana: Rencana | undefined;
  if (topic.kerangka === "otomatis") {
    const plan = buatRencana(topic), content = plan.pengguna;
    const answer = await ask(plan.sistem, [{ role: "user", content }], plan.skema);
    rencana = bacaRencana(answer);
    opening = [{ role: "user", content }, { role: "assistant", content: answer.slice(0, 4000) }];
  }
  const { sistem, pengguna } = buatPerintah(topic, rencana?.jenis), schema = buatSkema(topic.kerangka, rencana?.jenis);
  const first: Message[] = [...opening, { role: "user", content: pengguna }];
  let messages = first, best: { checked: Hasil; answer: string } | undefined;
  for (let attempt = 0; attempt < 3; attempt++) {
    report(attempt);
    const answer = await ask(sistem, messages, schema);
    let wrong: string[];
    try {
      const checked = rapikan(ambilJSON(answer), topic.kerangka, { rencana });
      wrong = [...checked.fatal, ...checked.masalah];
      const score = (h: Hasil) => h.fatal.length * 1000 + h.masalah.length;
      if (!best || score(checked) < score(best.checked)) best = { checked, answer };
    } catch (e) {
      wrong = [(e as Error).message];
    }
    if (!wrong.length) break;
    messages = [...first, { role: "assistant", content: answer.slice(0, 20000) },
      { role: "user", content: `Perbaiki hal berikut, lalu kirim ulang seluruh objek JSON:\n- ${wrong.join("\n- ")}` }];
  }
  if (!best) throw new Error("AI tidak menghasilkan JSON yang bisa dibaca. Coba model lain.");
  return accept(best.answer, topic.kerangka, rencana);
}

/** Musik latar menurut isi naskah. Bagian yang tetap salah setelah satu perbaikan memakai susunan bawaan. */
export async function writeMusic(topic: string, script: Naskah, avoid: string[], ask: Ask) {
  const { sistem, pengguna, skema } = buatPerintahMusik(topic, script, avoid), first: Message = { role: "user", content: pengguna };
  let messages = [first], best: ReturnType<typeof rapikanMusik> | undefined;
  for (let attempt = 0; attempt < 2; attempt++) {
    const answer = await ask(sistem, messages, skema);
    let wrong = ["Jawaban harus satu objek JSON."];
    try {
      const checked = rapikanMusik(ambilJSON(answer), musikBawaan(script));
      wrong = checked.masalah;
      if (!best || wrong.length < best.masalah.length) best = checked;
    } catch { /* bukan JSON: diminta ulang */ }
    if (!wrong.length) break;
    messages = [first, { role: "assistant", content: answer.slice(0, 8000) }, { role: "user", content: `Perbaiki hal berikut, lalu kirim ulang seluruh objek JSON musik:\n- ${wrong.join("\n- ")}` }];
  }
  if (!best || best.masalah.length > 7) throw new Error("AI tidak menghasilkan susunan musik yang bisa dipakai.");
  return best.musik;
}
