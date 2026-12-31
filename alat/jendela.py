"""Membuka jendela CutKu sebentar, memastikan ia hidup dan merespons, lalu menutupnya dengan wajar.
Pemakaian: python alat/jendela.py CUTKU.exe FOLDER_DATA_UJI [VIDEO]"""
import ctypes, os, subprocess, sys, time
from ctypes import wintypes

u = ctypes.windll.user32
env = {**os.environ, "CUTKU_DATA": os.path.abspath(sys.argv[2])}
p = subprocess.Popen([os.path.abspath(sys.argv[1]), *map(os.path.abspath, sys.argv[3:4])], env=env)


def window():
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def cb(h, _):
        pid = wintypes.DWORD()
        u.GetWindowThreadProcessId(h, ctypes.byref(pid))
        if pid.value == p.pid and u.IsWindowVisible(h):
            t = ctypes.create_unicode_buffer(200)
            u.GetWindowTextW(h, t, 200)
            if t.value == "CutKu":
                found.append((h, t.value))
        return True

    u.EnumWindows(cb, 0)
    return found


t0 = time.time()
while not window() and time.time() - t0 < 20 and p.poll() is None:
    time.sleep(0.05)
w = window()
print(f"jendela {[x[1] for x in w]} muncul setelah {time.time() - t0:.1f} dtk")
time.sleep(5)
ok = bool(w) and p.poll() is None and not u.IsHungAppWindow(w[0][0])
print("merespons:", ok)
for h, _ in w:
    u.PostMessageW(h, 0x10, 0, 0)
try:
    print("ditutup, kode", p.wait(10))
except subprocess.TimeoutExpired:
    p.kill()
    ok = False
    print("tidak mau menutup")
sys.exit(not ok)
