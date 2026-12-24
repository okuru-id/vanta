import type { Naskah } from "./skema.js";
/** Gaya Canvas menyimpan SVG; gaya Three.js menyimpan teks model (`model.js`), satu teks per latar. */
export interface Gambar { benda: Record<string, string>; latar: Record<number, string | { jauh: string; dekat: string }> }
export interface PerintahGambar { sistem: string; pengguna: string; skema: { required: string[] }; benda: Record<string, string> }
export const LEBAR: number;
export const TINGGI: number;
export function gambarKosong(): Gambar;
export function kurang(naskah: Naskah, gambar: Gambar, i: number): { latar: boolean; benda: string[] };
export function adeganKurang(naskah: Naskah, gambar: Gambar): number[];
export function lepasGambar(naskah: Naskah, gambar: Gambar, i: number): Gambar;
export function buatPerintahGambar(topik: string, naskah: Naskah, gambar: Gambar, i: number, catatan?: string): PerintahGambar;
export function svg(isi: string, latar?: boolean, mutu?: number): string;
export function bacaGambar(jawaban: unknown, perintah: PerintahGambar): { sah: Record<string, string>; masalah: string[]; fatal: string[] };
export function pasangGambar(gambar: Gambar, i: number, perintah: PerintahGambar, sah: Record<string, string>): Gambar;
