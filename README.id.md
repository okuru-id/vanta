# Vanta

[English](README.md) | **Bahasa Indonesia**

Aplikasi desktop untuk VPN, SSH, dan agent coding, dibangun dengan Tauri 2 + Rust, untuk Linux, Windows, dan macOS. Satu jendela berisi koneksi FortiGate, exit lewat SSH, WireGuard, OpenVPN, NetBird, dan Tailscale, terminal SSH dan lokal, transfer file SFTP, snippet, vault rahasia, SSH key, serta agent coding ACP (Claude, Codex, Gemini CLI, …). VPN dijalankan lewat daemon root atau `pkexec`, jadi tidak perlu `sudo` di terminal. Spesifikasi lengkap ada di [docs/PRD.md](docs/PRD.md).

![Demo Vanta: menyambungkan VPN, Overview, terminal SSH, dan mode terang](docs/images/demo.gif)

## Instal

**Linux:** unduh `.deb` dari [GitHub Releases](https://github.com/okuru-id/vanta/releases) (atau [build sendiri](#development); hasilnya ada di `src-tauri/target/release/bundle/deb/`), lalu jalankan di foldernya:

```bash
sudo apt install ./vanta_*_amd64.deb
```

Dependensi `openfortivpn` dan `pkexec` dipasang otomatis oleh apt.

**macOS** (`.dmg`, Apple Silicon dan Intel) dan **Windows** (`.exe`, 64-bit) diunduh dari [GitHub Releases](https://github.com/okuru-id/vanta/releases). Windows mendukung semua tipe koneksi (lihat [Windows](#windows)). macOS baru mendukung SSH, transfer file, terminal lokal, Tailscale, dan NetBird, karena helper root-nya belum ada. SSH di Windows butuh fitur **OpenSSH Client**, dan terminal lokalnya membuka PowerShell.

Kedua paket itu tidak ditandatangani dengan sertifikat developer, jadi OS memberi peringatan saat pertama dibuka. Di Windows, klik **More info > Run anyway**. Di macOS, buka **System Settings > Privacy & Security**, lalu klik **Open Anyway**.

**Pembaruan:** Vanta mengecek versi baru di GitHub saat dibuka dan setiap jam. Nomor versi yang terpasang dan tombol **Cek pembaruan** ada di bagian bawah sidebar. Bila ada versi baru, notifikasi muncul di pojok jendela. Klik **Perbarui** di situ, atau **Perbarui ke …** di header, lalu setujui: paketnya diunduh dari GitHub Releases, tanda tangannya diperiksa, lalu dipasang dan Vanta dibuka ulang. Koneksi FortiGate, Exit SSH, WireGuard, dan OpenVPN diputus lebih dulu. Linux dan Windows meminta izin admin. Di Linux, ini hanya untuk Vanta yang dipasang dari `.deb`. Versi 0.1.3 dan yang lebih lama belum punya fitur ini, jadi perbarui sekali secara manual.

### Windows

Connect dan sambung ulang FortiGate, Exit SSH, WireGuard, dan OpenVPN selalu meminta izin admin (UAC).

| Tipe | Program | Catatan |
|---|---|---|
| FortiGate | [sing-box](https://github.com/SagerNet/sing-box), sudah ada di installer | Kode OTP dan login SAML belum didukung. Nyalakan "Pasang route dari server" atau "Semua trafik lewat VPN". |
| Exit lewat SSH | sing-box dan OpenSSH Client | Hanya TCP dan DNS yang lewat SSH. QUIC dan IPv6 diblokir, UDP lain keluar langsung. DNS ditanyakan ke 1.1.1.1 lewat server SSH. Login keyboard-interactive belum didukung. Host key dicek dengan `~/.ssh/known_hosts`, dan server baru dicatat otomatis. |
| WireGuard | [WireGuard](https://www.wireguard.com/install/) | `FwMark` diabaikan. |
| OpenVPN | [OpenVPN Community](https://openvpn.net/community/) 2.6 atau lebih baru, bukan OpenVPN Connect | Adapter dibuat otomatis bila belum ada atau semuanya sedang dipakai. |

Hanya satu koneksi FortiGate atau Exit SSH yang bisa aktif, karena keduanya mengambil alih route utama. WireGuard dan OpenVPN harus terpasang di `C:\Program Files`.

Installer memasang Vanta ke `C:\Program Files` supaya program yang dijalankan sebagai admin tidak bisa diganti oleh user biasa. **Bila memakai Vanta 0.1.2 atau lebih lama, uninstall dulu versi itu**, karena dipasang di folder user dan tidak ditimpa installer baru.

sing-box adalah program terpisah berlisensi GPLv3. Versi yang dipakai tercantum di `scripts/fetch-sing-box.mjs`, lisensinya ikut terpasang sebagai `sing-box-LICENSE.txt`, dan kode sumbernya ada di [repositorinya](https://github.com/SagerNet/sing-box).

## Pemakaian

Secara bawaan, Vanta membuka **Agent**. Sidebar menampilkan **Thread baru** dan daftar **Alat ruang kerja** di atas daftar thread per proyek. Klik judul **Alat ruang kerja** untuk menciutkan atau membuka daftar alat di sidebar. Saat terbuka, semua shortcut bisa diakses langsung. Gunakan **Alat ruang kerja → Koneksi** untuk membuka daftar koneksi, lalu klik **+ Tambah koneksi**. Pilih tipe, isi form, lalu **Simpan** atau langsung **Connect**. Beberapa koneksi boleh aktif bersamaan; yang aktif tampil di bar "Aktif" di atas.

Untuk menyembunyikan percakapan, buka **⋯ → Arsipkan thread**. Ikon **Arsip thread** di sidebar membuka daftar arsip yang bisa dicari dan dipulihkan. Arsip tidak menghapus riwayat atau worktree. Thread yang sedang menjalankan proses harus selesai dulu.

**File thread:** klik ikon folder di toolbar Agent untuk membuka explorer dan editor sebaris, tanpa dialog. Pilih beberapa file lokal UTF-8 (maks. 1 MiB per file) untuk membuka tab dengan Material Icon Theme, nomor baris, dan warna sintaks bahasa yang didukung. Gunakan Ctrl+S atau ⌘S untuk menyimpan. Tab dan draft tetap ada saat kembali ke chat atau pindah thread selama aplikasi masih berjalan; simpan sebelum keluar dari tray. Editor dimuat saat file dibuka dan explorer tidak melakukan polling.

**Git di editor:** explorer menandai file yang berubah. Buka **Diff Git** untuk membandingkan file yang tersimpan dengan HEAD tanpa mengubah indeks Git atau kehilangan draft. Klik nomor baris atau pilih **Git Blame** untuk melihat penulis, tanggal, dan commit terakhir yang mengubah baris itu. Baris yang belum di-commit tidak dikaitkan ke siapa pun. Pemeriksaan Git tidak berjalan berkala.

| Tipe | Isi | Rahasia tersimpan |
|---|---|---|
| **FortiGate** | Host, port, username. "Semua trafik lewat VPN" = `--half-internet-routes=1` (server harus mengizinkan). Opsi openfortivpn lain di "Lanjutan". | Password VPN |
| **Exit lewat SSH** | Host, user, port SSH. Semua trafik internet lewat server SSH (sshuttle); localhost dan LAN tidak. Login dengan password atau file private key (kosong = key bawaan di `~/.ssh`). Butuh `sshuttle`. | Password SSH, atau passphrase key (kosong = key tanpa passphrase) |
| **WireGuard** | Isi file `.conf` (tempel atau **Impor config**). Dijalankan `wg-quick` sebagai root; PreUp/PostUp dan SaveConfig ditolak. Butuh `wireguard-tools` (dan `resolvconf` bila config memakai DNS). | Private key (dipisah dari config, disimpan terpisah) |
| **OpenVPN** | Isi file `.ovpn` (tempel atau **Impor config**; file `ca`/`cert`/`key`/`tls-auth` dan file `auth-user-pass` yang dirujuk dijadikan inline saat impor) dan username bila config memakai `auth-user-pass`. Dijalankan `openvpn` sebagai root; direktif yang menjalankan program atau membaca file (`up`, `script-security`, `plugin`, path file, …) ditolak. Butuh `openvpn`. | Password (`auth-user-pass`) |
| **NetBird** | Management URL (default cloud NetBird), profil NetBird (satu profil = satu akun, dibuat otomatis saat Connect). Login lewat browser, atau setup key di "Lanjutan". Butuh `netbird` terpasang. | Setup key (opsional) |
| **Tailscale** | Akun (dari `tailscale switch --list`), exit node, akses subnet, DNS. Connect = pindah ke akun itu lalu `tailscale up --reset`. **+ Akun** login akun baru (login server di "Lanjutan", ganti untuk Headscale). | Auth key (opsional) |

**Pasang program yang dibutuhkan:** kartu tipe di **Tambah koneksi** menandai apakah programnya sudah terpasang. Bila belum, klik **Install** di kartu itu. Password admin selalu diminta (`pkexec`, bukan lewat daemon) dan prosesnya tampil di Log. `openfortivpn`, `sshuttle`, `wireguard-tools`, dan `openvpn` dipasang dengan `apt`; Tailscale dan NetBird memakai script resminya (`tailscale.com/install.sh`, `pkgs.netbird.io/install.sh`), yang dijalankan sebagai root. Hanya untuk distro dengan `apt`. Jangan keluar dari Vanta selama pemasangan berjalan.

**Menu SSH** menampilkan daftar server SSH biasa (bukan sshuttle), tanpa baris tab terminal. Klik **Buka terminal** pada server atau gunakan ikon **Pilih server SSH** di kanan baris tab Terminal. Cari berdasarkan nama, alamat, atau grup. Sesi SSH terbuka sebagai tab di **Terminal**, bersama tab lokal; beberapa tab bisa dibuka sekaligus dan tetap berjalan saat pindah menu atau jendela ditutup ke tray. Bila tab tidak muat dalam satu baris, geser dengan tombol < dan > atau roda mouse. Tab bisa dibagi ke kanan atau ke bawah (bawaan Ctrl+Shift+→ / Ctrl+Shift+↓, atau tombol di sebelah tab), dan tiap panel bisa dibagi lagi; setiap panel adalah sesi SSH terpisah ke server yang sama. Ctrl+←/→/↑/↓ pindah ke panel di arah itu, Ctrl+Shift+N pindah ke panel berikutnya, dan Ctrl+W menutup panel yang aktif beserta sesinya. Bila terminal tidak dibagi, Ctrl+panah dan Ctrl+W tetap dikirim ke terminal. Geser garis pembatas untuk mengubah ukuran, klik dua kali untuk membagi rata. Panel tertutup sendiri setelah `exit` (panel terakhir menutup tab), tetapi tetap terbuka bila login gagal atau koneksi terputus. Server SSH juga tampil di Ringkasan. **Pengaturan terminal** mengatur tema warna, font, ukuran, jarak baris, kursor, tombol salin/tempel (bawaan Ctrl+Shift+C / Ctrl+Shift+V), pintasan panel, salin otomatis saat teks dipilih, klik kanan untuk menempel, tutup panel atau tab setelah exit, dan riwayat scroll. Login dengan password atau private key; password/passphrase diberikan ke `ssh` lewat `SSH_ASKPASS` (proses askpass memintanya dari aplikasi yang berjalan lewat socket lokal, dengan token sekali pakai), atau ditanya di terminal bila dikosongkan. Pengaturan di `~/.ssh/config` tidak dipakai. Host key server baru diterima otomatis; host key yang berubah ditolak.

**Menu Terminal** membuka shell bawaan (`$SHELL`) di folder home komputer ini, langsung saat menunya diklik. Tombol **+** menambah tab. Bagi panel, pintasan, dan **Pengaturan terminal** sama dengan terminal SSH. Menutup panel atau tab, atau keluar dari Vanta, menghentikan shell dan program yang sedang berjalan di dalamnya.

**Judul tab** mengikuti app yang sedang berjalan di panel aktif: `top` di terminal lokal, atau `top · nama server` di SSH. Judulnya kembali seperti semula setelah app ditutup, dan perintah yang selesai dalam setengah detik tidak mengubahnya. Nama app diambil dari baris prompt di layar, tanpa argumennya dan tanpa memasang apa pun di server. Prompt perlu diakhiri spasi setelah simbol yang umum, seperti `$`, `#`, `%`, `>`, `❯`, atau `λ`; tema `robbyrussell` dari Oh My Zsh juga didukung. Pada prompt lain, judulnya tidak berubah, kecuali saat Vim dikenali dari tampilannya. App di dalam `tmux` atau `screen` tidak dikenali.

**Bantuan Vim:** saat vi, Vim, atau Neovim dibuka di terminal SSH atau lokal, daftar tombol dan perintah untuk mengedit file tampil di bawah panelnya. Klik panah untuk melihat semuanya. Bantuan ini hilang saat Vim ditutup, dan bisa dimatikan dengan tombol × atau lewat **Pengaturan terminal**. Vim dikenali dari isi layar di aplikasi, tanpa memasang apa pun di server. Vim di dalam `tmux` atau `screen`, dan Neovim yang dibuka lewat alias, bisa tidak dikenali.

**Transfer file (SCP):** klik tombol ↑↓ di server SSH atau di sebelah tab terminal, lalu pilih **Upload** (satu atau beberapa file atau folder) atau **Download** (path di server; wildcard seperti `logs/*.gz` bisa dipakai). Folder disalin beserta isinya, dan file dengan nama yang sama ditimpa. Transfer menjalankan `scp` di tab sendiri dengan aturan login dan host key yang sama seperti terminal: progress tampil di tab, Ctrl+C atau menutup tab membatalkannya, dan file yang baru tersalin sebagian bisa tertinggal. Bila hanya satu file atau folder yang dikirim, folder tujuannya harus sudah ada di server; bila beberapa sekaligus, `scp` membuatnya. Server perlu mendukung SFTP, yang aktif secara bawaan di OpenSSH.

Untuk exit lewat SSH, file key dibaca aplikasi sebagai user biasa. Helper root hanya menerima isinya dan menyimpannya sementara di `/var/lib/vanta` (hanya bisa dibaca root) selama sesi berjalan.

Konfigurasi FortiGate yang sudah ada bisa diimpor dengan **Impor config openfortivpn…** (mis. `/etc/openfortivpn/config`).

Koneksi disimpan di tabel `profiles` dalam `~/.config/vanta/vanta.db` (SQLite, mode 600); password dan key disimpan di tabel `secrets` di file yang sama, dan rahasia yang masih di keyring sistem dipindah ke sana saat pertama dibaca. `profiles.json` yang sudah ada dipindah ke tabel saat aplikasi pertama dibuka, lalu diganti nama jadi `profiles.json.migrated`. Data versi lama dimigrasi otomatis saat aplikasi dibuka; file lama disimpan sebagai `profiles.v1.json` dan `tailscale.v1.json` (dihapus saat master password dipasang).

**Master password** (opsional, **Preferensi > Keamanan**): mengenkripsi koneksi, password dan key, isi Vault, environment variable agent, snippet, thread agent, dan pengaturan lain di `vanta.db`. Setelah itu Vanta menampilkan layar kunci setiap kali dibuka, dan **Kunci sekarang** menguncinya saat berjalan. Hanya pengaturan tampilan (bahasa, tema, aksen, font, sudut jendela) yang tidak dienkripsi supaya layar kunci memakainya. Tiap nilai dienkripsi XChaCha20-Poly1305 dengan kunci data acak; kunci itu disimpan terbungkus kunci turunan master password (Argon2id, 64 MiB, 3 putaran), jadi mengganti password tidak perlu mengenkripsi ulang data. Kunci data hanya ada di memori selama Vanta terbuka. **Lepas** menyimpan lagi semuanya tanpa enkripsi. Password tidak bisa dipulihkan: bila lupa, layar kunci hanya bisa menghapus data terenkripsi. Selama Vanta terkunci, VPN dan terminal yang berjalan tetap jalan, tapi yang butuh rahasia tersimpan (sambung ulang otomatis, prompt password `ssh`) gagal sampai dibuka.

![Demo agent: permintaan yang lebih panjang, menyetujui perintah dan perubahan file, lalu jawaban lengkap dengan langkah berikutnya](docs/images/demo-agent.gif)

**Agent (ACP):** menu **Agent** menjalankan agent coding harness yang berbicara ACP (Agent Client Protocol) di dalam aplikasi, dengan pilihan siap pakai untuk Claude, Codex, Pi, OpenCode, dan Gemini CLI. Claude, Codex, dan Pi dijalankan lewat adapter dari [registry ACP](https://agentclientprotocol.com): `npx` mengunduh versi terbarunya saat pertama kali dipakai (bisa beberapa menit), jadi butuh Node.js 22+. Adapter Pi buatan komunitas dan butuh `pi` yang sudah terpasang. Login dulu ke agent-nya lewat terminal. Tambahkan agent di **Preferensi > Agent** (dari pilihan siap pakai atau perintah ACP sendiri, dengan folder kerja bawaan dan environment variable). Di menu **Agent**, klik **Buat thread**, pilih agent dan folder proyek (`~` bisa dipakai), isi pesan pertama bila perlu, lalu **Mulai thread** dan mengobrol. Thread dikelompokkan per proyek di daftar sebelah kiri. Di Linux dan macOS perintahnya dijalankan lewat login shell kamu, jadi program dari nvm atau Homebrew dan API key yang di-export di file rc shell ikut terbaca; `KUNCI=nilai agent` juga bisa. Pesan, pikiran, dan tool call tampil mengalir di panel; saat agent meminta izin, perintah atau perubahan file yang dikirimnya tampil di atas kotak tulis bersama pilihannya (tool mana yang butuh izin ditentukan konfigurasi agent). Model dan pengaturan lain dari agent (mis. effort atau mode) bisa diganti di bawah kotak tulis; daftarnya bisa dicari, dan isinya tergantung agent. Vanta tidak menyimpan pilihan itu untuk obrolan berikutnya. Ketik `/` di awal pesan untuk mencari perintah milik agent (daftarnya dari agent itu sendiri): pilih dengan ↑↓, lalu Enter atau Tab mengisinya ke kotak tulis tanpa mengirim. Tekan Enter sekali lagi untuk mengirimnya. Tombol kotak di kotak tulis membatalkan giliran yang sedang berjalan, **Hentikan** mematikan agent beserta proses turunannya. Agent berjalan sebagai user biasa dengan tool dan konfigurasinya sendiri; Vanta tidak memberinya filesystem maupun terminal (klien tidak mengiklankan kemampuan `fs`/`terminal`). Memuat ulang halaman atau keluar dari aplikasi mematikannya.

**Mengelola VPN dari Agent**

Sesi ACP baru menerima server MCP `vanta-vpn`. Misalnya, minta “Tampilkan VPN grup Kantor beserta statusnya” atau “Sambungkan VPN Pusat di grup Kantor”. Agent bekerja tanpa memindahkan menu Vanta.

- `vpn_list` menampilkan ID, nama, jenis, grup, pengaturan sambung ulang, dan status. Exit SSH termasuk VPN. Terminal SSH terpisah.
- `vpn_add` membuat profil. `vpn_edit` mengubah field yang dikirim. Masukkan kredensial langsung di Vanta agar tidak masuk riwayat chat.
- `vpn_connect` dan `vpn_disconnect` memakai ID profil. Periksa status akhir dengan `vpn_list`. Penyedia bisa meminta login atau izin admin.
- `vpn_delete` menghapus profil yang sudah terputus beserta rahasianya.

Semua operasi ini memerlukan Vanta dalam keadaan tidak terkunci.

**Jcode**

1. Pasang Jcode. Pastikan `jcode` tersedia di `PATH`.
2. Jalankan `jcode login` di terminal untuk masuk ke penyedia model.
3. Saat membuat thread, pilih **Jcode** dan folder proyek. Vanta menjalankan `jcode acp --quiet` di folder itu.

![Demo browser: menunjuk tombol di frontend lokal ke agent, agent mengubah gayanya, lalu muat ulang menampilkan hasilnya](docs/images/demo-browser.gif)

**Ruang kerja agent:** tombol globe membuka browser bawaan untuk frontend lokal (mis. `http://localhost:5173`); klik elemen di halaman untuk menunjukkannya ke agent, dan agent juga bisa membuka serta membaca halaman lewat tool browser Vanta. Chat lalu melayang di atas browser; geser atau ubah ukurannya, atau ciutkan jadi tombol sendiri yang titiknya menunjukkan agent sedang bekerja atau meminta izin. Footer menampilkan branch folder thread. Klik branch untuk membuka tab **Git** di File thread, yang berisi daftar file yang berubah; klik file untuk membuka diff-nya di editor. Untuk agent yang mendukungnya, sisa kuota dan waktu reset tampil di bawah kotak tulis dan di **Preferensi > Agent**.

**Preferensi** dibuka dari ikon roda gigi di footer. Gunakan tombol sidebar di top bar untuk beralih antara mode penuh dan mini. Ikon Alat ruang kerja tetap tampil di mode mini, dan pilihan disimpan. Tarik pemisah untuk mengubah lebar sidebar penuh, atau fokuskan pemisah lalu gunakan tombol panah. Pencarian halaman (Ctrl+K atau ⌘K) ada di sidebar; saat membuka Agent, pintasan ini membuka pencarian thread.

**Orkestrator ala Dot:** di **Alat ruang kerja → Orkestrator**, gunakan template tim Dot atau mulai dari tim kosong. Pilih profil koordinator dan worker, lalu sesuaikan dan simpan arahan tiap peran. Setelah itu, pilih tim saat membuat thread proyek. Koordinator mengusulkan tugas, Anda menyetujui tiap batch, dan hasil worker kembali ke thread utama. Menyimpan tim tidak menjalankan tugas atau membuat jadwal. Thread lama menyimpan salinan konfigurasi timnya sendiri. Di **Tim dan izin**, isi role untuk membuat draf brief yang bisa diedit dari templat lokal, lalu pilih **Tanya dulu** atau **Tolak permintaan** untuk tiap agent. Izin ini mengatur permintaan ACP yang diterima Vanta, bukan sandbox milik provider. Di card worker, pilih model bawaan profil, model yang terakhir diumumkan provider, atau masukkan ID model ACP. Profil cadangan harus berbeda dan bukan anggota tim; model bawaannya dipakai, dengan role dan izin yang sama. Vanta mencoba cadangan sekali jika provider jelas melaporkan kuota habis sebelum ada keluaran atau aktivitas tool, dan cadangan sudah terlihat dalam usulan yang disetujui. Di **Workflow**, seret kartu worker dan pilih prasyaratnya. Worker berikutnya hanya berjalan jika semua prasyarat dalam batch yang sama sudah disetujui dan berhasil; worker independen bisa berjalan bersamaan. Pilih **Riwayat delegasi** dari menu **⋯** pada thread induk untuk mencari dan membuka hasil delegasi di panel utama. Sidebar hanya menampilkan thread induk.

**Alat ruang kerja:**
- **Ringkasan:** status koneksi, topologi jaringan, rute aktif, trafik, koneksi di peta dunia, dan aktivitas terbaru.
- **Pencarian** (Ctrl+K): mencari di halaman yang sedang dibuka: koneksi, server SSH, snippet, rahasia, atau thread agent.
- **Koneksi:** semua VPN dan server SSH dalam satu tabel, bisa disaring per tipe, grup, atau favorit.
- **File:** dua panel untuk komputer ini dan server SSH lewat SFTP. File lokal UTF-8 hingga 1 MiB bisa diedit dengan **Edit** lalu **Simpan** (Ctrl+S atau ⌘S). Editor baru dimuat saat dibuka; panel SFTP tetap untuk transfer.
- **Snippets:** perintah tersimpan dengan tag dan favorit. Tulis `{{var}}` untuk nilai yang diisi saat dijalankan; snippet dijalankan di tab terminal yang terbuka.
- **Vault:** password, API token, dan webhook, disimpan di `vanta.db` (terenkripsi bila [master password](#pemakaian) dipasang). Nilainya disembunyikan lagi setelah beberapa detik (**Preferensi > Keamanan**).
- **Kunci SSH:** buat key Ed25519 atau impor `.pub`, atur key bawaan, salin atau unduh, dan pasang public key ke `~/.ssh/authorized_keys` di server.
- **Preferensi:** halaman awal, terminal, bawaan VPN, agent, tampilan (mode terang/gelap/sistem, tema, latar, font, sudut jendela), keamanan, dan pintasan.

**Pet:** mati secara bawaan; nyalakan di **Preferensi > Tampilan**. Kucing di pojok bawah ikut mengetik bersamamu, berpikir saat VPN atau agent bekerja, dan tidur saat diam. Geser ke mana saja; posisinya diingat. Klik kanan untuk mengganti ukuran, mematikan animasi, mengembalikannya ke pojok, atau menyembunyikannya. **Preferensi > Tampilan** juga mengatur berapa lama ia menunggu sebelum tidur (atau tidak pernah) dan apakah ia jadi robot saat agent berjalan. Bila disembunyikan, munculkan lagi dari halaman yang sama.

**Pet Codex:** selain kucing, pilih pet buatan untuk Codex dari [codex-pets.net](https://codex-pets.net/) di **Preferensi > Tampilan > Karakter pet**. Ketik nama pet di sana (mis. `holo`), atau tempel tautannya atau perintah `npx codex-pets add holo`, dan Vanta mengunduhnya ke `~/.codex/pets`, tempat yang sama dengan CLI `codex-pets`, sehingga Codex juga melihatnya. Pet yang terpasang di `~/.codex/pets` (atau `$CODEX_HOME/pets`) muncul otomatis; zip, folder, atau `pet.json` yang diunduh bisa diimpor dengan **Impor pet…** dan disalin ke folder `pets` milik Vanta. Vanta membaca spritesheet standar 8 kolom (sel 192×208, 9 atau 11 baris) dan memetakan barisnya ke suasana pet: berlari saat kamu mengetik, review saat agent berjalan, menunggu saat tidur, dan melambai saat diklik.

**System tray:** ikon menunjukkan status gabungan (abu-abu = terputus, kuning = proses, hijau = ada koneksi aktif). Menu: Connect (koneksi terakhir), Disconnect semua, Tampilkan jendela, Keluar. Menutup jendela hanya menyembunyikannya ke tray.

**Reconnect otomatis** (per koneksi FortiGate/SSH, aktif secara default): jika tunnel putus setelah pernah terhubung, dicoba lagi dengan jeda 2, 5, 10, 20, lalu 30 detik, maksimal 5 kali. Butuh rahasia tersimpan.

**Ikon dock/taskbar** diambil GNOME dari `vanta.desktop`, jadi baru muncul setelah paket `.deb` terpasang (berlaku juga saat `npm run dev`).

**Antigravity di macOS:** buka **Preferensi → Agent → Login** pada profil Antigravity bawaan. Akun Antigravity yang dipisahkan per profil hanya tersedia di Linux.

**Penggunaan resource** di bilah bawah diperbarui tiap 8 detik saat jendela terlihat. Klik angka RAM untuk melihat rincian proses Vanta dan WebView. Di Linux, panel juga menampilkan swap (SwapPss) dan total RAM ditambah swap. Tanda “—” berarti data tidak tersedia. Vanta hanya memeriksa status Tailscale atau NetBird jika profilnya ada atau formulirnya terbuka.

### Agent dari terminal

Jalankan `vanta agent` dari folder project untuk membuka TUI layar penuh tanpa desktop. Vanta memulai thread baru dengan profil thread teratas di folder tersebut. Jika belum ada riwayat dan tersedia beberapa profil, pilih Agent dengan ↑/↓ dan Enter. Nama seperti `codex` juga menampilkan pilihan akun bila ada beberapa profil Codex tanpa profil bernama persis Codex.

```sh
vanta agent
vanta agent codex
vanta agent resume
vanta agent threads
vanta agent list
vanta agent quota
vanta agent quota Codex
vanta agent chat Pi "Jelaskan struktur project ini"
```

TUI menggunakan direktori terminal dan menyimpan percakapan ke riwayat Vanta setelah setiap jawaban teks. Tutup desktop saat memakai TUI agar perubahan pada daftar thread tidak saling menimpa. Resume membuka sesi ACP baru dan menyertakan cuplikan percakapan terbaru (hingga 12.000 karakter) pada pesan biasa pertama. Lampiran, hasil tool, dan status internal sesi provider tidak dipulihkan.

Gunakan `vanta agent quota` untuk semua profil atau tambahkan nama atau ID profil. Codex membaca log sesi akun, Antigravity menjalankan `agy usage --json`, dan Claude memakai data terakhir yang disimpan desktop. Di TUI, laporan Claude dari sesi aktif memperbarui angka tersebut.

Baris di bawah kotak pesan menampilkan agent, model, dan direktori kerja. Jika ruang cukup, sisa kuota dan pemakaian konteks juga tampil. Ketik `/quota` untuk memperbarui kuota dan melihat waktu menuju reset.

Di akhir respons, TUI menampilkan jumlah token untuk satu permintaan beserta jawabannya. Tanda `— token` berarti agent tidak melaporkan angka tersebut. Pemakaian konteks di bawah kotak pesan dihitung terpisah.

| Tombol atau perintah | Aksi |
| --- | --- |
| Ctrl+A atau `/agent` | Pilih profil untuk thread baru |
| Ctrl+R atau `/resume` | Cari thread aktif di folder ini berdasarkan judul atau profil |
| Ketik `/` | Saran perintah TUI dan agent muncul saat mengetik. Pilih dengan ↑/↓, lengkapi dengan Tab, atau tutup saran dengan Esc tanpa menghapus draf |
| `/` atau `/help` lalu Enter | Cari perintah TUI dan agent. Enter memasukkan perintah ke editor agar argumennya bisa dilengkapi sebelum dikirim |
| `/model` | Cari dan ganti model untuk sesi aktif jika didukung agent. Pilihan ini tidak mengubah profil |
| Ctrl+T atau `/activity` | Lihat rencana, status 50 tool terakhir, dan pemakaian konteks yang dilaporkan agent. Ctrl+T juga bisa digunakan saat agent bekerja |
| Tab di panel aktivitas atau `/timeline` | Beralih antara ringkasan dan kronologi 500 kejadian terakhir di sesi ini. Waktu dihitung dari awal tiap pesan |
| Enter saat agent bekerja | Masukkan pesan ke antrean. Pesan dikirim satu per satu setelah respons sebelumnya berhasil |
| Ctrl+G atau `/queue` | Pilih pesan dengan ↑/↓. Enter mendahulukannya setelah respons aktif atau melanjutkan antrean yang dijeda. Del menghapus pesan. Tombol e memindahkan pesan ke draf kosong untuk diedit dan dikirim ulang |
| `/new` | Mulai thread baru dengan profil yang sama |
| Enter | Kirim pesan |
| Ctrl+J atau Alt+Enter | Sisipkan baris baru. Shift+Enter juga bisa jika terminal membedakannya dari Enter |
| `/skills` | Cari dan pilih skill dari `~/.agents/skills`. Bisa juga langsung ketik `/nama-skill` lalu Tab atau Enter, tambahkan tugas, dan tekan Enter untuk mengirim |
| `@` atau `$` | Sisipkan file proyek atau skill di tengah pesan. Jika nama skill sama dengan perintah TUI atau agent, gunakan `$nama-skill` atau pilih lewat `/skills` |
| `/image <path>` | Lampirkan gambar sebelum mengetik pesan. Gunakan Tab untuk melengkapi path proyek lalu Enter untuk melampirkan. Ulangi untuk beberapa gambar. `/detach` melepas gambar terakhir |
| Klik dan seret | Blok teks percakapan. Saat mouse dilepas, teks otomatis disalin. Jika terminal memblokir akses clipboard, gunakan F2 |
| F2 | Blok teks dengan menyeret mouse, lalu salin dengan pintasan terminal (biasanya Ctrl+Shift+C). Tampilan berhenti bergulir sementara agent tetap bekerja. Gunakan PgUp/PgDn untuk berpindah halaman. Tekan F2 atau Esc untuk kembali. Di banyak terminal, Shift + seret juga bisa langsung memilih teks |
| Roda mouse atau PgUp / PgDn | Gulir percakapan, termasuk saat agent masih menjawab. Gunakan ↑/↓ untuk menggulir satu baris saat kotak pesan kosong |
| Ctrl+End | Kembali ke respons terbaru dan ikuti teks yang masuk. End juga bisa digunakan saat kotak pesan kosong |
| Esc | Batalkan pilihan, izin, atau respons aktif |
| Ctrl+Q atau `/exit` | Keluar |

Respons agent ditampilkan dengan format Markdown, termasuk saat teks masih masuk dan setelah resume. Lampiran PNG, JPEG, GIF, dan WebP maksimal 10 MiB per gambar memerlukan agent yang mendukung gambar. Gambar dibaca dari file saat dikirim. Riwayat hanya menyimpan nama gambar.

Di atas kotak pesan, Vanta menampilkan waktu berjalan, jumlah tool, dan aktivitas terkini. Pembatalan atau kegagalan menjeda antrean. Antrean dan kronologi hanya tersedia selama sesi TUI berjalan. Selesaikan atau kosongkan antrean sebelum berpindah thread.

Gunakan `vanta agent resume <id>` untuk membuka thread tertentu. Perintah dengan pesan awal atau melalui pipe tetap memakai mode teks tanpa riwayat, dengan folder kerja profil jika diatur. Tool MCP desktop belum tersedia. Akun bernama didukung untuk Codex dan Vibe.

Di terminal Linux, CLI meminta master password saat database terkunci. Untuk memasok password melalui pipe di semua platform, gunakan `vanta agent --password-stdin chat Codex "pesan"` dengan master password dari pengelola password melalui stdin. Permintaan izin Agent dapat dijawab dengan nomor pilihan di terminal interaktif. Pada masukan melalui pipe, permintaan izin dibatalkan.

## Cara kerja

```
UI (Vue) ──IPC──> vanta (user) ──> vanta --via-daemon ──/run/vanta.sock──> vanta --daemon (root, systemd)
                                                                                            └─> vanta --helper ──> openfortivpn
```

Paket `.deb` memasang service systemd `vanta.service`. Setiap koneksi ke socket diperiksa lewat polkit (aksi `id.okuru.vanta.daemon`): user di sesi lokal yang aktif diizinkan tanpa password, sama seperti VPN di NetworkManager. Status: `systemctl status vanta`.

Tanpa daemon (mis. AppImage, atau `VANTA_NO_DAEMON=1`), app memakai `pkexec vanta --helper` dan meminta password admin seperti sebelumnya.

Helper menerima profil dan password lewat stdin, memvalidasi input, lalu menjalankan openfortivpn dengan `-c /dev/null` agar hanya profil itu yang dipakai. Baris `stop` atau tertutupnya pipe (mis. aplikasi ditutup) menghentikan tunnel.

Di Windows tidak ada daemon: `vanta --via-uac <mode>` (user) meminta izin UAC, lalu `vanta <mode> --pipe …` (admin) menjalankan program VPN. Keduanya terhubung lewat named pipe yang hanya bisa dibuka pemiliknya dan Administrators. Config dan password dikirim lewat stdin. Hanya config WireGuard yang sempat ditulis ke file, di folder khusus admin, lalu dihapus saat Disconnect. Bila helper mati, program yang dijalankannya langsung ikut mati. Tunnel WireGuard tidak ikut mati karena berjalan sebagai service. Sisa tunnel itu dibersihkan saat profil yang sama di-Connect lagi.

## Development

Frontend: Vue 3 + Vite + Tailwind v4 + shadcn-vue (komponen di `ui/src/components/ui`). Pasang dependensi sekali:

```bash
cd ui && npm install && cd ..
```

Lalu dari root proyek (`package.json` di sana hanya berisi script, jadi tidak perlu `npm install`):

```bash
npm run dev                        # aplikasinya; menjalankan Vite dev server otomatis
npm run dev:light                  # uji aplikasi native dengan hasil build UI
npm run dev:ui                     # hanya UI, di browser: http://localhost:1420
npm run build:ui                   # cek tipe + build UI ke ui/dist
npm run build:linux                # paket .deb (sama dengan `npm run build`)
npm run build:linux -- --install   # sekaligus memasangnya (sudo); daemon di-restart, jadi VPN aktif terputus
npm run build:mac                  # .app dan .dmg universal; hanya di macOS, dengan kedua target Rust terpasang
npm run build:windows              # mengunduh sing-box, lalu membuat installer .exe; hanya di Windows
cd src-tauri && cargo test
```

`dev:ui` mengganti backend Tauri dengan data contoh (`ui/src/preview-mock.js`): tidak ada yang benar-benar tersambung atau disimpan, dan terminal (SSH maupun lokal) memakai shell tiruan. Simulasi ini tidak aktif di dalam aplikasi dan tidak ikut di build.

Saat mengembangkan Vanta dari Vanta yang sudah terpasang, gunakan `dev:light` untuk menguji aplikasi native dengan beban server UI yang lebih rendah. Mode ini membangun UI saat mulai, membatasi Cargo ke dua job, dan memakai profil data dev yang sama dengan `dev`. Jalankan kembali perintah untuk memuat perubahan. Kedua mode memakai port 1420, jadi jalankan satu per satu.

GitHub Actions (`.github/workflows/build.yml`) menjalankan test lalu membuat `.deb`, `.dmg`, dan installer Windows setiap ada push ke `main`, pull request, atau dijalankan manual dari tab Actions. Unduh paketnya di bagian **Artifacts** pada run tersebut (perlu login GitHub, dan ada masa berlakunya). Bila build satu OS gagal, build OS lain tetap berjalan.

**Rilis:** samakan `version` di `src-tauri/tauri.conf.json` dan `src-tauri/Cargo.toml` (jalankan `cargo check` di `src-tauri` supaya `Cargo.lock` ikut diperbarui), commit dan push, lalu push tag dengan versi yang sama:

```sh
VERSION=x.y.z # sesuaikan dengan versi yang baru diisi
git tag "v$VERSION" && git push origin "v$VERSION"
```

Setiap OS terbit di [Releases](https://github.com/okuru-id/vanta/releases) segera sesudah paketnya selesai dibuat. OS pertama yang selesai membuat rilis beserta catatan perubahan otomatis, dan OS lain menambah paketnya kemudian. Build berhenti bila tag tidak cocok dengan versi di `tauri.conf.json`. Bila satu OS gagal, OS lain tetap terbit; jika penyebabnya sementara, pakai **Re-run failed jobs**.

**Kunci pembaruan:** sebelum rilis terbit, `scripts/sign-release.mjs` menandatangani paketnya dan membuat `latest.json` yang dibaca aplikasi. Public key-nya ada di `tauri.conf.json`. Private key-nya disimpan sebagai secret `TAURI_SIGNING_PRIVATE_KEY` di environment GitHub `release`, yang sebaiknya hanya bisa dipakai tag `v*`. **Simpan cadangannya.** Bila hilang atau diganti, aplikasi yang sudah terpasang menolak semua pembaruan dan harus dipasang ulang secara manual. Siapa pun yang memegangnya bisa membuat pembaruan yang diterima aplikasi.

**Menaikkan versi sing-box:** format config-nya sering berubah. Ubah `VERSION` dan `SHA256` di `scripts/fetch-sing-box.mjs`, lalu cek config Vanta dengan versi yang sama: `SING_BOX=/path/sing-box cargo test -- --ignored sing_box` (di `src-tauri`). Saat `npm run dev` di Windows, letakkan `sing-box.exe` di folder yang sama dengan `vanta.exe` (`src-tauri\target\debug`).

Tambah komponen shadcn-vue baru dari `ui/`: `npx shadcn-vue@latest add <nama>`.

Saat `npm run dev`, jika daemon dari paket terpasang, helper yang dijalankan adalah `/usr/bin/vanta` milik paket, bukan build dev. Untuk menguji perubahan helper, jalankan dengan `VANTA_NO_DAEMON=1`. Daemon juga bisa diuji tanpa root di build debug, dari `src-tauri/`:

```bash
VANTA_SOCKET=/tmp/of.sock VANTA_SKIP_POLKIT=1 ./target/debug/vanta --daemon
```

Di Linux butuh `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libdbus-1-dev`, `libayatana-appindicator3-dev`, dan `tauri-cli` 2.
