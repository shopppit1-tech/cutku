"""Batas kecepatan dekode dan enkode FFmpeg untuk satu video 4K. Pemakaian: python alat/batas.py VIDEO JUMLAH_FRAME"""
import subprocess, sys, time
from pathlib import Path
F = str(Path(__file__).resolve().parent.parent / "vendor/ffmpeg/ffmpeg.exe")
V, N = str(Path(sys.argv[1]).resolve()), int(sys.argv[2])
raw = ["-f", "rawvideo", "-pix_fmt", "nv12", "-"]
for name, a in [("dekode cpu", ["-i", V, "-f", "null", "-"]), ("dekode cpu + pipa", ["-i", V, *raw]), ("dekode d3d11 + pipa", ["-hwaccel", "d3d11va", "-i", V, *raw]), ("dekode cuda + pipa", ["-hwaccel", "cuda", "-i", V, *raw]), ("enkode nvenc", ["-f", "lavfi", "-i", "color=s=3840x2160:r=60:d=5", "-pix_fmt", "nv12", "-c:v", "h264_nvenc", "-preset", "p4", "-b:v", "60M", "-f", "null", "-"])]:
    t = time.time()
    p = subprocess.Popen([F, "-v", "error", *a], stdout=subprocess.PIPE, bufsize=0)
    while p.stdout.read(4 << 20):
        pass
    print(f"{name}: {N / (time.time() - t):.0f} fps (kode {p.wait()})")
