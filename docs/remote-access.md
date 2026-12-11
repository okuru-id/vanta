# Akses Vanta dari HP

Vanta desktop tetap menjalankan agent. HP mengakses panel dari Safari atau Chrome melalui **Tailscale Serve privat**. Tidak ada layanan cloud Vanta, akun tambahan, port yang dibuka ke LAN, ataupun integrasi Funnel. Fitur ini mati sampai diaktifkan dari desktop, dan tidak otomatis aktif setelah Vanta dimulai ulang.

## Pasangkan HP

1. Sambungkan komputer dan HP ke tailnet Tailscale. Gunakan perangkat HP yang masuk sebagai pengguna, bukan perangkat bertag. Pastikan aturan akses tailnet mengizinkan HP mengakses komputer pada port 8443. Lihat [panduan Serve](https://tailscale.com/docs/reference/tailscale-cli/serve).
2. Di komputer jalankan `tailscale serve --bg --https=8443 http://127.0.0.1:48731`. Pakai port 8443 khusus untuk Vanta; cek pengaturan Serve terlebih dulu bila sudah menjalankan layanan lain. Ikuti petunjuk Tailscale jika diminta mengaktifkan HTTPS.
3. Buka **Preferensi → Akses HP** di Vanta. Masukkan URL `https://nama-komputer.nama-tailnet.ts.net:8443` yang ditampilkan Serve. Pilih thread induk yang akan dibagikan dan klik **Aktifkan akses**.
4. Opsional: centang izin membalas, meninjau delegasi, dan menghentikan tugas. Aktifkan hanya untuk HP yang kamu kendalikan. Klik **Pasangkan HP** lalu pindai QR. Kode sekali pakai berlaku dua menit dan hanya satu sesi HP berlaku sekaligus.
5. Pilih thread dari browser HP. Untuk membalas, agent harus sudah berjalan dan siap di desktop. Persetujuan delegasi hanya berlaku untuk daftar pekerjaan yang sedang ditampilkan. Agar tetap terhubung, biarkan komputer menyala dan Vanta berjalan; Vanta boleh berada di tray.

**Matikan akses** di Vanta untuk mencabut sesi dan menghentikan listener. Mengunci Vanta atau keluar dari aplikasi juga mencabut akses. Tombol **Putuskan** di HP menutup sesinya. Untuk mematikan aturan Serve milik Vanta, gunakan `tailscale serve --https=8443 http://127.0.0.1:48731 off`. Jangan gunakan `tailscale serve reset` jika ada layanan lain.

## Batas v1

- Maksimal 30 thread induk yang dipilih. Thread arsip, subthread, terminal, file, kredensial, lampiran, dan persetujuan izin alat agent tidak tersedia lewat panel. Isi pesan tetap dapat berisi teks sensitif yang pernah kamu tempel ke percakapan.
- Panel menampilkan maksimal 25 pesan teks terbaru yang ditemukan dalam 250 entri terakhir. Pesan panjang dipotong. Pekerjaan worker pada batch aktif ditampilkan tanpa membuka riwayat subthread.
- Izin aksi dimatikan secara bawaan. Balasan tidak membuka sesi agent baru, menerima lampiran, atau menjalankan perintah slash. Mode bypass yang dikenali tidak dapat menerima balasan dari HP. Persetujuan alat tetap harus dijawab di desktop.
- Jangan gunakan Funnel, reverse proxy publik, atau port forwarding. Server lokal hanya mendengarkan `127.0.0.1:48731`. Akses mengharuskan identitas pengguna dari Serve dan sesi pairing yang cocok. Tailscale Serve menghapus header identitas dari permintaan masuk dan menambahkan identitas pengguna sendiri ([detail](https://tailscale.com/docs/features/tailscale-serve#identity-headers)). Proses lokal pada komputer adalah bagian dari batas kepercayaan.
- Sesi berakhir setelah delapan jam. Token hanya disimpan di memori tab; muat ulang halaman atau buka tab baru perlu pairing lagi.

## Pengujian

- `npm --prefix ui run build` untuk type-check dan build Vue.
- `scripts/test-remote-http.sh` menguji server HTTP loopback tanpa GTK/WebKit, termasuk akses tanpa identitas, Origin yang salah, kode kedaluwarsa, replay QR, sesi beda pengguna, penolakan endpoint berkas/terminal, pencabutan, dan pemanggilan tepat sekali ke bridge.
- Verifikasi rilis di komputer dengan Tauri dan Tailscale, dari iOS dan Android: pairing, lihat thread, kirim balasan, setujui/tolak delegasi, hentikan tugas, dan kunci aplikasi saat HP masih terbuka. Uji juga QR lama setelah membuat QR baru dan coba akses di luar tailnet. Jangan pakai untuk thread sensitif sebelum verifikasi pada perangkat sasaran.
