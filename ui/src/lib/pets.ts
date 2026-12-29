import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

/** Pet Codex yang ditemukan Vanta (lihat src-tauri/src/pets.rs). */
export interface PetInfo {
  id: string;
  name: string;
  description: string;
  removable: boolean;
}

/** Pengaturan ukuran, tidur, dan kecepatan animasi pet. */
export const PET_SIZES = {
  small: { rem: 4.5, label: ["Kecil", "Small"] },
  medium: { rem: 6, label: ["Sedang", "Medium"] },
  large: { rem: 7.5, label: ["Besar", "Large"] },
} as const;
export type PetSize = keyof typeof PET_SIZES;
/** Detik diam sebelum pet tidur; 0 = tidak pernah. */
export const PET_NAPS = [30, 60, 300, 0] as const;
export const PET_SPEEDS = [0.5, 0.75, 1, 1.5, 2] as const;
export type PetSpeed = typeof PET_SPEEDS[number];

export type PetSignal = "failure" | "log";
const petSignals = new Set<(signal: PetSignal) => void>();
export function emitPetSignal(signal: PetSignal) {
  for (const listener of petSignals) listener(signal);
}
export function onPetSignal(listener: (signal: PetSignal) => void) {
  petSignals.add(listener);
  return () => { petSignals.delete(listener); };
}

/** Baris dan jumlah frame tiap animasi standar Codex. */
export const PET_ROWS = {
  idle: { row: 0, frames: 6 },
  "running-right": { row: 1, frames: 8 },
  "running-left": { row: 2, frames: 8 },
  waving: { row: 3, frames: 4 },
  jumping: { row: 4, frames: 5 },
  failed: { row: 5, frames: 8 },
  waiting: { row: 6, frames: 6 },
  running: { row: 7, frames: 6 },
  review: { row: 8, frames: 6 },
};
export type CodexPose = keyof typeof PET_ROWS;

export const CODEX_PETS_URL = "https://codex-pets.net/";

export const pets = ref<PetInfo[]>([]);
export async function loadPets() {
  try {
    pets.value = (await invoke<PetInfo[] | null>("pets_list")) ?? [];
  } catch {
    pets.value = [];
  }
  return pets.value;
}

const sheets = new Map<string, Promise<string>>();
/** Spritesheet sebagai data URL; disimpan agar tidak dibaca ulang. */
export function petSheet(id: string) {
  let p = sheets.get(id);
  if (!p) {
    p = invoke<string>("pet_sheet", { id });
    p.catch(() => sheets.delete(id));
    sheets.set(id, p);
  }
  return p;
}
export function forgetSheet(id: string) {
  sheets.delete(id);
}
