// Gerak karakter. Watak dipilih dari emojinya, lalu posenya dihitung murni dari waktu,
// jadi pratinjau dan render selalu sama. Jarak dalam satuan ukuran gambar.
const TAU = Math.PI * 2;

// Urutan penting: yang disebut lebih dulu menang atas rentang umum di `rentang`.
const DAFTAR = {
  terbang: '🐦🕊🦅🦆🦢🦉🦇🦜🦋🐝🪰🦟🐞🐉🚀✈🛩🚁🛸🛰🪁🎈👻🧚🪶',
  renang: '🐟🐠🐡🦈🐬🐳🐋🐙🦑🪼🦐🦭🧜⛵🚤🛶🚢🛥🏊',
  lompat: '🐸🐇🐰🦘🐒🐵🐿🦗⚽🏀🏐🎾🏈',
  tumbuh: '🌱🌲🌳🌴🌵🌾🌿☘🍀🍁🍂🍃🌷🌸🌹🌺🌻🌼🌽🪴🪻🪷🪸🍄💐🎋🎍🎄🚩🏁🏳',
  putar: '☀🌞⚙🌀🎡☸🛞❄💫',
  nyala: '🔥🕯🧨💥⚡🎇🎆☄',
  denyut: '❤🧡💛💚💙💜🤎🖤🤍💓💔💗💖🫀🫁🧠🦠💡⭐🌟✨⚠❗❓🚨🆘💣',
  getar: '⏰🔔📱☎📞📣📢🥁🎸🎵🎶📷🎺🔊🌋🌪⏱',
  cair: '💧💦🌊🌧🩸🧪🫧🥤☕🍵🫗🍶',
  jalan: '🦀🦞🐢🐾👣🕷🦂🐌🐧',
  kendaraan: '🏍🏎🛴🛵🛺🚲🛻',
};
const PETA = new Map(Object.entries(DAFTAR).flatMap(([watak, isi]) => [...isi].map(e => [e, watak])));
const rentang = c => (c >= 0x1F400 && c <= 0x1F43D) || (c >= 0x1F980 && c <= 0x1F9AE) || c === 0x1FACE || c === 0x1FACF || c === 0x1FABF ? 'jalan'
  : c >= 0x1F682 && c <= 0x1F69C ? 'kendaraan'
  : (c >= 0x1F466 && c <= 0x1F478) || (c >= 0x1F481 && c <= 0x1F487) || (c >= 0x1F575 && c <= 0x1F57A) || (c >= 0x1F600 && c <= 0x1F64F) || (c >= 0x1F910 && c <= 0x1F93E) || (c >= 0x1F970 && c <= 0x1F97A) || (c >= 0x1F9B8 && c <= 0x1F9B9) || (c >= 0x1F9CD && c <= 0x1F9DF) || c === 0x1F385 ? 'orang'
  : 'benda';
export const watakDari = emoji => { const [awal = ''] = String(emoji); return PETA.get(awal) || rentang(awal.codePointAt(0) || 0); };

const jepit = x => Math.max(0, Math.min(1, x));
export const halus = x => { const j = jepit(x); return j * j * (3 - 2 * j); };
const sin = Math.sin;

/** Muncul dengan lentingan kecil: 0 -> 1,1 -> 1. */
export const lenting = p => p >= 1 ? 1 : p <= 0 ? 0 : 1 - Math.exp(-6 * p) * Math.cos(p * 9) * (1 - p * p);

// x, y = geser; r = putar; sy = tinggi (lebar menyesuaikan supaya isinya terasa tetap);
// miring = condong dari kaki; hadap = arah, -1 berarti berbalik; langkah = kuat gerak kaki.
const POSE = {
  jalan(t, luas) {
    // Jalan, berhenti sebentar, berbalik, lalu kembali. Gambar kecil hanya melangkah di tempat.
    const c = t % 6, jauh = c < 2 ? halus(c / 2) : c < 3 ? 1 : c < 5 ? 1 - halus((c - 3) / 2) : 0;
    const kuat = c < 2 ? sin(c / 2 * Math.PI) : c >= 3 && c < 5 ? sin((c - 3) / 2 * Math.PI) : 0, w = t * 9;
    const balik = c < 2.6 ? 1 : c < 2.9 ? Math.cos((c - 2.6) / .3 * Math.PI) : c < 5.6 ? -1 : c < 5.9 ? -Math.cos((c - 5.6) / .3 * Math.PI) : 1;
    return { x: luas * (.14 - jauh * .28), hadap: luas ? balik : 1, ...langkah(w, luas ? kuat : .5), };
  },
  lompat(t) {
    const c = t % 1.7 / 1.7;
    if (c < .2) return { sy: 1 - .16 * sin(c / .2 * Math.PI) };
    if (c < .6) { const z = (c - .2) / .4; return { y: -z * (1 - z) * 1.15, sy: 1 + .1 * sin(z * TAU) ** 2, r: -.1 * sin(z * TAU) }; }
    return c < .75 ? { sy: 1 - .14 * sin((c - .6) / .15 * Math.PI) } : { sy: 1 + .012 * sin(t * 6) };
  },
  terbang: (t, luas) => ({ x: sin(t * 1.1) * .13 * luas, y: sin(t * 2.2) * .07 - .03, r: Math.cos(t * 1.1) * -.12, sy: 1 + sin(t * 15) * .045 }),
  renang: (t, luas) => ({ x: sin(t * .9) * .12 * luas, y: sin(t * 1.8) * .05, r: Math.cos(t * 1.8) * .1, miring: sin(t * 5) * .07 }),
  kendaraan: t => ({ y: -Math.abs(sin(t * 13)) * .012, x: sin(t * 1.4) * .04, r: Math.cos(t * 1.4) * .03, sy: 1 + sin(t * 26) * .012 }),
  tumbuh: t => ({ miring: sin(t * 1.5) * .11 + sin(t * 3.7) * .035, sy: 1 + sin(t * 1.5 + 1) * .02 }),
  putar: t => ({ r: t * .55, sy: 1 + sin(t * 2.4) * .02 }),
  nyala: t => ({ sy: 1 + sin(t * 11) * .045 + sin(t * 17.3) * .03, miring: sin(t * 7.1) * .06 }),
  denyut(t) { const c = t % 1.15; return { besar: 1 + .12 * detak(c) + .08 * detak(c - .27) }; },
  getar(t) { const c = t % 1.9; return c < .75 ? { r: sin(c * 46) * .13 * (1 - c / .75), y: -.03 * sin(c / .75 * Math.PI) } : { sy: 1 + sin(t * 3) * .012 }; },
  cair: t => ({ y: sin(t * 1.9) * .03, sy: 1 + sin(t * 3.8) * .045, miring: sin(t * 1.9) * .06 }),
  orang: t => ({ r: sin(t * 1.25) * .05, y: -Math.abs(sin(t * 1.25)) * .012, sy: 1 + sin(t * 2.6) * .015 }),
  benda(t) { const c = t % 3.2, z = c > 2.4 && c < 2.95 ? (c - 2.4) / .55 : 0; return { y: sin(t * 1.8) * .02 - z * (1 - z) * .5, r: sin(t * 1.4) * .05 + sin(z * TAU) * .09 }; },
};
const detak = c => c <= 0 ? 0 : jepit(c / .1) * Math.exp(-Math.max(0, c - .1) * 8);
export function langkah(w, kuat) {
  const naik = Math.abs(sin(w)); return { y: -naik * .055 * kuat, r: sin(w) * .06 * kuat, sy: 1 - (1 - naik) * .05 * kuat, langkah: kuat };
}

/**
 * `luas` 1 = karakter utama yang boleh berpindah, 0 = gambar kecil di dalam kartu.
 * `bicara` 0-1 = narasi sedang berbunyi; `sejak` = detik sejak kalimat dimulai.
 */
export function pose(watak, t, { luas = 1, bicara = 0, sejak = 9 } = {}) {
  const p = { x: 0, y: 0, r: 0, sy: 1, besar: 1, miring: 0, hadap: 1, langkah: 0, ...(POSE[watak] || POSE.benda)(t, luas) }, kuat = luas ? 1 : .6;
  // Terkejut kecil di awal kalimat, lalu makhluk hidup mengangguk mengikuti suara.
  if (sejak < .5) { const z = sejak / .5; p.y -= sin(z * Math.PI) * .07 * kuat; p.sy += (z < .5 ? .05 : -.05) * sin(z * TAU) ** 2 * kuat; }
  if (bicara && ['orang', 'jalan', 'lompat', 'terbang', 'renang'].includes(watak)) { p.sy += sin(t * 12.5) * .02 * bicara; p.r += sin(t * 4.3) * .025 * bicara; }
  if (kuat < 1) { for (const k of ['x', 'y', 'miring']) p[k] *= kuat; if (watak !== 'putar') p.r *= kuat; }
  return p;
}

/** Datang dari sisi kanan untuk yang bisa bergerak; `sisa` 1 = masih di luar layar. */
export function datang(watak, t) {
  if (!['jalan', 'lompat', 'terbang', 'renang', 'kendaraan', 'orang'].includes(watak)) return null;
  const sisa = 1 - halus((t - .1) / 1.7);
  return { sisa, ...(watak === 'jalan' || watak === 'orang' ? langkah(t * 10, jepit(sisa * 6)) : {}) };
}
