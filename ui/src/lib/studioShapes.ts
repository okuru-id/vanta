import { Minus, ArrowRight, MoveHorizontal, ChevronRight, Triangle, Diamond, Pentagon, Hexagon, Octagon, Star, Plus, MessageSquare } from "@lucide/vue";
import { t } from "./i18n";
import type { ShapeKind } from "./studio";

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
    callout: t("Balon percakapan", "Callout"),
  } satisfies Record<ShapeKind, string>;
}

export type DrawingKind = ShapeKind | "rectangle" | "ellipse";
export function drawingLabels() {
  return {
    rectangle: t("Kotak", "Rectangle"),
    ellipse: t("Elips", "Ellipse"),
    ...shapeLabels(),
  } satisfies Record<DrawingKind, string>;
}
