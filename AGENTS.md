# Panduan untuk agent

Arsitektur dan keputusan desain ada di [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Komponen UI

- Selalu pakai komponen **shadcn-vue** dari `ui/src/components/ui/` (Button, Input, Select, Combobox, DropdownMenu, ContextMenu, Table, Switch, Checkbox, Tabs, dll.).
- Jangan pakai elemen bawaan browser untuk kontrol (`<select>`, `<datalist>`, `<input type="checkbox">`, …) dan jangan membuat ulang komponen yang sudah ada.
- Komponen yang belum tersedia ditambahkan dengan CLI shadcn-vue dari folder `ui/`: `npx shadcn-vue@latest add <nama>`, lalu diimpor dari `@/components/ui/<nama>`.
- Perilaku khusus dibuat sebagai komponen pembungkus di `ui/src/components/` (contoh: `GroupPicker.vue` di atas Combobox), bukan dengan mengubah file di `components/ui/`.

## Rilis & Changelog

- **Setiap rilis wajib menambahkan entri changelog** di bagian paling atas [CHANGELOG.md](CHANGELOG.md) sebelum commit dan membuat tag `vX.Y.Z`.
- Gunakan format heading `## [X.Y.Z] - YYYY-MM-DD` dengan subbagian seperlunya (`### Ditambahkan`, `### Diubah`, `### Diperbaiki`), lalu tambahkan tautan pembanding `[X.Y.Z]: https://github.com/okuru-id/vanta/compare/v<prev>...vX.Y.Z` di bagian bawah file.
- Pastikan nomor versi di `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, dan entri terbaru `CHANGELOG.md` sama.
- Verifikasi ekstraksi catatan rilis sebelum mendorong tag dengan `node scripts/extract-changelog.mjs vX.Y.Z` — workflow rilis (`.github/workflows/release-one.yml` dan `scripts/sign-release.mjs`) memakai output ini untuk catatan GitHub Release dan `notes` pada `latest.json`.

## Proses latar & batas waktu perintah

- **Jangan pernah tinggalkan proses latar atau child process menggantung** (mis. `vite`, `npx`, dev server, watcher, atau browser headless) karena membuat sesi/task terlihat terus berjalan tanpa selesai.
- Saat menyalakan server sementara untuk verifikasi dalam skrip, gunakan process group terpisah (`detached: true`, `stdio: "ignore"`), pasang timeout singkat/tegas, dan **wajib hentikan seluruh process group** (`process.kill(-pid, "SIGKILL")` atau `trap`) di blok `finally`/cleanup.
- Sebelum menyelesaikan jawaban, pastikan tidak ada background task atau proses pengujian sementara yang masih berjalan.
