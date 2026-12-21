export interface AccentTokens {
  primary: string;
  primaryForeground?: string;
  ring: string;
  accent: string;
  accentForeground: string;
  heroFrom: string;
}

export interface AccentDefinition {
  color: string;
  darkColor?: string;
  label: readonly [string, string];
  light: AccentTokens;
  dark: AccentTokens;
}

export interface SurfaceTokens {
  background: string;
  card: string;
  popover?: string;
  secondary: string;
  muted: string;
  border: string;
  input: string;
  sidebar: string;
  heroTo?: string;
  foreground?: string;
  mutedForeground?: string;
  label?: string;
}

export interface BackgroundDefinition {
  label: readonly [string, string];
  lightLabel?: readonly [string, string];
  group: "classic" | "editor";
  light: SurfaceTokens;
  dark: SurfaceTokens;
}

/** 18 warna aksen terkurasi untuk mode terang dan gelap. */
export const ACCENTS = {
  blue: {
    color: "#2866e8",
    label: ["Biru", "Blue"],
    light: { primary: "#2866e8", ring: "#468dff", accent: "#ccdeff", accentForeground: "#174d9b", heroFrom: "#d7e6ff" },
    dark: { primary: "#2866e8", ring: "#468dff", accent: "#243a6d", accentForeground: "#7bcdff", heroFrom: "#23437c" },
  },
  sky: {
    color: "#0284c7",
    darkColor: "#0ea5e9",
    label: ["Biru langit", "Sky"],
    light: { primary: "#0284c7", ring: "#38bdf8", accent: "#d4effd", accentForeground: "#075985", heroFrom: "#d7f0fe" },
    dark: { primary: "#0ea5e9", ring: "#38bdf8", accent: "#123c58", accentForeground: "#7dd3fc", heroFrom: "#114361" },
  },
  cyan: {
    color: "#0891b2",
    darkColor: "#06b6d4",
    label: ["Sian", "Cyan"],
    light: { primary: "#0891b2", ring: "#22d3ee", accent: "#cff4f9", accentForeground: "#155e75", heroFrom: "#d2f5fa" },
    dark: { primary: "#06b6d4", primaryForeground: "#081c24", ring: "#22d3ee", accent: "#12424d", accentForeground: "#67e8f9", heroFrom: "#114957" },
  },
  teal: {
    color: "#0d9488",
    darkColor: "#14b8a6",
    label: ["Toska", "Teal"],
    light: { primary: "#0d9488", ring: "#2dd4bf", accent: "#ccf5ee", accentForeground: "#115e59", heroFrom: "#d0f5ef" },
    dark: { primary: "#14b8a6", primaryForeground: "#06201e", ring: "#2dd4bf", accent: "#134744", accentForeground: "#5eead4", heroFrom: "#134d49" },
  },
  green: {
    color: "#17a26b",
    label: ["Hijau", "Green"],
    light: { primary: "#12915e", ring: "#22b77a", accent: "#caf0df", accentForeground: "#0b6a44", heroFrom: "#d4f3c8" },
    dark: { primary: "#17a26b", ring: "#22b77a", accent: "#1d5d47", accentForeground: "#6ee7b7", heroFrom: "#1d5b47" },
  },
  lime: {
    color: "#65a30d",
    darkColor: "#84cc16",
    label: ["Limau", "Lime"],
    light: { primary: "#4d7c0f", ring: "#84cc16", accent: "#e2f5c4", accentForeground: "#365314", heroFrom: "#e6f7cb" },
    dark: { primary: "#84cc16", primaryForeground: "#121f04", ring: "#a3e635", accent: "#2d4514", accentForeground: "#bef264", heroFrom: "#314b16" },
  },
  gold: {
    color: "#b7860b",
    darkColor: "#d9a92a",
    label: ["Emas", "Gold"],
    light: { primary: "#9c7007", ring: "#d4a017", accent: "#faecc4", accentForeground: "#6e4d03", heroFrom: "#fbf0ce" },
    dark: { primary: "#d9a92a", primaryForeground: "#1f1705", ring: "#eab938", accent: "#4c3b14", accentForeground: "#f7d774", heroFrom: "#524016" },
  },
  amber: {
    color: "#d97706",
    darkColor: "#f59e0b",
    label: ["Amber", "Amber"],
    light: { primary: "#b86204", ring: "#f59e0b", accent: "#fde7c2", accentForeground: "#7c4003", heroFrom: "#feeccd" },
    dark: { primary: "#f59e0b", primaryForeground: "#1f1404", ring: "#fbbf24", accent: "#543812", accentForeground: "#fcd34d", heroFrom: "#593b14" },
  },
  orange: {
    color: "#e0661a",
    label: ["Oranye", "Orange"],
    light: { primary: "#d95f14", ring: "#f08a3e", accent: "#ffe0c8", accentForeground: "#a84a0c", heroFrom: "#ffe6d1" },
    dark: { primary: "#e0661a", ring: "#f08a3e", accent: "#5f3b21", accentForeground: "#ffb27a", heroFrom: "#613e22" },
  },
  coral: {
    color: "#df4d3f",
    darkColor: "#f26457",
    label: ["Koral", "Coral"],
    light: { primary: "#d64538", ring: "#f26d61", accent: "#ffdad6", accentForeground: "#9c281e", heroFrom: "#ffe0dc" },
    dark: { primary: "#f26457", primaryForeground: "#1f0b09", ring: "#f87166", accent: "#5c2724", accentForeground: "#ffa79f", heroFrom: "#612a27" },
  },
  red: {
    color: "#dc2626",
    darkColor: "#ef4444",
    label: ["Merah", "Red"],
    light: { primary: "#cf2424", ring: "#f87171", accent: "#fdd8d8", accentForeground: "#991b1b", heroFrom: "#fee0e0" },
    dark: { primary: "#ef4444", ring: "#f87171", accent: "#592226", accentForeground: "#fca5a5", heroFrom: "#5e2428" },
  },
  rose: {
    color: "#d6336c",
    label: ["Merah muda", "Rose"],
    light: { primary: "#d6336c", ring: "#ec5f8e", accent: "#ffcde0", accentForeground: "#a51f50", heroFrom: "#ffd6e6" },
    dark: { primary: "#d6336c", ring: "#ec5f8e", accent: "#5f293f", accentForeground: "#ff9fc0", heroFrom: "#632a43" },
  },
  pink: {
    color: "#db2777",
    darkColor: "#ec4899",
    label: ["Pink", "Pink"],
    light: { primary: "#cf2370", ring: "#f472b6", accent: "#fcd3e8", accentForeground: "#9d174d", heroFrom: "#fddaeb" },
    dark: { primary: "#ec4899", ring: "#f472b6", accent: "#592343", accentForeground: "#f9a8d4", heroFrom: "#5e2547" },
  },
  fuchsia: {
    color: "#c026d3",
    darkColor: "#d946ef",
    label: ["Fuchsia", "Fuchsia"],
    light: { primary: "#b521c8", ring: "#e879f9", accent: "#f5d0fe", accentForeground: "#86198f", heroFrom: "#f8d8fe" },
    dark: { primary: "#d946ef", ring: "#e879f9", accent: "#4e215c", accentForeground: "#f0abfc", heroFrom: "#542363" },
  },
  purple: {
    color: "#9333ea",
    darkColor: "#a855f7",
    label: ["Lembayung", "Purple"],
    light: { primary: "#892cde", ring: "#c084fc", accent: "#edd8ff", accentForeground: "#6b21a8", heroFrom: "#f0dfff" },
    dark: { primary: "#a855f7", ring: "#c084fc", accent: "#422763", accentForeground: "#d8b4fe", heroFrom: "#462a6b" },
  },
  violet: {
    color: "#7c4ddb",
    label: ["Ungu", "Violet"],
    light: { primary: "#7c4ddb", ring: "#9a6cf0", accent: "#e0d0ff", accentForeground: "#5b2fb8", heroFrom: "#e6d9ff" },
    dark: { primary: "#7c4ddb", ring: "#9a6cf0", accent: "#3c2c6e", accentForeground: "#c4b0ff", heroFrom: "#3c2e73" },
  },
  indigo: {
    color: "#4f46e5",
    darkColor: "#6366f1",
    label: ["Nila", "Indigo"],
    light: { primary: "#4f46e5", ring: "#818cf8", accent: "#dce0ff", accentForeground: "#3730a3", heroFrom: "#e2e5ff" },
    dark: { primary: "#6366f1", ring: "#818cf8", accent: "#2c3069", accentForeground: "#a5b4fc", heroFrom: "#2f3473" },
  },
  mono: {
    color: "#334155",
    darkColor: "#e4e4e7",
    label: ["Monokrom", "Monochrome"],
    light: { primary: "#1f2937", primaryForeground: "#ffffff", ring: "#64748b", accent: "#dfe3ea", accentForeground: "#1f2937", heroFrom: "#e5e7eb" },
    dark: { primary: "#e4e4e7", primaryForeground: "#111318", ring: "#a1a1aa", accent: "#343740", accentForeground: "#f4f4f5", heroFrom: "#32353f" },
  },
} as const satisfies Record<string, AccentDefinition>;

export type AccentName = keyof typeof ACCENTS;
export type Accent = AccentName | `#${string}`;

/** Pilihan cepat warna hex tambahan di pemilih warna kustom. */
export const CUSTOM_ACCENT_SWATCHES = [
  "#3b82f6", "#38bdf8", "#2dd4bf", "#34d399", "#a3e635",
  "#facc15", "#fb923c", "#f87171", "#fb7185", "#f472b6",
  "#e879f9", "#c084fc", "#a78bfa", "#818cf8", "#60a5fa",
  "#88c0d0", "#cba6f7", "#fab387", "#eb6f92", "#98c379",
] as const;

/** Warna latar dan permukaan; tiap pilihan punya palet terang & gelap terkurasi. */
export const BACKGROUNDS = {
  navy: {
    label: ["Navy", "Navy"],
    group: "classic",
    light: { background: "#e4e9f3", card: "#f4f4f4", secondary: "#d9e2ee", muted: "#cfd8ea", border: "#cdd7e4", input: "#c4cfde", sidebar: "#f4f4f4" },
    dark: { background: "#161d34", card: "#1a223c", popover: "#1e2642", secondary: "#2b3654", muted: "#252c48", border: "#35405f", input: "#495575", sidebar: "#1b223c", heroTo: "#1e2642" },
  },
  zinc: {
    label: ["Netral", "Neutral"],
    group: "classic",
    light: { background: "#e8e8ea", card: "#f4f4f4", secondary: "#e0e0e3", muted: "#d8d8db", border: "#d5d5d9", input: "#c8c8cd", sidebar: "#f4f4f4" },
    dark: { background: "#1d1d25", card: "#2a2a2e", secondary: "#39393e", muted: "#303035", border: "#404046", input: "#55555e", sidebar: "#252529" },
  },
  slate: {
    label: ["Slate", "Slate"],
    group: "classic",
    light: { background: "#e1eaf2", card: "#f4f4f4", secondary: "#d3dce8", muted: "#ccdbe9", border: "#cdd6e2", input: "#bcc9d9", sidebar: "#f4f4f4" },
    dark: { background: "#172342", card: "#212f4e", secondary: "#2e3f59", muted: "#253453", border: "#364865", input: "#455771", sidebar: "#1b294c" },
  },
  dim: {
    label: ["Redup", "Dim"],
    group: "classic",
    light: { background: "#dbdee3", card: "#e6e8ec", secondary: "#cfd3da", muted: "#caced6", border: "#c2c8d0", input: "#b6bdc7", sidebar: "#e1e5e8" },
    dark: { background: "#2e3744", card: "#363d48", secondary: "#414955", muted: "#3a424d", border: "#4b5461", input: "#586270", sidebar: "#2c353f" },
  },
  black: {
    label: ["Hitam pekat", "Pure black"],
    lightLabel: ["Putih bersih", "Pure white"],
    group: "classic",
    light: { background: "#f4f4f4", card: "#ffffff", secondary: "#e8e8e8", muted: "#e5e5e5", border: "#dcdcdc", input: "#cecece", sidebar: "#f0f0f0" },
    dark: { background: "#000000", card: "#0a0a0a", secondary: "#1a1a1a", muted: "#111111", border: "#222222", input: "#333333", sidebar: "#050505" },
  },
  midnight: {
    label: ["Tengah malam", "Midnight"],
    group: "classic",
    light: { background: "#e4eaf6", card: "#f6f8fd", secondary: "#d8e1f2", muted: "#ced9ee", border: "#c8d4ea", input: "#b9c8e3", sidebar: "#eff3fb" },
    dark: { background: "#0b1021", card: "#121933", secondary: "#1c2648", muted: "#161f3d", border: "#25325b", input: "#344475", sidebar: "#0e152b", foreground: "#e6ecff", mutedForeground: "#9aa8d0", label: "#8797c4" },
  },
  stone: {
    label: ["Batu", "Stone"],
    group: "classic",
    light: { background: "#eaeae8", card: "#f4f4f4", secondary: "#e1ded9", muted: "#dbdbd8", border: "#d8d4ce", input: "#cbc7c5", sidebar: "#f4f4f4" },
    dark: { background: "#26201d", card: "#312a26", secondary: "#413833", muted: "#362f2b", border: "#483f39", input: "#5c5652", sidebar: "#2c2622" },
  },
  sand: {
    label: ["Pasir", "Sand"],
    group: "classic",
    light: { background: "#f3ede2", card: "#fbf8f2", secondary: "#e8dfd0", muted: "#e4dac9", border: "#dbd0bd", input: "#ccc0aa", sidebar: "#f7f3ea", foreground: "#28221a", mutedForeground: "#6d6253", label: "#857867" },
    dark: { background: "#231e17", card: "#2e271f", secondary: "#3e352a", muted: "#352d24", border: "#493e31", input: "#5e503f", sidebar: "#28221a", foreground: "#efe8dc", mutedForeground: "#b7ab98", label: "#9d907d" },
  },
  mocha: {
    label: ["Mocha", "Mocha"],
    group: "classic",
    light: { background: "#f1e9df", card: "#fff4e3", secondary: "#e6dbcd", muted: "#e8daca", border: "#ddcfbe", input: "#d1c1ad", sidebar: "#fff4e3" },
    dark: { background: "#30231a", card: "#392c24", secondary: "#48382e", muted: "#403128", border: "#514034", input: "#665142", sidebar: "#35271d" },
  },
  espresso: {
    label: ["Espresso", "Espresso"],
    group: "classic",
    light: { background: "#eee6dc", card: "#faf5ee", secondary: "#e3d7c8", muted: "#dfd2c2", border: "#d5c6b4", input: "#c5b39e", sidebar: "#f5eee5", foreground: "#251a14", mutedForeground: "#6e5a4d", label: "#877163" },
    dark: { background: "#1b1410", card: "#251c17", secondary: "#342821", muted: "#2c211b", border: "#3f3028", input: "#544136", sidebar: "#201713", foreground: "#f2e7dc", mutedForeground: "#bda99a", label: "#a38d7e" },
  },
  forest: {
    label: ["Hutan", "Forest"],
    group: "classic",
    light: { background: "#e2efe6", card: "#f4f4f4", secondary: "#d2e6da", muted: "#cee4d5", border: "#c7ddcf", input: "#b8d3c1", sidebar: "#f4f4f4" },
    dark: { background: "#123327", card: "#1b3c2e", secondary: "#27493a", muted: "#214032", border: "#2f5443", input: "#3e6654", sidebar: "#173628" },
  },
  ocean: {
    label: ["Laut", "Ocean"],
    group: "classic",
    light: { background: "#deedf3", card: "#f4f4f4", secondary: "#cee5ee", muted: "#c8e1eb", border: "#c2dae5", input: "#b2cedb", sidebar: "#f4f4f4" },
    dark: { background: "#0c2c3c", card: "#143548", secondary: "#1f4458", muted: "#1b3c4e", border: "#2a4f62", input: "#36647a", sidebar: "#113140" },
  },
  plum: {
    label: ["Plum", "Plum"],
    group: "classic",
    light: { background: "#eae3f3", card: "#f4f4f4", secondary: "#dfd4ed", muted: "#daceea", border: "#d5c8e7", input: "#c8b8df", sidebar: "#f4f4f4" },
    dark: { background: "#221836", card: "#2b1f44", secondary: "#382b54", muted: "#30234c", border: "#403360", input: "#514177", sidebar: "#261b3c" },
  },
  crimson: {
    label: ["Bordeaux", "Bordeaux"],
    group: "classic",
    light: { background: "#f3e6ea", card: "#fcf6f8", secondary: "#e9d7dd", muted: "#e5d0d7", border: "#dcc4cc", input: "#ceb2bc", sidebar: "#f8eef1", foreground: "#2b151c", mutedForeground: "#73535e", label: "#8a6874" },
    dark: { background: "#28131b", card: "#331923", secondary: "#442431", muted: "#3b1e29", border: "#512b3a", input: "#68394b", sidebar: "#2e161f", foreground: "#f6e7ec", mutedForeground: "#c6a3b0", label: "#ae8896" },
  },

  /* Tema editor & komunitas populer */
  catppuccin: {
    label: ["Catppuccin", "Catppuccin"],
    group: "editor",
    light: { background: "#eff1f5", card: "#ffffff", secondary: "#e6e9ef", muted: "#dce0e8", border: "#ccd0da", input: "#bcc0cc", sidebar: "#e6e9ef", foreground: "#4c4f69", mutedForeground: "#6c6f85", label: "#7c7f93" },
    dark: { background: "#1e1e2e", card: "#24273a", secondary: "#313244", muted: "#292c3c", border: "#45475a", input: "#585b70", sidebar: "#181825", foreground: "#cdd6f4", mutedForeground: "#a6adc8", label: "#9399b2" },
  },
  tokyo: {
    label: ["Tokyo Night", "Tokyo Night"],
    group: "editor",
    light: { background: "#e1e2e7", card: "#f2f3f7", secondary: "#d5d6db", muted: "#cfd1da", border: "#c4c7d4", input: "#b4b8c8", sidebar: "#e9eaef", foreground: "#343b58", mutedForeground: "#565a6e", label: "#6c7086" },
    dark: { background: "#1a1b26", card: "#24283b", secondary: "#2f3549", muted: "#222638", border: "#3b4261", input: "#4e5678", sidebar: "#16161e", foreground: "#c0caf5", mutedForeground: "#9aa5ce", label: "#787c99" },
  },
  dracula: {
    label: ["Dracula", "Dracula"],
    group: "editor",
    light: { background: "#f2f0f7", card: "#ffffff", secondary: "#e6e2f0", muted: "#dfd9eb", border: "#d2cae3", input: "#c1b7d8", sidebar: "#ece8f4", foreground: "#282a36", mutedForeground: "#5b5e73", label: "#73768d" },
    dark: { background: "#282a36", card: "#313444", secondary: "#44475a", muted: "#383b4d", border: "#4d5066", input: "#6272a4", sidebar: "#21222c", foreground: "#f8f8f2", mutedForeground: "#b6bcd8", label: "#939bc2" },
  },
  nord: {
    label: ["Nord", "Nord"],
    group: "editor",
    light: { background: "#eceff4", card: "#f8f9fb", secondary: "#e5e9f0", muted: "#d8dee9", border: "#cdd5e3", input: "#bcc6d8", sidebar: "#e5e9f0", foreground: "#2e3440", mutedForeground: "#4c566a", label: "#647087" },
    dark: { background: "#2e3440", card: "#3b4252", secondary: "#434c5e", muted: "#353c4a", border: "#4c566a", input: "#5e6a82", sidebar: "#292e39", foreground: "#eceff4", mutedForeground: "#b9c4d6", label: "#99a7bd" },
  },
  gruvbox: {
    label: ["Gruvbox", "Gruvbox"],
    group: "editor",
    light: { background: "#f2e5bc", card: "#fbf1c7", secondary: "#ebdbb2", muted: "#e5d5ad", border: "#d5c4a1", input: "#bdae93", sidebar: "#f5e9c4", foreground: "#3c3836", mutedForeground: "#665c54", label: "#7c6f64" },
    dark: { background: "#282828", card: "#32302f", secondary: "#3c3836", muted: "#353230", border: "#504945", input: "#665c54", sidebar: "#1d2021", foreground: "#ebdbb2", mutedForeground: "#bdae93", label: "#a89984" },
  },
  rosepine: {
    label: ["Rosé Pine", "Rosé Pine"],
    group: "editor",
    light: { background: "#faf4ed", card: "#fffaf3", secondary: "#f2e9e1", muted: "#ede3da", border: "#dfdad9", input: "#cecacd", sidebar: "#f6efe8", foreground: "#575279", mutedForeground: "#797593", label: "#9893a5" },
    dark: { background: "#191724", card: "#1f1d2e", secondary: "#26233a", muted: "#232036", border: "#393552", input: "#524f67", sidebar: "#16141f", foreground: "#e0def4", mutedForeground: "#a8a4c2", label: "#908caa" },
  },
  solarized: {
    label: ["Solarized", "Solarized"],
    group: "editor",
    light: { background: "#eee8d5", card: "#fdf6e3", secondary: "#e4ddc8", muted: "#e1dac4", border: "#d3cbb5", input: "#bfb7a0", sidebar: "#f5efdc", foreground: "#073642", mutedForeground: "#586e75", label: "#657b83" },
    dark: { background: "#002b36", card: "#073642", secondary: "#0f4654", muted: "#0b3d4a", border: "#1a5261", input: "#2a6778", sidebar: "#00232c", foreground: "#eee8d5", mutedForeground: "#93a1a1", label: "#839496" },
  },
  everforest: {
    label: ["Everforest", "Everforest"],
    group: "editor",
    light: { background: "#f3ead3", card: "#fdf6e3", secondary: "#eae0c6", muted: "#e5dabf", border: "#d8ccb0", input: "#c5b99d", sidebar: "#f7efda", foreground: "#5c6a72", mutedForeground: "#708089", label: "#829181" },
    dark: { background: "#2b3339", card: "#323c41", secondary: "#3c474d", muted: "#364147", border: "#475258", input: "#56635f", sidebar: "#262d32", foreground: "#d3c6aa", mutedForeground: "#9da9a0", label: "#859289" },
  },
  kanagawa: {
    label: ["Kanagawa", "Kanagawa"],
    group: "editor",
    light: { background: "#f2ecbc", card: "#f9f5d7", secondary: "#e7dba0", muted: "#e5ddb0", border: "#d5cea3", input: "#c4bd91", sidebar: "#f5efca", foreground: "#545464", mutedForeground: "#716e61", label: "#8a8980" },
    dark: { background: "#1f1f28", card: "#2a2a37", secondary: "#363646", muted: "#2d2d3b", border: "#434357", input: "#54546d", sidebar: "#1a1a22", foreground: "#dcd7ba", mutedForeground: "#a8a48d", label: "#8f8b77" },
  },
  onedark: {
    label: ["One Dark", "One Dark"],
    lightLabel: ["One Light", "One Light"],
    group: "editor",
    light: { background: "#f0f1f4", card: "#fafafa", secondary: "#e5e7ec", muted: "#dfe1e7", border: "#d2d5de", input: "#c1c5d1", sidebar: "#eaecf0", foreground: "#383a42", mutedForeground: "#696c77", label: "#7d808c" },
    dark: { background: "#21252b", card: "#282c34", secondary: "#323842", muted: "#2c313a", border: "#3e4451", input: "#525a6b", sidebar: "#1d2026", foreground: "#abb2bf", mutedForeground: "#8b92a1", label: "#787f8e" },
  },
  github: {
    label: ["GitHub", "GitHub"],
    group: "editor",
    light: { background: "#f6f8fa", card: "#ffffff", secondary: "#eaeef2", muted: "#eef1f4", border: "#d0d7de", input: "#bcc4cc", sidebar: "#f3f5f8", foreground: "#1f2328", mutedForeground: "#59636e", label: "#6e7781" },
    dark: { background: "#0d1117", card: "#161b22", secondary: "#21262d", muted: "#1b2028", border: "#30363d", input: "#484f58", sidebar: "#0b0f14", foreground: "#e6edf3", mutedForeground: "#8d96a0", label: "#7d8590" },
  },
  monokai: {
    label: ["Monokai", "Monokai"],
    group: "editor",
    light: { background: "#f4f3ef", card: "#fcfbf8", secondary: "#e9e7e0", muted: "#e4e2da", border: "#d8d5cb", input: "#c7c3b8", sidebar: "#efeee9", foreground: "#2d2a2e", mutedForeground: "#6a666c", label: "#7f7a81" },
    dark: { background: "#221f22", card: "#2d2a2e", secondary: "#3b373d", muted: "#332f35", border: "#49454b", input: "#5d5860", sidebar: "#1c191c", foreground: "#fcfcfa", mutedForeground: "#b4b0b8", label: "#939293" },
  },
} as const satisfies Record<string, BackgroundDefinition>;

export type Background = keyof typeof BACKGROUNDS;

export interface ThemePreset {
  id: string;
  label: readonly [string, string];
  background: Background;
  accent: AccentName;
}

/** 16 preset tema siap pakai yang memadukan latar dan warna aksen secara serasi. */
export const THEME_PRESETS = [
  { id: "vanta", label: ["Vanta", "Vanta"], background: "navy", accent: "blue" },
  { id: "catppuccin", label: ["Catppuccin", "Catppuccin"], background: "catppuccin", accent: "violet" },
  { id: "tokyo", label: ["Tokyo Night", "Tokyo Night"], background: "tokyo", accent: "indigo" },
  { id: "dracula", label: ["Dracula", "Dracula"], background: "dracula", accent: "purple" },
  { id: "nord", label: ["Nord", "Nord"], background: "nord", accent: "cyan" },
  { id: "gruvbox", label: ["Gruvbox", "Gruvbox"], background: "gruvbox", accent: "amber" },
  { id: "rosepine", label: ["Rosé Pine", "Rosé Pine"], background: "rosepine", accent: "rose" },
  { id: "solarized", label: ["Solarized", "Solarized"], background: "solarized", accent: "teal" },
  { id: "everforest", label: ["Everforest", "Everforest"], background: "everforest", accent: "green" },
  { id: "kanagawa", label: ["Kanagawa", "Kanagawa"], background: "kanagawa", accent: "gold" },
  { id: "onedark", label: ["One Dark", "One Dark"], background: "onedark", accent: "sky" },
  { id: "github", label: ["GitHub", "GitHub"], background: "github", accent: "blue" },
  { id: "monokai", label: ["Monokai", "Monokai"], background: "monokai", accent: "lime" },
  { id: "synthwave", label: ["Synthwave", "Synthwave"], background: "plum", accent: "fuchsia" },
  { id: "oled", label: ["Monokrom", "Monochrome"], background: "black", accent: "mono" },
  { id: "espresso", label: ["Espresso", "Espresso"], background: "espresso", accent: "orange" },
] as const satisfies readonly ThemePreset[];

export type ThemePresetId = (typeof THEME_PRESETS)[number]["id"];

export function isNamedAccent(value: string): value is AccentName {
  return Object.prototype.hasOwnProperty.call(ACCENTS, value);
}

export function normalizeHexColor(value: string): `#${string}` | null {
  const raw = value.trim().replace(/^#/, "");
  if (/^[0-9a-fA-F]{3}$/.test(raw)) {
    const expanded = raw.split("").map((c) => c + c).join("").toLowerCase();
    return `#${expanded}`;
  }
  if (/^[0-9a-fA-F]{6}$/.test(raw)) {
    return `#${raw.toLowerCase()}`;
  }
  return null;
}

export function isKnownAccent(value: string): value is Accent {
  return isNamedAccent(value) || normalizeHexColor(value) !== null;
}

export function relativeLuminance(hex: string): number {
  const clean = hex.replace("#", "");
  const [r, g, b] = [0, 2, 4].map((offset) => {
    const channel = parseInt(clean.slice(offset, offset + 2), 16) / 255;
    return channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function customAccentTokens(hex: `#${string}`, dark: boolean): AccentTokens {
  const primaryForeground = relativeLuminance(hex) > 0.42 ? "#11141c" : "#ffffff";
  if (dark) {
    return {
      primary: hex,
      primaryForeground,
      ring: hex,
      accent: `color-mix(in oklab, ${hex} 28%, var(--background))`,
      accentForeground: `color-mix(in oklab, ${hex} 62%, white)`,
      heroFrom: `color-mix(in oklab, ${hex} 34%, var(--card))`,
    };
  }
  return {
    primary: hex,
    primaryForeground,
    ring: `color-mix(in oklab, ${hex} 82%, white)`,
    accent: `color-mix(in oklab, ${hex} 18%, white)`,
    accentForeground: `color-mix(in oklab, ${hex} 72%, black)`,
    heroFrom: `color-mix(in oklab, ${hex} 20%, white)`,
  };
}

export function accentSwatchColor(value: Accent, dark: boolean): string {
  if (isNamedAccent(value)) {
    const def = ACCENTS[value];
    return dark && "darkColor" in def ? def.darkColor : def.color;
  }
  return value;
}

export function backgroundLabel(key: Background, dark: boolean): readonly [string, string] {
  const b = BACKGROUNDS[key];
  return !dark && "lightLabel" in b ? b.lightLabel : b.label;
}
