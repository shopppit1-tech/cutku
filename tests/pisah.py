"""Menjalankan tiap tes dari satu file tes di proses sendiri, beberapa sekaligus.
Pemakaian: python tests/pisah.py ui [jumlah_paralel] [--release]"""
import json, re, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

root = Path(__file__).resolve().parent.parent
name = sys.argv[1]
par = int(sys.argv[2]) if len(sys.argv) > 2 and sys.argv[2].isdigit() else 3
extra = [a for a in sys.argv[2:] if a.startswith("--")]
b = subprocess.run(["cargo", "test", "--test", name, "--no-run", "--message-format=json", *extra], cwd=root, capture_output=True, text=True, encoding="utf8")
exe = None
for line in b.stdout.splitlines():
    if line.startswith("{"):
        j = json.loads(line)
        if j.get("reason") == "compiler-artifact" and j.get("executable") and j["target"]["name"] == name:
            exe = j["executable"]
        if j.get("reason") == "compiler-message" and j["message"]["level"] == "error":
            print(j["message"]["rendered"])
if not exe:
    print(b.stderr[-2000:])
    sys.exit(1)
tests = re.findall(r"^(\S+): test$", subprocess.run([exe, "--list"], cwd=root, capture_output=True, text=True).stdout, re.M)
skip = re.findall(r"^(\S+): test$", subprocess.run([exe, "--list", "--ignored"], cwd=root, capture_output=True, text=True).stdout, re.M)
tests = [t for t in tests if t not in skip]


def run(t):
    r = subprocess.run([exe, "--exact", t, "--nocapture"], cwd=root, capture_output=True, text=True, encoding="utf8", errors="replace")
    return t, r.returncode, r.stdout + r.stderr


bad = 0
with ThreadPoolExecutor(par) as pool:
    for t, code, out in pool.map(run, tests):
        (root / "target" / f"log-{name}-{t}.txt").write_text(out, encoding="utf8")
        print(("LOLOS " if code == 0 else f"GAGAL ({code & 0xFFFFFFFF:#x}) ") + t)
        if code:
            bad = 1
            at = out.find("panicked at")
            print(out[at : at + 700] if at >= 0 else out[-700:])
        else:
            for line in out.splitlines():
                if line.startswith("  ") and len(line) < 200:
                    print(line)
sys.exit(bad)
