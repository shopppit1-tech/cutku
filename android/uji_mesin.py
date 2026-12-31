"""Menjalankan tes mesin editor di dalam emulator Android x86_64 yang sedang menyala.
Pemakaian: python android/uji_mesin.py [NAMA_TES...]   (ADB_ARG berisi argumen adb tambahan)"""
import json, os, shlex, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from alat import ROOT, SDK, TRIPLE, lingkungan

ADB = [str(SDK / "platform-tools/adb.exe"), *shlex.split(os.environ.get("ADB_ARG", ""))]
tes = sys.argv[1:] or ["tahap1_editor", "tahap2_ekspor", "tahap4_pro", "tahap5_lanjutan", "tahap6_pustaka", "tahap8_akun_cloud"]
r = subprocess.run(["cargo", "test", "--no-run", "--message-format=json-render-diagnostics", "-j", os.environ.get("CUTKU_J", "7"), "--target", TRIPLE["x86_64"], "--target-dir", "target/hp", *[x for t in tes for x in ("--test", t)]],
                   cwd=ROOT, env=lingkungan("x86_64"), stdout=subprocess.PIPE, text=True, encoding="utf8")
if r.returncode:
    sys.exit(r.returncode)
bin = {j["target"]["name"]: j["executable"] for j in map(json.loads, r.stdout.splitlines()) if j.get("reason") == "compiler-artifact" and j.get("executable")}
D = "/data/local/tmp/cutku"
# Ucapan uji dibuat Windows saat tes biasa; suara Android hanya bisa diuji dari dalam aplikasinya.
UCAPAN = ROOT / "target/tmp/media/ucapan.wav"
BATAS = 600  # detik per berkas tes; yang macet dihentikan
subprocess.run([*ADB, "shell", "mkdir", "-p", f"{D}/lib", f"{D}/data/models", f"{D}/tes"], check=True)
subprocess.run([*ADB, "push", "--sync", *map(str, (ROOT / "vendor/android/x86_64").glob("*.so")), f"{D}/lib/"], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
subprocess.run([*ADB, "push", "--sync", *(str(ROOT / "vendor/models" / m) for m in ("modnet.onnx", "yunet.onnx", "wajah.onnx")), f"{D}/data/models/"], check=True, stdout=subprocess.DEVNULL)
subprocess.run([*ADB, "shell", "chmod", "755", f"{D}/lib/libffmpeg.so", f"{D}/lib/libffprobe.so", f"{D}/lib/libwhisper_cli.so"], check=True)

if UCAPAN.exists():
    subprocess.run([*ADB, "shell", "mkdir", "-p", f"{D}/tes/media"], check=True)
    subprocess.run([*ADB, "push", str(UCAPAN), f"{D}/tes/media/"], check=True, stdout=subprocess.DEVNULL)


def satu(n):
    subprocess.run([*ADB, "push", bin[n], f"{D}/{n}"], check=True, stdout=subprocess.DEVNULL)
    e = f"cd {D} && chmod 755 {n} && CUTKU_TES={D}/tes CUTKU_DATA={D}/data CUTKU_FFMPEG={D}/lib RUST_BACKTRACE=0 timeout -s KILL {BATAS} ./{n} --test-threads=2 --skip teks_menjadi_suara 2>&1"
    x = subprocess.run([*ADB, "shell", e], capture_output=True, text=True, errors="replace")
    return n, x.returncode, x.stdout + x.stderr


gagal = 0
with ThreadPoolExecutor(2) as p:
    for n, kode, out in p.map(satu, tes):
        gagal |= kode
        baris = [l for l in out.splitlines() if l.startswith(("test ", "thread ", "assert", "  left", " right")) or "panicked" in l or "Error" in l]
        print(f"== {n}: {'LOLOS' if kode == 0 else 'GAGAL'}", *(baris if kode else baris[-1:]), sep="\n", flush=True)
sys.exit(bool(gagal))
