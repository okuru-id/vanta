import { dbGet, dbSet } from "@/lib/db";
import { reactive, watch } from "vue";
import type { ITerminalOptions, ITheme } from "@xterm/xterm";

// Pengaturan terminal: berlaku untuk SSH dan terminal lokal, disimpan per perangkat.
const KEY = "vanta-terminal";

/** 16 warna ANSI: hitam sampai putih, lalu versi terangnya. */
function theme(background: string, foreground: string, cursor: string, selectionBackground: string, ansi: string): ITheme {
  const [black, red, green, yellow, blue, magenta, cyan, white, ...bright] = ansi.split(" ");
  const [brightBlack, brightRed, brightGreen, brightYellow, brightBlue, brightMagenta, brightCyan, brightWhite] = bright;
  return {
    background, foreground, cursor, cursorAccent: background, selectionBackground,
    black, red, green, yellow, blue, magenta, cyan, white,
    brightBlack, brightRed, brightGreen, brightYellow, brightBlue, brightMagenta, brightCyan, brightWhite,
  };
}

export const THEMES: Record<string, { label: string; colors: ITheme }> = {
  vanta: {
    label: "Vanta",
    colors: theme("#080d18", "#e4e4e7", "#baf47f", "#31455e",
      "#2e3436 #cc0000 #4e9a06 #c4a000 #3465a4 #75507b #06989a #d3d7cf #555753 #ef2929 #8ae234 #fce94f #729fcf #ad7fa8 #34e2e2 #eeeeec"),
  },
  light: {
    label: "Light",
    colors: theme("#ffffff", "#24292f", "#0969da", "#b6d7ff",
      "#24292f #cf222e #116329 #7d4e00 #0969da #8250df #1b7c83 #6e7781 #57606a #a40e26 #1a7f37 #633c01 #218bff #a475f9 #3192aa #8c959f"),
  },
  dracula: {
    label: "Dracula",
    colors: theme("#282a36", "#f8f8f2", "#f8f8f2", "#44475a",
      "#21222c #ff5555 #50fa7b #f1fa8c #bd93f9 #ff79c6 #8be9fd #f8f8f2 #6272a4 #ff6e6e #69ff94 #ffffa5 #d6acff #ff92df #a4ffff #ffffff"),
  },
  gruvbox: {
    label: "Gruvbox",
    colors: theme("#282828", "#ebdbb2", "#ebdbb2", "#504945",
      "#282828 #cc241d #98971a #d79921 #458588 #b16286 #689d6a #a89984 #928374 #fb4934 #b8bb26 #fabd2f #83a598 #d3869b #8ec07c #ebdbb2"),
  },
  nord: {
    label: "Nord",
    colors: theme("#2e3440", "#d8dee9", "#d8dee9", "#434c5e",
      "#3b4252 #bf616a #a3be8c #ebcb8b #81a1c1 #b48ead #88c0d0 #e5e9f0 #4c566a #bf616a #a3be8c #ebcb8b #81a1c1 #b48ead #8fbcbb #eceff4"),
  },
};

/** Pintasan seperti "Ctrl+Shift+C"; kosong = nonaktif. */
const DEFAULT_SHORTCUTS = {
  copyKey: "Ctrl+Shift+C",
  pasteKey: "Ctrl+Shift+V",
  splitRightKey: "Ctrl+Shift+ArrowRight",
  splitDownKey: "Ctrl+Shift+ArrowDown",
  closePaneKey: "Ctrl+W",
  focusLeftKey: "Ctrl+ArrowLeft",
  focusRightKey: "Ctrl+ArrowRight",
  focusUpKey: "Ctrl+ArrowUp",
  focusDownKey: "Ctrl+ArrowDown",
  nextPaneKey: "Ctrl+Shift+N",
};
export type TerminalShortcutKey = keyof typeof DEFAULT_SHORTCUTS;

export const TERMINAL_FONT_SIZES = [10, 11, 12, 13, 14, 15, 16, 18, 20, 24];

const DEFAULT_SETTINGS = {
  theme: "vanta",
  /** Kosong = font monospace sistem. */
  font: "",
  fontSize: 14,
  lineHeight: 1,
  cursor: "block" as "block" | "bar" | "underline",
  cursorBlink: true,
  copyOnSelect: false,
  rightClickPaste: false,
  scrollback: 1000,
  closeOnExit: true,
  vimHelp: true,
};
const DEFAULTS = { ...DEFAULT_SETTINGS, ...DEFAULT_SHORTCUTS };

function load(): typeof DEFAULTS {
  const cfg: Record<string, unknown> = { ...DEFAULTS };
  try {
    const saved = JSON.parse(dbGet(KEY) ?? "{}");
    for (const k in cfg) if (typeof saved[k] === typeof cfg[k]) cfg[k] = saved[k];
  } catch {
    // Tidak ada atau rusak: pakai bawaan.
  }
  if (!THEMES[cfg.theme as string]) cfg.theme = DEFAULTS.theme;
  return cfg as typeof DEFAULTS;
}

export const termConfig = reactive(load());

watch(termConfig, (cfg) => {
  try {
    dbSet(KEY, JSON.stringify(cfg));
  } catch {
    // Tetap berlaku untuk sesi ini.
  }
});

export function resetTermSettings() {
  Object.assign(termConfig, DEFAULT_SETTINGS);
}

export function resetTermShortcuts() {
  Object.assign(termConfig, DEFAULT_SHORTCUTS);
}

export function fontFamily() {
  return termConfig.font ? `${JSON.stringify(termConfig.font)}, monospace` : "monospace";
}

export function termOptions(): ITerminalOptions {
  const c = termConfig;
  return {
    theme: THEMES[c.theme].colors,
    fontFamily: fontFamily(),
    fontSize: c.fontSize,
    lineHeight: c.lineHeight,
    cursorStyle: c.cursor,
    cursorBlink: c.cursorBlink,
    scrollback: c.scrollback,
  };
}

/** Kombinasi tombol, mis. "Ctrl+Shift+C"; kosong bila baru modifier yang ditekan. */
export function combo(e: KeyboardEvent): string {
  if (["Control", "Shift", "Alt", "AltGraph", "Meta", "Dead", "Process", "Unidentified"].includes(e.key)) return "";
  const key = e.key === " " ? "Space" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
  return [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super", key].filter(Boolean).join("+");
}
