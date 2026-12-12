# Proxy di Vanta

Buka **Alat ruang kerja → Proxy**.

- Di **ProxyFinder**, pilih **Sumber proxy** dan negara IP keluar, lalu klik **Ambil daftar**. Sumber yang tersedia adalah [ProxyLister](https://proxylister.com/api), [ProxyScrape](https://proxyscrape.com/free-proxy-list), dan [Proxifly](https://github.com/proxifly/free-proxy-list). Jeda pengambilan berlaku untuk setiap pasangan sumber dan negara. Jika penyedia membatasi permintaan, jeda penyedia berlaku untuk semua negaranya.
- Vanta menguji koneksi dari perangkat Anda dan menyimpan hingga 10 hasil terbaik per pengambilan. Kandidat yang lolos HTTPS didahulukan, lalu diurutkan dari latensi terendah. **Semua negara** juga dapat menyertakan kandidat yang hanya lolos HTTP. Saat memilih negara, Vanta menyimpan kandidat yang lolos HTTPS dan negara IP keluarnya terverifikasi cocok. Gunakan **Tampilkan semua proxy** untuk kembali melihat daftar yang sudah tersimpan.
- Log menampilkan alamat yang sedang diuji, hasil uji, dan percobaan yang belum selesai. Vanta menguji maksimal dua kandidat sekaligus, dengan batas 8 detik per percobaan dan 30 detik sejak daftar diterima. Kandidat yang sudah tersimpan mendapat hasil uji terbaru jika pemeriksaannya selesai.
- **Impor manual** menerima satu alamat per baris, misalnya `http://IP:port`, `https://IP:port`, atau `socks5://IP:port`. Alamat tanpa skema dianggap HTTP. Gunakan **Uji** untuk memeriksa kandidat sebelum memilihnya sebagai Exit.
- Di daftar **ProxyFinder**, klik **Aktifkan Exit** pada proxy yang lolos HTTPS. Jika Exit sudah aktif, gunakan **Ganti Exit** pada baris proxy lain. Vanta menguji ulang koneksi dan menampilkan IP keluar HTTPS beserta negaranya jika tersedia. Jika uji ulang gagal, Vanta menyimpan hasil uji dan mempertahankan Exit sebelumnya. Setelah aplikasi dimulai ulang, Anda perlu mengaktifkan Exit kembali secara manual.
- Klik **Buka Browser Vanta** pada kartu Proxy Exit atau dari menu **Buka lewat proxy** pada baris Exit aktif. Browser Vanta memakai sesi WebView tersendiri. Pilihan ini tersedia di Linux dan Windows untuk proxy beralamat HTTP atau SOCKS5 yang lolos uji HTTPS. Buka kembali jendela setelah mengganti Exit untuk memakai proxy baru.
- Pilih **Browser lain** pada kartu Exit untuk membuka Chrome, Chromium, atau Edge jika terpasang. Browser yang dibuka dari kartu Exit langsung membuka [ifconfig.io melalui HTTPS](https://ifconfig.io/) untuk menampilkan **IP Address** dan **Country Code** dari permintaan browser.

## Buka aplikasi lewat proxy

Klik **Buka lewat proxy** pada baris ProxyFinder dan pilih aplikasi. Vanta
menguji ulang koneksi sebelum membuka aplikasi dan menyimpan hasilnya di daftar.
Browser bisa dibuka dari baris **Lolos HTTP saja** untuk mengakses situs HTTP.
Gunakan filter **Lolos HTTPS** untuk membuka situs HTTPS atau menjalankan agent
CLI. Klik **Uji** untuk memperbarui hasil uji proxy.

Kolom **Negara** memakai lokasi IP keluar dari uji terakhir Vanta. Untuk
memeriksa rute di browser, bandingkan IP dari halaman cek IP di jendela
proxy dengan IP pada **Hasil uji** dan IP di browser biasa.

- **Google Chrome, Chromium, dan Microsoft Edge** tampil jika terdeteksi.
  Vanta membuka profil browser terpisah untuk setiap kombinasi browser dan
  proxy. Untuk **Lolos HTTPS**, browser membuka halaman pemeriksaan IP keluar
  di [ifconfig.io](https://ifconfig.io/).
  Untuk **Lolos HTTP saja**, browser membuka tab kosong. Ketik alamat situs
  dengan awalan `http://`; browser dapat meminta konfirmasi untuk koneksi HTTP.
  Profil ini mendukung proxy HTTP, HTTPS, dan SOCKS5. Tutup jendela profil itu
  untuk mengakhiri sesi.
- **Claude Code dan Codex CLI** berjalan di tab Terminal baru setelah folder
  kerja dipilih. CLI harus sudah terpasang dan tersedia di PATH. Pilihan ini
  memakai proxy HTTP atau HTTPS melalui variabel lingkungan proses. Cakupan
  koneksi mengikuti dukungan proxy pada CLI dan tool yang dijalankannya.
  Gunakan proxy tepercaya untuk sesi agent. Tutup tab untuk menghentikan sesi.

Pengaturan proxy mengikuti sesi aplikasi yang diluncurkan. Untuk berganti proxy
di browser, tutup jendela sebelumnya, pilih Exit baru, lalu buka browser dari
ringkasan Exit.

## Cakupan Aktifkan Exit

Mengaktifkan Exit mengarahkan permintaan baca metadata versi agent Vanta ke proxy pilihan. Permintaan tersebut dikirim ke registri HTTPS publik tanpa kredensial. Sesudah **Putuskan Exit**, permintaan baru memakai jalur biasa. Jendela browser memakai Exit saat diluncurkan melalui **Buka browser lewat Exit**. Browser yang sudah terbuka, terminal, sesi SSH/VPN, sesi ACP, dan pemasangan CLI tetap memakai pengaturan jaringannya masing-masing. Pengecekan yang hanya bisa dijalankan melalui CLI Qoder tidak dilakukan saat Proxy Exit aktif.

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
