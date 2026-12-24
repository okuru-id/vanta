import type { Gambar, PerintahGambar } from "./gambar.js";
import type { Naskah } from "./skema.js";
export function buatPerintahModel(topik: string, naskah: Naskah, gambar: Gambar, i: number, catatan?: string): PerintahGambar;
export function periksaModel(jawaban: unknown, perintah: PerintahGambar): { sah: Record<string, string>; masalah: string[]; fatal: string[] };
