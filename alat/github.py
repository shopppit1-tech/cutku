"""Mengirim CutKu ke GitHub. Dijalankan pemiliknya lewat "Kirim ke GitHub.cmd".
Pertama kali: masuk ke GitHub, membuat proyek publik, memasang kunci rilis, dan mengunggah bahan besar.
Selanjutnya: menyimpan perubahan dan mengirimnya. GitHub lalu membuat dan menerbitkan versi barunya.
--periksa: hanya menampilkan file yang akan dikirim, tanpa menghubungi GitHub."""
import base64, hashlib, io, json, re, shutil, subprocess, sys, urllib.request, zipfile
from pathlib import Path

import bahan, pindai

root = Path(__file__).resolve().parent.parent
rahasia = root / "rahasia"
# Satu-satunya akun GitHub yang boleh menerima CutKu.
PEMILIK = "Fattah22"
GH_VERSI, GH_SIDIK = "2.108.0", "fbf16c540c4c167fd0b55da15e52cd62ee47a36bdb54e3092583699eff301ef7"
sys.stdout.reconfigure(encoding="utf8", errors="replace", line_buffering=True)


def berhenti(t):
    sys.exit(f"\n{t}")


def jalan(*c, masuk=None, boleh_gagal=False, tampil=False):
    r = subprocess.run([str(x) for x in c], cwd=root, input=masuk, stdout=None if tampil else subprocess.PIPE, stderr=None if tampil else subprocess.PIPE)
    if r.returncode and not boleh_gagal:
        berhenti(f"Gagal: {Path(str(c[0])).stem} {c[1]}\n{(r.stderr or b'').decode('utf8', 'replace').strip()}")
    return r.returncode == 0, (r.stdout or b"").decode("utf8", "replace").strip()


def tanya(t, bawaan=""):
    try:
        return input(t).strip() or bawaan
    except EOFError:
        return bawaan


def cari_gh():
    """GitHub CLI yang terpasang, atau versi portabel resminya di folder target."""
    if p := shutil.which("gh"):
        return p
    p = root / "target/alat-github/gh.exe"
    if not p.exists():
        print("Mengunduh GitHub CLI…")
        b = urllib.request.urlopen(f"https://github.com/cli/cli/releases/download/v{GH_VERSI}/gh_{GH_VERSI}_windows_amd64.zip", timeout=300).read()
        if hashlib.sha256(b).hexdigest() != GH_SIDIK:
            berhenti("Unduhan GitHub CLI tidak cocok dengan sidik resminya, jadi tidak dipakai.")
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(zipfile.ZipFile(io.BytesIO(b)).read("bin/gh.exe"))
    return str(p)


def siapkan_git():
    if not shutil.which("git"):
        berhenti("Git belum terpasang. Unduh dari https://git-scm.com lalu coba lagi.")
    if not (root / ".git").exists():
        jalan("git", "init", "-b", "main")


def google():
    """Isi assets/google.txt dan versi kosongnya. Yang terisi dikirim sebagai kunci, bukan ke kode publik."""
    t = (root / "assets/google.txt").read_text(encoding="utf8").strip()
    kosong = re.sub(r"(?m)^(\w+)=.*$", r"\1=", t)
    return (t if t != kosong else ""), kosong + "\n"


def periksa_isi():
    """File yang akan dikirim. Kunci rahasia dan file raksasa menghentikan semuanya."""
    _, t = jalan("git", "-c", "core.quotepath=off", "ls-files", "-z", "--cached", "--others", "--exclude-standard")
    v = sorted({f for f in t.split("\0") if f and (root / f).is_file()})
    kunci = [(rahasia / n).read_bytes().strip() for n in ("kunci-rilis.txt", "android-sandi.txt")] + [(rahasia / "android.p12").read_bytes()]
    temuan = []
    for f in v:
        b = (root / f).read_bytes()
        # Pengenal Google dikosongkan dulu oleh kirim(), jadi isinya di sini tidak ikut terkirim.
        if f != "assets/google.txt":
            temuan += pindai.temukan(f, b)
        if f.startswith("rahasia/") or f.endswith((".p12", ".jks", ".pem")) or any(k in b for k in kunci):
            berhenti(f"Dibatalkan: {f} berisi kunci rahasia.")
        if len(b) > 50 << 20:
            berhenti(f"Dibatalkan: {f} terlalu besar untuk GitHub.")
    if temuan:
        berhenti("Dibatalkan, tidak ada yang dikirim. File ini tampaknya berisi rahasia atau data pribadi:\n" + "\n".join(temuan))
    return v


def utama():
    ada = [n for n in ("kunci-rilis.txt", "android.p12", "android-sandi.txt") if (rahasia / n).exists()]
    if len(ada) < 3:
        berhenti("Folder rahasia tidak lengkap. Tanpa kunci rilis, CutKu yang sudah terpasang menolak pembaruan.")
    siapkan_git()
    if "--periksa" in sys.argv:
        v = periksa_isi()
        print("\n".join(v))
        print(f"{len(v)} file, {sum((root / f).stat().st_size for f in v) / 1e6:.1f} MB")
        return
    gh = cari_gh()
    if not jalan(gh, "auth", "status", "-h", "github.com", boleh_gagal=True)[0]:
        print("Masuk ke GitHub lewat browser. Ikuti petunjuk di bawah ini.")
        jalan(gh, "auth", "login", "-h", "github.com", "-p", "https", "-w", "-s", "workflow", tampil=True)
    aku = json.loads(jalan(gh, "api", "user")[1])
    print(f"Akun GitHub yang masuk: {aku['login']}")
    if aku["login"].lower() != PEMILIK.lower():
        berhenti(f"Dibatalkan: CutKu hanya boleh dikirim ke akun {PEMILIK}. Tidak ada yang dikirim.\nKeluar dulu dengan perintah ini, lalu jalankan lagi dan masuk sebagai {PEMILIK}:\n\"{gh}\" auth logout -h github.com -u {aku['login']}")
    # Email pribadi tidak ikut tampil di riwayat proyek publik.
    jalan("git", "config", "user.name", aku["login"])
    jalan("git", "config", "user.email", f"{aku['id']}+{aku['login']}@users.noreply.github.com")

    ok, url = jalan("git", "config", "--get", "remote.origin.url", boleh_gagal=True)
    if not ok:
        nama = tanya("Nama proyek di GitHub [cutku]: ", "cutku")
        if not re.fullmatch(r"[A-Za-z0-9._-]{1,100}", nama):
            berhenti("Nama proyek hanya boleh berisi huruf, angka, titik, dan tanda hubung.")
        ada, info = jalan(gh, "repo", "view", f"{aku['login']}/{nama}", "--json", "isEmpty", boleh_gagal=True)
        if ada and not json.loads(info)["isEmpty"]:
            berhenti(f"Dibatalkan: github.com/{aku['login']}/{nama} sudah berisi. Pakai nama lain supaya isinya tidak tersentuh.")
        print(f"\nCutKu akan dikirim ke github.com/{aku['login']}/{nama} sebagai proyek PUBLIK: siapa pun bisa melihat kode CutKu\ndan mengunduh aplikasinya. Harus publik supaya CutKu milik pengguna bisa mengambil pembaruan.")
        if tanya("Ketik YA untuk melanjutkan: ").upper() != "YA":
            berhenti("Dibatalkan. Tidak ada yang dikirim.")
        if not ada:
            jalan(gh, "repo", "create", nama, "--public", "--description", "Editor video untuk Windows dan Android")
        url = f"https://github.com/{aku['login']}/{nama}.git"
        jalan("git", "remote", "add", "origin", url)
    m = re.fullmatch(r"(?:https://(?:[^/@]+@)?github\.com/|git@github\.com:)([^/]+/[^/]+?)(?:\.git)?/?", url)
    if not m:
        berhenti(f"Alamat {url} bukan proyek GitHub.")
    repo = m[1]
    if repo.split("/")[0].lower() != PEMILIK.lower():
        berhenti(f"Dibatalkan: tujuan {repo} bukan milik {PEMILIK}.")
    if json.loads(jalan(gh, "repo", "view", repo, "--json", "isPrivate")[1])["isPrivate"]:
        berhenti(f"Proyek {repo} tertutup. Jadikan publik di GitHub supaya pembaruan bisa diunduh pengguna.")

    # Kunci dikirim terenkripsi oleh GitHub CLI dan tidak bisa dibaca lagi dari situsnya.
    punya = {s["name"] for s in json.loads(jalan(gh, "secret", "list", "-R", repo, "--json", "name")[1])}
    isi = {
        "RILIS_KUNCI": (rahasia / "kunci-rilis.txt").read_bytes().strip(),
        "ANDROID_P12": base64.b64encode((rahasia / "android.p12").read_bytes()),
        "ANDROID_SANDI": (rahasia / "android-sandi.txt").read_bytes().strip(),
    }
    for n, v in isi.items():
        if n not in punya:
            print(f"Memasang {n}")
            jalan(gh, "secret", "set", n, "-R", repo, masuk=v)
    if google()[0]:
        jalan(gh, "secret", "set", "GOOGLE_TXT", "-R", repo, masuk=google()[0].encode())

    print("Memeriksa bahan…")
    d = bahan.tercatat()
    if not d or not jalan(gh, "release", "view", d["tag"], "-R", repo, boleh_gagal=True)[0]:
        paket, d = bahan.kemas()
        # Rilis pertama membutuhkan satu commit di GitHub.
        kirim(gh, repo, "Bahan CutKu [skip ci]")
        print(f"Mengunggah bahan ({paket.stat().st_size / 1e6:.0f} MB), hanya sekali…")
        jalan(gh, "release", "create", d["tag"], paket, "-R", repo, "--prerelease", "--latest=false", "--title", "Bahan pembuat CutKu", "--notes", "FFmpeg, whisper, dan model untuk membuat CutKu. Pengguna tidak perlu mengunduh ini.", tampil=True)
        jalan(gh, "workflow", "run", "rilis.yml", "-R", repo, "--ref", cabang())
    else:
        kirim(gh, repo, tanya("Apa yang berubah? [Perbarui CutKu]: ", "Perbarui CutKu"))
    print(f"\nTerkirim. GitHub sekarang membuat versi barunya; ikuti di https://github.com/{repo}/actions\nSetelah selesai, unduhannya ada di https://github.com/{repo}/releases/latest")


def cabang():
    return jalan("git", "branch", "--show-current")[1] or "main"


def kirim(gh, repo, pesan):
    alamat = root / "assets/pembaruan.txt"
    if alamat.read_text(encoding="utf8").strip() != f"https://github.com/{repo}":
        alamat.write_text(f"https://github.com/{repo}\n", encoding="utf8", newline="\n")
    periksa_isi()
    jalan("git", "add", "-A")
    if google()[0]:
        _, sha = jalan("git", "hash-object", "-w", "--stdin", masuk=google()[1].encode())
        jalan("git", "update-index", "--cacheinfo", f"100644,{sha},assets/google.txt")
    if not jalan("git", "diff", "--cached", "--quiet", boleh_gagal=True)[0]:
        jalan("git", "commit", "-q", "-m", pesan)
    gh_ = Path(gh).as_posix()
    print("Mengirim kode…")
    jalan("git", "-c", "credential.helper=", "-c", f"credential.helper=!'{gh_}' auth git-credential", "-c", "http.postBuffer=52428800", "push", "-u", "origin", cabang(), tampil=True)


if __name__ == "__main__":
    utama()
