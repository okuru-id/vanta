# Roadmap Vanta Studio

Diperbarui 23 Desember 2026 berdasarkan [Vanta 0.3.6](../CHANGELOG.md#036---2026-12-23).

**Tahap 1–7.8 selesai.** Rendering kanvas sudah diukur dan hambatan terbesarnya diperbaiki.

## Fitur yang sudah tersedia

| Tahap | Fokus | Hasil |
| --- | --- | --- |
| 1 | Dokumen dan kanvas | File dan halaman per proyek, penyimpanan SQLite, pan, zoom, undo dan redo. |
| 2 | Layer dan objek | Frame, bentuk, teks, grup, pengaturan urutan, visibilitas dan penguncian layer. |
| 3 | Tampilan | Warna, gradien, garis tepi, sudut, bayangan dan tipografi. |
| 4 | Auto Layout | Susunan horizontal dan vertikal, jarak, padding dan perataan. |
| 5 | Pustaka desain | Komponen, varian, instance, penyesuaian instance serta gaya warna dan tipografi bersama. |
| 6 | Prototipe dan presentasi | Frame awal, koneksi klik, navigasi, overlay dan transisi. Koneksi berlaku dalam satu halaman, dengan satu aksi klik per layer dan satu overlay aktif. |
| 7.1 | Gambar | Impor PNG, JPEG dan WebP lewat pemilih berkas, seret atau tempel. Aset disimpan per proyek. |
| 7.2 | SVG | Studio menyaring SVG dan menampilkannya sebagai gambar vektor. |
| 7.3 | Isi gambar | Fit, Cover dan Crop dengan zoom serta posisi X/Y. |
| 7.4 | Ikon | Pustaka Lucide dengan pencarian nama dan kata kunci bahasa Indonesia untuk ikon umum. |
| 7.5 | Ekspor PNG | Simpan frame atau seleksi sebagai PNG transparan 1×–4× dari tab Desain. |
| 7.6 | Ekspor SVG | Simpan frame atau seleksi sebagai SVG mandiri. Bentuk, teks dan ikon tetap vektor, gambar disertakan. Font tidak disertakan. |
| 7.7 | Ekspor dokumen | Simpan file desain sebagai JSON beserta halaman, gaya, komponen, prototipe dan aset. File lain yang memuat komponennya ikut disertakan. |
| 7.8 | Impor dokumen | Tambahkan file JSON sebagai desain baru. Dokumen rusak ditolak tanpa mengubah proyek. |

Chat Agent berada di kiri, kanvas di tengah, dan tab Layer, Pustaka, Desain serta Prototipe di kanan. Ukuran panel tersimpan. Pada ruang kerja sempit, chat tersedia sebagai tab di bawah kanvas. Nama frame dan komponen disembunyikan secara bawaan dan bisa diaktifkan melalui Pengaturan kanvas.

Studio juga sudah bisa mengekspor kode HTML/CSS dan Vue 3/Tailwind. Agent dapat membaca dan mengubah desain, mengambil tangkapan layar PNG, serta menghasilkan kode.

## Uji penerimaan lintas proyek

1. Buat desain dua halaman dengan gambar yang dipotong, ikon, gaya bersama, instance dengan teks khusus dan koneksi prototipe.
2. Ekspor desain ke JSON dan impor ke proyek lain. Tutup lalu buka kembali proyek tujuan.
3. Bandingkan tampilan, ubah gaya bersama, dan jalankan presentasi. Pastikan gambar, teks khusus dan navigasi tetap berfungsi.
4. Bandingkan hasil ekspor PNG dan SVG dari kedua proyek. Ulangi impor dengan JSON rusak dan pastikan desain yang sudah ada tetap utuh.

## Rendering dan prioritas GPU

- [x] **Zoom 5–600%.** Di atas 100%, WebView menggambar teks dan bentuk dengan CSS `zoom`. Pan tetap memakai koordinat layar. Studio tidak membuat bitmap sebesar dokumen untuk zoom. Tangkapan layar Agent menghapus zoom sebelum memotong area desain.
- [x] **Ukur kondisi awal.** `python3 scripts/bench-studio.py` menjalankan editor asli di WebKitGTK dengan setelan proses dari `desktop.rs`, pada 100 dan 1.000 layer yang memuat gambar raster dan SVG. Hasilnya ada di bawah.
- [x] **Perbaiki temuan pengukuran.** Edit hanya merender layer yang berubah. Zoom keluar menurunkan resolusi raster selama gestur. Lapisan GPU kanvas dipertahankan sampai pan selesai.
- [ ] **Pilih GPU saat Studio dibuka (ditunda).** Pengukuran belum mendukungnya: saat pan, GPU terpakai sekitar 25%, dan menyembunyikan semua layer hanya memangkas waktu frame dari sekitar 20 ke 17 ms. Pertimbangkan lagi jika ada halaman nyata yang dibatasi GPU. Prototipe renderer native dengan `wgpu` untuk area kanvas. Enumerasi adapter yang kompatibel dengan permukaan jendela. Dahulukan GPU diskret yang berhasil membuat perangkat dan menampilkan frame uji. Jika gagal, coba GPU terintegrasi, kemudian kembali ke WebView. Hormati pilihan GPU eksplisit pengguna. Tampilkan nama adapter aktif dan alasan fallback di diagnostik. Hindari mengubah lingkungan GPU seluruh aplikasi, terminal atau Agent.
- [ ] **Batasi penggunaan memori.** Gambar hanya objek yang memotong area pandang termasuk rotasi dan bayangan. Batasi ukuran target render pada ukuran fisik panel. Bagikan tekstur berdasarkan ID aset dan keluarkan tekstur yang paling lama tidak dipakai saat batas cache tercapai. Hentikan penggambaran saat tidak ada perubahan atau panel tersembunyi. Lepas sumber daya saat Studio ditutup.
- [ ] **Verifikasi sebelum aktivasi bawaan.** Uji perangkat Intel saja dan Intel + NVIDIA. Pastikan RTX dipakai pada sistem hibrida melalui penghitung aktivitas GPU proses. Simulasikan kegagalan inisialisasi dan kehilangan perangkat saat mengedit. Pastikan desain, undo, seleksi, pemenggalan teks dan screenshot Agent tetap konsisten termasuk saat masuk tray. Bandingkan dengan pengukuran awal dan periksa apakah memori stabil setelah beberapa siklus buka dan tutup.

### Hasil pengukuran, 23 Desember 2026

Halaman 1.000 layer, grafis Intel, layar 1920 px 144 Hz, WebKitGTK 2.52. Waktu dalam milidetik per frame.

| Skenario | Sebelum | Sesudah |
| --- | --- | --- |
| Mengetik teks, median | 436 | 96 |
| Pan seluruh halaman, persentil ke-95 | 186 | 25 |
| Pan 100%, persentil ke-95 | 20 | 25 |
| Zoom 5–600%, persentil ke-95 | 36 | 42 |
| Menyeret layer, persentil ke-95 | 19 | 19 |
| Memori GPU tertinggi yang tercatat | 4.293 MiB | 816 MiB |

Selisih beberapa milidetik termasuk variasi antarpengukuran. RAM proses web sekitar 320–345 MiB. CPU dan GPU hampir nol saat jendela disembunyikan. Satu frame sekitar 260 ms masih muncul saat pan dimulai dengan semua layer terlihat, karena WebKit menggambar ulang seluruh halaman. Pengujian NVIDIA belum dilakukan.

Lihat [Arsitektur Vanta Studio](ARCHITECTURE.md#vanta-studio) untuk detail penyimpanan, integrasi Agent dan batasan implementasi.
