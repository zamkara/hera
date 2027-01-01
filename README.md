# Hera

Sesi Claude Code dari Telegram. Satu topik = satu sesi. Satu berkas kecil, ditulis dengan Rust.

> Siapa pun yang memegang token bot atau akun Telegram Anda bisa menyuruh Claude di komputer Anda. Simpan keduanya baik-baik, dan nyalakan verifikasi dua langkah di Telegram.

Hera jalan di laptop sebagai layanan latar. Ia yang menghubungi Telegram, jadi tidak ada port yang dibuka dan tidak ada yang di-deploy. Laptop harus menyala dan online.

## Yang dibutuhkan

- Linux (x86_64 atau aarch64) dengan systemd.
- [Claude Code](https://code.claude.com/docs) sudah terpasang dan sudah login. Hera memakai akun dan pengaturan Claude Code Anda sendiri.
- Folder `~/Projects`. Sesi hanya bisa dibuka di dalamnya.
- Akun Telegram.

## Memasang

```sh
curl -fsSL https://raw.githubusercontent.com/zamkara/hera/main/install.sh | sh
```

Skrip itu mengunduh biner dari [rilis terbaru](https://github.com/zamkara/hera/releases/latest), mencocokkan checksum-nya, lalu menaruhnya di `~/.local/bin`. Baca dulu [`install.sh`](install.sh) kalau mau.

Dari sumber juga bisa: `cargo install --git https://github.com/zamkara/hera`.

## Menyiapkan

1. Di [@BotFather](https://t.me/BotFather) kirim `/newbot`, lalu ikuti petunjuknya sampai mendapat token.
2. Masih di BotFather, buka pengaturan bot itu dan nyalakan topik di chat pribadi.
3. Jalankan `hera setup`. Tempel tokennya (tidak ditampilkan), lalu kirim kode yang muncul di layar ke bot Anda. Akun yang mengirim kode itu menjadi pemiliknya.
4. Nyalakan layanannya:

   ```sh
   systemctl --user daemon-reload && systemctl --user enable --now hera
   ```

Supaya tetap jalan setelah Anda logout: `loginctl enable-linger`. Melihat catatannya: `journalctl --user -u hera -f`.

Memperbarui: jalankan lagi perintah pasang, lalu `systemctl --user restart hera`.

Mencopot:

```sh
systemctl --user disable --now hera
rm ~/.local/bin/hera ~/.config/systemd/user/hera.service
rm -r ~/.config/hera ~/.local/share/hera
```

## Memakai

| Perintah | |
| --- | --- |
| `/new my-app` | sesi baru di `~/Projects/my-app` |
| `/new` | pilih foldernya |
| `/list` | sesi yang ada, termasuk yang terbuka di terminal |
| `/resume` | lanjutkan sesi lama |
| `/stop` | hentikan sesi di topik ini |

Topik yang dibuat sendiri juga bisa: tulis pesan, lalu pilih foldernya. Teks dan gambar diterima.

## Yang dijaga

- Hanya satu akun yang dijawab. Orang lain tidak mendapat balasan apa pun.
- Sesi hanya dibuka di dalam `~/Projects`.
- Claude meminta izin lewat tombol, dengan perintah yang tampil utuh. Tidak dijawab 30 menit berarti ditolak. Yang sudah diizinkan di pengaturan Claude Code tidak ditanyakan lagi.
- Sesi yang masih terbuka di terminal tidak disentuh.
- Token ada di `~/.config/hera/settings.json`, hanya bisa dibaca akun ini.
- Paling banyak empat sesi bekerja bersamaan. Sesi yang diam 30 menit ditidurkan, dan bangun lagi saat ditulisi.

## Mengembangkan

`cargo test` memakai Telegram dan Claude tiruan. `cargo test -- --ignored the_real` memeriksa sambungan ke Claude Code yang asli tanpa memakai model.

Izin dijawab dengan cara yang dipakai Agent SDK resmi (`--permission-prompt-tool stdio`). Cara itu direkam dari SDK 0.3.358 dan Claude Code 2.1.358, tetapi tidak dijelaskan di dokumentasinya. Bila suatu saat berubah, izin tidak terjawab dan tidak ada yang dijalankan.

Kerja sehari-hari di branch `develop`. Menggabungkannya ke `main` menjalankan pemeriksaan, membangun biner, dan membuat rilis beserta catatan perubahannya. Nomor versi naik sendiri: `feat:` menaikkan angka tengah, yang lain angka terakhir, dan versi yang lebih tinggi di `Cargo.toml` menang.
