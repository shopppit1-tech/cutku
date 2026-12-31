"""Nomor versi dan alamat pembaruan untuk rilis dari GitHub.
python alat/versi.py nomor N            mencetak <mayor>.<minor>.N dari Cargo.toml
python alat/versi.py pasang VERSI URL   menulis versi ke Cargo.toml dan alamat ke assets/pembaruan.txt"""
import re, sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
toml = root / "Cargo.toml"
teks = toml.read_text(encoding="utf8")
pola = re.compile(r'^version = "(\d+)\.(\d+)\.(\d+)"', re.M)
match sys.argv[1:]:
    case ["nomor", n] if n.isdecimal():
        a, b, _ = pola.search(teks).groups()
        print(f"{a}.{b}.{n}")
    case ["pasang", v, url] if re.fullmatch(r"\d+\.\d+\.\d+", v) and url.startswith("https://"):
        toml.write_text(pola.sub(f'version = "{v}"', teks, count=1), encoding="utf8", newline="\n")
        kunci = root / "Cargo.lock"
        t, n = re.subn(r'(name = "cutku"\nversion = ")[^"]+', rf"\g<1>{v}", kunci.read_text(encoding="utf8"))
        assert n == 1, "Cargo.lock tidak dikenal"
        kunci.write_text(t, encoding="utf8", newline="\n")
        (root / "assets/pembaruan.txt").write_text(url + "\n", encoding="utf8", newline="\n")
    case _:
        sys.exit(__doc__)
