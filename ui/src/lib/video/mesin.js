// Mesin gambar. Fungsi murni dari (naskah, waktu) ke gambar, dipakai oleh
// pratinjau, gambar timeline, dan render di worker.
import { JENIS, TEMA, acakDari, durasiNaskah, kunciIkon } from './skema.js';
import { buatFilm } from './film.js';
import { buatHorizontal } from './horizontal.js';
import { datang, lenting, pose, watakDari } from './gerak.js';

export const FPS = 30;
export const ukuranVideo = orientasi => orientasi === 'horizontal'
  ? { width: 1920, height: 1080 } : { width: 1080, height: 1920 };
const KREM = '#FFF6E6', TAU = Math.PI * 2;

const jepit = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x));
const campur = (a, b, k) => a + (b - a) * k;
const masuk = (t, a, d = .6) => 1 - Math.pow(1 - jepit((t - a) / d), 3);
const rgba = (h, a) => `rgba(${parseInt(h.slice(1, 3), 16)},${parseInt(h.slice(3, 5), 16)},${parseInt(h.slice(5, 7), 16)},${a})`;

export const perkiraanDurasi = s => .35 + String(s || '').length * .061;

// Sisa waktu dibagi rata ke semua adegan supaya durasi total sesuai `durasiNaskah`.
export function susunWaktu(naskah, durasi, target = durasiNaskah(naskah)) {
  const AWAL = .3, JEDA = .18, AKHIR = .3, n = naskah.adegan.length;
  const dasar = durasi.reduce((s, d) => s + AWAL + d[0] + JEDA + d[1] + AKHIR, 0);
  const sisa = Math.max(0, target - dasar) / n;
  let t = 0;
  const adegan = naskah.adegan.map((a, i) => {
    const mulai = t, a1 = mulai + AWAL + sisa * .3, b1 = a1 + durasi[i][0], a2 = b1 + JEDA, b2 = a2 + durasi[i][1];
    t = b2 + AKHIR + sisa * .7;
    return { mulai, selesai: t, kalimat: [{ teks: a.narasi1, a: a1, b: b1 }, { teks: a.narasi2, a: a2, b: b2 }] };
  });
  return { adegan, total: Math.ceil(t * FPS - 1e-6) / FPS };
}
export const waktuPerkiraan = naskah => {
  const d = naskah.adegan.map(a => [perkiraanDurasi(a.narasi1), perkiraanDurasi(a.narasi2)]);
  const jumlah = d.flat().reduce((a, b) => a + b, 0), k = Math.min(1, (durasiNaskah(naskah) - naskah.adegan.length * .78) / jumlah);
  return susunWaktu(naskah, d.map(x => x.map(v => v * k)));
};
export const daftarIkon = naskah => [...new Set(naskah.adegan.flatMap((a, i) => Object.entries(a).filter(([k]) => k.startsWith('ikon')).map(([k, v]) => kunciIkon(k, v, i))))];

/** `panggung` (lihat `panggung.js`) menggantikan pemandangan dan gambar pemain dengan benda 3D. */
export function buatPelukis(g, naskah, waktu, ikon, panggung = null) {
  const { tema, latar, acak } = naskah.gaya;
  // Gambar timeline memakai kanvas 1:10 dengan rasio yang sama seperti hasil ekspor.
  const horizontal = g.canvas.width > g.canvas.height;
  const { width: W, height: H } = ukuranVideo(horizontal ? 'horizontal' : 'vertical');
  const P = TEMA[tema] || TEMA.langit, [A1, A2, A3] = P.aksen;
  const film = !!JENIS[naskah.adegan[0]?.jenis]?.film;
  const TINTA = !film && P.tinta || KREM, SALAH = P.salah || '#FF6A5A', BENAR = P.benar || '#5FD39A', ALAS = film ? '#080C18' : P.latar[0];
  // Diubah per adegan film: warna langit, dan jarak yang sudah ditempuh kamera.
  const alam = { udara: P.udara, surya: P.udara[2], lari: 0 };
  // Satu angka acak per naskah menentukan semua variasi, jadi pratinjau dan render tetap sama.
  const pilih = (n, untuk) => acak ? acakDari(acak + untuk) % n : 0;
  const GAYA_KARTU = pilih(3, 'kartu'), GAYA_JUDUL = pilih(3, 'judul'), GANTI = pilih(4, 'ganti'), SUDUT = [38, 26, 8][GAYA_KARTU];

  const tampak = (a, f) => { if (a <= 0) return; g.save(); g.globalAlpha *= jepit(a); f(); g.restore(); };
  const huruf = (u, tebal) => { g.font = `${u}px VideoSans${tebal}`; };
  function pecah(s, lebar) {
    const o = []; let l = '';
    for (const k of String(s).split(' ')) { const n = l ? l + ' ' + k : k; if (l && g.measureText(n).width > lebar) { o.push(l); l = k; } else l = n; }
    if (l) o.push(l); return o;
  }
  // Perkecil huruf sampai teks muat, lalu seimbangkan panjang barisnya.
  function muat(s, lebar, baris, ukuran, tebal, min = 26) {
    let u = ukuran, l;
    for (;; u -= 2) { huruf(u, tebal); l = pecah(s, lebar); if ((l.length <= baris && l.every(x => g.measureText(x).width <= lebar)) || u <= min) break; }
    for (let w = lebar - 12; w > lebar * .4; w -= 12) { const v = pecah(s, w); if (v.length > l.length || v.some(x => g.measureText(x).width > w)) break; l = v; }
    return { u, l, lebar: Math.max(0, ...l.map(x => g.measureText(x).width)) };
  }
  function tulis(s, x, y, lebar, { ukuran = 50, tebal = 600, warna = TINTA, rata = 'center', baris = 1, spasi = 1.14, tepi = 0 } = {}) {
    const m = muat(s, lebar, baris, ukuran, tebal); huruf(m.u, tebal);
    g.fillStyle = warna; g.textAlign = rata; g.textBaseline = 'alphabetic';
    const h = m.u * spasi, y0 = y - (m.l.length - 1) * h / 2 + m.u * .35;
    if (tepi) { g.strokeStyle = 'rgba(4,8,20,.7)'; g.lineWidth = tepi; g.lineJoin = 'round'; m.l.forEach((b, i) => g.strokeText(b, x, y0 + i * h)); }
    m.l.forEach((b, i) => g.fillText(b, x, y0 + i * h));
    return m;
  }
  const bulat = (x, y, r, w) => { g.beginPath(); g.arc(x, y, r, 0, TAU); g.fillStyle = w; g.fill(); };
  const kotak = (x, y, w, h, r, warna) => { g.beginPath(); g.roundRect(x, y, w, h, r); g.fillStyle = warna; g.fill(); };
  const garis = (x1, y1, x2, y2, w, tebal) => { g.beginPath(); g.moveTo(x1, y1); g.lineTo(x2, y2); g.strokeStyle = w; g.lineWidth = tebal; g.lineCap = 'round'; g.stroke(); };
  // Waktu dan narasi adegan yang sedang dilukis; diisi `satu`.
  let kini = { t: 0, bicara: 0, sejak: 9, n: 0, d: 1 };
  /** Gambar pemain atau benda selebar `u`: model 3D bila ada, selain itu gambar datarnya. */
  const tempelIkon = (e, x, y, u, q = g) => panggung?.punya(e) ? panggung.benda(q, e, kini, x, y, u) : q.drawImage(ikon.get(e), x, y, u, u);
  const TAPAK = ['jalan', 'lompat', 'orang', 'kendaraan', 'tumbuh', 'benda', 'getar'];
  /** Karakter hidup: muncul melenting, bergerak menurut wataknya, dan bertumpu di kakinya. */
  function gambar(e, x, y, u, k = 1, masuki = false) {
    if (!ikon.get(e) || k <= 0) return;
    const w = watakDari(e), utama = u >= 230, { t, bicara, sejak } = kini, fase = utama ? 0 : acakDari(e + x) % 600 / 100;
    const tiba = masuki ? datang(w, t) : null, p = pose(w, tiba ? Math.max(0, t - 1.8) : t + fase, { luas: utama ? Math.min(1, u / 400) : 0, bicara, sejak });
    if (tiba?.sisa > 0) { p.x += tiba.sisa * (W + u * .6 - x) / u; p.y += (tiba.y || 0) - (w === 'terbang' ? tiba.sisa * .5 : 0); p.r += tiba.r || 0; p.hadap = 1; }
    const l = tiba ? 1 : lenting(1 - Math.cbrt(1 - jepit(k))) * p.besar, kaki = y + u * .44, cx = x + p.x * u;
    if (utama && TAPAK.includes(w)) tampak(k * .24, () => { const s = Math.max(.35, 1 + p.y * 2.2) * l; g.beginPath(); g.ellipse(cx, kaki, u * .34 * s, u * .045 * s, 0, 0, TAU); g.fillStyle = '#000'; g.fill(); });
    if (u >= 340) hiasan(w, t, cx, y, u, k, p);
    tampak(tiba ? 1 : k * 3, () => {
      // Yang bertapak berputar di kakinya; yang mengapung dan berputar di tengahnya.
      const poros = TAPAK.includes(w) || w === 'nyala' ? .44 : 0, sy = Math.max(.1, p.sy), arah = Math.abs(p.hadap) < .12 ? .12 : p.hadap;
      g.translate(cx, y + (p.y + poros) * u); g.rotate(p.r); g.transform(1, 0, p.miring, 1, 0, 0); g.scale(l * (2 - sy) * arah, l * sy); tempelIkon(e, -u / 2, -u / 2 - poros * u, u);
    });
  }
  /** Efek kecil di sekitar karakter utama. */
  function hiasan(w, t, x, y, u, k, p) {
    if (k < 1) for (let n = 0; n < 12; n++) { const q = n / 12 * TAU, j = u * (.42 + .3 * k); tampak(1 - k, () => bulat(x + Math.cos(q) * j, y + Math.sin(q) * j, 13 * (1 - k * .6), P.aksen[n % 3])); }
    const titik = (n, laju, f) => { for (let i = 0; i < n; i++) { const z = (t * laju + i / n) % 1; tampak(Math.sin(z * Math.PI) * .8 * jepit(k), () => f(z, i)); } };
    if (w === 'jalan' && p.langkah > .2) titik(4, 1.6, (z, i) => bulat(x + p.hadap * u * (.28 + z * .22), y + u * (.43 - z * .1), 8 + z * 16, rgba(TINTA, .3 * p.langkah * (i % 2 ? 1 : .6))));
    if (w === 'renang' || w === 'cair') titik(6, .4, (z, i) => { g.beginPath(); g.arc(x + (tetap(i) - .5) * u * .9 + Math.sin(z * 9 + i) * 14, y + u * (.35 - z * .95), 8 + tetap(i + 9) * 14, 0, TAU); g.strokeStyle = rgba(TINTA, .8); g.lineWidth = 5; g.stroke(); });
    if (w === 'nyala') titik(8, .7, (z, i) => bulat(x + (tetap(i) - .5) * u * .8 + Math.sin(z * 8 + i) * 18, y + u * (.2 - z * .85), 10 * (1 - z) + 3, P.aksen[i % 3]));
    if (w === 'getar' && t % 1.9 < .9) for (let i = 0; i < 2; i++) { const z = jepit(t % 1.9 / .9 - i * .2); tampak((1 - z) * .7, () => { g.beginPath(); g.arc(x, y, u * (.5 + z * .3), 0, TAU); g.strokeStyle = A2; g.lineWidth = 9 * (1 - z) + 2; g.stroke(); }); }
    if (w === 'tumbuh') titik(4, .22, (z, i) => { g.translate(x + (tetap(i) - .5) * u * 1.1 + Math.sin(z * 7 + i) * 30, y + u * (z * .9 - .4)); g.rotate(z * 6 + i); g.beginPath(); g.ellipse(0, 0, 15, 7, 0, 0, TAU); g.fillStyle = P.aksen[i % 3]; g.fill(); });
    if (w === 'denyut' || w === 'putar') titik(6, .3, (z, i) => { const q = i / 6 * TAU + t * .3, j = u * (.52 + .08 * Math.sin(t * 2 + i)); bulat(x + Math.cos(q) * j, y + Math.sin(q) * j, 5 + 7 * z, A2); });
  }
  const gradien = (w, lebar = W, tinggi = H) => { const q = g.createLinearGradient(0, 0, 0, tinggi); w.forEach((c, i) => q.addColorStop(i / (w.length - 1), c)); g.fillStyle = q; g.fillRect(0, 0, lebar, tinggi); };

  /** Kartu isi: polos, bergaris tepi, atau dengan bayangan warna. */
  function kartu(x, y, w, h, warna) {
    if (GAYA_KARTU === 2) kotak(x + 14, y + 14, w, h, SUDUT, warna);
    kotak(x, y, w, h, SUDUT, GAYA_KARTU === 1 ? rgba(P.kartu, .55) : P.kartu);
    if (GAYA_KARTU === 1) { g.strokeStyle = warna; g.lineWidth = 6; g.stroke(); }
  }
  /** Papan di atas pemandangan supaya teks selalu terbaca. */
  const papan = (x, y, w, h) => kotak(x, y, w, h, SUDUT, rgba(ALAS, .86));

  const tetap = n => acakDari('pola' + n) / 4294967296;   // angka semu-acak yang sama di setiap gambar
  // Ruang latar yang lebih lebar menambah pemandangan di kedua sisi. Skala seragam
  // menjaga bentuk objek dan menempatkan garis tanah di bawah pemain pada kedua rasio.
  const LW = horizontal ? 2400 : W, LH = 1920;
  const ruang = { skala: W / LW, atas: horizontal ? 410 : 0 };
  const ombak = (warna, y, t, f) => { g.beginPath(); g.moveTo(0, LH); for (let x = 0; x <= LW + 12; x += 12) g.lineTo(x, y + f(x, t)); g.lineTo(LW, LH); g.fillStyle = warna; g.fill(); };
  const matahari = (x, y, r) => { if (alam.surya) { bulat(x, y, r * 1.5, rgba(alam.surya, .25)); bulat(x, y, r, rgba(alam.surya, .8)); } };
  /** Deretan benda yang bergeser pelan; `n` tetap menempel pada bendanya. */
  const deret = (jarak, laju, t, f) => { const geser = (t + alam.lari) * laju, awal = Math.floor(geser / jarak) - 1; for (let n = awal; n <= awal + LW / jarak + 3; n++) f(n * jarak - geser, n); };
  const lingkar = (v, n) => (v % n + n) % n;
  const PEMANDANGAN = {
    bukit(t) { [[1290, 60, .004], [1385, 46, .0062], [1490, 30, .005]].forEach(([y, a, f], i) => ombak(P.bukit[i], y, t, x => { const q = x + (t + alam.lari) * (6 + i * 5); return Math.sin(q * f + i * 2.1) * a + Math.sin(q * f * 2.3 + i) * a * .3; })); },
    laut(t) {
      matahari(LW - 280, 1130, 130);
      [[1230, 12, .012], [1330, 20, .009], [1450, 28, .007]].forEach(([y, a, f], i) => ombak(P.bukit[i], y, t, x => { const q = x + alam.lari * (6 + i * 5); return Math.sin(q * f + t * (.7 + i * .3) + i) * a + Math.sin(q * f * 2.7 - t) * a * .35; }));
      for (let n = 0; n < (horizontal ? 36 : 16); n++) { const x = lingkar(tetap(n) * (LW + 120) + t * 14 - alam.lari * 14, LW + 120) - 60, y = 1270 + tetap(n + 50) * 420; garis(x, y, x + 40 + tetap(n + 90) * 70, y, rgba(alam.udara[2], .35), 5); }
    },
    rimba(t) {
      [[1250, 150, 1.05, 4], [1370, 190, 1.35, 8], [1530, 250, 1.8, 13]].forEach(([y, jarak, u, laju], i) => {
        g.fillStyle = P.bukit[i]; g.fillRect(0, y, LW, LH - y);
        deret(jarak, laju, t, (x, n) => {
          const k = u * (.75 + tetap(n + i * 97) * .5), h = 300 * k; g.fillStyle = P.bukit[i];
          if (tetap(n * 3 + i) > .45) for (let b = 0; b < 3; b++) { g.beginPath(); g.moveTo(x, y - h + b * h * .24); g.lineTo(x - 48 * k - b * 16 * k, y - h * .5 + b * h * .25); g.lineTo(x + 48 * k + b * 16 * k, y - h * .5 + b * h * .25); g.fill(); }
          else { g.fillRect(x - 9 * k, y - h * .6, 18 * k, h * .62); bulat(x, y - h * .7, 70 * k, P.bukit[i]); bulat(x - 46 * k, y - h * .55, 48 * k, P.bukit[i]); bulat(x + 46 * k, y - h * .55, 48 * k, P.bukit[i]); }
        });
      });
    },
    gurun(t) {
      matahari(270, 800, 150);
      [[1240, 60, .0013], [1360, 52, .0017], [1490, 38, .0015]].forEach(([y, a, f], i) => ombak(P.bukit[i], y, t, x => { const q = lingkar((x + (t + alam.lari) * (4 + i * 4)) * f + i * .37, 1); const z = q < .72 ? q / .72 : (1 - q) / .28; return -z * z * (3 - 2 * z) * a * 2.4 + a; }));
    },
    kota(t) {
      [[1080, 150, 3], [1230, 180, 6], [1380, 220, 10]].forEach(([y, jarak, laju], i) => deret(jarak, laju, t, (x, n) => {
        const h = tetap(n + i * 61) * 300, w = jarak * .9, atas = y - h; g.fillStyle = P.bukit[i]; g.fillRect(x, atas, w, LH - atas);
        if (tetap(n + i * 13) > .7) g.fillRect(x + w / 2 - 5, atas - 80, 10, 80);
        if (i) for (let b = 0; b < 7; b++) for (let c = 0; c < 3; c++) if (tetap(n * 31 + b * 7 + c + i) > .5) { g.fillStyle = rgba(A2, .55); g.fillRect(x + w * (.16 + c * .26), atas + 40 + b * 70, w * .14, 34); }
      }));
    },
    angkasa(t) {
      for (let n = 0; n < 90; n++) bulat(lingkar(tetap(n) * LW - alam.lari * (2 + tetap(n + 400) * 12), LW), tetap(n + 200) * LH, 1.5 + tetap(n + 400) * 4, rgba(TINTA, .25 + .5 * Math.abs(Math.sin(t * .8 + n))));
      bulat(LW - 220, 760, 130, P.bukit[0]); g.save(); g.translate(LW - 220, 760); g.rotate(-.35); g.beginPath(); g.ellipse(0, 0, 220, 48, 0, 0, TAU); g.strokeStyle = rgba(A2, .7); g.lineWidth = 12; g.stroke(); g.restore();
      bulat(180 + Math.sin(t * .3) * 20, 1010, 46, A3);
      bulat(LW / 2, 2560, 1200, P.bukit[1]); bulat(LW / 2, 2640, 1200, P.bukit[2]);
    },
    sel(t) {
      for (let n = 0; n < 15; n++) {
        const r = 60 + tetap(n) * 130, x = lingkar(tetap(n + 30) * LW - alam.lari * 12 + 200, LW + 400) - 200 + Math.sin(t * .5 + n) * 26, y = 620 + tetap(n + 60) * 1250 + Math.cos(t * .4 + n * 2) * 26, w = P.bukit[n % 3];
        bulat(x, y, r, rgba(w, .6)); g.strokeStyle = w; g.lineWidth = 7; g.stroke(); bulat(x + r * .2, y - r * .1, r * .32, rgba(P.aksen[n % 3], .75));
      }
    },
    sirkuit(t) {
      for (let n = 0; n < LW / 90; n++) {
        const x = lingkar(50 + n * 90 - alam.lari * 12, LW + 180) - 90, y = 640 + tetap(n) * 560, belok = (tetap(n + 20) > .5 ? 1 : -1) * 90, w = P.aksen[n % 3], jalur = [[x, LH], [x, y + 90], [x + belok, y], [x + belok, y - 160]];
        g.beginPath(); jalur.forEach(([a, b], i) => i ? g.lineTo(a, b) : g.moveTo(a, b)); g.strokeStyle = rgba(w, .45); g.lineWidth = 8; g.lineJoin = 'round'; g.stroke();
        bulat(x + belok, y - 160, 20, w); bulat(x + belok, y - 160, 9, ALAS); butir(x, LH - ((t * 210 + tetap(n + 40) * 900) % Math.max(200, LH - y - 90)), w);
      }
    },
    abstrak(t) {
      for (let n = 0; n < 14; n++) {
        const x = lingkar(tetap(n) * LW - alam.lari * 12 + 200, LW + 400) - 200, y = 600 + tetap(n + 30) * 1250, u = 70 + tetap(n + 60) * 130; g.save(); g.translate(x, y + Math.sin(t * .5 + n) * 24); g.rotate(t * (tetap(n + 9) - .5) * .5 + n);
        g.beginPath(); if (n % 3 === 0) g.arc(0, 0, u, 0, TAU); else if (n % 3 === 1) g.roundRect(-u, -u, u * 2, u * 2, 20); else { g.moveTo(0, -u); g.lineTo(u, u * .8); g.lineTo(-u, u * .8); g.closePath(); }
        if (n % 2) { g.fillStyle = rgba(P.aksen[n % 3], .4); g.fill(); } else { g.strokeStyle = rgba(P.aksen[(n + 1) % 3], .6); g.lineWidth = 14; g.stroke(); } g.restore();
      }
    },
    awan(t) {
      matahari(LW - 320, 620, 120);
      [[1130, 230, 3, .4], [1290, 270, 7, .65], [1450, 320, 13, .95]].forEach(([y, jarak, laju, a], i) => {
        g.beginPath(); g.rect(0, y + 60, LW, LH);
        deret(jarak, laju, t, (x, n) => { for (let b = 0; b < 3; b++) { const r = 90 + tetap(n * 5 + b + i * 71) * 70, bx = x + b * jarak * .33, by = y + 40 - tetap(n * 7 + b + i) * 50; g.moveTo(bx + r, by); g.arc(bx, by, r, 0, TAU); } });
        g.fillStyle = `rgba(255,255,255,${a})`; g.fill();
      });
    },
    air(t) {
      gradien([P.udara[1], P.bukit[1], P.bukit[2]], LW, LH);
      for (let n = 0; n < Math.ceil((LW + 300) / 230); n++) { const x = lingkar(n * 230 - alam.lari * 4, LW + 300) - 150, b = Math.sin(t * .5 + n) * 40; g.beginPath(); g.moveTo(x, 0); g.lineTo(x + 90, 0); g.lineTo(x + 330 + b, LH); g.lineTo(x + 90 + b, LH); g.fillStyle = rgba(alam.udara[2], .1); g.fill(); }
      [[1330, 34, .004], [1470, 26, .006]].forEach(([y, a, f], i) => {
        const w = i ? P.bukit[2] : P.bukit[1], laju = 6 + i * 7;
        deret(170 + i * 60, laju, t, (x, n) => { const h = 150 + tetap(n + i * 40) * 260; g.beginPath(); g.moveTo(x - 22, y + 60); for (let z = 0; z <= 1; z += .2) g.lineTo(x - 20 * (1 - z) + Math.sin(t * 1.4 + z * 4 + n) * 34 * z, y + 40 - h * z); for (let z = 1; z >= 0; z -= .2) g.lineTo(x + 20 * (1 - z) + Math.sin(t * 1.4 + z * 4 + n) * 34 * z, y + 40 - h * z); g.fillStyle = w; g.fill(); });
        ombak(w, y, t, x => Math.sin((x + (t + alam.lari) * laju) * f + i * 2) * a);
      });
    },
    tanah(t) {
      gradien([P.bukit[0], P.bukit[1], P.bukit[2]], LW, LH);
      deret(150, 5, t, (x, n) => { const h = 260 + tetap(n) * 420, b = (tetap(n + 7) - .5) * 220; g.beginPath(); g.moveTo(x, 0); g.bezierCurveTo(x + b, h * .4, x - b, h * .6, x + b * .6, h); g.strokeStyle = rgba(P.bukit[2], .75); g.lineWidth = 10 + tetap(n + 3) * 16; g.lineCap = 'round'; g.stroke(); });
      deret(120, 9, t, (x, n) => { g.beginPath(); g.ellipse(x, 640 + tetap(n + 11) * 680, 24 + tetap(n + 5) * 50, 18 + tetap(n + 6) * 30, tetap(n) * 3, 0, TAU); g.fillStyle = rgba(P.bukit[n & 1 ? 0 : 2], .55); g.fill(); });
      ombak(P.bukit[2], 1430, t, x => Math.sin((x + (t + alam.lari) * 14) * .008) * 26 + Math.sin((x + (t + alam.lari) * 14) * .021) * 9);
    },
    ruang(t) {
      g.fillStyle = P.bukit[1]; g.fillRect(0, 0, LW, LH);
      deret(760, 7, t, (x, n) => {
        kotak(x + 60, 520, 330, 430, 18, P.bukit[2]); const q = g.createLinearGradient(0, 540, 0, 930); alam.udara.forEach((c, i) => q.addColorStop(i / 2, c)); kotak(x + 80, 540, 290, 390, 8, q);
        g.fillStyle = P.bukit[2]; g.fillRect(x + 219, 540, 12, 390); g.fillRect(x + 80, 729, 290, 12);
        for (let r = 0; r < 2; r++) { kotak(x + 450, 700 + r * 260, 270, 18, 6, P.bukit[2]); for (let b = 0; b < 3; b++) { const h = 60 + tetap(n * 9 + r * 3 + b) * 90; kotak(x + 470 + b * 84, 700 + r * 260 - h, 58, h, 10, rgba(P.aksen[(b + r) % 3], .6)); } }
      });
      deret(520, 9, t, (x, n) => { const b = Math.sin(t * .8 + n) * 10; garis(x, 0, x + b, 330, P.bukit[2], 8); bulat(x + b, 400, 150, 'rgba(255,226,160,.16)'); bulat(x + b, 372, 40, '#FFE9B8'); kotak(x + b - 62, 318, 124, 44, [44, 44, 6, 6], P.bukit[2]); });
      g.fillStyle = P.bukit[2]; g.fillRect(0, 1370, LW, LH); deret(240, 16, t, x => garis(x, 1372, x - 120, LH, rgba(P.bukit[1], .5), 6));
    },
  };
  // Film memilih lokasi per bidikan. Infografik memakai satu lokasi untuk seluruh naskah.
  if (horizontal) for (const [tempat, latar2D] of Object.entries(PEMANDANGAN))
    PEMANDANGAN[tempat] = t => { g.save(); g.scale(ruang.skala, ruang.skala); g.translate(0, -ruang.atas); latar2D(t); g.restore(); };
  const benda = PEMANDANGAN[latar] || PEMANDANGAN.bukit, malam = ['angkasa', 'sirkuit', 'abstrak'].includes(latar);
  /** Latar adegan ini: panggung 3D, atau ilustrasi AI (`gambar.js`) dua lapis yang bergeser dengan laju berbeda. */
  const adaLatar = () => !!panggung || ikon.has(`latar:${kini.n}:dekat`);
  function lukisLatar() {
    if (!adaLatar()) return false;
    if (panggung) { panggung.latar(g, kini, alam.lari); return true; }
    const { n, t, d } = kini, k = jepit(t / d), jauhnya = alam.lari ? horizontal ? 150 : 290 : 32;
    g.save();
    g.imageSmoothingQuality = 'high';   // tanpa ini tepinya bergerigi di WebKitGTK
    if (horizontal) { g.scale(ruang.skala, ruang.skala); g.translate(0, -ruang.atas); }
    [['jauh', .35, 1.05, .02], ['dekat', 1, 1.07, .06]].forEach(([lapis, laju, awal, maju]) => {
      const im = ikon.get(`latar:${n}:${lapis}`), w = LH * im.width / im.height, geser = jauhnya * laju, s = Math.max(awal + maju * k, (LW / 2 + geser + 6) / (w / 2));
      g.save(); g.translate(LW / 2 + (2 * k - 1) * geser, 1150 + Math.sin(t * .8) * 5 * laju); g.scale(s, s); g.drawImage(im, -w / 2, -1150, w, LH); g.restore();
    });
    g.restore();
    return true;
  }
  const alasIkon = (x, y, r) => adaLatar() || bulat(x, y, r, rgba(ALAS, .3));
  const pemandangan = t => { if (lukisLatar()) return; gradien(malam ? P.latar : [...P.udara, P.udara[2]]); benda(t); };
  const gelap = t => {
    if (lukisLatar()) {
      // Pekat di balik judul, tipis di balik kartu supaya kejadiannya tetap terlihat.
      const q = g.createLinearGradient(0, 0, 0, H), pekat = P.tinta ? .9 : .8, tipis = P.tinta ? .66 : naskah.adegan[kini.n].jenis === 'batang' ? .6 : .4;   // label grafik tidak berkartu
      [[0, pekat], [.24, pekat * .92], [.4, tipis], [1, tipis]].forEach(([y, a]) => q.addColorStop(y, rgba(P.latar[0], a)));
      g.fillStyle = q; g.fillRect(0, 0, W, H); return;
    }
    gradien(P.latar);
    tampak(P.tinta ? .22 : .16, () => benda(t));
  };
  const judul = (s, t) => {
    if (horizontal) {
      const k = masuk(t, .1), kiri = GAYA_JUDUL === 1;
      tampak(k, () => {
        if (kiri) kotak(100, 92, 14, 96 * k, 7, A1);
        tulis(s, kiri ? 154 : W / 2, 140 + (1 - k) * 30, 1620, { ukuran: 92, tebal: 800, rata: kiri ? 'left' : 'center' });
        if (GAYA_JUDUL === 2) { const w = 110 * masuk(t, .4); garis(W / 2 - w, 216, W / 2 + w, 216, A2, 12); }
      });
      return;
    }
    const k = masuk(t, .1); tampak(k, () => {
      if (GAYA_JUDUL === 1) { const m = muat(s, 860, 2, 96, 800), h = m.l.length * m.u * 1.1; kotak(70, 370 - h / 2 * k, 14, h * k, 7, A1); tulis(s, 118 - (1 - k) * 40, 370, 860, { ukuran: 96, tebal: 800, baris: 2, spasi: 1.1, rata: 'left' }); return; }
      const m = tulis(s, 540, 370 + (1 - k) * 30, 900, { ukuran: 96, tebal: 800, baris: 2, spasi: 1.1 });
      if (GAYA_JUDUL === 2) { const y = 370 + (m.l.length - 1) * m.u * .55 + m.u * .75, w = 110 * masuk(t, .4); garis(540 - w, y, 540 + w, y, A2, 12); }
    });
  };
  const isyarat = (i, n, d) => .35 + i * Math.max(.3, (d - 1.6) / n);   // elemen muncul mengikuti panjang adegan
  const cakram = (x, y, r, w, k) => tampak(k, () => { bulat(x, y, r * campur(.85, 1, k), P.kartu); g.beginPath(); g.arc(x, y, r * campur(.85, 1, k), 0, TAU); g.strokeStyle = w; g.lineWidth = 8; g.stroke(); });
  const butir = (x, y, w) => { bulat(x, y, 20, rgba(w, .25)); bulat(x, y, 11, w); };

  /** Pertanyaan pembuka dua baris dengan ukuran huruf yang sama. */
  function tanya(a, t, x, y, rata = 'center') {
    const u = Math.min(muat(a.judul1, 860, 1, 112, 800).u, muat(a.judul2, 860, 1, 112, 800).u), k = masuk(t, .1), m = masuk(t, .5);
    tampak(k, () => tulis(a.judul1, x, y - 66, 870, { ukuran: u, tebal: 800, rata })); tampak(m, () => tulis(a.judul2, x, y + 66 + (1 - m) * 24, 870, { ukuran: u, tebal: 800, rata, warna: A2 }));
  }
  /** Bulatan centang atau silang. */
  function tanda(x, y, benar, warna, garisnya) {
    bulat(x, y, 52, warna); g.beginPath();
    if (benar) { g.moveTo(x - 24, y + 1); g.lineTo(x - 7, y + 19); g.lineTo(x + 25, y - 19); } else { g.moveTo(x - 20, y - 20); g.lineTo(x + 20, y + 20); g.moveTo(x + 20, y - 20); g.lineTo(x - 20, y + 20); }
    g.strokeStyle = garisnya; g.lineWidth = 13; g.lineCap = g.lineJoin = 'round'; g.stroke();
  }

  // Tiap jenis adegan punya satu atau dua tata letak (pembuka tiga); yang pertama adalah dasar.
  const LUKIS = horizontal ? buatHorizontal({
    g, P, ALAS, TINTA, BENAR, SALAH, panggung, kini: () => kini, pilih, masuk, isyarat, tampak, rgba, alasIkon,
    pemandangan, gelap, kotak, kartu, papan, bulat, cakram, garis, tanda, gambar, judul, tanya, tulis,
  }) : {
    pembuka: [(a, t) => {
      pemandangan(t);
      const k = masuk(t, .15, .8); alasIkon(540, 985, 290 * k);
      gambar(a.ikon, 540, 985, 400, k);
      papan(60, 250, 960, 330);
      tanya(a, t, 540, 416);
    }, (a, t) => {
      pemandangan(t); const k = masuk(t, .15, .8), y = 1080 + (1 - k) * 60;
      alasIkon(540, 700, 330 * k); gambar(a.ikon, 540, 700, 540, k);
      kotak(0, y, W, 370, 0, rgba(ALAS, .9)); kotak(0, y, W * k, 14, 0, A2); tanya(a, t, 540, y + 195);
    }, (a, t) => {
      gelap(t); const k = masuk(t, .1, .9); tanya(a, t, 80, 420, 'left');
      bulat(640, 1080, 400 * k, A1); bulat(640, 1080, 330 * k, rgba(ALAS, .25)); gambar(a.ikon, 640, 1080, 520, k);
    }],
    fokus: [(a, t, d) => {
      gelap(t); judul(a.judul, t); const cx = 540, cy = 960;
      [[270, 640], [810, 640], [540, 1330]].forEach(([x, y], i) => {
        const k = masuk(t, isyarat(i, 3, d)); tampak(k, () => {
          garis(cx, cy, campur(cx, x, k), campur(cy, y, k), P.aksen[i], 8);
          const m = muat(a['label' + (i + 1)], 400, 1, 56, 600), w = m.lebar + 80; kotak(x - w / 2, y - 55, w, 110, 55, P.aksen[i]);
          tulis(a['label' + (i + 1)], x, y, 400, { ukuran: 56, warna: ALAS });
        });
      });
      const k = masuk(t, .15); cakram(cx, cy, 235 + Math.sin(t * 2) * 5, A1, k); gambar(a.ikon, cx, cy, 310, k);
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t); const k = masuk(t, .15); cakram(540, 740, 205, A1, k); gambar(a.ikon, 540, 740, 270, k);
      for (let i = 0; i < 3; i++) { const m = masuk(t, isyarat(i, 3, d)), y = 1000 + i * 155, x = 130 + (1 - m) * (i % 2 ? 80 : -80); tampak(m, () => { kartu(x, y, 820, 125, P.aksen[i]); bulat(x + 72, y + 62, 24, P.aksen[i]); tulis(a['label' + (i + 1)], x + 130, y + 62, 650, { ukuran: 62, tebal: 800, rata: 'left' }); }); }
    }],
    alur: [(a, t, d) => {
      gelap(t); judul(a.judul, t); const N = [[250, 670], [830, 950], [250, 1230]];
      for (let i = 0; i < 2; i++) {
        const k = masuk(t, isyarat(i + 1, 3, d) - .2, .7), [x1, y1] = N[i], [x2, y2] = N[i + 1];
        if (k <= 0) continue;
        garis(x1, y1, campur(x1, x2, k), campur(y1, y2, k), rgba(TINTA, .22), 12);
        if (k > .98) for (let n = 0; n < 4; n++) { const z = (t * .35 + n / 4) % 1; butir(campur(x1, x2, z), campur(y1, y2, z), P.aksen[i]); }
      }
      N.forEach(([x, y], i) => {
        const k = masuk(t, isyarat(i, 3, d)); cakram(x, y, 130, P.aksen[i], k); gambar(a['ikon' + (i + 1)], x, y, 165, k);
        const kiri = x < 540; tampak(k, () => tulis(a['label' + (i + 1)], kiri ? x + 165 : x - 165, y + (i === 1 ? 0 : i === 0 ? -20 : 20), 470, { ukuran: 62, tebal: 800, rata: kiri ? 'left' : 'right' }));
      });
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t); const N = [[205, 720], [540, 1040], [875, 720]];
      for (let i = 0; i < 2; i++) {
        const k = masuk(t, isyarat(i + 1, 3, d) - .2, .7), [x1, y1] = N[i], [x2, y2] = N[i + 1]; if (k <= 0) continue;
        garis(x1, y1, campur(x1, x2, k), campur(y1, y2, k), rgba(TINTA, .22), 12);
        if (k > .98) for (let n = 0; n < 3; n++) { const z = (t * .4 + n / 3) % 1; butir(campur(x1, x2, z), campur(y1, y2, z), P.aksen[i]); }
      }
      N.forEach(([x, y], i) => { const k = masuk(t, isyarat(i, 3, d)); cakram(x, y, 145, P.aksen[i], k); gambar(a['ikon' + (i + 1)], x, y, 185, k); tampak(k, () => tulis(a['label' + (i + 1)], x, y + 225, 330, { ukuran: 56, tebal: 800, baris: 2 })); });
    }],
    langkah: [(a, t, d) => {
      gelap(t); judul(a.judul, t);
      for (let i = 0; i < 3; i++) {
        const k = masuk(t, isyarat(i, 3, d)), y = 560 + i * 285, dx = (1 - k) * 60;
        if (i < 2) tampak(masuk(t, isyarat(i + 1, 3, d) - .1), () => garis(180, y + 235, 180, y + 290, P.aksen[i], 10));
        tampak(k, () => {
          kartu(70 + dx, y, 926, 240, P.aksen[i]); bulat(180 + dx, y + 120, 80, rgba(P.aksen[i], .28)); gambar(a['ikon' + (i + 1)], 180 + dx, y + 120, 116);
          bulat(110 + dx, y + 36, 34, P.aksen[i]); tulis(String(i + 1), 110 + dx, y + 36, 60, { ukuran: 44, tebal: 800, warna: ALAS });
          tulis(a['langkah' + (i + 1)], 295 + dx, y + 120, 680, { ukuran: 58, rata: 'left', baris: 2 });
        });
      }
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t);
      for (let i = 0; i < 3; i++) {
        const k = masuk(t, isyarat(i, 3, d)), y = 560 + i * 290, x = 60 + i * 80;
        tampak(k, () => { const s = y + (1 - k) * 60; kartu(x, s, 790, 250, P.aksen[i]); tulis(String(i + 1), x + 85, s + 125, 120, { ukuran: 170, tebal: 800, warna: P.aksen[i] }); tulis(a['langkah' + (i + 1)], x + 170, s + 125, 400, { ukuran: 54, rata: 'left', baris: 3 }); bulat(x + 680, s + 125, 92, rgba(P.aksen[i], .35)); gambar(a['ikon' + (i + 1)], x + 680, s + 125, 130, k); });
      }
    }],
    siklus: [(a, t, d) => {
      gelap(t); judul(a.judul, t); const cx = 540, cy = 940, R = 290, k = masuk(t, .3, Math.max(1.2, d - 2.2));
      g.beginPath(); g.arc(cx, cy, R, -Math.PI / 2, -Math.PI / 2 + TAU * k); g.strokeStyle = rgba(TINTA, .28); g.lineWidth = 14; g.lineCap = 'round'; g.stroke();
      for (let n = 0; n < 8; n++) { const z = (n / 8 + t * .09) % 1; if (z < k - .02) { const q = -Math.PI / 2 + z * TAU; butir(cx + Math.cos(q) * R, cy + Math.sin(q) * R, A2); } }
      for (let i = 0; i < 4; i++) {
        const q = -Math.PI / 2 + i * Math.PI / 2, x = cx + Math.cos(q) * R, y = cy + Math.sin(q) * R, m = masuk(t, isyarat(i, 4, d));
        cakram(x, y, 105, [A1, A2, A3, A1][i], m); gambar(a['ikon' + (i + 1)], x, y, 135, m);
        tampak(m, () => { const l = a['label' + (i + 1)], z = muat(l, 320, 1, 48, 800).lebar + 36; kotak(x - z / 2, y + 120, z, 64, 20, P.kartu); tulis(l, x, y + 152, 320, { ukuran: 48, tebal: 800 }); });
      }
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t); const N = [[60, 570], [570, 570], [570, 1030], [60, 1030]], w = [A1, A2, A3, A1];
      N.forEach(([x, y], i) => { const k = masuk(t, isyarat(i, 4, d)); tampak(k, () => { kartu(x, y + (1 - k) * 40, 436, 380, w[i]); gambar(a['ikon' + (i + 1)], x + 218, y + 150, 190, k); tulis(a['label' + (i + 1)], x + 218, y + 310, 390, { ukuran: 54, tebal: 800 }); }); });
      [[540, 760, 0], [790, 997, 1], [540, 1220, 2], [290, 997, 3]].forEach(([x, y, q], i) => tampak(masuk(t, isyarat(i, 4, d) + .5), () => {
        g.save(); g.translate(x, y); g.rotate(q * Math.PI / 2); bulat(0, 0, 44, w[i]); g.beginPath(); g.moveTo(-14, -18); g.lineTo(18, 0); g.lineTo(-14, 18); g.closePath(); g.fillStyle = ALAS; g.fill(); g.restore();
      }));
    }],
    perbandingan: [(a, t, d) => {
      gelap(t); judul(a.judul, t);
      ['A', 'B'].forEach((s, i) => {
        const k = masuk(t, isyarat(i, 2, d)), x = i ? 560 : 60, w = P.aksen[i], m = x + 223;
        tampak(k, () => {
          const y = 580 + (1 - k) * 50; kartu(x, y, 446, 800, w); if (!GAYA_KARTU) kotak(x, y, 446, 24, [38, 38, 0, 0], w);
          bulat(m, y + 235, 155, rgba(w, .22)); gambar(kunciIkon('ikon' + s, a['ikon' + s]), m, y + 235, 220);
          tulis(a['nama' + s], m, y + 470, 400, { ukuran: 72, tebal: 800, warna: w }); tulis(a['ciri' + s], m, y + 640, 390, { ukuran: 50, baris: 4, spasi: 1.22 });
        });
      });
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t);
      ['A', 'B'].forEach((s, i) => { const k = masuk(t, isyarat(i, 2, d)), y = 560 + i * 450, w = P.aksen[i], x = 60 + (1 - k) * (i ? 120 : -120); tampak(k, () => {
        kartu(x, y, 946, 400, w); const p = i ? x + 736 : x + 210, q = i ? x + 60 : x + 400; bulat(p, y + 200, 145, rgba(w, .22)); gambar(kunciIkon('ikon' + s, a['ikon' + s]), p, y + 200, 210);
        tulis(a['nama' + s], q, y + 110, 490, { ukuran: 76, tebal: 800, warna: w, rata: 'left' }); tulis(a['ciri' + s], q, y + 250, 490, { ukuran: 52, baris: 3, rata: 'left', spasi: 1.2 }); }); });
    }],
    batang: [(a, t, d) => {
      gelap(t); judul(a.judul, t);
      for (let i = 1; i <= 3; i++) {
        const y = 590 + (i - 1) * 235, m = isyarat(i - 1, 3, d), k = masuk(t, m, 1);
        tampak(masuk(t, .2 + i * .08), () => { tulis(a['label' + i], 80, y, 900, { ukuran: 58, tebal: 800, rata: 'left' }); kotak(80, y + 50, 920, 96, [0, 18, 18, 0], rgba(TINTA, .1)); });
        kotak(80, y + 50, Math.max(6, 920 * a['nilai' + i] / 100 * k), 96, [0, 18, 18, 0], P.aksen[i - 1]);
      }
      tampak(masuk(t, .5), () => tulis('Perbandingan relatif, bukan angka pasti', 80, 1345, 900, { ukuran: 38, warna: rgba(TINTA, .75), rata: 'left' }));
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t);
      if (panggung) panggung.batang(g, kini.n, t, [1, 2, 3].map(i => a['nilai' + i] * masuk(t, isyarat(i - 1, 3, d), 1)), { x: 540, dasar: 1230, jarak: 320, tinggi: 660 });
      else garis(70, 1260, 1010, 1260, rgba(TINTA, .4), 8);
      for (let i = 1; i <= 3; i++) {
        const x = 90 + (i - 1) * 320, k = masuk(t, isyarat(i - 1, 3, d), 1), h = Math.max(14, 660 * a['nilai' + i] / 100 * k);
        if (!panggung) kotak(x, 1256 - h, 260, h, [SUDUT / 2, SUDUT / 2, 0, 0], P.aksen[i - 1]);
        tampak(masuk(t, .2 + i * .08), () => tulis(a['label' + i], x + 130, 1335, 300, { ukuran: 48, tebal: 800, baris: 2 }));
      }
      tampak(masuk(t, .5), () => tulis('Perbandingan relatif, bukan angka pasti', 540, 1445, 900, { ukuran: 36, warna: rgba(TINTA, .8) }));
    }],
    fakta: [(a, t, d) => {
      gelap(t); judul(a.judul, t);
      [['mitos', 'MITOS', SALAH, 0], ['fakta', 'FAKTA', BENAR, 1]].forEach(([n, cap, w, i]) => {
        const k = masuk(t, isyarat(i, 2, d)), y = 570 + i * 420;
        tampak(k, () => {
          kartu(70, y + (1 - k) * 40, 926, 380, w); tanda(170, y + 95, i, w, ALAS);
          tulis(cap, 245, y + 95, 600, { ukuran: 60, tebal: 800, warna: w, rata: 'left' }); tulis(a[n], 120, y + 255, 840, { ukuran: 58, rata: 'left', baris: 3, spasi: 1.18 });
        });
      });
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t);
      [['mitos', 'MITOS', SALAH, 0], ['fakta', 'FAKTA', BENAR, 1]].forEach(([n, cap, w, i]) => { const k = masuk(t, isyarat(i, 2, d), .7), y = 550 + i * 445; tampak(k, () => {
        g.save(); g.translate((1 - k) * (i ? W : -W), 0); kotak(0, y, W, 415, 0, w); tanda(140, y + 105, i, ALAS, w);
        tulis(cap, 220, y + 105, 600, { ukuran: 70, tebal: 800, warna: ALAS, rata: 'left' }); tulis(a[n], 80, y + 285, 920, { ukuran: 62, tebal: 800, rata: 'left', baris: 3, spasi: 1.14, warna: ALAS }); g.restore(); }); });
    }],
    penutup: [(a, t, d) => {
      pemandangan(t); const k = masuk(t, .1), m = masuk(t, isyarat(1, 2, d) - .3, .7);
      gambar(a.ikon, 540, 1040, 360, k);
      tampak(k, () => {
        papan(60, 290, 960, 480); tulis(a.istilah, 540, 475, 860, { ukuran: 132, tebal: 800, baris: 2, spasi: 1.04, warna: A2 });
        tampak(m, () => tulis(a.ringkas, 540, 685, 860, { ukuran: 52, baris: 2 }));
      });
    }, (a, t, d) => {
      gelap(t); const k = masuk(t, .1), m = masuk(t, isyarat(1, 2, d) - .3, .7);
      bulat(540, 640, 270 * k, A2); gambar(a.ikon, 540, 640, 350, k);
      tampak(k, () => tulis(a.istilah, 540, 1080 + (1 - k) * 40, 940, { ukuran: 136, tebal: 800, baris: 2, spasi: 1.04 }));
      garis(540 - 160 * m, 1255, 540 + 160 * m, 1255, A2, 12); tampak(m, () => tulis(a.ringkas, 540, 1355, 900, { ukuran: 56, baris: 2 }));
    }],
    sorotan: [(a, t, d) => {
      gelap(t); const k = masuk(t, .15), m = masuk(t, .5, .7), n = masuk(t, isyarat(1, 2, d) - .3);
      cakram(540, 520, 190, A1, k); gambar(a.ikon, 540, 520, 250, k);
      tampak(m, () => tulis(a.besar, 540, 930, 960, { ukuran: Math.round(campur(200, 300, m)), tebal: 800, warna: A2 })); tampak(n, () => tulis(a.arti, 540, 1230 + (1 - n) * 30, 880, { ukuran: 72, baris: 3 }));
    }, (a, t, d) => {
      g.fillStyle = A2; g.fillRect(0, 0, W, H); const k = masuk(t, .1, .8), n = masuk(t, isyarat(1, 2, d) - .3);
      for (let i = 0; i < 3; i++) { g.beginPath(); g.arc(540, 1060, (300 + i * 170 + (t * 40) % 170) * k, 0, TAU); g.strokeStyle = rgba(ALAS, .14); g.lineWidth = 22; g.stroke(); }
      tampak(k, () => tulis(a.besar, 80, 420, 920, { ukuran: 290, tebal: 800, warna: ALAS, rata: 'left' })); tampak(n, () => tulis(a.arti, 80, 690, 900, { ukuran: 70, baris: 3, warna: ALAS, rata: 'left' }));
      gambar(a.ikon, 540, 1130, 460, k);
    }],
    linimasa: [(a, t, d) => {
      gelap(t); judul(a.judul, t); garis(130, 620, 130, 620 + 760 * masuk(t, .3, Math.max(1.2, d - 2.4)), rgba(TINTA, .3), 12);
      for (let i = 0; i < 3; i++) { const k = masuk(t, isyarat(i, 3, d)), y = 640 + i * 285, w = P.aksen[i]; tampak(k, () => {
        bulat(130, y + 30, 34 * k, w); bulat(130, y + 30, 14, ALAS); const x = 220 + (1 - k) * 60, z = muat(a['waktu' + (i + 1)], 560, 1, 56, 800).lebar + 60; kotak(x, y - 18, z, 96, SUDUT, w); tulis(a['waktu' + (i + 1)], x + z / 2, y + 30, 560, { ukuran: 56, tebal: 800, warna: ALAS });
        tulis(a['peristiwa' + (i + 1)], x, y + 162, 780, { ukuran: 58, baris: 2, rata: 'left' }); }); }
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t);
      for (let i = 0; i < 3; i++) { const k = masuk(t, isyarat(i, 3, d)), y = 560 + i * 290, w = P.aksen[i]; tampak(k, () => { const x = 60 + (1 - k) * 80; kartu(x, y, 946, 250, w); kotak(x, y, 330, 250, SUDUT, w); tulis(a['waktu' + (i + 1)], x + 165, y + 125, 290, { ukuran: 66, tebal: 800, baris: 2, warna: ALAS }); tulis(a['peristiwa' + (i + 1)], x + 370, y + 125, 540, { ukuran: 56, baris: 3, rata: 'left' }); }); }
    }],
    akibat: [(a, t, d) => {
      gelap(t); judul(a.judul, t); const k = masuk(t, .2);
      for (let i = 0; i < 3; i++) {
        const m = masuk(t, isyarat(i + 1, 4, d)), x = 50 + i * 330, w = P.aksen[i]; if (m <= 0) continue;
        garis(540, 780, campur(540, x + 160, m), campur(780, 950, m), w, 10);
        tampak(m, () => { kartu(x, 950 + (1 - m) * 40, 306, 460, w); gambar(a['ikon' + (i + 1)], x + 153, 1090, 170, m); tulis(a['akibat' + (i + 1)], x + 153, 1290, 270, { ukuran: 48, tebal: 800, baris: 3 }); });
      }
      tampak(k, () => { kotak(140, 560, 800, 230, SUDUT, TINTA); gambar(a.ikon, 270, 675, 160, k); tulis(a.sebab, 380, 675, 530, { ukuran: 66, tebal: 800, baris: 2, rata: 'left', warna: ALAS }); });
    }, (a, t, d) => {
      gelap(t); judul(a.judul, t); const k = masuk(t, .2); cakram(230, 985, 175, TINTA, k); gambar(a.ikon, 230, 960, 200, k); tampak(k, () => tulis(a.sebab, 230, 1240, 360, { ukuran: 54, tebal: 800, baris: 3 }));
      for (let i = 0; i < 3; i++) { const m = masuk(t, isyarat(i + 1, 4, d)), y = 570 + i * 290, w = P.aksen[i]; if (m <= 0) continue; garis(410, 985, campur(410, 500, m), campur(985, y + 125, m), w, 10); tampak(m, () => { kartu(500, y, 510, 250, w); gambar(a['ikon' + (i + 1)], 595, y + 125, 130, m); tulis(a['akibat' + (i + 1)], 680, y + 125, 310, { ukuran: 48, tebal: 800, baris: 3, rata: 'left' }); }); }
    }],
    kuis: [(a, t, d, jawab) => {
      gelap(t); const k = masuk(t, .1), buka = masuk(t, jawab, .4); bulat(540, 260, 70 * k, A2); tampak(k, () => { tulis('?', 540, 260, 100, { ukuran: 100, tebal: 800, warna: ALAS }); tulis(a.pertanyaan, 540, 480, 920, { ukuran: 80, tebal: 800, baris: 3, spasi: 1.1 }); });
      for (let i = 1; i <= 3; i++) {
        const m = masuk(t, .3 + i * .25), y = 680 + (i - 1) * 245, benar = i === Math.round(a.jawaban), w = P.aksen[i - 1];
        tampak(m * (benar ? 1 : 1 - buka * .6), () => {
          kartu(80, y + (1 - m) * 40, 906, 200, w); if (benar && buka > 0) tampak(buka, () => kotak(80, y, 906, 200, SUDUT, BENAR));
          if (benar && buka > .5) tanda(180, y + 100, 1, ALAS, BENAR); else { bulat(180, y + 100, 52, w); tulis('ABC'[i - 1], 180, y + 100, 80, { ukuran: 62, tebal: 800, warna: ALAS }); }
          tulis(a['pilihan' + i], 280, y + 100, 670, { ukuran: 64, tebal: 800, rata: 'left', baris: 2, warna: benar && buka > .5 ? ALAS : TINTA });
        });
      }
    }],
    cerita: [(a, t, d) => {
      pemandangan(t); const k = masuk(t, .15, .8); papan(60, 235, 960, 285); judul(a.judul, t); if (pilih(2, 'cermin')) { g.translate(W, 0); g.scale(-1, 1); }
      gambar(a.ikon1, 175, 1235, 250, masuk(t, isyarat(0, 2, d) + .2)); gambar(a.ikon2, 905, 1235, 250, masuk(t, isyarat(1, 2, d)));
      const diam = ['terbang', 'putar'].includes(watakDari(a.ikon)); gambar(a.ikon, 540, diam ? 880 : 1130, 480, k, true);
    }],
  };

  // Sisakan tata letak dengan latar terlihat dan grafik tegak untuk objek 3D.
  if (panggung && !horizontal) {
    LUKIS.pembuka.pop();
    LUKIS.penutup.pop();
    LUKIS.sorotan.pop();
    LUKIS.batang.shift();
  }
  const sutradara = film ? buatFilm({ g, W, H, naskah, muat, ruang, P, ikon, alam, pilih, tetap, tampak, gradien, bulat, garis, tulis, hiasan, lukisLatar, tempelIkon, panggung, PEMANDANGAN, kini: () => kini }) : null;
  Object.assign(LUKIS, sutradara?.LUKIS);

  function teksNarasi(t) {
    for (const s of waktu.adegan) for (const [i, k] of s.kalimat.entries()) {
      const akhir = i ? s.selesai - .1 : s.kalimat[1].a - .06; if (t < k.a - .06 || t >= akhir) continue;
      tampak((t - k.a + .06) / .12, () => {
        if (film) return tulis(k.teks, W / 2, horizontal ? 946 : 1590, horizontal ? 1620 : 900, { ukuran: horizontal ? 50 : 56, baris: 2, warna: '#FFFFFF', spasi: 1.24, tepi: 14 });
        const m = muat(k.teks, horizontal ? 1620 : 820, 2, horizontal ? 48 : 54, 600, horizontal ? 26 : 38);
        const h = m.u * 1.26, w = m.lebar + 76, tinggi = m.l.length * h + 44, y = horizontal ? H - 56 - tinggi : 1505;
        kotak((W - w) / 2, y, w, tinggi, 26, 'rgba(6,12,26,.94)'); huruf(m.u, 600); g.fillStyle = KREM; g.textAlign = 'center'; g.textBaseline = 'alphabetic';
        m.l.forEach((b, n) => g.fillText(b, W / 2, y + 22 + h * (n + .74)));
      });
    }
  }

  return function lukis(t) {
    let i = waktu.adegan.findIndex(s => t < s.selesai); if (i < 0) i = waktu.adegan.length - 1;
    const satu = n => {
      const s = waktu.adegan[n], a = naskah.adegan[n], daftar = LUKIS[a.jenis];
      const k = s.kalimat.find(x => t >= x.a && t < x.b);
      kini = { n, d: s.selesai - s.mulai, t: t - s.mulai, bicara: k ? jepit((t - k.a) / .2) * jepit((k.b - t) / .2) : 0, sejak: k ? t - k.a : 9 };
      g.save(); daftar[pilih(daftar.length, a.jenis)](a, t - s.mulai, s.selesai - s.mulai, s.kalimat[1].a - s.mulai); g.restore();
    };
    g.globalAlpha = 1;
    if (film) { sutradara.sambung(i, naskah.adegan[i].jenis, t - waktu.adegan[i].mulai, satu, t); teksNarasi(t); return; }
    const k = (t - waktu.adegan[i].mulai) / (GANTI ? .5 : .3);
    if (i && k < 1) {
      const e = 1 - Math.pow(1 - jepit(k), 3), geser = (n, x, y) => { g.save(); g.translate(x, y); g.beginPath(); g.rect(0, 0, W, H); g.clip(); satu(n); g.restore(); };
      if (GANTI === 1) { geser(i - 1, -W * e, 0); geser(i, W * (1 - e), 0); }
      else if (GANTI === 2) { geser(i - 1, 0, -H * e); geser(i, 0, H * (1 - e)); }
      else if (GANTI === 3) { satu(i - 1); g.save(); g.beginPath(); g.arc(W / 2, H / 2, 1110 * e, 0, TAU); g.clip(); satu(i); g.restore(); }
      else { satu(i - 1); g.save(); g.globalAlpha = jepit(k); satu(i); g.restore(); }
    } else satu(i);
    teksNarasi(t);
    g.fillStyle = rgba(A2, .95); g.fillRect(0, H - 12, W * jepit(t / waktu.total), 12);
  };
}
