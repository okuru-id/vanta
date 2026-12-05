import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

/** Pet Codex yang ditemukan Vanta (lihat src-tauri/src/pets.rs). */
export interface PetInfo {
  id: string;
  name: string;
  description: string;
  removable: boolean;
}

/** Pose Vanta → baris spritesheet Codex (urutan baris format codex-pets.net). */
export type CodexPose = "idle" | "typing" | "deleting" | "waving" | "jumping" | "failed" | "napping" | "processing" | "review";
export const PET_ROWS: Record<CodexPose, { row: number; frames: number }> = {
  idle: { row: 0, frames: 6 },
  typing: { row: 1, frames: 8 }, // running-right
  deleting: { row: 2, frames: 8 }, // running-left
  waving: { row: 3, frames: 4 },
  jumping: { row: 4, frames: 5 },
  failed: { row: 5, frames: 8 },
  napping: { row: 6, frames: 6 }, // waiting
  processing: { row: 7, frames: 6 }, // running
  review: { row: 8, frames: 6 },
};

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
