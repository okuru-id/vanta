# Panduan untuk agent

Arsitektur dan keputusan desain ada di [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Komponen UI

- Selalu pakai komponen **shadcn-vue** dari `ui/src/components/ui/` (Button, Input, Select, Combobox, DropdownMenu, ContextMenu, Table, Switch, Checkbox, Tabs, dll.).
- Jangan pakai elemen bawaan browser untuk kontrol (`<select>`, `<datalist>`, `<input type="checkbox">`, …) dan jangan membuat ulang komponen yang sudah ada.
- Komponen yang belum tersedia ditambahkan dengan CLI shadcn-vue dari folder `ui/`: `npx shadcn-vue@latest add <nama>`, lalu diimpor dari `@/components/ui/<nama>`.
- Perilaku khusus dibuat sebagai komponen pembungkus di `ui/src/components/` (contoh: `GroupPicker.vue` di atas Combobox), bukan dengan mengubah file di `components/ui/`.
