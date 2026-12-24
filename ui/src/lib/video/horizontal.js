// Tata letak infografik 1920 × 1080. Judul di atas, isi sampai y=820,
// area bawah untuk dua baris narasi. Waktu masuk sama dengan versi vertikal.
import { watakDari } from './gerak.js';
import { kunciIkon } from './skema.js';

export function buatHorizontal({
  g, P, ALAS, TINTA, BENAR, SALAH, panggung, kini, pilih, masuk, isyarat, tampak, rgba, alasIkon,
  pemandangan, gelap, kotak, kartu, papan, bulat, cakram, garis, tanda, gambar, judul, tanya, tulis,
}) {
  const [A1, A2] = P.aksen;
  const cermin = pilih(2, 'cermin');
  const teks = cermin ? 1320 : 600, tokoh = cermin ? 420 : 1500;

  // Pembuka, sorotan, dan penutup memasangkan satu tokoh dengan satu blok teks.
  function utama(a, t, d) {
    const k = masuk(t, .1, .8), m = masuk(t, isyarat(1, 2, d) - .3);
    if (a.jenis === 'sorotan') {
      gelap(t);
      cakram(tokoh, 460, 300, A1, k);
      tampak(k, () => tulis(a.besar, teks, 360, 1000, { ukuran: 260, tebal: 800, warna: A2 }));
      tampak(m, () => tulis(a.arti, teks, 635, 960, { ukuran: 64, baris: 3 }));
    } else {
      pemandangan(t);
      alasIkon(tokoh, 460, k * 300);
      if (a.jenis === 'pembuka') {
        papan(teks - 510, 278, 1020, 364);
        tanya(a, t, teks, 460);
      } else {
        papan(teks - 510, 195, 1020, 530);
        tampak(k, () => tulis(a.istilah, teks, 373, 910, { ukuran: 126, tebal: 800, baris: 2, warna: A2 }));
        tampak(m, () => tulis(a.ringkas, teks, 600, 910, { ukuran: 54, baris: 3 }));
      }
    }
    gambar(a.ikon, tokoh, 460, 440, k);
  }

  function cabang(a, t, d) {
    gelap(t); judul(a.judul, t);
    const sebab = a.jenis === 'akibat', k = masuk(t, .15);
    for (let i = 0; i < 3; i++) {
      const w = P.aksen[i], y = 345 + 182 * i, m = masuk(t, isyarat(i + Number(sebab), sebab ? 4 : 3, d));
      tampak(m, () => {
        garis(570, 527, 570 + 290 * m, 527 + (y - 527) * m, w, 10);
        kartu(860, y - 75, 930, 150, w);
        if (sebab) gambar(a['ikon' + (i + 1)], 956, y, 104, m);
        else bulat(956, y, 24, w);
        tulis(a[(sebab ? 'akibat' : 'label') + (i + 1)], 1050, y, 688, { ukuran: 56, tebal: 800, baris: 2, rata: 'left' });
      });
    }
    const y = sebab ? 456 : 527, r = sebab ? 190 : 246;
    cakram(440, y, r, A1, k); gambar(a.ikon, 440, y, r * 1.32, k);
    if (sebab) tampak(k, () => tulis(a.sebab, 440, 742, 680, { ukuran: 56, tebal: 800, baris: 2 }));
  }

  // Langkah dan peristiwa dibaca dari kiri ke kanan. Siklus punya jalur kembali.
  function urutan(a, t, d) {
    gelap(t); judul(a.judul, t);
    const siklus = a.jenis === 'siklus', linimasa = a.jenis === 'linimasa', langkah = a.jenis === 'langkah';
    const n = siklus ? 4 : 3, jarak = 1728 / n, awal = 96 + jarak / 2;
    const y = linimasa ? 490 : 452, r = siklus ? 126 : 150, lebar = jarak - 68;
    const waktu = i => masuk(t, isyarat(i, n, d));
    for (let i = 1; i < n; i++) {
      const x = awal + (i - 1) * jarak, k = waktu(i);
      if (k > 0) garis(x, y, x + jarak * k, y, P.aksen[i - 1], 10);
    }
    if (siklus) tampak(waktu(3), () => {
      const akhir = 1920 - awal;
      garis(akhir + r, y, 1860, y, A1, 8); garis(1860, y, 1860, 785, A1, 8);
      garis(1860, 785, 60, 785, A1, 8); garis(60, 785, 60, y, A1, 8);
      garis(60, y, awal - r - 18, y, A1, 8);
      for (const s of [-1, 1]) garis(awal - r - 44, y + s * 24, awal - r - 18, y, A1, 8);
    });
    for (let i = 0; i < n; i++) {
      const w = P.aksen[i % 3], x = awal + i * jarak, k = waktu(i), j = i + 1;
      tampak(k, () => {
        if (linimasa) {
          bulat(x, y, 36 * k, w); bulat(x, y, 15 * k, ALAS);
          kotak(x - 212, 315, 424, 110, 32, w);
          tulis(a['waktu' + j], x, 370, 380, { ukuran: 58, tebal: 800, warna: ALAS });
          tulis(a['peristiwa' + j], x, 666, lebar, { ukuran: 54, baris: 3 });
        } else if (langkah) {
          kartu(x - lebar / 2, 284, lebar, 496, w);
          bulat(x - 172, 366, 46, w); tulis(String(j), x - 172, 366, 75, { ukuran: 54, tebal: 800, warna: ALAS });
          gambar(a['ikon' + j], x, 432, 190, k);
          tulis(a['langkah' + j], x, 646, lebar - 56, { ukuran: 50, baris: 3 });
        } else {
          cakram(x, y, r, w, k); gambar(a['ikon' + j], x, y, r * 1.3, k);
          tulis(a['label' + j], x, y + r + 96, lebar, { ukuran: 58, tebal: 800, baris: 2 });
        }
      });
    }
  }

  function pasangan(a, t, d) {
    gelap(t); judul(a.judul, t);
    for (let i = 0; i < 2; i++) {
      const k = masuk(t, isyarat(i, 2, d)), x = 520 + i * 880, y = 266 + (1 - k) * 40;
      tampak(k, () => {
        if (a.jenis === 'fakta') {
          const w = i ? BENAR : SALAH;
          kartu(x - 405, y, 810, 525, w);
          tanda(x - 290, y + 110, i, w, ALAS);
          tulis(i ? 'FAKTA' : 'MITOS', x - 202, y + 110, 540, { ukuran: 66, tebal: 800, warna: w, rata: 'left' });
          tulis(i ? a.fakta : a.mitos, x - 340, y + 333, 680, { ukuran: 56, baris: 4, rata: 'left' });
        } else {
          const w = P.aksen[i], s = i ? 'B' : 'A';
          kartu(x - 405, y, 810, 525, w);
          bulat(x, y + 134, 102, rgba(w, .22)); gambar(kunciIkon('ikon' + s, a['ikon' + s]), x, y + 134, 150, k);
          tulis(a['nama' + s], x, y + 303, 700, { ukuran: 70, tebal: 800, warna: w });
          tulis(a['ciri' + s], x, y + 427, 710, { ukuran: 50, baris: 3 });
        }
      });
    }
  }

  function batang(a, t, d) {
    gelap(t); judul(a.judul, t);
    const nilai = [1, 2, 3].map(i => a['nilai' + i] * masuk(t, isyarat(i - 1, 3, d), 1));
    if (panggung) panggung.batang(g, kini().n, t, nilai, { x: 960, dasar: 640, jarak: 540, tinggi: 380 });
    else garis(164, 660, 1756, 660, rgba(TINTA, .4), 8);
    nilai.forEach((v, i) => {
      const x = 420 + 540 * i, h = Math.max(12, v * 4);
      if (!panggung) kotak(x - 158, 656 - h, 316, h, [18, 18, 0, 0], P.aksen[i]);
      tampak(masuk(t, .25 + i * .08), () => tulis(a['label' + (i + 1)], x, 730, 496, { ukuran: 48, tebal: 800, baris: 2 }));
    });
    tampak(masuk(t, .5), () => tulis('Perbandingan relatif, bukan angka pasti', 960, 817, 1320, { ukuran: 34, warna: rgba(TINTA, .8) }));
  }

  function kuis(a, t, d, jawab) {
    gelap(t);
    const k = masuk(t, .1), buka = masuk(t, jawab, .4);
    tampak(k, () => {
      bulat(470, 270, 75, A2); tulis('?', 470, 270, 120, { ukuran: 106, tebal: 800, warna: ALAS });
      tulis(a.pertanyaan, 470, 562, 760, { ukuran: 78, tebal: 800, baris: 4 });
    });
    for (let i = 1; i <= 3; i++) {
      const m = masuk(t, .3 + i * .25), y = 287 + (i - 1) * 205, benar = i === Math.round(a.jawaban), w = P.aksen[i - 1];
      tampak(m * (benar ? 1 : 1 - buka * .6), () => {
        kartu(936, y - 86, 872, 172, w);
        if (benar) tampak(buka, () => kotak(936, y - 86, 872, 172, 26, BENAR));
        if (benar && buka > .5) tanda(1030, y, true, ALAS, BENAR);
        else { bulat(1030, y, 52, w); tulis('ABC'[i - 1], 1030, y, 80, { ukuran: 62, tebal: 800, warna: ALAS }); }
        tulis(a['pilihan' + i], 1130, y, 630, { ukuran: 60, tebal: 800, rata: 'left', baris: 2, warna: benar && buka > .5 ? ALAS : TINTA });
      });
    }
  }

  function cerita(a, t, d) {
    pemandangan(t); papan(62, 52, 1796, 204); judul(a.judul, t);
    gambar(a.ikon1, cermin ? 1550 : 370, 675, 290, masuk(t, isyarat(0, 2, d) + .2));
    gambar(a.ikon2, cermin ? 370 : 1550, 675, 290, masuk(t, isyarat(1, 2, d)));
    const melayang = ['terbang', 'putar'].includes(watakDari(a.ikon));
    gambar(a.ikon, 960, melayang ? 490 : 604, 460, masuk(t, .15, .8), true);
  }

  return {
    pembuka: [utama], sorotan: [utama], penutup: [utama], fokus: [cabang], akibat: [cabang],
    alur: [urutan], siklus: [urutan], langkah: [urutan], linimasa: [urutan],
    perbandingan: [pasangan], fakta: [pasangan], batang: [batang], kuis: [kuis], cerita: [cerita],
  };
}
