// Lembar musik latar. AI menyusun akor, melodi, irama, dan naik-turunnya mengikuti isi video;
// `src-tauri/src/musik.rs` memainkannya. Tanpa AI dipakai susunan bawaan menurut tema.
import { KERANGKA, acakDari } from './skema.js';

export const DASAR = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B'];
export const TANGGA = { mayor: 'cerah', minor: 'sedih atau serius', harmonik: 'minor yang tegang dan dramatis', dorian: 'kuno, bertualang', lidia: 'ajaib, takjub', miksolidia: 'santai, membumi', frigia: 'gelap, mengancam', pelog: 'gamelan, sakral, budaya Jawa dan Bali', slendro: 'gamelan, ringan, budaya dan alam Nusantara' };
export const SUARA = { piano: 'netral, perasaan', lonceng: 'ajaib, kecil, antariksa', petik: 'gitar atau kecapi, akrab, alam', suling: 'alam, pedesaan, budaya', gamelan: 'budaya Nusantara, sejarah', synth: 'teknologi, modern', senar: 'megah, dramatis' };
export const ALAS = { hangat: 'lembut', senar: 'megah', paduan: 'seperti paduan suara, agung', gelap: 'mencekam' };
export const BAS = { panjang: 'tenang', denyut: 'mendesak', lompat: 'riang', tanpa: 'tanpa bas' };
export const PERKUSI = { tanpa: 'hening', lembut: 'shaker dan sikat', elektronik: 'modern', kendang: 'tradisional', orkestra: 'genderang besar, epik' };

const PILIHAN = { dasar: Object.fromEntries(DASAR.map(d => [d, ''])), tangga: TANGGA, suara: SUARA, alas: ALAS, bas: BAS, perkusi: PERKUSI };
const NOT = /^([1-7][',]?|-|\.)$/;

const BAWAAN = {
  langit: ['Cerah dan ringan', 96, 'C', 'mayor', '1 5 6 4', "3 - 5 . 5 - 3 2 1 - 2 . 3 - - .", "6 - 5 . 3 - 5 . 2 - 3 2 1 - - .", 'piano', 'hangat', 'lompat', 'lembut', 'x.......x.x.....', '....x.......x...', 'x.x.x.x.x.x.x.x.'],
  hutan: ['Alam yang riang', 104, 'G', 'slendro', '1 4 1 5', "5 . 6 5 . 2 1 . 2 . 5 - 1 - . .", "1' . 6 5 . 6 5 2 1 . 2 . 1 - - .", 'suling', 'hangat', 'lompat', 'kendang', 'x.....x.x.......', '...x....x..x..x.', 'x.x.x.x.x.x.x.x.'],
  senja: ['Sendu dan hangat', 76, 'A', 'minor', '1 6 3 7', "5 - - 3 2 - 1 - 3 - - 2 1 - - .", "1' - 7 - 5 - 3 - 4 - 3 2 1 - - .", 'piano', 'senar', 'panjang', 'lembut', 'x.........x.....', '........x.......', '..x...x...x...x.'],
  samudra: ['Luas dan tenang', 72, 'D', 'dorian', '1 4 1 7', "1 - 5 - - . 4 3 1 - - . 2 - - .", "5 - 1' - 7 - 5 - 4 - 3 - 1 - - .", 'lonceng', 'hangat', 'panjang', 'lembut', 'x...............', '........x.......', '....x.......x...'],
  bara: ['Tegang dan mendesak', 118, 'D', 'harmonik', '1 1 6 5', "1 . 1 2 3 - 2 . 1 . 1 2 5 - - .", "5 - 6 5 4 . 3 . 2 - 3 2 1 - - .", 'senar', 'gelap', 'denyut', 'orkestra', 'x..x..x.x..x..x.', '....x.......x.xx', 'x.x.x.x.x.x.x.x.'],
  galaksi: ['Misterius dan takjub', 84, 'E', 'lidia', '1 2 6 2', "5 . . 4 - . 1 . 5 . . 7 - - . .", "1' . 7 . 5 . 4 . 3 - . 2 - - . .", 'lonceng', 'paduan', 'panjang', 'elektronik', 'x.......x.......', '............x...', '..x...x...x...x.'],
  kertas: ['Kisah lama', 88, 'D', 'dorian', '1 7 4 1', "1 2 3 - 5 . 4 3 2 - 3 . 1 - - .", "5 . 6 5 4 - 3 . 4 3 2 7, 1 - - .", 'petik', 'senar', 'lompat', 'kendang', 'x.....x...x.....', '....x..x....x...', 'x...x...x...x...'],
  mint: ['Segar dan lincah', 112, 'F', 'mayor', '1 6 4 5', "3 . 5 . 6 5 . 3 2 . 3 . 5 - . .", "1' . 6 . 5 . 3 . 4 . 2 . 1 - - .", 'synth', 'hangat', 'denyut', 'elektronik', 'x...x...x...x...', '....x.......x...', '..x...x...x...x.'],
};
/** Susunan tanpa AI: suasana menurut tema video, nada dasar dan tempo sedikit berbeda per naskah. */
export function musikBawaan(naskah) {
  const [suasana, tempo, dasar, tangga, akor, melodiA, melodiB, suara, alas, bas, perkusi, kick, snare, hat] = BAWAAN[naskah.gaya.tema] ?? BAWAAN.langit;
  const energi = KERANGKA[naskah.kerangka]?.film ? '22344532' : '32344342', n = naskah.adegan.length;
  const benih = acakDari(naskah.adegan.map(a => a.narasi1).join(''));
  return { suasana, tempo: tempo - 4 + benih % 9, dasar: DASAR[(DASAR.indexOf(dasar) + benih % 5) % 12], tangga, akor, melodiA, melodiB, suara, alas, bas, perkusi, kick, snare, hat, energi: Array.from({ length: n }, (_, i) => energi[Math.round(i * 7 / (n - 1))]).join(' ') };
}

const kata = v => (Array.isArray(v) ? v.join(' ') : String(v ?? '')).replace(/[’‘`]/g, "'").replace(/\|/g, ' ').trim();
/** Bagian yang salah diganti dari `cadangan`, jadi hasilnya selalu bisa dimainkan. */
export function rapikanMusik(mentah, cadangan) {
  const asal = mentah?.musik ?? mentah ?? {}, musik = { ...cadangan }, masalah = [];
  const pakai = (k, nilai, aturan) => { if (nilai == null) masalah.push(`${k} ${aturan}`); else musik[k] = nilai; };
  const suasana = kata(asal.suasana).replace(/[*_#]/g, '').slice(0, 40).trim();
  pakai('suasana', suasana || null, 'masih kosong');
  const tempo = Number(asal.tempo);
  pakai('tempo', tempo > 0 ? Math.round(Math.max(56, Math.min(150, tempo))) : null, 'harus angka 56 sampai 150');
  for (const [k, daftar] of Object.entries(PILIHAN)) pakai(k, Object.keys(daftar).find(d => d.toLowerCase() === kata(asal[k]).toLowerCase()), `harus salah satu dari ${Object.keys(daftar).join(', ')}`);
  const deret = (k, cocok, min, maks, aturan) => { const isi = kata(asal[k]).split(/[\s]+/); pakai(k, isi.length >= min && isi.length <= maks && isi.every(x => cocok.test(x)) ? isi.join(' ') : null, aturan); };
  deret('akor', /^[1-7]$/, 4, 8, 'harus 4 sampai 8 angka 1-7 dipisah spasi');
  for (const k of ['melodiA', 'melodiB']) deret(k, NOT, 16, 16, 'harus tepat 16 tanda dipisah spasi: angka 1-7 (boleh diikuti \' atau ,), - atau titik');
  const n = cadangan.energi.split(' ').length;
  deret('energi', /^[1-5]$/, n, n, `harus tepat ${n} angka 1-5 dipisah spasi`);
  for (const k of ['kick', 'snare', 'hat']) { const isi = kata(asal[k]).replace(/\s/g, '').toLowerCase(); pakai(k, /^[x.]{16}$/.test(isi) ? isi : null, 'harus tepat 16 tanda x atau titik'); }
  return { musik, masalah };
}

const daftar = d => Object.entries(d).map(([k, v]) => v ? `${k} (${v})` : k).join('; ');
/** Penjelasan setiap kolom; juga ditempelkan ke perintah salin-tempel. */
export const aturanMusik = adegan => `Musik ini diputar pelan di bawah narasi. Penonton harus bisa menebak suasana topiknya dari musiknya saja.
- Tentukan dulu perasaan cerita ini, lalu pilih tempo, tangga nada, dan alat musik yang mendukungnya. Jangan memilih musik ceria untuk topik sedih, bahaya, atau kematian.
- melodiA adalah motif pendek yang mudah diingat dan memberi ruang: sekitar sepertiga tandanya diam atau ditahan. melodiB menjawabnya dan berakhir di nada 1.
- energi mengikuti cerita: naik menuju kejutan atau puncak, turun di bagian sedih atau penutup. Jangan rata.

Kolom:
suasana: nama suasana musiknya, 2 sampai 4 kata Bahasa Indonesia
tempo: ketukan per menit, 56 sampai 150
dasar: nada dasar, salah satu dari: ${DASAR.join(', ')}
tangga: tangga nada, salah satu dari: ${daftar(TANGGA)}
akor: 4 sampai 8 angka 1-7 dipisah spasi; tiap angka satu akor pada derajat tangga nada itu, satu akor per birama 4/4
melodiA, melodiB: masing-masing tepat 16 tanda dipisah spasi, dua birama not seperdelapan. Angka 1-7 = derajat tangga nada, tambah ' untuk satu oktaf naik atau , untuk satu oktaf turun; - = nada sebelumnya ditahan; . = diam. Contoh bentuk: 5 - 3 . 2 - 1 . 3 - 5 6 5 - - .
suara: alat musik melodi, salah satu dari: ${daftar(SUARA)}
alas: latar akor, salah satu dari: ${daftar(ALAS)}
bas: salah satu dari: ${daftar(BAS)}
perkusi: salah satu dari: ${daftar(PERKUSI)}
kick, snare, hat: pola satu birama, masing-masing tepat 16 tanda tanpa spasi, x = dipukul, . = diam; tetap diisi walau perkusi tanpa
energi: tepat ${adegan} angka 1-5 dipisah spasi, satu per adegan. 1 = alas saja, 2 = tambah melodi, 3 = tambah bas dan hat, 4 = tambah kick dan snare, 5 = puncak penuh`;

const teks = { type: 'string' }, pilihan = d => ({ type: 'string', enum: Object.keys(d) });
const KOLOM = { suasana: teks, tempo: { type: 'number' }, dasar: pilihan(PILIHAN.dasar), tangga: pilihan(TANGGA), akor: teks, melodiA: teks, melodiB: teks, suara: pilihan(SUARA), alas: pilihan(ALAS), bas: pilihan(BAS), perkusi: pilihan(PERKUSI), kick: teks, snare: teks, hat: teks, energi: teks };

export function buatPerintahMusik(topik, naskah, hindari = []) {
  const cerita = naskah.adegan.map((a, i) => `${i + 1}. ${a.narasi1} ${a.narasi2}`).join('\n');
  return {
    sistem: 'Anda komponis musik latar untuk video pendek berbahasa Indonesia. Anda menulis lembar musik sebagai JSON; mesin yang memainkannya. Jawab hanya dengan satu objek JSON yang memuat semua kolom yang diminta.',
    pengguna: `Susun musik latar untuk video ini.\nTopik: ${topik}\nCerita per adegan:\n${cerita}\n\n${aturanMusik(naskah.adegan.length)}${
      hindari.length ? `\n\nMusik video sebelumnya berikut ini jangan diulang; buat yang terdengar jelas berbeda selama tetap cocok:\n${hindari.map(h => '- ' + h).join('\n')}` : ''}

Jawab hanya dengan satu objek JSON yang memuat semua kolom di atas.`,
    skema: { type: 'object', properties: KOLOM, required: Object.keys(KOLOM), additionalProperties: false },
  };
}
