"""Membuat LISENSI.md (daftar semua komponen) dan vendor/LISENSI-LENGKAP.txt (teks lisensinya).
Pemakaian: python alat/lisensi.py"""
import json, subprocess
from pathlib import Path

root = Path(__file__).resolve().parent.parent
semua = {}
# Hanya pustaka yang ikut ke program Windows dan Android: lewati alat tes dan alat build.
for target in ("x86_64-pc-windows-msvc", "aarch64-linux-android"):
    meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", target], cwd=root, capture_output=True, check=True).stdout)
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), [meta["resolve"]["root"]]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    semua |= {p["id"]: p for p in meta["packages"] if p["id"] in seen and p["name"] != "cutku"}
pk = sorted(semua.values(), key=lambda p: (p["name"], p["version"]))
hp = json.loads((root / "vendor/android/paket.json").read_text(encoding="utf8"))["aarch64"]
out = ["CutKu memakai komponen berikut. Teks lisensi lengkapnya ada di berkas LISENSI-LENGKAP.txt di folder program.", ""]
out += ["PROGRAM DAN MODEL TERPISAH", ""]
out += [
    "Windows: FFmpeg n8.1.4 (aa9f7a5289), build GPL dari BtbN/FFmpeg-Builds - GPL-3.0-or-later",
    "  Dijalankan sebagai program terpisah, tidak digabung ke dalam CutKu. Memuat x264 (GPL-2.0-or-later), x265 (GPL-2.0-or-later), dan pustaka lain yang tercantum di keluaran 'ffmpeg -version'.",
    "  Kode sumber: https://github.com/FFmpeg/FFmpeg/tree/aa9f7a5289 dan resep build https://github.com/BtbN/FFmpeg-Builds",
    "  Siapa pun yang membagikan installer ini juga wajib menyediakan kode sumber FFmpeg versi tersebut.",
    f"Android: FFmpeg {hp['ffmpeg']['Version']} dan pustakanya, build GPL dari paket Termux - GPL-3.0-or-later",
    "  Dijalankan sebagai program terpisah. Nama pustakanya diganti supaya bisa dimuat dari dalam APK; selain itu tidak diubah.",
    "  Kode sumber: alamat tiap paket di bawah, dan resep build https://github.com/termux/termux-packages",
    "  Siapa pun yang membagikan APK ini juga wajib menyediakan kode sumber versi tersebut.",
    *[f"  - {n} {v['Version']} - {v['Homepage']}" for n, v in sorted(hp.items())],
    "whisper.cpp b5907 untuk Windows dan v1.9.6 untuk Android (whisper-cli, ggml) - MIT - https://github.com/ggml-org/whisper.cpp",
    "Pustaka Visual C++ (Microsoft), dipakai whisper.cpp di Windows - boleh dibagikan sesuai lisensi Visual Studio - https://learn.microsoft.com/cpp/windows/redistributing-visual-cpp-files",
    "Model suara Whisper (OpenAI), format ggml - MIT - https://huggingface.co/ggerganov/whisper.cpp",
    "  Diunduh hanya bila subtitle otomatis dipakai.",
    "MODNet, pemisah latar potret - Apache-2.0 - https://github.com/ZHKKKe/MODNet",
    "YuNet, pencari wajah - MIT - https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet",
    "MediaPipe Face Landmark dan bentuk wajah bakunya, dari Google - Apache-2.0 - https://github.com/google-ai-edge/mediapipe",
    "",
    "HURUF DAN IKON", "",
    "Phosphor Icons - MIT - https://phosphoricons.com",
    "Hack - MIT dan Bitstream Vera; Ubuntu Light - Ubuntu Font Licence 1.0 (bawaan egui)",
    "Noto Color Emoji - SIL Open Font License 1.1 - https://github.com/googlefonts/noto-emoji (hanya versi Android)",
    "Segoe UI, Roboto, dan huruf bawaan Windows atau Android lain dipakai dari sistem dan tidak ikut dibagikan.",
    "",
    f"PUSTAKA RUST ({len(pk)})", "",
]
full = []
names = ("license", "licence", "copying", "copyright", "notice", "unlicense", "ofl")
missing = []
for p in pk:
    lic = p["license"] or "lihat " + str(p["license_file"])
    out.append(f"{p['name']} {p['version']} - {lic}")
    d = Path(p["manifest_path"]).parent
    fs = [f for f in sorted(d.rglob("*")) if f.is_file() and f.name.lower().startswith(names) and f.suffix.lower() in ("", ".txt", ".md", ".mit", ".apache") and f.stat().st_size < 200_000 and len(f.relative_to(d).parts) <= 3]
    full.append(f"{'=' * 78}\n{p['name']} {p['version']} - {lic}\n{p['repository'] or ''}\n")
    if not fs:
        missing.append(p["name"])
        full.append("(paket ini tidak menyertakan berkas lisensi; lihat pengenal lisensi di atas)\n")
    for f in fs:
        full.append(f"--- {f.relative_to(d).as_posix()}\n{f.read_text(encoding='utf8', errors='replace').strip()}\n")
if any("MPL" in (p["license"] or "") for p in pk):
    out += ["", "Sebagian pustaka memakai MPL-2.0; kode sumbernya tersedia tanpa perubahan di crates.io."]
(root / "LISENSI.md").write_text("\n".join(out) + "\n", encoding="utf8")
# Teks lisensi yang sama persis cukup sekali.
uniq, text = {}, []
for part in full:
    if part.startswith("--- "):
        head, body = part.split("\n", 1)
        if body in uniq:
            part = f"{head}\n(sama dengan {uniq[body]})\n"
        else:
            uniq[body] = text and last or ""
    elif part.startswith("="):
        last = part.split("\n")[1]
    text.append(part)
vend = "".join(f"{'=' * 78}\n{n}\n\n{(root / f).read_text(encoding='utf8', errors='replace').strip()}\n\n" for n, f in [("FFmpeg", "vendor/ffmpeg/LICENSE.txt"), ("whisper.cpp", "vendor/whisper/LICENSE.txt"), ("YuNet", "vendor/models/yunet-LICENSE.txt"), *[(f"{f.stem} (Android)", f"vendor/android/lisensi/{f.name}") for f in sorted((root / "vendor/android/lisensi").glob("*.txt"))]])
(root / "vendor" / "LISENSI-LENGKAP.txt").write_text((root / "LISENSI.md").read_text(encoding="utf8") + "\n" + vend + "\n".join(text), encoding="utf8")
print(len(pk), "pustaka;", len(missing), "tanpa berkas lisensi:", ", ".join(missing))
print([f"{p['name']} {p['license']}" for p in pk if "MPL" in (p["license"] or "") or "GPL" in (p["license"] or "")])
