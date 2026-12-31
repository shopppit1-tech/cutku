//! Log crash di perangkat ini: `log/crash.log` di folder data CutKu. Tidak pernah dikirim ke mana pun,
//! dan tidak memuat isi proyek, nama file pengguna, maupun API key.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// Lebih besar dari ini, log lama disisihkan dan yang baru dimulai.
const MOST: u64 = 256 << 10;
static FILE: OnceLock<PathBuf> = OnceLock::new();

pub fn berkas(data: &Path) -> PathBuf {
    data.join("log").join("crash.log")
}

/// Mulai mencatat. Sebelum dipanggil, `catat` tidak menulis apa pun.
pub fn pasang(data: &Path) {
    if FILE.set(berkas(data)).is_err() {
        return;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        let at = i.location().map_or("tempat tidak dikenal".into(), |l| l.to_string());
        let text = i.payload().downcast_ref::<&'static str>().copied().unwrap_or_else(|| aman(i.payload().downcast_ref::<String>().map_or("", |s| s)));
        catat(&format!("panik di utas {} pada {at}: {text}", std::thread::current().name().unwrap_or("tanpa nama")));
        before(i);
    }));
    #[cfg(windows)]
    asli::pasang();
}

/// Pesan panik yang dirakit saat berjalan bisa mengutip isi proyek, jadi hanya jenisnya yang dicatat.
/// Pesan tetap dari kode program tidak lewat sini, dan tempat paniknya selalu tercatat.
fn aman(text: &str) -> &'static str {
    ["index out of bounds", "called `Result::unwrap()` on an `Err` value", "byte index", "range end index", "range start index", "slice index starts at", "assertion `left == right` failed", "already borrowed", "already mutably borrowed"]
        .into_iter()
        .find(|k| text.starts_with(k))
        .unwrap_or("rincian tidak dicatat karena bisa memuat isi proyek")
}

/// Tambah satu catatan; `text` tidak boleh memuat isi proyek, nama file pengguna, atau API key. Kegagalan menulis diabaikan: pencatat tidak boleh membuat galat baru.
pub fn catat(text: &str) {
    let Some(f) = FILE.get() else { return };
    let _ = tulis(f, text);
}
fn tulis(f: &Path, text: &str) -> std::io::Result<()> {
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    if f.metadata().is_ok_and(|m| m.len() > MOST) {
        std::fs::rename(f, f.with_extension("lama.log"))?;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default();
    let line = format!("[{}] CutKu {} {}-{}: {}\n", waktu(now), env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH, samarkan(text, &home));
    std::fs::OpenOptions::new().create(true).append(true).open(f)?.write_all(line.as_bytes())
}
/// Log bisa saja dibagikan saat meminta bantuan, jadi nama akun di lokasi file dibuang.
fn samarkan(text: &str, home: &str) -> String {
    if home.len() < 4 {
        return text.into();
    }
    [home.replace('\\', "\\\\"), home.into(), home.replace('\\', "/")].iter().fold(text.to_string(), |t, h| t.replace(h.as_str(), "~"))
}
fn waktu(s: u64) -> String {
    // Hitungan hari sejak 0000-03-01, supaya hari kabisat jatuh di akhir tahun.
    let z = s / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as u64;
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", s / 3600 % 24, s / 60 % 60, s % 60)
}

/// Penjelasan bila program pendamping (FFmpeg, whisper) dihentikan Windows, bukan selesai dengan galat biasa.
pub fn mati(code: Option<i32>) -> Option<String> {
    let code = code? as u32;
    if !cfg!(windows) || code < 0xC000_0000 {
        return None;
    }
    let text = match code {
        0xC000_0135 => "File pendukung Windows tidak ditemukan (biasanya VCRUNTIME140.dll atau MSVCP140.dll). Pasang ulang CutKu dengan installer terbaru.".into(),
        0xC000_0139 | 0xC000_007B => format!("File pendukung Windows tidak cocok atau rusak (kode 0x{code:08X}). Pasang ulang CutKu dengan installer terbaru."),
        0xC000_001D => "Prosesor komputer ini tidak mendukung program pendamping CutKu (kode 0xC000001D).".into(),
        _ => format!("Program pendamping berhenti mendadak (kode 0x{code:08X})."),
    };
    catat(&format!("program pendamping: {text}"));
    Some(text)
}

/// Crash di luar Rust, misalnya di driver kartu grafis, tidak melewati panik; Windows yang mengabarkannya.
#[cfg(windows)]
mod asli {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

    /// Bagian awal EXCEPTION_RECORD; sisanya tidak dibaca.
    #[repr(C)]
    struct Record {
        code: u32,
        flags: u32,
        next: *const Record,
        address: *const c_void,
    }
    #[repr(C)]
    struct Pointers {
        record: *const Record,
        context: *const c_void,
    }
    type Filter = unsafe extern "system" fn(*const Pointers) -> i32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(f: Option<Filter>) -> *const c_void;
        fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
    }

    pub fn pasang() {
        unsafe { SetUnhandledExceptionFilter(Some(saring)) };
    }
    unsafe extern "system" fn saring(p: *const Pointers) -> i32 {
        static ONCE: AtomicBool = AtomicBool::new(false);
        if !ONCE.swap(true, SeqCst) && !p.is_null() {
            let r = unsafe { (*p).record };
            if !r.is_null() {
                let (code, at) = unsafe { ((*r).code, (*r).address) };
                super::catat(&format!("berhenti mendadak: kode 0x{code:08X} di {}", tempat(at)));
            }
        }
        // EXCEPTION_CONTINUE_SEARCH: Windows melanjutkan penanganannya sendiri.
        0
    }
    /// Nama file program atau DLL tempat crash, dan jaraknya dari awal file itu.
    fn tempat(at: *const c_void) -> String {
        let (mut module, mut name) = (std::ptr::null_mut(), [0u16; 512]);
        // FROM_ADDRESS | UNCHANGED_REFCOUNT
        if unsafe { GetModuleHandleExW(4 | 2, at, &mut module) } == 0 {
            return "alamat tidak dikenal".into();
        }
        let n = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        let path = String::from_utf16_lossy(&name[..n.min(name.len())]);
        format!("{}+0x{:X}", path.rsplit('\\').next().unwrap_or("?"), (at as usize).wrapping_sub(module as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn waktu_dan_nama_akun() {
        assert_eq!(waktu(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(waktu(1_709_208_000), "2024-02-29 12:00:00 UTC");
        assert_eq!(waktu(1_798_329_600), "2026-12-27 00:00:00 UTC");
        assert_eq!(samarkan(r#"C:\Akun\budi\a.mp4 "C:\\Akun\\budi\\b" C:/Akun/budi/c"#, r"C:\Akun\budi"), r#"~\a.mp4 "~\\b" ~/c"#);
        assert_eq!(samarkan("tetap", ""), "tetap");
    }
    #[test]
    fn isi_proyek_tidak_dicatat() {
        assert_eq!(aman("byte index 1 is not a char boundary; it is inside 'é' of `ucapan rahasia`"), "byte index");
        assert_eq!(aman("called `Result::unwrap()` on an `Err` value: \"kunci-123\""), "called `Result::unwrap()` on an `Err` value");
        assert!(!aman("ucapan rahasia").contains("ucapan"));
    }
    #[test]
    fn log_ditambah_dan_digilir() {
        let d = std::env::temp_dir().join(format!("cutku-log-{}", std::process::id()));
        let f = berkas(&d);
        tulis(&f, "satu").unwrap();
        tulis(&f, "dua").unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.lines().count() == 2 && t.contains("satu") && t.contains("dua"), "{t}");
        std::fs::write(&f, vec![b'x'; MOST as usize + 1]).unwrap();
        tulis(&f, "tiga").unwrap();
        assert!(std::fs::read_to_string(&f).unwrap().contains("tiga") && f.with_extension("lama.log").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    #[cfg(windows)]
    fn kode_windows_dijelaskan() {
        assert!(mati(Some(0xC000_0135u32 as i32)).unwrap().contains("VCRUNTIME140.dll"));
        assert!(mati(Some(0xC000_0005u32 as i32)).unwrap().contains("0xC0000005"));
        assert_eq!((mati(Some(1)), mati(Some(0)), mati(None)), (None, None, None));
    }
}
