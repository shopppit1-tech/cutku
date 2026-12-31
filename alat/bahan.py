"""Bahan besar (FFmpeg, whisper, model, pustaka Android, NSIS) yang tidak muat di git.
python alat/bahan.py kemas          membuat target/cutku-bahan.zip dan mencatat sidiknya di alat/bahan.json
python alat/bahan.py buka FILE.zip  memeriksa sidiknya, lalu mengisi folder vendor"""
import hashlib, json, sys, zipfile
from pathlib import Path

root = Path(__file__).resolve().parent.parent
catatan = root / "alat/bahan.json"
ISI = ["vendor/ffmpeg", "vendor/whisper", "vendor/models/modnet.onnx", "vendor/models/yunet.onnx", "vendor/models/wajah.onnx", "vendor/models/yunet-LICENSE.txt", "vendor/android/arm64-v8a", "vendor/android/lisensi", "vendor/android/NotoColorEmoji.ttf", "vendor/android/paket.json"]


def sidik(p):
    with open(p, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def daftar():
    """Pasangan (nama di zip, file) yang urutannya selalu sama."""
    for n in ISI:
        p = root / n
        for f in [p] if p.is_file() else sorted(x for x in p.rglob("*") if x.is_file()):
            yield f.relative_to(root).as_posix(), f
    nsis = root / "vendor/nsis"
    if not nsis.exists():
        nsis = root / "target/nsis/nsis-3.13"
    for f in sorted(x for x in nsis.rglob("*") if x.is_file()):
        yield "vendor/nsis/" + f.relative_to(nsis).as_posix(), f


def isi_kini():
    return hashlib.sha256("".join(f"{n} {sidik(f)}\n" for n, f in daftar()).encode()).hexdigest()


def tercatat():
    """Catatan zip terakhir, bila isinya masih sama dengan folder vendor."""
    d = json.loads(catatan.read_text(encoding="utf8")) if catatan.exists() else {}
    return d if d.get("isi") == isi_kini() else None


def kemas():
    paket = root / "target/cutku-bahan.zip"
    lama = tercatat()
    if lama and paket.exists() and sidik(paket) == lama["sha256"]:
        return paket, lama
    isi = isi_kini()
    with zipfile.ZipFile(paket, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for n, f in daftar():
            # Tanggal tetap: bahan yang sama menghasilkan zip yang sama.
            i = zipfile.ZipInfo(n, (2026, 1, 1, 0, 0, 0))
            i.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(i, f.read_bytes())
    data = {"tag": f"bahan-{isi[:10]}", "file": paket.name, "sha256": sidik(paket), "isi": isi}
    catatan.write_text(json.dumps(data, indent=1) + "\n", encoding="utf8", newline="\n")
    return paket, data


def buka(p):
    if sidik(p) != json.loads(catatan.read_text(encoding="utf8"))["sha256"]:
        sys.exit("Bahan yang diunduh tidak cocok dengan alat/bahan.json, jadi ditolak")
    with zipfile.ZipFile(p) as z:
        if any(not n.startswith("vendor/") or ".." in n.split("/") for n in z.namelist()):
            sys.exit("Isi bahan tidak wajar")
        z.extractall(root)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["kemas"]:
            p, d = kemas()
            print(f"{p.name}: {p.stat().st_size / 1e6:.0f} MB, {d['tag']}")
        case ["buka", p]:
            buka(p)
        case _:
            sys.exit(__doc__)
