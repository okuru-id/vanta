import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";

// Dua bahasa tanpa file terjemahan: t("teks Indonesia", "English text").
export type Lang = "id" | "en";
const KEY = "openfortie-lang";

function initial(): Lang {
  try {
    const s = localStorage.getItem(KEY);
    if (s === "id" || s === "en") return s;
  } catch {
    // Penyimpanan tidak tersedia: pakai bahasa sistem.
  }
  return navigator.language.toLowerCase().startsWith("id") ? "id" : "en";
}

export const lang = ref<Lang>(initial());

export function t(id: string, en: string) {
  return lang.value === "en" ? en : id;
}

export function setLang(l: Lang) {
  lang.value = l;
  document.documentElement.lang = l;
  try {
    localStorage.setItem(KEY, l);
  } catch {
    // Tetap berlaku untuk sesi ini.
  }
  // Pesan backend dan menu tray ikut bahasa ini.
  invoke("set_locale", { lang: l }).catch(() => {});
}
