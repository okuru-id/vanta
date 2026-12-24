import type { Naskah } from "./skema.js";
export interface Kalimat { teks: string; a: number; b: number }
export interface Waktu { adegan: { mulai: number; selesai: number; kalimat: Kalimat[] }[]; total: number }
export const LEBAR: number, TINGGI: number, FPS: number, TARGET: number;
export function susunWaktu(naskah: Naskah, durasi: number[][], target?: number): Waktu;
export function waktuPerkiraan(naskah: Naskah): Waktu;
export function daftarIkon(naskah: Naskah): string[];
export function buatPelukis(g: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D, naskah: Naskah, waktu: Waktu, ikon: Map<string, CanvasImageSource | null>): (t: number) => void;
