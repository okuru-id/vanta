import { shallowRef } from "vue";

export interface ConfirmOptions {
  title: string;
  description: string;
  /** Teks tombol setuju. */
  action: string;
  destructive?: boolean;
}

/** Pertanyaan yang sedang ditampilkan ConfirmDialog. */
export const question = shallowRef<(ConfirmOptions & { resolve: (ok: boolean) => void }) | null>(null);

/**
 * Modal konfirmasi milik aplikasi; hasilnya harus di-`await`. Jangan pakai window.confirm:
 * plugin dialog menggantinya dengan dialog sistem yang async, jadi tanpa await selalu dianggap "ya".
 */
export function confirm(options: ConfirmOptions): Promise<boolean> {
  answer(false); // Klik ganda: pertanyaan sebelumnya dianggap batal.
  return new Promise((resolve) => (question.value = { ...options, resolve }));
}

export function answer(ok: boolean) {
  question.value?.resolve(ok);
  question.value = null;
}
