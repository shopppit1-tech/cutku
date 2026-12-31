"""Mengambil huruf Noto Color Emoji format gambar (CBDT) untuk versi Android; versinya dikunci.
Huruf emoji bawaan Android baru memakai COLRv1 yang belum didukung mesin teks CutKu.
Pemakaian: python alat/emoji_android.py   Hasil: vendor/android/NotoColorEmoji.ttf"""
import hashlib, struct, sys, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSI = "v2026-09-24-unicode18_0"
SHA = "15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44"
ALAMAT = f"https://raw.githubusercontent.com/googlefonts/noto-emoji/{VERSI}/"


def ambil(f):
    return urllib.request.urlopen(ALAMAT + f, timeout=60).read()


b = ambil("2D/fonts/NotoColorEmoji.ttf")
h = hashlib.sha256(b).hexdigest()
tabel = [b[12 + i * 16:16 + i * 16] for i in range(struct.unpack(">H", b[4:6])[0])]
if b"CBDT" not in tabel or (SHA and h != SHA):
    sys.exit(f"Huruf tidak sesuai: {h} {tabel}")
(ROOT / "vendor/android/NotoColorEmoji.ttf").write_bytes(b)
(ROOT / "vendor/android/lisensi/noto-emoji.txt").write_bytes(ambil("2D/fonts/LICENSE"))
print(len(b), h, tabel)
