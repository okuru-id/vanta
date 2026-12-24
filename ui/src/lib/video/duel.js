// Adegan duel untuk kerangka A lawan B: dua pihak yang sama bertemu ronde demi ronde.
// A selalu di kiri dan B di kanan; kalimat pertama milik A, kalimat kedua milik B.
import { halus, lenting } from './gerak.js';
import { kunciIkon } from './skema.js';

const PUTIH = '#FFF6E6', GELAP = '#060A16', sin = Math.sin;
const jepit = x => Math.max(0, Math.min(1, x)), campur = (a, b, k) => a + (b - a) * k;

export function buatDuel({ g, W, H, P, naskah, ikon, tempelIkon, ekstra, TANAH, tampak, bulat, garis, tulis, muat, kini, bidikan, pemain, pendar, cincin, penuh, redam }) {
  const horizontal = W > H, warna = P.aksen;
  const buka = naskah.adegan[0], nama = [buka.namaA, buka.namaB], tokoh = ['A', 'B'].map(s => kunciIkon('ikon' + s, buka['ikon' + s]));
  // `X` = tengah tiap sisi di layar; `D` = tempat berdiri di dunia film.
  const X = horizontal ? [500, 1420] : [285, 795], D = [270 - ekstra * .38, 810 + ekstra * .38], lebar = horizontal ? 760 : 470;
  const pil = (s, x, y, isi, { ukuran = 50, tinta = GELAP, lebar: l = lebar } = {}) => {
    const w = muat(s, l - 56, 1, ukuran, 800).lebar + 56, h = ukuran * 1.6;
    g.beginPath(); g.roundRect(x - w / 2, y - h / 2, w, h, h / 2); g.fillStyle = isi; g.fill(); tulis(s, x, y, l - 56, { ukuran, tebal: 800, warna: tinta });
  };
  const kepala = (s, t, { y = horizontal ? 190 : 400, ukuran = horizontal ? 104 : 118, baris = horizontal ? 1 : 2 } = {}) => {
    const k = halus((t - .15) / .5); tampak(k, () => tulis(s, W / 2, y + (1 - k) * 30, horizontal ? 1500 : 920, { ukuran, tebal: 800, baris, spasi: 1.04, warna: PUTIH, tepi: 18 }));
  };
  /** A menghadap ke kanan, B ke kiri, jadi keduanya selalu berhadapan. */
  const pihak = (i, x, y, u, o = {}) => { g.save(); if (!i) { g.translate(x * 2, 0); g.scale(-1, 1); } pemain(tokoh[i], x, y, u, { rasa: .5, ...o }); g.restore(); };
  const papanNama = (k, y) => nama.forEach((s, i) => tampak(k, () => pil(s, X[i], y, warna[i])));
  /** Siapa yang sedang dibicarakan, dengan ayunan halus di awal kalimat kedua. */
  const giliran = (t, jawab) => { const k = halus((t - jawab + .15) / .4); return [1 - k, k]; };

  // Siluet dilukis sekali per gambar: `filter` di canvas belum didukung WebKitGTK.
  const bayangan = new Map();
  const siluet = e => {
    if (!bayangan.has(e) && typeof OffscreenCanvas !== 'undefined') {
      const c = new OffscreenCanvas(720, 720), q = c.getContext('2d');
      tempelIkon(e, 0, 0, 720, q); q.globalCompositeOperation = 'source-in'; q.fillStyle = GELAP; q.fillRect(0, 0, 720, 720); bayangan.set(e, c);
    }
    return bayangan.get(e);
  };

  return {
    tanding: [(a, t, d) => {
      const temu = 1.15, k = halus(t / temu), u = 520, pantul = redam(t, temu, 1);
      bidikan(a, t, d, { z: [1.1, 1.02], guncang: redam(t, temu, 15) }, () => {
        pihak(0, campur(-420 - ekstra, D[0], k) - pantul * 34, TANAH, u, { gerak: jepit((1 - k) * 5) });
        pihak(1, campur(1500 + ekstra, D[1], k) + pantul * 34, TANAH, u, { gerak: jepit((1 - k) * 5) });
        cincin(540, 1180, (t - temu) / .7);
      });
      const v = lenting(jepit((t - temu) / .7)), y = horizontal ? 500 : 1010;
      if (v > 0) { g.save(); g.translate(W / 2, y); g.rotate(-.1 + sin(t * 2) * .02); g.scale(v, v); bulat(0, 0, 92, GELAP); bulat(0, 0, 80, warna[2]); tulis('VS', 0, 0, 140, { ukuran: 88, tebal: 800, warna: GELAP }); g.restore(); }
      kepala(a.judul, t, { y: horizontal ? 210 : 480, ukuran: horizontal ? 124 : 140, baris: horizontal ? 1 : 3 });
      papanNama(halus((t - temu + .1) / .4), horizontal ? 366 : 870);
    }],

    ronde: [(a, t, d, jawab) => {
      const bagi = giliran(t, jawab), akhir = halus((t - d + 1.1) / .5), masuk = halus(t / .5), lantai = horizontal ? 702 : 1050, u = horizontal ? 335 : 450;
      bidikan(a, t, d, { z: [1, 1.05] }, () => {});
      // Dua sisi dengan warna pihaknya; yang belum mendapat giliran diredupkan.
      const miring = horizontal ? 70 : 46, sisi = i => { g.beginPath(); g.moveTo(i ? W : 0, 0); g.lineTo(W / 2 + miring, 0); g.lineTo(W / 2 - miring, H); g.lineTo(i ? W : 0, H); g.closePath(); };
      [0, 1].forEach(i => {
        tampak(.26 * masuk, () => { sisi(i); g.fillStyle = warna[i]; g.fill(); });
        tampak(.5 * (1 - Math.max(bagi[i], akhir)), () => { sisi(i); g.fillStyle = GELAP; g.fill(); });
      });
      garis(W / 2 + miring, 0, campur(W / 2 + miring, W / 2 - miring, masuk), H * masuk, PUTIH, 10);
      [0, 1].forEach(i => {
        const mulai = i ? jawab - .1 : .35, k = lenting(jepit((t - mulai) / .8)), aktif = Math.max(bagi[i], akhir), e = kunciIkon('ikonRinci' + 'AB'[i], a['ikonRinci' + 'AB'[i]], kini().n);
        pendar(X[i], lantai - u * .42, u * .95, warna[i], .55 * aktif * jepit(k));
        pemain(e, X[i], lantai, u, { skala: k * campur(.9, 1.04, aktif), bening: i || t > mulai ? 1 : 0 });
        const m = halus((t - mulai - .35) / .4), s = a['ciri' + 'AB'[i]], y = lantai + (horizontal ? 78 : 165);
        tampak(m, () => {
          const z = muat(s, lebar - 50, horizontal ? 1 : 3, horizontal ? 54 : 58, 800), h = z.l.length * z.u * 1.16 + 44;
          g.beginPath(); g.roundRect(X[i] - lebar / 2, y - h / 2 + (1 - m) * 30, lebar, h, 26); g.fillStyle = 'rgba(6,10,22,.86)'; g.fill(); g.fillStyle = warna[i]; g.fillRect(X[i] - lebar / 2 + 26, y - h / 2 + (1 - m) * 30, lebar - 52, 7);
          tulis(s, X[i], y + (1 - m) * 30, lebar - 50, { ukuran: horizontal ? 54 : 58, tebal: 800, baris: horizontal ? 1 : 3, spasi: 1.16, warna: PUTIH });
        });
      });
      papanNama(masuk, horizontal ? 306 : 560);
      const nomor = naskah.adegan.slice(0, kini().n + 1).filter(x => x.jenis === 'ronde').length;
      tampak(masuk, () => pil(`Ronde ${nomor}`, W / 2, horizontal ? 80 : 215, PUTIH, { ukuran: horizontal ? 38 : 44 }));
      kepala(a.aspek, t, { y: horizontal ? 184 : 345, ukuran: horizontal ? 92 : 118, baris: 1 });
    }],

    sama: [(a, t, d, jawab) => {
      bidikan(a, t, d, { z: [1.04, 1.16] }, () => {
        pendar(540, 1000, 620, warna[2], .45);
        [0, 1].forEach(i => pihak(i, D[i] + (i ? -1 : 1) * (10 + ekstra * .12), TANAH, 460, { rasa: 1 }));
        [a.ikon1, a.ikon2].forEach((e, i) => { const k = lenting(jepit((t - (i ? jawab : .5)) / .8)), pergi = i ? 0 : halus((t - jawab + .2) / .4); pemain(e, 540, 985 - pergi * 60, 290, { skala: k * (1 - pergi), bening: 1 - pergi }); });
      });
      tampak(halus(t / .4), () => pil('Sama-sama', W / 2, horizontal ? 84 : 225, PUTIH, { ukuran: horizontal ? 40 : 48 }));
      const k = halus((t - jawab + .1) / .35); const letak = { y: horizontal ? 196 : 430, ukuran: horizontal ? 92 : 112 };
      tampak(1 - k, () => kepala(a.sama1, t, letak)); tampak(k, () => kepala(a.sama2, t - jawab + .3, letak));
    }],

    ujian: [(a, t, d, jawab) => {
      const bagi = giliran(t, jawab), saat = [.9, jawab + .5], aksi = i => { const q = (t - saat[i]) / .8; return q > 0 && q < 1 ? sin(q * Math.PI) : 0; };
      bidikan(a, t, d, { z: [1, 1.1], sisi: (bagi[0] - bagi[1]) * 60, guncang: redam(t, saat[0] + .4, 7) + redam(t, saat[1] + .4, 7) }, () => {
        pendar(540, 1010, 420 + sin(t * 3) * 14, P.aksen[2], .5);
        pemain(a.ikon1, 540, 1215, 330, { skala: lenting(jepit((t - .1) / .7)) });
        saat.forEach(s => cincin(540, 1060, (t - s - .4) / .6));
        [0, 1].forEach(i => { const z = aksi(i); pihak(i, D[i] + (i ? -1 : 1) * z * 95, TANAH + 20 - z * 46, 460, { gerak: bagi[i] * .6, rasa: t > saat[i] ? .8 : 0 }); });
      });
      [0, 1].forEach(i => { const k = halus((t - saat[i] - .4) / .4); tampak(k, () => pil(a['hasil' + 'AB'[i]], X[i], (horizontal ? 372 : 800) + (1 - k) * 30, warna[i], { ukuran: horizontal ? 50 : 46 })); });
      kepala(a.situasi, t, { y: horizontal ? 236 : 400, ukuran: horizontal ? 88 : 96 });
    }],

    tebak: [(a, t, d, jawab) => {
      const i = a.jawaban === 'B' ? 1 : 0, saat = jawab + .15, sudah = t >= saat, tegang = jepit(t / saat), z = (t - saat) / 1;
      bidikan(a, t, d, { z: sudah ? [1.03, 1.14] : [1, 1.22], redup: sudah ? 0 : .3 + tegang * .2, guncang: sudah ? redam(t, saat, 14) : 0 }, () => {
        pendar(540, 1160, 620, sudah ? warna[i] : PUTIH, sudah ? .6 : .55 + tegang * .2);
        const c = sudah ? null : siluet(tokoh[i]);
        if (c) { const u = 540, s = 1 + sin(t * 3) * .015; g.drawImage(c, 540 - u * s / 2, TANAH - u * .94 * s, u * s, u * s); }
        else if (sudah) { pihak(i, 540, TANAH, 540, { rasa: 1, skala: Math.max(.3, lenting(jepit(z * 1.3))) }); cincin(540, 1150, z); }
      });
      if (!sudah) tampak(halus((t - .3) / .4), () => { const s = 1 + sin(t * 4) * .05; g.translate(W / 2, horizontal ? 640 : 1240); g.scale(s, s); tulis('?', 0, 0, 300, { ukuran: 300, tebal: 800, warna: PUTIH }); });
      kepala(sudah ? nama[i] : 'Yang mana?', sudah ? t - saat + .15 : t, { ukuran: horizontal ? 124 : 150, baris: 1 });
      const m = halus((t - .6) / .4); tampak(m, () => pil(a.petunjuk, W / 2, horizontal ? 318 : 590, 'rgba(6,10,22,.86)', { ukuran: 52, tinta: PUTIH, lebar: horizontal ? 1400 : 960 }));
      penuh('#FFFFFF', sudah ? 1 - (t - saat) / .4 : 0);
    }],

    putusan: [(a, t, d, jawab) => {
      const bagi = giliran(t, jawab), akhir = halus((t - d + 1.3) / .5);
      bidikan(a, t, d, { z: [1.12, 1.02] }, () => [0, 1].forEach(i => {
        pendar(D[i], 1200, 420, warna[i], .55 * Math.max(bagi[i], akhir)); pihak(i, D[i], TANAH, 450 + 40 * Math.max(bagi[i], akhir), { rasa: 1 });
      }));
      kepala(a.ringkas, t, { y: horizontal ? 190 : 400, ukuran: horizontal ? 92 : 108, baris: horizontal ? 1 : 3 });
      [0, 1].forEach(i => { const k = halus((t - (i ? jawab : .5)) / .5), y = horizontal ? 372 : 790, s = a['kunci' + 'AB'[i]]; tampak(k, () => {
        const m = muat(s, lebar - 50, 2, 50, 800), h = m.l.length * m.u * 1.16 + 120; g.beginPath(); g.roundRect(X[i] - lebar / 2, y - h / 2 + (1 - k) * 30, lebar, h, 28); g.fillStyle = 'rgba(6,10,22,.86)'; g.fill();
        pil(nama[i], X[i], y - h / 2 + 46 + (1 - k) * 30, warna[i], { ukuran: 42 }); tulis(s, X[i], y + 40 + (1 - k) * 30, lebar - 50, { ukuran: 50, tebal: 800, baris: 2, spasi: 1.16, warna: PUTIH });
      }); });
    }],
  };
}
