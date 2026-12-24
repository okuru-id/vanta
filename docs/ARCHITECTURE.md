# Arsitektur: Vanta Multi-VPN Lintas Platform

- **Status**: Draft v0.1 untuk review
- **Tanggal**: 2026-11-25
- **Melengkapi**: [PRD.md](PRD.md) (MVP FortiGate di Ubuntu)
- **Target**: banyak tipe VPN, di Linux, Windows, dan macOS

Item bertanda `TBD` belum diputuskan.

---

## 1. Tujuan

1. Satu aplikasi untuk banyak tipe koneksi. Prioritas setelah FortiGate: **Tailscale, WireGuard, NetBird**. Berikutnya: OpenConnect (Cisco AnyConnect, Palo Alto GlobalProtect, Pulse), OpenVPN, dan exit lewat SSH.
2. Berjalan di Linux, Windows, dan macOS dengan satu basis kode.
3. Pengguna awam tidak bingung: satu daftar koneksi, form sesuai tipe, status semua koneksi terlihat sekaligus.
4. Hak admin diberikan sekali saat instalasi, tidak setiap Connect.

**Bukan tujuan (untuk saat ini):** aplikasi mobile, server VPN, macOS Network Extension (lihat §8).

## 2. Kondisi Saat Ini

```
UI (Vue) ──IPC Tauri──> vanta (user) ──pkexec──> vanta --helper (root) ──> openfortivpn
                                          ──pkexec──> vanta --sshuttle (root) ──> sshuttle
                                          ──────────> tailscale CLI (user/operator)
```

Yang khusus Linux dan harus diganti:

| Bagian | Lokasi | Pengganti |
|---|---|---|
| `pkexec` + polkit | `vpn.rs`, `sshexit.rs`, `tailscale.rs`, `profile.rs` | Daemon (§3) |
| `libc::kill`, `PKEXEC_UID`, `getpwuid` | `helper.rs` | Lapisan OS di daemon |
| Path tetap `/usr/bin/...`, `/var/lib/vanta` | `helper.rs`, `tailscale.rs` | Pencarian lewat PATH + lokasi per OS |
| `XDG_CONFIG_HOME`, `~/.config` | `profile.rs`, `tailscale.rs` | Path API Tauri / crate `dirs` |
| `xdg-open` | `tailscale.rs` | `tauri-plugin-opener` |
| Operator Tailscale | `tailscale.rs` | Hanya di Linux; Windows/macOS tidak perlu |

Yang sudah lintas platform: Tauri, Vue UI, crate `keyring` (Secret Service / Credential Manager / Keychain).

### 2.1 Siklus hidup WebView di Linux

Proses Rust memiliki tray, sesi VPN, koneksi ke daemon, dan status jendela utama. Saat login dengan `--hidden`, Rust menjalankan tray tanpa membuat WebView. Pengecualian berlaku untuk pembukaan pertama setelah pembaruan. Menu tray, permintaan dari instance kedua, atau klik notifikasi membuka jendela dengan konfigurasi Tauri yang sama.

Setelah dua menit di tray, Vue memeriksa apakah halaman dapat dipulihkan, menunggu penulisan SQLite, dan memeriksa ulang keadaan UI. Rust memeriksa visibilitas jendela, sesi ACP, terminal, dialog kata sandi, akses HP, dan Telegram sebelum melepas jendela. Selama ada pekerjaan aktif, draf, tab editor, atau tampilan yang perlu dipertahankan, UI tetap terpasang. Vue mengulangi pemeriksaan setiap 30 detik. Minimize biasa tidak memulai proses ini.

`src-tauri/src/desktop.rs` menyimpan ukuran jendela, status maksimisasi, menu terakhir, dan tujuan notifikasi di memori proses. Setelah Vue memasang listener, `main_ready` mengambil tujuan yang tertunda. Daftar thread dan pengaturan dimuat dari SQLite. Status VPN dibaca kembali dari Rust. Untuk koneksi yang dikelola helper, waktu awal koneksi ikut dikirim agar durasi tidak terhitung ulang saat membuka jendela. Saat jendela tidak ada, tray menangani notifikasi perubahan status koneksi.

Melepas jendela terakhir tidak menghentikan proses Rust. Perintah keluar dari tray dan restart pembaruan tetap mengakhiri proses. WebKitGTK dapat mempertahankan proses jaringan bersama setelah renderer dilepas.

Panel Agent, jendela browser terpisah, dan Browser Proxy memakai `AgentBrowser.vue`. Setelah 60 detik di latar belakang, `browserIdle.ts` melepas WebView native milik tab yang aman dimuat ulang. Tab terpilih tetap aktif selama terlihat atau diperlukan oleh pekerjaan agent. Navigasi, perintah browser, DevTools, pemutaran media, dan perubahan isian yang terdeteksi menunda pelepasan. Jika halaman gagal menjawab pemeriksaan, WebView tetap hidup.

Daftar tab, pilihan aktif, dan URL terakhir termasuk perubahan rute SPA tetap tersimpan. Saat tab ditampilkan atau tool membutuhkan halamannya, Vanta membuat ulang WebView dari URL tersebut. Riwayat mundur/maju dan status JavaScript halaman yang dilepas tidak dipulihkan. Pemeriksaan isian hanya menyimpan penanda perubahan di halaman, tanpa menyalin nilai isian.

Pada Linux, Vanta menonaktifkan preferensi WebKitGTK `PreferPageRenderingUpdatesNear60FPS` jika tersedia, agar pembaruan halaman dapat mengikuti laju layar. Di Wayland, GTK 3 dapat kehilangan informasi waktu frame saat menerima buffer EGL dan menggambar pada 60 Hz. Jika saat aplikasi dimulai ada monitor aktif dengan laju minimal 90 Hz, Vanta memakai memori bersama untuk mengirim frame WebKit ke GTK. Pilihan ini berlaku untuk seluruh proses, termasuk tab browser dan jendela yang dibuka kembali dari tray.

Penyalinan frame dapat menambah beban CPU, terutama pada resolusi tinggi. Untuk mempertahankan transport bawaan, jalankan Vanta dengan `WEBKIT_DMABUF_RENDERER_FORCE_SHM=0`. Vanta menghormati nilai yang sudah diatur pengguna dan tidak meneruskan nilai yang ditambahkannya sendiri ke terminal atau agent.

### 2.2 Sesi agent dan riwayat thread

Membuka riwayat atau membuat thread kosong hanya memuat data lokal. Pengiriman pesan pertama, tombol Hubungkan agent, dan pemilihan profil atau model dapat memulai CLI lewat ACP. Thread baru dengan tugas awal dan worker yang dijadwalkan tetap langsung berjalan. Setelah proses berhenti, sesi baru menerima ringkasan percakapan lokal lewat pesan berikutnya. Status internal CLI sebelumnya tidak dipulihkan.

Di luar thread terpilih dan induknya, workspace menyimpan paling banyak satu chat yang aman dilepas (termasuk paling banyak satu sesi CLI idle). Batas idle sesi CLI adalah 30 detik dan batas chat tanpa sesi adalah 45 detik. Pemeriksaan berjalan saat berpindah thread dan setiap 15 detik. Pekerjaan aktif, permintaan izin, draf, antrean, dan sesi lain yang masih diperlukan dikecualikan. Sebelum melepas chat, workspace menunggu penyimpanan riwayat dan proposal lalu memeriksa kembali status sesi.

Di Linux dengan glibc, proses desktop menetapkan ambang `mmap` sebesar 128 KiB dan `trim` 64 KiB sebelum GTK dan Tauri berjalan, serta memangkas heap (`malloc_trim(0)`) saat jendela disembunyikan atau dilepas. Proses anak WebKitGTK dibatasi lewat `MemoryPressureSettings` (batas 128 MiB, konservatif 60%, ketat 80%, tanpa `kill_threshold`), `JSC_forceRAMSize=128 MiB`, `JSC_aggressiveHeapThresholdInMB=48`, `JSC_useJIT=0` (hemat sekitar 70 MiB saat agent aktif, dengan JavaScript lebih lambat; jalankan dengan `JSC_useJIT=1` untuk mengaktifkannya kembali), `JSC_useFTLJIT=0`, serta batas 1 thread painting Skia agar total penggunaan RAM tetap rendah (~100 MB+ PSS) tanpa mematikan akselerasi GPU. Bila tidak ada layar aktif yang tersambung ke NVIDIA, EGL diarahkan ke Mesa lewat `__EGL_VENDOR_LIBRARY_FILENAMES` agar driver NVIDIA tidak ikut dimuat. Daemon, CLI, dan proses anak terminal/agent tidak mewarisi variabel env WebKit tersebut.

Saat menyusun indeks riwayat, Rust hanya memeriksa keberadaan gambar pada entri tool besar yang formatnya dikenali. Detail lengkap tetap tersedia saat dibuka.

Panel konteks sesi menampilkan pemakaian dan batas konteks yang dilaporkan agent melalui ACP. Rasio cache hanya memakai giliran yang melaporkan input dan pembacaan cache. Vanta memperkirakan kategori dari teks yang terlihat saat giliran selesai (sekitar empat karakter per token), membatasi jumlahnya sesuai pemakaian yang dilaporkan, dan menandai sisanya sebagai tidak terperinci. Saat konteks menyusut atau perintah peringkasan berhasil, perhitungan kategori dimulai ulang.

Statistik detail hanya disimpan di memori selama sesi ACP. Grafik menampilkan 40 giliran terakhir. Tampilan Raw dan ekspor JSON memuat angka penggunaan, kategori, dan data hingga 128 giliran terakhir tanpa isi pesan, perintah, atau lampiran.

Retensi riwayat agent (`db::trim_agent_history`) menjaga database tetap kecil walau percakapan panjang menyimpan banyak payload tool. Tiap thread menyimpan 50 entri terbaru apa adanya; entri yang lebih lama dan lebih dari 4 KiB diringkas permanen — tool menjadi kartu (metadata, perintah, kode keluar, tanpa gambar/diff/keluaran), pikiran menjadi 160 karakter, dan teks user/agent dipotong 4 KiB dengan penanda `[…]`. Indeks entri tidak berubah sehingga navigasi, kutipan, dan halaman riwayat tetap valid. Retensi otomatis mati secara bawaan; bila `vanta-history-auto-trim` diaktifkan, retensi berjalan di latar belakang saat database terbuka (paling sering sekali seminggu, ditandai di `meta` `history-trim`). Retensi juga bisa dijalankan manual lewat Pengaturan → Keamanan → Backup database (`chat_history_trim`), yang setelahnya melakukan `VACUUM`.

Pemulihan database (`db::restore_from`) membongkar, memvalidasi, dan memigrasikan backup di folder sementara sebelum menyentuh database aktif. Database lama disimpan sebagai `vanta-before-restore-<waktu>.db` di folder konfigurasi (3 terakhir), lalu file ditukar dengan rename. Bila penggantinya gagal dibuka, database lama dipasang kembali. Salinan yang belum terenkripsi dihapus saat master password dipasang.

Pemeriksaan versi CLI, autentikasi, dan kuota agy di desktop berbagi satu antrean agar proses pemeriksaan berat berjalan bergiliran. UI desktop membaca kuota melalui `account/rateLimits/read` pada `codex app-server` dengan akun profil yang dipilih. Tombol muat ulang melewati cache UI. Klien terminal membaca kuota Codex dari log sesi.

## 3. Arsitektur Target

```
┌──────────── user ─────────────┐        ┌──────────── root / SYSTEM ────────────┐
│ UI (Vue)                      │        │ vanta-daemon                     │
│   │ IPC Tauri                 │        │   ├─ Session manager (status, retry)  │
│ vanta (app)              │ IPC    │   ├─ Provider: FortiGate / OpenConnect│
│   ├─ Profil + keyring         │◄──────►│   ├─ Provider: WireGuard              │
│   ├─ Tray                     │ lokal  │   ├─ Provider: OpenVPN                │
│   └─ Provider tanpa root      │        │   ├─ Provider: SSH exit               │
│       (Tailscale CLI)         │        │   └─ Lapisan OS (proses, sinyal, path)│
└───────────────────────────────┘        └───────────────────────────────────────┘
```

### 3.1 Daemon

| OS | Bentuk | IPC | Instalasi |
|---|---|---|---|
| Linux | systemd service | Unix socket `/run/vanta.sock` | Paket `.deb`/`.rpm` |
| Windows | Windows Service | Named pipe `\\.\pipe\vanta` | `.msi` |
| macOS | LaunchDaemon (`SMAppService`) | Unix socket | `.dmg` |

- **Protokol**: JSON per baris (sama dengan helper sekarang), versi di pesan pertama.
- **Otorisasi**: daemon hanya menerima user lokal yang sedang login. Linux/macOS memakai `SO_PEERCRED`/`getpeereid`, Windows memakai ACL named pipe. Socket hanya bisa dibuka user dalam grup `vanta` (Linux/macOS) atau user interaktif (Windows).
- **Rahasia** (password, auth key) dikirim per Connect lewat IPC dan tidak pernah disimpan daemon. Rahasia tetap disimpan di sisi app (vanta.db milik user).
- **Validasi input** tetap di daemon (seperti `Profile::validate` sekarang). Daemon tidak pernah menjalankan string shell.
- Daemon hidup terus, jadi state status dan reconnect pindah ke daemon. App hanya menampilkan. Menutup app tidak memutus VPN.

### 3.2 Provider

```rust
trait Provider {
    fn kind(&self) -> Kind;
    fn validate(&self, p: &Profile) -> Result<(), String>;
    fn connect(&self, p: &Profile, secret: Option<Secret>, ev: EventSink) -> Result<Session, String>;
    fn disconnect(&self, s: &Session);
    fn import(text: &str) -> Option<Profile>; // deteksi format file
    fn supported(os: Os) -> bool;
}
```

`EventSink` mengirim status (`Connecting`, `Connected`, `Reconnecting`, ...) dan baris log. State machine dan reconnect otomatis (`vpn.rs` sekarang) dipindah ke Session manager agar dipakai semua provider.

### 3.3 Model data

```jsonc
// profiles.json (versi 2)
{
  "version": 2,
  "profiles": [
    {
      "id": "p123", "name": "Kantor", "kind": "fortigate",
      "auto_reconnect": true, "full_tunnel": false,
      "fortigate": { "host": "vpn.example.com", "port": 443, "username": "u", "trusted_certs": [] }
    },
    { "id": "p456", "name": "Tailnet kerja", "kind": "tailscale",
      "tailscale": { "account_id": "6b64", "exit_node": "", "accept_routes": true } }
  ]
}
```

- Field umum di atas, field khusus tipe di objek bernama sesuai `kind`.
- **Migrasi**: file versi 1 (tanpa `version`) dibaca sebagai profil FortiGate; field `ssh_*` dipecah menjadi profil `ssh_exit` terpisah; `tailscale.json` menjadi satu profil `tailscale`.
- Rahasia di tabel `secrets` (vanta.db, mode 600) dengan kunci `<id>`; rahasia lama di keyring dipindah ke tabel saat pertama dibaca.

## 4. Mesin VPN per Tipe

| Tipe | Mesin | Linux | Windows | macOS | Catatan |
|---|---|---|---|---|---|
| FortiGate | `openconnect --protocol=fortinet` | ✅ | ✅ | ✅ | Mesin utama lintas OS |
| FortiGate | `openfortivpn` | ✅ | ❌ | ✅ | Opsi di Linux (kompatibilitas) |
| Cisco / Palo Alto / Pulse | `openconnect` | ✅ | ✅ | ✅ | Satu provider, `--protocol` berbeda |
| WireGuard | `boringtun` / `wireguard-go` | ✅ | ✅ wintun | ✅ utun | Atau `wireguard-tools` di Linux |
| OpenVPN | `openvpn` | ✅ | ✅ | ✅ | Windows: driver ovpn-dco/tap |
| Tailscale | CLI `tailscale` | ✅ | ✅ | ✅ | Tanpa daemon kita; path CLI per OS |
| NetBird | CLI `netbird` (`up`/`down`/`status --json`) | ✅ | ✅ | ✅ | Punya service sendiri seperti Tailscale; provider mesh berbasis CLI. `TBD`: apakah CLI butuh root di Linux |
| Exit SSH | `sshuttle` | ✅ | ❌ | ✅ | Disembunyikan di Windows |

- Mesin dibundel bersama installer di Windows/macOS; di Linux memakai paket distro (dependensi `.deb`).
- Route dan DNS diserahkan ke mesin (`vpnc-script` untuk openconnect, `wg-quick`/konfigurasi daemon untuk WireGuard), bukan ditulis sendiri per OS.

`TBD`: versi openconnect minimum untuk protokol fortinet yang stabil; lisensi bundel (openconnect LGPL, OpenVPN GPLv2) untuk installer Windows/macOS.

## 5. UI/UX

```
┌ Sidebar ───────────────┐┌────────────────────────────────────────┐
│ ● Kantor   [FortiGate] ││ ● Kantor terhubung · ● Tailnet kerja   │ ← bar status semua koneksi
│ ○ Rumah    [WireGuard] │├────────────────────────────────────────┤
│ ● Tailnet  [Tailscale] ││ Form sesuai tipe                        │
│ ○ VPS      [Exit SSH]  ││ [Connect] [Disconnect]                  │
│ + Tambah koneksi       ││ ▸ Lanjutan                              │
│ ⤓ Impor file…          ││ Log (bisa difilter per koneksi)         │
└────────────────────────┘└────────────────────────────────────────┘
```

1. **Satu daftar koneksi** dengan label tipe; tab VPN/sshuttle/Tailscale dihapus.
2. **Tambah koneksi**: pilih tipe dari kartu berikon dengan satu kalimat penjelasan, lalu form tipe itu.
3. **Impor file**: tipe dideteksi otomatis (`.ovpn`, WireGuard `.conf`, config openfortivpn).
4. **Bar status** selalu terlihat, berisi semua koneksi aktif.
5. **Aturan bentrok**: hanya satu koneksi full-tunnel / exit node aktif. Menyalakan yang kedua memunculkan konfirmasi.
6. **Opsi teknis** (`set-routes`, `pppd-use-peerdns`, dll.) masuk ke bagian "Lanjutan" dengan label bahasa biasa.
7. **Error di kartu koneksi yang bersangkutan**, bukan banner global.
8. **Proses lama** punya spinner dan tombol Batal.
9. **Dua bahasa: Indonesia dan Inggris** (teks ditulis berpasangan di tempat dipakai: `t("…", "…")` di UI dan `tr`/`trf!` di Rust, tanpa file terjemahan; UI mengirim bahasa ke backend lewat `set_locale`). Bahasa mengikuti sistem, bisa diganti di pengaturan. Semua label dalam satu bahasa per tampilan, tidak campur.
10. Tombol Hapus hanya ada di satu tempat dan selalu minta konfirmasi.
11. Tailscale: default "Terima subnet routes" menyala; tampilkan subnet yang tersedia; perubahan langsung diterapkan dengan `tailscale set` saat sudah terhubung.
12. **Komponen UI selalu dari shadcn-vue** (`ui/src/components/ui/`): Select, Combobox, DropdownMenu, Switch, dll. Tidak memakai elemen bawaan browser seperti `<select>`, `<datalist>`, atau checkbox HTML. Komponen yang belum ada ditambahkan dengan `npx shadcn-vue@latest add <nama>`; perilaku khusus dibungkus di komponen sendiri (mis. `GroupPicker.vue`).

### Tanya Agent dari terminal

Di Linux, `shell_ssh_target` memeriksa grup proses latar depan PTY saat pengguna membuka panel Agent. Untuk SSH manual dan `gcloud compute ssh`, identitas tujuan berasal dari argumen koneksi yang dipilih. Alias instans OpenSSH membantu membedakan VM saat proyek atau zona tidak disebutkan. Koneksi lewat menu SSH memakai identitas profil. Setiap tujuan memiliki folder lokal tersendiri di bawah `SSH/` pada direktori data aplikasi. Thread lama di folder bersama tetap tersimpan.

Agent tetap berjalan lokal. Konteks menyertakan tujuan, tab, panel, dan sesi. Direktori remote dari OSC 7 hanya menjadi petunjuk jika nama host sesuai. Panel ditutup saat sesi atau tujuan berubah. Saat pengguna membuka kembali panel setelah keluar dari SSH, pemilihan thread kembali mengikuti direktori shell lokal.

### Vanta Studio

[Lihat roadmap Vanta Studio](VANTA_STUDIO_ROADMAP.md) untuk status fitur dan rencana ekspor serta impor.

Tombol Studio di toolbar Agent membuka editor untuk proyek aktif. Semua thread dalam proyek memakai dokumen SQLite yang sama melalui `useDb` dengan kunci `vanta-studio-v2:<proyek>`. Dokumen memuat file, halaman, layer, dan gaya bersama. Proyek lama tanpa `styles` dibuka dengan pustaka gaya kosong. Posisi kanvas, seleksi, serta riwayat undo dan redo dikelola per halaman selama sesi editor.

Studio menampilkan chat **Agent** di kiri, kanvas di tengah, dan panel desain di kanan. Tab **Layer** memuat file, halaman, dan daftar layer. **Pustaka**, **Desain**, dan **Prototipe** tersedia di panel yang sama. Jika lebar ruang kerja kurang dari 906 piksel, panel berpindah ke bawah kanvas dan chat tersedia di tab **Agent**.

Tombol **Fokus kanvas** (`Ctrl`/`⌘` + `\`) menyembunyikan kedua panel tanpa melepas chat atau mengubah ukuran tersimpan. Mengedit teks menampilkan panel kembali.

Frame, teks, dan semua bentuk memakai alur yang sama di `drawShape`: seret untuk menentukan ukuran, klik untuk ukuran bawaan, atau tekan `Enter` untuk menaruhnya di tengah. `StudioShapePicker.vue` dipakai menu toolbar dan palet yang disematkan. Elemen UI di `studioShapes.ts` (Tombol, Badge, Input) dibuat sebagai grup Auto Layout berisi teks sehingga ekspor kode mengenali Tombol dan Badge. Kartu berupa frame. Mengeklik teks tunggal di dalam grup Auto Layout memilih grupnya; `Ctrl`/`⌘` + klik atau klik dua kali memilih teks.

Seret pembatas atau fokuskan pembatas dan gunakan tombol panah untuk mengubah ukuran panel. Klik dua kali untuk memulihkan ukuran awal. `StudioPanels.vue` menyimpan lebar panel kiri dan kanan dalam piksel dan tinggi panel bawah dalam persen secara terpisah melalui `useDb("vanta-studio-panel")`.

Nama frame, komponen, varian, dan instance disembunyikan di kanvas secara bawaan, termasuk pada proyek lama. Nama tetap tersedia di panel **Layer**. Sakelar **Pengaturan kanvas → Nama frame dan komponen** menyimpan pilihan per proyek di `vanta-studio-options:<proyek>` melalui `showNames`. Di tab **Prototipe**, ikon putar tetap menandai frame awal.

Pustaka mengindeks komponen utama dari layer di semua file proyek. Setiap varian memiliki ID layer sendiri dan berbagi ID keluarga dengan varian lain. Instance menunjuk ke ID komponen utama dan menyimpan perubahan lokal. Identitas anak (`slot`) mempertahankan teks khusus ketika pengguna mengganti varian. Salinan layer terakhir tetap tersedia jika sumber dihapus. Pengguna bisa memilih **Lepas instance** untuk mengedit salinan tersebut.

`ui/src/lib/studioLibrary.ts` menerapkan gaya warna dan tipografi sebelum menghitung ulang Auto Layout. Komponen yang dipakai di dalam komponen lain diperbarui lebih dahulu. Mengedit atribut warna atau tipografi secara langsung melepas kaitan gaya terkait pada layer tersebut. Perintah **Perbarui dari pilihan** di tab **Pustaka** mengubah gaya bersama di seluruh proyek.

`AgentWorkspace.vue` memakai `Teleport` untuk menampilkan chat thread aktif di panel kiri atau tab **Agent**. Draf, antrean, dan sesi tetap tersedia saat berganti tab. Chat Studio menerima tugas proyek, desain, atau keduanya sesuai izin sesi. Tugas kode yang tidak memerlukan desain dapat langsung berjalan tanpa memanggil MCP Studio. Permintaan khusus desain tidak mengubah file proyek. Tinjauan visual tetap hanya-baca.

Setiap pesan lokal dari panel ini mengikat `requestId` ke proyek, file, halaman, dan ID layer terpilih saat pengguna menekan **Kirim**. Mengganti seleksi setelah itu tidak mengalihkan permintaan yang sedang berjalan atau mengantre. Jika layer sudah dihapus, `studio_read` menandainya sebagai hilang.

Selama giliran Studio aktif, `StudioAgentCursor.vue` menampilkan kursor Agent beserta nama layer yang dikerjakan. Prompt meminta Agent membangun bertahap: frame dan wadah utama dahulu, lalu satu `studio_apply` per bagian. Tool menolak lebih dari 12 layer baru per panggilan; jumlah perubahan pada layer lama tidak dibatasi selain batas 100 operasi. `planSteps` mengurutkan setiap batch menjadi langkah per layer. Kursor menarik layer baru dari sudutnya, mengetik teks per baris, dan memindahkan layer lama dari posisi sebelumnya. Batch berikutnya mengantre dan pemutaran dipercepat bila antrean panjang.

**Kerja paralel.** Beberapa thread dapat memakai Studio dalam proyek yang sama. Setiap giliran terikat ke halaman saat pesan dikirim dan tetap berjalan ketika pengguna membuka halaman lain. Halaman yang tidak dibuka dirender sementara di luar layar untuk tangkapan layar, dan riwayat undo-nya tersimpan per halaman. Ikon di daftar halaman menandai tempat Agent bekerja.

`studioAgent.ts` menyimpan layer sebagaimana terakhir dilihat setiap Agent. Operasi ditolak hanya jika layer sasarannya, atau wadah beserta anak langsungnya untuk layer baru, diubah pengguna atau Agent lain. Menghapus dan mengekspor memeriksa seluruh turunan. Perubahan pihak lain tetap ditandai belum dibaca setelah Agent menyimpan pekerjaannya sendiri. Jika beberapa Agent berada di halaman yang terbuka, masing-masing mendapat kursor bernama, sedangkan seleksi dan kamera dibiarkan untuk pengguna.

Pemutaran hanya visual. Data sudah tersimpan sebelum kursor bergerak dan tool tidak menunggu. Animasi hanya berjalan pada elemen kanvas asli sehingga tangkapan layar langsung memuat desain akhir tanpa kursor. Menekan kanvas menyelesaikan pemutaran seketika. Preferensi pengurangan gerakan menampilkan penanda statis dan semua layer sekaligus.

Server MCP thread memakai skema di `ui/src/lib/studioTools.json` dan pelaksana di `ui/src/lib/studioAgent.ts`. Studio memeriksa giliran aktif milik thread pengirim. Permintaan menggunakan editor proyek asal berdasarkan giliran aktif thread pengirim. Agent tetap bisa bekerja ketika pengguna memilih thread di proyek lain atau membuka riwayat tugas, selama Studio asal, file, dan halaman yang sama masih terbuka. Saat masuk system tray atau berpindah menu, Agent melanjutkan permintaan melalui editor yang disimpan oleh `KeepAlive`. Menutup panel Studio hanya menyembunyikan editor. Giliran Studio yang masih aktif tetap memakai editor asal hingga selesai atau dibatalkan. Pesan biasa dari Agent tidak mendapat akses Studio. Mengunci Vanta memblokir akses. Kanvas menunda penyesuaian zoom jika ukurannya masih nol. Tiap permintaan memiliki revisi sendiri. Jika desain berubah, Agent lain harus membaca ulang sebelum mengedit. Tool selain `studio_read` memerlukan `revision` yang masih berlaku.

- `studio_read` mengembalikan revisi, seleksi beserta posisi halaman datanya, layer, komponen, gaya, dan font. Ikuti `nextOffset` untuk membaca data selanjutnya.
- `studio_apply` memvalidasi seluruh operasi sebelum mengubah desain. Hasilnya menyertakan revisi berikutnya sehingga Agent dapat melanjutkan tahap berikutnya tanpa membaca ulang. Bentrokan diperiksa per layer, lihat **Kerja paralel**. Studio menolak perubahan pada layer terkunci dan mencatat satu langkah undo untuk seluruh batch. Operasi `component` mengubah layer beserta isinya menjadi komponen utama melalui `makeComponent`. Gunakan `id` layer atau referensi dari operasi `create` sebelumnya dalam batch yang sama. Nama mengikuti layer kecuali jika `props.name` diisi. Varian awal memakai `Default` jika `variant` tidak disertakan. Baca ulang pustaka sebelum membuat instance. Operasi `variant` menyalin komponen utama di halaman aktif melalui `addVariant` dan menjaga slot teks dalam keluarga yang sama. Tindakan **Tinjau** dan **Terapkan via Studio AI** menonaktifkan tool ini untuk giliran tersebut.
- `studio_screenshot` mengirim PNG area seleksi atau seluruh isi yang terlihat jika seleksi kosong. Agent dapat memilih `layerId` atau `page: true`. `studioScreenshot.ts` menyalin elemen layer yang dirender, menghapus transformasi pan dan zoom, lalu memotong gambar sesuai batas area. Layer lain yang bertumpang tindih ikut terlihat. Gambar berukuran maksimal 1440 piksel pada sisi terpanjang dan tidak memuat panel, penggaris, atau penanda seleksi. Studio memeriksa kembali permintaan dan desain setelah render.
- `studio_export` mengembalikan kode satu layer beserta turunan yang terlihat. Agent menggabungkan bagian `code` dengan mengikuti `nextOffset`. Tool ini tidak menulis file.

**Ekspor kode** dan `studio_export` memakai generator yang sama di `studioExport.ts`. Auto Layout menjadi Flexbox, posisi bebas memakai koordinat lokal dan instance memakai nilai override saat ini. Hasilnya berupa HTML dengan CSS inline atau komponen Vue 3 dengan Tailwind CSS. Format Vue mengenali frame dan grup yang namanya diawali kata Button, Tombol, atau Badge dan mengimpor komponen shadcn-vue dari `@/components/ui/`. Ekspor memuat tampilan statis dan nama font. Proyek tujuan menyediakan font dan perilaku interaktif.

**Ekspor** di tab **Desain** menyimpan seleksi sebagai PNG 1×–4× atau SVG. Untuk PNG, `captureDesign` menyalin hanya layer terpilih beserta turunannya, memakai latar transparan, dan membuang bayangan bawaan frame. Ukuran mengikuti batas area desain, maksimal 16.384 piksel per sisi dan 40 megapiksel. Bagian yang keluar dari area, termasuk bayangan, terpotong. `save_studio_image` memeriksa format, membatasi berkas 50 MiB, dan hanya membuat file baru.

`studioSvg.ts` menulis SVG tanpa `foreignObject`. Bentuk menjadi `rect` atau `polygon`, ikon Lucide disisipkan sebagai path, dan gambar disematkan utuh sebagai data URL, termasuk bagian di luar potongan. SVG impor tetap berupa gambar vektor. `textRuns` mengambil posisi baris dari WebView sehingga pemenggalan teks sama dengan kanvas. Font tidak disematkan, jadi penampil tanpa font tersebut memakai font pengganti.

**Ekspor file (JSON)** dan **Impor file (JSON)** ada di menu file desain. `studioDocument.ts` menulis `{ format, version, files, styles, assets }`: file aktif, file lain yang mendefinisikan komponennya, gaya yang dipakai, dan setiap aset satu kali. Batasnya 100 MiB, sama di `save_studio_document` dan saat impor. Naikkan `VERSION` jika format berubah sehingga versi lama tidak bisa membacanya.

Impor selalu menambah file baru. `parseDocument` hanya menyalin field yang dikenal, menolak struktur, induk atau aset yang rusak, dan mengganti semua ID, termasuk ID di dalam `slot` instance. Warna dibatasi ke heksadesimal agar dokumen tidak bisa memuat alamat luar lewat CSS. Gambar dibaca ulang lewat `readImage`, jadi SVG disaring lagi. Proyek baru diubah setelah semua aset tersimpan. Tautan ke gaya atau layar yang sudah tidak ada dilepas tanpa membatalkan impor.

**Simpan file** membuka dialog native. Perintah `save_studio_code` hanya membuat file baru berekstensi sesuai format, maksimal 1 MiB. **Terapkan via Studio AI** menyiapkan pesan agar Agent mengadaptasi kode ke workspace dengan izin sesi aktif. Pengguna bisa menambah instruksi atau membatalkan sebelum mengirimnya.

#### Gambar, SVG, dan ikon

- **Shift+I**, seret berkas ke kanvas, atau tempel gambar untuk membuat layer. **Isi dengan gambar** mempertahankan ukuran layer yang dipilih. Pustaka mengindeks gambar yang dipakai di semua halaman proyek.
- `studioMedia.ts` memeriksa format dan dekode PNG, JPEG, WebP, dan SVG. Batas impor adalah 16 gambar sekaligus, 10 MiB per berkas, 40 megapiksel dan 16.384 piksel per sisi. Studio menyaring SVG dan merendernya sebagai gambar. Markup SVG impor tetap di luar DOM editor.
- **Fit** menampilkan gambar utuh, **Cover** memenuhi layer, dan **Crop** menyimpan zoom relatif terhadap Cover serta posisi X/Y dalam persen. Seret pratinjau untuk mengatur posisi. `studioStyle.ts` menghitung tampilan yang sama untuk editor, pratinjau komponen, presentasi, dan ekspor kode.
- **I** atau **Pustaka → Lucide** memuat katalog ikon saat dibuka. Pencarian mendukung nama Lucide dan kata kunci Indonesia untuk ikon umum. Ikon memakai SVG sebagai mask sehingga warna dan gradien layer dapat diubah di panel **Desain**.

`studioAssets.ts` menyimpan data gambar di SQLite dengan kunci `studio-asset/vanta-studio-v2:<proyek>/<assetId>`. Layer menyimpan referensi dan pengaturan tampilan. Salinan dan riwayat undo berbagi aset. Saat editor dipasang atau dilepas, Studio memeriksa dokumen aktif dan salinan terakhir yang tersimpan sebelum membersihkan aset yang sudah tidak dipakai.

**Salin** dan **Simpan file** pada ekspor kode menyertakan data gambar lengkap, termasuk bagian di luar potongan. Tool `studio_export` hanya menghasilkan referensi relatif `./assets/<assetId>.<ekstensi>`. Berkas tersebut perlu disediakan di proyek tujuan.

#### Prototipe dan presentasi

Di tab **Prototipe**, pilih frame awal lalu pilih satu frame atau layer di dalamnya. Seret titik biru ke frame tujuan atau atur **Saat diklik** di panel kanan. Garis utuh menandai navigasi dan garis putus-putus menandai overlay. Tersedia aksi membuka frame, membuka overlay, kembali, dan menutup overlay. Overlay dapat ditempatkan di atas, tengah, atau bawah layar.

`StudioPage.flow` menyimpan ID frame awal dan satu interaksi klik per ID layer sumber. Koneksi berlaku dalam satu halaman. `studioPrototype.ts` memakai frame terluar sebagai layar. Frame bertingkat dan instance bisa menerima klik sebagai bagian dari layar tersebut. Interaksi pada instance bersifat lokal. Halaman tanpa `flow` tetap bisa dipresentasikan dari frame pertama yang terlihat.

- `WorkspaceStudio.vue` menyimpan alur bersama layer dalam riwayat undo per halaman. Menghapus frame juga menghapus koneksi terkait. Menyembunyikan frame menonaktifkan koneksi sampai frame ditampilkan kembali.
- Duplikasi halaman memetakan ulang semua ID, termasuk frame awal. Salin-tempel layer mempertahankan koneksi internal dan tujuan lain yang masih valid di halaman penerima.
- Tombol putar atau **Shift+Enter** membuka presentasi dari salinan keadaan halaman saat itu. `StudioScreen.vue` merender layer dengan koordinat lokal frame dan gaya kanvas. `StudioPresentation.vue` menyimpan riwayat navigasi serta satu overlay aktif selama presentasi. Perpindahan layar menutup overlay. Transisi langsung, pudar, atau geser mengikuti preferensi pengurangan gerak sistem.
- **H** menandai area klik, **←** kembali, dan **R** memulai ulang alur. **Esc** menutup overlay aktif atau keluar dari presentasi.

### Video

Menu Video mengubah satu topik menjadi video edukasi vertikal atau horizontal berdurasi 30, 45, 60, atau 90 detik. AI memilih dan mengisi formulir di `ui/src/lib/video/skema.js`. Kode menentukan tata letak, animasi, dan durasi.

- **Tata letak**: `WorkspaceVideo.vue` berbentuk editor setinggi jendela: alat (Naskah, Suara, Hasil) di kiri, pratinjau di tengah, properti adegan (`VideoInspector.vue`) di kanan, dan `VideoTimeline.vue` di bawah. `VideoPanels.vue` mengatur ukuran panel (disimpan dalam piksel di `vanta-video-panels`) dan menumpuknya di jendela sempit; `VideoStage.vue` mengatur zoom dan geser pratinjau. Klip timeline hanya bisa dipilih karena urutan dan durasi ditentukan `mesin.js`; waktunya perkiraan sampai suara dibuat. Proyek baru kosong: pratinjau menampilkan petunjuk dan timeline tanpa klip sampai ada teks. `CONTOH` hanya dipakai untuk placeholder, contoh suara, dan uji. **Buat suara** menyiapkan narasi untuk pratinjau, dan render memakai suara yang sama selama narasi dan pengaturan suara tidak berubah.
- **Variasi**: dengan kerangka Otomatis (bawaan), `writeScript` bertanya dua kali. Rencana dulu (sudut cerita, tema, latar, dan jenis adegan tengahnya; susunan tiga proyek lain disertakan supaya tidak terulang), lalu naskah untuk susunan itu. Dua tahap menjaga skema JSON tetap sederhana untuk semua penyedia; pilihan yang salah diganti `bacaRencana`. Tampilan disimpan di `naskah.gaya`: `tema` (warna), `latar` (pemandangan), dan `acak`, satu angka yang menentukan tata letak, gaya kartu, dan transisi secara deterministik. `acak: 0` = tata letak dasar.
- **Durasi** di tab Naskah menentukan jumlah adegan saat naskah ditulis atau ditempel. Targetnya 7,5 detik per adegan (`DURASI` dan `durasiNaskah` di `skema.js`). Angka ketiga di `KERANGKA` adalah durasi terpendek yang memuat adegan itu. Jumlah kata dan energi musik ikut menyesuaikan. Mengganti pilihan ini mempertahankan naskah yang sudah ada. Jika narasi masih terlalu panjang pada batas tempo 1,22×, `susunWaktu` memperpanjang video agar ucapan tetap utuh.
- **Orientasi** di tab Naskah tersimpan per proyek (`project.orientation`). Vertikal 9:16 (`vertical`, 1080 × 1920) menjadi bawaan untuk proyek baru dan lama. Horizontal 16:9 (`horizontal`, 1920 × 1080) memakai tata letak infografik di `horizontal.js` dan sudut pandang yang lebih lebar di `film.js`. `ukuranVideo` di `mesin.js` menentukan dimensi pratinjau, gambar timeline, dan JPEG untuk FFmpeg. Beralih orientasi mempertahankan naskah, waktu, dan suara.
- **Gaya visual** di tab Naskah disimpan per proyek (`project.visual`). Canvas 2D (`canvas`) menjadi bawaan, termasuk untuk proyek lama. Three.js 3D (`three`) memakai Three.js r188 dan WebGL (`panggung.js`): cahaya, bayangan, kabut, dan pantulan sungguhan. AI menulis panggung tiap adegan serta tokoh dan bendanya sebagai baris pendek seperti `bola p=0,1,0 u=2,1,2 w=#ff8800 g=apung` (`model.js`), bukan kode, jadi jawabannya bisa diperiksa dan tidak pernah dijalankan. Tempat yang belum dibuat AI memakai 13 panggung bawaan dalam bahasa yang sama (`bawaan.js`). Bagian yang diam digabung per bahan dan yang tersebar memakai `InstancedMesh`, karena JavaScript di WebView berjalan tanpa JIT. `mesin.js` menempelkan hasilnya ke Canvas di belakang teks, dan koreografi pemain sama dengan gaya 2D.
- Worker WebKitGTK tidak punya WebGL, jadi pada gaya 3D gambar ekspor dilukis di halaman dan worker hanya memampatkannya ke JPEG. Karena itu `set_enable_webgl` di `desktop.rs` harus tetap aktif. Tanpa WebGL, video memakai gaya 2D dengan emoji. Model 3D disimpan di `video-art3/<id>`, terpisah dari ilustrasi datar di `video-art/<id>`.
- **Proses = film**: kerangka Proses tidak memakai papan dan kartu. Adegannya (`film: true` di `JENIS`) mengikuti satu tokoh dari judul, pemicu, rintangan, puncak, sampai akhir, dengan perintah AI sendiri yang melarang kalimat penjelas. AI memilih tempat, cahaya, dan cuaca per adegan; kamera, gerak pemain, wajah tokoh benda, dan sambungan adegan ada di `film.js`. `rapikan` mempertahankan jenis adegan naskah tersimpan, jadi proyek Proses lama tetap tampil dengan adegan lamanya.
- **A lawan B = duel**: kerangka ini memakai enam jenis adegan sendiri (`film: 'duel'` di `JENIS`): `tanding`, `ronde`, `sama`, `ujian`, `tebak`, dan `putusan`. Tata letaknya di `duel.js`, dengan kamera, pemain, dan cuaca dari `film.js`. Kedua pihak hanya ditetapkan di adegan pertama, jadi nama dan gambarnya sama sepanjang video: A selalu di kiri, B di kanan, kalimat pertama milik A, kalimat kedua milik B. Kedua pihak boleh beremoji sama; `kunciIkon` di `skema.js` membedakan gambarnya. Proyek A lawan B lama tetap tampil dengan adegan infografiknya.
- **Gambar**: `mesin.js` melukis ke canvas untuk pratinjau dan render. Saat render, `pelukis.worker.ts` melukis dan memampatkan JPEG di worker supaya halaman tidak membeku, lalu halaman mengirimnya ke `video.rs`, yang meneruskannya ke FFmpeg milik sistem. Persiapan narasi dan pencampuran audio juga di worker itu. FFmpeg memakai encoder GPU pertama yang lolos percobaan singkat (`GPU` di `video.rs`), atau libx264 dengan setengah inti prosesor. Hasil MP4 dan SRT disimpan di folder Video/Vanta.
- **Ilustrasi**: setelah naskah dan musik jadi, AI menggambar SVG untuk tiap adegan (`gambar.js` dan `drawScenes` di `script.ts`): latar kejadian dalam dua lapisan, `jauh` dan `dekat`, serta tiap tokoh atau benda. Tiga adegan digambar sekaligus, masing-masing di sesi AI baru. Naskah tetap menyimpan emoji: penanda benda yang sama di beberapa adegan, penentu wataknya, dan cadangan selama gambarnya belum ada. Mata dan mulut tokoh benda di film tetap digambar `film.js`. SVG yang memuat teks, gambar luar, atau skrip ditolak dan hanya dibuka lewat `<img>`. `loadPictures` di `icons.ts` melukisnya sekali ke kanvas; `lukisLatar` di `mesin.js` menggeser kedua lapisan dengan laju berbeda. Gaya Three.js memakai alur yang sama, tetapi AI menulis model 3D (`buatPerintahModel`). Disimpan per proyek di kunci `video-art/<id>` yang baru dibaca saat proyek dibuka. Menulis ulang satu adegan yang sudah bergambar juga menggambarnya ulang.
- **Karakter**: ikon di setiap adegan bergerak menurut watak yang dikenali dari emojinya (`gerak.js`: jalan, lompat, terbang, renang, getar, dan lainnya; yang tidak dikenal memakai `benda`), bereaksi di awal kalimat, dan di adegan Suasana masuk dari sisi layar. Posenya fungsi murni dari waktu, dan `check-video.mjs` memastikan geraknya tidak menyentak.
- **Naskah**: bawaannya memakai profil agent ACP Vanta (`ui/src/lib/video/agent.ts`): satu sesi sementara di folder kosong, semua permintaan izin tool ditolak, dan sesi ditutup setelah naskah jadi. Pilihan lain: kunci API lewat `video_ask`, atau salin-tempel. Semuanya melewati pemeriksaan yang sama di `script.ts`. Selama AI bekerja, `VideoProgress.vue` menampilkan langkahnya (`progress.ts`): potongan pikiran dan jawaban agent dibaca selagi masuk; penyedia berkunci API menjawab sekaligus, jadi hanya langkah dan lamanya yang terlihat.
- **Tulis ulang naskah** menampilkan kolom **Komentar revisi** setelah proyek berisi naskah. Jika diisi, `writeScript` dan **Salin perintah** menyertakan naskah saat ini dan komentar pengguna. Pada kerangka Otomatis, komentar dipakai saat merencanakan cerita dan menulis naskah. Jika kosong, AI membuat naskah baru dari topik. Draf komentar disimpan di memori per proyek sampai naskah pengganti diterima.
- **Tulis ulang adegan**: `writeScene` mengirim seluruh naskah sebagai konteks beserta catatan pengguna, lalu mengganti satu adegan tanpa mengubah jenisnya. Pemeriksaannya sama dengan naskah penuh (`gantiAdegan`).
- **Suara**: ElevenLabs lebih dulu. Bila kuotanya habis (`insufficient_credits` atau `quota_exceeded`), semua kalimat dibuat ulang dengan Supertonic 3 supaya satu video tidak berganti suara. Galat lain, misalnya kunci salah, ditampilkan apa adanya. Audio disimpan per kalimat, jadi render ulang tidak memakai kuota lagi.
- **Musik**: setelah naskah jadi, sesi AI yang sama menyusun lembar musik (tempo, tangga nada, akor, melodi, irama, dan energi per adegan) menurut formulir di `musik.js`; `musik.rs` memainkannya dengan suara buatan sendiri, mengecilkannya saat narasi, dan mengikuti batas adegan. Bagian yang salah, proyek lama, dan naskah tanpa AI memakai susunan bawaan menurut tema. Lembarnya disimpan di `project.music`; **Susun musik** di timeline menyusun ulang tanpa menyentuh naskah. Volumenya (0 sampai 200%, `settings.musicVolume`) dikalikan saat dicampur di `mix()`, jadi pratinjau dan MP4 sama dan narasi tidak berubah.
- **Rekaman sendiri**: satu file audio diubah FFmpeg menjadi PCM di folder data `vanta-video/recordings` (`video_recording_import`). `cutRecording` di `audio.ts` memilih jeda antarkalimat yang panjangnya dan jarak antarnya paling cocok dengan panjang kalimat naskah; `VideoRecording.vue` dipakai untuk mengoreksi batasnya. Proyek hanya menyimpan ID, batas, dan teks saat direkam, supaya kalimat yang berubah sesudahnya bisa diberi tahu. Setelah dipotong, jalurnya sama dengan suara lain.
- **Salin untuk ElevenLabs**: `voiceText` di `audio.ts` menerapkan ejaan ucapan, mengubah angka menjadi kata, dan memberi jeda antar-adegan: `[pause]` untuk v3 dan v4 (keduanya tidak mendukung `<break>`), `<break time="1.0s" />` untuk v2 dan Flash.
- **Supertonic** dijalankan lewat program sherpa-onnx yang diunduh sekali saat pertama dipakai dan dicocokkan dengan SHA-256 di `video.rs`.
- **Kunci API** disimpan di tabel `secrets` dengan ID `vault:video-<penyedia>` dan hanya dibaca Rust. Terenkripsi bila master password aktif.
- **Uji**: `node scripts/check-video.mjs`, `cargo test musik::`, dan `cargo test video:: -- --include-ignored` untuk suara dan render nyata.

### Pencarian global

Tombol pencarian pada header membuka palet pencarian global. `Ctrl/Cmd+K` membuka semua kategori. `Ctrl/Cmd+Shift+P` membuka kategori aksi. Pengguna dapat mengganti kedua pintasan di Pengaturan → Pintasan. Terminal dan editor tetap menerima `Ctrl/Cmd+K` saat fokus ada di sana.

| Awalan | Kategori |
|---|---|
| `>` | Aksi, halaman, dan pengaturan |
| `@` | Profil dan sesi agent aktif, termasuk thread yang sedang tidak berjalan |
| `#` | VPN |
| `/` | File dan folder |
| `:` | Snippet |
| `?` | Bantuan pencarian |

Gunakan `\` sebelum awalan untuk mencari karakter literal. Panah memilih hasil, Enter membuka pilihan, dan `Ctrl/Cmd+Enter` membuka menu aksi. Esc menutup lapisan teratas. Klik atau Enter pada hasil SSH dan VPN membuka daftar terkait dan menyorot baris profil tanpa memulai koneksi. Pilih **Edit** dari menu aksi untuk membuka formulir profil. Aksi cepat **Sambungkan VPN** mengubah Enter menjadi Sambungkan sampai pengguna membatalkan atau beralih kategori. Preview bersifat opsional.

**Aliran data**

- `App.vue` menyediakan navigasi, status koneksi, tab terminal, sesi agent, serta tujuan aksi. Komponen di `ui/src/components/global-search/` menampilkan hasil. Modul tujuan menerima ID untuk menemukan baris yang tepat setelah dimuat, termasuk saat daftar memakai pagination.
- `ui/src/lib/global-search/` memisahkan provider, pengindeksan, ranking, dan riwayat. Provider menyiapkan metadata tampilan. Jangan mengirim objek kredensial, command snippet, isi file, percakapan atau teks log mentah ke indeks.
- Gunakan palet untuk pencarian daftar utama. Filter pilihan seperti grup, tag, protokol, negara, dan level log tersedia di modul masing-masing. Pencarian kontekstual tersedia di pemilih dialog, arsip, riwayat delegasi, detail log koneksi, proyek, editor, dan jawaban agent.
- Ranking mengutamakan kecocokan persis, awalan, substring, lalu fuzzy. Frekuensi, waktu akses, konteks, judul dan ID menentukan urutan berikutnya. Kategori menampilkan lima hasil awal. Daftar virtual mempertahankan fokus saat hasil tambahan muncul.
- `vanta-search-history` menyimpan maksimal 50 ID hasil, kategori, waktu, frekuensi, dan penanda penggunaan kueri di database lokal. Pencarian terakhir dibangun ulang dari label saat ini. Teks kueri, path file, Vault, SSH key, proxy, log, dan tab terminal tidak disimpan dalam riwayat ini. Hapus riwayat melalui palet atau Pengaturan → Keamanan. Waktu pemakaian koneksi milik modul koneksi tetap terpisah.

**Batas pencarian file**

- IPC `global_file_index` membaca metadata workspace thread terpilih dan folder lokal aktif. Batasnya 30.000 entri per root, mengikuti aturan ignore, tanpa menelusuri symlink, folder tersembunyi, atau seluruh direktori home dan root filesystem. Daftar folder yang sudah dibuka di File tetap dapat dicari.
- Snapshot di memori dibuang saat root berubah, file disimpan, folder dimuat ulang, indeks di-refresh, atau Vanta dikunci. Perubahan dari luar Vanta dapat memerlukan refresh manual pada tab File.
- Tombol **Cari** dan `Ctrl/Cmd+F` pada daftar File membuka palet untuk folder panel yang aktif. Aksi **Cari juga di subfolder** memulai pencarian rekursif lokal atau SFTP. **Tampilkan hasil di panel** memungkinkan pemilihan dan transfer beberapa hasil sekaligus.
- Pencarian rekursif SFTP memerlukan koneksi panel aktif dan aksi eksplisit di palet. Membuka hasil remote memilih item di folder server. Editor File menangani file teks lokal. Palet mengabaikan respons IPC jika kueri atau folder berganti, meski operasi native yang sedang berjalan dapat berlanjut hingga selesai.

## 6. Keamanan

- Daemon adalah satu-satunya kode yang berjalan sebagai root/SYSTEM. Permukaannya kecil: perintah `connect`, `disconnect`, `status`, `subscribe`.
- Semua argumen ke mesin VPN lewat `argv` (bukan shell), divalidasi dengan allowlist karakter seperti sekarang.
- Rahasia tidak muncul di `argv` (terlihat di daftar proses): dikirim lewat stdin, file 0600 sementara, atau askpass seperti sekarang.
- Installer Windows ditandatangani (code signing); app macOS ditandatangani Developer ID dan dinotarisasi.
- `TBD`: apakah user non-admin boleh Connect tanpa konfirmasi (default: ya, sesuai grup `vanta`).

## 7. Distribusi

| OS | Paket | Syarat |
|---|---|---|
| Linux | `.deb`, `.rpm`, AppImage (tanpa daemon → fallback pkexec, **tetap didukung**) | Gratis |
| Windows | `.msi` | Sertifikat code signing (berbayar), atau muncul peringatan SmartScreen |
| macOS | `.dmg` | Apple Developer Program ($99/tahun), notarisasi |

Update otomatis lewat `tauri-plugin-updater` (`TBD`).

## 8. Risiko

| Risiko | Dampak | Mitigasi |
|---|---|---|
| Protokol fortinet di openconnect kurang matang dibanding openfortivpn | Sebagian server FortiGate gagal | Pertahankan openfortivpn sebagai opsi di Linux/macOS; uji dengan beberapa versi FortiOS |
| macOS membatasi VPN di luar Network Extension di versi mendatang | Provider macOS harus ditulis ulang | Pisahkan lapisan OS; evaluasi Network Extension setelah versi pertama |
| Driver TUN di Windows (wintun, tap) | Instalasi gagal / butuh restart | Bundel wintun (ditandatangani WireGuard LLC) |
| Daemon root menambah permukaan serangan | Eskalasi hak akses lokal | Validasi ketat, IPC hanya untuk user yang berhak, audit sebelum rilis |
| Biaya signing Windows/macOS | Rilis tertunda | Anggarkan sejak tahap 3 |

## 9. Roadmap

| Tahap | Isi | Platform | Selesai bila |
|---|---|---|---|
| **1. Fondasi** | Daemon + IPC, trait Provider, Session manager, model data v2 + migrasi, bersihkan kode khusus Linux (§2), UI daftar koneksi (§5 butir 1–4, 10) | Linux | Fitur sekarang (FortiGate, Exit SSH, Tailscale) jalan lewat daemon tanpa dialog pkexec per Connect |
| **2. Mesh & WireGuard** | Tailscale sebagai provider penuh (sudah ada, dirapikan), WireGuard, NetBird, i18n Indonesia/Inggris | Linux | Ketiganya bisa dibuat, di-connect, dan dipantau dari daftar koneksi |
| **2b. OpenConnect** | Provider openconnect: FortiGate, Cisco, Palo Alto, Pulse | Linux | Connect ke FortiGate lewat openconnect setara openfortivpn |
| **3. Windows** | Service + named pipe, MSI, Tailscale, WireGuard, NetBird, openconnect | Windows | Installer bertanda tangan, semua provider kecuali Exit SSH jalan |
| **4. macOS** | LaunchDaemon, notarisasi, utun | macOS | `.dmg` ternotarisasi, semua provider jalan |
| **5. Pemolesan** | Aturan bentrok, impor otomatis, tray semua koneksi, OpenVPN, updater | Semua | — |

### Progres tahap 1

- [x] Daemon + IPC Linux: `vanta --daemon` (systemd), socket `/run/vanta.sock`, polkit `id.okuru.vanta.daemon`, jembatan `--via-daemon`, fallback pkexec
- [x] Session manager (`session.rs`): satu state machine, timeout, dan reconnect untuk semua koneksi berbasis helper; beberapa koneksi boleh aktif bersamaan. Provider dibagi dua keluarga: *helper root* (FortiGate, Exit SSH; nanti WireGuard, OpenConnect) lewat `Spec` di `session.rs`, dan *CLI mesh* (Tailscale; nanti NetBird) yang statusnya dikelola daemon milik vendor
- [x] Model data v2 (`kind` + field rata) dan migrasi otomatis dari v1: setting SSH dipecah jadi koneksi Exit SSH, `tailscale.json` jadi koneksi Tailscale, rahasia keyring ikut dipindah, file lama disimpan sebagai `*.v1.json`
- [x] Bersihkan kode khusus Linux di sisi app: direktori config lewat `dirs`, URL lewat `tauri-plugin-opener`, CLI Tailscale dicari di PATH + lokasi per OS (`platform.rs`). Helper root tetap khusus Unix sampai tahap 3
- [x] UI daftar koneksi: sidebar semua koneksi + label tipe, pilih tipe saat tambah, bar status koneksi aktif, error di kartu, opsi teknis di "Lanjutan", peringatan bentrok full-tunnel, log bisa difilter

### Progres tahap 2

- [x] i18n Indonesia/Inggris (UI, pesan backend, tray)
- [x] WireGuard (`wireguard.rs`): helper root `--wireguard` menjalankan `wg-quick up/down` dengan config sementara di `/run/vanta/<iface>.conf` (mode 600). Config disimpan tanpa PrivateKey (key di keyring); hanya key yang dikenal diterima, PreUp/PostUp/PreDown/PostDown/SaveConfig ditolak karena dijalankan sebagai root. Impor `.conf` terdeteksi otomatis
- [x] OpenVPN (`openvpn.rs`): helper root `--openvpn` menjalankan `openvpn --config` dengan config + file auth sementara di `/run/vanta/ovpn-<pid>/` (mode 600). Hanya direktif dalam allowlist yang diterima; skrip (`up`, `script-security`, `plugin`, `dns-updown`), path file, dan `setenv` selain CLIENT_CERT/FORWARD_COMPATIBLE/UV_* ditolak. Impor `.ovpn` meng-inline file `ca`/`cert`/`key`/`tls-auth` dan membaca file `auth-user-pass`
- [x] NetBird (`netbird.rs`): CLI `netbird` sebagai user, satu koneksi = satu profil NetBird (`netbird profile`), `up --no-browser` dengan URL login dibuka di browser, setup key opsional lewat file sementara

## 10. Keputusan

| Pertanyaan | Keputusan (2026-11-25) |
|---|---|
| Prioritas tipe VPN setelah FortiGate | Tailscale, WireGuard, NetBird |
| Bahasa UI | Indonesia dan Inggris |
| Versi Linux tanpa daemon (AppImage, fallback pkexec) | Tetap didukung |
| Distribusi Windows/macOS | Di luar store (unduh `.msi` / `.dmg` langsung) |
| Code signing: pembayar | Pribadi |
| Code signing Windows | Rilis tanpa sertifikat dulu, dengan panduan "More info → Run anyway". Beli sertifikat bila ada keluhan user atau IT kantor |
| Code signing macOS | Pertimbangkan Apple Developer **Individual** ($99/tahun, tanpa D-U-N-S) di tahap 4 |

Catatan code signing:
- Di luar store, tanda tangan tetap diperlukan agar tidak muncul peringatan. Di store, store yang menandatangani; di luar store, kita sendiri.
- Akun Apple Individual tidak butuh D-U-N-S, tetapi nama penerbit yang tampil adalah nama pribadi, bukan "okuru.id". Nama "okuru.id" hanya bisa tampil bila okuru.id berbadan hukum (akun Organization + D-U-N-S, atau sertifikat Windows OV/EV atas nama badan usaha).
- Tanpa notarisasi, macOS 15+ mengharuskan user membuka System Settings → Privacy & Security → "Open Anyway", dan LaunchDaemon (`SMAppService`) kemungkinan tidak bisa dipasang. Perlu diuji di tahap 4.

## Operasi MCP pada workspace

Server `vanta` mendaftarkan operasi dari `src-tauri/src/mcp_workspace.rs`. Rust memeriksa status kunci dan skema argumen. `mcp_operations.rs` mengirim permintaan ke jendela utama. `ui/src/lib/operations.ts` memakai dialog konfirmasi untuk satu tindakan, dengan batas waktu 40 detik. Daftar tab, daftar tunnel dan pembacaan pengaturan tidak memerlukan dialog. Output terminal dan hasil SQL yang dibagikan dapat memuat data sensitif.

- `terminal_list` mengembalikan nomor tab dan panel. `terminal_open` membuat tab lokal di latar belakang. Gunakan `ssh_connect` untuk membuat tab SSH. `terminal_split`, `terminal_rename`, dan `terminal_close` bekerja pada tab yang dipilih berdasarkan nomor.
- `terminal_command` dan `ssh_command` mengirim satu baris dan Enter ke proses yang menerima input di panel. Periksa prompt sebelum menyetujui. Hasil `sent` hanya menandakan input sudah dikirim. Gunakan `terminal_read` untuk mengambil hingga 200 baris dari buffer xterm. Perubahan sesi saat dialog terbuka membatalkan permintaan.
- `sftp_list` menampilkan hingga 500 item. `sftp_mkdir`, `sftp_rename` dan `sftp_delete` memakai protokol SFTP v3. Penghapusan direktori hanya berlaku untuk direktori kosong. `sftp_upload` dan `sftp_download` memakai klien scp yang sama dengan halaman File. Tujuan adalah direktori dan file yang ada dapat tertimpa.
- `tunnel_open` memulai proses OpenSSH dengan penerusan lokal di 127.0.0.1. Status `starting` menunjukkan proses dimulai. `tunnel_list` menampilkan proses MCP yang masih hidup tanpa menguji tujuan. `tunnel_close` menghentikan satu proses berdasarkan port lokal. Aplikasi menghentikan semua tunnel MCP saat keluar.
- `database_connect` menguji file SQLite yang sudah ada. `database_query` membuka koneksi baru untuk satu pernyataan dan mengembalikan hingga 200 baris. Mode bawaan hanya baca. Perubahan memerlukan `write=true`. Database internal Vanta, ATTACH, PRAGMA, dan transaksi lintas panggilan diblokir.
- `settings_get` dan `settings_set` mencakup mode warna, ukuran font aplikasi dan terminal, notifikasi tugas, dan suara notifikasi tugas.
