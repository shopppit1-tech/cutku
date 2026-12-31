"""Mengukur kecepatan ekspor versi rilis. Pemakaian: python alat/ukur.py PROYEK.json VIDEO.mp4 [opsi ekspor...]"""
import copy, json, subprocess, sys, time
from pathlib import Path

root = Path(__file__).resolve().parent.parent
exe = root / "target/release/cutku.exe"
p = json.loads(Path(sys.argv[1]).read_text(encoding="utf8"))
info = json.loads(subprocess.run([exe, "info", sys.argv[2]], capture_output=True, check=True).stdout)
m = p["media"][0]
m.update({k: v for k, v in info.items() if k != "id"})
c = p["tracks"][1]["clips"][0]
c["src_out"] = m["duration"]
p["fps"] = 60
out = root / "target/tmp/ukur"
out.mkdir(parents=True, exist_ok=True)
rich = copy.deepcopy(p)
k = rich["tracks"][1]["clips"][0]
k["color"].update(contrast=0.2, saturation=0.2, sharpen=0.3)
for name, q in [("polos", p), ("warna", rich)]:
    f = out / f"{name}.json"
    f.write_text(json.dumps(q), encoding="utf8")
    t = time.time()
    r = subprocess.run([exe, "ekspor", f, out / f"{name}.mp4", *sys.argv[3:]], capture_output=True, text=True, encoding="utf8")
    d = time.time() - t
    print(f"{name}: {d:.1f} dtk untuk {m['duration'] / 240000:.1f} dtk video = {m['duration'] / 240000 / d:.2f}x | {r.stdout.strip()[-120:]} {'' if r.returncode == 0 else r.stderr[-300:]}")
