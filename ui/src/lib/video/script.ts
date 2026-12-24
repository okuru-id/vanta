// Naskah dari AI: jawaban diperiksa kode, pelanggaran dikembalikan ke AI paling banyak dua kali.
import { buatPerintahMusik, musikBawaan, rapikanMusik } from "./musik.js";
import { ambilJSON, bacaRencana, buatPerintah, buatPerintahAdegan, buatRencana, buatSkema, gantiAdegan, rapikan, type Hasil, type Kerangka, type Naskah, type Rencana, type Topik } from "./skema.js";

export type Message = { role: "user" | "assistant"; content: string };
export type Ask = (system: string, messages: Message[], schema: unknown) => Promise<string>;

/** Naskah dengan kolom kosong ditolak; pelanggaran ringan dirapikan dan sisanya jadi catatan. */
export function accept(answer: unknown, frame: Kerangka, o: { rencana?: Rencana; durasi?: number } = {}) {
  const checked = rapikan(ambilJSON(answer), frame, o);
  if (checked.fatal.length) throw new Error("Naskah belum lengkap: " + checked.fatal.slice(0, 4).join("; "));
  return rapikan(checked.naskah, frame, { paksa: true }).naskah;
}

/** Dipanggil sebelum tiap penulisan; `note` = sudut cerita, lalu hal yang harus diperbaiki. */
type Report = (attempt: number, note: string) => void;

export async function writeScript(topic: Topik, ask: Ask, report: Report) {
  // Kerangka otomatis: AI memilih adegan dulu, jadi skema naskahnya tetap sederhana untuk semua penyedia.
  let opening: Message[] = [], rencana: Rencana | undefined;
  if (topic.kerangka === "otomatis") {
    const plan = buatRencana(topic), content = plan.pengguna;
    const answer = await ask(plan.sistem, [{ role: "user", content }], plan.skema);
    rencana = bacaRencana(answer, topic.durasi);
    opening = [{ role: "user", content }, { role: "assistant", content: answer.slice(0, 4000) }];
  }
  const { sistem, pengguna } = buatPerintah(topic, rencana?.jenis), schema = buatSkema(topic.kerangka, rencana?.jenis, topic.durasi), o = { rencana, durasi: topic.durasi };
  const first: Message[] = [...opening, { role: "user", content: pengguna }];
  const answer = await refine(ask, sistem, first, schema, a => rapikan(ambilJSON(a), topic.kerangka, o), report, rencana?.sudut);
  return accept(answer, topic.kerangka, o);
}

/** Satu adegan ditulis ulang menurut `note`; adegan lain tidak berubah. */
export async function writeScene(topic: Pick<Topik, "topik" | "penonton">, script: Naskah, index: number, note: string, ask: Ask, report: Report) {
  const { sistem, pengguna, skema } = buatPerintahAdegan(topic, script, index, note);
  const answer = await refine(ask, sistem, [{ role: "user", content: pengguna }], skema, a => gantiAdegan(script, index, a), report);
  const { adegan, fatal } = gantiAdegan(script, index, answer, true);
  if (fatal.length) throw new Error("Adegan belum lengkap: " + fatal.slice(0, 4).join("; "));
  return adegan;
}

/** Tanya, periksa, lalu minta perbaikan paling banyak dua kali; hasilnya jawaban dengan pelanggaran paling sedikit. */
async function refine(ask: Ask, system: string, first: Message[], schema: unknown, check: (answer: string) => Pick<Hasil, "fatal" | "masalah">, report: Report, note = "") {
  let messages = first, best: { score: number; answer: string } | undefined;
  for (let attempt = 0; attempt < 3; attempt++) {
    report(attempt, note);
    const answer = await ask(system, messages, schema);
    let wrong: string[];
    try {
      const { fatal, masalah } = check(answer), score = fatal.length * 1000 + masalah.length;
      wrong = [...fatal, ...masalah];
      if (!best || score < best.score) best = { score, answer };
    } catch (e) {
      wrong = [(e as Error).message];
    }
    if (!wrong.length) break;
    note = wrong.join("; ");
    messages = [...first, { role: "assistant", content: answer.slice(0, 20000) },
      { role: "user", content: `Perbaiki hal berikut, lalu kirim ulang seluruh objek JSON:\n- ${wrong.join("\n- ")}` }];
  }
  if (!best) throw new Error("AI tidak menghasilkan JSON yang bisa dibaca. Coba model lain.");
  return best.answer;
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
