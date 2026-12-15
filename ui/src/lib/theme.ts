import { dbGet, dbSet } from "@/lib/db";
import { googleFonts, loadGoogleFont } from "@/lib/googleFonts";
import { computed, ref } from "vue";

export type Mode = "light" | "dark" | "system";
/** Warna aksen; nilainya dipakai sebagai `data-accent` di <html> (lihat style.css). */
export const ACCENTS = {
  blue: { color: "#2866e8", label: ["Biru", "Blue"] },
  green: { color: "#17a26b", label: ["Hijau", "Green"] },
  violet: { color: "#7c4ddb", label: ["Ungu", "Violet"] },
  orange: { color: "#e0661a", label: ["Oranye", "Orange"] },
  rose: { color: "#d6336c", label: ["Merah muda", "Rose"] },
} as const;
export type Accent = keyof typeof ACCENTS;
/** Warna latar; nilainya dipakai sebagai `data-bg` di <html>. Contoh warna: [latar, kartu].
 *  `lightLabel` = nama di mode terang bila berbeda (mis. hitam pekat → putih bersih). */
export const BACKGROUNDS = {
  navy: { label: ["Navy", "Navy"], light: ["#e4e9f3", "#f4f4f4"], dark: ["#161d34", "#1e2642"] },
  zinc: { label: ["Netral", "Neutral"], light: ["#e8e8ea", "#f4f4f4"], dark: ["#1d1d25", "#2a2a2e"] },
  slate: { label: ["Slate", "Slate"], light: ["#e1eaf2", "#f4f4f4"], dark: ["#172342", "#212f4e"] },
  dim: { label: ["Redup", "Dim"], light: ["#dbdee3", "#e6e8ec"], dark: ["#2e3744", "#363d48"] },
  black: { label: ["Hitam pekat", "Pure black"], lightLabel: ["Putih bersih", "Pure white"], light: ["#f4f4f4", "#f4f4f4"], dark: ["#000000", "#0a0a0a"] },
  stone: { label: ["Batu", "Stone"], light: ["#eaeae8", "#f4f4f4"], dark: ["#26201d", "#312a26"] },
  mocha: { label: ["Mocha", "Mocha"], light: ["#f1e9df", "#fff4e3"], dark: ["#30231a", "#392c24"] },
  forest: { label: ["Hutan", "Forest"], light: ["#e2efe6", "#f4f4f4"], dark: ["#123327", "#1b3c2e"] },
  ocean: { label: ["Laut", "Ocean"], light: ["#deedf3", "#f4f4f4"], dark: ["#0c2c3c", "#143548"] },
  plum: { label: ["Plum", "Plum"], light: ["#eae3f3", "#f4f4f4"], dark: ["#221836", "#2b1f44"] },
} as const;
export type Background = keyof typeof BACKGROUNDS;
export function backgroundLabel(key: Background, dark: boolean): readonly [string, string] {
  const b = BACKGROUNDS[key];
  return !dark && "lightLabel" in b ? b.lightLabel : b.label;
}

/** Sudut jendela aplikasi (px). */
export const WINDOW_RADII = {
  none: { px: 0, label: ["Kotak", "Square"] },
  sm: { px: 6, label: ["Kecil", "Small"] },
  md: { px: 10, label: ["Sedang", "Medium"] },
  lg: { px: 16, label: ["Besar", "Large"] },
} as const;
export type WindowRadius = keyof typeof WINDOW_RADII;

/** Font aplikasi; bawaan memakai DM Sans dengan judul Space Grotesk. */
export const FONTS = {
  default: { family: '"DM Sans Variable"', label: ["DM Sans (bawaan)", "DM Sans (default)"] },
  inter: { family: '"Inter Variable"', label: ["Inter", "Inter"] },
  jakarta: { family: '"Plus Jakarta Sans Variable"', label: ["Plus Jakarta Sans", "Plus Jakarta Sans"] },
  plex: { family: '"IBM Plex Sans Variable"', label: ["IBM Plex Sans", "IBM Plex Sans"] },
  manrope: { family: '"Manrope Variable"', label: ["Manrope", "Manrope"] },
  nunito: { family: '"Nunito Variable"', label: ["Nunito", "Nunito"] },
  atkinson: { family: '"Atkinson Hyperlegible Next Variable"', label: ["Atkinson Hyperlegible Next", "Atkinson Hyperlegible Next"] },
  geist: { family: '"Geist Variable"', label: ["Geist", "Geist"] },
  lexend: { family: '"Lexend Variable"', label: ["Lexend", "Lexend"] },
  lora: { family: '"Lora Variable"', label: ["Lora", "Lora"] },
  roboto: { family: '"Roboto Variable"', label: ["Roboto", "Roboto"] },
  source: { family: '"Source Sans 3 Variable"', label: ["Source Sans 3", "Source Sans 3"] },
  space: { family: '"Space Grotesk Variable"', label: ["Space Grotesk", "Space Grotesk"] },
  work: { family: '"Work Sans Variable"', label: ["Work Sans", "Work Sans"] },
  firaCode: { family: '"Fira Code Variable"', label: ["Fira Code", "Fira Code"], mono: true },
  jetBrainsMono: { family: '"JetBrains Mono Variable"', label: ["JetBrains Mono", "JetBrains Mono"], mono: true },
  system: { family: "system-ui", label: ["Font sistem", "System font"] },
} as const;
function isBundledFont(value: string): value is keyof typeof FONTS {
  return Object.prototype.hasOwnProperty.call(FONTS, value);
}

function isKnownFont(value: string) {
  return isBundledFont(value) || googleFonts.has(value);
}
/** Ukuran teks = ukuran font dasar (rem), jadi seluruh tampilan ikut berskala. */
export const FONT_SIZES = {
  sm: { px: 14, label: ["Kecil", "Small"] },
  md: { px: 16, label: ["Sedang", "Medium"] },
  lg: { px: 17, label: ["Besar", "Large"] },
  xl: { px: 18, label: ["Sangat besar", "Extra large"] },
} as const;
export type FontSize = keyof typeof FONT_SIZES;

const MODE_KEY = "vanta-theme";
const ACCENT_KEY = "vanta-accent";
const BG_KEY = "vanta-background";
const RADIUS_KEY = "vanta-window-radius";
const BORDER_KEY = "vanta-window-border";
const FONT_KEY = "vanta-font";
const FONT_LIGATURES_KEY = "vanta-font-ligatures";
const FONT_SIZE_KEY = "vanta-font-size";

function read(key: string) {
  try {
    return dbGet(key);
  } catch {
    return null;
  }
}
function write(key: string, value: string) {
  try {
    dbSet(key, value);
  } catch {
    // Penyimpanan tidak tersedia: tema tetap berlaku untuk sesi ini.
  }
}

const media = window.matchMedia("(prefers-color-scheme: dark)");
const storedMode = read(MODE_KEY);
// Default gelap, sesuai desain; terang/sistem hanya bila dipilih.
export const mode = ref<Mode>(storedMode === "light" || storedMode === "system" ? storedMode : "dark");
const storedAccent = read(ACCENT_KEY);
export const accent = ref<Accent>(storedAccent && storedAccent in ACCENTS ? (storedAccent as Accent) : "blue");
function savedBackground(): Background {
  const stored = read(BG_KEY);
  return stored && Object.prototype.hasOwnProperty.call(BACKGROUNDS, stored) ? stored as Background : "navy";
}
export const background = ref(savedBackground());
const storedRadius = read(RADIUS_KEY);
export const windowRadius = ref<WindowRadius>(storedRadius && storedRadius in WINDOW_RADII ? (storedRadius as WindowRadius) : "md");
export const windowBorder = ref(read(BORDER_KEY) !== "off");
const storedFont = read(FONT_KEY);
export const font = ref(storedFont && isKnownFont(storedFont) ? storedFont : "default");
const selectedGoogleFont = computed(() => googleFonts.get(font.value));
export const isMonoFont = computed(() => isBundledFont(font.value) ? "mono" in FONTS[font.value] : selectedGoogleFont.value?.mono === true);
export const fontLigatures = ref(read(FONT_LIGATURES_KEY) === "on");
const storedSize = read(FONT_SIZE_KEY);
export const fontSize = ref<FontSize>(storedSize && storedSize in FONT_SIZES ? (storedSize as FontSize) : "md");
export const isDark = ref(true);

// Saat layar kunci tampil, nilai terenkripsi belum tersedia di cache.
export function restoreThemeAfterUnlock() {
  background.value = savedBackground();
  fontLigatures.value = read(FONT_LIGATURES_KEY) === "on";
}

export function applyTheme() {
  isDark.value = mode.value === "system" ? media.matches : mode.value === "dark";
  document.documentElement.classList.toggle("dark", isDark.value);
  document.documentElement.dataset.accent = accent.value;
  document.documentElement.dataset.bg = background.value;
  document.documentElement.style.setProperty("--window-radius", `${WINDOW_RADII[windowRadius.value].px}px`);
  document.documentElement.dataset.windowBorder = windowBorder.value ? "on" : "off";
  const root = document.documentElement.style;
  const remoteFont = selectedGoogleFont.value;
  loadGoogleFont(remoteFont);
  const family = remoteFont
    ? `${JSON.stringify(remoteFont.name)}, ${remoteFont.mono ? "ui-monospace, monospace" : FONTS.default.family}`
    : isBundledFont(font.value) ? FONTS[font.value].family : undefined;
  if (!family || font.value === "default") {
    root.removeProperty("--app-font");
    root.removeProperty("--app-display");
  } else {
    root.setProperty("--app-font", family);
    root.setProperty("--app-display", family);
  }
  if (family && isMonoFont.value) {
    root.setProperty("--app-mono-font", family);
    root.setProperty("--app-font-ligatures", fontLigatures.value ? "common-ligatures contextual" : "no-common-ligatures no-contextual");
  } else {
    root.removeProperty("--app-mono-font");
    root.removeProperty("--app-font-ligatures");
  }
  root.fontSize = `${FONT_SIZES[fontSize.value].px}px`;
}
media.addEventListener("change", () => mode.value === "system" && applyTheme());

export function setMode(m: Mode) {
  mode.value = m;
  write(MODE_KEY, m);
  applyTheme();
}
export function setAccent(a: Accent) {
  accent.value = a;
  write(ACCENT_KEY, a);
  applyTheme();
}
export function setBackground(b: Background) {
  background.value = b;
  write(BG_KEY, b);
  applyTheme();
}
export function setWindowRadius(r: WindowRadius) {
  windowRadius.value = r;
  write(RADIUS_KEY, r);
  applyTheme();
}
export function setWindowBorder(on: boolean) {
  windowBorder.value = on;
  write(BORDER_KEY, on ? "on" : "off");
  applyTheme();
}
export function setFont(f: string) {
  if (!isKnownFont(f)) return;
  font.value = f;
  write(FONT_KEY, f);
  applyTheme();
}
export function retryGoogleFont() {
  loadGoogleFont(selectedGoogleFont.value, true);
}
export function setFontLigatures(enabled: boolean) {
  fontLigatures.value = enabled;
  write(FONT_LIGATURES_KEY, enabled ? "on" : "off");
  applyTheme();
}
export function setFontSize(f: FontSize) {
  fontSize.value = f;
  write(FONT_SIZE_KEY, f);
  applyTheme();
}
/** Tombol cepat di header: pindah langsung ke terang/gelap. */
export function setDark(dark: boolean) {
  setMode(dark ? "dark" : "light");
}
