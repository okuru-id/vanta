# Proxy di Vanta

Buka **Alat ruang kerja → Proxy**. Menu ini punya dua tab:

- **ProxyFinder** mengambil daftar kandidat dari [API publik ProxyLister](https://proxylister.com/api) ketika diminta, atau menerima daftar manual (satu alamat per baris). Contoh format: `http://IP:port`, `https://IP:port`, `socks5://IP:port`. Alamat tanpa skema dianggap HTTP. Kandidat baru **belum dites**, meskipun sumber mencantumkan status lain. Gunakan **Tes** pada baris yang dipilih untuk melihat hasil dari mesin sendiri.
- **Proxy Exit** mengaktifkan satu kandidat yang dipilih. Vanta kembali memverifikasi kandidat lewat HTTPS sebelum menampilkan IP keluar. Gagal memilih proxy baru tidak mengubah koneksi sebelumnya. **Putuskan** mengosongkan pilihan; me-restart Vanta juga tidak mengaktifkan kembali proxy.

## Cakupan rute

Pada versi ini Proxy Exit hanya berlaku untuk permintaan baca metadata versi agent ke registri HTTPS publik yang sudah dikenal Vanta. Permintaan tersebut tidak membawa kredensial, dan tidak dicoba ulang lewat koneksi langsung ketika proxy aktif gagal. Permintaan baru sesudah **Putuskan** kembali memakai jalur biasa. Proxy Exit bukan VPN sistem: browser, terminal, sesi SSH/VPN, sesi ACP, dan jalur unduhan/pemasangan CLI eksternal tidak diubah. Pengecekan yang hanya bisa dijalankan melalui CLI Qoder tidak dilakukan saat Proxy Exit aktif.

Proxy publik bisa melihat alamat IP dan tujuan koneksi yang dilaluinya. Jangan memakai daftar ini untuk login, token API, situs internal, atau data sensitif. Vanta hanya menerima IP publik literal, tidak menerima kredensial proxy, menolak redirect pada klien proxy, dan tetap memverifikasi sertifikat HTTPS. Tidak ada aktivasi otomatis, rotasi, atau pemeriksaan kandidat di latar belakang.

## Tahap berikutnya: Exit seluruh perangkat

Ini target pengembangan, belum tersedia. Gunakan TUN/rute OS, bukan sekadar pengaturan
proxy browser atau environment variable. Evaluasi jalur helper/routing Vanta yang
sudah ada terlebih dahulu; saat ini helper macOS belum mendukung jalur ini.
Acuan opsi: [sing-box TUN](https://sing-box.sagernet.org/configuration/inbound/tun/).

Syarat sebelum mengaktifkan mode ini:

- Aktivasi manual dan jelas. Hasil ProxyFinder boleh dipilih sebagai kandidat,
  tetapi koneksi publik saja tidak membuktikan bahwa operator tepercaya. Jangan
  aktifkan otomatis saat memperoleh hasil atau saat aplikasi dibuka.
- Gunakan profil proxy tepercaya yang dikonfirmasi pengguna untuk trafik
  perangkat. Jangan memasang CA tambahan, mematikan validasi TLS, atau
  meneruskan kredensial proxy ke log.
- Verifikasi jalur IPv4, IPv6, dan DNS. Jangan menyatakan seluruh trafik terlindungi
  jika protokol (misalnya UDP dengan proxy HTTP) tidak didukung. Jangan biarkan
  trafik yang tidak didukung atau jalur yang gagal keluar langsung diam-diam.
- Tolak konflik dengan VPN yang menguasai rute default. Pastikan perubahan rute
  dan DNS bisa dipulihkan pada disconnect, gagal start, dan proses berhenti.
- Uji dulu menggunakan proxy yang dikontrol sendiri di VM terisolasi. Pastikan
  lalu lintas mengikuti rute, tidak bocor ketika proxy mati, dan pulih setelah
  disconnect. Label ketersediaan per OS mengikuti hasil uji native, bukan preview.

Prototipe di `src-tauri/src/proxy_device.rs` menghasilkan konfigurasi TUN Linux
untuk sing-box 1.14.6. Validasi skema bisa dijalankan dengan
`SING_BOX=/path/to/sing-box cargo test --locked sing_box_checks_proxy_device_config -- --ignored`.
Tes ini tidak menjalankan tunnel. Prototipe tidak terhubung ke tombol aktivasi
dan belum membuktikan perilaku DNS, rute, atau pemulihan pada Linux asli.
