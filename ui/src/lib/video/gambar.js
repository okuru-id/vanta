// Ilustrasi buatan AI: latar kejadian per adegan dan gambar tiap tokoh atau benda, sebagai SVG.
// Emoji di naskah hanya menandai benda yang sama dan jadi cadangan selama gambarnya belum ada.
// `gambar` = { benda: { [emoji]: svg }, latar: { [nomor adegan dari 0]: { jauh, dekat } } }.
import { diberiWajah } from './film.js';
import { CAHAYA, CUACA, JENIS, LATAR, TEMA, ambilJSON, kunciIkon } from './skema.js';

export const LEBAR = 2400, TINGGI = 1920;   // kanvas latar; layar tegak menampilkan 1080 di tengahnya
export const gambarKosong = () => ({ benda: {}, latar: {} });
export const kolomIkon = a => Object.keys(JENIS[a.jenis].kolom).filter(k => k.startsWith('ikon'));

/** Nama gambar kolom `k` di adegan `i`; lihat `kunciIkon`. */
export const namaIkon = (naskah, i, k) => kunciIkon(k, naskah.adegan[i][k], i);

/** Yang belum digambar untuk adegan `i`: latarnya, dan benda yang pertama kali muncul di sana. */
export function kurang(naskah, gambar, i) {
  const milik = n => [...new Set(kolomIkon(naskah.adegan[n]).map(k => kunciIkon(k, naskah.adegan[n][k], n)))];
  const lebihDulu = new Set(naskah.adegan.slice(0, i).flatMap((_, n) => milik(n)));
  return { latar: !gambar.latar[i], benda: milik(i).filter(e => !gambar.benda[e] && !lebihDulu.has(e)) };
}
export const adeganKurang = (naskah, gambar) => naskah.adegan.map((_, i) => i).filter(i => { const k = kurang(naskah, gambar, i); return k.latar || k.benda.length; });

/** Lepas gambar milik adegan `i` supaya digambar ulang: latarnya dan benda yang pertama muncul di sana. */
export function lepasGambar(naskah, gambar, i) {
  const { [i]: _, ...latar } = gambar.latar, benda = { ...gambar.benda };
  for (const e of kurang(naskah, gambarKosong(), i).benda) delete benda[e];
  return { latar, benda };
}

const SISTEM = `Anda ilustrator buku cerita dan film animasi yang menggambar langsung dengan kode SVG.
Setiap gambar dibuat khusus untuk kejadian di narasi, bukan ikon, bukan emoji, dan bukan pemandangan umum. Penonton yang mematikan suara harus tetap bisa menebak apa yang sedang terjadi.

Cara menggambar:
- Bentuk organik dari <path> dengan lengkung halus. Hindari susunan lingkaran dan kotak polos.
- Setiap benda punya warna dasar, sisi bayangan, sisi terang, dan detail khas bahannya: urat, retakan, lipatan, percikan, jendela, serat.
- Cahaya datang dari satu arah yang sama di semua lapisan. Pakai gradien untuk langit, air, dan benda besar.
- Tanpa garis tepi hitam; bentuk dipisahkan oleh warna dan bayangan. Gaya ini sama untuk semua adegan.
- Ukuran, jarak, dan kemiringan dibuat tidak seragam. Tunjukkan gerak dan akibatnya: benda miring, terseret, pecah, tertiup, menetes.
- Yang jauh lebih pucat dan sederhana, yang dekat lebih gelap dan rinci.

Aturan teknis:
- Isi setiap kolom adalah isi SVG saja, tanpa tag <svg> pembungkus. Boleh memakai <defs>, <linearGradient>, <radialGradient>, <clipPath>, <g>, dan <use href="#id">.
- Semua atribut memakai kutip tunggal, misalnya <path d='M0 0' fill='#123456'/>. Setiap tag ditutup dengan benar.
- Dilarang memakai <text>, huruf, angka, <image>, <style>, <script>, <filter>, <mask>, dan animasi.

Jawab hanya dengan satu objek JSON berisi kolom yang diminta.`;

/** Perintah untuk adegan `i`; hanya meminta yang belum ada di `gambar`. */
export function buatPerintahGambar(topik, naskah, gambar, i, catatan = '') {
  const a = naskah.adegan[i], buka = naskah.adegan[0], film = !!JENIS[a.jenis].film, duel = JENIS[a.jenis].film === 'duel', tema = TEMA[naskah.gaya.tema], perlu = kurang(naskah, gambar, i);
  const kolom = {}, daftar = [];
  if (perlu.latar) {
    const tempat = film ? `${LATAR[a.tempat].nama}${a.lokasi ? `, ${a.lokasi}` : ''}; cahaya ${CAHAYA[a.cahaya].nama}; cuaca ${CUACA[a.cuaca].nama} (efek cuaca ditambahkan mesin)` : `bebas menurut narasi, warna dasar ${LATAR[naskah.gaya.latar].nama}`;
    kolom.jauh = `lapisan belakang, viewBox 0 0 ${LEBAR} ${TINGGI}: langit atau ruang beserta benda jauh, menutup seluruh kanvas tanpa celah, 12-30 bentuk`;
    kolom.dekat = `lapisan depan, viewBox sama, dengan latar transparan: tempat kejadian dan pijakannya, 25-60 bentuk`;
    daftar.push(`Latar adegan. Tempat: ${tempat}.
- Gambarkan kejadian di narasi, lengkap dengan akibatnya pada lingkungan sekitar.
- Bagian terpenting berada di x 700 sampai 1700, karena layar tegak hanya menampilkan bagian tengah itu. Sisi kiri dan kanan tetap terisi sampai tepi.
- Pemain berdiri di garis y 1430 dan ditambahkan mesin. Sediakan pijakan yang jelas di sana dan jangan menggambar pemain itu lagi.
${duel && !['sama', 'ujian', 'tebak'].includes(a.jenis) ? `- Layar terbagi dua di x 1200. Sisi kiri adalah dunia ${buka.namaA}, sisi kanan dunia ${buka.namaB}, dengan peralihan yang menyatu dan perbedaan yang langsung terlihat.
` : ''}${duel ? '- Hanya tempat kejadiannya. Jangan menggambar kedua pihak, balon, bingkai, lingkaran perbesaran, tanda panah, atau lambang, dan sisakan bagian tengah layar lapang karena mesin menaruh gambar serta teks di sana.\n' : ''}- Area y di bawah 620 tenang untuk judul. Area y di atas 1500 gelap dan sederhana untuk subtitle, tetapi terisi sampai y ${TINGGI}.`);
  }
  perlu.benda.forEach((e, n) => {
    const k = kolomIkon(a).find(x => kunciIkon(x, a[x], i) === e), emoji = a[k], pihak = duel && /[AB]$/.exec(k)?.[0];
    // Mata dan mulut tokoh benda berubah di tiap adegan, jadi digambar mesin.
    const polos = film && diberiWajah(e) && (/^ikon[AB]$/.test(k) || naskah.adegan.some(x => x.ikon === e || x.jenis === 'puncak' && x.ikon1 === e));
    kolom['benda' + (n + 1)] = `${emoji} sebagai ${JENIS[a.jenis].kolom[k].ket}${pihak ? ` (${pihak} = ${buka['nama' + pihak]}${a.aspek ? `; ${a.aspek}: ${a['ciri' + pihak]}` : ''})` : ''}, viewBox 0 0 400 400, latar transparan, 15-40 bentuk${polos ? '. DILARANG menggambar mata, mulut, alis, atau pipi: mesin menambahkannya di x 130-250 y 190-260, jadi biarkan bagian itu polos' : ''}`;
  });
  if (perlu.benda.length) daftar.push(`Pemain dan benda, masing-masing gambar terpisah.
- Emoji hanya memberi tahu bendanya. Gambar benda itu menurut naskah: jenis, bahan, dan keadaannya saat kejadian. Jangan meniru gaya emoji.
- Benda mengisi kanvas, titik tengah di x 200, bagian terbawah menyentuh y 376. Tanpa bayangan di tanah dan tanpa bingkai.
- Makhluk dan tokoh utama menghadap ke kiri.${duel ? `
- Bagian penting: A dan B harus bisa dibedakan sekilas dari bentuknya, bukan hanya warnanya. Gambar perbedaan yang disebut dengan jelas dan sedikit dibesar-besarkan. Ikon rinci berupa bidikan dekat, bukan tubuh utuh.` : film ? `
- Tokoh utama dipakai di seluruh film, jadi gambar dalam keadaan biasa tanpa percikan atau benda lain.` : ''}`);
  return {
    sistem: SISTEM,
    skema: { type: 'object', properties: Object.fromEntries(Object.entries(kolom).map(([k, ket]) => [k, { type: 'string', description: ket }])), required: Object.keys(kolom), additionalProperties: false },
    benda: Object.fromEntries(perlu.benda.map((e, n) => ['benda' + (n + 1), e])),
    pengguna: `Topik video: ${topik}
Warna: langit ${tema.udara.join(', ')}; daratan ${tema.bukit.join(', ')}; aksen ${tema.aksen.join(', ')}. Boleh menambah warna lain yang serasi.

Cerita lengkap:
${naskah.adegan.map((x, n) => `${n + 1}. ${x.narasi1} ${x.narasi2}`).join('\n')}

Gambar adegan ${i + 1}: "${a.narasi1} ${a.narasi2}"${a.judul ? `\nJudul di layar: ${a.judul}` : ''}
Pemain di adegan ini: ${duel && a !== buka ? `${buka.namaA} di kiri dan ${buka.namaB} di kanan; ` : ''}${kolomIkon(a).map(k => `${a[k]} (${JENIS[a.jenis].kolom[k].ket})`).join('; ') || 'tidak ada'}${catatan ? `\nPermintaan pengguna, utamakan:\n${catatan}` : ''}

${daftar.join('\n\n')}

Kolom yang harus diisi:
${Object.entries(kolom).map(([k, ket]) => `  ${k}: ${ket}`).join('\n')}`,
  };
}

const BENTUK = /<(path|circle|ellipse|rect|polygon|polyline|line|use)\b/g;
const TERLARANG = /<(text|image|style|script|filter|mask|foreignObject|animate\w*|set|a)\b|\son\w+\s*=|(?:href|url)\s*[=(]\s*['"]?\s*(?!['"]?#)[a-z/]/i;
/** Bungkus isi SVG dengan ukuran yang benar. `mutu` = perbesaran piksel terhadap satuan gambar. */
export const svg = (isi, latar, mutu = 1) => { const [w, h] = latar ? [LEBAR, TINGGI] : [400, 400]; return `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${Math.round(w * mutu)}" height="${Math.round(h * mutu)}" viewBox="0 0 ${w} ${h}">${isi}</svg>`; };

/** Ambil gambar yang sah dari jawaban AI; `masalah` menyebut yang harus digambar ulang. */
export function bacaGambar(jawaban, perintah) {
  const j = ambilJSON(jawaban), sah = {}, masalah = [];
  for (const k of perintah.skema.required) {
    const isi = String(j[k] ?? '').replace(/<\?xml[^>]*>|<!--[\s\S]*?-->/g, '').replace(/^\s*<svg\b[^>]*>|<\/svg>\s*$/gi, '').trim();
    const jumlah = (isi.match(BENTUK) || []).length, latar = k === 'jauh' || k === 'dekat';
    const salah = !isi ? 'masih kosong' : TERLARANG.test(isi) ? 'memakai elemen yang dilarang' : jumlah < (k === 'jauh' ? 4 : latar ? 10 : 6) ? `terlalu sederhana, baru ${jumlah} bentuk`
      : isi.length > 60000 ? 'terlalu panjang' : typeof DOMParser !== 'undefined' && new DOMParser().parseFromString(svg(isi, latar), 'image/svg+xml').querySelector('parsererror') ? 'bukan SVG yang sah; periksa tag dan atributnya' : '';
    if (salah) masalah.push(`${k} ${salah}`); else sah[k] = isi;
  }
  return { sah, masalah, fatal: [] };
}
/** Pasang hasil `bacaGambar`; latar hanya dipakai bila kedua lapisannya ada. */
export function pasangGambar(gambar, i, perintah, sah) {
  const benda = Object.fromEntries(Object.entries(perintah.benda).filter(([k]) => sah[k]).map(([k, e]) => [e, sah[k]]));
  return { benda: { ...gambar.benda, ...benda }, latar: sah.latar ? { ...gambar.latar, [i]: sah.latar } : sah.jauh && sah.dekat ? { ...gambar.latar, [i]: { jauh: sah.jauh, dekat: sah.dekat } } : gambar.latar };
}
