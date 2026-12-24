// Adegan film untuk kerangka Proses: satu tokoh menjalani prosesnya lewat bidikan kamera,
// bukan papan dan kartu. Tokoh menghadap dan berjalan ke kiri; `arah` membalik seluruh film.
import { CAHAYA, JENIS } from './skema.js';
import { buatDuel } from './duel.js';
import { halus, langkah, lenting, pose, watakDari } from './gerak.js';

const TAU = Math.PI * 2, PUTIH = '#FFF6E6', sin = Math.sin, cos = Math.cos;
const jepit = x => Math.max(0, Math.min(1, x)), campur = (a, b, k) => a + (b - a) * k;
const TAPAK = ['jalan', 'lompat', 'orang', 'kendaraan', 'tumbuh', 'benda', 'getar', 'nyala'];
const MELAYANG = ['terbang', 'putar'];
// Benda yang wajahnya sudah tergambar di emojinya, jadi tidak diberi wajah lagi.
const BERWAJAH = /[🤖👽👾💀☠🧸🎃🤡👹👺🌝🌚🌞🌛🌜⛄☃🪆🗿👻🧚]/u;
/** Tokoh benda yang mata dan mulutnya digambar mesin. */
export const diberiWajah = e => ['benda', 'cair', 'nyala', 'getar', 'putar', 'denyut'].includes(watakDari(e)) && !BERWAJAH.test(e);
const TERBUKA = ['bukit', 'laut', 'rimba', 'gurun', 'kota', 'awan'], GELAP = ['angkasa', 'sirkuit', 'abstrak'];
const TANAH = 1430;   // garis kaki pemain, di atas subtitle

export function buatFilm({ g, W, H, naskah, muat, ruang, P, ikon, alam, pilih, tetap, tampak, gradien, bulat, garis, tulis, hiasan, lukisLatar, tempelIkon, panggung, PEMANDANGAN, kini }) {
  // Di duel, A tetap di kiri dan B di kanan.
  const duel = JENIS[naskah.adegan[0].jenis].film === 'duel', arah = duel ? 0 : pilih(2, 'arah'), horizontal = W > H;
  // Koordinat gerak pemain bertumpu pada x=540 dan garis tanah yang sama.
  // Di layar lebar kamera juga melihat ruang di kiri dan kanan lintasan awal.
  const ekstra = (W / ruang.skala - 1080) / 2;
  const pusatY = (1150 - ruang.atas) * ruang.skala;
  const penuh = (warna, a) => tampak(a, () => { g.fillStyle = warna; g.fillRect(-60, -60, W + 120, H + 120); });
  const tepian = g.createRadialGradient(W / 2, H / 2, 560, W / 2, H / 2, 1180);
  tepian.addColorStop(0, 'rgba(3,6,16,0)'); tepian.addColorStop(1, 'rgba(3,6,16,.72)');
  const lantai = g.createLinearGradient(0, horizontal ? 750 : 1380, 0, horizontal ? 995 : 1620); lantai.addColorStop(0, 'rgba(3,6,16,0)'); lantai.addColorStop(1, 'rgba(3,6,16,.62)');
  const gelapkan = c => { c.globalAlpha = panggung ? .6 : 1; for (const w of [tepian, lantai]) { c.fillStyle = w; c.fillRect(0, 0, W, H); } c.globalAlpha = 1; };   // panggung 3D sudah punya cahayanya sendiri
  // Dua gradien selayar itu mahal, jadi dilukis sekali lalu ditempel di setiap gambar.
  const bayang = typeof OffscreenCanvas === 'undefined' ? null : new OffscreenCanvas(W, H);
  if (bayang) gelapkan(bayang.getContext('2d'));
  const pendar = (x, y, r, warna, a) => { if (a > 0) tampak(a, () => { const q = g.createRadialGradient(x, y, 0, x, y, r); q.addColorStop(0, warna); q.addColorStop(.45, warna + '88'); q.addColorStop(1, warna + '00'); g.fillStyle = q; g.fillRect(x - r, y - r, r * 2, r * 2); }); };

  const CUACA = {
    kabut(t) { for (let n = 0; n < 7; n++) { const x = (tetap(n) * (W + 820) + t * (18 + n * 6)) % (W + 820) - 400, y = (900 + tetap(n + 9) * 620) * H / 1920; tampak(.13, () => { g.beginPath(); g.ellipse(x, y, 420, 110, 0, 0, TAU); g.fillStyle = '#FFFFFF'; g.fill(); }); } },
    hujan(t) { g.beginPath(); for (let n = 0; n < 90; n++) { const z = (tetap(n) + t * (1.3 + tetap(n + 200) * .7)) % 1, x = tetap(n + 400) * (W + 220) - z * 160, y = z * (H + 200) - 100; g.moveTo(x, y); g.lineTo(x - 8, y + 62); } g.strokeStyle = 'rgba(214,232,255,.62)'; g.lineWidth = 4; g.lineCap = 'round'; g.stroke(); },
    salju(t) { for (let n = 0; n < 60; n++) { const z = (tetap(n) + t * (.07 + tetap(n + 200) * .08)) % 1; bulat((tetap(n + 400) * W + sin(t + n) * 40 + W) % W, z * H, 4 + tetap(n + 7) * 9, 'rgba(255,255,255,.8)'); } },
    debu(t) { for (let n = 0; n < 40; n++) { const z = (tetap(n) + t * (.25 + tetap(n + 200) * .3)) % 1; bulat(z * (W + 200) - 100, (700 + tetap(n + 400) * 900) * H / 1920 + sin(t * 2 + n) * 30, 4 + tetap(n + 7) * 12, 'rgba(255,232,196,.4)'); } },
    bara(t) { for (let n = 0; n < 40; n++) { const z = (tetap(n) + t * (.14 + tetap(n + 200) * .16)) % 1; tampak(sin(z * Math.PI), () => bulat(tetap(n + 400) * W + sin(t * 2 + n) * 50, H - z * (H - 420 * ruang.skala), 4 + tetap(n + 7) * 8, n % 2 ? '#FFB04A' : '#FF7038')); } },
    gelembung(t) { for (let n = 0; n < 26; n++) { const z = (tetap(n) + t * (.09 + tetap(n + 200) * .1)) % 1; g.beginPath(); g.arc(tetap(n + 400) * W + sin(t * 1.5 + n) * 30, H - z * (H - 20), 7 + tetap(n + 7) * 22, 0, TAU); g.strokeStyle = 'rgba(255,255,255,.55)'; g.lineWidth = 4; g.stroke(); } },
    kilau(t) { for (let n = 0; n < 34; n++) { const z = (tetap(n) + t * .06) % 1; tampak(sin(z * Math.PI) * (.45 + .45 * sin(t * 3 + n)), () => bulat(tetap(n + 400) * W, (1700 - z * 1300) * H / 1920, 4 + tetap(n + 7) * 9, '#FFEFB0')); } },
  };

  /** Pemandangan dengan langit dan lampu menurut waktu adegan. */
  function lokasi({ tempat, cahaya, ikon: e, ikon1 }, t) {
    // Cahayanya sudah ikut tergambar di latar buatan AI.
    if (lukisLatar()) return;
    const c = CAHAYA[cahaya] || CAHAYA.siang, terbuka = TERBUKA.includes(tempat);
    alam.udara = c.udara || P.udara;
    alam.surya = /[☀🌞🌙🌕🌝🌅🌇]/u.test(`${e}${ikon1}`) ? null : cahaya === 'malam' ? '#FFFFF0' : alam.udara[2];
    if (!['air', 'tanah', 'ruang'].includes(tempat)) gradien(GELAP.includes(tempat) ? CAHAYA.malam.udara : [...alam.udara, alam.udara[2]]);
    if (terbuka && cahaya === 'malam') for (let n = 0; n < 50; n++) bulat(tetap(n) * W, tetap(n + 200) * 1000 * H / 1920, 1.5 + tetap(n + 400) * 3, `rgba(255,255,255,${.3 + .5 * Math.abs(sin(t * .8 + n))})`);
    (PEMANDANGAN[tempat] || PEMANDANGAN.bukit)(t);
    if (c.nuansa) { g.save(); g.globalCompositeOperation = 'multiply'; g.fillStyle = c.nuansa; g.fillRect(0, 0, W, H); g.restore(); }
    alam.udara = P.udara; alam.surya = P.udara[2];
  }

  /**
   * Satu bidikan: pemandangan bergerak lebih lambat daripada pemain, jadi terasa berjarak.
   * `z` = perbesaran awal dan akhir, `sisi` dan `naik` = geser kamera, `guncang` = kuat getaran.
   */
  function bidikan(a, t, d, { z = [1, 1.15], sisi = 0, naik = 0, guncang = 0, lari = 0, redup = 0 }, main) {
    const variasi = pilih(3, a.jenis + 'kamera'), k = halus(t / d), [z0, z1] = variasi === 1 ? [z[1], z[0]] : z;
    const zoom = campur(z0, z1, k), geser = sisi + (variasi === 2 ? (k - .5) * 70 : 0);
    const gx = sin(t * .9) * 5 + sin(t * 47) * guncang, gy = cos(t * .7) * 5 + cos(t * 39) * guncang;
    const kamera = (s, jauh) => {
      const dx = (geser + gx) * jauh, dy = naik * (horizontal ? .4 : 1) + gy * jauh;
      // Latar harus menutupi layar juga saat kamera bergeser atau bergetar.
      if (jauh < 1) s = Math.max(s, 1 + Math.abs(dx) / (W / 2), 1 + dy / pusatY, 1 - dy / (H - pusatY));
      g.translate(W / 2 + dx, pusatY + dy);
      g.scale(s, s);
      g.translate(-W / 2, -pusatY);
    };
    g.save(); if (arah) { g.translate(W, 0); g.scale(-1, 1); }
    g.save(); kamera(1.06 + (zoom - 1) * .5, .4); alam.lari = lari; lokasi(a, t); alam.lari = 0; g.restore();
    penuh('#03060F', redup);
    g.save(); kamera(zoom, 1);
    if (horizontal) { g.translate(W / 2, pusatY); g.scale(ruang.skala, ruang.skala); g.translate(-540, -1150); }
    main(); g.restore();
    CUACA[a.cuaca]?.(t);
    g.restore();
    if (bayang) g.drawImage(bayang, 0, 0); else gelapkan(g);
    if (a.lokasi) tampak(jepit((t - .3) / .3) * jepit((4 - t) / .5), () => {
      const y = horizontal ? 120 : 237;
      garis(84, y - 25, 84, y + 25, PUTIH, 7);
      tulis(a.lokasi.slice(0, Math.max(1, Math.floor((t - .3) * 26))), 112, y, horizontal ? 1320 : 880, { ukuran: 48, warna: PUTIH, rata: 'left', tepi: 12 });
    });
  }

  /** Mata dan mulut untuk tokoh benda, supaya perasaannya terlihat. `rasa`: 1 senang, 0 biasa, -1 takut. */
  function wajah(u, t, rasa) {
    const kedip = t % 3.3 > 3.15 ? .12 : 1, r = u * (rasa < 0 ? .068 : .056), y = u * .06;
    for (const x of [-u * .1, u * .075]) {
      g.beginPath(); g.ellipse(x, y, r, r * 1.2 * kedip, 0, 0, TAU); g.fillStyle = '#FFFFFF'; g.fill(); g.strokeStyle = 'rgba(16,24,48,.55)'; g.lineWidth = u * .008; g.stroke();
      if (kedip === 1) { bulat(x - r * .3 + sin(t * .7) * r * .15, y + r * .12, r * (rasa < 0 ? .42 : .6), '#141C33'); bulat(x - r * .5, y - r * .2, r * .2, '#FFFFFF'); }
    }
    g.beginPath(); const my = y + u * .125;
    if (rasa < 0) g.ellipse(-u * .012, my + u * .01, u * .026, u * .034, 0, 0, TAU); else g.arc(-u * .012, my - u * .03, u * (.032 + rasa * .018), .25, Math.PI - .25);
    if (rasa < 0) { g.fillStyle = '#141C33'; g.fill(); } else { g.strokeStyle = '#141C33'; g.lineWidth = u * .016; g.lineCap = 'round'; g.stroke(); }
  }
  /** Pemain dengan kaki di `y`. `gerak` 0-1 = sedang berjalan; yang tidak bertapak melayang sedikit di atas tanah. */
  function pemain(e, x, y, u, { gerak = 0, r = 0, skala = 1, gepeng = 1, bening = 1, rasa } = {}) {
    if (!ikon.get(e) || skala <= 0 || bening <= 0) return;
    const { t, bicara, sejak } = kini(), w = watakDari(e), tapak = TAPAK.includes(w), p = pose(w, t + (u < 300 ? tetap(e.codePointAt(0)) * 6 : 0), { luas: 0, bicara, sejak });
    if (w === 'jalan') { const diam = 1 - gerak; p.y *= 1 - diam * .8; p.r *= 1 - diam * .8; }
    if (gerak) { const l = langkah(t * 9, gerak); p.y += l.y * (tapak ? 1.3 : .8); p.r += l.r; p.sy *= l.sy; p.langkah = gerak; }
    const angkat = tapak ? 0 : MELAYANG.includes(w) ? .3 : .1, cy = y - u * .44, poros = tapak ? .44 : 0, sy = Math.max(.1, p.sy * gepeng);
    if (y > TANAH - 200) tampak(bening * (angkat > .2 ? .14 : .28), () => { const s = Math.max(.4, 1 + p.y * 2) * skala; g.beginPath(); g.ellipse(x, y, u * .34 * s, u * .045 * s, 0, 0, TAU); g.fillStyle = '#000'; g.fill(); });
    if (u >= 340 && bening === 1) hiasan(w, t, x, cy, u, 1, p);
    tampak(bening, () => { g.translate(x + p.x * u, cy + (p.y + poros - angkat) * u); g.rotate(p.r + r); g.transform(1, 0, p.miring, 1, 0, 0); const s = skala * p.besar; g.scale(s * (2 - sy), s * sy); tempelIkon(e, -u / 2, -u / 2 - poros * u, u);
      if (rasa != null && diberiWajah(e) && !panggung?.punya(e)) { g.translate(0, -poros * u); if (w === 'putar') g.rotate(-p.r - r); if (/[🌧⛈🌩🌨]/u.test(e)) g.translate(0, -u * .16); wajah(u, t, rasa); } });
  }
  const cincin = (x, y, z, warna = '#FFFFFF') => { if (z > 0 && z < 1) tampak((1 - z) * .85, () => { g.beginPath(); g.arc(x, y, 90 + z * 520, 0, TAU); g.strokeStyle = warna; g.lineWidth = 26 * (1 - z) + 2; g.stroke(); }); };
  const redam = (t, saat, kuat) => t > saat ? kuat * Math.exp((saat - t) * 5) : 0;
  const tibaDi = (t, x, lama = 1.7) => { const k = halus(t / lama); return { x: campur(1460 + ekstra, x, k), gerak: jepit((1 - k) * 6) }; };

  const LUKIS = {
    bukaan: [(a, t, d) => {
      const k = halus(t / d);
      bidikan(a, t, d, { z: [1.32, 1.02], naik: (1 - k) * 170 }, () => pemain(a.ikon, campur(930 + ekstra * .6, 560, k), TANAH, 250, { gerak: 1, rasa: 0 }));
      const m = halus((t - .5) / 1.1), s = 1 + t * .008;
      tampak(m, () => { g.translate(W / 2, horizontal ? 316 : 560); g.scale(s, s); tulis(a.judul, 0, 0, horizontal ? 1530 : 900, { ukuran: horizontal ? 140 : 158, tebal: 800, baris: horizontal ? 2 : 3, spasi: 1.06, warna: PUTIH, tepi: 20 }); });
    }],
    tokoh: [(a, t, d) => bidikan(a, t, d, { z: [1, 1.2] }, () => {
      pemain(a.ikon1, 190 - ekstra * .44, TANAH - 45, 270); pemain(a.ikon2, 900 + ekstra * .44, TANAH - 45, 270);
      const { x, gerak } = tibaDi(t, 540); pemain(a.ikon, x, TANAH + 15, 580, { gerak, rasa: .6 });
    })],
    pemicu: [(a, t, d, jawab) => {
      // Tampak kecil di kejauhan, membesar, lalu tiba tepat saat kalimat kedua mulai.
      const k = jepit((t - .3) / (jawab - .3)), dekat = k * k * k, kena = halus((t - jawab) / .35);
      bidikan(a, t, d, { z: [1, 1.12], guncang: redam(t, jawab, 16), redup: dekat * .18 }, () => {
        const x = campur(150 - ekstra * .55, 330 - ekstra * .12, dekat), y = campur(760, MELAYANG.includes(watakDari(a.ikon1)) ? 1130 : TANAH - 40, dekat);
        pendar(x, y - 200, 240 + dekat * 420 + sin(t * 3) * 14, P.aksen[1], .5 + dekat * .35);
        pemain(a.ikon1, x, y, campur(130, 460, dekat)); cincin(x + 60, y - 180, (t - jawab) / .8);
        const lompat = jepit((t - jawab) / .55); pemain(a.ikon, 740 + ekstra * .12 + kena * 95, TANAH + 10 - sin(lompat * Math.PI) * 170, 400, { rasa: t < jawab - .8 ? 0 : -1, r: kena * .13 * (1 - halus((t - jawab - 1) / .8)), gepeng: 1 - .16 * sin(jepit((t - jawab - .5) / .3) * Math.PI) });
      });
    }],
    perjalanan: [(a, t, d, jawab) => bidikan(a, t, d, { z: [1.06, 1.14], lari: -t * 32 }, () => {
      const lintasan = 1800 + 2 * ekstra;
      for (let n = 0; n < 12; n++) { const x = (tetap(n) * lintasan + t * (900 + tetap(n + 20) * 700)) % lintasan - 400 - ekstra, y = 560 + tetap(n + 40) * 800; garis(x, y, x + 180, y, 'rgba(255,255,255,.16)', 6); }
      [[a.ikon1, .5, jawab + .2], [a.ikon2, jawab - .3, d]].forEach(([e, dari, sampai]) => { const k = (t - dari) / (sampai - dari); if (k > 0 && k < 1) pemain(e, campur(-260 - ekstra, 1340 + ekstra, k), TANAH - (MELAYANG.includes(watakDari(e)) ? 480 : 75), 330); });
      const { x } = tibaDi(t, 540, 1.3), pergi = halus((t - d + .75) / .9);
      pemain(a.ikon, x + sin(t * .8) * 45 - pergi * (900 + ekstra), TANAH + 15, 440, { gerak: 1, r: -.07, rasa: .3 });
      for (let n = 0; n < 3; n++) { const x2 = (n * (lintasan + 900) / 3 + t * 1500) % (lintasan + 900) - 700 - ekstra; tampak(.5, () => { g.beginPath(); g.ellipse(x2, 1840, 360, 170 + tetap(n) * 90, 0, 0, TAU); g.fillStyle = '#04070F'; g.fill(); }); }
    })],
    rintangan: [(a, t, d, jawab) => {
      // Dua terjangan setelah kalimat kedua mulai; lawan terdorong setiap kali kena.
      const saat = [jawab + .35, jawab + 1.35], hantam = s => { const q = (t - s) / .8; return q > 0 && q < 1 ? sin(q * Math.PI) : 0; };
      const maju = saat.reduce((j, s) => j + hantam(s), 0), mundur = saat.reduce((j, s) => j + redam(t, s + .4, 1), 0), tumbuh = halus((t - .1) / 1.5);
      bidikan(a, t, d, { z: [1.02, 1.16], redup: .34, guncang: Math.min(16, mundur * 14 + redam(t, .9, 7)) }, () => {
        pendar(340, 1010, 760 + sin(t * 2.4) * 30, P.aksen[2], .7 * tumbuh);
        pemain(a.ikon1, 340 - mundur * 40, TANAH - 20 + (1 - tumbuh) * 420, 800, { bening: tumbuh, r: -mundur * .06, skala: 1 + sin(t * 2.1) * .018 });
        saat.forEach(s => cincin(560, 1240, (t - s - .4) / .6));
        pemain(a.ikon, 870 - maju * 250 - halus((t - jawab) / 2.5) * 40, TANAH + 25 - maju * 60, 290, { rasa: t < jawab ? -1 : 0, r: -maju * .22, gerak: t < jawab ? 0 : .5 });
      });
    }],
    puncak: [(a, t, d, jawab) => {
      const saat = jawab + .4, sudah = t >= saat, tegang = jepit(t / saat) ** 2, z = (t - saat) / 1.1;
      bidikan(a, t, d, { z: sudah ? [1.04, 1.16] : [1, 1.5], redup: sudah ? 0 : .1 + tegang * .35, guncang: sudah ? redam(t, saat, 18) : tegang * 5 }, () => {
        tampak(sudah ? .34 : tegang * .3, () => { g.translate(540, 1130); g.rotate(t * .22); for (let n = 0; n < 12; n++) { const q = n / 12 * TAU; g.beginPath(); g.moveTo(0, 0); g.lineTo(cos(q) * 1700, sin(q) * 1700); g.lineTo(cos(q + .24) * 1700, sin(q + .24) * 1700); g.fillStyle = '#FFF0B8'; g.fill(); } });
        if (!sudah) { pendar(540, 1200, 420 + tegang * 320, '#FFF3C4', tegang * .9); pemain(a.ikon, 540 + sin(t * 41) * 9 * tegang, TANAH, 430, { skala: 1 + tegang * .14, rasa: 0 }); return; }
        for (let n = 0; n < 22; n++) { const q = n / 22 * TAU + tetap(n), j = (1 - Math.exp(-z * 3)) * (380 + tetap(n + 5) * 380); tampak(1 - z / 1.8, () => bulat(540 + cos(q) * j, 1150 + sin(q) * j + z * z * 60, 9 + tetap(n + 9) * 14, P.aksen[n % 3])); }
        cincin(540, 1150, z); pendar(540, 1150, 620, '#FFF3C4', .55); pemain(a.ikon1, 540, TANAH, 600, { rasa: 1, skala: Math.max(.05, lenting(jepit(z))) });
      });
      penuh('#FFFFFF', sudah ? 1 - (t - saat) / .65 : (t - saat + .22) / .22);
    }],
    dunia: [(a, t, d) => bidikan(a, t, d, { z: [1.2, 1.04], sisi: campur(-90, 90, halus(t / d)) }, () => {
      [[a.ikon3, 330, TANAH - 150, 220, .4], [a.ikon1, 175 - ekstra * .5, TANAH - 20, 290, .45], [a.ikon2, 915 + ekstra * .5, TANAH - 20, 290, .62]].forEach(([e, x, y, u, bagian], i) => {
        const k = (t - .5 - i * d * bagian * .3) / .8; pemain(e, x + (i ? 0 : 420 + ekstra * .2), y, u, { skala: lenting(jepit(k)) });
      });
      const { x, gerak } = tibaDi(t, 540, 1.5); pemain(a.ikon, x, TANAH + 20, 430, { gerak, rasa: 1 });
    })],
    akhir: [(a, t, d) => {
      const k = halus(t / d), m = halus((t - .8) / 1), n = halus((t - d * .45) / .9);
      bidikan(a, t, d, { z: [1.12, 1.02], naik: k * 60 }, () => pemain(a.ikon, campur(760 + ekstra * .45, 470, k), campur(TANAH + 10, 1330, k), campur(450, 130, k), { gerak: 1, rasa: 1 }));
      penuh('#03060F', halus((t - d + 1.4) / 1.3) * .92);
      tampak(m, () => tulis(a.istilah, W / 2, horizontal ? 254 : 500, horizontal ? 1500 : 900, { ukuran: horizontal ? 114 : 136, tebal: 800, baris: 2, spasi: 1.04, warna: PUTIH, tepi: 18 }));
      tampak(n, () => {
        const y = horizontal ? 390 : 662;
        garis(W / 2 - 90 * n, y, W / 2 + 90 * n, y, PUTIH, 5);
        tulis(a.ringkas, W / 2, y + 88, horizontal ? 1470 : 860, { ukuran: 56, baris: 2, warna: PUTIH, tepi: 12 });
      });
    }],
  };

  if (duel) Object.assign(LUKIS, buatDuel({ g, W, H, P, naskah, ikon, tempelIkon, ekstra, TANAH, tampak, bulat, garis, tulis, muat, kini, bidikan, pemain, pendar, cincin, penuh, redam }));

  // Potongan langsung untuk yang mengejutkan, larut untuk yang mengalir, gelap untuk pergantian babak.
  const SAMBUNG = { tokoh: 'gelap', pemicu: 'potong', perjalanan: 'larut', rintangan: 'potong', puncak: 'potong', dunia: 'larut', akhir: 'gelap', ronde: 'potong', sama: 'larut', ujian: 'gelap', tebak: 'potong', putusan: 'larut' };
  function sambung(i, jenis, t, satu, total) {
    const cara = i ? SAMBUNG[jenis] : '';
    if (cara === 'gelap' && t < .8) { satu(t < .4 ? i - 1 : i); penuh('#000000', 1 - Math.abs(t - .4) / .4); }
    else if (cara === 'larut' && t < .6) { satu(i - 1); tampak(t / .6, () => satu(i)); }
    else satu(i);
    const pita = campur(horizontal ? 138 : 330, horizontal ? 36 : 118, halus(total / 1.2)); g.fillStyle = '#000'; g.fillRect(0, 0, W, pita); g.fillRect(0, H - pita, W, pita);
  }
  return { LUKIS, sambung };
}
