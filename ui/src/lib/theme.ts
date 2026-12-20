import { dbGet, dbSet } from "@/lib/db";
import { googleFonts, loadGoogleFont } from "@/lib/googleFonts";
import {
  ACCENTS,
  BACKGROUNDS,
  CUSTOM_ACCENT_SWATCHES,
  THEME_PRESETS,
  accentSwatchColor,
  backgroundLabel,
  customAccentTokens,
  isKnownAccent,
  isNamedAccent,
  normalizeHexColor,
  type Accent,
  type AccentName,
  type AccentTokens,
  type Background,
  type SurfaceTokens,
  type ThemePreset,
  type ThemePresetId,
} from "@/lib/themePalettes";
import { computed, ref } from "vue";

export {
  ACCENTS,
  BACKGROUNDS,
  CUSTOM_ACCENT_SWATCHES,
  THEME_PRESETS,
  accentSwatchColor,
  backgroundLabel,
  isKnownAccent,
  isNamedAccent,
  normalizeHexColor,
  type Accent,
  type AccentName,
  type Background,
  type SurfaceTokens,
  type ThemePreset,
  type ThemePresetId,
};

export type Mode = "light" | "dark" | "system";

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

function savedAccent(): Accent {
  const stored = read(ACCENT_KEY);
  if (!stored) return "blue";
  if (isNamedAccent(stored)) return stored;
  return normalizeHexColor(stored) ?? "blue";
}

function savedBackground(): Background {
  const stored = read(BG_KEY);
  return stored && Object.prototype.hasOwnProperty.call(BACKGROUNDS, stored) ? (stored as Background) : "navy";
}

const media = window.matchMedia("(prefers-color-scheme: dark)");
const storedMode = read(MODE_KEY);
// Default gelap, sesuai desain; terang/sistem hanya bila dipilih.
export const mode = ref<Mode>(storedMode === "light" || storedMode === "system" ? storedMode : "dark");
export const accent = ref<Accent>(savedAccent());
export const background = ref<Background>(savedBackground());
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

export const isCustomAccent = computed(() => !isNamedAccent(accent.value));
export const activePreset = computed<ThemePresetId | null>(() => {
  const found = THEME_PRESETS.find((preset) => preset.background === background.value && preset.accent === accent.value);
  return found ? found.id : null;
});

function setOrRemove(style: CSSStyleDeclaration, prop: string, value?: string) {
  if (value) style.setProperty(prop, value);
  else style.removeProperty(prop);
}

function applySurface(style: CSSStyleDeclaration, surface: SurfaceTokens) {
  style.setProperty("--background", surface.background);
  style.setProperty("--card", surface.card);
  style.setProperty("--popover", surface.popover ?? surface.card);
  style.setProperty("--secondary", surface.secondary);
  style.setProperty("--muted", surface.muted);
  style.setProperty("--border", surface.border);
  style.setProperty("--input", surface.input);
  style.setProperty("--sidebar", surface.sidebar);
  style.setProperty("--hero-to", surface.heroTo ?? surface.card);
  setOrRemove(style, "--foreground", surface.foreground);
  setOrRemove(style, "--card-foreground", surface.foreground);
  setOrRemove(style, "--popover-foreground", surface.foreground);
  setOrRemove(style, "--secondary-foreground", surface.foreground);
  setOrRemove(style, "--muted-foreground", surface.mutedForeground);
  setOrRemove(style, "--label", surface.label);
}

function applyAccentTokens(style: CSSStyleDeclaration, tokens: AccentTokens) {
  style.setProperty("--primary", tokens.primary);
  setOrRemove(style, "--primary-foreground", tokens.primaryForeground);
  style.setProperty("--ring", tokens.ring);
  style.setProperty("--accent", tokens.accent);
  style.setProperty("--accent-foreground", tokens.accentForeground);
  style.setProperty("--hero-from", tokens.heroFrom);
}

// Saat layar kunci tampil, nilai terenkripsi belum tersedia di cache.
export function restoreThemeAfterUnlock() {
  accent.value = savedAccent();
  background.value = savedBackground();
  fontLigatures.value = read(FONT_LIGATURES_KEY) === "on";
  applyTheme();
}

export function applyTheme() {
  isDark.value = mode.value === "system" ? media.matches : mode.value === "dark";
  const doc = document.documentElement;
  doc.classList.toggle("dark", isDark.value);
  doc.dataset.accent = isNamedAccent(accent.value) ? accent.value : "custom";
  doc.dataset.bg = background.value;
  const root = doc.style;

  const bgDef = BACKGROUNDS[background.value];
  applySurface(root, isDark.value ? bgDef.dark : bgDef.light);

  const accentTokens = isNamedAccent(accent.value)
    ? (isDark.value ? ACCENTS[accent.value].dark : ACCENTS[accent.value].light)
    : customAccentTokens(accent.value, isDark.value);
  applyAccentTokens(root, accentTokens);

  root.setProperty("--window-radius", `${WINDOW_RADII[windowRadius.value].px}px`);
  doc.dataset.windowBorder = windowBorder.value ? "on" : "off";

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
  const normalized = isNamedAccent(a) ? a : normalizeHexColor(a);
  if (!normalized) return;
  accent.value = normalized;
  write(ACCENT_KEY, normalized);
  applyTheme();
}
export function setBackground(b: Background) {
  background.value = b;
  write(BG_KEY, b);
  applyTheme();
}
export function applyThemePreset(id: ThemePresetId) {
  const preset = THEME_PRESETS.find((item) => item.id === id);
  if (!preset) return;
  background.value = preset.background;
  accent.value = preset.accent;
  write(BG_KEY, preset.background);
  write(ACCENT_KEY, preset.accent);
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
