// Master password: data di vanta.db dienkripsi, dan Vanta bisa dikunci.
import { createApp, h, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { TooltipProvider } from "@/components/ui/tooltip";
import { flushDb } from "./db";
import { chatCache } from "./byteCache";

export interface MasterStatus { enabled: boolean; unlocked: boolean }

/** Master password dipakai; null = belum dibaca. */
export const masterEnabled = ref<boolean | null>(null);
/** Layar kunci tampil di atas aplikasi (setelah "Kunci sekarang"). */
export const locked = ref(false);

export async function masterStatus(): Promise<MasterStatus> {
  // Di preview browser perintahnya tidak ada: anggap tanpa master password.
  const s = (await invoke<MasterStatus | null>("master_status").catch(() => null)) ?? { enabled: false, unlocked: true };
  masterEnabled.value = s.enabled;
  return s;
}

/** Sebelum aplikasi dimuat: tampilkan layar kunci sampai dibuka (atau datanya dihapus). */
export async function waitForUnlock(): Promise<void> {
  // LockScreen memuat i18n yang membaca bahasa saat modul pertama kali diimpor.
  const { default: LockScreen } = await import("@/components/LockScreen.vue");
  return new Promise((resolve) => {
    const el = document.createElement("div");
    document.body.append(el);
    const done = () => { app.unmount(); el.remove(); resolve(); };
    const app = createApp({
      render: () => h(TooltipProvider, { delayDuration: 350 }, {
        default: () => h(LockScreen, { onUnlocked: done, onReset: done }),
      }),
    });
    app.mount(el);
  });
}

/** Kunci sekarang: simpan perubahan yang tertunda, lalu buang kunci data dari memori. */
export async function lockNow() {
  await flushDb();
  await invoke("master_lock");
  chatCache.clear();
  locked.value = true;
}
