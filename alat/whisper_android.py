"""Membuat whisper.cpp untuk Android dari kode sumber resminya (versi dikunci).
Pemakaian: python alat/whisper_android.py   Hasil: vendor/android/<abi>/lib*.so"""
import io, shutil, subprocess, sys, tarfile, urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "android"))
from alat import API, NDK, SDK

VERSI, COMMIT = "v1.9.6", "96ec4d9823e9d0211944172da35f9f29134af990"
kerja = ROOT / "target/android/whisper"
src = kerja / f"whisper.cpp-{COMMIT}"
if not src.exists():
    b = urllib.request.urlopen(f"https://github.com/ggml-org/whisper.cpp/archive/{COMMIT}.tar.gz", timeout=120).read()
    with tarfile.open(fileobj=io.BytesIO(b)) as t:
        t.extractall(kerja, filter="data")
cmake = next((SDK / "cmake").glob("*/bin/cmake.exe"))
ndk = NDK.parents[4]
for abi in ("arm64-v8a", "x86_64"):
    out = kerja / abi
    shutil.rmtree(out, ignore_errors=True)
    subprocess.run([cmake, "-S", src, "-B", out, "-G", "Ninja", f"-DCMAKE_MAKE_PROGRAM={cmake.parent / 'ninja.exe'}", f"-DCMAKE_TOOLCHAIN_FILE={ndk / 'build/cmake/android.toolchain.cmake'}",
                    f"-DANDROID_ABI={abi}", f"-DANDROID_PLATFORM=android-{API}", "-DANDROID_STL=c++_shared", "-DCMAKE_BUILD_TYPE=Release", "-DBUILD_SHARED_LIBS=ON",
                    # Beberapa varian prosesor; yang cocok dipilih saat berjalan.
                    "-DGGML_BACKEND_DL=ON", "-DGGML_CPU_ALL_VARIANTS=ON", "-DGGML_NATIVE=OFF", "-DGGML_OPENMP=OFF", "-DWHISPER_BUILD_TESTS=OFF", "-DWHISPER_BUILD_SERVER=OFF"], check=True, stdout=subprocess.DEVNULL)
    subprocess.run([cmake, "--build", out, "-j", "5"], check=True, stdout=subprocess.DEVNULL)
    tujuan = ROOT / "vendor/android" / abi
    for f in [out / "bin/whisper-cli", *(f for f in out.rglob("*.so") if "parakeet" not in f.name)]:
        t = tujuan / ("libwhisper_cli.so" if f.name == "whisper-cli" else f.name)
        shutil.copyfile(f, t)
        subprocess.run([NDK / "llvm-strip.exe", "--strip-unneeded", t], check=True)
        print(abi, t.name, t.stat().st_size)
shutil.copyfile(src / "LICENSE", ROOT / "vendor/android/lisensi/whisper.cpp.txt")
print("whisper.cpp", VERSI)
