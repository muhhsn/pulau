# Berkontribusi

Terima kasih sudah mau ikut. Beberapa hal yang membuat prosesnya lancar:

- Kalau menemukan bug, tulis versi KDE Plasma, distro, dan hasil `./target/release/pulau --version`. Jalankan dengan `PULAU_DEBUG=1` dan sertakan lognya kalau relevan.
- Untuk fitur baru, buka issue dulu supaya kita sepakat arahnya sebelum kamu menulis banyak kode.
- Jalankan `cargo test --no-default-features` dan pastikan `cargo build` tidak memunculkan warning sebelum mengirim pull request.
- Pulau harus tetap bisa dijalankan tanpa layer-shell (`--no-default-features`), jangan memasukkan kode yang membuat mode itu rusak.
- Proyek ini dibuat dari nol. Jangan memasukkan kode, aset, atau desain dari aplikasi lain yang lisensinya tidak mengizinkan, termasuk hasil dekompilasi.
- Dengan mengirim kontribusi, kamu setuju kodenya dirilis di bawah GPL-3.0-or-later.
