// Suara narasi: ElevenLabs lebih dulu, Supertonic bila kuotanya habis. Tanpa impor Tauri atau
// alias "@", supaya bisa diuji langsung dengan Node (scripts/check-video.mjs).
import { TARGET, susunWaktu, type Waktu } from "./mesin.js";
import type { Naskah } from "./skema.js";

export type Engine = "elevenlabs" | "supertonic" | "recording";
export const SR = 44100;
/** Sample rate PCM dari `video_speak`. */
export const RATES: Record<Engine, number> = { elevenlabs: 24000, supertonic: SR, recording: SR };
/** Sama dengan QUOTA di video.rs. */
export const QUOTA = "VIDEO_QUOTA";

export type Speak = (engine: Engine, line: string) => Promise<ArrayBuffer>;
export type Convert = (pcm: Int16Array, rate: number, tempo: number) => Promise<ArrayBuffer>;

/** Ejaan ucapan, satu per baris: `Rayleigh = Reili`. Hanya mengubah suara, bukan teks layar. */
export function pronounce(line: string, rules: string) {
  for (const rule of rules.split("\n")) {
    const at = rule.indexOf("=");
    const from = rule.slice(0, at).trim(), to = rule.slice(at + 1).trim();
    if (at < 1 || !from || !to) continue;
    const word = from.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    line = line.replace(new RegExp(`(^|[^\\p{L}\\p{N}])${word}(?=[^\\p{L}\\p{N}]|$)`, "giu"), (_, before) => before + to);
  }
  return line;
}

/**
 * Bila kuota habis di tengah jalan, semua kalimat diulang dengan Supertonic supaya satu video
 * tidak berganti suara. Galat lain (kunci salah, koneksi putus) diteruskan apa adanya.
 */
export async function speakAll(lines: string[], engine: Engine, speak: Speak, report: (done: number, engine: Engine) => void, stop: () => void) {
  const run = async (engine: Engine) => {
    const clips: ArrayBuffer[] = [];
    let next = 0, done = 0, failed = false;
    const worker = async () => {
      while (next < lines.length && !failed) {
        const i = next++;
        stop();
        try { clips[i] = await speak(engine, lines[i]); } catch (e) { failed = true; throw e; }
        report(++done, engine);
      }
    };
    // Paket gratis ElevenLabs membatasi dua permintaan bersamaan.
    await Promise.all(engine === "elevenlabs" ? [worker(), worker()] : [worker()]);
    return { engine, clips };
  };
  try {
    return await run(engine);
  } catch (e) {
    if (engine !== "elevenlabs" || !String(e).includes(QUOTA)) throw e;
    return run("supertonic");
  }
}

const toFloat = (pcm: ArrayBuffer) => Float32Array.from(new Int16Array(pcm, 0, pcm.byteLength >> 1), v => v / 32768);
const toInt = (a: Float32Array) => Int16Array.from(a, v => Math.round(Math.max(-1, Math.min(1, v)) * 32767));

function trim(a: Float32Array, rate: number) {
  let i = 0, j = a.length - 1;
  while (i < j && Math.abs(a[i]) < .01) i++;
  while (j > i && Math.abs(a[j]) < .01) j--;
  return a.slice(Math.max(0, i - Math.floor(rate * .03)), Math.min(a.length, j + Math.floor(rate * .07)));
}
/** Samakan kekerasan tiap kalimat supaya semua mesin suara setara. */
function level(a: Float32Array) {
  let energy = 0, n = 0, peak = 0;
  for (const v of a) {
    const x = Math.abs(v);
    if (x > .01) { energy += v * v; n++; }
    if (x > peak) peak = x;
  }
  const k = Math.min(.1 / Math.sqrt(energy / (n || 1) || 1), .95 / (peak || 1));
  return a.map(v => v * k);
}

// ---------- Rekaman sendiri ----------
const HOP = SR / 100;
type Gap = { from: number; to: number };

/** Bagian bersuara per 10 ms. Ambangnya mengikuti derau ruangan, jadi mikrofon pelan pun terbaca. */
function voicedFrames(pcm: Int16Array, sensitivity = .35) {
  const loud = Array.from({ length: Math.floor(pcm.length / HOP) }, (_, f) => {
    let sum = 0;
    for (let i = f * HOP; i < (f + 1) * HOP; i++) sum += pcm[i] * pcm[i];
    return 10 * Math.log10(sum / HOP + 1);
  });
  const sorted = [...loud].sort((a, b) => a - b), at = (q: number) => sorted[Math.floor(q * (sorted.length - 1))] ?? 0;
  // Rentang 12-55 dB: suara yang rata tidak menghasilkan jeda palsu, dan hening total bukan ucapan.
  const top = at(.95), range = Math.max(12, Math.min(55, top - at(.08))), limit = Math.max(20, top - range * (1 - sensitivity));
  const voiced = loud.map(v => v > limit);
  // Bunyi lebih pendek dari 40 ms (klik mulut, ketukan meja) bukan ucapan.
  for (let i = 0; i < voiced.length;) {
    let j = i;
    while (j < voiced.length && voiced[j] === voiced[i]) j++;
    if (voiced[i] && j - i < 4) voiced.fill(false, i, j);
    i = j;
  }
  return voiced;
}

/**
 * Potong satu rekaman menjadi satu bagian per kalimat. Jeda dipilih dari panjangnya dan dari kecocokan
 * dengan panjang kalimat, jadi jeda di koma tidak dikira batas. `doubt` = kalimat yang perlu diperiksa.
 */
export function cutRecording(pcm: Int16Array, lines: string[]): { cuts: number[]; doubt: number[] } {
  const voiced = voicedFrames(pcm), first = voiced.indexOf(true), last = voiced.lastIndexOf(true), n = lines.length;
  if (first < 0) throw new Error("Tidak ada suara di rekaman ini.");
  const gaps: Gap[] = [], spoken = [0];
  for (const v of voiced) spoken.push(spoken.at(-1)! + Number(v));
  for (let i = first; i <= last;) {
    let j = i;
    while (j <= last && voiced[j] === voiced[i]) j++;
    if (!voiced[i] && j - i >= 8) gaps.push({ from: i, to: j });
    i = j;
  }
  const weight = lines.map(l => l.length + 6), scale = spoken[last + 1] / weight.reduce((a, b) => a + b, 0);
  if (gaps.length < n - 1) {
    // Tanpa jeda yang cukup, bagi menurut panjang kalimat supaya tinggal digeser.
    let sum = 0;
    return { cuts: weight.slice(0, -1).map(w => (first + (sum += w) / weight.reduce((a, b) => a + b, 0) * (last - first)) / 100), doubt: lines.map((_, i) => i) };
  }
  const edges: Gap[] = [{ from: 0, to: first }, ...gaps, { from: last + 1, to: last + 1 }], m = edges.length;
  const ratio = (a: number, b: number, k: number) => (spoken[edges[b].from] - spoken[edges[a].to] + 1) / (weight[k] * scale);
  // best[k][j]: biaya terkecil bila kalimat ke-k berakhir di jeda j.
  const best = Array.from({ length: n + 1 }, () => new Float64Array(m).fill(Infinity)), from = Array.from({ length: n + 1 }, () => new Int32Array(m));
  best[0][0] = 0;
  for (let k = 1; k <= n; k++) for (let j = k; j <= m - 1 - (n - k); j++) {
    const pause = j === m - 1 ? 0 : Math.min(100, edges[j].to - edges[j].from) / 100 * 1.6;
    for (let i = k - 1; i < j; i++) {
      const cost = best[k - 1][i] + Math.log(ratio(i, j, k - 1)) ** 2 * 1.5 - pause;
      if (cost < best[k][j]) { best[k][j] = cost; from[k][j] = i; }
    }
  }
  const picked = [m - 1];
  for (let k = n; k > 0; k--) picked.unshift(from[k][picked[0]]);
  const long = (g: number) => edges[g].to - edges[g].from;
  const doubt = lines.flatMap((_, k) => {
    const a = picked[k], b = picked[k + 1], r = ratio(a, b, k), shortest = Math.min(k ? long(a) : Infinity, k < n - 1 ? long(b) : Infinity);
    let inside = 0;
    for (let g = a + 1; g < b; g++) inside = Math.max(inside, long(g));
    return r < .5 || r > 2 || shortest < 20 || inside > shortest ? [k] : [];
  });
  return { cuts: picked.slice(1, -1).map(g => (edges[g].from + edges[g].to) / 200), doubt };
}

/** Satu klip per kalimat dari batas potongan (detik); hening di tepinya dibuang. */
export function recordingClips(pcm: Int16Array, cuts: number[]) {
  // Lebih peka daripada pencarian jeda, supaya ujung kata yang pelan tidak terpotong.
  const voiced = voicedFrames(pcm, .18), marks = [0, ...cuts.map(c => Math.round(c * 100)), voiced.length];
  const peak = pcm.reduce((max, v) => Math.max(max, Math.abs(v)), 1), gain = Math.min(12, .9 * 32767 / peak), fade = SR / 100;
  return marks.slice(1).map((end, i) => {
    const start = voiced.indexOf(true, marks[i]), stop = voiced.lastIndexOf(true, end - 1);
    if (start < 0 || start >= end || stop < start) return new ArrayBuffer(0);
    // Sedikit ruang di tepi menjaga huruf mati yang pelan; pudar 10 ms mencegah bunyi klik.
    const clip = Int16Array.from(pcm.subarray(Math.max(marks[i], start - 6) * HOP, Math.min(end, stop + 13) * HOP), v => v * gain);
    for (let x = 0; x < fade && x < clip.length; x++) { clip[x] *= x / fade; clip[clip.length - 1 - x] *= x / fade; }
    return clip.buffer as ArrayBuffer;
  });
}

/** Satu tempo untuk semua kalimat agar narasi pas di 60 detik, dalam batas yang masih natural. */
export async function fit(script: Naskah, clips: ArrayBuffer[], rate: number, convert: Convert, slowest = .9) {
  const trimmed = clips.map((clip, i) => {
    const a = trim(toFloat(clip), rate);
    if (a.length < rate * .2) throw new Error(`Suara kosong untuk kalimat ${i + 1}.`);
    return a;
  });
  const spoken = trimmed.reduce((sum, a) => sum + a.length / rate, 0);
  const tempo = Math.max(slowest, Math.min(1.22, spoken / (TARGET - script.adegan.length * .78)));
  const lines: Float32Array[] = [];
  for (const a of trimmed) lines.push(level(toFloat(await convert(toInt(a), rate, tempo))));
  const seconds = script.adegan.map((_, i) => [lines[i * 2].length / SR, lines[i * 2 + 1].length / SR]);
  return { lines, tempo, time: susunWaktu(script, seconds) };
}

/** Narasi dan musik latar (dihitung dari rumus, bebas hak cipta) menjadi WAV mono 16-bit. */
export function mix(time: Waktu, lines: Float32Array[], music: boolean) {
  const n = Math.round(time.total * SR), out = new Float32Array(n), T = time.total, D = T / 8;
  if (music) {
    const chords = [[110, 220, 277.18, 329.63], [92.5, 185, 277.18, 329.63], [146.83, 220, 293.66, 369.99], [82.41, 207.65, 246.94, 329.63]];
    for (let b = 0; b < 8; b++) {
      for (let i = Math.max(0, Math.floor((b * D - 1) * SR)); i < Math.min(n, ((b + 1) * D + 1) * SR); i++) {
        const t = i / SR, u = t - b * D;
        let e = Math.min(1, Math.max(0, u / 1.8 + .5)) * Math.min(1, Math.max(0, (D - u) / 1.8 + .5));
        e = e * e * (3 - 2 * e) * Math.min(1, t / 1.5, (T - t) / 2) * .011;
        if (e <= 0) continue;
        chords[b % 4].forEach((f, k) => {
          out[i] += e * (k ? .3 : .5) * (Math.sin(2 * Math.PI * (f - .4) * t + k) + Math.sin(2 * Math.PI * (f + .4) * t + k));
        });
      }
    }
  }
  time.adegan.flatMap(s => s.kalimat).forEach((k, i) => {
    const a = lines[i], start = Math.round(k.a * SR);
    for (let x = 0; x < a.length && start + x < n; x++) out[start + x] += a[x];
  });
  const wav = new Uint8Array(44 + n * 2), v = new DataView(wav.buffer);
  const tag = (at: number, s: string) => { for (let i = 0; i < 4; i++) wav[at + i] = s.charCodeAt(i); };
  tag(0, "RIFF"); v.setUint32(4, 36 + n * 2, true); tag(8, "WAVE"); tag(12, "fmt "); v.setUint32(16, 16, true);
  v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, SR, true); v.setUint32(28, SR * 2, true);
  v.setUint16(32, 2, true); v.setUint16(34, 16, true); tag(36, "data"); v.setUint32(40, n * 2, true);
  wav.set(new Uint8Array(toInt(out).buffer), 44);
  return wav;
}

export function subtitles(time: Waktu) {
  const stamp = (t: number) => {
    const ms = Math.round(t * 1000), z = (n: number, p = 2) => String(Math.floor(n)).padStart(p, "0");
    return `${z(ms / 3600000)}:${z(ms / 60000 % 60)}:${z(ms / 1000 % 60)},${z(ms % 1000, 3)}`;
  };
  return time.adegan.flatMap(s => s.kalimat).map((k, i) => `${i + 1}\n${stamp(k.a)} --> ${stamp(k.b)}\n${k.teks}\n`).join("\n");
}
