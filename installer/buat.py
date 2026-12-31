"""Membuat installer. Pemakaian: python installer/buat.py FOLDER_NSIS [--tanpa-daftar]
Hasil: dist/CutKu-Setup-<versi>.exe dan dist/pembaruan.json (daftar versi untuk pembaruan otomatis)."""
import hashlib, os, re, subprocess, sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(root / "alat"))
import crt

nsis = Path(sys.argv[1]).resolve() / "makensis.exe"
versi = re.search(r'^version = "(.+?)"', (root / "Cargo.toml").read_text(encoding="utf8"), re.M)[1]
subprocess.run([sys.executable, root / "alat/lisensi.py"], check=True)
# Lokasi folder pembuat tidak ikut tertanam di program yang dibagikan.
home = os.environ.get("CARGO_HOME") or str(Path.home() / ".cargo")
flags = [f"--remap-path-prefix={Path.home()}=~", f"--remap-path-prefix={home}=cargo", f"--remap-path-prefix={root}=cutku"]
# Pustaka Visual C++ digabung ke dalam exe: komputer pengguna belum tentu punya VCRUNTIME140.dll.
flags.append("-Ctarget-feature=+crt-static")
env = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}
subprocess.run(["cargo", "build", "--release", "--bin", "cutku"], cwd=root, env=env, check=True)
# Pustaka C tetap menanam lokasi kompilasi; nama akun pembuat diganti huruf x sama panjang.
exe = root / "target/paket/cutku.exe"
exe.parent.mkdir(exist_ok=True)
data = (root / "target/release/cutku.exe").read_bytes()
nama = "\\Users\\" + Path.home().name
for enc in ("utf-8", "utf-16le"):
    data = data.replace(nama.encode(enc), ("\\Users\\" + "x" * len(Path.home().name)).encode(enc))
exe.write_bytes(data)
crt.periksa_mandiri(exe)
# whisper dibuat pihak lain dan tetap membutuhkannya, jadi pustakanya ikut di folder yang sama.
pustaka = root / "target/paket/crt"
tambahan = crt.sertakan(root / "vendor/whisper", pustaka)
# Kunci tanda tangan pembaruan harus berpasangan dengan yang tertanam di program.
rahasia = root / "rahasia/kunci-rilis.txt"
baris = [f'Delete "$INSTDIR\\{d}\\{f.name}"' for d in ("ffmpeg", "whisper") for f in sorted((root / "vendor" / d).iterdir())]
baris += [f'Delete "$INSTDIR\\models\\{m}"' for m in ("modnet.onnx", "yunet.onnx", "wajah.onnx")]
baris += [f'Delete "$INSTDIR\\whisper\\{n}"' for n in tambahan]
daftar = root / "target/hapus.nsh"
daftar.write_text("\n".join(baris) + "\n", encoding="utf8")
out = root / "dist" / f"CutKu-Setup-{versi}.exe"
out.parent.mkdir(exist_ok=True)
r = subprocess.run([nsis, "/V2", "/INPUTCHARSET", "UTF8", f"/DVERSI={versi}", f"/DAKAR={root}", f"/DEXE={exe}", f"/DCRT={pustaka}", f"/DDAFTAR={daftar}", f"/DHASIL={out}", root / "installer/cutku.nsi"])
if r.returncode:
    sys.exit(r.returncode)
if "--tanpa-daftar" in sys.argv:
    pass  # ditandatangani di tempat lain (GitHub Actions)
elif rahasia.exists():
    daftar_versi = out.with_name("pembaruan.json")
    catatan = root / "installer/catatan-rilis.txt"
    subprocess.run(["cargo", "run", "-q", "--example", "rilis", "--", "tanda", rahasia, versi, out, catatan, daftar_versi], cwd=root, check=True)
    print("pembaruan.json: unggah bersama installernya")
else:
    print("PERINGATAN: rahasia/kunci-rilis.txt tidak ada, jadi pembaruan otomatis untuk versi ini tidak dibuat")
print(f"{out.name}: {out.stat().st_size / 1e6:.0f} MB, sha256 {hashlib.sha256(out.read_bytes()).hexdigest()}")
