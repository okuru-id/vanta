import { Monitor, Smartphone, Tablet, Tag, Bookmark, Ribbon, MessageSquareMore, Minus, ArrowRight, MoveHorizontal, ChevronRight, Triangle, Diamond, Pentagon, Hexagon, Octagon, Star, Plus, MessageSquare } from "@lucide/vue";
import { t } from "./i18n";
import { layer, type AutoLayout, type Box, type Layer, type ShapeKind } from "./studio";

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

// UI elements start with a label in Auto Layout, so they resize well and code export
// recognizes buttons and badges. A card is a frame, so layers drawn on it nest inside.
type UiElement = { kind: "group" | "frame"; width: number; height: number; layer: Partial<Layer>; text?: Partial<Layer> };
const centered: AutoLayout = { direction: "x", gap: 8, paddingX: 12, paddingY: 0, justify: "center", align: "center", wrap: false };
const elements = {
  button: { kind: "group", width: 120, height: 40, layer: { radius: 8, fill: "#4f46e5", autoLayout: centered },
    text: { fontSize: 14, fontWeight: 600, fill: "#ffffff" } },
  badge: { kind: "group", width: 64, height: 24, layer: { radius: 9999, fill: "#0f766e", autoLayout: { ...centered, paddingX: 8 } },
    text: { fontSize: 12, fontWeight: 600, fill: "#ffffff" } },
  input: { kind: "group", width: 240, height: 40, layer: { radius: 6, fill: "#ffffff", stroke: { width: 1, color: "#94a3b8", style: "solid" },
    autoLayout: { ...centered, justify: "start" } }, text: { fontSize: 14, fill: "#64748b" } },
  card: { kind: "frame", width: 280, height: 180, layer: { radius: 16, fill: "#ffffff",
    shadow: { x: 0, y: 4, blur: 16, color: "#0f172a", opacity: 15 } } },
} satisfies Record<string, UiElement>;

export type DrawingKind = ShapeKind | "rectangle" | "ellipse" | "frame" | "text" | keyof typeof elements;
export const shapeKeys: Partial<Record<DrawingKind, string>> = { rectangle: "R", ellipse: "O", line: "L", arrow: "Shift+L" };
export function isUi(kind: DrawingKind): kind is keyof typeof elements {
  return Object.prototype.hasOwnProperty.call(elements, kind);
}
export function drawingKind(kind: DrawingKind) {
  return isUi(kind) ? elements[kind].kind : kind;
}
export function drawingRadius(kind: DrawingKind) {
  return isUi(kind) ? elements[kind].layer.radius : 0;
}
// Size used when the canvas is clicked instead of dragged.
export function shapeSize(kind: DrawingKind) {
  const { width, height } = isUi(kind) ? elements[kind] : layer(kind, "", 0, 0);
  return { width, height };
}
export function drawingLabels() {
  return {
    button: t("Tombol", "Button"),
    badge: "Badge",
    input: "Input",
    card: t("Kartu", "Card"),
    rectangle: t("Kotak", "Rectangle"),
    ellipse: t("Elips", "Ellipse"),
    frame: "Frame",
    text: t("Teks", "Text"),
    ...shapeLabels(),
  } satisfies Record<DrawingKind, string>;
}
export function createDrawing(kind: DrawingKind, box: Box, parent?: string): Layer[] {
  const label = drawingLabels()[kind];
  const item = { ...layer(drawingKind(kind), label, 0, 0, parent), ...box };
  if (kind === "rectangle") item.radius = 0;
  if (!isUi(kind)) return [item];
  const element: UiElement = elements[kind];
  Object.assign(item, structuredClone(element.layer));
  if (!element.text) return [item];
  const text = kind === "input" ? "Placeholder" : label;
  return [item, { ...layer("text", text, 0, 0, item.id), widthMode: "hug", heightMode: "hug", ...element.text }];
}

export const framePresets = [["Mobile", 390, 844, Smartphone], ["Tablet", 768, 1024, Tablet], ["Desktop", 1440, 900, Monitor]] as const;
