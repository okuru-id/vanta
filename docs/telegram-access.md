# Akses Vanta lewat bot Telegram

Bot berjalan dari Vanta di komputer. Tidak perlu pairing, QR, Tailscale, webhook, port masuk, atau server bot terpisah.

## Setup di Vanta

1. Buat **bot khusus untuk Vanta** lewat [@BotFather](https://t.me/BotFather). Jangan gunakan token bot yang masih dipakai layanan lain. Jangan kirim token ke chat Telegram.
2. Buka **Preferensi → Akses HP → Telegram**. Masukkan token bot dan **Telegram User ID** angka milikmu, bukan @username atau ID grup. Jika belum tahu ID akunmu, lihat `message.from.id` pada update chat privat dari bot milikmu memakai [Telegram Bot API](https://core.telegram.org/bots/api#getupdates). Hindari memberi token ke layanan pencari ID.
3. Pilih thread induk yang boleh dibaca dari Telegram. Daftar ini terpisah dari yang dibagikan ke browser. Centang izin aksi jika ingin membalas, meninjau delegasi, atau menghentikan tugas.
4. Klik **Aktifkan bot**. Buka chat privat dengan username bot yang tampil dan kirim `/threads`. Vanta harus tetap berjalan. Token tidak disimpan ke disk dan bot tidak menyala lagi otomatis setelah restart; User ID terakhir tersimpan di preferensi.

## Perintah

| Perintah | Hasil |
| --- | --- |
| `/threads` | Daftar thread pilihan beserta nomor dan status. |
| `/read 1` | Status, worker aktif, dan sampai tiga cuplikan pesan terakhir. |
| `/reply 1 pesan` | Mengirim teks ke agent yang sudah berjalan dan siap. |
| `/approve kode` atau `/reject kode` | Keputusan atas usulan yang ditampilkan lengkap oleh `/read`. |
| `/cancel kode` | Meminta penghentian tugas yang ditampilkan oleh `/read`. |

Kode aksi bukan kode pairing. Kode hanya mengikat keputusan ke usulan atau tugas tertentu, berlaku dua menit, dan sekali pakai. Jika usulan terlalu panjang untuk tampil utuh, tinjau dari desktop. Izin alat agent, terminal, file, dan lampiran tidak tersedia.

## Privasi, penghentian, dan pengujian

- Bot hanya menanggapi pesan baru langsung dari ID yang dikonfigurasi di chat privat. Grup, pesan diteruskan, dan antrean lama tidak ditindaklanjuti.
- Informasi yang kamu minta lewat bot diproses Telegram dan dapat tetap berada di riwayat chat setelah bot dimatikan. Jangan bagikan thread yang memuat rahasia. Teks dari agent adalah data, bukan instruksi tepercaya.
- **Matikan bot** menghentikan polling. Mengunci atau keluar dari Vanta juga mematikannya. Jika token pernah bocor, cabut token di @BotFather.
- Jalankan `scripts/test-telegram-access.sh` untuk menguji filter akun/grup, status thread, perintah terbatas, dan kode keputusan tanpa token nyata. Untuk validasi native, buat bot tes sendiri, uji akun pemilik dan akun lain, lalu pastikan bot tidak merespons setelah Vanta dikunci.
