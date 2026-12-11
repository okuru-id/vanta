// Tanda tangani paket rilis dan buat latest.json untuk pembaruan di dalam aplikasi.
// Pakai: TAURI_SIGNING_PRIVATE_KEY=… node scripts/sign-release.mjs <folder paket>
// Hanya paket yang ada di folder yang ditandatangani: setiap OS dirilis sendiri (lihat release-one.yml).
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { extractChangelog } from "./extract-changelog.mjs";

const { version, plugins } = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const dir = process.argv[2];
const mac = `vanta_${version}_universal.app.tar.gz`;
const PACKAGES = {
  "linux-x86_64-deb": `vanta_${version}_amd64.deb`,
  "windows-x86_64-nsis": `vanta_${version}_x64-setup.exe`,
  "darwin-x86_64-app": mac,
  "darwin-aarch64-app": mac,
};

/** ID kunci dari public key atau tanda tangan minisign: byte 2–9 di baris kedua. */
const keyId = (encoded) =>
  Buffer.from(Buffer.from(encoded, "base64").toString().split("\n")[1], "base64").subarray(2, 10).toString("hex");

const signatures = {};
const present = Object.entries(PACKAGES).filter(([, name]) => existsSync(join(dir, name)));
if (!present.length) throw new Error(`Tidak ada paket ${version} di ${dir}`);
for (const name of new Set(present.map(([, name]) => name))) {
  const file = join(dir, name);
  execFileSync("cargo", ["tauri", "signer", "sign", "--app-version", version, file], { stdio: ["ignore", "ignore", "inherit"] });
  signatures[name] = readFileSync(`${file}.sig`, "utf8").trim();
  // Kunci yang salah membuat semua aplikasi menolak pembaruan, jadi hentikan rilisnya.
  if (keyId(signatures[name]) !== keyId(plugins.updater.pubkey)) {
    throw new Error("Private key tidak cocok dengan pubkey di tauri.conf.json");
  }
}

const url = (name) => `https://github.com/okuru-id/vanta/releases/download/v${version}/${name}`;
const platforms = Object.fromEntries(
  present.map(([target, name]) => [target, { signature: signatures[name], url: url(name) }]),
);
const changelogPath = new URL("../CHANGELOG.md", import.meta.url);
const notes = existsSync(changelogPath) ? extractChangelog(readFileSync(changelogPath, "utf8"), version)?.trim() : null;
const manifest = { version, ...(notes ? { notes } : {}), platforms };
writeFileSync(join(dir, "latest.json"), JSON.stringify(manifest, null, 2) + "\n");
console.log(`latest.json untuk ${version}: ${Object.keys(platforms).join(", ")}`);
