import { writeFile } from "node:fs/promises";

const response = await fetch("https://fonts.google.com/metadata/fonts", {
  signal: AbortSignal.timeout(30_000),
});
if (!response.ok) throw new Error(`Google Fonts catalog returned HTTP ${response.status}`);

const { familyMetadataList } = await response.json();
const fonts = familyMetadataList
  .sort((a, b) => a.popularity - b.popularity || a.family.localeCompare(b.family))
  .flatMap(({ family, category, fonts, axes }) => {
    const upright = Object.keys(fonts).filter((style) => /^\d+$/.test(style)).map(Number);
    if (!upright.length) return [];

    const weight = axes.find(({ tag }) => tag === "wght");
    const weights = weight && weight.min < weight.max ? `${weight.min}..${weight.max}` : upright.join(";");
    return [[family, weights, category === "Monospace"]];
  });
if (!fonts.length) throw new Error("Google Fonts catalog has no font families with upright styles");

// Keep one compact entry per line so the snapshot is easy to review when refreshed.
const output = `[\n${fonts.map((entry) => `  ${JSON.stringify(entry)}`).join(",\n")}\n]\n`;
await writeFile(new URL("../ui/src/lib/googleFonts.json", import.meta.url), output);
console.log(`Saved ${fonts.length} Google Fonts families.`);
