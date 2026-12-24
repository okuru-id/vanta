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
  // Panggung WebGL hanya ada di browser. Di sini diganti pencatat, untuk memastikan pelukis
  // menyerahkan pemandangan, pemain, dan grafik ke panggung dengan waktu yang benar.
  let staged = [];
  const stage = { latar: (_, { n, t, d }, lari) => staged.push(["latar", n, t, d, lari]), punya: () => true, benda: (_, e, { t }, x, y, u) => { assert.ok([t, x, y, u].every(Number.isFinite) && u > 0); staged.push(["benda", e, t]); }, batang: (_, n, t, nilai) => staged.push(["batang", n, t, ...nilai]) };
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
    assert.deepEqual(sample(buatPelukis(...args, null), 2), base);
    const at = (draw, t) => { staged = []; sample(draw, t); return staged; };
    const draw = buatPelukis(...args, stage), first = at(draw, 2);
    assert.equal(first[0][0], "latar", latar);
    assert.notDeepEqual(at(draw, 3), first);
    at(draw, 24);
    assert.deepEqual(at(draw, 2), first);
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
      const draw = buatPelukis(g, info, time, icons, visual === "three" ? stage : null);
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
        const i = kinds.indexOf("batang"), chart = time.adegan[i].selesai - 1, bars = () => { staged = []; sample(draw, chart); return staged.find(s => s[0] === "batang"); }, before = bars();
        assert.ok(before.slice(1).every(Number.isFinite));
        info.adegan[i].nilai2 = 90;
        assert.notDeepEqual(bars(), before);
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

// Ilustrasi AI: tiap benda digambar sekali, yang rusak diminta ulang, dan yang sudah jadi tidak hilang.
{
  const { adeganKurang, bacaGambar, buatPerintahGambar, gambarKosong, kurang, lepasGambar } = await import("../ui/src/lib/video/gambar.js");
  const { drawScenes } = await import("../ui/src/lib/video/script.ts");
  const script = movie.naskah, all = script.adegan.map((_, i) => i), good = "<g>" + "<path d='M0 0L9 9' fill='#123456'/>".repeat(12) + "</g>";
  const order = buatPerintahGambar("x", script, gambarKosong(), 0);
  assert.deepEqual(order.skema.required.slice(0, 3), ["jauh", "dekat", "benda1"]);
  assert.match(order.pengguna, /DILARANG menggambar mata/);
  for (const bad of ["", "<path/>", good + "<text>a</text>", good + "<image href='x'/>", good + "<use href='https://x.y/z'/>", good + "<path onload='x'/>", good + "<rect fill='url(http://x)'/>"])
    assert.equal(bacaGambar({ jauh: good, dekat: bad, benda1: good }, order).masalah.length, 1, bad);
  assert.deepEqual(bacaGambar({ jauh: `<svg viewBox="0 0 1 1">${good}<use href='#a'/><rect fill='url(#b)'/></svg>`, dekat: good, benda1: good }, order).masalah, []);
  const answer = order => JSON.stringify(Object.fromEntries([...order.matchAll(/^  (jauh|dekat|benda\d):/gm)].map(m => [m[1], good])));
  let open = 0, most = 0, closed = 0, first = true;
  const ai = reply => () => { most = Math.max(most, ++open); return { ask: async (_, messages) => { await new Promise(done => setTimeout(done, 1)); return reply(messages); }, close: () => { open--; closed++; } }; };
  let art = gambarKosong(), seen = [];
  assert.equal(await drawScenes("x", script, art, ai(messages => { if (first) { first = false; return "maaf"; } return answer(messages[0].content); }), () => false, (next, done, total) => { art = next; seen.push(`${done}/${total}`); }), 0);
  assert.deepEqual([most, closed, open, seen.at(-1)], [3, all.length, 0, `${all.length}/${all.length}`]);
  assert.deepEqual(Object.keys(art.latar).map(Number), all);
  assert.deepEqual(Object.keys(art.benda).sort(), daftarIkon(script).sort());
  // Menggambar ulang satu adegan hanya melepas latarnya dan benda yang pertama muncul di sana.
  const last = all.length - 1, freed = lepasGambar(script, art, last);
  assert.deepEqual(adeganKurang(script, freed), [last]);
  assert.ok(freed.benda[script.adegan[0].ikon] && art.latar[last]);
  assert.deepEqual(kurang(script, gambarKosong(), 0).benda, [script.adegan[0].ikon]);
  // Agent yang tidak bisa dijalankan berhenti cepat, bukan dicoba untuk setiap adegan.
  closed = 0;
  await assert.rejects(drawScenes("x", script, gambarKosong(), ai(() => { throw new Error("kuota habis"); }), () => false, () => {}), /kuota habis/);
  assert.ok(closed <= 3);
  assert.equal(await drawScenes("x", script, art, ai(() => assert.fail()), () => false, () => {}), 0);
  // Pelukis memakai ilustrasi datar di gaya Canvas, dan hanya panggungnya di gaya 3D.
  let drawn = [];
  const g = new Proxy({ globalAlpha: 1, canvas: ukuranVideo("horizontal"), drawImage: (...a) => { for (const n of a.slice(1)) assert.ok(Number.isFinite(n)); drawn.push(a[0].name); } }, { get: (o, k) => k in o ? o[k] : (...a) => k === "measureText" ? { width: a[0].length * 20 } : { addColorStop() {} } });
  for (const [naskah, nama] of [[script, "film"], [rapikan(CONTOH.isi, "penjelasan").naskah, "infografik"]]) for (const visual of ["canvas", "three"]) {
    const pictures = new Map(daftarIkon(naskah).map(e => [e, { name: e, width: 9, height: 9 }])), time = waktuPerkiraan(naskah);
    naskah.adegan.forEach((_, i) => ["jauh", "dekat"].forEach(l => pictures.set(`latar:${i}:${l}`, { name: `latar${i}${l}`, width: 1720, height: 1920 })));
    const scenes = new Set(), stage = { latar: (_, { n }) => scenes.add(n), punya: () => true, benda() {}, batang() {} };
    const paint = buatPelukis(g, naskah, time, pictures, visual === "three" ? stage : null);
    drawn = [];
    time.adegan.forEach(s => paint((s.mulai + s.selesai) / 2));
    assert.equal(new Set(drawn.filter(n => n?.startsWith("latar"))).size, visual === "canvas" ? naskah.adegan.length * 2 : 0, `${nama} ${visual}`);
    if (visual === "three") { assert.equal(scenes.size, naskah.adegan.length); assert.deepEqual(drawn.filter(Boolean), []); }
  }
}

// Model 3D: teks AI diperiksa, panggung bawaan memakai bahasa yang sama, dan hanya yang kurang yang diminta.
{
  const { bacaModel, buatPerintahModel, periksaModel } = await import("../ui/src/lib/video/model.js"), { panggungBawaan } = await import("../ui/src/lib/video/bawaan.js"), { gambarKosong, lepasGambar } = await import("../ui/src/lib/video/gambar.js");
  const { CAHAYA, LATAR } = await import("../ui/src/lib/video/skema.js"), { drawScenes } = await import("../ui/src/lib/video/script.ts"), script = rapikan(CONTOH_FILM.isi, CONTOH_FILM.kerangka).naskah;
  const m = bacaModel("langit #123,#456,#789; kabut #ffffff 1,2; grup p=1,0,-2 g=goyang sebar=5 {; tabung u=.4,2 w=#7a4a2a; grup {; bola w=#3f9; }; }; pipa t=0,0,0|1,1,0; mata u=.2; pipa w=#ffffff; kubus p=1; bola g=terbang p=x");
  assert.deepEqual(m.bagian.map(b => b.b), ["grup", "pipa", "mata", "bola"]);
  assert.deepEqual(m.bagian[0].anak.map(b => b.b), ["tabung", "grup"]);
  assert.deepEqual([m.bagian[0].anak[0].u, m.bagian[0].anak[1].anak[0].w, m.bagian[0].sebar.n, m.bagian[3].g, m.bagian[3].p, m.bagian[3].u], [[.4, 2, .4], "#33ff99", 5, undefined, [0, 0, 0], [1, 1, 1]]);
  assert.equal(m.salah.length, 2);
  for (const tempat of Object.keys(LATAR)) for (const cahaya of Object.keys(CAHAYA)) for (const tema of Object.keys(TEMA)) {
    const n = structuredClone(script); n.gaya.tema = tema; Object.assign(n.adegan[0], { tempat, cahaya });
    const s = bacaModel(panggungBawaan(n, 0, TEMA[tema]));
    assert.deepEqual(s.salah, [], tempat);
    assert.ok(s.langit && s.kabut && s.cahaya && s.jumlah >= 4, tempat);
  }
  const place = "langit #112233,#445566; " + "bola u=1 w=#ffffff;".repeat(12), thing = "bola u=1;".repeat(5), order = buatPerintahModel("x", script, gambarKosong(), 0);
  assert.deepEqual(order.skema.required, ["latar", "benda1"]);
  assert.deepEqual(periksaModel({ latar: place, benda1: thing }, order).masalah, []);
  for (const bad of ["", "bola", "ular u=1; ".repeat(20) + thing, "bola u=1; ".repeat(12)]) assert.equal(periksaModel({ latar: bad, benda1: thing }, order).masalah.length, 1, bad.slice(0, 20));
  const reply = async (_, messages) => JSON.stringify(Object.fromEntries([...messages[0].content.matchAll(/^  (latar|benda\d):/gm)].map(([, k]) => [k, k === "latar" ? place : thing])));
  let art;
  assert.equal(await drawScenes("x", script, gambarKosong(), () => ({ ask: reply, close() {} }), () => false, next => { art = next; }, "", "three"), 0);
  assert.equal(art.latar[2], place);
  assert.deepEqual(buatPerintahModel("x", script, lepasGambar(script, art, 2), 2).skema.required[0], "latar");
}

// A lawan B = duel: pihaknya sama sepanjang video, dan dua pihak beremoji sama tetap punya gambar masing-masing.
{
  const { kunciIkon } = await import("../ui/src/lib/video/skema.js"), { buatPerintahGambar, gambarKosong, kurang } = await import("../ui/src/lib/video/gambar.js");
  assert.deepEqual([kunciIkon("ikon", "🐊", 3), kunciIkon("ikonA", "🐊", 0), kunciIkon("ikonRinciB", "🐊", 3)], ["🐊", "🐊A", "🐊3B"]);
  assert.equal(watakDari("🐊A"), watakDari("🐊"));
  for (const durasi of DURASI) {
    const kinds = jenisAdegan("banding", durasi), { naskah, fatal } = rapikan(fill(kinds), "banding", { durasi });
    assert.deepEqual(fatal, []);
    assert.equal(kinds[0], "tanding"); assert.equal(kinds.at(-1), "putusan");
    assert.ok(kinds.every(j => JENIS[j].film === "duel"));
    Object.assign(naskah.adegan[0], { ikonA: "🐊", ikonB: "🐊", namaA: "Buaya", namaB: "Aligator" });
    assert.deepEqual(kurang(naskah, gambarKosong(), 0).benda, ["🐊A", "🐊B"]);
    assert.equal(new Set(naskah.adegan.flatMap((_, i) => kurang(naskah, gambarKosong(), i).benda)).size, daftarIkon(naskah).length);
    const order = buatPerintahGambar("x", naskah, gambarKosong(), 1);
    assert.match(order.pengguna, /Sisi kiri adalah dunia Buaya, sisi kanan dunia Aligator/);
    assert.match(order.pengguna, /\(A = Buaya; teks pendek: teks pendek\)/);
    for (const orientation of ["vertical", "horizontal"]) for (const jawaban of ["A", "B"]) {
      let depth = 0;
      const used = new Set(), g = new Proxy({ globalAlpha: 1, canvas: ukuranVideo(orientation), drawImage: im => used.add(im.name) }, { get: (o, k) => k in o ? o[k] : (...args) => {
        for (const a of args) if (typeof a === "number") assert.ok(Number.isFinite(a), `${String(k)}(${args})`);
        if (k === "arc" || k === "ellipse") assert.ok(args[2] >= 0, `${k}(${args})`);
        if (k === "save") depth++; else if (k === "restore") depth--;
        return k === "measureText" ? { width: args[0].length * 20 } : { addColorStop() {} };
      } });
      for (const a of naskah.adegan) if (a.jenis === "tebak") a.jawaban = jawaban;
      const time = waktuPerkiraan(naskah), paint = buatPelukis(g, naskah, time, new Map(daftarIkon(naskah).map(e => [e, { name: e }])));
      for (let t = 0; t <= time.total; t += .23) paint(t);
      assert.equal(depth, 0);
      assert.deepEqual([...used].filter(Boolean).sort(), daftarIkon(naskah).sort());
    }
  }
  assert.match(buatPerintah({ ...topic, kerangka: "banding" }).sistem, /duel dua pihak/);
  // Proyek A lawan B dari sebelum menjadi duel tetap tampil dengan adegan lamanya.
  const kinds = ["pembuka", "perbandingan", "fokus", "batang", "langkah", "alur", "fakta", "penutup"], data = fill(kinds);
  const old = { kerangka: "banding", gaya: { tema: "hutan", latar: "laut", acak: 3 }, adegan: kinds.map((jenis, i) => ({ jenis, ...data[`adegan${i + 1}`], ...(jenis === "batang" && { nilai1: 100, nilai2: 100, nilai3: 100 }) })) };
  assert.deepEqual(rapikan(structuredClone(old), "banding", { paksa: true }).naskah, old);
}
