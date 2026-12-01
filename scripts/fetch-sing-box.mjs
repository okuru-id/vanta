// Unduh sing-box untuk installer Windows. Versi dan checksum dikunci: format config-nya sering
// berubah, dan program ini dijalankan sebagai admin. Saat menaikkan versi, jalankan juga
// `SING_BOX=/path/sing-box cargo test -- --ignored sing_box` dengan versi yang sama.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const VERSION = "1.14.6";
const SHA256 = "c298c9c295d320ac838aa284a36121cd6f1450feb6768b56fa4ed59f0d24517b";

const name = `sing-box-${VERSION}-windows-amd64`;
const out = join(dirname(fileURLToPath(import.meta.url)), "../src-tauri/windows/sing-box");
const zip = join(out, `${name}.zip`);

const res = await fetch(`https://github.com/SagerNet/sing-box/releases/download/v${VERSION}/${name}.zip`);
if (!res.ok) throw new Error(`Unduhan sing-box gagal: HTTP ${res.status}`);
const data = Buffer.from(await res.arrayBuffer());
const hash = createHash("sha256").update(data).digest("hex");
if (hash !== SHA256) throw new Error(`Checksum sing-box tidak cocok: ${hash}`);

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
writeFileSync(zip, data);
// tar bawaan Windows bisa membuka zip; tar milik Git Bash tidak, jadi path-nya ditulis lengkap.
if (process.platform === "win32") execFileSync(join(process.env.SystemRoot, "System32", "tar.exe"), ["-xf", zip, "-C", out]);
else execFileSync("unzip", ["-q", zip, "-d", out]);
for (const file of ["sing-box.exe", "LICENSE"]) copyFileSync(join(out, name, file), join(out, file));
rmSync(zip);
rmSync(join(out, name), { recursive: true });
console.log(`sing-box ${VERSION} siap di ${out}`);
