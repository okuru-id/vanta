import { ref } from "vue";

const KEY = "openfortie-theme";

function readStored(): boolean {
  try {
    // Default gelap, sesuai desain; terang hanya bila dipilih.
    return localStorage.getItem(KEY) !== "light";
  } catch {
    return true;
  }
}

export const isDark = ref(readStored());

export function applyTheme(dark: boolean) {
  document.documentElement.classList.toggle("dark", dark);
}

export function setDark(dark: boolean) {
  isDark.value = dark;
  applyTheme(dark);
  try {
    localStorage.setItem(KEY, dark ? "dark" : "light");
  } catch {
    // Penyimpanan tidak tersedia: tema tetap berlaku untuk sesi ini.
  }
}
