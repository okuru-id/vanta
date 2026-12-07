// Gabungkan platform dari latest.json baru ke latest.json yang sudah ada di rilis.
// Pakai: node scripts/merge-latest.mjs <baru.json> <lama.json>          → cetak hasil gabungan
//        node scripts/merge-latest.mjs --check <baru.json> <rilis.json> → gagal bila platform baru hilang
import { readFileSync } from "node:fs";

const args = process.argv.slice(2);
const check = args[0] === "--check";
const [newFile, oldFile] = check ? args.slice(1) : args;
const read = (file) => {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
};
const next = read(newFile);
const old = read(oldFile);
// latest.json dari versi lain tidak digabung.
const platforms = old?.version === next.version ? old.platforms : {};

if (check) {
  const missing = Object.entries(next.platforms).filter(([target, p]) => platforms[target]?.signature !== p.signature);
  if (missing.length) {
    console.error(`Platform belum ada di latest.json: ${missing.map(([target]) => target).join(", ")}`);
    process.exit(1);
  }
} else {
  console.log(JSON.stringify({ ...next, platforms: { ...platforms, ...next.platforms } }, null, 2));
}
