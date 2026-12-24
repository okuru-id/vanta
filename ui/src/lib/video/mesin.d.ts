import type { Panggung } from "./panggung.js";
import type { Naskah } from "./skema.js";
export type Visual = "canvas" | "three";
export type Orientation = "vertical" | "horizontal";
export interface Kalimat { teks: string; a: number; b: number }
export interface Waktu { adegan: { mulai: number; selesai: number; kalimat: Kalimat[] }[]; total: number }
export const FPS: number;
export function ukuranVideo(orientation?: Orientation): { width: number; height: number };
export function susunWaktu(naskah: Naskah, durasi: number[][], target?: number): Waktu;
export function waktuPerkiraan(naskah: Naskah): Waktu;
export function daftarIkon(naskah: Naskah): string[];
export function buatPelukis(g: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D, naskah: Naskah, waktu: Waktu, ikon: Map<string, CanvasImageSource | null>, panggung?: Panggung | null): (t: number) => void;
