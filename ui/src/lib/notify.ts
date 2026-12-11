import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";

/** Notifikasi sistem bila jendela Vanta sedang tidak dilihat (di belakang, diminimalkan, atau di tray). */
export function notify(title: string, body?: string, threadId?: string) {
  if (document.hasFocus()) return;
  invoke("notify", { title, body, threadId }).catch(() => {});
}

// Setiap proses yang selesai atau gagal (toast sukses/gagal) ikut jadi notifikasi sistem.
for (const kind of ["success", "error"] as const) {
  const show = toast[kind];
  toast[kind] = ((message: unknown, data?: { description?: unknown }) => {
    if (typeof message === "string") notify(message, typeof data?.description === "string" ? data.description : undefined);
    return show(message as never, data as never);
  }) as typeof show;
}
