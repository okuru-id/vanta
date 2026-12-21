import { Monitor, Smartphone, Tablet, Tag, Bookmark, Ribbon, MessageSquareMore, Minus, ArrowRight, MoveHorizontal, ChevronRight, Triangle, Diamond, Pentagon, Hexagon, Octagon, Star, Plus, MessageSquare } from "@lucide/vue";
import { t } from "./i18n";
import type { Layer, ShapeKind } from "./studio";

export const shapeIcons = {
  line: Minus,
  arrow: ArrowRight,
  doubleArrow: MoveHorizontal,
  chevron: ChevronRight,
  triangle: Triangle,
  diamond: Diamond,
  pentagon: Pentagon,
  hexagon: Hexagon,
  octagon: Octagon,
  star: Star,
  cross: Plus,
  tooltip: MessageSquareMore,
  tag: Tag,
  bookmark: Bookmark,
  ribbon: Ribbon,
  callout: MessageSquare,
};

export function shapeLabels() {
  return {
    line: t("Garis", "Line"),
    arrow: t("Panah", "Arrow"),
    doubleArrow: t("Panah ganda", "Double arrow"),
    chevron: t("Chevron", "Chevron"),
    triangle: t("Segitiga", "Triangle"),
    diamond: t("Belah ketupat", "Diamond"),
    pentagon: t("Segi lima", "Pentagon"),
    hexagon: t("Segi enam", "Hexagon"),
    octagon: t("Segi delapan", "Octagon"),
    star: t("Bintang", "Star"),
    cross: t("Tanda plus", "Plus"),
    tooltip: t("Petunjuk", "Tooltip"),
    tag: t("Label", "Tag"),
    bookmark: t("Penanda", "Bookmark"),
    ribbon: t("Pita", "Ribbon"),
    callout: t("Balon percakapan", "Callout"),
  } satisfies Record<ShapeKind, string>;
}

// Keep UI presets as ordinary rectangles so their paint and corners remain editable.
export const presets = {
  button: { radius: 8, fill: "#4f46e5" },
  pill: { radius: 9999, fill: "#14b8a6" },
  input: { radius: 6, fill: "#ffffff", stroke: { width: 1, color: "#94a3b8", style: "solid" } },
  card: { radius: 16, fill: "#ffffff", shadow: { x: 0, y: 4, blur: 16, color: "#0f172a", opacity: 15 } },
} satisfies Record<string, Partial<Layer>>;

export type DrawingKind = ShapeKind | "rectangle" | "ellipse" | keyof typeof presets;
export function drawingKind(kind: DrawingKind) {
  return isPreset(kind) ? "rectangle" : kind;
}
export function isPreset(kind: DrawingKind): kind is keyof typeof presets {
  return Object.hasOwnProperty.call(presets, kind);
}
export function drawingLabels() {
  return {
    button: t("Tombol", "Button"),
    pill: t("Kapsul", "Pill"),
    input: t("Kolom input", "Input field"),
    card: t("Kartu", "Card"),
    rectangle: t("Kotak", "Rectangle"),
    ellipse: t("Elips", "Ellipse"),
    ...shapeLabels(),
  } satisfies Record<DrawingKind, string>;
}

export const framePresets = [["Mobile", 390, 844, Smartphone], ["Tablet", 768, 1024, Tablet], ["Desktop", 1440, 900, Monitor]] as const;
