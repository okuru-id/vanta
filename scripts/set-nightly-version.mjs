// Hitung atau terapkan versi SemVer nightly ke tauri.conf.json, Cargo.toml, dan Cargo.lock.
// Pakai:
//   node scripts/set-nightly-version.mjs --print <YYYYMMDD> <runNumber>
//   node scripts/set-nightly-version.mjs <version>
import { readFileSync, writeFileSync } from "node:fs";

const confUrl = new URL("../src-tauri/tauri.conf.json", import.meta.url);
const cargoUrl = new URL("../src-tauri/Cargo.toml", import.meta.url);
const lockUrl = new URL("../src-tauri/Cargo.lock", import.meta.url);

const args = process.argv.slice(2);
if (args[0] === "--print") {
  const date = args[1] || new Date().toISOString().slice(0, 10).replaceAll("-", "");
  const run = args[2] || "1";
  const { version } = JSON.parse(readFileSync(confUrl, "utf8"));
  const match = /^(\d+)\.(\d+)\.(\d+)/.exec(version);
  if (!match) throw new Error(`Versi tidak valid di tauri.conf.json: ${version}`);
  const [, major, minor, patch] = match;
  console.log(`${major}.${minor}.${Number(patch) + 1}-nightly.${date}.${run}`);
  process.exit(0);
}

const nextVersion = args[0];
if (!nextVersion || !/^\d+\.\d+\.\d+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$/.test(nextVersion)) {
  throw new Error(`Format versi SemVer tidak valid: ${nextVersion ?? "(kosong)"}`);
}

// 1. src-tauri/tauri.conf.json
const conf = JSON.parse(readFileSync(confUrl, "utf8"));
conf.version = nextVersion;
writeFileSync(confUrl, JSON.stringify(conf, null, 2) + "\n");

// 2. src-tauri/Cargo.toml ([package] version)
const cargo = readFileSync(cargoUrl, "utf8");
const updatedCargo = cargo.replace(
  /(\[package\][\s\S]*?\bversion\s*=\s*")[^"]+(")/,
  `$1${nextVersion}$2`,
);
if (updatedCargo === cargo) throw new Error("Gagal memperbarui version di src-tauri/Cargo.toml");
writeFileSync(cargoUrl, updatedCargo);

// 3. src-tauri/Cargo.lock (paket utama "vanta")
const lock = readFileSync(lockUrl, "utf8");
const updatedLock = lock.replace(
  /(name\s*=\s*"vanta"\r?\nversion\s*=\s*")[^"]+(")/,
  `$1${nextVersion}$2`,
);
if (updatedLock === lock) throw new Error("Gagal memperbarui version vanta di src-tauri/Cargo.lock");
writeFileSync(lockUrl, updatedLock);

console.log(`Versi build diatur ke ${nextVersion}`);
