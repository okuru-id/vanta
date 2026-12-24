import type { Naskah } from "./skema.js";
/** Diteruskan apa adanya ke `video_music`; sama dengan struct Musik di musik.rs. */
export interface Musik {
  suasana: string; tempo: number; dasar: string; tangga: string; akor: string; melodiA: string; melodiB: string;
  suara: string; alas: string; bas: string; perkusi: string; kick: string; snare: string; hat: string; energi: string;
}
export function aturanMusik(adegan: number): string;
export function musikBawaan(naskah: Naskah): Musik;
export function rapikanMusik(mentah: unknown, cadangan: Musik): { musik: Musik; masalah: string[] };
export function buatPerintahMusik(topik: string, naskah: Naskah, hindari?: string[]): { sistem: string; pengguna: string; skema: unknown };
