"""Lokasi alat Android dan cara memanggil cargo untuk Android. Bawaannya di target/android;
CUTKU_SDK dan CUTKU_JDK menunjuk ke tempat lain (dipakai GitHub Actions).
Pemakaian langsung: python android/alat.py ABI ARGUMEN_CARGO..."""
import os, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DASAR = ROOT / "target/android"
SDK = Path(os.environ.get("CUTKU_SDK") or DASAR / "sdk")
API = 29  # Android 10
BANGUN = SDK / "build-tools/35.0.0"
JAR = SDK / "platforms/android-35/android.jar"
NDK = SDK / "ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin"
TRIPLE = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}


def jdk():
    j = os.environ.get("CUTKU_JDK")
    return Path(j) / "bin" if j else next((DASAR / "jdk").glob("jdk-*/bin"))


def lingkungan(abi, tambahan=()):
    t = TRIPLE[abi]
    k = t.replace("-", "_")
    clang = NDK / "clang"
    # Pustaka std Android memakai sysroot sendiri, jadi pemasangan Rust milik pengguna tidak disentuh.
    # Tanpa sysroot itu, dipakai pustaka dari `rustup target add`.
    sysroot = [f"--sysroot={DASAR / 'sysroot'}"] if (DASAR / "sysroot").exists() else []
    flags = [*sysroot, f"-Clinker={clang}", f"-Clink-arg=--target={t}{API}", "-Clink-arg=-Wl,-z,max-page-size=16384", *tambahan]
    return {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags), "JAVA_HOME": str(jdk().parent), "ANDROID_HOME": str(SDK),
            f"CC_{k}": str(clang), f"CXX_{k}": str(NDK / "clang++"), f"AR_{k}": str(NDK / "llvm-ar"),
            f"CFLAGS_{k}": f"--target={t}{API}", f"CXXFLAGS_{k}": f"--target={t}{API}"}


if __name__ == "__main__":
    abi, *a = sys.argv[1:]
    sys.exit(subprocess.run(["cargo", *a, "--target", TRIPLE[abi]], cwd=ROOT, env=lingkungan(abi)).returncode)
