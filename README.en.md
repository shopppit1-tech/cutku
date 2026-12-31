<div align="center">

# CutKu

**Editor video gratis dan open source untuk Android (dan Windows), ditulis dalam Rust.**
Tanpa watermark. Tanpa akun. File tetap di perangkat Anda.

[Unduh APK](https://github.com/Fattah22/cutku/releases/latest) • [Fitur](#fitur) • [Build](#build) • [Lisensi](#lisensi)

</div>

## Fitur

- ✂️ Timeline multi-track, kurva kecepatan, keyframe, pelacakan objek, edit berbasis teks
- 🎨 120 efek, 118 filter, 106 transisi, roda warna, HSL, kurva, LUT `.cube`
- 💬 Subtitle otomatis di perangkat, 52 gaya, impor/ekspor SRT
- 🧍 Hapus latar tanpa green screen, retouch wajah, auto-reframe
- 🎵 72 trek musik dan 71 efek suara, rekam suara, teks ke suara
- 🤖 Agen AI pilihan Anda sendiri (Claude, OpenAI, Gemini, OpenRouter, atau server lokal)
- 📤 Ekspor 480p sampai 8K, MP4/MOV, H.264/HEVC

Antarmuka berbahasa Indonesia. Android 10 atau lebih baru, arm64.

## Build

APK Android dibangun otomatis oleh GitHub Actions (`.github/workflows/build-android.yml`):
bahan besar (FFmpeg, whisper, model) diambil dari rilis `bahan-*` repo ini dan
diverifikasi sidik SHA-256-nya oleh `alat/bahan.py`, lalu `android/buat.py`
mengompilasi pustaka Rust untuk `aarch64-linux-android` dan mengemas APK bertanda tangan.

Build lokal (Linux): pasang Rust + target `aarch64-linux-android`, JDK 17, Android SDK
(platform 35, build-tools 35.0.0, NDK 28.2.13676358), unduh `cutku-bahan.zip` dari rilis
bahan, lalu:

```sh
python3 alat/bahan.py buka cutku-bahan.zip
CUTKU_SDK=$ANDROID_HOME CUTKU_JDK=$JAVA_HOME python3 android/buat.py --tanpa-daftar
```

Hasilnya `dist/CutKu-<versi>.apk`.

## Lisensi

Kode CutKu berlisensi [GPL-3.0](LICENSE). CutKu adalah fork dari proyek editor video
open source CanCut (© 2026 Vexana Digital, GPL-3.0); pemberitahuan hak cipta dan lisensi
asli dipertahankan apa adanya di `LICENSE` dan `LISENSI.md`. Komponen terbundel
mempertahankan lisensinya masing-masing, termasuk FFmpeg (GPL); lihat `LISENSI.md`.
