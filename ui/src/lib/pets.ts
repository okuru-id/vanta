import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

/** Pet Codex yang ditemukan Vanta (lihat src-tauri/src/pets.rs). */
export interface PetInfo {
  id: string;
  name: string;
  description: string;
  removable: boolean;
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
