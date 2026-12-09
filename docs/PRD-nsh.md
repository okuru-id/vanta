# PRD: Rebuild Vanta dengan nsh (Native Shell)

- **Status**: Draft v0.1
- **Tanggal**: 2026-12-08
- **Stack baru**: [nsh](https://github.com/longbridge/nsh) (UI TSX + modul Rust `nshm`)
- **Stack lama**: Tauri 2 + Vue 3 + Vite + shadcn-vue + Rust
- **Repo referensi (baca saja)**: `/home/kurob/code/vpn-manager`
- **Workdir baru**: folder terpisah. Jangan ubah repo referensi.

Item bertanda `TBD` belum diputuskan. Konfirmasi item ini sebelum implementasi.

---

## 1. Ringkasan

### 1.1 Masalah

Vanta sekarang memakai Tauri. UI berjalan di WebView sistem (WebKitGTK di Linux, WebView2 di Windows, WKWebView di macOS). Akibatnya:

- Tampilan dan perilaku UI dapat berbeda di setiap OS, karena engine WebView berbeda.
- Di Linux, aplikasi memerlukan `libwebkit2gtk-4.1`, yang besar dan memakai banyak RAM.
- UI tidak terasa seperti aplikasi native.

### 1.2 Solusi

Bangun ulang Vanta dengan nsh. nsh menggambar UI dengan widget native (GTK 4 di Linux, Win32 + Direct2D di Windows, AppKit di macOS). Logika Rust yang sekarang dipakai lagi sebagai modul `nshm`.

### 1.3 Kriteria sukses

1. Semua fitur **Must** di bagian 3 berjalan di Linux dengan perilaku yang sama seperti Vanta Tauri.
2. RAM saat idle (window terbuka, tidak ada koneksi) lebih kecil dari Vanta Tauri. Ukur di mesin yang sama. Target angka: `TBD` setelah pengukuran baseline.
3. Ukuran paket Linux lebih kecil dari `.deb` Tauri yang sekarang.
4. Data pengguna yang sudah ada (`~/.config/vanta/vanta.db`) terbaca tanpa kehilangan data, termasuk data yang terenkripsi dengan master password.
5. Helper root, daemon, dan alur `pkexec`/polkit tetap berfungsi tanpa perubahan perilaku.
6. Tidak ada secret yang tersimpan dalam teks biasa.

---

## 2. Ruang lingkup

### 2.1 Goals

- Port UI dari Vue ke TSX nsh, dengan fitur yang sama.
- Pakai lagi kode Rust dari `src-tauri/src` sebanyak mungkin.
- Rilis pertama: **Linux**. Windows dan macOS menyusul (fase 4).

### 2.2 Non-goals

- Fitur baru. Rebuild ini hanya mengganti stack.
- Desain ulang UI. Ikuti tata letak dan alur yang sekarang.
- Mengubah format database, protokol daemon, atau protokol helper.
- Target iOS, Android, web, GPUI, dan TUI.

---

## 3. Inventaris fitur

Sumber: `README.md` dan `ui/src/components/` di repo referensi. Baca file sumber yang disebut untuk perilaku detail.

| ID | Fitur | Sumber UI (Vue) | Sumber Rust | Prioritas |
|---|---|---|---|---|
| F-01 | Daftar koneksi, tambah, edit, hapus, grup, favorit, filter | `ConnectionTable.vue`, `ConnectionKindPicker.vue`, `GroupPicker.vue` | `profile.rs`, `db.rs` | Must |
| F-02 | Form FortiGate, SSH exit, WireGuard, OpenVPN, NetBird, Tailscale | `FortiForm.vue`, `SshForm.vue`, `WireguardForm.vue`, `OpenvpnForm.vue`, `NetbirdForm.vue`, `TailscaleForm.vue`, `Advanced.vue` | `profile.rs`, `wireguard.rs`, `openvpn.rs`, `netbird.rs`, `tailscale.rs` | Must |
| F-03 | Connect, disconnect, status, auto-reconnect, log | `App.vue` (bar "Active") | `session.rs`, `helper.rs`, `daemon.rs`, `supervise.rs`, `singbox.rs`, `win.rs` | Must |
| F-04 | Install program yang diperlukan (`apt`, skrip resmi) | `ConnectionKindPicker.vue` | `install.rs` | Must |
| F-05 | Master password, lock screen, Lock now | `LockScreen.vue`, `MasterPasswordSettings.vue` | `db.rs` | Must |
| F-06 | System tray: status, Connect, Disconnect all, Show, Quit. Tutup window = sembunyi ke tray | — | `tray.rs` | Must |
| F-07 | Terminal SSH dan lokal: tab, split pane, shortcut, settings, judul tab, Vim help | `SshTerminal.vue`, `SplitTerminal.vue`, `TabStrip.vue`, `TerminalSettings.vue`, `TerminalSshMenu.vue`, `VimHelp.vue` | `ssh.rs`, `pty.rs`, `pty_portable.rs` | Must |
| F-08 | Transfer file SCP | `TransferForm.vue` | `ssh.rs` | Must |
| F-09 | Updater otomatis | `App.vue` | `update.rs` | Must |
| F-10 | Preferences: halaman awal, terminal, VPN default, tampilan, keamanan, shortcut | `SettingRow.vue`, `ShortcutInput.vue`, `SwitchField.vue` | `db.rs` | Must |
| F-11 | Agent ACP: thread, chat streaming, permission, model/opsi, slash command, quota | `AgentChat.vue`, `AgentWorkspace.vue`, `AgentSettings.vue`, `AgentQuota.vue`, `AgentOption.vue`, `AgentMarkdown.vue`, `AgentToolDetail.vue` | `acp.rs`, `agent_versions.rs`, `agent_windows_path.rs` | Should |
| F-12 | Thread files: explorer, editor kode, Git diff, Git blame | `AgentThreadFiles.vue`, `ThreadCodeEditor.vue`, `ThreadLineBlame.vue`, `AgentGit.vue` | `file_editor.rs`, `thread_git.rs`, `thread_line_blame.rs` | Should |
| F-13 | Orkestrator dan task manager | `AgentOrchestratorSettings.vue`, `AgentTasks.vue` | `orchestrator.rs`, `task.rs` | Should |
| F-14 | Overview: status, topologi, route, traffic, peta dunia | `OverviewDashboard.vue`, `LocationMap.vue`, `AgentMap.vue` | `session.rs` | Should |
| F-15 | Files: dua panel lokal + SFTP, editor | `WorkspaceFiles.vue`, `WorkspaceFileEditor.vue` | `sftp.rs`, `workspace.rs` | Should |
| F-16 | Snippets, Vault, SSH keys | `WorkspaceSnippets.vue`, `WorkspaceVault.vue`, `WorkspaceKeys.vue` | `workspace.rs`, `db.rs` | Should |
| F-17 | Footer resource (CPU, RAM) | `ResourceFooter.vue` | `resource_usage.rs` | Should |
| F-18 | Browser agent: buka frontend lokal, pilih elemen, tool browser | `AgentBrowser.vue` | `browser.rs`, `browser_picker.js` | Could |
| F-19 | Pet (kucing dan Codex pets) | `PetChooser.vue`, `CodexPetSprite.vue` | `pets.rs` | Could |
| F-20 | Search (Ctrl+K), i18n (Indonesia dan Inggris) | `App.vue` | `i18n.rs` | Must |

---

## 4. Spesifikasi teknis

### 4.1 Arsitektur target

```
UI (TSX, QuickJS) ──modul nshm──> vanta (user) ──> vanta --via-daemon ──/run/vanta.sock──> vanta --daemon (root)
                                                                                                  └─> vanta --helper ──> openfortivpn / sshuttle / wg-quick / openvpn
```

- Bagian kanan dari `vanta (user)` **tidak berubah**. Salin kode daemon, helper, polkit, dan systemd dari repo referensi.
- Binary yang sama tetap menerima flag `--daemon`, `--helper`, `--sshuttle`, `--via-daemon`, `--via-uac`. Jika nsh tidak mengizinkan `main` sendiri, buat binary helper terpisah (`vanta-helper`). Keputusan: `TBD` setelah spike (fase 0).

### 4.2 Struktur proyek

Buat dengan `nsh init vanta --template mixed`.

```
vanta/
├── App.tsx                 entry, memanggil mount()
├── nsh.json                name, id, version, icon, theme, updater, capabilities
├── src/                    komponen TSX (satu file per komponen Vue lama)
│   └── ui/                 komponen dasar (pengganti shadcn-vue)
├── ext/vanta-native/       crate nshm: semua logika Rust
├── assets/                 ikon, sprite pet
├── locales/                id.json, en.json
└── packaging/linux/        vanta.service, polkit, vanta.desktop
```

### 4.3 Pemetaan Tauri ke nsh

| Tauri | nsh |
|---|---|
| `#[tauri::command]` (±101 command) | Fungsi di `#[module]` dalam crate nshm. Pekerjaan lambat memakai `blocking(...)`. |
| `invoke("nama", args)` | `import { nama } from "vanta/native"` |
| Event `emit`/`listen` (stream log, output terminal, ACP) | `TBD`: cek mekanisme callback atau stream di nshm saat spike |
| `tauri-plugin-updater` | `nsh/updater` + `"updater"` di `nsh.json` |
| `tauri-plugin-opener` | `TBD` (cek API nsh, atau `open`/`xdg-open` dari Rust) |
| `tauri-plugin-dialog` | `TBD` (dialog file native) |
| `tauri-plugin-notification` | `TBD` |
| `tauri-plugin-autostart` | `TBD` (atau tulis file `.desktop` di `~/.config/autostart` dari Rust) |
| `tauri-plugin-single-instance` | `TBD` (atau lock socket lokal dari Rust) |
| Tray (`tray.rs`) | `TBD` (cek `nsh/desktop`) |
| Vue reactivity | `signal`, `computed`, `effect` dari `nsh` |
| shadcn-vue + Tailwind v4 | Komponen dasar sendiri di `src/ui/` + Tailwind theme di `nsh.json` |

### 4.4 Komponen yang memerlukan DOM

nsh tidak punya DOM. Library berikut tidak dapat dipakai langsung:

| Komponen | Library lama | Opsi |
|---|---|---|
| Terminal (F-07, F-08) | `@xterm/xterm` | A: WebView yang hanya berisi xterm.js. B: komponen native dengan `alacritty_terminal` atau `vt100` + render teks nsh. |
| Editor kode (F-12, F-15) | editor berbasis DOM | A: WebView. B: text view native + syntax highlight dari Rust (`syntect` atau `tree-sitter`). |
| Markdown agent (F-11) | render HTML | Parser Markdown di Rust atau TS, lalu render ke komponen native. |
| Browser agent (F-18) | WebView + `browser_picker.js` | WebView nsh (`capabilities.webview`). |
| Peta dunia (F-14) | SVG | `TBD`: cek dukungan canvas/vector di nsh. |

Rekomendasi: mulai dengan opsi A (WebView) untuk terminal dan editor, agar fitur cepat sama. Ganti ke opsi B hanya jika hasil ukur RAM atau performa tidak memenuhi target.

### 4.5 Data dan kompatibilitas

- Pakai path dan skema database yang sama: `~/.config/vanta/vanta.db` (SQLite, mode 600). Salin `db.rs` tanpa mengubah skema.
- Enkripsi tetap XChaCha20-Poly1305 dengan data key yang dibungkus Argon2id (64 MiB, 3 pass).
- Jangan jalankan Vanta Tauri dan Vanta nsh pada waktu yang sama dengan database yang sama. Pakai single-instance lock yang sama, atau tolak start jika instance lain aktif.
- Untuk development, pakai folder config terpisah (misalnya env `VANTA_CONFIG_DIR`) agar data asli aman.

### 4.6 Updater dan migrasi pengguna

- nsh memakai kunci dan format manifest sendiri (`nsh keygen`, `nsh update-manifest`). Format ini tidak sama dengan `latest.json` Tauri.
- Langkah migrasi:
  1. Buat kunci baru: `nsh keygen keys/update`. Simpan private key sebagai secret GitHub baru. **Jangan** ganti atau hapus `TAURI_SIGNING_PRIVATE_KEY` yang lama.
  2. Rilis satu versi Tauri terakhir ("jembatan"). Versi ini menginstal paket nsh pertama.
  3. Setelah itu, semua update memakai `nsh/updater`.
- Detail versi jembatan: `TBD`.

### 4.7 Keamanan

- Semua aturan validasi helper tetap sama (penolakan PreUp/PostUp WireGuard, direktif OpenVPN berbahaya, dan lain-lain). Salin test dari repo referensi.
- Isi `capabilities` di `nsh.json` dengan daftar host yang diperlukan saja (GitHub Releases untuk updater, `localhost` untuk WebView).
- Askpass SSH tetap memakai socket lokal dengan token sekali pakai.
- Periksa sumber setiap crate nshm pihak ketiga dan perubahan `nsh.lock`, karena kode ini berjalan dengan izin aplikasi.

### 4.8 Platform dan build

- Linux: GTK 4.14 atau lebih baru. Konfirmasi distro target (`TBD`: Ubuntu 24.04+?). Ubuntu 22.04 tidak punya GTK 4.14.
- Paket: `nsh package --target linux` membuat `.tar.gz`. Vanta memerlukan `.deb` (untuk daemon systemd, polkit, dependency `openfortivpn` dan `pkexec`). Buat skrip `scripts/build-deb.sh` yang membungkus hasil `nsh package` menjadi `.deb`.
- CI: GitHub Actions dengan test Rust (`cargo test`), `nsh test`, `nsh check`, lalu build paket.

---

## 5. Fase kerja

### Fase 0: Spike (wajib sebelum fase lain)

Buat prototipe kecil. Jawab setiap item `TBD` di bagian 4.3 dan 4.4:

1. Window + tray + single instance + tutup ke tray.
2. Satu modul nshm yang memanggil fungsi Rust async dan mengirim stream data (log) ke TSX.
3. Terminal lokal (PTY) dengan WebView + xterm.js. Ukur RAM.
4. Dialog file, notifikasi, buka URL, autostart.
5. Binary yang sama dapat berjalan sebagai `--daemon`/`--helper`.

**Hasil**: dokumen singkat `docs/SPIKE.md` dengan jawaban, angka RAM, dan keputusan Go/No-go.

### Fase 1: Inti VPN (Linux)

F-01 s.d. F-06, F-09, F-10, F-20. Hasil: aplikasi VPN yang dapat dipakai sehari-hari.

### Fase 2: Terminal dan SSH

F-07, F-08, F-15, F-16.

### Fase 3: Agent

F-11 s.d. F-14, F-17, F-18, F-19.

### Fase 4: Windows dan macOS

Port `daemon_windows.rs`, `win.rs`, `singbox.rs`, alur UAC, dan bundle macOS. Tanda tangan dan notarisasi macOS.

---

## 6. Kriteria penerimaan umum

- Setiap fitur yang diport punya perilaku yang sama dengan versi Tauri. Bandingkan dengan README dan kode di repo referensi.
- `cargo test` di `ext/vanta-native` lulus, termasuk semua test yang disalin dari `src-tauri`.
- Tidak ada panic atau freeze UI saat connect, disconnect, dan auto-reconnect (50 siklus).
- Terminal dapat menjalankan `vim`, `top`, dan `htop` dengan benar, termasuk resize dan split.
- Database dari Vanta Tauri versi terakhir terbuka tanpa error, dengan dan tanpa master password.
- Dukungan bahasa Indonesia dan Inggris lengkap.

---

## 7. Risiko

| Risiko | Dampak | Mitigasi |
|---|---|---|
| nsh masih versi 0.x (v0.8.1). API dapat berubah. | Kerja ulang | Kunci versi nsh. Bungkus API nsh di satu lapisan `src/platform/`. |
| Fitur desktop (tray, dialog, autostart) tidak tersedia di nsh | Fitur Must hilang | Spike fase 0. Implementasi di Rust jika perlu. |
| Terminal/editor di WebView menghapus keuntungan RAM | Target RAM tidak tercapai | Ukur di fase 0. Siapkan opsi B. |
| GTK 4.14+ tidak ada di distro lama | Pengguna lama tidak dapat upgrade | Tentukan distro minimum. Pertahankan versi Tauri untuk distro lama jika perlu. |
| Updater berbeda format | Pengguna terjebak di versi lama | Rilis jembatan (bagian 4.6). |
| Ekosistem nsh masih muda | Komponen UI harus dibuat sendiri | Buat set komponen dasar di fase 1. |

---

## 8. Pertanyaan terbuka

1. Distro Linux minimum yang didukung?
2. Nama paket dan app id: tetap `vanta` / `id.okuru.vanta`, atau nama baru selama masa transisi?
3. Repo baru, atau branch di repo `okuru-id/vanta`?
4. Target angka RAM dan ukuran paket?
5. Apakah fitur Could (browser agent, pet) wajib ada di rilis pertama?
