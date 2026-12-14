import { ref } from "vue";
import catalog from "./googleFonts.json";

interface GoogleFont {
  name: string;
  weights: string;
  mono: boolean;
}

export const googleFonts = new Map<string, GoogleFont>((catalog as [string, string, boolean][]).map(([name, weights, mono]) => [
  `google:${name}`,
  { name, weights, mono },
]));

export const googleFontStatus = ref<"idle" | "loading" | "error">("idle");
let stylesheet: HTMLLinkElement | undefined;
let selectedFont: GoogleFont | undefined;

export function loadGoogleFont(font: GoogleFont | undefined, retry = false) {
  if (!retry && selectedFont === font) return;
  selectedFont = font;
  stylesheet?.remove();
  stylesheet = undefined;
  googleFontStatus.value = "idle";
  if (!font) return;

  const url = new URL("https://fonts.googleapis.com/css2");
  url.searchParams.set("family", `${font.name}:wght@${font.weights}`);
  url.searchParams.set("display", "swap");

  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = url.href;
  link.referrerPolicy = "no-referrer";
  link.onload = async () => {
    try {
      if (stylesheet !== link) return;
      await document.fonts.load(`16px ${JSON.stringify(font.name)}`);
      if (stylesheet === link) googleFontStatus.value = "idle";
    } catch {
      if (stylesheet === link) googleFontStatus.value = "error";
    }
  };
  link.onerror = () => {
    if (stylesheet === link) googleFontStatus.value = "error";
  };
  stylesheet = link;
  googleFontStatus.value = "loading";
  document.head.append(link);
}
