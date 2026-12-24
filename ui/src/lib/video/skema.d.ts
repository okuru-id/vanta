export type Kerangka = "otomatis" | "penjelasan" | "proses" | "banding";
export type Tema = "langit" | "hutan" | "senja" | "samudra" | "bara" | "galaksi" | "kertas" | "mint";
export type Latar = "bukit" | "laut" | "rimba" | "gurun" | "kota" | "angkasa" | "sel" | "sirkuit" | "awan" | "air" | "tanah" | "ruang" | "abstrak";
export type Adegan = { jenis: string } & Record<string, string | number>;
/** `acak` memilih tata letak, gaya kartu, dan transisi; 0 = tata letak dasar. */
export interface Gaya { tema: Tema; latar: Latar; acak: number }
export interface Naskah { kerangka: Kerangka; adegan: Adegan[]; gaya: Gaya }
export interface Kolom { jenis: "teks" | "ikon" | "angka" | "narasi" | "pilih"; daftar?: Record<string, { nama: string }>; pendek?: true; maks?: number; min?: number; ket: string; bawaan?: string }
export interface Hasil { naskah: Naskah; masalah: string[]; fatal: string[]; kata: number }
export interface Topik {
  topik: string; kerangka: Kerangka; penonton: string; hindari?: string[]; durasi?: number;
  revisi?: { komentar: string; naskah: Naskah };
}
export interface Rencana { jenis: string[]; tema?: Tema; latar?: Latar; sudut?: string }
export const BATAS: { kataKalimatMin: number; kataKalimatMaks: number; kataTotalMin: number; kataTotalMaks: number };
/** Pilihan panjang video dalam detik. */
export const DURASI: number[];
export function jumlahAdegan(durasi?: number): number;
export function durasiNaskah(naskah: Naskah): number;
export function jenisAdegan(kerangka: Kerangka, durasi?: number): string[];
export const JENIS: Record<string, { nama: string; film?: true | "duel"; kolom: Record<string, Kolom> }>;
export const KERANGKA: Record<Kerangka, { nama: string; ket: string; film?: true | "duel"; adegan: [string, string, number?][] }>;
export const TEMA: Record<Tema, { nama: string; latar: string[]; aksen: string[] }>;
export const LATAR: Record<Latar, { nama: string }>;
export const CAHAYA: Record<string, { nama: string; udara?: string[]; nuansa?: string }>;
export const CUACA: Record<string, { nama: string }>;
export const CONTOH: { topik: string; kerangka: Kerangka; isi: unknown };
export const CONTOH_FILM: { topik: string; kerangka: Kerangka; isi: unknown };
export function kunciIkon(kolom: string, emoji: string, i?: number): string;
export function acakDari(s: unknown): number;
export function jumlahKata(s: unknown): number;
export function buatSkema(kerangka: Kerangka, jenis?: string[], durasi?: number): unknown;
export function buatRencana(o: Topik): { sistem: string; pengguna: string; skema: unknown };
export function bacaRencana(jawaban: unknown, durasi?: number): Rencana;
export function buatPerintah(o: Topik, jenis?: string[]): { sistem: string; pengguna: string };
export function buatPerintahAdegan(o: Pick<Topik, "topik" | "penonton">, naskah: Naskah, i: number, catatan: string): { sistem: string; pengguna: string; skema: unknown };
export function gantiAdegan(naskah: Naskah, i: number, jawaban: unknown, paksa?: boolean): { adegan: Adegan; masalah: string[]; fatal: string[] };
export function ambilJSON(jawaban: unknown): unknown;
export function rapikan(mentah: unknown, kerangka: Kerangka, o?: { paksa?: boolean; rencana?: Rencana; durasi?: number }): Hasil;
