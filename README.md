# OpenFortie

GUI client FortiGate SSL VPN untuk Ubuntu, dibangun dengan Tauri 2 + Rust. Aplikasi ini menjalankan `openfortivpn` lewat `pkexec`, jadi tidak perlu `sudo` di terminal. Spesifikasi lengkap ada di [docs/PRD.md](docs/PRD.md).

## Instal

```bash
sudo apt install ./src-tauri/target/release/bundle/deb/openfortie_0.1.0_amd64.deb
```

Dependensi `openfortivpn` dan `pkexec` dipasang otomatis oleh apt.

## Pemakaian

1. Impor config yang sudah ada (mis. `/etc/openfortivpn/vpn-kit-config`), atau buat profil baru.
2. Klik **Simpan**. Jika "Simpan password di keyring" dicentang, password disimpan di GNOME Keyring, bukan di file.
3. Klik **Connect**. Dengan paket `.deb`, tidak ada dialog password admin (lihat Cara kerja).
4. Klik **Disconnect** untuk memutus. openfortivpn dihentikan dengan SIGTERM sehingga route dan DNS dibersihkan.

Profil disimpan di `~/.config/openfortie/profiles.json` (mode 600, tanpa password).

**System tray:** ikon di panel atas menunjukkan status (abu-abu = terputus, kuning = proses, hijau = terhubung). Menu tray berisi Connect (profil terakhir), Disconnect, Tampilkan jendela, dan Keluar. Menutup jendela hanya menyembunyikannya ke tray; VPN tetap berjalan sampai Disconnect atau Keluar.

**Reconnect otomatis** (per profil, aktif secara default): jika tunnel putus setelah pernah terhubung, OpenFortie mencoba lagi dengan jeda 2, 5, 10, 20, lalu 30 detik, maksimal 5 percobaan berturut-turut. Reconnect memakai password dari keyring, jadi perlu "Simpan password di keyring" dicentang. Tidak ada reconnect jika Anda memutus sendiri, membatalkan autentikasi admin, atau tidak ada password tersimpan.

**Exit node** (per profil): aktifkan switch "Exit node" agar semua trafik laptop keluar lewat server VPN dan memakai IP server. Ini memakai `--half-internet-routes=1` dari openfortivpn. Server FortiGate harus mengizinkan trafik dari VPN ke internet (kebijakan forwarding/NAT), dan itu dikonfigurasi di sisi server.

**Exit lewat SSH (sshuttle)** (per profil): isi host, user, dan port SSH di bagian "Exit lewat SSH", simpan, lalu klik **Mulai** di kartu Exit SSH. Semua trafik laptop lewat server SSH, dan **Hentikan** membersihkan route dan firewall. Butuh `sshuttle` (`sudo apt install sshuttle`) dan key SSH tanpa passphrase di `~/.ssh` (id_ed25519, id_ecdsa, atau id_rsa). Host key baru diterima otomatis (`accept-new`) dan disimpan di `~/.ssh/known_hosts`.

**Tailscale** (tab Tailscale): atur login server (opsional, untuk Headscale), hostname, auth key (disimpan di keyring), exit node (dipilih dari node yang menawarkan exit), terima subnet routes, dan DNS Tailscale. **Connect** menjalankan `tailscale up --reset` dengan config itu; jika belum login, URL login dibuka di browser. **Disconnect** menjalankan `tailscale down`. Jika user belum jadi operator Tailscale, perintah diulang lewat pkexec sekali dan user dijadikan operator (`--operator`), jadi berikutnya tanpa dialog admin. Kartu **Akun** menampilkan semua akun Tailscale yang pernah login (`tailscale switch --list`); klik akun untuk berpindah, atau **+ Tambah akun** untuk login akun lain (memakai login server di config, default `https://controlplane.tailscale.com`; ganti untuk Headscale). Connect selalu memakai login server akun yang aktif. Config disimpan di `~/.config/openfortie/tailscale.json`. Butuh `tailscale` terpasang.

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
