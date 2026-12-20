# Pulau

Overlay ala "dynamic island" untuk KDE Plasma di Wayland, ditulis dengan Rust dan GTK4. Pulau duduk di tengah atas layar. Saat tidak ada yang terjadi ia hanya berupa garis tipis, dan ia membesar ketika ada yang perlu ditampilkan: musik yang sedang diputar, rekaman, notifikasi, atau kotak pencarian.

Proyek ini dibuat dari nol. Ia terinspirasi dari konsep dynamic island secara umum, tidak memakai kode, nama, atau desain dari aplikasi lain.

Status: masih awal. Sebagian besar fiturnya sudah dipakai sehari-hari, tapi beberapa bagian (ditandai di bawah) belum diuji di banyak mesin. Bug report sangat membantu.

## Yang bisa dilakukan

Gambar di bawah adalah tangkapan dari aplikasinya sendiri dengan data contoh (lagu, artis, lirik, dan nama file di dalamnya karangan). Ini jendela biasa di X11, bukan tangkapan dari KDE, jadi tampilan di desktop kamu bisa sedikit berbeda. Latar belakangnya wallpaper Cachy Topography dari [cachyos-wallpapers](https://github.com/CachyOS/cachyos-wallpapers), milik proyek CachyOS dan bukan bagian dari Pulau.

![Semua fitur](docs/semua-fitur.png)

**Sapaan.** Begitu Pulau jalan, kapsul muncul sebentar dan menyapa satu kata demi satu kata, tiap kata di tengah kapsul: "Hello", "Selamat", lalu pagi, siang, sore, atau malam sesuai jam sistem (pagi 04.00 sampai 10.59, siang 11.00 sampai 14.59, sore 15.00 sampai 17.59, malam 18.00 sampai 03.59). Tiap kata memudar masuk lalu keluar sebelum kata berikutnya. Matikan dengan `pulau --no-greeting`.

![Sapaan: Hello](docs/01-Sapaan-1-Hello.png)
![Sapaan: Selamat](docs/02-Sapaan-2-Selamat.png)
![Sapaan: malam](docs/03-Sapaan-3-malam.png)

**Standby.** Tanpa aktivitas, pulau berupa garis sepanjang ujung jari. Arahkan kursor ke garis itu dan ia melebar jadi jam digital. Di kiri jam ada persen CPU, di kanannya persen RAM, masing-masing dengan ikon. Susunannya simetris dan lebar angka dibuat tetap supaya kapsul tidak bergeser. Angka berubah merah kalau CPU di atas 85% atau RAM di atas 90%. Datanya dibaca dari `/proc` hanya selama kapsul tampil. Kursor pergi, ia menciut lagi.

![Standby](docs/04-Standby.png)
![Jam, CPU, dan RAM](docs/05-Jam-CPU-RAM.png)

**Dasbor.** Klik pulau saat idle. Muncul jam analog di kiri, kalender sebulan penuh di tengah (tombol panah untuk pindah bulan, klik judul bulan untuk kembali ke bulan ini), dan tiga tombol di kanan: rekam suara, rekam layar, dan screenshot. Arahkan kursor ke tombol untuk melihat namanya.

![Dasbor](docs/06-Dasbor.png)
![Nama tombol saat di-hover](docs/07-Dasbor-nama-tombol.png)

**Musik.** Pemutar apa pun yang mendukung MPRIS (Spotify, Elisa, mpv, browser, dan seterusnya) muncul di pulau dengan judul dan artis. Saat pulau dibuka, di kiri terlihat sampul album, waktu berjalan, sisa waktu, bar progres, dan tombol sebelumnya, putar/jeda, berikutnya. Di kanan, dipisah garis tipis, ada lirik tersinkron: baris yang sedang dinyanyikan ditebalkan, satu baris sebelum dan sesudahnya redup, dan baris panjang dilipat, tidak dipotong. Sampul diambil dari metadata pemutar (`mpris:artUrl`); alamat http(s) diunduh sekali dengan `curl` ke `~/.cache/pulau/art/`.

Lirik diambil dari [LRCLIB](https://lrclib.net) dengan `curl`, jadi `curl` harus terpasang dan Pulau mengirim judul, artis, album, dan durasi lagu ke layanan itu. Hasilnya disimpan di `~/.cache/pulau/lyrics/` agar lagu yang sama tidak diambil dua kali. Kalau lagunya tidak punya lirik tersinkron, bagian lirik disembunyikan.

![Halaman musik](docs/15-Musik-halaman-penuh.png)

**Mode musik (saat lagu diputar).** Selama musik diputar dan tidak ada aktivitas lain, pulau yang menciut hanya berupa garis-garis visualizer kecil, tanpa latar kapsul. Garisnya hitam dengan tepi putih tipis agar tetap terlihat di latar terang maupun gelap. Kursor di atasnya melebarkannya menjadi satu baris: persentase baterai (cincin, hijau saat mengisi daya; disembunyikan di komputer tanpa baterai) di kiri, jam di tengah, visualizer di kanan. Klik untuk membuka halaman musik penuh. Visualizer hanya animasi hiasan yang berjalan saat lagu diputar, bukan hasil analisis audio sebenarnya. Saat musik dijeda, pulau kembali ke garis tipis biasa.

![Mode musik: visualizer](docs/13-Musik-visualizer.png)
![Mode musik saat di-hover](docs/14-Musik-hover.png)

**Notifikasi.** Notifikasi dari aplikasi lain ditampilkan sebentar di pulau. Popup bawaan Plasma tetap muncul, Pulau hanya mengamati `org.freedesktop.Notifications` dan tidak mengambil alih apa pun.

![Notifikasi](docs/12-Notifikasi.png)

**Pencarian.** Tekan Ctrl+Space, pulau berubah jadi kolom input. Ketik untuk mencari aplikasi dan file, panah atas/bawah untuk memilih, Enter untuk membuka, Esc untuk menutup.

![Pencarian](docs/11-Pencarian.png)

- Aplikasi langsung dijalankan.
- File atau folder ditampilkan dalam keadaan terpilih di file manager yang kamu pakai (lewat `org.freedesktop.FileManager1`). Kalau tidak tersedia, folder induknya dibuka dengan `xdg-open`.
- Indeks file dibuat di latar belakang dari folder home, mengabaikan file tersembunyi dan folder seperti `node_modules` dan `target`, lalu diperbarui tiap 10 menit.

**Beberapa aktivitas sekaligus.** Aktivitas lain muncul sebagai gelembung kecil di kanan pulau. Klik gelembung untuk menjadikannya yang utama. Klik di luar pulau atau tekan Esc untuk menutup. Klik di luar pulau diteruskan ke aplikasi di bawahnya.

### Rekaman

- **Rekam suara** memakai `pw-record` dari PipeWire. Hasilnya di `~/Music/Pulau/memo-<waktu>.wav`.

  ![Rekam suara](docs/08-Rekam-suara.png)

- **Screenshot** memakai Spectacle (pulau menutup dulu, lalu Spectacle meminta area). Hasilnya di `~/Pictures/Screenshots/`.
- **Rekam layar** memakai Spectacle juga, hasilnya di `~/Videos/Pulau/`. Bagian ini eksperimental dan belum diuji di KDE sungguhan. Spectacle tidak punya perintah stop lewat CLI, jadi Pulau menghentikannya dengan menjalankan `spectacle` sekali lagi, yang menurut laporan bug KDE memang cara kerjanya tapi bukan perilaku yang didokumentasikan. Tombol jeda dilakukan dengan SIGSTOP/SIGCONT ke prosesnya, jadi hasil video setelah dijeda bisa tidak mulus. Saat merekam, pulau menjadi penghitung waktu, dan kalau kursor diarahkan ke sana muncul tombol jeda dan stop.

![Penghitung waktu rekam layar](docs/09-Rekam-layar-timer.png)
![Jeda dan stop](docs/10-Rekam-layar-jeda-stop.png)
- Pulau tidak bisa disembunyikan dari hasil rekaman layar, karena KWin merekam semua yang tampil.

## Memasang

Dicoba di CachyOS (Arch) dengan KDE Plasma di Wayland. Kebutuhan: Rust, GTK4, gtk4-layer-shell, PipeWire, curl (untuk lirik dan sampul), dan Spectacle (untuk screenshot dan rekam layar).

    sudo pacman -S --needed rust gtk4 gtk4-layer-shell pipewire curl spectacle
    git clone https://github.com/muhhsn/pulau
    cd pulau
    cargo build --release
    ./target/release/pulau

Untuk melihat tampilan tanpa layer-shell (jendela biasa, berguna saat debugging):

    cargo run --no-default-features

Tes:

    cargo test --no-default-features

### Pasang ke sistem

Cara paling sederhana, tanpa hak root:

    install -Dm755 target/release/pulau ~/.local/bin/pulau

Pastikan `~/.local/bin` ada di `PATH`. Supaya jalan otomatis saat login, buat `~/.config/autostart/pulau.desktop`:

    [Desktop Entry]
    Type=Application
    Name=Pulau
    Exec=/home/NAMAKAMU/.local/bin/pulau

Ganti `NAMAKAMU` dengan nama penggunamu. Untuk melepas: hapus `~/.local/bin/pulau`, file autostart tadi, dan `~/.local/share/applications/io.github.muhhsn.Pulau.desktop` kalau kamu menjalankan skrip desktop entry di bawah. Cache ada di `~/.cache/pulau/`.

Skrip `data/install-desktop-entry.sh` membuat desktop entry yang menunjuk ke `target/release/pulau` di folder repo, jadi jangan hapus folder itu setelah memasang. Kalau kamu memindahkan binarnya ke `~/.local/bin`, ubah baris `Exec` di file desktop entry tadi.

### Hyprland dan compositor lain

Belum didukung dan belum diuji. Pulau butuh protokol layer-shell (ada di Hyprland, Sway, dan KWin), tapi screenshot dan rekam layarnya memanggil Spectacle, dan shortcut globalnya lewat portal yang tidak semua compositor sediakan. Di compositor lain, tampilan dasar dan musik kemungkinan jalan, sisanya belum tentu.

## Shortcut Ctrl+Space

Wayland tidak mengizinkan aplikasi menangkap tombol global sendiri, jadi ada dua cara.

**Lewat portal (otomatis).** Jalankan sekali:

    bash data/install-desktop-entry.sh

Lalu jalankan Pulau. Shortcut akan muncul di Pengaturan Sistem, Keyboard, Pintasan, di bawah "Pulau", dan bisa diganti dari sana.

**Manual (selalu bisa).** Di Pengaturan Sistem, Keyboard, Pintasan, tambah perintah baru:

    gapplication action io.github.muhhsn.Pulau toggle-search

lalu pasang Ctrl+Space. Pulau harus sedang berjalan. Perintah yang sama bisa dijalankan di terminal untuk mengetes tanpa tombol.

Kalau tidak terjadi apa-apa, kemungkinan Ctrl+Space sudah dipakai pengalih input (fcitx atau ibus). Bebaskan kombinasi itu atau pilih tombol lain.

## Struktur kode

    src/main.rs      titik masuk, menyalakan thread tokio dan GTK
    src/mpris.rs     klien MPRIS untuk musik
    src/notify.rs    pemantau notifikasi lewat D-Bus
    src/greeting.rs  sapaan saat Pulau dimulai (pilih kata sesuai jam)
    src/art.rs       sampul album
    src/lyrics.rs    lirik LRCLIB: ambil, cache, parser LRC
    src/hub.rs       rekaman, dan penggabung semua aktivitas jadi satu Snapshot
    src/ui.rs        tampilan pulau, halaman tiap aktivitas, gelembung
    src/dash.rs      dasbor: jam analog, kalender, tombol
    src/calendar.rs  hitungan kalender
    src/search.rs    pencarian aplikasi dan file
    src/shortcut.rs  shortcut global lewat xdg-desktop-portal
    src/model.rs     tipe data bersama

Variabel lingkungan untuk debugging: `PULAU_DEBUG=1` mencatat event hover dan pencarian, `PULAU_DEBUG_BG=1` mewarnai bentuk jendela. Gambar di `docs/` dibuat dengan mode jendela biasa di Xvfb dan data contoh.

## Rencana

Belum dikerjakan, dan belum tentu: menyembunyikan pulau saat ada aplikasi fullscreen, dukungan Hyprland, dan merapikan judul lagu (misalnya membuang "(Remastered)" dan "feat.") sebelum mencari lirik.

## Berkontribusi

Issue dan pull request dipersilakan. Baca [CONTRIBUTING.md](CONTRIBUTING.md) sebentar sebelum mulai.

## Lisensi

GPL-3.0-or-later. Lihat berkas [LICENSE](LICENSE).
