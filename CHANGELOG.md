# Changelog

Semua perubahan penting pada Vanta dicatat di file ini.

Format mengikuti [Keep a Changelog](https://keepachangelog.com/id/1.1.0/), dan versi mengikuti [Semantic Versioning](https://semver.org/).

## [0.3.8] - 2026-12-26

### Ditambahkan

- **Menu Video**: mengubah satu topik menjadi video edukasi bernarasi 30, 45, 60, atau 90 detik, vertikal 9:16 atau horizontal 16:9, lalu mengekspornya ke MP4 beserta subtitle SRT di folder Video/Vanta. Ekspor memerlukan FFmpeg yang terpasang di komputer.
- **Naskah oleh AI** lewat profil agent Vanta, kunci API, atau salin-tempel. Seluruh naskah bisa ditulis ulang dengan komentar revisi, dan satu adegan bisa ditulis ulang dari catatan lalu diurungkan. Naskah dan ilustrasi dibuat AI, jadi periksa faktanya sebelum dipublikasikan.
- **Kerangka cerita**: **Proses** mengikuti satu tokoh seperti film pendek, dan **A lawan B** mengadu dua pihak ronde demi ronde sampai tebakan dan kesimpulan.
- **Ilustrasi per adegan** yang digambar AI, dengan pilihan gaya **Canvas 2D** atau **Three.js 3D** (cahaya, bayangan, kabut, dan kamera bergerak). Tanpa WebGL, video memakai gambar 2D.
- **Suara dan musik**: narasi ElevenLabs, Supertonic, atau rekaman sendiri yang dipotong per kalimat. Musik latar disusun mengikuti cerita, mengecil saat narasi, dan volumenya bisa diatur 0–200%.

### Diubah

- **Menu alat di sidebar dikelompokkan** menjadi Jaringan, Server, Keamanan, dan Sistem. **File** kini ikut tampil di sana.
- **Pencarian global menemukan pengaturan dari isinya**, bukan hanya dari nama tab.
- **Tombol terminal** pindah ke baris sendiri sehingga tidak lagi menutupi teks. Garis pemisah panel mengikuti warna tema dan jarak tepi terminal lebih rapat.
- WebGL diaktifkan di Linux untuk gaya video 3D.
- Build Nightly berjalan tengah malam WIB dan memakai tanggal WIB.

### Diperbaiki

- **Formulir yang belum disimpan tidak lagi hilang diam-diam** saat berpindah menu, tab terminal, atau thread: Vanta meminta konfirmasi dulu, termasuk bila yang berubah hanya password.
- Tombol **sesi lain** di Ringkasan membuka Terminal, bukan daftar SSH.
- Pesan gagal di halaman Kunci SSH tampil sebagai galat.

## [0.3.7] - 2026-12-23

### Diubah

- **Peringkasan otomatis riwayat agent kini mati secara bawaan**, juga setelah memperbarui dari 0.3.6. Aktifkan lewat **Pengaturan → Keamanan → Ringkas riwayat lama otomatis** bila ingin database tetap kecil. Riwayat yang sudah diringkas 0.3.6 hanya bisa kembali dari backup yang lebih lama.
- **Bersihkan riwayat lama** kini menjelaskan bahwa pesan yang sangat panjang juga dipotong permanen, bukan hanya isi tool.
- Memasang master password menghapus salinan pengaman database yang belum terenkripsi.

### Diperbaiki

- **Pemulihan database yang gagal tidak lagi merusak data yang ada**: backup diperiksa dan dicoba dibuka sebelum database aktif diganti, dan database lama dipasang kembali bila penggantinya gagal dibuka.
- **Database sebelum pemulihan disimpan** sebagai `vanta-before-restore-….db` di folder konfigurasi (3 salinan terakhir) dan bisa dipilih lagi lewat **Pulihkan…**. Tanpa master password, salinan ini memuat rahasia tanpa enkripsi.
- Backup lama yang dipulihkan tidak lagi langsung diringkas saat Vanta dibuka.

## [0.3.6] - 2026-12-23

### Ditambahkan

- **Ekspor gambar dari Studio**: simpan frame atau seleksi sebagai PNG transparan 1×–4× atau SVG mandiri dari tab **Desain**. Font tidak disertakan dalam SVG.
- **Ekspor dan impor file desain (JSON)** beserta halaman, gaya, komponen, prototipe, dan gambarnya. Dokumen rusak ditolak tanpa mengubah proyek.
- **Beberapa Agent dapat mengerjakan Studio bersamaan** dalam satu proyek, termasuk di halaman yang tidak sedang dibuka. Bentrokan diperiksa per layer dan setiap Agent punya kursor bernama.
- **Kursor Agent di kanvas** menggambar, mengetik, dan memindahkan layer. Agent kini membangun desain bertahap, maksimal 12 layer baru per langkah.
- **Palet bentuk Studio** dengan lebih banyak bentuk dan elemen UI (Tombol, Badge, Input, Kartu). Seret untuk menentukan ukuran atau klik untuk ukuran bawaan. **Fokus kanvas** (`Ctrl`/`⌘` + `\`) menyembunyikan panel samping.
- **Gambar chat ke Studio**: masukkan tangkapan layar dari chat ke kanvas. Agent dapat menambahkan gambar lewat tool `studio_image`.
- **Panel konteks sesi** menampilkan pemakaian token, rasio cache, dan perkiraan kategori, dengan tampilan Raw dan ekspor JSON.
- **Backup dan pemulihan database** di **Pengaturan → Keamanan**, dalam berkas terkompresi. Backup memuat data rahasia, jadi simpan di tempat aman.
- **Agent dari terminal SSH** mengenali server tujuan, termasuk SSH manual dan `gcloud compute ssh` di Linux.
- **Telegram**: `/account` dan `/model` untuk mengganti akun dan model. `/agent` kini memilih Agent dahulu, lalu akunnya.
- **Hapus semua thread arsip** sekaligus dari dialog **Arsip thread**, dengan konfirmasi. Worktree tidak ikut dihapus.
- **Detail pointing** di chat menampilkan selektor, ukuran, dan teks elemen yang ditunjuk di browser.

### Diubah

- **Riwayat lama agent diringkas otomatis** paling sering sekali seminggu agar database tetap kecil. Di setiap thread, 50 entri terbaru tetap utuh; entri lebih lama yang melebihi 4 KiB diringkas **permanen**, termasuk gambar, diff, dan keluaran tool di dalamnya.
- **Studio lebih ringan pada halaman besar**: edit hanya menggambar ulang layer yang berubah, pan tidak lagi tersendat di tengah gestur, dan zoom keluar memakai jauh lebih sedikit memori GPU. Pada halaman uji 1.000 layer, waktu proses per ketukan teks turun dari 436 ke 96 ms.
- **Zoom Studio hingga 600% tetap tajam**, dengan tombol langsung di toolbar sebagai pengganti dropdown.
- **Tangkapan browser untuk agent lebih cepat**: gambar dibatasi 1280 piksel dan teks halaman dibaca sesuai urutannya.
- **Layar dengan laju tinggi** kini diikuti di Linux, tidak lagi terbatas 60 Hz.
- Pemakaian memori chat berkurang selama giliran agent yang panjang.

### Diperbaiki

- Jarak antarproyek di sidebar thread kini seragam, berapa pun jumlah thread di dalamnya.
- Chat tetap mengikuti balasan terbaru saat isinya berubah tinggi.
- Pemakaian sumber daya di bilah bawah tidak lagi kosong setelah jendela disembunyikan.
- Memasukkan gambar chat ke Studio tidak lagi diblokir kebijakan keamanan aplikasi.

## [0.3.5] - 2026-12-21

### Ditambahkan

- **Vanta Studio**: editor desain di dalam workspace Agent dengan chat Agent di kiri, kanvas di tengah, dan panel desain di kanan. Tab **Layer** memuat file, halaman, dan daftar layer; tersedia **Pustaka** komponen (varian, instance, gaya bersama), **Prototipe** (frame awal, interaksi klik, overlay), dan **Presentasi** (`Shift+Enter`, `H` untuk area klik, `←` kembali, `R` mulai ulang). Dokumen, pustaka gaya, dan gambar disimpan per proyek di SQLite Vanta.
- **Impor gambar, SVG, dan ikon Lucide** ke kanvas lewat seret berkas, tempel, `Shift+I`, atau `I`. Fitur **Isi**, **Fit/Cover/Crop**, dan pencarian ikon dengan kata kunci Indonesia; SVG impor dirender sebagai gambar dan tidak masuk DOM editor.
- **Ekspor kode** HTML dengan CSS inline atau komponen Vue 3 + Tailwind (mengenali tombol/badge shadcn-vue), lengkap dengan data gambar. **Simpan file** lewat dialog native dan **Terapkan via Studio AI** untuk menyesuaikan kode ke workspace.
- **Tool MCP Studio** (`studio_read`, `studio_apply`, `studio_screenshot`, `studio_export`) dengan validasi revisi dan satu langkah undo per batch perubahan.
- **Akses Telegram**: token, ID pengguna, pilihan thread, izin, dan pilihan Agent kini tersimpan di `vanta.db` (terenkripsi bila master password aktif) dan bot otomatis menyambung kembali setelah Vanta dibuka. `/threads` dikelompokkan per project, ada `/projects`, tombol cepat (`≡ Threads`, `📁 Projects`, `＋ Baru`, `🤖 Agent`), perpindahan lewat pesan seperti "pindah ke thread 2", serta `/status` dan `/stop` dengan tombol aksi.
- **Zoom halaman di Agent Browser** (`Ctrl` + roda mouse, `Ctrl` + `+`/`-`/`0`) dan **zoom gambar** di pratinjau file serta lampiran chat (tombol zoom, roda mouse, geser/pan).

### Diubah

- **WebView tab browser yang menganggur dilepas otomatis** setelah 60 detik di latar belakang, lalu dimuat ulang dari URL terakhir saat tab ditampilkan atau dibutuhkan tool. Tab tersembunyi ditunda pemuatannya. Tab dengan perubahan isian, media berjalan, DevTools, atau sedang dipakai agent tetap hidup; riwayat mundur/maju halaman yang dilepas tidak dipulihkan.
- **Rincian memori di bilah bawah** kini menampilkan RAM, swap (SwapPss, Linux), dan total RAM + swap terpisah, dengan tanda “—” bila data tidak tersedia. Footer tetap menampilkan RAM fisik.
- **Jendela browser terpisah**: baris tab dan alat pilih pindah ke bilah judul, dan bilah judul kini dapat digeser atau klik ganda untuk memaksimalkan.
- **Dialog Terminal → Snippets**: panah atas/bawah menyorot item lewat state sambil fokus tetap di kolom cari, `Enter` menjalankan item yang disorot, dan snippet yang terakhir dipakai tampil paling atas.
- **Pemilih akun Agent** menampilkan akun satu provider sebagai tombol pill dengan tanda centang, bukan dropdown.
- Riwayat balasan chat yang panjang dipratinjau di Rust sebelum dikirim ke WebKit, dan indikator **Working** tetap di atas balasan.
- Jawaban AI muncul bertahap per kata dengan animasi Anime.js `scrambleText` yang mengikuti pengaturan kurangi gerakan.

### Diperbaiki

- **Jendela browser terpisah dapat di-resize di Linux**: pegangan resize dipasang ke child WebView jendela tersebut.
- **Dropdown dan popup halaman tidak lagi tertutup** saat mode pointing aktif: overlay di penyorot elemen dipindah ke Shadow DOM sehingga DOM halaman tidak berubah saat kursor bergerak.
- **Salin kode** di blok kode AI kini menampilkan toast error bila penyalinan gagal, dan gaya blok kode di mode gelap tidak lagi bergantung pada `:global`.
- Dialog Snippets tidak lagi memindahkan fokus keluar dari kolom pencarian saat memilih dengan keyboard.

## [0.3.4] - 2026-12-20

### Ditambahkan

- **Jendela terpisah untuk Agent Browser** tetap terhubung ke percakapan asal. Menutup jendela mengembalikan browser ke panel Agent. Tab dimuat ulang saat berpindah jendela sehingga isian yang belum disimpan bisa hilang.
- **Tombol hapus** tersedia langsung di tabel Koneksi, VPN, SSH, dan Kunci SSH dengan dialog konfirmasi. Menghapus kunci dari daftar Vanta tetap mempertahankan file di komputer.

### Diubah

- **Browser Proxy dan Agent** kini berbagi tampilan tab, menu ukuran layar, dan alat anotasi. Jendela terpisah mengikuti tema dan kontrol jendela Vanta.
- **Kolom Aksi** menampilkan tombol langsung di setiap baris saat ruang cukup dan mengelompokkannya dalam menu titik tiga saat tabel menyempit.
- **Jawaban AI** muncul bertahap per kata dengan efek buram yang memudar saat streaming. Animasi mengikuti pengaturan kurangi gerakan.

## [0.3.3] - 2026-12-20

### Diubah

- **Mode browser selebar halaman (full-width)** di Agent Workspace: disederhanakan ke satu state (`fullBrowser`) sehingga langsung memenuhi 100% lebar area kerja dengan sidebar otomatis diciutkan, serta mengklik tombol **Chat**, memilih elemen/wilayah, membuka thread, atau mengirim dari terminal langsung mengembalikan tampilan split view dan sidebar.
- **Bilah tab & alamat Agent Browser**: tombol **Chat** diubah menjadi ikon saja dengan indikator status aktif dan jarak vertikal hover yang simetris; tombol **Go** pada bilah alamat dihapus (navigasi cukup menekan Enter).
- **Badge antrean task (queue)**: diubah menjadi pill dengan ikon dan angka yang lebih besar serta lebih jelas saat terdapat task aktif.
- **Daftar thread**: tombol ikon titik tiga (`Ellipsis`) dihapus; opsi **Riwayat delegasi** dipindahkan ke menu klik kanan thread.

### Diperbaiki

- **Ukuran & overlay child WebView Agent Browser (Linux)**: `gtk::Overlay` memakai `Align::Fill` dan menyinkronkan ulang bounds setelah transisi sidebar selesai, serta panel mengambang mini-sidebar ditandai `data-vanta-overlay` agar tidak tertutup WebView.
- **Posisi pet saat Agent Browser terbuka**: pet otomatis bergeser ke kiri panel browser native pada tampilan split view sehingga tidak tertutup.
- **Preview UI (`http://localhost:1420/`) di dalam Agent Browser saat mode dev**: `preview-mock.js` dan plugin Vite khusus `serve` (`vanta-preview-mock-bridge`) mengarahkan `@tauri-apps/api/{core,event}.js` ke bridge mock tanpa mengubah ACL/keamanan, sehingga tidak lagi memicu pesan “Local storage is full or unavailable.” maupun error console ACL (`plugin:event|listen`, `plugin:notification|is_permission_granted`, `plugin:window|start_dragging`).

## [0.3.2] - 2026-12-20

### Ditambahkan

- **Native Child WebView Tauri 2 untuk Agent Browser**: menampilkan situs lokal maupun internet lintas-origin langsung di panel browser beserta DevTools (Web Inspector), preset viewport responsif (Desktop, Tablet 768px, Mobile 390px, dan ukuran kustom), badge error console & network, serta tool MCP tambahan (`browser_snapshot`, `browser_screenshot`, `browser_console`, `browser_network`, `browser_viewport`).
- **Mode anotasi gambar di Agent Browser**: 5 pilihan bentuk (**Gambar bebas**, **Panah**, **Kotak**, **Lingkaran/elips**, **Garis lurus**), tombol **Urungkan** & **Bersihkan**, serta tombol **Kirim ke chat** agar pengguna dapat menyelesaikan anotasi terlebih dahulu sebelum dikirim.
- **Pilihan tema & warna lebih luas di Pengaturan → Tampilan**: 16 preset tema siap pakai (otomatis menyesuaikan mode Terang/Gelap), 18 warna aksen beserta pemilih hex kustom, serta 26 latar (Klasik dan Editor).
- **Tab Provider OpenCode** di pengaturan profil agent untuk mengelola provider langsung dari berkas konfigurasi OpenCode (`opencode.json`/`opencode.jsonc`), termasuk deteksi provider/model aktif, variabel environment, kredensial tersimpan, dan uji koneksi.

### Diubah

- **Tools → Proxy**: opsi **Proxy source** dan **Fetch exit IP country** dipindah ke modal dialog sebelum **Fetch list**, filter **Exit IP country** kini menyesuaikan negara dari data yang ada, serta pengurutan 3 arah dipindah langsung ke header tabel.
- Gaya hover header tabel yang dapat diurutkan diseragamkan agar hanya mengubah warna teks tanpa latar pil di seluruh datatable.
- Animasi perpindahan tab sidebar **Agent / Tools / Terminal**, indikator aktivitas agent, blok kode, serta penghematan memori heap host saat jendela disembunyikan ditingkatkan.

### Diperbaiki

- Tooltip, modal dialog (termasuk pratinjau wilayah/gambar), popover, select, Command Palette, dan menu konteks tidak lagi tertutup oleh native child WebView Agent Browser.
- **Pick region** di Agent Browser kini memotong gambar tepat pada area kotak yang dipilih (bukan seluruh halaman), dan mode **Draw** tidak lagi langsung mengirim coretan ke chat secara otomatis.

## [0.3.1] - 2026-12-19

### Ditambahkan

- Saluran pembaruan **Stabil** dan **Nightly** di pengaturan aplikasi beserta alur build nightly otomatis.
- Jembatan MCP Vanta otomatis untuk sesi agent **Pi** (`pi-acp`) sehingga tool MCP Vanta dapat langsung dipakai oleh Pi.
- Indikator ukuran basis data SQLite (**DB**) beserta rincian berkas utama, WAL, dan SHM di footer sumber daya.
- Animasi indikator proses agent (gelombang 3×3) dan animasi masuk teks respons streaming memakai Anime.js yang hemat sumber daya.
- Dukungan metadata model (jendela konteks, batas token, penalaran, modalitas input) pada pengaturan provider Pi serta cache daftar model agar pemilih model tetap menampilkan model terakhir saat thread belum tersambung.

### Diubah

- Tab pengaturan **Umum**, **Notifikasi**, **Keamanan**, dan **Tentang** digabung menjadi satu pada tab **Umum** dengan kata kunci pencarian global yang tetap menjangkau semua bagian.
- Penggunaan RAM WebKitGTK di Linux lebih hemat melalui pengaturan tekanan memori, pembersihan cache saat jendela tersembunyi, penonaktifan fitur WebView yang tidak dipakai, dan penyetelan batas memori JSC/glibc yang tidak diwariskan ke terminal atau CLI agent.

### Diperbaiki

- Dialog konfirmasi saat menghapus provider Pi (dan dialog konfirmasi di atas modal lain) tidak lagi terkunci atau tidak bisa dioperasikan.
- Animasi proses kerja agent tidak lagi macet di awal atau saat respons mulai masuk di WebKitGTK.
- Perbaikan tampilan modal, indikator penggunaan konteks, seret-lepas urutan project, dan pengelolaan provider Pi.

## [0.3.0] - 2026-12-19

### Ditambahkan

- Profil Pi menyimpan API key, model default, dan tingkat berpikir per provider. Tombol **Uji koneksi** memakai pengaturan yang sedang diedit.
- Profil OpenCode dan Jcode mendukung beberapa provider kustom yang kompatibel dengan OpenAI Chat Completions. Setiap provider dapat memiliki URL dasar, API key yang disimpan di vault, dan daftar model sendiri. Pilih model default dan uji koneksi dari formulir profil.
- Halaman **Docker** mengelola container, image, jaringan, dan volume di mesin lokal atau host SSH. Lihat log, statistik, dan pemetaan port container dari halaman ini.
- MCP Vanta menyediakan operasi terminal, SSH, SFTP, tunnel, SQLite, dan pengaturan workspace. Tindakan seperti mengirim perintah atau membaca output terminal meminta konfirmasi.
- Panel Agent dapat dibuka dari terminal dan memilih thread berdasarkan folder kerja. Browser Agent menyediakan kontrol pemilihan elemen, wilayah, dan anotasi.

### Diubah

- Menu **Snippets** di terminal membuka dialog dengan pencarian nama, tag, dan isi perintah. Snippet favorit tampil di atas, dan hasil dijalankan di panel yang membuka dialog.
- Daftar workspace memakai pencarian dan filter yang konsisten. Navigasi sidebar, daftar sesi terminal, dan panel pengelolaan proxy juga diperbarui.
- Kuota Codex di desktop dibaca untuk akun profil yang dipilih. Tombol muat ulang mengambil data terbaru.

## [0.2.4] - 2026-12-17

### Ditambahkan

- Di Linux, indikator RAM di footer menampilkan rincian memori binari Vanta, pustaka bersama, heap, dan setiap proses WebView saat data tersedia.

### Diubah

- Sidebar kini memiliki tiga tab berikon **Agent**, **Tools**, dan **Terminal**. Mode mini menampilkan ikon saja.
- Daftar sesi terminal berpindah ke sidebar. Klik kanan untuk mengelola sesi atau seret untuk mengubah urutannya. Tombol aksi mengambang di kanan atas terminal.

### Diperbaiki

- Pesan langsung muncul di chat saat agent masih menyambung. Indikator pemuatan berhenti jika koneksi gagal atau dibatalkan.
- Teks terminal memiliki jarak dari tepi kiri. Garis header sidebar dan terminal kini sejajar.

## [0.2.3] - 2026-12-17

### Ditambahkan

- **Agent dari terminal** dengan `vanta agent`: TUI layar penuh tanpa aplikasi desktop. Pilih profil, lanjutkan thread (`resume`, `threads`, `list`), cek kuota, atau mulai chat langsung (`vanta agent chat Codex "pesan"`). Respons ditampilkan dengan Markdown, mendukung lampiran gambar, antrean pesan, panel aktivitas (`Ctrl+T`), pemilihan skill, seleksi teks dengan mouse, dan permintaan izin yang dijawab lewat terminal. Di Linux, CLI meminta master password saat database terkunci, atau gunakan `--password-stdin`.
- **Chat langsung dari Telegram**: `/threads` untuk memilih thread, pesan biasa untuk melanjutkan percakapan, `/agent` untuk memilih Agent lewat tombol beserta model dan sisa kuota, serta `/new` untuk memulai thread baru yang otomatis dibagikan ke Telegram. Bot menampilkan indikator mengetik selama agent bekerja dan membagi jawaban panjang hingga empat pesan.
- Opsi **Bagikan semua thread induk** dan **Izin tindakan jarak jauh** di pengaturan Telegram, dengan pengaturan thread terpisah untuk browser HP.
- Kuota agent dibaca sekali dan dipakai bersama oleh footer, Preferensi, dan Telegram untuk akun yang sama. Perintah `vanta agent quota [profil]` tersedia dari CLI.

### Diubah

- RAM proses utama dan WebKit lebih hemat: ambang `mmap` glibc disetel ulang, pembacaan riwayat besar tidak lagi menahan buffer di heap pekerja, jawaban AI panjang di luar jendela terakhir diringkas di memori dan diisi ulang saat terlihat, jendela utama hanya dibuat saat dibutuhkan, chat menganggur dilepas dari memori, serta pemeriksaan versi, autentikasi, dan kuota CLI berjalan bergiliran dengan batas satu proses.

### Diperbaiki

- Log sesi Codex dibaca baris demi baris saat kuota tidak ditemukan di akhir berkas sehingga berkas besar tidak lagi dimuat utuh ke memori.

## [0.2.2] - 2026-12-15

### Ditambahkan

- **Preferensi → Akses HP** memungkinkan Anda membaca thread Agent yang dipilih dari browser HP lewat Tailscale atau chat pribadi dengan bot Telegram. Anda bisa memberi izin untuk membalas, meninjau delegasi, dan menghentikan tugas. Vanta desktop harus tetap berjalan.
- Ikon pesawat kertas di sebelah ikon pengaturan pada footer langsung membuka pengaturan Telegram.
- Tombol **Login** untuk MiniMax Code di **Preferensi → Agent** menjalankan `mcode login` di terminal lokal untuk akun bawaan.

### Diubah

- Sidebar otomatis mengecil saat panel File, editor kode, atau Git dibuka di Agent dan kembali ke ukuran sebelumnya saat panel ditutup.
- Tampilan log aktivitas, proxy, terminal, pencarian global, indikator token, dan ikon Manajer Task diperbarui.

### Diperbaiki

- Menutup browser di Agent mengembalikan tampilan sebelumnya di setiap thread. Tab file dan posisi editor tetap terjaga. Pemeriksaan berkala Git dijeda saat panel tersembunyi.
- Vanta memuat ulang ligatur font setelah kunci dibuka dan membaca preferensi bahasa saat memulai aplikasi.

## [0.2.1] - 2026-12-15

### Diubah

- Chat biasa lebih hemat token input. Agen mengambil daftar profil saat pengguna meminta delegasi. Jika MCP tidak tersedia, agen bisa meminta daftar ringkas satu kali dalam giliran yang sama.
- Vanta mengirim konfigurasi tim pada awal sesi, saat konfigurasi berubah, dan setelah `/compact`. Instruksi pengelolaan tugas dan instruksi umum MCP juga lebih ringkas.

## [0.2.0] - 2026-12-14

### Diubah

- Rilis minor ini membawa pembaruan ruang kerja dari `v0.1.52`, termasuk palet pencarian global baru, pemisah sidebar yang bisa digeser, Explorer di kanan editor, dan tampilan Terminal yang lebih ringkas.

## [0.1.52] - 2026-12-14

### Ditambahkan

- Bagian **Agent Threads** bisa diciutkan seperti **Workspace Tools**. Saat keduanya terbuka, pemisah selebar sidebar bisa digeser atau diatur dengan tombol panah untuk membagi tinggi kedua daftar. Pilihan tinggi dan status bagian disimpan.
- Klik indikator RAM di footer untuk melihat pemakaian memori proses Vanta, WebView, dan jumlah keduanya.

### Diubah

- Pencarian global memakai satu palet untuk mencari halaman, aksi, koneksi, thread, file, dan data ruang kerja. Palet menyediakan filter kategori, pratinjau, menu aksi, serta riwayat hasil terbaru. Hasil dari daftar berhalaman membuka baris yang sesuai.
- **Overview** tampil paling atas. Halaman daftar mengikuti tata letak **Connections** dengan kartu ringkasan, baris aksi, dan tabel yang konsisten. Kartu ringkasan lebih ringkas dan memakai latar polos.
- Explorer di editor file thread pindah ke kanan, dengan editor di tengah saat chat terbuka.
- Kartu ringkasan dihapus dari halaman **Agent** dan **Terminal**. Tab dan padding Terminal dirapatkan agar sesi mendapat lebih banyak ruang.

## [0.1.51] - 2026-12-14

### Diubah

- Menempatkan kolom pencarian global tepat di tengah header dengan tata letak yang tetap proporsional saat sidebar normal, diciutkan, maupun dilebarkan maksimum.
- Menghapus ikon kaca pembesar Find dari header chat Agent; pencarian respons dalam thread tetap tersedia lewat `Ctrl+F` (`Cmd+F` di macOS).

### Diperbaiki

- Memperbaiki crash `WebKitWebProcess` yang membuat jendela Vanta menghilang saat ukuran jendela diubah di Linux dengan mempertahankan kebijakan akselerasi grafis bawaan WebKitGTK pada WebView utama.
- Menambahkan pencatatan log aktivitas `web_process_terminated` serta muat ulang otomatis yang dibatasi jika proses WebView utama di Linux berhenti mendadak.

## [0.1.50] - 2026-12-14

### Ditambahkan

- Tool MCP `ssh_ubuntu_upgrade` dan `ssh_ubuntu_upgrade_status` membuka pembaruan paket Ubuntu di tab SSH dan melaporkan hasil serta kebutuhan reboot.

### Diubah

- Pencarian global pindah ke header dan menampilkan hasil lintas menu. Hasil mencakup profil VPN dan SSH, thread Agent, tim Orkestrator, Proxy, Snippets, Vault, serta Log.
- Kontrol impor dan tambah VPN, serta pengaturan terminal dan tambah SSH, pindah ke header tabel. Halaman VPN juga menyembunyikan judul dan deskripsi.
- Panduan Files tampil di bawah panel berkas. Form tambah dan edit Snippets dibuka dalam dialog.
- Saat Workspace Tools terbuka, sidebar membagi ruang sama rata dengan Agent Threads. Kedua bagian dapat digulir secara terpisah.

## [0.1.49] - 2026-12-14

### Diperbaiki

- Memperbaiki tes proxy metadata yang menghentikan pembuatan paket macOS. Soket tes sekarang menunggu permintaan masuk dengan batas waktu.
- Mencegah tes orkestrator gagal saat berjalan bersamaan dengan tes master password.

## [0.1.48] - 2026-12-14

### Diubah

- Menggabungkan tool MCP bawaan ke server `vanta`. Sesi ACP kini memakai satu proses penghubung sambil mempertahankan nama tool dan cakupan tiap thread.
- Membuka riwayat chat dengan indeks ringan dan memuat lampiran hanya untuk halaman yang terlihat. Pratinjau pilihan browser disimpan pada pesan yang memilikinya dan dilepas dari memori saat halaman berganti.
- Menjalankan adapter npm Codex, Claude, dan Pi secara langsung di Linux dan macOS. Jika npm perlu mencari atau memasang adapter, prosesnya berhenti sebelum adapter mulai melayani sesi ACP.

### Diperbaiki

- Meneruskan `CODEX_HOME` lewat lingkungan proses agar profil Codex dengan akun bernama juga memakai peluncuran langsung. Claude tetap bisa memakai CLI yang terpasang sebagai cadangan.

## [0.1.47] - 2026-12-14

### Diubah

- Mengurangi pemakaian RAM WebView saat membuka percakapan Agent yang panjang. Vanta merender pesan di sekitar posisi gulir dan memuat detail keluaran tool saat diperlukan. Pesan lama tetap bisa dicari.
- Membatasi cache gambar dan detail tool hingga sekitar 32 MiB serta menggabungkan pembaruan teks selama Agent menjawab.
- Memuat terminal, pengaturan, dan panel ruang kerja saat dibutuhkan serta mengurangi aktivitas antarmuka ketika jendela disembunyikan ke tray.
- Menonaktifkan akselerasi grafis WebView utama di Linux untuk mengurangi pemakaian RAM.

## [0.1.46] - 2026-12-14

### Ditambahkan

- Server MCP `vanta-vpn` (`vpn_list`, `vpn_add`, `vpn_edit`, `vpn_delete`, `vpn_connect`, `vpn_disconnect`) untuk melihat, mengelola, menyambungkan, dan memutus koneksi VPN dari Agent tanpa berpindah menu.
- Server MCP ruang kerja `vanta-ssh`, `vanta-proxy`, `vanta-snippets`, dan `vanta-logs` untuk mengelola profil dan tab SSH latar belakang, daftar serta Proxy Exit, Snippets, dan membaca riwayat Log terfilter tanpa membuka atau memindahkan menu Vanta.

### Diubah

- Menghapus server MCP `vanta-menu` (`open_menu`) dan menggantinya dengan tool MCP aksi langsung yang tidak mengubah tampilan aktif maupun menimpa draf formulir yang sedang diedit.

### Diperbaiki

- Memperbaiki perintah login multi-akun Codex, Vibe, Claude, dan Antigravity serta peluncuran sesi agent (`acp_start`) di Windows agar berjalan native di PowerShell/`cmd.exe` tanpa sintaks POSIX (`CODEX_HOME=... sh -c ...`).
- Memperbaiki sudut membulat jendela utama di Windows dengan menonaktifkan shadow/bingkai kotak bawaan Tauri serta border/radius DWM yang bertabrakan dengan sudut membulat transparan CSS.

## [0.1.45] - 2026-12-14

### Ditambahkan

- **Threads → Files** mendukung Quick Open, pencarian isi proyek yang mengikuti `.gitignore`, dan navigasi langsung ke baris dan kolom hasil.
- Editor file menambahkan Find & Replace dengan regex, lompat ke baris dan kolom, daftar simbol, folding, word wrap, autocomplete, beberapa kursor, dan penanda masalah sintaks.
- Dua file dapat dibuka berdampingan. Tab dapat dipindahkan, dan semua perubahan dapat disimpan sekaligus.
- Command Palette (`Ctrl+Shift+P`) membuka menu dan menjalankan aksi Vanta dari keyboard.
- Agent dapat membuka menu VPN, SSH, Proxy, Snippets, dan Log lewat tool `vanta-menu.open_menu`.

### Diubah

- **Log** menyimpan 2.000 entri aktivitas terbaru di database lokal. Riwayat dapat dicari dan difilter berdasarkan level, sumber, atau koneksi.
- Log menandai error operasi, error antarmuka, dan anomali seperti operasi lokal yang lambat atau sesi yang berakhir tanpa catatan penutupan. Error berulang digabung dengan penghitung.

## [0.1.44] - 2026-12-14

### Ditambahkan

- Pemilih font di **Pengaturan → Tampilan** menyediakan lebih dari 1.900 font Google yang bisa dicari. Katalog bisa dicari saat offline, dan font tambahan diunduh saat dipilih.
- Filter negara IP keluar pada tabel ProxyFinder berlaku di semua halaman dan bisa dipakai bersama pencarian serta filter protokol.
- Grup proyek di Agent Threads menampilkan ikon proyek jika tersedia, termasuk untuk Git worktree. Proyek tanpa ikon memakai ikon folder.

### Diubah

- Menu **Preferensi** berganti nama menjadi **Pengaturan**. Tata letak Code Editor dan ikon kontrol jendela dirapikan.
- Ikon tray memakai logo Vanta hitam-putih dan berubah hijau saat setidaknya satu VPN tersambung.
- Bagian Terminal di footer lebih sempit. Ikon Pengaturan dan Terminal hanya berubah warna saat diarahkan kursor, dan ikon Terminal tetap berlatar transparan saat aktif.

### Diperbaiki

- Pilihan ligatur untuk font monospace yang mendukungnya kini berlaku di Code Editor dan kolom pesan Agent Chat.

## [0.1.43] - 2026-12-13

### Diperbaiki

- Jendela utama Vanta di Wayland kembali bisa diubah ukurannya dengan menarik tepi atau sudut. Kursor menyesuaikan arah tarikan dan ukuran minimum tetap 960 × 600.

## [0.1.42] - 2026-12-12

### Ditambahkan

- **Ruang kerja ProxyFinder & Proxy Exit** di **Alat ruang kerja → Proxy**:
  - Mendukung 3 sumber daftar proxy (**ProxyLister**, **ProxyScrape** untuk HTTP/SOCKS5, dan **Proxifly** untuk HTTP), impor manual, serta pilihan negara IP keluar sebelum **Ambil daftar**.
  - Menguji kandidat dari perangkat, memverifikasi negara lewat GeoIP IP keluar, dan menyimpan hingga 10 proxy terbaik per pengambilan (memprioritaskan proxy lolos HTTPS lalu latensi terendah), dengan tombol **Tampilkan semua proxy** untuk daftar lama.
  - **Proxy Exit** untuk mengarahkan pengecekan metadata versi agent lewat proxy pilihan, lengkap dengan **Browser Vanta** (jendela WebView bawaan dengan sesi proxy tersendiri dan bilah alamat di Linux dan Windows) serta pilihan **Browser lain** (Chrome, Chromium, Microsoft Edge).
  - Menu **Buka lewat proxy** pada tiap baris proxy untuk meluncurkan browser (termasuk Browser Vanta pada Exit aktif) maupun sesi terminal agent CLI (Claude Code dan Codex CLI) lewat proxy.
- **Paginasi daftar alat ruang kerja** pada tab Proxy, Vault, SSH Keys, dan Snippets, serta ikon bendera negara berdasarkan kode negara IP keluar.

### Diubah

- Menyeragamkan tampilan scrollbar overlay pada daftar thread, arsip, chat, berkas, Git, tugas, dan pemilih opsi.
- Menambahkan dukungan ikon `.desktop` untuk build dev Linux (`Vanta Dev`) serta menonaktifkan aktivasi otomatis Conda pada shell login agent.

### Diperbaiki

- Panel browser dari thread Agent lain tidak lagi mengambil ruang chat saat tersembunyi atau saat berpindah thread.
- Warna latar tema pilihan kini pulih otomatis setelah membuka kunci master password, termasuk migrasi format terenkripsi lama agar layar kunci juga memakai warna latar tersebut.
- Kolom **Negara** pada ProxyFinder kini menampilkan bendera sesuai hasil GeoIP IP keluar dari uji terakhir, bukan data lama dari katalog.
- Menambahkan fallback `tar.exe` bawaan Windows pada workflow build untuk mengekstrak `tauri-cli` jika `unzip` tidak tersedia di Git Bash.

## [0.1.41] - 2026-12-11

### Diperbaiki

- Pemilih agent memeriksa CLI tanpa menjalankannya. Agent yang belum bisa dipastikan tetap tersedia, dan perubahan perintah profil atau pemasangan diperiksa ulang tanpa perlu membuka ulang aplikasi.
- Pemilih kosong menautkan ke Preferensi → Agent untuk mengelola pemasangan dan login.
- Build Windows mengekstrak Tauri CLI melalui PowerShell agar tidak bergantung pada `unzip` dari Git Bash.

## [0.1.40] - 2026-12-11

### Diperbaiki

- Mengurangi jeda animasi dan input saat agent bekerja dengan menyimpan hanya entri riwayat chat yang berubah. Riwayat yang sudah ada tetap bisa dibuka.
- Mengurangi penggunaan memori saat menampilkan riwayat chat dengan menyederhanakan render blok kode.
- Memberi ruang khusus untuk scrollbar di pemilih model agar pintasan dan tanda centang tetap terlihat saat daftar digulir.

## [0.1.39] - 2026-12-11

### Ditambahkan

- Cari teks di seluruh respons agent pada thread aktif dengan `Ctrl+F`, termasuk respons lama yang belum tampil di panel chat.
- Editor file dan blok kode chat mendukung sorotan sintaks Dart. Editor juga mengenali konfigurasi proyek Dart dan Flutter.

### Diubah

- Riwayat chat dibaca dari SQLite saat thread dibuka dan dilepas dari memori saat thread latar ditutup otomatis setelah penyimpanan berhasil.
- Kartu aktivitas menampilkan progres di bawah respons yang sedang ditulis dan memberi warna berbeda pada baris yang ditambah atau dihapus dalam pratinjau diff.
- Pemilih agent menyediakan menu dropdown untuk berpindah akun dalam satu penyedia.
- Nama folder dan cabang Git di bawah chatbox membuka panel Files dan Git. Kuota dipusatkan di footer dan info cabang dipindahkan dari footer.
- Daftar thread di sidebar mini menutup otomatis setelah kursor keluar saat dibuka lewat hover. Daftar yang dibuka lewat klik dapat ditutup dengan mengeklik di luar panel.

### Diperbaiki

- Mengetik lebih responsif saat agent bekerja. Pembaruan streaming menandai riwayat yang perlu disimpan tanpa memindai semua entri, dan timeline thread tersembunyi berhenti dirender.

## [0.1.38] - 2026-12-11

### Ditambahkan
- **Ringkasan aktivitas giliran agent (ACP)**: menggabungkan pemanggilan tool dan *thoughts* per giliran ke kartu aktivitas lipat lengkap dengan timeline dan pratinjau diff.
- **Lazy load riwayat chat**: memuat giliran pesan lebih lama secara otomatis saat menggulir ke atas dengan posisi scroll tetap terjaga.
- **Dialog password native OS**: menampilkan dialog password sistem otomatis saat prompt password terminal muncul ketika jendela Vanta tidak fokus atau diminimalkan.
- **Preview lampiran gambar di bubble pengguna**: menampilkan pratinjau gambar langsung pada pesan pengguna sambil hanya mengirim lokasi file ke agent.

### Diubah
- **Pengelompokan penyedia di rail kiri**: satu penyedia satu ikon di rail kiri dengan tampilan *All providers* dan daftar akun di kolom tengah untuk penyedia multi-akun.
- **Indikator kerja 3×3 bergelombang**: mengembalikan animasi kotak 3×3 bergelombang pada status `Working` di aktivitas giliran.
- **Tombol Terminal di footer**: memindahkan ikon Terminal dari header ke pojok kanan footer.
- **Panel chat & ikon aplikasi**: menghapus sudut membulat (`rounded-t-xl`) di atas panel chat dan memperbarui ikon aplikasi serta tray.

### Diperbaiki
- **Klik notifikasi OS untuk thread**: klik notifikasi pekerjaan thread kini memunculkan jendela Vanta dan langsung membuka thread tujuannya.
- **Tooltip macet saat blur**: memperbaiki bug tooltip menumpuk/macet ketika jendela tidak fokus (`html.idle`).
- **Perataan sisi kanan daftar pesan**: menyelaraskan padding kanan daftar pesan dengan chatbox.

## [0.1.37] - 2026-12-10

### Ditambahkan
- **Markdown GFM penuh & blok kode**: dukungan tabel, task list, alert bergaya GitHub, serta blok kode dengan syntax highlighting.
- **Preview gambar lokal & tautan file interaktif**: menampilkan gambar lokal secara inline di respons chat dan membuka tautan file lokal langsung di editor tab thread dengan lompat ke baris serta sorotan.
- **Mention / kutip respons AI dan gambar**: mendukung kutipan respons AI maupun gambar (dari Markdown inline, output tool, dan dialog pratinjau) untuk dikirim ulang dengan konteks terstruktur.
- **Interupsi giliran untuk tugas antrean**: memungkinkan memotong giliran aktif agent agar tugas dalam antrean langsung dikirim.

### Diubah
- **Footer & indikator kuota responsif**: mencegah tumpang tindih pada lebar jendela sempit, menambah gulir horizontal kuota dengan *scroll wheel*, dan mengelompokkan kuota berdasarkan penyedia/grup model dengan ikon penyedia partner.
- **Option picker & seleksi teks bawaan**: merapikan lebar panel option picker dan menerapkan `select-none` default untuk UI aplikasi (dengan `select-text` pada input/editor).

## [0.1.36] - 2026-12-10

### Ditambahkan
- **Preview Excel, PDF, dan gambar di editor file**: menampilkan sheet Excel sebagai tabel baca-saja, merender PDF per halaman, dan menampilkan pratinjau gambar langsung di tab file.
- **Pohon file & manajemen tab**: pohon file yang dapat diperluas, pengurutan ulang tab, menu konteks tab, serta ikon file PHP tersendiri.
- **Mode dev ringan**: menambahkan perintah `npm run dev:light` untuk pengembangan Tauri yang lebih ringan.

### Diperbaiki
- Menutup tooltip yang tersisa (*stale tooltips*) secara otomatis.

## [0.1.35] - 2026-12-10

### Ditambahkan
- **Identitas build dev terpisah**: `npm run dev` berjalan terpisah dari aplikasi terpasang (direktori konfigurasi, soket daemon, keyring, judul jendela tersendiri, dan updater nonaktif).
- **Perluasan browser pointing**: menambahkan mode *region*, *draw*, dan *erase* pada toolbar melayang dengan pengelompokan chip identik dan lencana jumlah.
- **Default opsi sesi per profil & pintasan Escape**: opsi model/mode/reasoning yang dipilih diingat sebagai default sesi baru per profil, dan `Escape` menghentikan giliran agent aktif.

### Diubah
- **Pemilih penyedia/agent/model terpadu**: menggabungkan penyedia, agent, model, dan opsi sesi ke satu chip pemilih dengan ikon penyedia di rail kiri, serta memindahkan pemilih agent dari header thread ke kotak chat.
- **Status login Claude**: menampilkan status autentikasi Claude di *Preferences > Agent* beserta tombol login terminal.

### Diperbaiki
- Merapikan scrollbar pemilih, menggabungkan pil sistem berulang, dan mencegah tooltip terbuka saat klik atau fokus terprogram.

## [0.1.34] - 2026-12-09

### Ditambahkan
- **Pelacakan pemakaian token gabungan & tombol muat ulang kuota** di footer.
- **Panel thread pada sidebar mini**: menampilkan daftar thread dan tombol *New thread* saat sidebar diperkecil.
- **Tata letak chat samping**: menambatkan chat ke panel kanan saat tab file thread dibuka.

### Diubah
- Merapikan tata letak sidebar workspace, header, padding daftar pesan/chat input, warna kartu mode gelap, dan memindahkan tombol pengaturan ke sisi kiri footer.

### Diperbaiki
- Memperbaiki tautan agar responsif dan dapat diklik di konten Markdown serta merapikan panel thread saat sidebar tertutup.

---

> Rilis sebelumnya (`v0.1.0` – `v0.1.33`) dapat dilihat melalui riwayat tag di [GitHub Releases](https://github.com/okuru-id/vanta/releases).

[0.3.8]: https://github.com/okuru-id/vanta/compare/v0.3.7...v0.3.8
[0.3.7]: https://github.com/okuru-id/vanta/compare/v0.3.6...v0.3.7
[0.3.6]: https://github.com/okuru-id/vanta/compare/v0.3.5...v0.3.6
[0.3.5]: https://github.com/okuru-id/vanta/compare/v0.3.4...v0.3.5
[0.3.4]: https://github.com/okuru-id/vanta/compare/v0.3.3...v0.3.4
[0.3.3]: https://github.com/okuru-id/vanta/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/okuru-id/vanta/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/okuru-id/vanta/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/okuru-id/vanta/compare/v0.2.4...v0.3.0
[0.2.4]: https://github.com/okuru-id/vanta/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/okuru-id/vanta/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/okuru-id/vanta/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/okuru-id/vanta/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/okuru-id/vanta/compare/v0.1.52...v0.2.0
[0.1.52]: https://github.com/okuru-id/vanta/compare/v0.1.51...v0.1.52
[0.1.51]: https://github.com/okuru-id/vanta/compare/v0.1.50...v0.1.51
[0.1.50]: https://github.com/okuru-id/vanta/compare/v0.1.49...v0.1.50
[0.1.49]: https://github.com/okuru-id/vanta/compare/v0.1.48...v0.1.49
[0.1.48]: https://github.com/okuru-id/vanta/compare/v0.1.47...v0.1.48
[0.1.47]: https://github.com/okuru-id/vanta/compare/v0.1.46...v0.1.47
[0.1.46]: https://github.com/okuru-id/vanta/compare/v0.1.45...v0.1.46
[0.1.45]: https://github.com/okuru-id/vanta/compare/v0.1.44...v0.1.45
[0.1.44]: https://github.com/okuru-id/vanta/compare/v0.1.43...v0.1.44
[0.1.43]: https://github.com/okuru-id/vanta/compare/v0.1.42...v0.1.43
[0.1.42]: https://github.com/okuru-id/vanta/compare/v0.1.41...v0.1.42
[0.1.41]: https://github.com/okuru-id/vanta/compare/v0.1.40...v0.1.41
[0.1.40]: https://github.com/okuru-id/vanta/compare/v0.1.39...v0.1.40
[0.1.39]: https://github.com/okuru-id/vanta/compare/v0.1.38...v0.1.39
[0.1.38]: https://github.com/okuru-id/vanta/compare/v0.1.37...v0.1.38
[0.1.37]: https://github.com/okuru-id/vanta/compare/v0.1.36...v0.1.37
[0.1.36]: https://github.com/okuru-id/vanta/compare/v0.1.35...v0.1.36
[0.1.35]: https://github.com/okuru-id/vanta/compare/v0.1.34...v0.1.35
[0.1.34]: https://github.com/okuru-id/vanta/compare/v0.1.33...v0.1.34
