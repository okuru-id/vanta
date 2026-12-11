// Ekstrak catatan rilis untuk versi/tag tertentu dari CHANGELOG.md.
// Pakai: node scripts/extract-changelog.mjs <v0.1.38|0.1.38> [path/to/CHANGELOG.md]
// Keluar dengan kode 0 dan mencetak isi changelog ke stdout bila ditemukan; kode 1 bila tidak ada.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const escapeRegExp = (value) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * Ekstrak seksi changelog untuk satu versi (mis. "v0.1.38" atau "0.1.38").
 * Mengembalikan null bila seksi tidak ditemukan atau kosong.
 */
export function extractChangelog(markdown, versionOrTag) {
  const version = String(versionOrTag ?? "").trim().replace(/^v/i, "");
  if (!version) return null;

  const lines = String(markdown ?? "").replace(/\r\n/g, "\n").split("\n");
  const escaped = escapeRegExp(version);
  const headingRe = new RegExp(`^##\\s+(?:\\[${escaped}\\]|${escaped})(?:\\s|$)`);
  const startIndex = lines.findIndex((line) => headingRe.test(line.trim()));
  if (startIndex === -1) return null;

  const bodyLines = [];
  for (let i = startIndex + 1; i < lines.length; i++) {
    const line = lines[i];
    if (/^##\s+/.test(line)) break;
    if (/^---\s*$/.test(line)) break;
    if (/^\[[^\]]+\]:\s+\S+/.test(line)) break;
    bodyLines.push(line);
  }

  const body = bodyLines.join("\n").trim();
  if (!body) return null;

  const linkRe = new RegExp(`^\\[${escaped}\\]:\\s*(\\S+)`, "m");
  const linkMatch = String(markdown).match(linkRe);
  if (linkMatch?.[1]) {
    return `${body}\n\n**Full Changelog**: ${linkMatch[1]}\n`;
  }
  return `${body}\n`;
}

const isMain = process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1];
if (isMain) {
  const [versionOrTag, fileArg] = process.argv.slice(2);
  if (!versionOrTag) {
    console.error("Pakai: node scripts/extract-changelog.mjs <versi|tag> [CHANGELOG.md]");
    process.exit(1);
  }
  const changelogPath = fileArg || new URL("../CHANGELOG.md", import.meta.url);
  let content = "";
  try {
    content = readFileSync(changelogPath, "utf8");
  } catch (err) {
    console.error(`Gagal membaca ${changelogPath}: ${err.message}`);
    process.exit(1);
  }
  const notes = extractChangelog(content, versionOrTag);
  if (!notes) {
    console.error(`Changelog untuk ${versionOrTag} tidak ditemukan di CHANGELOG.md`);
    process.exit(1);
  }
  process.stdout.write(notes);
}
