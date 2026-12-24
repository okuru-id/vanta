// Formulir isi video. AI memilih adegan, warna, dan latar dari daftar di sini, lalu
// mengisi kolomnya; tata letak, animasi, dan durasi ditentukan kode, bukan AI.
// File ini dipakai bersama oleh server dan browser.

export const BATAS = { kataKalimatMin: 4, kataKalimatMaks: 10, kataTotalMin: 95, kataTotalMaks: 135 };
// Durasi video (detik) menentukan jumlah adegan; tempo narasi per adegan selalu sama. Batas kata total di atas untuk 60 detik.
export const DURASI = [30, 45, 60, 90];
const DETIK_ADEGAN = 7.5;
export const jumlahAdegan = (durasi = 60) => durasi / DETIK_ADEGAN;
export const durasiNaskah = naskah => naskah.adegan.length * DETIK_ADEGAN;
const batasTotal = n => [BATAS.kataTotalMin, BATAS.kataTotalMaks].map(kata => Math.round(kata * n / jumlahAdegan()));

const teks = (maks, ket) => ({ jenis: 'teks', maks, ket });
const ikon = (ket, bawaan = '✨') => ({ jenis: 'ikon', ket, bawaan });
const angka = (ket, min = 0, maks = 100) => ({ jenis: 'angka', ket, min, maks });
const JUDUL = teks(32, 'judul adegan, singkat dan jelas');
const dariDaftar = (daftar, ket, bawaan) => ({ jenis: 'pilih', daftar, ket, bawaan });

// `terang` memakai tinta gelap dan aksen tua supaya teks tetap terbaca.
export const TEMA = {
  langit: { nama: 'Langit', kesan: 'biru, langit dan cuaca', latar: ['#0A1730', '#16325F'], kartu: '#1D3E70', aksen: ['#4AA3FF', '#FFB03A', '#FF6A5A'], udara: ['#1C63C9', '#62AEF2', '#C4E6FB'], bukit: ['#5F9FC9', '#2F6E8E', '#123A52'] },
  hutan: { nama: 'Hutan', kesan: 'hijau, alam dan hewan', latar: ['#0B2320', '#17453B'], kartu: '#1F5648', aksen: ['#5FD39A', '#FFD257', '#FF8A5C'], udara: ['#1E7F74', '#6CC5A4', '#E3F2C4'], bukit: ['#5DAA83', '#2C7359', '#103B31'] },
  senja: { nama: 'Senja', kesan: 'ungu jingga, perasaan dan budaya', latar: ['#1F1438', '#48244F'], kartu: '#5A3163', aksen: ['#FF9A4F', '#FFD36B', '#FF6F91'], udara: ['#2A2860', '#B2456B', '#FFB05E'], bukit: ['#8E3B5C', '#55264F', '#22143A'] },
  samudra: { nama: 'Samudra', kesan: 'toska tua, laut dan air', latar: ['#04222E', '#07495A'], kartu: '#0E5B6E', aksen: ['#3FE0D0', '#FFC98B', '#FF8E8E'], udara: ['#065A7A', '#19A3B5', '#B5F0E6'], bukit: ['#1C8CA0', '#0B5F75', '#04303F'] },
  bara: { nama: 'Bara', kesan: 'merah, panas, bahaya, energi', latar: ['#260B0B', '#571B14'], kartu: '#702A1E', aksen: ['#FF8552', '#FFD166', '#FF9FA8'], udara: ['#5E1212', '#D6472B', '#FFC26B'], bukit: ['#A63A24', '#66201A', '#2B0D0D'] },
  galaksi: { nama: 'Galaksi', kesan: 'hitam ungu, antariksa dan misteri', latar: ['#090818', '#1E1746'], kartu: '#2E2563', aksen: ['#A88BFF', '#66E3FF', '#FF8AD8'], udara: ['#0B0A22', '#2A1F63', '#6A47B8'], bukit: ['#4A3A94', '#2B2163', '#120E30'] },
  kertas: { nama: 'Kertas', kesan: 'terang krem, sejarah, buku, makanan', tinta: '#2B2016', salah: '#A8281C', benar: '#1C6238', latar: ['#F8F0E0', '#EBDCC0'], kartu: '#FFFDF6', aksen: ['#1B5594', '#A33A17', '#73306F'], udara: ['#F2D9A8', '#F6E6C6', '#FBF3E2'], bukit: ['#DDB98A', '#C2925F', '#94643B'] },
  mint: { nama: 'Mint', kesan: 'terang segar, kesehatan, tubuh, sains', tinta: '#0F302A', salah: '#A92C35', benar: '#14633F', latar: ['#EAF7F1', '#CDE9DE'], kartu: '#FFFFFF', aksen: ['#08614F', '#9C3F14', '#3A4C9C'], udara: ['#A7DDD0', '#CFEFE4', '#F1FBF6'], bukit: ['#8CCBB8', '#58A893', '#2C7564'] },
};
/** Pemandangan pembuka dan penutup, juga motif samar di belakang adegan lain. */
export const LATAR = {
  bukit: { nama: 'Bukit', kesan: 'alam terbuka, umum' },
  laut: { nama: 'Laut', kesan: 'laut, air, perjalanan' },
  rimba: { nama: 'Rimba', kesan: 'pohon, hewan, lingkungan' },
  gurun: { nama: 'Gurun', kesan: 'panas, kering, purba' },
  kota: { nama: 'Kota', kesan: 'manusia, ekonomi, sejarah, pekerjaan' },
  angkasa: { nama: 'Angkasa', kesan: 'antariksa, waktu, fisika' },
  sel: { nama: 'Sel', kesan: 'tubuh, kesehatan, kimia, makanan' },
  sirkuit: { nama: 'Sirkuit', kesan: 'teknologi, listrik, data' },
  awan: { nama: 'Di atas awan', kesan: 'langit tinggi, cuaca, penerbangan' },
  air: { nama: 'Dalam air', kesan: 'di bawah permukaan laut, sungai, atau cairan' },
  tanah: { nama: 'Bawah tanah', kesan: 'tanah, akar, gua, tambang' },
  ruang: { nama: 'Dalam ruangan', kesan: 'rumah, dapur, bengkel, pabrik, laboratorium' },
  abstrak: { nama: 'Abstrak', kesan: 'gagasan, matematika, bahasa, psikologi' },
};

/** Cahaya dan cuaca hanya untuk adegan film. `udara` kosong = langit menurut tema; `nuansa` = warna lampu di atas pemandangan. */
export const CAHAYA = {
  pagi: { nama: 'Pagi', kesan: 'awal, harapan', udara: ['#5B86B8', '#F2B59A', '#FFE3B8'], nuansa: '#FFE2C8' },
  siang: { nama: 'Siang', kesan: 'terang, biasa' },
  senja: { nama: 'Senja', kesan: 'haru, perubahan', udara: ['#2A2860', '#C04F5E', '#FFB361'], nuansa: '#E8A088' },
  malam: { nama: 'Malam', kesan: 'gelap, tegang, sunyi', udara: ['#050A1E', '#101C44', '#33478A'], nuansa: '#5868A8' },
};
export const CUACA = {
  cerah: { nama: 'Cerah', kesan: 'tanpa efek' }, kabut: { nama: 'Kabut', kesan: 'misterius' }, hujan: { nama: 'Hujan', kesan: 'air turun' }, salju: { nama: 'Salju', kesan: 'beku' },
  debu: { nama: 'Debu', kesan: 'kering, angin' }, bara: { nama: 'Bara', kesan: 'panas, api' }, gelembung: { nama: 'Gelembung', kesan: 'dalam cairan' }, kilau: { nama: 'Kilau', kesan: 'ajaib, cahaya' },
};

export const JENIS = {
  pembuka: { nama: 'Pembuka', kolom: {
    judul1: teks(20, 'baris pertama judul pembuka, memancing rasa ingin tahu'),
    judul2: teks(20, 'baris kedua, menyambung baris pertama menjadi satu kalimat'),
    ikon: ikon('gambar utama topik', '❓') } },
  fokus: { nama: 'Fokus', kolom: {
    judul: JUDUL, ikon: ikon('benda utama yang dijelaskan', '🔍'),
    label1: teks(16, 'ciri atau bagian pertama'), label2: teks(16, 'ciri atau bagian kedua'), label3: teks(16, 'ciri atau bagian ketiga') } },
  alur: { nama: 'Alur', kolom: {
    judul: JUDUL,
    ikon1: ikon('titik awal', '🟢'), label1: teks(16, 'nama titik awal'),
    ikon2: ikon('titik tengah', '🔄'), label2: teks(16, 'nama titik tengah'),
    ikon3: ikon('titik akhir', '🏁'), label3: teks(16, 'nama titik akhir') } },
  langkah: { nama: 'Langkah', kolom: {
    judul: JUDUL,
    ikon1: ikon('langkah 1', '🔹'), langkah1: teks(34, 'isi langkah 1'),
    ikon2: ikon('langkah 2', '🔹'), langkah2: teks(34, 'isi langkah 2'),
    ikon3: ikon('langkah 3', '🔹'), langkah3: teks(34, 'isi langkah 3') } },
  siklus: { nama: 'Siklus', kolom: {
    judul: JUDUL,
    ikon1: ikon('tahap 1', '🔵'), label1: teks(14, 'nama tahap 1'),
    ikon2: ikon('tahap 2', '🟡'), label2: teks(14, 'nama tahap 2'),
    ikon3: ikon('tahap 3', '🟠'), label3: teks(14, 'nama tahap 3'),
    ikon4: ikon('tahap 4', '🟢'), label4: teks(14, 'nama tahap 4, yang kembali ke tahap 1') } },
  perbandingan: { nama: 'Perbandingan', kolom: {
    judul: JUDUL,
    ikonA: ikon('pihak A', '🅰️'), namaA: teks(14, 'nama pihak A'), ciriA: teks(36, 'ciri pembeda pihak A'),
    ikonB: ikon('pihak B', '🅱️'), namaB: teks(14, 'nama pihak B'), ciriB: teks(36, 'ciri pembeda pihak B') } },
  batang: { nama: 'Grafik batang', kolom: {
    judul: JUDUL,
    label1: teks(22, 'nama batang 1'), nilai1: angka('besar relatif batang 1, 0 sampai 100'),
    label2: teks(22, 'nama batang 2'), nilai2: angka('besar relatif batang 2, 0 sampai 100'),
    label3: teks(22, 'nama batang 3'), nilai3: angka('besar relatif batang 3, 0 sampai 100') } },
  fakta: { nama: 'Mitos dan fakta', kolom: {
    judul: JUDUL,
    mitos: teks(56, 'anggapan keliru yang umum'), fakta: teks(56, 'penjelasan yang benar') } },
  sorotan: { nama: 'Sorotan', kolom: {
    ikon: ikon('benda yang disorot', '❗'), besar: teks(14, 'satu angka atau kata yang paling mengejutkan; angka hanya jika pasti benar'),
    arti: teks(48, 'arti angka atau kata itu') } },
  linimasa: { nama: 'Linimasa', kolom: {
    judul: JUDUL,
    waktu1: teks(12, 'waktu atau tahap pertama'), peristiwa1: teks(34, 'yang terjadi pada waktu pertama'),
    waktu2: teks(12, 'waktu atau tahap kedua'), peristiwa2: teks(34, 'yang terjadi pada waktu kedua'),
    waktu3: teks(12, 'waktu atau tahap ketiga'), peristiwa3: teks(34, 'yang terjadi pada waktu ketiga') } },
  akibat: { nama: 'Sebab dan akibat', kolom: {
    judul: JUDUL, ikon: ikon('penyebab', '⚡'), sebab: teks(24, 'satu penyebab'),
    ikon1: ikon('akibat 1', '🔹'), akibat1: teks(24, 'akibat 1'),
    ikon2: ikon('akibat 2', '🔹'), akibat2: teks(24, 'akibat 2'),
    ikon3: ikon('akibat 3', '🔹'), akibat3: teks(24, 'akibat 3') } },
  kuis: { nama: 'Kuis', kolom: {
    pertanyaan: teks(48, 'pertanyaan pilihan ganda'),
    pilihan1: teks(24, 'pilihan 1'), pilihan2: teks(24, 'pilihan 2'), pilihan3: teks(24, 'pilihan 3'),
    jawaban: angka('nomor pilihan yang benar, 1 sampai 3; narasi pertama bertanya, narasi kedua menjawab', 1, 3) } },
  cerita: { nama: 'Suasana', kolom: {
    judul: JUDUL, ikon: ikon('tokoh atau benda utama dalam suasana nyata', '🌟'),
    ikon1: ikon('benda di sebelah kiri tokoh', '🔹'), ikon2: ikon('benda di sebelah kanan tokoh', '🔹') } },
  penutup: { nama: 'Penutup', kolom: {
    istilah: teks(22, 'istilah atau gagasan kunci'), ringkas: teks(44, 'kesimpulan satu baris'),
    ikon: ikon('gambar penutup', '💡') } },
};
// Delapan adegan film: satu tokoh menjalani prosesnya. Gerak kamera dan pemainnya ada di `film.js`.
const TOKOH = ikon('tokoh utama dalam wujudnya saat ini; sama dengan adegan sebelumnya', '💧');
const film = (nama, kolom, lokasi = true) => ({ nama, film: true, kolom: {
  ...kolom, ...(lokasi && { lokasi: teks(30, 'keterangan tempat atau waktu di sudut layar, misalnya "Lereng Gayo, pukul lima pagi"') }),
  tempat: dariDaftar(LATAR, 'lokasi adegan', 'bukit'), cahaya: dariDaftar(CAHAYA, 'waktu dan suasana cahaya', 'siang'), cuaca: dariDaftar(CUACA, 'efek udara', 'cerah') } });
Object.assign(JENIS, {
  bukaan: film('Judul film', { judul: teks(32, 'judul film yang puitis atau menegangkan, bukan pertanyaan dan bukan nama topik'), ikon: { ...TOKOH, ket: 'tokoh utama, tampak kecil di kejauhan' } }, false),
  tokoh: film('Tokoh', { ikon: TOKOH, ikon1: ikon('benda atau teman di dunia tokoh', '🌿'), ikon2: ikon('benda lain di dunia tokoh', '🪨') }),
  pemicu: film('Pemicu', { ikon: TOKOH, ikon1: ikon('yang datang dan mengubah keadaan tokoh', '☀️') }),
  perjalanan: film('Perjalanan', { ikon: TOKOH, ikon1: ikon('yang dilewati tokoh lebih dulu', '🌳'), ikon2: ikon('yang dilewati tokoh berikutnya', '⛰️') }),
  rintangan: film('Rintangan', { ikon: TOKOH, ikon1: ikon('lawan atau rintangan, tampil sangat besar', '🌪️') }),
  puncak: film('Puncak', { ikon: TOKOH, ikon1: ikon('wujud tokoh setelah berubah, atau hasil perubahannya', '✨') }),
  dunia: film('Setelahnya', { ikon: { ...TOKOH, ket: 'tokoh dalam wujud barunya' }, ikon1: ikon('yang ikut merasakan akibatnya', '🌱'), ikon2: ikon('yang ikut merasakan akibatnya', '🏡'), ikon3: ikon('yang ikut merasakan akibatnya', '🐦') }),
  akhir: film('Akhir film', { ikon: { ...TOKOH, ket: 'tokoh saat melangkah pergi' }, istilah: teks(22, 'nama ilmiah atau nama umum proses ini'), ringkas: teks(44, 'kalimat penutup film, satu baris') }, false),
});
// Enam adegan duel: A dan B ditetapkan di `tanding`, lalu dipakai semua adegan sesudahnya. Tata letaknya ada di `duel.js`.
const PIHAK = { A: { nama: 'A' }, B: { nama: 'B' } };
const duel = (nama, kolom, lokasi) => ({ ...film(nama, kolom, !!lokasi), film: 'duel' });
Object.assign(JENIS, {
  tanding: duel('Pembuka duel', {
    judul: teks(32, 'judul yang mempertemukan keduanya dan memancing rasa ingin tahu, tanpa menyebut "vs"'),
    namaA: teks(16, 'nama pihak A'), ikonA: ikon('wujud utuh pihak A', '🔵'), namaB: teks(16, 'nama pihak B'), ikonB: ikon('wujud utuh pihak B', '🔴') }),
  ronde: duel('Ronde', {
    aspek: teks(20, 'hal yang diadu di ronde ini, satu atau dua kata benda'),
    ikonRinciA: ikon('bukti aspek ini pada A, dilihat dari dekat', '🔍'), ciriA: teks(28, 'keadaan aspek ini pada A'),
    ikonRinciB: ikon('bukti aspek ini pada B, dilihat dari dekat', '🔍'), ciriB: teks(28, 'keadaan aspek yang sama pada B') }),
  sama: duel('Kesamaan', {
    ikon1: ikon('benda yang menunjukkan kesamaan pertama', '🤝'), sama1: teks(28, 'kesamaan pertama, melanjutkan kata "Sama-sama"'),
    ikon2: ikon('benda yang menunjukkan kesamaan kedua', '🔗'), sama2: teks(28, 'kesamaan kedua, melanjutkan kata "Sama-sama"') }),
  ujian: duel('Ujian', {
    situasi: teks(32, 'keadaan nyata yang dihadapi keduanya'), ikon1: ikon('benda atau tantangan yang dihadapi', '⚡'),
    hasilA: teks(20, 'yang terjadi pada A'), hasilB: teks(20, 'yang terjadi pada B') }),
  tebak: duel('Tebak', {
    petunjuk: teks(36, 'satu ciri dari ronde sebelumnya yang hanya dimiliki salah satunya, tanpa menyebut namanya'),
    jawaban: { ...dariDaftar(PIHAK, 'pihak yang dimaksud petunjuk, isi A atau B', 'A'), pendek: true } }),
  putusan: duel('Putusan', {
    ringkas: teks(40, 'kesimpulan yang mudah diingat'), kunciA: teks(36, 'tanda pasti atau saat yang tepat untuk A'), kunciB: teks(36, 'tanda pasti atau saat yang tepat untuk B') }),
});
/** Nama gambar di peta pelukis. Kedua pihak boleh beremoji sama (dua jenis buaya), jadi gambarnya dibedakan; `i` = nomor adegan. */
export const kunciIkon = (kolom, emoji, i) => { const [, rinci, sisi] = /^ikon(Rinci)?([AB])$/.exec(kolom) || []; return sisi ? `${emoji}${rinci ? i : ''}${sisi}` : emoji; };
for (const j of Object.values(JENIS)) {
  j.kolom.narasi1 = { jenis: 'narasi', ket: 'kalimat narasi pertama' };
  j.kolom.narasi2 = { jenis: 'narasi', ket: 'kalimat narasi kedua' };
}

// Peran tiap adegan bila AI menyusun sendiri urutannya.
const PERAN = {
  pembuka: 'pancing rasa ingin tahu tentang topik ini',
  fokus: 'kenalkan satu hal beserta tiga ciri atau bagiannya',
  alur: 'perpindahan atau perubahan dari awal ke akhir',
  langkah: 'tiga langkah, cara, atau alasan yang berurutan',
  siklus: 'empat tahap yang berulang; hanya untuk hal yang memang berputar',
  perbandingan: 'dua hal atau dua keadaan yang berlawanan',
  batang: 'tiga hal yang besarnya jelas berbeda',
  fakta: 'satu salah paham yang benar-benar umum beserta faktanya',
  sorotan: 'satu angka atau kata yang mengejutkan, ditampilkan sangat besar',
  linimasa: 'tiga peristiwa menurut waktu, sejarah, atau umur',
  akibat: 'satu penyebab dengan tiga akibat',
  kuis: 'ajak penonton menebak, lalu beri jawabannya',
  cerita: 'gambaran suasana atau contoh nyata sehari-hari',
  penutup: 'jawab rasa ingin tahu di pembuka dan sebut gagasan kuncinya',
};
const PILIHAN = Object.keys(PERAN).filter(j => j !== 'pembuka' && j !== 'penutup');
const tengah = durasi => jumlahAdegan(durasi) - 2;   // adegan di antara pembuka dan penutup

// [jenis, peran, durasi terpendek yang memuatnya]; tanpa angka = selalu ada. Jumlahnya harus pas dengan `jumlahAdegan`.
export const KERANGKA = {
  otomatis: { nama: 'Otomatis', ket: 'AI memilih adegan yang cocok dengan topik', adegan:
    [['pembuka'], ['cerita', 60], ['fokus'], ['linimasa', 90], ['alur'], ['sorotan', 45], ['batang', 90], ['perbandingan', 60], ['akibat', 90], ['fakta', 45], ['kuis', 90], ['penutup']].map(([j, d]) => [j, PERAN[j], d]) },
  penjelasan: { nama: 'Penjelasan', ket: 'Menjawab "kenapa" atau "bagaimana"', adegan: [
    ['pembuka', 'ajukan pertanyaan yang memancing rasa ingin tahu'],
    ['cerita', 'gambarkan kejadian sehari-hari tempat hal ini terlihat', 90],
    ['fokus', 'kenalkan hal utama dan tiga cirinya', 45],
    ['alur', 'tunjukkan apa yang bergerak atau berubah, dari awal ke akhir'],
    ['langkah', 'uraikan sebabnya dalam tiga langkah berurutan'],
    ['sorotan', 'tonjolkan satu angka atau kata yang paling mengejutkan', 90],
    ['perbandingan', 'bandingkan dua keadaan agar sebabnya terlihat', 45],
    ['batang', 'perlihatkan perbedaan besar secara relatif', 60],
    ['akibat', 'tunjukkan tiga akibatnya dalam kehidupan nyata', 90],
    ['fakta', 'luruskan satu salah paham yang umum', 60],
    ['kuis', 'uji pemahaman penonton dengan satu pertanyaan', 90],
    ['penutup', 'jawab pertanyaan pembuka dan sebut istilah kuncinya'] ] },
  proses: { nama: 'Proses', ket: 'Film pendek: satu tokoh menjalani prosesnya dari awal sampai akhir', film: true, adegan: [
    ['bukaan', 'bidikan jauh yang memperlihatkan dunia cerita, sesaat sebelum semuanya dimulai'],
    ['tokoh', 'kenalkan tokoh dari dekat: di mana ia berada dan apa yang sedang ia alami', 45],
    ['pemicu', 'sesuatu datang dan memulai prosesnya; di kalimat kedua tokoh terkena akibatnya'],
    ['perjalanan', 'tokoh bergerak melewati tahap berikutnya, bertemu dua hal di jalan', 60],
    ['tokoh', 'tokoh berhenti sejenak di tempat baru; keadaannya mulai berbeda dari semula', 90],
    ['rintangan', 'gangguan pertama yang lebih ringan: tokoh lolos, tetapi keadaannya makin sulit', 90],
    ['perjalanan', 'tokoh terbawa lebih jauh ke tahap berikutnya, melewati dua hal yang belum pernah muncul', 90],
    ['rintangan', 'tahap tersulit: kalimat pertama lawan muncul, kalimat kedua tokoh menghadapinya', 45],
    ['puncak', 'tahap penentu: kalimat pertama menahan napas, kalimat kedua tokoh berubah wujud atau berhasil'],
    ['dunia', 'perlihatkan dunia sesudah perubahan itu dan siapa yang merasakannya', 60],
    ['perjalanan', 'tokoh dalam wujud barunya menuju tujuan terakhir, melewati dua hal yang ikut berubah', 90],
    ['akhir', 'tokoh melangkah pergi atau kembali ke awal; kalimat terakhir menyebut nama prosesnya'] ] },
  banding: { nama: 'A lawan B', ket: 'Duel: dua hal yang mirip diadu ronde demi ronde', film: 'duel', adegan: [
    ['tanding', 'pertemukan A dan B di tempat keduanya sering tertukar'],
    ['ronde', 'perbedaan yang paling mudah dilihat mata'],
    ['ronde', 'perbedaan cara hidup, cara kerja, atau isi di dalamnya'],
    ['sama', 'dua kesamaan yang membuat orang sering keliru', 60],
    ['ujian', 'keduanya menghadapi keadaan yang sama, tetapi hasilnya berbeda', 45],
    ['ronde', 'perbedaan yang paling mengejutkan dan jarang diketahui', 60],
    ['ujian', 'keadaan lain yang membalik dugaan penonton', 90],
    ['ronde', 'perbedaan asal, tempat, atau waktu keduanya ditemui', 90],
    ['tebak', 'ajak penonton menebak: kalimat pertama memberi petunjuk mudah, kalimat kedua menyebut jawabannya', 90],
    ['ronde', 'perbedaan yang paling berpengaruh bagi manusia', 90],
    ['tebak', 'tebakan terakhir yang lebih sulit: kalimat pertama memberi petunjuk, kalimat kedua menyebut jawabannya', 45],
    ['putusan', 'simpulkan cara pasti membedakan A dan B'] ] },
};

export const acakDari = s => { let h = 2166136261; for (const c of String(s)) h = Math.imul(h ^ c.codePointAt(0), 16777619); h ^= h >>> 15; h = Math.imul(h, 2246822507); return (h ^ h >>> 13) >>> 0; };
const kocok = a => a.map(v => [Math.random(), v]).sort((x, y) => x[0] - y[0]).map(x => x[1]);

const susunan = (kerangka, durasi = 60, jenis) => jenis ? jenis.map(j => [j, PERAN[j]]) : KERANGKA[kerangka].adegan.filter(([, , min = 0]) => durasi >= min);
export const jenisAdegan = (kerangka, durasi) => {
  if (!KERANGKA[kerangka]) throw new Error('Kerangka tidak dikenal: ' + kerangka);
  return susunan(kerangka, durasi).map(a => a[0]);
};
export const jumlahKata = s => (String(s || '').match(/[\p{L}\p{N}][\p{L}\p{N}\-'’.,/]*/gu) || []).length;

// JSON Schema tanpa larik dan tanpa kolom opsional: bentuk ini diterima
// mode "structured output" semua penyedia dan tidak memberi ruang variasi.
const obj = properties => ({ type: 'object', properties, required: Object.keys(properties), additionalProperties: false });
const pilihan = (daftar, ket) => ({ type: 'string', enum: Object.keys(daftar), ...(ket && { description: ket }) });

/** `jenis` = susunan dari `bacaRencana`; tanpa itu dipakai susunan tetap milik kerangka. */
export function buatSkema(kerangka, jenis, durasi) {
  const isi = jenis ? {} : { tema: pilihan(TEMA), ...(!KERANGKA[kerangka].film && { latar: pilihan(LATAR) }) };
  susunan(kerangka, durasi, jenis).forEach(([j], i) => { isi['adegan' + (i + 1)] = skemaAdegan(j); });
  return obj(isi);
}
function skemaAdegan(j) {
  const p = {};
  for (const [k, d] of Object.entries(JENIS[j].kolom)) {
    p[k] = d.jenis === 'pilih' ? pilihan(d.daftar, d.ket) : d.jenis === 'angka' ? { type: 'number', description: d.ket }
      : { type: 'string', description: d.jenis === 'ikon' ? `satu emoji: ${d.ket}` : d.jenis === 'narasi'
        ? `${d.ket}, ${BATAS.kataKalimatMin}-${BATAS.kataKalimatMaks} kata` : `${d.ket}, maksimal ${d.maks} karakter` };
  }
  return obj(p);
}

const KHAS = `- Pilih satu sudut cerita yang khas untuk topik ini, lalu bangun semua adegan dari sudut itu.
- Judul dan narasi menyebut benda, tempat, pelaku, atau kejadian nyata dari topik. Kalimat yang tetap masuk akal untuk topik lain harus ditulis ulang.
- Hindari judul templat seperti "Mengenal X", "Peran X", "Mitos atau fakta?", dan pembuka seperti "Tahukah kamu" atau "Mari kita cari tahu".
- Setiap adegan membawa informasi baru; jangan mengulang adegan sebelumnya dengan kata lain.
- Ikon menggambarkan benda yang spesifik, dan tidak dipakai berulang.`;
const aturanFilm = durasi => `- Ini adegan film, bukan penjelasan. Penonton memahami prosesnya karena melihat tokoh mengalaminya.
- Pilih satu tokoh yang benar-benar menjalani proses itu dari awal sampai akhir, misalnya setetes air, sebutir biji kopi, atau sepucuk surat. Ikuti tokoh itu saja.
- Narasi memakai kala kini dan menceritakan kejadian: siapa, di mana, apa yang menimpanya, apa yang ia lakukan. Contoh nada: "Setetes air terbangun di permukaan laut." lalu "Panas matahari menariknya ke udara."
- Dilarang memakai kalimat penjelas: "proses ini adalah", "tahap pertama", "langkah berikutnya", "disebut", "karena itu", "tahukah kamu", "kita akan". Pengecualian hanya kalimat terakhir film, yang boleh menyebut nama prosesnya.
- Setiap adegan adalah akibat dari adegan sebelumnya. Ketegangan naik sampai adegan${jenisAdegan('proses', durasi).indexOf('puncak') + 1}, lalu mereda.
- Tahapnya harus benar dan berurutan sesuai kenyataan. Tokoh boleh diberi perasaan, tetapi jangan mengarang kejadian.
- Ikon tokoh sama di setiap adegan, dan hanya berganti saat wujudnya memang berubah. Ikon lain adalah benda nyata yang ada di lokasi itu.
- Lokasi, cahaya, dan cuaca mengikuti perjalanan tokoh dan berganti di sepanjang film; jangan sama terus. Judul film seperti judul film sungguhan.`;
const ATURAN_DUEL = `- Ini duel dua pihak, bukan daftar fakta. Pihak A dan B ditetapkan di adegan1 dan menjadi tokoh yang sama sampai akhir. Bila topik tidak menyebut dua hal, pilih dua yang paling sering tertukar.
- Di setiap ronde, ujian, dan putusan: narasi1 hanya tentang A, narasi2 hanya tentang B. Sebut nama pihaknya di kalimat itu.
- Satu ronde mengadu satu aspek dengan ukuran yang sama untuk keduanya. Jangan mengadu moncong A dengan warna B.
- Tiap ronde membawa aspek yang belum pernah dibahas, makin lama makin mengejutkan. Contoh nada: "Buaya menyelam dengan moncong seramping anak panah." lalu "Aligator membalas dengan moncong selebar sekop."
- Tidak ada pemenang mutlak. Di akhir, penonton bisa membedakan keduanya sendiri.
- Dilarang memakai kalimat pembuka kosong: "tahukah kamu", "mari kita", "berikut perbedaannya", "keduanya memiliki ciri masing-masing".
- Ikon A dan B adalah emoji yang paling dekat dengan bendanya, bukan lambang. Bila sejenis, keduanya boleh memakai emoji yang sama. Ikon rinci adalah bagian tubuh atau bukti nyata dari aspek itu, dan juga boleh sama.
- Tempat, cahaya, dan cuaca berganti mengikuti aspek yang diadu.`;
const sistem = (film, durasi = 60) => `Anda menulis ${film === 'duel' ? 'skenario duel pendek' : film ? 'skenario film pendek' : 'naskah video edukasi pendek'} berbahasa Indonesia untuk mesin video otomatis.
Mesin mengatur ${film ? 'kamera, gerak pemain,' : 'tata letak, animasi,'} dan durasi. Anda memilih dari daftar yang diberikan dan mengisi kolomnya.

Aturan isi:
- Fakta harus benar dan lazim diterima. Jika ragu, pilih pernyataan yang lebih umum dan pasti benar.
- Jangan menulis statistik, tahun, atau kutipan yang tidak Anda yakini.${film ? '' : `
- Nilai pada grafik batang hanya perbandingan relatif, tetapi urutannya harus benar.`}

${film === 'duel' ? 'Cara mengadu' : film ? 'Cara bercerita' : 'Supaya tidak generik'}:
${film === 'duel' ? ATURAN_DUEL : film ? aturanFilm(durasi) : KHAS}

Aturan bahasa:
- Bahasa Indonesia baku yang ringan, ${film === 'duel' ? 'dibacakan seorang komentator yang hangat dan bersemangat, tetapi tidak berteriak' : film ? 'dibacakan seorang narator film yang tenang dan dekat dengan tokohnya' : 'nada tenang dan bersahabat, menyapa penonton sebagai "kita"'}.
- Setiap narasi satu kalimat utuh, ${BATAS.kataKalimatMin} sampai ${BATAS.kataKalimatMaks} kata, diakhiri titik atau tanda tanya.
- Seluruh narasi berjumlah ${batasTotal(jumlahAdegan(durasi)).join(' sampai ')} kata.
- Narasi dibacakan mesin suara: tulis satuan dan singkatan secara lengkap, tanpa simbol atau emoji.
- Teks layar tidak memakai titik di akhir, tidak memakai markdown, dan tidak melebihi batas karakter.
- Kolom ikon berisi tepat satu emoji umum, tanpa teks.

Jawab hanya dengan satu objek JSON yang memuat semua kolom yang diminta.`;

const daftarKesan = d => Object.entries(d).map(([k, v]) => `${k} (${v.kesan})`).join('; ');
const SUASANA = () => `Pilihan untuk kolom di setiap adegan:
${Object.entries({ tempat: LATAR, cahaya: CAHAYA, cuaca: CUACA }).map(([k, d]) => `  ${k}: ${daftarKesan(d)}`).join('\n')}
`;
const GAYA = film => `tema: warna yang cocok dengan topik, salah satu dari: ${daftarKesan(TEMA)}${film ? `

${SUASANA()}` : `
latar: pemandangan yang cocok dengan topik, salah satu dari: ${daftarKesan(LATAR)}`}`;
const kolomAdegan = j => Object.entries(JENIS[j].kolom).map(([k, d]) =>
  `    ${k}: ${d.jenis === 'ikon' ? 'satu emoji, ' + d.ket : d.jenis === 'teks' ? `${d.ket} (maks ${d.maks} karakter)` : d.jenis === 'pilih' ? d.pendek ? d.ket : `${d.ket}, dari daftar di atas` : d.ket}`).join('\n');
const daftarAdegan = daftar => daftar.map(([j, peran], i) => `  adegan${i + 1} [${JENIS[j].nama}]: ${peran}\n${kolomAdegan(j)}`).join('\n');
const adeganSaatIni = naskah => naskah.adegan.map((a, i) => `adegan${i + 1} [${JENIS[a.jenis].nama}]: ${JSON.stringify({ ...a, jenis: undefined })}`).join('\n');
function kepala({ topik, penonton, revisi }) {
  const awal = `Topik: ${topik}\nPenonton: ${penonton}`;
  const komentar = revisi?.komentar.trim();
  if (!komentar) return awal;
  const { naskah } = revisi;
  return `${awal}

Naskah saat ini (tema ${naskah.gaya.tema}, latar ${naskah.gaya.latar}):
${adeganSaatIni(naskah)}

Komentar revisi dari pengguna:
${komentar}

Revisi naskah sesuai komentar tersebut. Pertahankan bagian lain selama masih sesuai dengan topik, penonton, jumlah adegan, dan format yang diminta di bawah.`;
}
// Urutan daftar diacak karena model cenderung memilih yang disebut lebih dulu.
const aturanPilih = (durasi, hindari = []) => `Pilih ${tengah(durasi)} jenis berbeda untuk adegan2 sampai adegan${tengah(durasi) + 1}, dalam urutan yang membuat cerita topik ini mengalir. Ambil yang benar-benar cocok, jangan sekadar lengkap.${
  hindari.length ? `\nVideo sebelumnya memakai pilihan berikut. Buat susunan, tema, dan latar yang jelas berbeda selama tetap cocok:\n${hindari.map(h => '- ' + h).join('\n')}` : ''}`;

/** Tahap pertama kerangka otomatis: AI memilih sudut cerita, tampilan, dan jenis adegan. */
export function buatRencana({ hindari, durasi, ...topik }) {
  const slot = Array.from({ length: tengah(durasi) }, (_, i) => 'adegan' + (i + 2));
  return {
    sistem: sistem(false, durasi),
    pengguna: `${kepala(topik)}\n\nRencanakan videonya dulu, belum menulis naskah. adegan1 selalu pembuka dan adegan${slot.length + 2} selalu penutup.
${aturanPilih(durasi, hindari)}

Jenis adegan:\n${kocok(PILIHAN).map(j => `- ${j}: ${PERAN[j]}`).join('\n')}

Kolom yang harus diisi:\nsudut: sudut cerita yang khas untuk topik ini, satu kalimat\n${GAYA()}\n${slot.join(', ')}: nama jenis adegan`,
    skema: obj({ sudut: { type: 'string' }, tema: pilihan(TEMA), latar: pilihan(LATAR), ...Object.fromEntries(slot.map(k => [k, { type: 'string', enum: PILIHAN }])) }),
  };
}

const kenali = (daftar, v) => Object.keys(daftar).find(k => kunci(k) === kunci(String(v ?? '')) || daftar[k].nama && kunci(daftar[k].nama) === kunci(String(v ?? '')));
/** Pilihan yang salah atau berulang diganti jenis lain, jadi rencana selalu bisa dipakai. */
export function bacaRencana(jawaban, durasi) {
  let r = {};
  try { r = ambilJSON(jawaban); } catch {}
  const pilih = Array.from({ length: tengah(durasi) }, (_, i) => kenali(JENIS, r['adegan' + (i + 2)])).map((j, i, a) => PILIHAN.includes(j) && a.indexOf(j) === i ? j : null);
  const sisa = kocok(PILIHAN.filter(j => !pilih.includes(j)));
  return { jenis: ['pembuka', ...pilih.map(j => j ?? sisa.pop()), 'penutup'], tema: kenali(TEMA, r.tema), latar: kenali(LATAR, r.latar), sudut: bersih(r.sudut) };
}

/** Dengan `jenis`: tahap kedua setelah rencana. Otomatis tanpa `jenis`: satu perintah lengkap untuk disalin ke chat AI. */
export function buatPerintah({ kerangka, hindari, durasi, ...topik }, jenis) {
  if (jenis) {
    // Naskah lama sudah dikirim bersama permintaan rencana dalam percakapan yang sama.
    const komentar = topik.revisi?.komentar.trim();
    const revisi = komentar ? `\nTerapkan komentar revisi ini pada naskah sebelumnya:\n${komentar}` : '';
    return { sistem: sistem(false, durasi), pengguna: `Sekarang tulis naskahnya menurut sudut cerita itu.${revisi}\n\nKolom yang harus diisi:\n${daftarAdegan(susunan(kerangka, durasi, jenis))}` };
  }
  const { film } = KERANGKA[kerangka];
  const isi = kerangka !== 'otomatis' ? `Kolom yang harus diisi:\n${GAYA(film)}\n${daftarAdegan(susunan(kerangka, durasi))}`
    : `${aturanPilih(durasi, hindari)}

Bentuk jawaban: {"tema": ..., "latar": ..., "adegan1": {"jenis": "pembuka", ...}, ..., "adegan${jumlahAdegan(durasi)}": {"jenis": "penutup", ...}}
${GAYA()}
Setiap adegan berisi "jenis" dan semua kolom milik jenis itu:
${['pembuka', ...kocok(PILIHAN), 'penutup'].map(j => `  ${j}: ${PERAN[j]}\n${kolomAdegan(j)}`).join('\n')}`;
  return { sistem: sistem(film, durasi), pengguna: `${kepala(topik)}\n\n${isi}` };
}

/** Menulis ulang satu adegan (`i` dari 0) menurut catatan pengguna; adegan lain hanya jadi konteks. */
export function buatPerintahAdegan({ topik, penonton }, naskah, i, catatan) {
  const { jenis, ...isi } = naskah.adegan[i], { film } = JENIS[jenis], durasi = durasiNaskah(naskah), [jenisAsal, peranAsal] = susunan(naskah.kerangka, durasi)[i];
  const lain = naskah.adegan.reduce((n, a, x) => x === i ? n : n + jumlahKata(a.narasi1) + jumlahKata(a.narasi2), 0);
  const [sedikit, banyak] = batasTotal(naskah.adegan.length), min = Math.max(BATAS.kataKalimatMin * 2, sedikit - lain), maks = Math.min(BATAS.kataKalimatMaks * 2, banyak - lain);
  return {
    sistem: sistem(film, durasi), skema: skemaAdegan(jenis),
    pengguna: `${kepala({ topik, penonton })}

Naskah lengkap saat ini:
${adeganSaatIni(naskah)}

Tulis ulang hanya adegan${i + 1}. Adegan lain tetap, jadi hasilnya harus menyambung dengan adegan sebelum dan sesudahnya, dan tidak mengulang isinya.
${catatan ? `Permintaan pengguna untuk adegan ini, utamakan di atas saran gaya lain:\n${catatan}\nBagian yang tidak disinggung permintaan itu boleh dipertahankan.` : 'Pengguna ingin versi lain: ambil gagasan, kalimat, dan ikon yang jelas berbeda dari yang sekarang.'}${
  min <= maks ? `\nJumlah kata narasi1 dan narasi2 bersama-sama ${min} sampai ${maks} kata.` : ''}

${film ? SUASANA() + '\n' : ''}Jawab dengan satu objek JSON yang hanya berisi kolom adegan${i + 1} berikut:
  [${JENIS[jenis].nama}]: ${jenisAsal === jenis ? peranAsal : PERAN[jenis]}\n${kolomAdegan(jenis)}`,
  };
}
/** Pasang jawaban AI untuk satu adegan ke naskah, lalu periksa; hanya masalah adegan itu yang dikembalikan. */
export function gantiAdegan(naskah, i, jawaban, paksa = false) {
  const j = ambilJSON(jawaban), isi = 'narasi1' in j ? j : Object.values(j).find(v => v && typeof v === 'object') ?? j;
  const hasil = rapikan({ ...naskah, adegan: naskah.adegan.map((a, x) => x === i ? { ...isi, jenis: a.jenis } : a) }, naskah.kerangka, { paksa });
  const miliknya = m => m.startsWith(`adegan${i + 1}.`);
  return { adegan: hasil.naskah.adegan[i], masalah: hasil.masalah.filter(miliknya), fatal: hasil.fatal.filter(miliknya) };
}

export function ambilJSON(jawaban) {
  if (jawaban && typeof jawaban === 'object') return jawaban;
  const s = String(jawaban || '').replace(/<think>[\s\S]*?<\/think>/gi, '');
  const a = s.indexOf('{'), b = s.lastIndexOf('}');
  if (a < 0 || b <= a) throw new Error('Jawaban AI tidak berisi JSON.');
  const isi = s.slice(a, b + 1);
  try { return JSON.parse(isi); } catch {}
  try { return JSON.parse(isi.replace(/,\s*([}\]])/g, '$1')); } catch { throw new Error('JSON dari AI rusak atau terpotong.'); }
}

const EMOJI = /\p{Extended_Pictographic}|\p{Regional_Indicator}|\u20e3/u;
const pilihEmoji = v => {
  for (const { segment } of new Intl.Segmenter('id', { granularity: 'grapheme' }).segment(String(v ?? ''))) if (EMOJI.test(segment)) return segment;
  return null;
};
const bersih = v => String(v ?? '').replace(/[*_`#]+/g, '').replace(/[\p{Extended_Pictographic}\ufe0f\u200d]/gu, '').replace(/\s+/g, ' ').trim();
const potong = (s, n) => { if (s.length <= n) return s; const p = s.slice(0, n + 1), i = p.lastIndexOf(' '); return (i > n * .5 ? p.slice(0, i) : s.slice(0, n)).replace(/[\s,;:-]+$/, ''); };
const kunci = s => s.toLowerCase().replace(/[^a-z0-9]/g, '');

// Ubah jawaban apa pun menjadi naskah dengan bentuk yang persis sama.
// masalah = perlu diperbaiki AI; fatal = kolom wajib kosong.
// `durasi` menentukan jumlah adegan jawaban baru; naskah tersimpan memakai jumlahnya sendiri.
// `rencana` = hasil `bacaRencana`; tanpa itu jenis adegan otomatis dibaca dari jawabannya.
export function rapikan(mentah, kerangka, { paksa = false, rencana, durasi } = {}) {
  const masalah = [], fatal = [], gaya = { ...rencana };
  let akar = mentah;
  const punya = o => o && typeof o === 'object' && (Array.isArray(o) || Object.keys(o).some(k => /^(adegan|scene)?_?\s?\d+$/i.test(k)));
  for (let n = 0; n < 4 && akar && typeof akar === 'object'; n++) {
    for (const o of [akar, akar.gaya]) if (o && !Array.isArray(o)) { gaya.tema ??= kenali(TEMA, o.tema); gaya.latar ??= kenali(LATAR, o.latar); gaya.acak ??= Number(o.acak) || undefined; }
    if (punya(akar)) break;
    akar = Array.isArray(akar.adegan) ? akar.adegan : Object.values(akar).find(v => v && typeof v === 'object');
  }
  // Naskah tersimpan mempertahankan jenis adegannya walaupun susunan kerangka berubah di versi baru.
  const simpanan = mentah?.kerangka === kerangka && Array.isArray(mentah.adegan) && DURASI.includes(durasiNaskah(mentah)) && mentah.adegan.every(a => Object.hasOwn(JENIS, a?.jenis));
  const jenis = rencana?.jenis ?? (simpanan ? mentah.adegan.map(a => a.jenis) : jenisAdegan(kerangka, durasi));
  const daftar = Array.isArray(akar) ? akar : jenis.map((_, i) => Object.entries(akar || {}).find(([k]) => Number(k.replace(/\D/g, '')) === i + 1)?.[1]);
  const asli = jenis.map((_, i) => {
    const asal = {};
    for (const [k, v] of Object.entries(daftar[i] || {})) {
      if (v && typeof v === 'object' && !Array.isArray(v)) for (const [k2, v2] of Object.entries(v)) asal[kunci(k2)] ??= v2;
      else asal[kunci(k)] = v;
    }
    if (Array.isArray(asal.narasi)) asal.narasi.forEach((v, n) => { asal['narasi' + (n + 1)] ??= v; });
    return asal;
  });
  if (kerangka === 'otomatis' && !rencana) asli.slice(1, -1).forEach((asal, n) => {
    const j = kenali(JENIS, asal.jenis);
    if (PILIHAN.includes(j)) jenis[n + 1] = j;
    else if (Object.keys(asal).length) masalah.push(`adegan${n + 2}.jenis harus salah satu dari ${PILIHAN.join(', ')}`);
  });
  let kata = 0;
  const adegan = jenis.map((j, i) => {
    const asal = asli[i], hasil = { jenis: j }, di = `adegan${i + 1}`;
    for (const [k, d] of Object.entries(JENIS[j].kolom)) {
      const v = asal[kunci(k)];
      if (d.jenis === 'ikon') {
        hasil[k] = pilihEmoji(v) || d.bawaan;
        if (!pilihEmoji(v)) masalah.push(`${di}.${k} harus berisi satu emoji`);
      } else if (d.jenis === 'pilih') {
        const nilai = kenali(d.daftar, v);
        hasil[k] = nilai ?? d.bawaan;
        if (!nilai) masalah.push(`${di}.${k} harus salah satu dari ${Object.keys(d.daftar).join(', ')}`);
      } else if (d.jenis === 'angka') {
        const n = v === '' || v == null ? NaN : Number(String(v).replace(',', '.').replace(/[^\d.-]/g, '') || NaN);
        if (!Number.isFinite(n)) fatal.push(`${di}.${k} harus berupa angka`);
        hasil[k] = Number.isFinite(n) ? j === 'batang' ? Math.max(0, n) : Math.max(d.min, Math.min(d.maks, Math.round(n))) : d.min;
      } else {
        let s = bersih(v);
        if (!s) fatal.push(`${di}.${k} masih kosong`);
        if (d.jenis === 'narasi') {
          if (s && !/[.!?]$/.test(s)) s = s.replace(/[,;:]$/, '') + '.';
          const n = jumlahKata(s); kata += n;
          if (s && (n < BATAS.kataKalimatMin || n > BATAS.kataKalimatMaks)) masalah.push(`${di}.${k} berisi ${n} kata, harus ${BATAS.kataKalimatMin}-${BATAS.kataKalimatMaks} kata`);
        } else {
          s = s.replace(k === 'judul1' ? /[.;:]+$/ : /[.;:,]+$/, '');
          if (s.length > d.maks) { masalah.push(`${di}.${k} berisi ${s.length} karakter, maksimal ${d.maks}`); if (paksa) s = potong(s, d.maks); }
        }
        hasil[k] = s;
      }
    }
    if (j === 'batang') {                       // skala dan urutan selalu sama
      const b = [1, 2, 3].map(n => ({ l: hasil['label' + n], v: hasil['nilai' + n] })).sort((x, y) => y.v - x.v), m = b[0].v || 1;
      b.forEach((x, n) => { hasil['label' + (n + 1)] = x.l; hasil['nilai' + (n + 1)] = Math.round(x.v / m * 100); });
    }
    return hasil;
  });
  const [sedikit, banyak] = batasTotal(jenis.length);
  if (!fatal.length && (kata < sedikit || kata > banyak)) masalah.push(`total narasi ${kata} kata, harus ${sedikit}-${banyak} kata`);
  // AI yang tidak memilih tetap mendapat tampilan yang berbeda per naskah, bukan selalu yang pertama.
  const benih = adegan.map(a => a.narasi1).join(''), bawaan = d => Object.keys(d)[benih ? acakDari(benih) % Object.keys(d).length : 0];
  return { naskah: { kerangka, adegan, gaya: { tema: gaya.tema ?? bawaan(TEMA), latar: gaya.latar ?? bawaan(LATAR), acak: gaya.acak ?? 0 } }, masalah, fatal, kata };
}

export const CONTOH = { topik: 'Kenapa langit biru, tapi senja merah?', kerangka: 'penjelasan', isi: {
  adegan1: { judul1: 'Kenapa langit biru,', judul2: 'tapi senja merah?', ikon: '🌅', narasi1: 'Kenapa langit siang biru, tapi senja berwarna merah?', narasi2: 'Padahal, matahari yang kita lihat tetap sama.' },
  adegan2: { judul: 'Cahaya putih itu campuran', ikon: '🌈', label1: 'merah', label2: 'hijau', label3: 'biru', narasi1: 'Cahaya matahari tampak putih di mata kita.', narasi2: 'Sebenarnya, itu campuran semua warna pelangi.' },
  adegan3: { judul: 'Perjalanan cahaya', ikon1: '☀️', label1: 'Matahari', ikon2: '🌍', label2: 'Atmosfer', ikon3: '👁️', label3: 'Mata kita', narasi1: 'Cahaya itu menempuh perjalanan melewati atmosfer.', narasi2: 'Di sana, cahaya bertemu banyak molekul udara.' },
  adegan4: { judul: 'Kenapa biru menyebar', ikon1: '🌊', langkah1: 'Gelombang biru lebih pendek', ikon2: '💨', langkah2: 'Udara mudah menghamburkannya', ikon3: '👀', langkah3: 'Biru datang dari segala arah', narasi1: 'Gelombang cahaya biru lebih pendek daripada merah.', narasi2: 'Karena itu, udara lebih mudah menghamburkan biru.' },
  adegan5: { judul: 'Siang dan senja', ikonA: '🏙️', namaA: 'Siang', ciriA: 'Jalur cahaya di udara pendek', ikonB: '🌇', namaB: 'Senja', ciriB: 'Jalur cahaya di udara panjang', narasi1: 'Saat siang, jalur cahaya di udara cukup pendek.', narasi2: 'Saat senja, jalurnya menjadi jauh lebih panjang.' },
  adegan6: { judul: 'Mudahnya terhambur', label1: 'Cahaya biru', nilai1: 100, label2: 'Cahaya hijau', nilai2: 52, label3: 'Cahaya merah', nilai3: 23, narasi1: 'Biru terhambur sekitar empat kali lebih kuat daripada merah.', narasi2: 'Maka saat senja, sebagian besar biru sudah hilang.' },
  adegan7: { judul: 'Mitos atau fakta?', mitos: 'Langit biru karena memantulkan warna laut', fakta: 'Langit biru karena cahaya dihamburkan udara', narasi1: 'Langit biru bukan pantulan dari warna laut.', narasi2: 'Warna itu muncul karena udara menghamburkan cahaya.' },
  adegan8: { istilah: 'Hamburan Rayleigh', ringkas: 'Satu proses, dua warna langit', ikon: '🌤️', narasi1: 'Jadi, biru dan merah berasal dari proses yang sama.', narasi2: 'Para ilmuwan menyebutnya hamburan Rayleigh.' },
} };

export const CONTOH_FILM = { topik: 'Bagaimana hujan terbentuk?', kerangka: 'proses', isi: { tema: 'samudra',
  adegan1: { judul: 'Tetes yang Ingin Pulang', ikon: '💧', tempat: 'laut', cahaya: 'pagi', cuaca: 'cerah', narasi1: 'Fajar menyentuh laut yang masih tidur.', narasi2: 'Di antara jutaan ombak, setetes air terbangun.' },
  adegan2: { ikon: '💧', ikon1: '🐠', ikon2: '🪸', lokasi: 'Laut Banda, pukul enam pagi', tempat: 'air', cahaya: 'pagi', cuaca: 'gelembung', narasi1: 'Ia hanyut bersama ikan dan karang.', narasi2: 'Sejauh ini, laut adalah seluruh dunianya.' },
  adegan3: { ikon: '💧', ikon1: '☀️', lokasi: 'Permukaan laut, tengah hari', tempat: 'laut', cahaya: 'siang', cuaca: 'kilau', narasi1: 'Lalu matahari naik, dan permukaan laut memanas.', narasi2: 'Panas itu mengangkatnya, ringan seperti napas.' },
  adegan4: { ikon: '💨', ikon1: '🕊️', ikon2: '⛰️', lokasi: 'Dua kilometer di atas laut', tempat: 'awan', cahaya: 'siang', cuaca: 'cerah', narasi1: 'Kini ia uap, melesat melewati burung camar.', narasi2: 'Angin membawanya jauh ke arah pegunungan.' },
  adegan5: { ikon: '💨', ikon1: '🌪️', lokasi: 'Lereng gunung, menjelang malam', tempat: 'awan', cahaya: 'malam', cuaca: 'kabut', narasi1: 'Di atas lereng, udara dingin mengepungnya.', narasi2: 'Ia menggigil dan berpegangan pada sebutir debu.' },
  adegan6: { ikon: '☁️', ikon1: '🌧️', lokasi: 'Di dalam awan', tempat: 'awan', cahaya: 'malam', cuaca: 'kabut', narasi1: 'Ribuan tetes merapat, awan makin berat dan gelap.', narasi2: 'Lalu awan itu melepaskan semuanya sekaligus.' },
  adegan7: { ikon: '💧', ikon1: '🌾', ikon2: '🏡', ikon3: '🐸', lokasi: 'Desa di kaki gunung', tempat: 'bukit', cahaya: 'senja', cuaca: 'hujan', narasi1: 'Ia jatuh di sawah yang lama menunggu.', narasi2: 'Padi menunduk, dan katak mulai bernyanyi.' },
  adegan8: { ikon: '💧', istilah: 'Siklus air', ringkas: 'Setiap hujan pernah menjadi laut', tempat: 'laut', cahaya: 'senja', cuaca: 'cerah', narasi1: 'Sungai mengantarnya kembali ke laut yang sama.', narasi2: 'Kepulangan tanpa akhir itu bernama siklus air.' },
} };
