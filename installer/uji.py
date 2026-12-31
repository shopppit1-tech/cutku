"""Memasang CutKu untuk akun ini, mencobanya, lalu meng-uninstall lagi.
Pemakaian: python installer/uji.py dist/CutKu-Setup-0.3.0.exe PROYEK_UJI.json [INSTALLER_VERSI_BARU.exe]
Dengan installer versi baru, pembaruan otomatis ikut diuji dari unduhan sampai CutKu terbuka lagi.
  python installer/uji.py --terpasang INSTALLER_VERSI_BARU.exe
menguji pembaruan pada CutKu yang sudah terpasang, tanpa memasang ulang atau menghapus apa pun.
Berhenti tanpa mengubah apa pun bila CutKu sudah terpasang."""
import ctypes, json, os, re, subprocess, sys, time, winreg
from ctypes import wintypes
from pathlib import Path

root = Path(__file__).resolve().parent.parent
KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\CutKu"
inst = Path(os.environ["LOCALAPPDATA"]) / "Programs/CutKu"
menu = Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs/CutKu.lnk"


u32 = ctypes.WinDLL("user32")
k32 = ctypes.WinDLL("kernel32")
k32.OpenProcess.restype = wintypes.HANDLE
k32.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
k32.CloseHandle.argtypes = [wintypes.HANDLE]


def jendela():
    """Jendela CutKu hasil pasang ini saja; CutKu lain di komputer tidak disentuh."""
    hasil = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _):
        judul = ctypes.create_unicode_buffer(100)
        u32.GetWindowTextW(h, judul, 100)
        if judul.value == "CutKu" and u32.IsWindowVisible(h):
            pid = wintypes.DWORD()
            u32.GetWindowThreadProcessId(h, ctypes.byref(pid))
            p = k32.OpenProcess(0x1000, False, pid.value)
            if p:
                nama, n = ctypes.create_unicode_buffer(600), wintypes.DWORD(600)
                if k32.QueryFullProcessImageNameW(p, 0, nama, ctypes.byref(n)) and Path(nama.value) == inst / "cutku.exe":
                    hasil.append((h, pid.value))
                k32.CloseHandle(p)
        return True

    u32.EnumWindows(cb, 0)
    return hasil


def tunggu(f, detik):
    t = time.time()
    while time.time() - t < detik:
        v = f()
        if v:
            return v
        time.sleep(0.2)
    return None


def klik(h, x, y):
    """Klik di titik jendela berukuran 1360x820, tanpa menggerakkan tetikus sungguhan."""
    r = wintypes.RECT()
    u32.GetClientRect(h, ctypes.byref(r))
    k = u32.GetDpiForWindow(h) / 96
    if x < 0:
        x, y = r.right / k / 2 + x, r.bottom / k / 2 + y
    else:
        x = r.right / k - x
    p = int(y * k) << 16 | int(x * k)
    for pesan, w in ((0x200, 0), (0x201, 1), (0x202, 0)):
        u32.PostMessageW(h, pesan, w, p)


def uji_pembaruan(baru, data, env):
    versi = re.search(r"(\d+\.\d+\.\d+)", baru.name)[1]
    catatan = baru.with_name("catatan.txt")
    catatan.write_text("- Uji satu\n- Uji dua", encoding="utf8")
    subprocess.run(["cargo", "run", "-q", "--example", "rilis", "--", "tanda", root / "rahasia/kunci-rilis.txt", versi, baru, catatan, baru.with_name("pembaruan.json")], cwd=root, check=True)
    data.mkdir(parents=True, exist_ok=True)
    (data / "settings.json").write_text(json.dumps({"update_url": str(baru.parent)}), encoding="utf8")
    ikon = Path(os.environ["USERPROFILE"]) / "Desktop/CutKu.lnk"
    ada = ikon.exists()
    p = subprocess.Popen([inst / "cutku.exe"], env=env)
    unduhan = data / "cache/pembaruan" / baru.name
    print("diunduh sendiri:", bool(tunggu(unduhan.exists, 30)))
    lama = tunggu(jendela, 20)
    time.sleep(2)
    # "Versi X siap" di beranda (jarak dari tepi kanan), lalu "Pasang dan buka ulang" di tengah layar.
    klik(lama[0][0], 243, 29)
    time.sleep(1.5)
    klik(lama[0][0], -140, 57)
    try:
        print("CutKu menutup sendiri, kode", p.wait(20))
    except subprocess.TimeoutExpired:
        u32.PostMessageW(lama[0][0], 0x10, 0, 0)
        print("tombol pasang tidak bekerja")
        return False
    t = time.time()
    lagi = tunggu(lambda: [x for x in jendela() if x[1] != p.pid], 120)
    print(f"terbuka lagi: {bool(lagi)} setelah {time.time() - t:.0f} dtk, terdaftar {reg()['DisplayVersion']}, ikon desktop: {ada} -> {ikon.exists()}")
    time.sleep(3)
    for h, _ in jendela():
        u32.PostMessageW(h, 0x10, 0, 0)
    tutup = tunggu(lambda: not jendela(), 15)
    time.sleep(1)
    return bool(lagi and tutup) and reg()["DisplayVersion"] == versi and ikon.exists() == ada


def reg():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as k:
            return {winreg.EnumValue(k, i)[0]: winreg.EnumValue(k, i)[1] for i in range(winreg.QueryInfoKey(k)[1])}
    except FileNotFoundError:
        return None


if sys.argv[1] == "--terpasang":
    d = root / "target/tmp/terpasang-perbarui"
    ok = uji_pembaruan(Path(sys.argv[2]).resolve(), d, {**os.environ, "CUTKU_DATA": str(d)})
    print("LOLOS" if ok else "GAGAL")
    sys.exit(not ok)
if inst.exists() or reg():
    sys.exit("CutKu sudah terpasang di komputer ini; uji dibatalkan.")
t = time.time()
print("pasang: kode", subprocess.run([Path(sys.argv[1]).resolve(), "/S"]).returncode, f"{time.time() - t:.0f} dtk")
r = reg()
print("terdaftar:", r and (r["DisplayName"], r["DisplayVersion"], f"{r['EstimatedSize'] // 1024} MB"))
print("file:", len([f for f in inst.rglob("*") if f.is_file()]), "| menu Start:", menu.exists())
exe = inst / "cutku.exe"
data = root / "target/tmp/terpasang"
env = {**os.environ, "CUTKU_DATA": str(data)}
print("versi:", subprocess.run([exe, "--version"], capture_output=True, text=True).stdout.strip())
hasil = root / "target/tmp/terpasang-hasil.mp4"
e = subprocess.run([exe, "ekspor", Path(sys.argv[2]).resolve(), hasil, "--ukuran", "720"], capture_output=True, text=True, encoding="utf8", env=env)
print("ekspor dari hasil pasang: kode", e.returncode, e.stderr[-200:] if e.returncode else f"{hasil.stat().st_size // 1024} KB")
w = subprocess.run([sys.executable, root / "alat/jendela.py", exe, data], capture_output=True, text=True, env=env)
print("jendela:", w.stdout.strip().replace("\n", "; "))
perbarui = uji_pembaruan(Path(sys.argv[3]).resolve(), root / "target/tmp/terpasang-perbarui", {**os.environ, "CUTKU_DATA": str(root / "target/tmp/terpasang-perbarui")}) if len(sys.argv) > 3 else True
# _?= membuat uninstaller berjalan di tempat sehingga bisa ditunggu; karena itu ia tidak bisa menghapus dirinya sendiri.
u = subprocess.run(f'"{inst}\\uninstall.exe" /S _?={inst}').returncode
sisa = [str(f.relative_to(inst)) for f in inst.rglob("*")] if inst.exists() else []
print("uninstall: kode", u, "| sisa:", sisa, "| terdaftar:", reg() is not None, "| menu Start:", menu.exists())
if sisa == ["uninstall.exe"]:
    (inst / "uninstall.exe").unlink()
    inst.rmdir()
ok = perbarui and u == 0 and e.returncode == 0 and w.returncode == 0 and sisa in ([], ["uninstall.exe"]) and reg() is None and not menu.exists() and not inst.exists()
print("LOLOS" if ok else "GAGAL")
sys.exit(not ok)
