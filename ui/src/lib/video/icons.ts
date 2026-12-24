// Emoji digambar dari satu set ikon (Fluent Emoji), bukan font sistem, supaya sama di semua OS.
// `?raw` menjaga TypeScript tidak memeriksa JSON 8 MB; berkasnya baru dimuat saat menu Video dibuka.
type IconSet = { icons: Record<string, { body: string; width?: number; height?: number }>; aliases?: Record<string, { parent: string }>; width?: number; height?: number };
let data: Promise<[IconSet, Record<string, string>]> | undefined;
const cache = new Map<string, HTMLImageElement>();

export async function loadIcons(list: string[]) {
  data ??= Promise.all([import("@iconify-json/fluent-emoji-flat/icons.json?raw"), import("@iconify-json/fluent-emoji-flat/chars.json?raw")])
    .then(([icons, chars]) => [JSON.parse(icons.default), JSON.parse(chars.default)]);
  const [set, chars] = await data;
  await Promise.all(list.filter(emoji => !cache.has(emoji)).map(async emoji => {
    const codes = [...emoji].map(c => c.codePointAt(0)!.toString(16)), plain = codes.filter(c => c !== "fe0f");
    const name = chars[codes.join("-")] || chars[plain.join("-")] || chars[plain[0]] || "sparkles";
    const icon = set.icons[name] || set.icons[set.aliases?.[name]?.parent ?? ""] || set.icons.sparkles;
    const image = new Image();
    image.src = "data:image/svg+xml," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="768" height="768" viewBox="0 0 ${icon.width || set.width || 16} ${icon.height || set.height || 16}">${icon.body}</svg>`);
    await image.decode();
    cache.set(emoji, image);
  }));
  return cache;
}
