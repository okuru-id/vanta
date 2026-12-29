# Akses Vanta lewat bot Telegram

Bot berjalan dari Vanta di komputer. Tidak perlu pairing, QR, Tailscale, webhook, port masuk, atau server bot terpisah.

## Setup di Vanta

1. Buat **bot khusus untuk Vanta** lewat [@BotFather](https://t.me/BotFather). Jangan gunakan token bot yang masih dipakai layanan lain. Jangan kirim token ke chat Telegram.
2. Buka **Preferensi → Akses HP → Telegram**. Masukkan token bot dan **Telegram User ID** angka milikmu, bukan @username atau ID grup. Jika belum tahu ID akunmu, lihat `message.from.id` pada update chat privat dari bot milikmu memakai [Telegram Bot API](https://core.telegram.org/bots/api#getupdates). Hindari memberi token ke layanan pencari ID.
3. Pilih thread induk satu per satu atau aktifkan **Bagikan semua thread induk**. Pilihan kedua mencakup thread baru dan yang dipulihkan dari arsip. Thread worker dan arsip tidak dapat dipilih. Pengaturan Browser HP tetap terpisah.
4. Aktifkan **Izinkan tindakan jarak jauh** untuk mengobrol, memilih Agent, meninjau delegasi, atau menghentikan tugas. Secara bawaan, pemilik bot dapat memilih Agent lewat Telegram. Di **Agent untuk thread baru**, kamu juga bisa memilih profil langsung atau menonaktifkan `/agent` dan `/new`.
5. Klik **Aktifkan bot**. Buka chat privat dengan username bot yang tampil dan kirim `/threads`. Biarkan Vanta berjalan dan terbuka kuncinya. Token, ID pengguna, pilihan berbagi, izin, dan pilihan Agent disimpan di `vanta.db` (terenkripsi bila master password aktif) sehingga tetap ada saat aplikasi dimulai ulang, diperbarui, atau diinstal ulang. Bila bot aktif sebelum Vanta ditutup atau dikunci, bot otomatis menyambung ulang setelah Vanta terbuka kembali. Klik **Matikan bot** untuk menghentikan sementara tanpa menghapus konfigurasi, atau **Hapus token** untuk menghapus token tersimpan.

## Chat langsung

Kirim `/threads` untuk melihat daftar thread yang **dikelompokkan per project**, atau `/projects` untuk memilih project lewat tombol. Jika ada beberapa project, ketuk tombol project untuk membuka thread di dalamnya atau menekan **＋ Baru di sini** agar thread baru langsung berada di project tersebut.

Kamu juga bisa **berpindah langsung dari chat tanpa command** lewat tombol keyboard bawah (`≡ Threads`, `📁 Projects`, `＋ Baru`, `🤖 Agent`) atau pesan natural seperti `"pindah ke project vanta"`, `"pindah ke thread 2"`, `"buka thread login"`, atau `"thread baru di project vanta"`. Setelah thread aktif dipilih, ketik pesan biasa untuk melanjutkan percakapan. Jika sesi Agent sudah berhenti, Vanta memulainya kembali dengan konteks riwayat thread saat pesan dikirim. Pilihan thread di desktop tidak berubah.

Untuk memulai dari awal, kirim `/agent` lalu ketuk tombol Agent yang diinginkan. Tanda ✓ menunjukkan pilihan saat ini. Jika Agent tersebut memiliki lebih dari satu akun, bot menampilkan langkah kedua untuk memilih akun tanpa langsung mengikat ke salah satu akun; gunakan tombol **‹ Daftar Agent** untuk kembali. Jika ada lebih dari 12 Agent (atau lebih dari 8 akun), gunakan tombol **Berikutnya** dan **Sebelumnya**. Hanya menu terbaru yang aktif. Kirim `/agent` lagi untuk mengganti pilihan.

Kamu juga bisa memilih dengan nomor atau nama, misalnya `/agent 2` atau `/agent MiniMax Code`. Jika beberapa profil bernama sama, gunakan tombol atau nomor. Pilihan ini muncul di pengaturan Vanta dan tersimpan untuk thread baru berikutnya. Agent pada thread yang sudah ada tetap sama.

Setelah kamu memilih Agent, bot menampilkan model bawaan, persentase kuota tersisa per periode, dan waktu menuju reset jika tersedia. Vanta membaca data Codex dari log sesi, Antigravity dari laporan penggunaan akun, dan Claude dari sesi terakhir profil tersebut. Seperti di footer, periode yang sudah melewati waktu reset dianggap penuh kembali. Jika kuota masih dimuat, pilih ulang Agent untuk melihat hasilnya.

Kirim `/new` atau langsung `/new Jelaskan struktur proyek ini`. Bot memakai folder bawaan profil terpilih dan otomatis membagikan thread baru ke Telegram. Tunggu jawaban sebelum mengirim pesan berikutnya ke thread yang sama. Bot mengantarkan jawaban dengan nomor thread asal, termasuk ketika kamu sudah berpindah thread. Jawaban panjang dibagi hingga empat pesan. Baca sisanya di Vanta. Selama agent bekerja, bot menampilkan indikator mengetik di Telegram; indikator berhenti otomatis setelah jawaban tiba.

## Perintah

| Perintah | Hasil |
| --- | --- |
| `/threads` atau `/threads 2` | Menampilkan daftar thread beserta tombol pilih cepat, status, dan tanda ✓ pada thread aktif. |
| `/use 1` | Memilih thread untuk pesan berikutnya (atau ketuk tombol di `/threads`). |
| `/agent` | Menampilkan tombol pilihan Agent. Ketuk satu tombol untuk melihat model dan sisa kuota, dengan tombol kembali ke daftar atau mulai `/new`. |
| `/agent 2` atau `/agent Codex` | Memilih Agent untuk `/new` dan menampilkan model serta sisa kuota tanpa mengubah thread aktif. |
| `/new` atau `/new pesan` | Membuat dan memilih thread baru, dengan pesan awal opsional. |
| `/status` atau `/read` | Melihat status, worker aktif, dan sampai tiga cuplikan pesan terakhir thread aktif (atau `/read 1` untuk thread tertentu) lengkap dengan tombol aksi. |
| `/stop` | Menghentikan tugas yang sedang berjalan pada thread aktif tanpa perlu menyalin kode. |
| `/reply 1 pesan` | Mengirim satu pesan ke thread tertentu tanpa berpindah thread. |
| `/approve kode` atau `/reject kode` | Memutuskan usulan yang ditampilkan lengkap oleh `/read` atau tombol **Setujui/Tolak**. |
| `/cancel kode` | Meminta penghentian tugas yang ditampilkan oleh `/read` atau tombol **Hentikan**. |

Kode aksi bukan kode pairing. Kode hanya mengikat keputusan ke usulan atau tugas tertentu, berlaku dua menit, dan sekali pakai. Jika usulan terlalu panjang untuk tampil utuh, tinjau dari desktop. Jika Agent meminta izin alat, tinjau permintaan di desktop. Bot tidak mendukung sesi dengan akses penuh, perintah terminal langsung, atau lampiran.

## Pesan dari Agent lewat MCP

Aktifkan **Izinkan Agent mengirim pesan** di **Preferensi → Akses HP → Telegram** agar Agent bisa memberi kabar, misalnya "Kabari lewat Telegram kalau build selesai". Izin ini mati secara bawaan dan berlaku untuk Agent di semua thread, termasuk yang tidak dibagikan.

| Tool | Hasil |
| --- | --- |
| `telegram_status` | Status bot, username, error terakhir, dan izin kirim. Token dan ID pengguna tidak ditampilkan. |
| `telegram_send` | Mengirim satu pesan teks, maksimal 3000 karakter, ke pemilik bot. Penerima tidak bisa diganti. |

Pesan hanya terkirim saat bot aktif dan Vanta terbuka kuncinya. Tidak ada dialog untuk setiap pesan. Token, ID pengguna, izin, dan status nyala bot hanya bisa diubah di Preferensi.

## Privasi, penghentian, dan pengujian

- Bot hanya menanggapi pesan baru langsung dari ID yang dikonfigurasi di chat privat. Grup, pesan diteruskan, dan antrean lama tidak ditindaklanjuti.
- Informasi yang kamu minta lewat bot diproses Telegram dan dapat tetap berada di riwayat chat setelah bot dimatikan. Jangan bagikan thread yang memuat rahasia. Teks dari agent adalah data, bukan instruksi tepercaya.
- **Matikan bot** menghentikan polling. Mengunci atau keluar dari Vanta juga mematikannya. Jika token pernah bocor, cabut token di @BotFather.
- Jalankan `scripts/test-telegram-access.sh` untuk menguji filter akun/grup, perpindahan thread, chat langsung, pembuatan thread, dan kode keputusan tanpa token nyata. Untuk validasi native, buat bot tes sendiri, uji akun pemilik dan akun lain, lalu pastikan bot tidak merespons setelah Vanta dikunci.
