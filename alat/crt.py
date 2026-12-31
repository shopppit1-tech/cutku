"""Pustaka Visual C++ (VCRUNTIME140.dll dan kawan-kawannya) untuk installer Windows.
Komputer baru belum tentu punya, dan tanpa itu Windows menolak membuka programnya.
python alat/crt.py FILE_ATAU_FOLDER...   menampilkan pustaka Visual C++ yang dibutuhkan tiap program"""
import os, re, shutil, struct, subprocess, sys
from pathlib import Path

VC = re.compile(r"(vcruntime|msvcp|vcomp|concrt|vccorlib)\d", re.I)


def baca(p):
    """(versi alat pembuatnya, nama DLL yang dibutuhkan) dari sebuah exe atau dll."""
    b = Path(p).read_bytes()
    pe = struct.unpack_from("<I", b, 0x3C)[0]
    if b[:2] != b"MZ" or b[pe : pe + 4] != b"PE\0\0":
        raise ValueError(f"{p} bukan program Windows")
    jumlah, besar = struct.unpack_from("<H", b, pe + 6)[0], struct.unpack_from("<H", b, pe + 20)[0]
    opt = pe + 24
    daftar = opt + (112 if struct.unpack_from("<H", b, opt)[0] == 0x20B else 96)
    bagian = [struct.unpack_from("<IIII", b, opt + besar + 40 * i + 8) for i in range(jumlah)]

    def letak(rva):
        return next(rva - va + raw for vs, va, rs, raw in bagian if va <= rva < va + max(vs, rs))

    nama = set()
    # Tabel impor biasa (1) dan impor tertunda (13).
    for nomor, langkah, kolom in ((1, 20, 12), (13, 32, 4)):
        rva = struct.unpack_from("<I", b, daftar + 8 * nomor)[0]
        o = letak(rva) if rva else None
        while o is not None and (x := struct.unpack_from("<I", b, o + kolom)[0]):
            s = letak(x)
            nama.add(b[s : b.index(b"\0", s)].decode("ascii").lower())
            o += langkah
    return (b[opt + 2], b[opt + 3]), nama


def program(p):
    p = Path(p)
    return [p] if p.is_file() else sorted(f for f in p.rglob("*") if f.suffix.lower() in (".exe", ".dll"))


def butuh(p):
    return {n for f in program(p) for n in baca(f)[1] if VC.match(n)}


def sumber():
    """(versi, folder) pustaka yang boleh dibagikan, dari Visual Studio terbaru di komputer ini."""
    cari = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)")) / "Microsoft Visual Studio/Installer/vswhere.exe"
    if not cari.exists():
        sys.exit("Visual Studio Build Tools tidak ditemukan, jadi pustaka Visual C++ tidak bisa disertakan.")
    t = subprocess.run([cari, "-products", "*", "-property", "installationPath", "-utf8"], capture_output=True, check=True).stdout.decode("utf8")
    v = []
    for akar in t.splitlines():
        for d in (Path(akar) / "VC/Redist/MSVC").glob("*/x64"):
            if re.fullmatch(r"\d+\.\d+\.\d+", d.parent.name):
                v.append((tuple(map(int, d.parent.name.split("."))), d))
    if not v:
        sys.exit("Pustaka Visual C++ yang boleh dibagikan tidak ada. Pasang komponen C++ di Visual Studio Installer.")
    return max(v)


def sertakan(untuk, tujuan):
    """Salin pustaka Visual C++ yang dibutuhkan program di folder `untuk` ke `tujuan`."""
    versi, asal = sumber()
    pembuat = max(baca(f)[0] for f in program(untuk))
    tujuan.mkdir(parents=True, exist_ok=True)
    for f in tujuan.glob("*.dll"):
        f.unlink()
    # Microsoft mensyaratkan pustaka yang sama atau lebih baru dari alat pembuat programnya.
    if versi[:2] < pembuat:
        pesan = f"Pustaka Visual C++ {versi[0]}.{versi[1]} lebih tua dari yang dibutuhkan ({pembuat[0]}.{pembuat[1]}). Perbarui Visual Studio."
        if os.environ.get("GITHUB_ACTIONS"):
            sys.exit(pesan)
        print(f"PERINGATAN: {pesan} Installer ini dibuat tanpa pustaka itu, jadi subtitle otomatis tidak jalan di komputer tanpa Visual C++.")
        return []
    ada = {f.name.lower(): f for f in asal.glob("Microsoft.VC*/*.dll")}
    antre, siap = sorted(butuh(untuk)), set()
    while antre:
        n = antre.pop()
        if n in siap:
            continue
        if n not in ada:
            sys.exit(f"{n} tidak ada di {asal}")
        siap.add(n)
        shutil.copyfile(ada[n], tujuan / n)
        antre += butuh(tujuan / n)
    print(f"Pustaka Visual C++ {'.'.join(map(str, versi))}: {', '.join(sorted(siap))}")
    return sorted(siap)


def periksa_mandiri(exe):
    """Program utama harus bisa dibuka di Windows yang masih kosong."""
    if n := butuh(exe):
        sys.exit(f"{Path(exe).name} masih membutuhkan {', '.join(sorted(n))}. Pastikan dibuat dengan crt-static.")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for a in sys.argv[1:]:
        for f in program(a):
            print(f"{f.name}: {', '.join(sorted(butuh(f))) or 'tidak butuh'}")
