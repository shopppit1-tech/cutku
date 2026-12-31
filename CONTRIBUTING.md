# Ikut membantu CutKu

## Melaporkan bug

Buka [issue baru](https://github.com/Fattah22/cutku/issues/new) dan sertakan:

- versi CutKu, serta versi Windows atau model HP dan versi Android
- langkah sampai masalahnya muncul, dan apa yang seharusnya terjadi
- tangkapan layar atau pesan errornya

Jangan lampirkan API key atau video pribadi.

## Mengubah kode

Untuk perubahan besar, buka issue dulu supaya arahnya disepakati sebelum Anda menulis kode.

Anda membutuhkan Windows, Git, Python 3.12, Rust, dan [GitHub CLI](https://cli.github.com).

```bash
git clone https://github.com/Fattah22/cutku.git
cd cutku
```

FFmpeg, whisper, dan model tidak disimpan di git. Nama rilisnya tercatat sebagai `tag` di `alat/bahan.json`; ganti `TAG` di bawah dengan nilai itu:

```bash
gh release download TAG -R Fattah22/cutku -p cutku-bahan.zip -D target
python alat/bahan.py buka target/cutku-bahan.zip
cargo run --release
```

Sebelum mengirim pull request, jalankan tes yang berkaitan, misalnya:

```bash
cargo test --lib
cargo test --test tahap1_editor
```

Daftar tes lengkap ada di [catatan pengembangan](docs/PENGEMBANGAN.md). Satu pull request sebaiknya berisi satu perubahan. Kode yang Anda kirim akan berlisensi GPL-3.0, sama seperti proyek ini.
