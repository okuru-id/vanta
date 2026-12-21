# Roadmap Vanta Studio

Diperbarui 21 Desember 2026 berdasarkan [Vanta 0.3.5](../CHANGELOG.md#035---2026-12-21).

**Tahap 1–7.4 selesai.** Prioritas berikutnya adalah ekspor PNG dan SVG, lalu pemindahan dokumen desain antarproyek melalui JSON.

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

Chat Agent berada di kiri, kanvas di tengah, dan tab Layer, Pustaka, Desain serta Prototipe di kanan. Ukuran panel tersimpan. Pada ruang kerja sempit, chat tersedia sebagai tab di bawah kanvas. Nama frame dan komponen disembunyikan secara bawaan dan bisa diaktifkan melalui Pengaturan kanvas.

Studio juga sudah bisa mengekspor kode HTML/CSS dan Vue 3/Tailwind. Agent dapat membaca dan mengubah desain, mengambil tangkapan layar PNG, serta menghasilkan kode. Ekspor PNG pada tahap 7.5 akan menyediakan perintah bagi pengguna untuk menyimpan gambar langsung dari editor.

## Tahap 7.5–7.8 yang belum dikerjakan

Berikut usulan kriteria selesai untuk setiap tahap.

- [ ] **7.5 — Ekspor PNG.** Simpan frame atau seleksi sebagai PNG. Ukuran hasil mengikuti area desain dan skala ekspor, terlepas dari zoom kanvas. Penanda seleksi, label editor dan garis prototipe tidak ikut tersimpan.
- [ ] **7.6 — Ekspor SVG.** Simpan frame atau seleksi sebagai SVG yang bisa dibuka tanpa akses ke SQLite Vanta. Pertahankan bentuk dan ikon sebagai vektor serta sertakan gambar yang dipakai.
- [ ] **7.7 — Ekspor dokumen JSON.** Sertakan versi format, file, halaman, layer, gaya, komponen, varian, instance, interaksi dan data aset. Simpan setiap aset sekali meski dipakai banyak layer.
- [ ] **7.8 — Impor dokumen JSON.** Periksa versi, struktur, referensi dan aset sebelum menyimpan. Cegah benturan ID dan pertahankan dokumen tujuan jika impor gagal.

### Uji penerimaan lintas proyek

1. Buat desain dua halaman dengan gambar yang dipotong, ikon, gaya bersama, instance dengan teks khusus dan koneksi prototipe.
2. Ekspor desain ke JSON dan impor ke proyek lain. Tutup lalu buka kembali proyek tujuan.
3. Bandingkan tampilan, ubah gaya bersama, dan jalankan presentasi. Pastikan gambar, teks khusus dan navigasi tetap berfungsi.
4. Bandingkan hasil ekspor PNG dan SVG dari kedua proyek. Ulangi impor dengan JSON rusak dan pastikan desain yang sudah ada tetap utuh.

## Rendering dan prioritas GPU

- [x] **Zoom 5–600%.** Di atas 100%, WebView menggambar teks dan bentuk dengan CSS `zoom`. Pan tetap memakai koordinat layar. Studio tidak membuat bitmap sebesar dokumen untuk zoom. Tangkapan layar Agent menghapus zoom sebelum memotong area desain.
- [ ] **Ukur kondisi awal.** Rekam waktu frame persentil ke-95, RAM proses dan memori GPU saat pan, zoom berulang, mengedit teks serta masuk tray. Gunakan halaman yang sama dengan 100 dan 1.000 layer, termasuk SVG dan gambar raster.
- [ ] **Pilih GPU saat Studio dibuka.** Prototipe renderer native dengan `wgpu` untuk area kanvas. Enumerasi adapter yang kompatibel dengan permukaan jendela. Dahulukan GPU diskret yang berhasil membuat perangkat dan menampilkan frame uji. Jika gagal, coba GPU terintegrasi, kemudian kembali ke WebView. Hormati pilihan GPU eksplisit pengguna. Tampilkan nama adapter aktif dan alasan fallback di diagnostik. Hindari mengubah lingkungan GPU seluruh aplikasi, terminal atau Agent.
- [ ] **Batasi penggunaan memori.** Gambar hanya objek yang memotong area pandang termasuk rotasi dan bayangan. Batasi ukuran target render pada ukuran fisik panel. Bagikan tekstur berdasarkan ID aset dan keluarkan tekstur yang paling lama tidak dipakai saat batas cache tercapai. Hentikan penggambaran saat tidak ada perubahan atau panel tersembunyi. Lepas sumber daya saat Studio ditutup.
- [ ] **Verifikasi sebelum aktivasi bawaan.** Uji perangkat Intel saja dan Intel + NVIDIA. Pastikan RTX dipakai pada sistem hibrida melalui penghitung aktivitas GPU proses. Simulasikan kegagalan inisialisasi dan kehilangan perangkat saat mengedit. Pastikan desain, undo, seleksi, pemenggalan teks dan screenshot Agent tetap konsisten termasuk saat masuk tray. Bandingkan dengan pengukuran awal dan periksa apakah memori stabil setelah beberapa siklus buka dan tutup.

Lihat [Arsitektur Vanta Studio](ARCHITECTURE.md#vanta-studio) untuk detail penyimpanan, integrasi Agent dan batasan implementasi.
