"""Menyiapkan FFmpeg untuk Android dari repositori resmi Termux.
Pemakaian: python alat/ffmpeg_android.py [aarch64 x86_64]
Hasil: vendor/android/<abi>/lib*.so, vendor/android/paket.json, vendor/android/lisensi/"""
import hashlib, io, json, lzma, struct, sys, tarfile, urllib.request
from pathlib import Path

root = Path(__file__).resolve().parent.parent
REPO = "https://packages.termux.dev/apt/termux-main/"
ABI = {"aarch64": "arm64-v8a", "x86_64": "x86_64"}
# Program yang dijalankan CutKu; sisanya adalah pustaka yang mereka butuhkan.
MAU = {"ffmpeg": ["bin/ffmpeg", "bin/ffprobe"]}
# Pustaka bawaan Android; tidak ikut dibungkus.
SISTEM = {"libc.so", "libm.so", "libdl.so", "liblog.so", "libandroid.so", "libmediandk.so", "libEGL.so", "libGLESv2.so", "libGLESv1_CM.so", "libvulkan.so", "libOpenSLES.so", "libaaudio.so", "libcamera2ndk.so", "libnativewindow.so", "libjnigraphics.so", "libbinder_ndk.so", "libOpenMAXAL.so", "libGLESv3.so"}
unduhan = root / "target/android/termux"


def ambil(path, sha=None):
    f = unduhan / path.replace("/", "_")
    f.parent.mkdir(parents=True, exist_ok=True)
    if not f.exists() or sha is None:
        f.write_bytes(urllib.request.urlopen(REPO + path, timeout=120).read())
    b = f.read_bytes()
    if sha and hashlib.sha256(b).hexdigest() != sha:
        f.unlink()
        sys.exit(f"Sidik {path} tidak cocok")
    return b


def isi_deb(b):
    """Baca data.tar.* dari paket .deb (arsip ar)."""
    i = 8
    while i < len(b):
        nama, n = b[i : i + 16].decode().strip().rstrip("/"), int(b[i + 48 : i + 58])
        if nama.startswith("data.tar"):
            d = b[i + 60 : i + 60 + n]
            return tarfile.open(fileobj=io.BytesIO(lzma.decompress(d) if nama.endswith("xz") else d))
        i += 60 + n + (n & 1)
    raise ValueError("deb")


def dinamis(b):
    """(offset string, isi) tiap DT_NEEDED dan DT_SONAME dari ELF 64-bit."""
    phoff, phn = struct.unpack_from("<Q", b, 32)[0], struct.unpack_from("<H", b, 56)[0]
    seg = [struct.unpack_from("<IIQQQQQQ", b, phoff + 56 * i) for i in range(phn)]
    dyn = next(s for s in seg if s[0] == 2)
    tag = [struct.unpack_from("<qQ", b, dyn[2] + 16 * i) for i in range(dyn[5] // 16)]
    alamat = next(v for t, v in tag if t == 5)
    s = next(s for s in seg if s[0] == 1 and s[3] <= alamat < s[3] + s[5])
    tab = alamat - s[3] + s[2]
    out = []
    for t, v in tag:
        if t in (1, 14):
            o = tab + v
            out.append((t, o, b[o : b.index(b"\0", o)].decode()))
    return out


def nama_apk(n):
    """Android hanya memasang file berpola lib*.so: libz.so.1 -> libz_1.so (panjangnya sama)."""
    if ".so." in n:
        a, v = n.split(".so.", 1)
        n = f"{a}_{v}.so"
    return n


def siapkan(arch):
    teks = ambil(f"dists/stable/main/binary-{arch}/Packages").decode()
    paket = {}
    for blok in teks.split("\n\n"):
        d = dict(x.split(": ", 1) for x in blok.splitlines() if ": " in x and not x.startswith(" "))
        if "Package" in d:
            paket[d["Package"]] = d
    arsip, asal = {}, {}

    def muat(p):
        """File paket berikut pustakanya; tautan simbolik diikuti."""
        if p in arsip or p not in paket:
            return
        t = isi_deb(ambil(paket[p]["Filename"], paket[p]["SHA256"]))
        arsip[p] = t
        for m in t.getmembers():
            n = m.name.split("files/usr/")[-1]
            if n.startswith("lib/") and n.count("/") == 1 and ".so" in n:
                asal.setdefault(n[4:], (p, m))

    antre, siap, dipakai = [], {}, set()
    for p, berkas in MAU.items():
        if p not in paket:
            print(f"{arch}: paket {p} tidak ada, dilewati")
            continue
        muat(p)
        for b in berkas:
            m = next((m for m in arsip[p].getmembers() if m.name.endswith("files/usr/" + b)), None)
            if m:
                antre.append((f"lib{Path(b).name}.so".replace("-", "_"), p, m))
            else:
                print(f"{arch}: {b} tidak ada di {p}")

    def cari(n, p):
        """Pustaka n dicari di ketergantungan paket p, makin lama makin dalam."""
        # Paket dasar Termux tidak ditulis sebagai ketergantungan.
        lihat, baris = set(), [p, n.split(".so")[0], "libc++", "zlib", "openssl"]
        while baris:
            q = baris.pop(0)
            if q in lihat:
                continue
            lihat.add(q)
            muat(q)
            if n in asal:
                return asal[n]
            baris += [x.split("(")[0].split("|")[0].strip() for x in paket.get(q, {}).get("Depends", "").split(",") if x.strip()]
        return None

    while antre:
        nama, p, m = antre.pop(0)
        if nama in siap:
            continue
        while m.issym():
            m = arsip[p].getmember(m.name.rsplit("/", 1)[0] + "/" + m.linkname.split("/")[-1])
        b = bytearray(arsip[p].extractfile(m).read())
        dipakai.add(p)
        for t, o, n in dinamis(bytes(b)):
            baru = nama_apk(n)
            assert len(baru) == len(n)
            b[o : o + len(n)] = baru.encode()
            if t == 1 and n not in SISTEM and baru not in siap:
                k = cari(n, p)
                if not k:
                    sys.exit(f"{arch}: {n} (untuk {nama}) tidak ditemukan")
                antre.append((baru, *k))
        siap[nama] = bytes(b)
    d = root / "vendor/android" / ABI[arch]
    d.mkdir(parents=True, exist_ok=True)
    for f in d.iterdir():
        f.unlink()
    for n, b in siap.items():
        (d / n).write_bytes(b)
    print(f"{arch}: {len(siap)} file, {sum(map(len, siap.values())) / 1e6:.0f} MB, dari {len(dipakai)} paket")
    lis = root / "vendor/android/lisensi"
    lis.mkdir(exist_ok=True)
    for p in dipakai:
        t = [arsip[p].extractfile(m).read().decode("utf8", "replace") for m in arsip[p].getmembers() if f"share/doc/{p}/" in m.name and m.isfile() and ("copyright" in m.name or "LICENSE" in m.name.upper())]
        if t:
            (lis / f"{p}.txt").write_text("\n\n".join(t), encoding="utf8")
    return {p: {k: paket[p].get(k, "") for k in ("Version", "SHA256", "Filename", "Homepage")} for p in sorted(dipakai)}


hasil = {a: siapkan(a) for a in (sys.argv[1:] or list(ABI))}
f = root / "vendor/android/paket.json"
f.write_text(json.dumps({**(json.loads(f.read_text(encoding="utf8")) if f.exists() else {}), **hasil}, indent=1), encoding="utf8")
