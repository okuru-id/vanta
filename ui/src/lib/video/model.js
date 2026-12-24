// Model 3D buatan AI untuk gaya Three.js, ditulis sebagai baris pendek: `bola p=0,1,0 u=2,1,2 w=#ff8800 g=apung`.
// Berkas ini hanya membaca dan memeriksa teksnya; `panggung.js` yang membuat bendanya.
import { CAHAYA, CUACA, JENIS, LATAR, TEMA, ambilJSON } from './skema.js';
import { kolomIkon, kurang, namaIkon } from './gambar.js';

export const BENTUK = ['kotak', 'bola', 'tabung', 'kerucut', 'kapsul', 'cincin', 'batu', 'awan', 'putar', 'pipa', 'pelat', 'medan', 'air', 'mata', 'grup'];
export const BAHAN = ['doff', 'kilap', 'logam', 'kaca', 'pijar'];
export const GERAK = ['goyang', 'ayun', 'putar', 'apung', 'denyut', 'lintas'];
const BATAS_BAGIAN = 160;

const angka = (s, n) => { const a = String(s ?? '').split(',').map(Number); return a.length >= n && a.slice(0, n).every(Number.isFinite) ? a.map(v => Math.max(-200, Math.min(200, v))) : null; };
const titik = s => { const a = String(s ?? '').split(/[|\s]+/).filter(Boolean).map(p => p.split(',').map(Number)); return a.length >= 2 && a.every(p => p.length >= 2 && p.every(Number.isFinite)) ? a.slice(0, 40) : null; };
const HEX = /^#[\da-f]{6}$/i;
const rona = s => { const c = String(s ?? '').replace(/^#([\da-f])([\da-f])([\da-f])$/i, '#$1$1$2$2$3$3'); return HEX.test(c) ? c : null; };

/** Teks model -> { langit, kabut, cahaya, bagian }. Baris yang tidak dikenal dilewati dan dicatat di `salah`. */
export function bacaModel(teks) {
  const hasil = { langit: null, kabut: null, cahaya: null, bagian: [], jumlah: 0, salah: [] }, tumpuk = [hasil.bagian];
  for (const asli of String(teks ?? '').split(/[;\n]+/)) {
    let baris = asli.trim(); if (!baris) continue;
    while (baris.startsWith('}')) { if (tumpuk.length > 1) tumpuk.pop(); baris = baris.slice(1).trim(); }
    if (!baris) continue;
    const tutup = (/\}+$/.exec(baris)?.[0] ?? '').length, buka = /\{\s*\}*$/.test(baris);
    baris = baris.replace(/[{}\s]+$/, '');
    const [jenis] = baris.split(/\s/, 1), sifat = Object.fromEntries([...baris.matchAll(/(\w+)=("[^"]*"|'[^']*'|\S+)/g)].map(([, k, v]) => [k, v.replace(/^['"]|['"]$/g, '')]));
    if (jenis === 'langit') { const w = baris.split(/[\s,]+/).slice(1).map(rona).filter(Boolean); if (w.length > 1) hasil.langit = w.slice(0, 4); }
    else if (jenis === 'kabut') { const [, w, jarak] = baris.split(/\s+/), j = angka(jarak, 2); if (rona(w)) hasil.kabut = { warna: rona(w), dari: j ? Math.max(8, j[0]) : 18, sampai: j ? Math.max(24, j[1]) : 60 }; }
    else if (jenis === 'cahaya') { const [, w, arah, kuat] = baris.split(/\s+/), a = angka(arah, 3); if (rona(w) && a) hasil.cahaya = { warna: rona(w), arah: a.slice(0, 3), kuat: Math.max(.5, Math.min(5, Number(kuat) || 3)) }; }
    else if (BENTUK.includes(jenis) && hasil.jumlah < BATAS_BAGIAN) {
      const b = { b: jenis, p: angka(sifat.p, 3) ?? [0, 0, 0], r: angka(sifat.r, 3) ?? [0, 0, 0], w: rona(sifat.w) ?? '#cccccc', m: BAHAN.includes(sifat.m) ? sifat.m : 'doff' };
      const u = sifat.u ? angka(sifat.u, 1) : null; b.u = (u ? u.length === 1 ? [u[0], u[0], u[0]] : u.length === 2 ? [u[0], u[1], u[0]] : u : [1, 1, 1]).slice(0, 3).map(v => Math.max(.01, Math.abs(v)));
      if (GERAK.includes(sifat.g)) b.g = sifat.g;
      if (sifat.tebal) b.tebal = Math.max(.01, Math.min(5, Number(sifat.tebal) || .1));
      if (sifat.atas) b.atas = Math.max(0, Math.min(3, Number(sifat.atas) || 0));
      if (sifat.t) b.t = titik(sifat.t);
      if (sifat.d) b.d = /^[\d\s.,eEMLHVCSQTAZmlhvcsqtaz+-]{5,2000}$/.test(sifat.d) ? sifat.d : null;
      const sebar = Math.min(60, Math.round(Number(sifat.sebar) || 0));
      if (sebar > 1) b.sebar = { n: sebar, x: angka(sifat.x, 2) ?? [-12, 12], z: angka(sifat.z, 2) ?? [-24, -5], s: angka(sifat.s, 2) ?? [.7, 1.3] };
      if ((jenis === 'putar' || jenis === 'pipa') && !b.t || jenis === 'pelat' && !b.d) { hasil.salah.push(asli.trim().slice(0, 60)); continue; }
      tumpuk.at(-1).push(b); hasil.jumlah++;
      if (jenis === 'grup') { b.anak = []; if (buka) tumpuk.push(b.anak); }
    } else hasil.salah.push(asli.trim().slice(0, 60));
    if (jenis !== 'grup' || !buka) for (let n = 0; n < tutup && tumpuk.length > 1; n++) tumpuk.pop();
    else for (let n = 0; n < tutup && tumpuk.length > 1; n++) tumpuk.pop();
  }
  return hasil;
}

const SISTEM = `Anda pembuat model 3D untuk film animasi bergaya mainan tanah liat: bentuk membulat, warna jenuh yang serasi, detail secukupnya, siluet yang langsung dikenali.
Setiap model dibuat khusus untuk kejadian di narasi, bukan ikon dan bukan pemandangan umum. Penonton yang mematikan suara harus tetap bisa menebak apa yang sedang terjadi.

Tulis model dengan satu bagian per baris, dipisah tanda titik koma. Sumbu: x ke kanan, y ke atas, z ke arah penonton. Tanah di y=0.
Bentuk dan sifatnya:
- kotak, bola, kerucut, kapsul, batu, awan: u=lebar,tinggi,dalam. Titik p adalah pusatnya. Kotak bersudut bulat, bola boleh pipih, awan = gumpalan empuk.
- tabung: u=garis tengah,tinggi dan atas=perbandingan garis tengah ujung atas (0 sampai 3).
- cincin: u=garis tengah, tebal=tebal pipanya, terbaring menghadap penonton.
- putar: benda putar seperti botol atau bohlam, t=jari-jari,tinggi|jari-jari,tinggi|... dari bawah ke atas.
- pipa: tabung lentur mengikuti titik, t=x,y,z|x,y,z|... dan tebal=garis tengah. Cocok untuk ekor, dahan, belalai, kabel, percikan.
- pelat: bentuk pipih dari jalur SVG, d='M0 0 C...' dengan y ke atas, tebal=ketebalan. Cocok untuk daun, sirip, sayap, layar, ombak.
- medan: tanah bergelombang, u=lebar,tinggi bukit,dalam. Bagian tengah depan otomatis rata.
- air: permukaan air beriak, u=lebar,tinggi ombak,dalam.
- mata: sepasang mata yang berkedip menghadap arah z, u=garis tengah satu mata. Jarak antarmata otomatis. Arahkan dengan r.
- grup: menggabungkan bagian, ditutup dengan }. Contoh: grup p=2,0,-6 g=goyang {; tabung p=0,1,0 u=.4,2 w=#7a4a2a; bola p=0,2.6,0 u=2.2,1.8,2.2 w=#3f9c58; }
Sifat lain untuk semua bentuk:
- p=posisi, r=putaran dalam derajat x,y,z, w=warna #rrggbb.
- m=doff (biasa), kilap (licin), logam, kaca (tembus pandang), pijar (menyala).
- g=goyang (dari pangkal), ayun, putar, apung (naik turun), denyut, lintas (melintas pelan).
- sebar=jumlah x=dari,sampai z=dari,sampai s=skala terkecil,terbesar: menyalin bagian atau grup ke tempat acak. Hemat untuk pohon, rumput, batu, bintang, dan puing.

Aturan:
- Bagian harus saling menempel dan proporsional. Tidak ada bagian yang melayang tanpa alasan.
- Setiap benda penting memakai 8 sampai 25 bagian dengan minimal tiga warna: warna dasar, bagian lebih gelap, dan aksen.
- Tunjukkan gerak dan akibat: benda miring, pecah, terseret, berserakan.
- Hanya benda yang nyata di tempat itu. Tanpa cincin raksasa, busur cahaya, garis angin, atau hiasan abstrak.
- Tanpa huruf, angka, dan lambang.

Jawab hanya dengan satu objek JSON berisi kolom yang diminta. Isi setiap kolom adalah satu string model, tanpa tanda kutip ganda di dalamnya.`;

/** Perintah untuk adegan `i`; hanya meminta yang belum ada di `gambar`. Bentuknya sama dengan `buatPerintahGambar`. */
export function buatPerintahModel(topik, naskah, gambar, i, catatan = '') {
  const a = naskah.adegan[i], buka = naskah.adegan[0], film = JENIS[a.jenis].film, duel = film === 'duel', tema = TEMA[naskah.gaya.tema], perlu = kurang(naskah, gambar, i), kolom = {}, daftar = [];
  if (perlu.latar) {
    const tempat = film ? `${LATAR[a.tempat].nama}${a.lokasi ? `, ${a.lokasi}` : ''}; cahaya ${CAHAYA[a.cahaya].nama}; cuaca ${CUACA[a.cuaca].nama} (butiran cuaca ditambahkan mesin)` : `bebas menurut narasi, warna dasar ${LATAR[naskah.gaya.latar].nama}`;
    kolom.latar = 'panggung adegan, 25 sampai 70 baris';
    daftar.push(`Panggung adegan. Tempat: ${tempat}.
- Tiga baris pertama: langit #atas,#tengah,#cakrawala; kabut #warna dekat,jauh; cahaya #warna x,y,z kuat(1-4). Warna kabut sama dengan cakrawala. Contoh: langit #1b4f8f,#6fb4e8,#ffe2b8; kabut #ffe2b8 20,70; cahaya #fff1d6 -6,10,8 3
- Kamera berada di x=0 y=3.4 z=16 dan memandang ke z negatif. Layar tegak hanya melihat x -3.5 sampai 3.5 di z=0, dan melebar sampai kira-kira x -8 sampai 8 di z=-20. Kejadian terpenting harus berada di sana, pada z -3 sampai -14, dan cukup besar: tinggi 3 sampai 8 satuan.
- Pemain setinggi 3 satuan berdiri di sekitar x -2 sampai 2, z=0 dan ditambahkan mesin. Jangan membuat pemain itu lagi, dan jangan menaruh apa pun di depannya (z lebih dari -1) kecuali benda rendah di tepi.
- Permukaan pijakan (medan, air, atau lantai) membentang dari z 12 sampai z -60 dan selebar minimal 80.
- Isi tiga kedalaman: dekat z -2 sampai -6, tengah z -7 sampai -18, jauh z -20 sampai -50. Sisi kiri dan kanan sampai x -14 dan 14 juga terisi untuk layar lebar.
- Bagian atas layar (y di atas 7 pada z=-5) tenang untuk judul.${duel ? `\n- Hanya tempat kejadiannya; jangan membuat kedua pihak, bingkai, atau tanda panah.${['sama', 'ujian', 'tebak'].includes(a.jenis) ? '' : ` Sisi kiri (x negatif) adalah dunia ${buka.namaA}, sisi kanan dunia ${buka.namaB}, dan perbedaannya langsung terlihat.`}` : ''}`);
  }
  perlu.benda.forEach((e, n) => {
    const k = kolomIkon(a).find(x => namaIkon(naskah, i, x) === e), pihak = duel && /[AB]$/.exec(k)?.[0];
    kolom['benda' + (n + 1)] = `${a[k]} sebagai ${JENIS[a.jenis].kolom[k].ket}${pihak ? ` (${pihak} = ${buka['nama' + pihak]}${a.aspek ? `; ${a.aspek}: ${a['ciri' + pihak]}` : ''})` : ''}, 10 sampai 35 baris`;
  });
  if (perlu.benda.length) daftar.push(`Pemain dan benda, masing-masing model terpisah.
- Emoji hanya memberi tahu bendanya. Buat benda itu menurut naskah: jenis, bahan, dan keadaannya saat kejadian.
- Berdiri di y=0, berpusat di x=0 z=0, tinggi atau panjang sekitar 3 satuan. Mesin menyesuaikan ukurannya.
- Makhluk dan kendaraan menghadap ke kiri (x negatif), jadi moncong, mata, dan depannya berada di x negatif.${film ? `
- Tokoh utama ${duel ? '(pihak A dan B) ' : ''}punya wajah: pakai bentuk mata, lalu mulut dari pipa. Tokoh berupa benda memasang wajahnya di sisi z positif, menghadap penonton. Benda lain tidak diberi wajah.` : ''}${duel ? '\n- A dan B harus bisa dibedakan sekilas dari bentuknya, bukan hanya warnanya. Ikon rinci berupa bidikan dekat bagian itu saja, bukan tubuh utuh.' : ''}`);
  return {
    sistem: SISTEM,
    skema: { type: 'object', properties: Object.fromEntries(Object.entries(kolom).map(([k, ket]) => [k, { type: 'string', description: ket }])), required: Object.keys(kolom), additionalProperties: false },
    benda: Object.fromEntries(perlu.benda.map((e, n) => ['benda' + (n + 1), e])),
    pengguna: `Topik video: ${topik}
Warna utama: ${[...tema.udara, ...tema.bukit].join(', ')}; aksen ${tema.aksen.join(', ')}. Tambahkan warna alami bendanya supaya tidak satu warna semua.

Cerita lengkap:
${naskah.adegan.map((x, n) => `${n + 1}. ${x.narasi1} ${x.narasi2}`).join('\n')}

Buat model adegan ${i + 1}: "${a.narasi1} ${a.narasi2}"
Pemain di adegan ini: ${duel && a !== buka ? `${buka.namaA} di kiri dan ${buka.namaB} di kanan; ` : ''}${kolomIkon(a).map(k => `${a[k]} (${JENIS[a.jenis].kolom[k].ket})`).join('; ') || 'tidak ada'}${catatan ? `\nPermintaan pengguna, utamakan:\n${catatan}` : ''}

${daftar.join('\n\n')}

Kolom yang harus diisi:
${Object.entries(kolom).map(([k, ket]) => `  ${k}: ${ket}`).join('\n')}`,
  };
}

/** Pasangan `bacaGambar` untuk model 3D. */
export function periksaModel(jawaban, perintah) {
  const j = ambilJSON(jawaban), sah = {}, masalah = [];
  for (const k of perintah.skema.required) {
    const isi = String(j[k] ?? '').trim(), m = bacaModel(isi), latar = k === 'latar', min = latar ? 10 : 4;
    const salah = !isi ? 'masih kosong' : isi.length > 40000 ? 'terlalu panjang' : m.jumlah < min ? `terlalu sederhana, baru ${m.jumlah} bagian yang terbaca` : m.salah.length > m.jumlah / 3 ? `punya baris yang tidak dikenal, misalnya: ${m.salah.slice(0, 3).join(' / ')}`
      : latar && !m.langit ? 'belum punya baris langit' : '';
    if (salah) masalah.push(`${k} ${salah}`); else sah[k] = isi;
  }
  return { sah, masalah, fatal: [] };
}
