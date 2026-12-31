"""Memindai file yang akan ikut ke GitHub: kunci, sandi, data pribadi, jalur komputer, dan file besar.
Berjalan di komputer ini saja, tidak menghubungi internet, tidak membuat repo, dan tidak pernah menampilkan isi rahasianya.
Pemakaian: python alat/pindai.py [kata pribadi lain yang tidak boleh ikut, mis. email atau nama akun]
Selesai dengan kode 1 bila ada temuan."""
import getpass, re, sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
sys.stdout.reconfigure(encoding="utf8", errors="replace")

POLA = {
    "kunci privat": rb"-----BEGIN [A-Z ]*PRIVATE KEY-----",
    "token GitHub": rb"\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{50,})",
    "kunci API Anthropic/OpenAI/OpenRouter": rb"\bsk-(?:ant-|or-|proj-)?[A-Za-z0-9_-]{24,}",
    "kunci API Google": rb"\bAIza[A-Za-z0-9_-]{35}",
    "rahasia client Google": rb"\bGOCSPX-[A-Za-z0-9_-]{20,}",
    "client ID Google": rb"\b\d{8,}-[a-z0-9]{20,}\.apps\.googleusercontent\.com",
    "kunci AWS": rb"\bAKIA[A-Z0-9]{16}\b",
    "token Slack": rb"\bxox[abprs]-[A-Za-z0-9-]{10,}",
    "token masuk (JWT)": rb"\beyJ[A-Za-z0-9_-]{15,}\.eyJ[A-Za-z0-9_-]{15,}\.",
    "sandi di dalam alamat": rb"https?://[^\s/:@\"'{}<>]+:[^\s/:@\"'{}<>]+@",
    "alamat email": rb"\b[A-Za-z0-9._%+-]+@(?:gmail|yahoo|outlook|hotmail|icloud)\.[a-z.]{2,}",
    "jalur folder pribadi": rb"[A-Za-z]:[\\/]+Users[\\/]+[A-Za-z0-9._-]{3,}",
}
NAMA = re.compile(r"(^|/)(\.env(\..*)?|id_(rsa|ed25519)|credentials.*\.json|client_secret.*\.json|.*\.(p12|pfx|jks|keystore|pem|key|sqlite|db|sql|log|jsonl))$", re.I)


def ikut():
    """File yang tidak dikecualikan .gitignore (folder di akar proyek dan __pycache__)."""
    abai = {b.strip().strip("/") for b in (root / ".gitignore").read_text(encoding="utf8").splitlines() if b.strip() and not b.startswith("#")}
    v = []
    for p in root.iterdir():
        if p.name in abai or p.name == ".git":
            continue
        v += [p] if p.is_file() else [q for q in p.rglob("*") if q.is_file() and not abai & set(q.relative_to(root).parts[1:-1])]
    return sorted(v), abai


def temukan(f, b):
    """Temuan di satu file: jenis file yang biasanya rahasia, dan pola kunci di dalamnya."""
    v = [f"{f}: jenis file yang biasanya rahasia atau data"] if NAMA.search(f) else []
    return v + [f"{f}:{b.count(b'\n', 0, m.start()) + 1}: {n}" for n, pola in POLA.items() for m in re.finditer(pola, b)]


def utama():
    v, abai = ikut()
    temuan = [f"folder {n}/ tidak dikecualikan di .gitignore" for n in ("rahasia", "target", "dist", "vendor") if n not in abai]
    # Isi folder rahasia dicocokkan per potongan. Bagian publik kunci rilis memang ikut, jadi dilewati.
    publik = (root / "assets/kunci-rilis.pub").read_bytes()
    rahasia = []
    for q in (root / "rahasia").glob("*"):
        if q.name != ".gitignore" and q.is_file():
            b = q.read_bytes()
            rahasia += [b] if q.suffix == ".p12" else [t for t in re.split(rb"[^A-Za-z0-9+/=_-]+", b) if len(t) > 20 and t not in publik]
    pribadi = [k.encode() for k in [getpass.getuser(), *sys.argv[1:]] if len(k) > 3]
    for p in v:
        f, b = p.relative_to(root).as_posix(), p.read_bytes()
        temuan += temukan(f, b)
        if len(b) > 50 << 20:
            temuan.append(f"{f}: {len(b) / 1e6:.0f} MB, terlalu besar")
        if any(k in b for k in rahasia):
            temuan.append(f"{f}: berisi file dari folder rahasia/")
        if any(k.lower() in b.lower() for k in pribadi):
            temuan.append(f"{f}: menyebut nama akun atau kata pribadi")
    besar = sorted(v, key=lambda p: -p.stat().st_size)[:5]
    print(f"{len(v)} file, {sum(p.stat().st_size for p in v) / 1e6:.1f} MB. Terbesar: " + ", ".join(f"{p.relative_to(root).as_posix()} {p.stat().st_size / 1e6:.1f} MB" for p in besar))
    print("\n".join(f"PERIKSA  {t}" for t in temuan) if temuan else "Bersih: tidak ada temuan.")
    sys.exit(bool(temuan))


if __name__ == "__main__":
    utama()
