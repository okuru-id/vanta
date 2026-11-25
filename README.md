# OpenFortie

GUI client FortiGate SSL VPN untuk Ubuntu, dibangun dengan Tauri 2 + Rust. Aplikasi ini menjalankan `openfortivpn` lewat `pkexec`, jadi tidak perlu `sudo` di terminal. Spesifikasi lengkap ada di [docs/PRD.md](docs/PRD.md).

## Instal

```bash
sudo apt install ./src-tauri/target/release/bundle/deb/openfortie_0.1.0_amd64.deb
```

Dependensi `openfortivpn` dan `pkexec` dipasang otomatis oleh apt.

## Pemakaian

Semua koneksi tampil di sidebar. Klik **+ Tambah koneksi**, pilih tipe, isi form, lalu **Simpan** atau langsung **Connect**. Beberapa koneksi boleh aktif bersamaan; yang aktif tampil di bar "Aktif" di atas.

| Tipe | Isi | Rahasia di keyring |
|---|---|---|
| **FortiGate** | Host, port, username. "Semua trafik lewat VPN" = `--half-internet-routes=1` (server harus mengizinkan). Opsi openfortivpn lain di "Lanjutan". | Password VPN |
| **Exit lewat SSH** | Host, user, port SSH. Semua trafik internet lewat server SSH (sshuttle); localhost dan LAN tidak. Butuh `sshuttle`. | Password SSH (kosong = key di `~/.ssh`) |
| **WireGuard** | Isi file `.conf` (tempel atau **Impor config**). Dijalankan `wg-quick` sebagai root; PreUp/PostUp dan SaveConfig ditolak. Butuh `wireguard-tools` (dan `resolvconf` bila config memakai DNS). | Private key (dipisah dari config, disimpan di keyring) |
| **NetBird** | Management URL (default cloud NetBird), profil NetBird (satu profil = satu akun, dibuat otomatis saat Connect). Login lewat browser, atau setup key di "Lanjutan". Butuh `netbird` terpasang. | Setup key (opsional) |
| **Tailscale** | Akun (dari `tailscale switch --list`), exit node, akses subnet, DNS. Connect = pindah ke akun itu lalu `tailscale up --reset`. **+ Akun** login akun baru (login server di "Lanjutan", ganti untuk Headscale). | Auth key (opsional) |

Konfigurasi FortiGate yang sudah ada bisa diimpor dengan **Impor config openfortivpn…** (mis. `/etc/openfortivpn/config`).

Data disimpan di `~/.config/openfortie/profiles.json` (versi 2, mode 600, tanpa rahasia). Data versi lama dimigrasi otomatis saat aplikasi dibuka; file lama disimpan sebagai `profiles.v1.json` dan `tailscale.v1.json`.

**System tray:** ikon menunjukkan status gabungan (abu-abu = terputus, kuning = proses, hijau = ada koneksi aktif). Menu: Connect (koneksi terakhir), Disconnect semua, Tampilkan jendela, Keluar. Menutup jendela hanya menyembunyikannya ke tray.

**Reconnect otomatis** (per koneksi FortiGate/SSH, aktif secara default): jika tunnel putus setelah pernah terhubung, dicoba lagi dengan jeda 2, 5, 10, 20, lalu 30 detik, maksimal 5 kali. Butuh rahasia tersimpan di keyring.

**Ikon dock/taskbar** diambil GNOME dari `openfortie.desktop`, jadi baru muncul setelah paket `.deb` terpasang (berlaku juga saat `cargo tauri dev`).

## Cara kerja

```
UI (Vue) ──IPC──> openfortie (user) ──> openfortie --via-daemon ──/run/openfortie.sock──> openfortie --daemon (root, systemd)
                                                                                            └─> openfortie --helper ──> openfortivpn
```

Paket `.deb` memasang service systemd `openfortie.service`. Setiap koneksi ke socket diperiksa lewat polkit (aksi `id.openfortie.daemon`): user di sesi lokal yang aktif diizinkan tanpa password, sama seperti VPN di NetworkManager. Status: `systemctl status openfortie`.

Tanpa daemon (mis. AppImage, atau `OPENFORTIE_NO_DAEMON=1`), app memakai `pkexec openfortie --helper` dan meminta password admin seperti sebelumnya.

Helper menerima profil dan password lewat stdin, memvalidasi input, lalu menjalankan openfortivpn dengan `-c /dev/null` agar hanya profil itu yang dipakai. Baris `stop` atau tertutupnya pipe (mis. aplikasi ditutup) menghentikan tunnel.

## Development

Frontend: Vue 3 + Vite + Tailwind v4 + shadcn-vue (komponen di `ui/src/components/ui`). Pasang dependensi sekali:

```bash
cd ui && npm install && cd ..
```

Lalu dari `src-tauri/`:

```bash
cargo tauri dev              # menjalankan Vite dev server otomatis
cargo test
cargo tauri build --bundles deb   # menjalankan `npm run build` di ui/ lebih dulu
```

Tambah komponen shadcn-vue baru dari `ui/`: `npx shadcn-vue@latest add <nama>`.

Saat `cargo tauri dev`, jika daemon dari paket terpasang, helper yang dijalankan adalah `/usr/bin/openfortie` milik paket, bukan build dev. Untuk menguji perubahan helper, jalankan dengan `OPENFORTIE_NO_DAEMON=1`. Daemon juga bisa diuji tanpa root di build debug:

```bash
OPENFORTIE_SOCKET=/tmp/of.sock OPENFORTIE_SKIP_POLKIT=1 ./target/debug/openfortie --daemon
```

Butuh `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libdbus-1-dev`, `libayatana-appindicator3-dev`, dan `tauri-cli` 2.
