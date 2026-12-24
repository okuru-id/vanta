// Uji menu Video tanpa kunci API, internet, atau FFmpeg: `node scripts/check-video.mjs`.
import assert from "node:assert/strict";
import { CONTOH, CONTOH_FILM, DURASI, JENIS, KERANGKA, TEMA, bacaRencana, buatPerintah, durasiNaskah, jenisAdegan, jumlahAdegan, rapikan } from "../ui/src/lib/video/skema.js";
import { buatPelukis, daftarIkon, ukuranVideo, waktuPerkiraan } from "../ui/src/lib/video/mesin.js";
import { pose, watakDari } from "../ui/src/lib/video/gerak.js";
import { QUOTA, SR, cutRecording, fit, mix, pronounce, recordingClips, speakAll, spellNumbers, subtitles, voiceText } from "../ui/src/lib/video/audio.ts";
import { aturanMusik, musikBawaan, rapikanMusik } from "../ui/src/lib/video/musik.js";
import { begin, end, readPartial, running, tail } from "../ui/src/lib/video/progress.ts";
import { writeMusic, writeScene, writeScript } from "../ui/src/lib/video/script.ts";

const topic = { topik: CONTOH.topik, kerangka: "penjelasan", penonton: "Umum" };
const order = jenisAdegan("penjelasan");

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
  [k, { ikon: "🌋", angka: 2, teks: "teks pendek", narasi: "Gunung ini pernah meletus sangat dahsyat dahulu.", pilih: d.bawaan }[d.jenis]]))]));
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
// Kemajuan: dibaca dari jawaban yang masih terpotong, dan laporan perbaikan memuat alasannya.
const whole = JSON.stringify(CONTOH.isi), notes = [];
assert.deepEqual(readPartial(whole.slice(0, whole.indexOf("Padahal") + 5)), { scene: 1, quote: CONTOH.isi.adegan1.narasi1 });
assert.deepEqual(readPartial(JSON.stringify(plan)), { scene: 0, quote: "x" });
assert.deepEqual(readPartial("maaf"), { scene: 0, quote: "" });
const drafts = [JSON.stringify(long), whole];
await writeScript(topic, async () => drafts.shift(), (n, note) => notes.push([n, note]));
assert.deepEqual(notes[0], [0, ""]);
assert.match(notes[1][1], /adegan2\.label1/);
assert.equal(tail("a".repeat(5) + " " + "kata ".repeat(40), 20), "…kata kata kata kata");
const steps = ["write", "music"].map(id => ({ id, label: id, state: "wait", detail: "", from: 0, took: 0 }));
begin(steps, "write", "", "", 1000); begin(steps, "fix1", "Perbaiki", "x", 4000); end(steps, "fail", "kuota", 5000);
assert.deepEqual(steps.map(s => [s.id, s.state, s.took]), [["write", "done", 3000], ["fix1", "fail", 1000], ["music", "wait", 0]]);
assert.equal(running(steps), undefined);
// Salin-tempel: satu jawaban memuat jenis tiap adegan.
const pastedAnswer = { tema: "mint", latar: "sel", ...Object.fromEntries(Object.entries(fill(kinds)).map(([k, v], i) => [k, { jenis: kinds[i], ...v }])) };
assert.deepEqual(rapikan(pastedAnswer, "otomatis").naskah.adegan.map(a => a.jenis), kinds);
assert.match(buatPerintah(auto).pengguna, /"jenis"/);

// Revisi naskah penuh: komentar dan isi lama ikut saat merencanakan, menulis, dan memperbaiki.
{
  const naskah = rapikan(CONTOH.isi, "penjelasan").naskah;
  naskah.adegan[0].judul1 = "Pembuka yang saya edit";
  const komentar = "Pertahankan pembuka.\nBeri contoh baru di akhir.", revisi = { komentar: `  ${komentar}  `, naskah };
  const periksa = text => {
    assert.ok(text.includes(komentar) && !text.includes(revisi.komentar));
    assert.ok(text.includes(naskah.adegan[0].judul1) && text.includes(naskah.adegan.at(-1).narasi2));
  };
  const sent = [], replies = [JSON.stringify(plan), "rusak", JSON.stringify(fill(kinds))];
  const revised = await writeScript({ ...auto, revisi }, async (_, messages) => {
    sent.push(messages);
    return replies.shift();
  }, () => {});
  assert.equal(sent.length, 3);
  for (const messages of sent) periksa(messages[0].content);
  assert.ok(sent[1].at(-1).content.includes(komentar));
  assert.deepEqual(revised.adegan.map(a => a.jenis), kinds);
  assert.equal(naskah.adegan[0].judul1, "Pembuka yang saya edit");
  // Salin perintah serta perubahan kerangka dan durasi tetap memakai format yang baru.
  periksa(buatPerintah({ ...auto, revisi }).pengguna);
  const film = buatPerintah({ ...topic, kerangka: "proses", durasi: 30, revisi });
  periksa(film.pengguna);
  assert.match(film.sistem, /skenario film pendek/);
  assert.equal(film.pengguna.match(/^  adegan\d+ \[/gm).length, 4);
  assert.deepEqual(buatPerintah({ ...topic, revisi: { naskah, komentar: " \n " } }), buatPerintah(topic));
}

// Proses = film: semua adegannya bidikan, pilihan yang salah dikembalikan ke AI, dan narasinya bukan penjelasan.
const movie = rapikan(CONTOH_FILM.isi, "proses");
assert.deepEqual([...movie.masalah, ...movie.fatal], []);
assert.ok(movie.naskah.adegan.every(a => JENIS[a.jenis].film));
assert.match(rapikan({ ...CONTOH_FILM.isi, adegan2: { ...CONTOH_FILM.isi.adegan2, cuaca: "badai" } }, "proses").masalah.join(), /adegan2\.cuaca harus salah satu/);
assert.match(buatPerintah({ ...auto, kerangka: "proses" }).sistem, /bukan penjelasan/);
// Proyek Proses dari sebelum menjadi film tidak kehilangan isinya.
const oldKinds = ["pembuka", "fokus", "siklus", "langkah", "alur", "batang", "fakta", "penutup"], filled = fill(oldKinds);
const old = { kerangka: "proses", gaya: { tema: "hutan", latar: "laut", acak: 3 }, adegan: oldKinds.map((jenis, i) => ({ jenis, ...filled[`adegan${i + 1}`], ...(jenis === "batang" && { nilai1: 100, nilai2: 100, nilai3: 100 }) })) };
assert.deepEqual(rapikan(structuredClone(old), "proses", { paksa: true }).naskah, old);
// Semua gambar film bisa dilukis di setiap tempat, cahaya, dan cuaca tanpa angka rusak dan tanpa save yang tertinggal.
{
  let depth = 0, paths, texts;
  const { LATAR, CAHAYA, CUACA } = await import("../ui/src/lib/video/skema.js"), stop = { addColorStop() {} };
  assert.deepEqual(ukuranVideo(), { width: 1080, height: 1920 });
  assert.deepEqual(ukuranVideo("vertical"), ukuranVideo());
  assert.deepEqual(ukuranVideo("horizontal"), { width: 1920, height: 1080 });
  const g = new Proxy({ globalAlpha: 1, canvas: ukuranVideo() }, { get: (o, k) => k in o ? o[k] : (...args) => {
    for (const a of args) if (typeof a === "number") assert.ok(Number.isFinite(a), `${String(k)}(${args})`);
    if (k === "arc" || k === "ellipse") assert.ok(args[2] >= 0, `${k}(${args})`);
    if (k === "save") depth++; else if (k === "restore") depth--;
    if (k === "lineTo") paths?.push(...args);
    if (k === "fillText") texts?.push(args);
    return k === "measureText" ? { width: args[0].length * 20 } : stop;
  } });
  const at = (list, n) => Object.keys(list)[n % Object.keys(list).length];
  for (let n = 0; n < Object.keys(LATAR).length; n++) {
    const film = structuredClone(movie.naskah);
    film.gaya.acak = n;
    film.adegan.forEach((a, i) => Object.assign(a, { tempat: at(LATAR, n + i), cahaya: at(CAHAYA, n + i), cuaca: at(CUACA, n + i) }));
    const time = waktuPerkiraan(film), paint = buatPelukis(g, film, time, new Map(daftarIkon(film).map(e => [e, {}])));
    for (let t = 0; t <= time.total; t += .31) paint(t);
    assert.equal(depth, 0);
  }
  // Proyeksi 3D ikut berubah saat waktu berjalan. Lompat ke waktu yang sama harus
  // menghasilkan koordinat persis sama, termasuk setelah berganti adegan film.
  const sample = (draw, t) => {
    paths = [];
    draw(t);
    assert.equal(depth, 0);
    return paths;
  };
  for (const orientation of ["vertical", "horizontal"]) for (const latar of Object.keys(LATAR)) {
    g.canvas = ukuranVideo(orientation);
    const film = structuredClone(movie.naskah);
    film.adegan[0].tempat = latar;
    const args = [g, film, waktuPerkiraan(film), new Map()];
    const base = sample(buatPelukis(...args), 2);
    assert.deepEqual(sample(buatPelukis(...args, "canvas"), 2), base);
    const draw = buatPelukis(...args, "three"), first = sample(draw, 2);
    assert.ok(first.length > base.length, latar);
    assert.notDeepEqual(sample(draw, 3), first);
    sample(draw, 24);
    assert.deepEqual(sample(draw, 2), first);
  }
  // Semua tata letak, termasuk grafik 3D dan gambar kecil timeline, harus melukis
  // teks dalam bingkai dan menempatkan narasi di tengah bawah.
  const kinds = Object.keys(JENIS).filter(j => !JENIS[j].film), data = fill(kinds);
  const info = { ...old, adegan: kinds.map((jenis, i) => ({ jenis, ...data[`adegan${i + 1}`], narasi2: "Narasi" })) };
  const time = waktuPerkiraan(info), icons = new Map(daftarIkon(info).map(e => [e, {}]));
  for (const orientation of ["vertical", "horizontal"]) for (const visual of ["canvas", "three"]) {
    const { width, height } = ukuranVideo(orientation);
    for (const scale of [1, .1]) {
      g.canvas = { width: width * scale, height: height * scale };
      const draw = buatPelukis(g, info, time, icons, visual);
      for (const [i, scene] of time.adegan.entries()) {
        texts = [];
        sample(draw, scene.selesai - .5);
        assert.ok(texts.length >= 2, kinds[i]);
        for (const [line, x, y] of texts) assert.ok(x >= 0 && x <= width && y >= 0 && y <= height, `${orientation} ${kinds[i]}: ${line} (${x}, ${y})`);
        const [line, x, y] = texts.at(-1);
        assert.equal(line, "Narasi");
        assert.equal(x, width / 2);
        assert.ok(y > height * .78);
      }
      if (visual === "three") {
        const i = kinds.indexOf("batang"), chart = time.adegan[i].selesai - 1, before = sample(draw, chart);
        info.adegan[i].nilai2 = 90;
        assert.notDeepEqual(sample(draw, chart), before);
        info.adegan[i].nilai2 = data[`adegan${i + 1}`].nilai2;
      }
    }
  }
}

// Tulis ulang satu adegan: catatan dan adegan lain ikut terkirim, hanya adegan itu yang berganti.
for (const [base, index] of [[movie.naskah, 4], [free, 3], [old, 2]]) {
  const kind = base.adegan[index].jenis, fresh = Object.values(fill([kind]))[0], sent = [];
  const replies = [JSON.stringify({ ...fresh, narasi1: "Terlalu pendek." }), JSON.stringify({ [`adegan${index + 1}`]: fresh })];
  const scene = await writeScene({ topik: "Hujan", penonton: "Umum" }, base, index, "lebih tegang", async (_, messages) => { sent.push(messages); return replies[sent.length - 1]; }, () => {});
  assert.equal(scene.jenis, kind);
  assert.equal(scene.narasi1, fresh.narasi1);
  assert.ok(sent[0][0].content.includes("lebih tegang") && sent[0][0].content.includes(base.adegan[0].narasi1));
  assert.match(sent[1].at(-1).content, new RegExp(`adegan${index + 1}\\.narasi1`));
}
await assert.rejects(writeScene({ topik: "x", penonton: "x" }, free, 0, "", async () => "{}", () => {}), /belum lengkap/);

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

// Teks siap ElevenLabs: tanpa nomor, angka jadi kata, ejaan diterapkan, dan jeda menurut modelnya.
for (const [from, to] of Object.entries({ "Terdengar 4.800 km, pukul 07.30.": "Terdengar empat ribu delapan ratus km, pukul tujuh tiga puluh.", "Tahun 1883, 2,5% dari 1.000.000.": "Tahun seribu delapan ratus delapan puluh tiga, dua koma lima persen dari satu juta.",
  "Abad ke-19 dan CO2, 100 atau 1.015": "Abad kesembilan belas dan CO dua, seratus atau seribu lima belas", "Pukul 10.00, ada 21.": "Pukul sepuluh, ada dua puluh satu.", "Tanpa angka.": "Tanpa angka." })) assert.equal(spellNumbers(from), to);
const ready = voiceText(lines, "Rayleigh = Reili", "breaks");
assert.equal(ready.split('<break time="1.0s" />').length, 8);
assert.ok(ready.startsWith(`${lines[0]} ${lines[1]} <break time="1.0s" />\n\n${lines[2]}`) && ready.endsWith("Reili."));
assert.ok(!/break/.test(voiceText(lines, "", "tags")) && voiceText(lines, "", "tags").split("[pause]").length === 8);
assert.equal(voiceText(lines, "", "none").replace(/\n\n/g, " "), lines.join(" "));
// Audio dari teks itu: jeda panjang hanya antar-adegan, jeda pendek antarkalimat, dan jeda koma lebih pendek lagi.
{
  const samples = [], pauses = [], add = (seconds, loud) => { for (let i = 0; i < seconds * SR; i++) samples.push(Math.sin(i / 20) * loud * (.7 + .3 * Math.sin(i / 2500))); };
  lines.forEach((line, i) => {
    if (i) { const at = samples.length / SR; add(i % 2 ? .4 : 1.2, 0); pauses.push([at, samples.length / SR]); }
    line.split(",").forEach((part, n) => { if (n) add(.22, 0); add(part.length * .06, 9000); });
  });
  cutRecording(Int16Array.from(samples), lines).cuts.forEach((cut, i) => assert.ok(cut > pauses[i][0] && cut < pauses[i][1], `batas ElevenLabs ${i + 1}`));
}

// Durasi tetap 60 detik dan panjang WAV sesuai.
const { time, lines: audio, tempo } = await fit(script, spoken.clips, SR, async (pcm, _, tempo) => pcm.slice(0, Math.floor(pcm.length / tempo)).buffer);
assert.ok(tempo <= 1.22 && tempo >= .9);
assert.ok(Math.abs(time.total - 60) < .1, String(time.total));
assert.equal(mix(time, audio, new Int16Array(SR)).length, 44 + Math.round(time.total * SR) * 2);
assert.equal(new Int16Array(mix(time, [], new Int16Array(SR).fill(500)).buffer, 44)[100], 500);
// Volume hanya mengubah musik, bukan narasi.
assert.equal(new Int16Array(mix(time, [], new Int16Array(SR).fill(500), .5).buffer, 44)[100], 250);
assert.deepEqual(mix(time, audio, new Int16Array(SR).fill(500), 0), mix(time, audio));

// Musik: susunan bawaan tiap tema sah dan berbeda, jawaban AI diperiksa, dan bagian yang salah diganti.
const sheets = Object.keys(TEMA).map(tema => musikBawaan({ ...script, gaya: { ...script.gaya, tema } }));
for (const sheet of sheets) assert.deepEqual(rapikanMusik(JSON.parse(JSON.stringify(sheet)), sheets[0]), { musik: sheet, masalah: [] });
assert.equal(new Set(sheets.map(s => s.suasana + s.melodiA)).size, sheets.length);
const fixed = rapikanMusik({ musik: { ...sheets[4], tempo: "300", tangga: "Minor", melodiA: "1 2 3", kick: "x... x... x... x...", energi: [1, 2, 3, 4, 5, 4, 3, 2], suara: "terompet" } }, sheets[0]);
assert.deepEqual(fixed.masalah.map(m => m.split(" ")[0]), ["suara", "melodiA"]);
assert.deepEqual([fixed.musik.tempo, fixed.musik.tangga, fixed.musik.kick, fixed.musik.energi, fixed.musik.melodiA], [150, "minor", "x...x...x...x...", "1 2 3 4 5 4 3 2", sheets[0].melodiA]);
const replies = [JSON.stringify({ ...sheets[4], akor: "1 9" }), JSON.stringify(sheets[4])], prompts = [];
assert.deepEqual(await writeMusic("Krakatau", script, ["Cerah; 96 BPM"], async (_, messages) => { prompts.push(messages.at(-1).content); return replies[prompts.length - 1]; }), sheets[4]);
assert.ok(prompts[0].includes(script.adegan[0].narasi1) && prompts[0].includes("Cerah; 96 BPM") && prompts[0].includes(aturanMusik(8)));
assert.match(prompts[1], /akor harus/);
await assert.rejects(writeMusic("x", script, [], async () => "maaf"), /musik/);

// Setiap durasi di setiap kerangka: jumlah adegan, perintah, naskah tersimpan, gambar, waktu, dan energi musiknya cocok.
for (const durasi of DURASI) for (const kerangka of Object.keys(KERANGKA)) {
  const n = jumlahAdegan(durasi), topik = { topik: "Letusan Krakatau", kerangka, penonton: "Umum", durasi }, sent = [];
  assert.equal(jenisAdegan(kerangka, durasi).length, n);
  const made = await writeScript(topik, async (system, messages, schema) => {
    sent.push(system);
    if (schema.properties.sudut) return "{}"; // Rencana kosong diisi jenis yang belum dipakai.
    const wanted = Object.keys(schema.properties).filter(k => k.startsWith("adegan"));
    assert.equal(wanted.length, n);
    const kinds = wanted.map(k => Object.entries(JENIS).find(([, j]) => Object.keys(j.kolom).join() === Object.keys(schema.properties[k].properties).join())[0]);
    return JSON.stringify(fill(kinds));
  }, () => {});
  assert.equal(sent.length, kerangka === "otomatis" ? 2 : 1);
  assert.match(sent[0], new RegExp(`berjumlah ${Math.round(95 * n / 8)} sampai ${Math.round(135 * n / 8)} kata`));
  assert.equal(durasiNaskah(made), durasi);
  assert.deepEqual(rapikan(JSON.parse(JSON.stringify(made)), kerangka, { paksa: true }).naskah, made);
  assert.ok(Math.abs(waktuPerkiraan(made).total - durasi) < .1);
  const clips = Array.from({ length: n * 2 }, () => tone(3, SR));
  const fitted = await fit(made, clips, SR, async (pcm, _, tempo) => pcm.slice(0, Math.floor(pcm.length / tempo)).buffer);
  assert.ok(Math.abs(fitted.time.total - durasi) < .1, `${kerangka} ${durasi}: ${fitted.time.total}`);
  const sheet = musikBawaan(made);
  assert.equal(sheet.energi.split(" ").length, n);
  assert.deepEqual(rapikanMusik(sheet, sheet).masalah, []);
  if (kerangka === "proses") assert.match(sent[0], new RegExp(`naik sampai adegan${jenisAdegan(kerangka, durasi).indexOf("puncak") + 1},`));
}

// Ejaan ucapan mengubah suara, bukan subtitle.
assert.equal(pronounce("Hamburan Rayleigh, rayleighan.", "Rayleigh = Reili\nrusak"), "Hamburan Reili, rayleighan.");
assert.match(subtitles(time), /^1\n00:00:0\d,\d{3} --> [\s\S]*Rayleigh/);
console.log("video: ok");
