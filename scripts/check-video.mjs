// Uji menu Video tanpa kunci API, internet, atau FFmpeg: `node scripts/check-video.mjs`.
import assert from "node:assert/strict";
import { CONTOH, JENIS, KERANGKA, bacaRencana, buatPerintah, rapikan } from "../ui/src/lib/video/skema.js";
import { pose, watakDari } from "../ui/src/lib/video/gerak.js";
import { QUOTA, SR, cutRecording, fit, mix, pronounce, recordingClips, speakAll, subtitles } from "../ui/src/lib/video/audio.ts";
import { writeScript } from "../ui/src/lib/video/script.ts";

const topic = { topik: CONTOH.topik, kerangka: "penjelasan", penonton: "Umum" };
const order = KERANGKA.penjelasan.adegan.map(a => a[0]);

// Jawaban dengan gaya berbeda menghasilkan urutan adegan yang sama; pelanggaran diperbaiki AI.
const long = structuredClone(CONTOH.isi);
long.adegan2.label1 = "label yang jauh terlalu panjang";
for (const answers of [
  [JSON.stringify(CONTOH.isi)],
  ["```json\n" + JSON.stringify({ video: CONTOH.isi }) + "\n```"],
  [JSON.stringify(long), JSON.stringify(CONTOH.isi)],
  ["maaf", JSON.stringify(CONTOH.isi)],
]) {
  let calls = 0;
  const script = await writeScript(topic, async () => answers[calls++], () => {});
  assert.equal(calls, answers.length);
  assert.deepEqual(script.adegan.map(a => a.jenis), order);
  assert.deepEqual(script, rapikan(CONTOH.isi, "penjelasan").naskah);
}
const empty = structuredClone(CONTOH.isi);
empty.adegan3.judul = "";
await assert.rejects(writeScript(topic, async () => JSON.stringify(empty), () => {}), /belum lengkap/);

// Kerangka otomatis: susunan dan tampilan mengikuti pilihan AI, dan tetap sama setelah disimpan.
const picks = ["kuis", "linimasa", "akibat", "sorotan", "cerita", "siklus"];
const plan = { sudut: "x", tema: "bara", latar: "kota", ...Object.fromEntries(picks.map((j, i) => [`adegan${i + 2}`, j])) };
const fill = jenis => Object.fromEntries(jenis.map((j, i) => [`adegan${i + 1}`, Object.fromEntries(Object.entries(JENIS[j].kolom).map(([k, d]) =>
  [k, { ikon: "🌋", angka: 2, teks: "teks pendek", narasi: "Gunung ini pernah meletus sangat dahsyat dahulu." }[d.jenis]]))]));
const kinds = ["pembuka", ...picks, "penutup"], auto = { topik: "Letusan Krakatau", kerangka: "otomatis", penonton: "Umum", hindari: ["fokus, alur"] };
const asked = [], answers = [JSON.stringify(plan), JSON.stringify(fill(kinds))];
const free = await writeScript(auto, async (_, messages) => { asked.push(messages); return answers[asked.length - 1]; }, () => {});
assert.deepEqual(free.adegan.map(a => a.jenis), kinds);
assert.deepEqual(free.gaya, { tema: "bara", latar: "kota", acak: 0 });
assert.match(asked[0][0].content, /fokus, alur/);
assert.equal(asked[1].length, 3);
free.gaya.acak = 7;
assert.deepEqual(rapikan(JSON.parse(JSON.stringify(free)), "otomatis", { paksa: true }).naskah, free);
// Rencana yang salah, berulang, atau rusak tetap menghasilkan enam jenis berbeda.
for (const answer of ["rusak", JSON.stringify({ ...plan, adegan3: "kuis", adegan4: "pembuka", adegan5: "entah" })]) {
  const { jenis } = bacaRencana(answer);
  assert.equal(jenis.length, 8);
  assert.equal(new Set(jenis).size, 8);
}
// Salin-tempel: satu jawaban memuat jenis tiap adegan.
const pastedAnswer = { tema: "mint", latar: "sel", ...Object.fromEntries(Object.entries(fill(kinds)).map(([k, v], i) => [k, { jenis: kinds[i], ...v }])) };
assert.deepEqual(rapikan(pastedAnswer, "otomatis").naskah.adegan.map(a => a.jenis), kinds);
assert.match(buatPerintah(auto).pengguna, /"jenis"/);

// Karakter: watak dikenali dari emoji (juga rangkaian ZWJ), dan geraknya tidak pernah menyentak antargambar.
for (const [emoji, kind] of Object.entries({ "🦏": "jalan", "🐸": "lompat", "🦜": "terbang", "🐬": "renang", "👩‍🔬": "orang", "❤️": "denyut", "🚒": "kendaraan", "📦": "benda", "": "benda" })) assert.equal(watakDari(emoji), kind, emoji);
for (const kind of ["jalan", "lompat", "terbang", "renang", "kendaraan", "tumbuh", "putar", "nyala", "denyut", "getar", "cair", "orang", "benda"]) {
  let before = pose(kind, 0);
  for (let i = 1; i < 840; i++) {
    const next = pose(kind, i / 60);
    for (const [key, most] of Object.entries({ x: .03, y: .06, r: .12, sy: .05, besar: .03, miring: .03 })) assert.ok(Math.abs(next[key] - before[key]) < most, `${kind}.${key} di ${i / 60}`);
    before = next;
  }
}

// Kuota habis di tengah jalan: seluruh video memakai Supertonic, bukan campuran dua suara.
const script = rapikan(CONTOH.isi, "penjelasan").naskah;
const lines = script.adegan.flatMap(a => [a.narasi1, a.narasi2]);
const tone = (seconds, rate) => Int16Array.from({ length: seconds * rate }, (_, i) => Math.sin(i / 20) * 9000).buffer;
let paid = 0;
const spoken = await speakAll(lines, "elevenlabs", async engine => {
  if (engine === "elevenlabs" && ++paid > 5) throw QUOTA;
  return tone(3, engine === "elevenlabs" ? 24000 : SR);
}, () => {}, () => {});
assert.equal(spoken.engine, "supertonic");
assert.equal(spoken.clips.length, 16);
assert.ok(spoken.clips.every(c => c.byteLength === 3 * SR * 2));
// Galat selain kuota tidak boleh diam-diam mengganti suara.
await assert.rejects(speakAll(lines, "elevenlabs", async engine => { assert.equal(engine, "elevenlabs"); throw "ElevenLabs menjawab 401"; }, () => {}, () => {}));

// Rekaman sendiri: batas jatuh di jeda antarkalimat, bukan di jeda koma, juga saat ada derau.
for (const noise of [0, 60]) {
  const samples = [], pauses = [];
  const add = (seconds, loud) => { for (let i = 0; i < seconds * SR; i++) samples.push(Math.sin(i / 20) * loud * (.7 + .3 * Math.sin(i / 2500)) + Math.sin(i * i) * noise); };
  add(1, 0);
  lines.forEach((line, i) => {
    if (i) { const at = samples.length / SR; add(.5 + i % 3 * .3, 0); pauses.push([at, samples.length / SR]); }
    add(line.length * .03, 9000);
    if (i % 4 === 1) add(.45, 0);
    add(line.length * .03, 9000);
  });
  add(1, 0);
  const pcm = Int16Array.from(samples), { cuts } = cutRecording(pcm, lines);
  assert.equal(cuts.length, 15);
  cuts.forEach((cut, i) => assert.ok(cut > pauses[i][0] && cut < pauses[i][1], `batas ${i + 1}: ${cut} bukan ${pauses[i]}`));
  recordingClips(pcm, cuts).forEach((clip, i) => assert.ok(clip.byteLength / 2 / SR >= lines[i].length * .06, `kalimat ${i + 1} terpotong`));
}
// Tanpa jeda sama sekali: tetap terbagi, dan semuanya ditandai untuk diperiksa.
assert.equal(cutRecording(new Int16Array(tone(40, SR)), lines).doubt.length, 16);
assert.throws(() => cutRecording(new Int16Array(SR * 5), lines), /Tidak ada suara/);

// Durasi tetap 60 detik dan panjang WAV sesuai.
const { time, lines: audio, tempo } = await fit(script, spoken.clips, SR, async (pcm, _, tempo) => pcm.slice(0, Math.floor(pcm.length / tempo)).buffer);
assert.ok(tempo <= 1.22 && tempo >= .9);
assert.ok(Math.abs(time.total - 60) < .1, String(time.total));
assert.equal(mix(time, audio, true).length, 44 + Math.round(time.total * SR) * 2);

// Ejaan ucapan mengubah suara, bukan subtitle.
assert.equal(pronounce("Hamburan Rayleigh, rayleighan.", "Rayleigh = Reili\nrusak"), "Hamburan Reili, rayleighan.");
assert.match(subtitles(time), /^1\n00:00:0\d,\d{3} --> [\s\S]*Rayleigh/);
console.log("video: ok");
