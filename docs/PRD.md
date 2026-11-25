# PRD: OpenFortie GUI (VPN Client untuk Ubuntu Desktop)

- **Status**: Draft v0.1 untuk review
- **Tanggal**: 2026-11-21
- **Platform**: Ubuntu Desktop, didistribusikan sebagai paket `.deb`
- **Stack**: Tauri (frontend web + backend Rust)
- **Target MVP**: 1–2 bulan

Item bertanda `TBD` belum diputuskan dan perlu konfirmasi sebelum implementasi.

---

## 1. Executive Summary

- **Problem Statement**: Pengguna Linux yang perlu terhubung ke FortiGate SSL VPN harus mengandalkan CLI atau tool pihak ketiga yang tidak ramah pengguna, sehingga koneksi, status, dan troubleshooting sulit dilakukan tanpa pengetahuan teknis mendalam.
- **Proposed Solution**: Aplikasi desktop Tauri untuk Ubuntu yang memberi antarmuka grafis untuk menyimpan profil VPN, menghubungkan/memutuskan koneksi, dan melihat status serta log, dengan paket instalasi `.deb`.
- **Success Criteria** (target usulan, perlu dikonfirmasi):
  1. Koneksi ke FortiGate SSL VPN berhasil pada ≥ 95% percobaan di jaringan uji (dari 100 percobaan berturut-turut).
  2. Waktu dari klik "Connect" sampai status "Connected" ≤ 10 detik pada kondisi jaringan normal.
  3. Instalasi `sudo apt install ./openfortie_*.deb` selesai tanpa error di Ubuntu LTS target (TBD: 22.04 / 24.04).
  4. Pemutusan koneksi membersihkan route dan interface TUN tanpa meninggalkan konfigurasi jaringan yang rusak (0 kasus dari 50 siklus connect/disconnect).
  5. Tidak ada password atau kredensial tersimpan dalam bentuk plaintext.

---

## 2. User Experience & Functionality

### 2.1 User Personas

- **Pengguna umum Ubuntu**: karyawan atau mahasiswa yang perlu VPN kantor/kampus, tidak nyaman dengan terminal.
- **Admin IT / power user**: membutuhkan beberapa profil, log detail, dan opsi konfigurasi lanjutan.

### 2.2 User Stories

| ID | User Story | Prioritas |
|----|-----------|-----------|
| US-01 | As a pengguna, I want menyimpan profil koneksi (host, port, username) so that saya tidak perlu mengetik ulang setiap kali connect. | Must |
| US-02 | As a pengguna, I want connect dan disconnect dengan satu tombol so that koneksi VPN mudah dikendalikan. | Must |
| US-03 | As a pengguna, I want melihat status koneksi (Disconnected / Connecting / Connected / Error) so that saya tahu kondisi VPN saat ini. | Must |
| US-04 | As a pengguna, I want memasukkan password saat connect dan memilih menyimpannya di keyring sistem so that tidak perlu login ulang setiap saat. | Must |
| US-05 | As a pengguna, I want menerima notifikasi desktop saat status berubah so that saya tahu jika VPN putus. | Should |
| US-06 | As a pengguna, I want melihat log koneksi di dalam aplikasi so that bisa troubleshoot kegagalan. | Should |
| US-07 | As a pengguna, I want menyalin log ke clipboard atau mengekspornya ke file so that bisa dilampirkan ke tiket IT. | Should |
| US-08 | As a pengguna, I want mengatur opsi lanjutan (trusted certificate, DNS, routing) per profil so that cocok dengan kebijakan jaringan saya. | Could |
| US-09 | As a pengguna, I want aplikasi berjalan di system tray so that bisa connect cepat tanpa membuka jendela utama. | Could |
| US-10 | As a pengguna, I want mengimpor file config openfortivpn yang sudah ada (mis. `/etc/openfortivpn/vpn-kit-config`) so that tidak perlu mengisi ulang host, port, username, dan trusted-cert. | Must |

### 2.3 Acceptance Criteria

**US-01 Simpan profil**
- [ ] Pengguna dapat membuat, mengubah, dan menghapus profil.
- [ ] Validasi: host wajib diisi, port default 443 dan harus berada di rentang 1–65535.
- [ ] Profil tersimpan di file konfigurasi lokal dan bertahan setelah aplikasi ditutup.

**US-02 Connect / disconnect**
- [ ] Tombol Connect hanya aktif saat status Disconnected.
- [ ] Tombol Disconnect hanya aktif saat status Connecting atau Connected.
- [ ] Disconnect mengembalikan status ke Disconnected dalam ≤ 5 detik.

**US-03 Status**
- [ ] Status ditampilkan sesuai state machine (lihat Bagian 4.3).
- [ ] Status Error menampilkan pesan yang dapat dibaca manusia, bukan stack trace mentah.

**US-04 Kredensial**
- [ ] Password disimpan hanya melalui Secret Service / GNOME Keyring atau KWallet (TBD: pilih salah satu atau keduanya lewat crate `keyring`).
- [ ] Jika keyring tidak tersedia, aplikasi meminta password setiap connect dan tidak menyimpannya ke disk.
- [ ] Password tidak pernah muncul di log.

**US-05 Notifikasi**
- [ ] Notifikasi muncul saat status berpindah ke Connected atau Error/terputus.

**US-06 & US-07 Log**
- [ ] Log menampilkan minimal timestamp, level, dan pesan.
- [ ] Password, token, dan cookie disensor di log.
- [ ] Ekspor log menghasilkan file `.txt` dengan informasi yang sama seperti tampilan.

**US-08 Opsi lanjutan**
- [ ] Opsi yang didukung dan default-nya didefinisikan pada spesifikasi terpisah (TBD).

**US-09 Tray**
- [ ] Ikon tray menampilkan status dan menyediakan menu Connect/Disconnect/Quit.

**US-10 Impor config openfortivpn**
- [ ] Aplikasi membaca file config format openfortivpn (`key = value`, baris `#` diabaikan) dan membuat profil darinya.
- [ ] Key yang dipetakan: `host`, `port` (default 443), `username`, `trusted-cert`, `set-routes`, `set-dns`, `pppd-use-peerdns`. Key lain yang tidak dikenal ditampilkan sebagai peringatan, tidak diam-diam diabaikan.
- [ ] Nilai `trusted-cert` (SHA256 fingerprint) disimpan di profil dan dipakai untuk verifikasi sertifikat server; koneksi ditolak jika fingerprint berbeda.
- [ ] Jika file berisi `password`, aplikasi menawarkan memindahkannya ke keyring lalu menghapus baris password dari file hasil salinan. File asli di `/etc` tidak diubah tanpa izin eksplisit.
- [ ] Impor dari `/etc/openfortivpn/` membutuhkan izin baca; jika file hanya bisa dibaca root, aplikasi meminta autentikasi melalui polkit.
- [ ] Peringatan ditampilkan jika file config yang dipakai berisi password dalam teks biasa dan izin file lebih longgar dari `600`.

### 2.4 User Flow Utama

1. Buka aplikasi → daftar profil kosong → "Tambah profil".
2. Isi host, port, username → Simpan.
3. Pilih profil → klik Connect → jika belum ada password tersimpan, aplikasi meminta password.
4. Status berubah Connecting → Connected.
5. Klik Disconnect → status kembali Disconnected.
6. Jika gagal: status Error dengan ringkasan penyebab dan tautan ke log.

### 2.5 Non-Goals (MVP)

- Bukan client untuk protokol VPN selain FortiGate SSL VPN (IPsec, WireGuard, dsb.).
- Bukan aplikasi untuk Windows atau macOS.
- Tidak ada dukungan 2FA interaktif yang kompleks di MVP (TBD: hanya jika FortiGate target memakai OTP sederhana).
- Tidak ada sinkronisasi profil ke cloud.
- Tidak ada pengelolaan server atau konfigurasi sisi FortiGate.
- Tidak ada auto-update di MVP; pembaruan dilakukan dengan memasang `.deb` baru.

---

## 3. AI System Requirements

Tidak berlaku untuk MVP. Fitur berbasis AI tidak termasuk dalam cakupan.

---

## 4. Technical Specifications

### 4.1 Arsitektur

```
┌──────────────────────────────┐
│  Frontend (Tauri webview)    │  UI: profil, status, log
│  HTML/JS (framework TBD)     │
└──────────────┬───────────────┘
               │ Tauri commands / events (IPC)
┌──────────────▼───────────────┐
│  Core Rust (app process)     │  state machine, profil, log, keyring
└──────────────┬───────────────┘
               │ IPC lokal (Unix socket / D-Bus, TBD)
┌──────────────▼───────────────┐
│  Privileged helper (root)    │  membuka tunnel, set route/DNS
│  dijalankan via polkit       │
└──────────────┬───────────────┘
               │
        TUN interface ↔ FortiGate SSL VPN
```

**Keputusan yang perlu dikonfirmasi (TBD):**
- **Implementasi protokol**: (a) memanggil binary `openfortivpn` sebagai child process, atau (b) implementasi protokol SSL VPN langsung di Rust. Rekomendasi: (a) untuk MVP karena lebih cepat dan teruji; (b) dipertimbangkan setelah MVP.
- **Privilege**: koneksi VPN membutuhkan akses root untuk TUN dan routing. Rekomendasi: helper kecil yang diotorisasi via polkit, bukan aplikasi berjalan sebagai root.

### 4.2 Komponen

| Komponen | Tanggung jawab |
|----------|----------------|
| Frontend | Render UI, validasi input, menerima event status |
| Core (Rust) | Manajemen profil, state machine, log, integrasi keyring, IPC ke helper |
| Helper (Rust, root) | Menjalankan/menghentikan tunnel, membersihkan route saat disconnect |
| Packaging | Membuat `.deb` lewat Tauri bundler; pasang file `.policy` polkit dan unit/service bila diperlukan |

### 4.3 State Machine Koneksi

```
Disconnected --connect--> Connecting --ok--> Connected
Connecting --fail/timeout--> Error
Connected --disconnect / link drop--> Disconnecting --> Disconnected
Error --retry/reset--> Disconnected
```

Timeout Connecting: 30 detik (usulan, TBD).

### 4.4 Integrasi

- **FortiGate SSL VPN**: endpoint login HTTPS pada host/port profil; detail autentikasi dan 2FA TBD.
- **Keyring**: Secret Service API (GNOME Keyring / KWallet) melalui crate Rust.
- **Polkit**: aksi `connect`/`disconnect` didaftarkan dengan policy yang meminta autentikasi admin sekali per sesi (TBD: apakah cukup `auth_admin_keep`).
- **Notifikasi**: notifikasi desktop Freedesktop.
- **Penyimpanan konfigurasi**: `~/.config/openfortie/profiles.json` (tanpa password).
- **Format config openfortivpn** (referensi impor, US-10):

| Key | Tipe | Perilaku di OpenFortie |
|-----|------|------------------------|
| `host` | string | Host profil (wajib) |
| `port` | integer | Port VPN; default 443 |
| `username` | string | Username login |
| `password` | string | Tidak disimpan di profil; dipindahkan ke keyring |
| `trusted-cert` | SHA256 hex | Pin sertifikat server |
| `set-routes` | 0/1 | Pasang route dari server; default 1 |
| `set-dns` | 0/1 | Pasang DNS dari server; default 1 |
| `pppd-use-peerdns` | 0/1 | Dipakai jika koneksi memakai pppd; tidak relevan di mode TUN, dicatat sebagai peringatan (TBD) |

### 4.5 Keamanan & Privasi

- Password hanya di keyring; tidak di file konfigurasi, log, atau memori lebih lama dari yang diperlukan.
- Helper root menerima perintah hanya dari proses yang lolos pemeriksaan polkit; input profil divalidasi sebelum dipakai di argumen proses.
- Sertifikat server diverifikasi secara default. Opsi melewati verifikasi (jika ada) harus eksplisit dan memberi peringatan.
- Log dan ekspor log tidak boleh memuat password, cookie sesi, atau token.
- Config yang ada di contoh (`/etc/openfortivpn/vpn-kit-config`) memuat password dalam teks biasa. Ini risiko yang harus dihindari: password tidak boleh disimpan dalam bentuk ini oleh aplikasi, dan pengguna harus diberi tahu jika menemukannya.
- Trusted-cert wajib didukung dan diperiksa saat koneksi, bukan hanya disimpan. Ini mencegah MITM pada koneksi pertama dan setelahnya.
- Data yang disimpan lokal hanya profil (host, port, username). Tidak ada telemetri di MVP.
- Compliance: TBD (tergantung kebijakan organisasi pengguna).

### 4.6 Platform & Build

- Target: Ubuntu LTS terbaru yang didukung (TBD: 22.04 dan/atau 24.04), arsitektur amd64.
- Dependensi runtime: `libwebkit2gtk-4.1` (atau versi yang disyaratkan Tauri), `openfortivpn` (jika opsi 4.1a dipilih), polkit.
- Output: `openfortie_<versi>_amd64.deb`.
- Kualitas kode: `cargo clippy` bersih, `cargo test` untuk logika core dan state machine.

---

## 5. Risiko & Roadmap

### 5.1 Roadmap

| Fase | Cakupan | Target |
|------|---------|--------|
| **MVP** | US-01 s/d US-04, paket `.deb` terpasang dan berjalan di Ubuntu target | Minggu 1–8 |
| **v1.1** | US-05 (notifikasi), US-06 & US-07 (log & ekspor), perbaikan dari uji pengguna | Setelah MVP |
| **v2.0** | US-08 & US-09 (opsi lanjutan, tray), evaluasi implementasi protokol native di Rust | Setelah v1.1 |

Pembagian minggu MVP (usulan):
- Minggu 1–2: skeleton Tauri, daftar profil, penyimpanan konfigurasi.
- Minggu 3–4: helper root + polkit, connect/disconnect dasar.
- Minggu 5: state machine, status, keyring.
- Minggu 6: penanganan error, timeout, pembersihan route.
- Minggu 7: paket `.deb`, uji instalasi di Ubuntu target.
- Minggu 8: uji beta internal, perbaikan bug.

### 5.2 Risiko Teknis

| Risiko | Dampak | Mitigasi |
|--------|--------|----------|
| Perubahan protokol atau versi FortiGate memutus koneksi | Connect gagal | Uji dengan versi FortiGate target; pin versi `openfortivpn` yang diuji |
| Ketergantungan pada `openfortivpn` (binary eksternal) | Versi tidak cocok atau tidak tersedia di repo Ubuntu | Bundel atau tetapkan versi minimum dalam dependensi `.deb` |
| Helper root salah membersihkan route/DNS | Jaringan pengguna rusak setelah disconnect | Catat perubahan yang dibuat; rollback saat disconnect dan saat startup |
| Polkit policy terlalu longgar | Eskalasi hak akses | Review policy; hanya izinkan aksi yang didefinisikan |
| Kebocoran kredensial di log | Kredensial terekspos | Filter/sensor di satu lapisan logging; test otomatis untuk pola password |
| Konflik dengan NetworkManager | Koneksi tidak stabil | Uji dengan NetworkManager aktif; dokumentasikan batasan |
| Tauri/WebKitGTK berbeda versi di tiap Ubuntu | UI tidak tampil | Uji di 22.04 dan 24.04 sebelum rilis |
| Timeline 1–2 bulan ketat untuk helper root + polkit | MVP terlambat | Potong cakupan ke US-01 s/d US-04 jika perlu |

### 5.3 Pertanyaan Terbuka

1. Apakah target FortiGate memakai 2FA (OTP/token)? Jika ya, bagaimana alur input-nya?
2. Apakah `openfortivpn` diizinkan sebagai dependensi, atau harus implementasi sendiri?
3. Ubuntu LTS mana yang wajib didukung?
4. Apakah ada kebutuhan lisensi tertentu (misalnya GPL dari `openfortivpn`) untuk distribusi `.deb`?
5. Siapa pengguna awal (internal, komunitas, publik)?
6. Frontend framework mana yang dipilih (React, Svelte, Vue, atau vanilla)?
7. Dari contoh config: apakah `vpn-kit-config` harus tetap menjadi sumber yang dipakai `openfortivpn` secara langsung (dengan password dikeluarkan), atau OpenFortie menjadi satu-satunya sumber konfigurasi?
8. Apakah `set-routes` dan `set-dns` = 1 selalu diinginkan, atau perlu bisa diubah per profil? (Usulan: per profil, default ikut config.)
