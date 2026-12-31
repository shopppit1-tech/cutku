//! Contoh teks tambahan: tiap kelompok menggabungkan rancangan dengan warna yang sudah dipilih.
use super::cards::TextPreset;
use crate::commands::TextPatch;
use crate::model::*;

type Rgb = [u8; 3];
/// Nama, warna utama, dan warna pasangannya yang gelap.
const COLORS: [(&str, Rgb, Rgb); 8] = [
    ("kuning", [255, 214, 50], [44, 34, 4]),
    ("toska", [40, 210, 200], [4, 44, 46]),
    ("merah", [232, 48, 62], [60, 4, 12]),
    ("ungu", [130, 84, 240], [26, 10, 66]),
    ("biru", [44, 118, 240], [6, 24, 70]),
    ("jingga", [255, 140, 40], [66, 26, 2]),
    ("hijau", [52, 186, 96], [4, 48, 20]),
    ("putih", [255, 255, 255], [26, 28, 34]),
];
fn d() -> TextPatch {
    TextPatch::default()
}
fn light(c: Rgb) -> bool {
    c[0] as u32 * 3 + c[1] as u32 * 6 + c[2] as u32 > 1500
}
/// Warna huruf yang terbaca di atas warna ini.
fn ink(c: Rgb) -> Rgb {
    if light(c) { [22, 22, 26] } else { [255; 3] }
}
struct Maker(Vec<TextPreset>);
impl Maker {
    fn add(&mut self, name: String, group: &'static str, sample: &str, y: f32, style: TextPatch, anim: Option<(AnimKind, f32)>) {
        // Daftarnya dibuat sekali seumur program, jadi namanya boleh tinggal di memori.
        self.0.push(TextPreset { name: name.leak(), group, sample: String::from(sample).leak(), y, style, anim });
    }
}

pub(super) fn more() -> Vec<TextPreset> {
    let mut m = Maker(vec![]);
    let kotak = |c: Rgb, a: f32| TextPatch { background: Some(true), background_color: Some(c), background_opacity: Some(a), shadow: Some(false), ..d() };

    // Sepertiga bawah: nama dan jabatan.
    for (n, c, dark) in &COLORS[..7] {
        let two = "Nama Lengkap\nJabatan";
        let base = |s: TextPatch| TextPatch { size: Some(0.045), align: Some(0), ..s };
        m.add(format!("Nama blok {n}"), "Sepertiga bawah", two, 0.33, base(TextPatch { color: Some(ink(*c)), ..kotak(*c, 1.0) }), Some((AnimKind::SlideRight, 0.5)));
        m.add(format!("Nama kaca {n}"), "Sepertiga bawah", two, 0.33, base(TextPatch { color: Some(*c), ..kotak([12, 14, 20], 0.55) }), Some((AnimKind::Fade, 0.5)));
        m.add(format!("Nama tepi {n}"), "Sepertiga bawah", two, 0.33, base(TextPatch { outline: Some(0.12), outline_color: Some(if light(*c) { *dark } else { *c }), color: Some(if light(*c) { *c } else { [255; 3] }), ..d() }), Some((AnimKind::SlideUp, 0.4)));
        m.add(format!("Nama label {n}"), "Sepertiga bawah", "Nama Lengkap", 0.34, base(TextPatch { color: Some(ink(*c)), bubble: Some(Some(Bubble::Tag)), background_color: Some(*c), shadow: Some(false), ..d() }), Some((AnimKind::Wipe, 0.6)));
    }

    // Kinetik: kata bergerak satu per satu.
    for (i, w) in WordFx::ALL.iter().enumerate() {
        for (n, c, _) in &COLORS[..4] {
            let font = ["Segoe UI", "Arial Black", "Impact"][i % 3];
            let s = TextPatch { size: Some(if *w == WordFx::Single { 0.15 } else { 0.09 }), font: Some(font.into()), bold: Some(font == "Segoe UI"), highlight: Some(Some(*c)), word: Some(*w), outline: Some(if matches!(w, WordFx::Box | WordFx::Glow) { 0.0 } else { 0.08 }), shadow: Some(false), upper: Some(i % 2 == 0), ..d() };
            m.add(format!("Kinetik {} {n}", w.label().to_lowercase()), "Kinetik", "Kata demi kata", 0.0, s, if i % 3 == 2 { Some((AnimKind::Bounce, 0.4)) } else { None });
        }
    }

    // Balon bicara.
    for (i, b) in Bubble::ALL.iter().enumerate() {
        let say = ["Halo!", "Oke, siap", "Benarkah?", "Hmm...", "AWAS!", "Psst...", "Catatan", "Rp 25.000"][i];
        for k in [7, i % 3, 3 + i % 2, 5 + i % 2] {
            let (n, c, _) = COLORS[k];
            m.add(format!("Balon {} {n}", b.label().to_lowercase()), "Balon", say, -0.12, TextPatch { size: Some(0.075), color: Some(ink(c)), bubble: Some(Some(*b)), background_color: Some(c), shadow: Some(false), ..d() }, Some((AnimKind::ZoomIn, 0.3)));
        }
    }

    // Ajakan untuk media sosial.
    let social = ["Ikuti saya", "Suka dan bagikan", "Simpan dulu", "Geser ke atas", "Tautan di bio", "Komentar di bawah", "Bagian 1", "Bagian 2", "Tonton sampai habis", "Promo hari ini", "Diskon 50%", "Gratis ongkir", "Baru datang", "Stok terbatas", "Sebelum", "Sesudah", "Tips cepat", "Langkah 1"];
    for (i, n) in social.iter().enumerate() {
        let (_, c, dark) = COLORS[(i * 3 + 1) % 8];
        let s = match i % 3 {
            0 => TextPatch { bubble: Some(Some(Bubble::Round)), background_color: Some(c), color: Some(ink(c)), shadow: Some(false), ..d() },
            1 => TextPatch { color: Some(ink(c)), upper: Some(true), ..kotak(c, 1.0) },
            _ => TextPatch { color: Some(if light(c) { c } else { [255; 3] }), outline: Some(0.13), outline_color: Some(if light(c) { dark } else { c }), upper: Some(true), ..d() },
        };
        m.add(n.to_string(), "Sosial", n, 0.26, TextPatch { size: Some(0.07), ..s }, Some(([AnimKind::Bounce, AnimKind::SlideUp, AnimKind::ZoomIn][i % 3], 0.45)));
    }

    // Judul untuk momen tertentu.
    let moments = ["Selamat ulang tahun", "Selamat Idulfitri", "Ramadan mubarak", "Selamat Natal", "Selamat tahun baru", "Hari kemerdekaan", "Selamat menikah", "Selamat wisuda", "Selamat datang", "Selamat pagi", "Selamat malam", "Terima kasih", "Sampai jumpa", "Liburan", "Jalan-jalan", "Kuliner hari ini", "Masak yuk", "Olahraga pagi", "Keluarga kecilku", "Kenangan", "Cerita hari ini", "Hari pertama", "Di balik layar", "Tamat"];
    let pairs: [(Rgb, Rgb); 6] = [([255, 240, 178], [196, 132, 36]), ([255, 220, 240], [255, 80, 160]), ([220, 255, 236], [40, 170, 110]), ([225, 245, 255], [60, 140, 255]), ([255, 226, 130], [255, 92, 40]), ([244, 228, 255], [150, 80, 240])];
    for (i, n) in moments.iter().enumerate() {
        let (a, b) = pairs[i % 6];
        let s = match i % 4 {
            0 => TextPatch { font: Some("Georgia".into()), color: Some(a), gradient: Some(Some(b)), ..d() },
            1 => TextPatch { font: Some("Georgia".into()), italic: Some(true), color: Some([255; 3]), glow: Some(Some(b)), shadow: Some(false), ..d() },
            2 => TextPatch { bold: Some(false), spacing: Some(0.22), upper: Some(true), size: Some(0.06), color: Some(a), ..d() },
            _ => TextPatch { color: Some(a), outline: Some(0.09), outline_color: Some(b.map(|v| v / 3)), ..d() },
        };
        m.add(n.to_string(), "Momen", n, 0.0, TextPatch { size: s.size.or(Some(0.1)), ..s }, Some(([AnimKind::Fade, AnimKind::Blur, AnimKind::Wipe, AnimKind::SlideUp][i % 4], 0.9)));
    }

    // Judul bergradasi dalam lima jenis huruf.
    for (label, font) in [("Klasik", "Georgia"), ("Poster", "Impact"), ("Kokoh", "Arial Black"), ("Kode", "Consolas"), ("Ceria", "Comic Sans MS")] {
        for (n, a, b) in [("api", [255, 226, 90], [255, 66, 30]), ("laut", [190, 255, 246], [30, 110, 255]), ("permen", [255, 214, 238], [240, 60, 170]), ("daun", [232, 255, 170], [30, 160, 90])] {
            m.add(format!("{label} {n}"), "Judul", "JUDUL", 0.0, TextPatch { size: Some(0.13), font: Some(font.into()), bold: Some(font == "Georgia" || font == "Consolas"), color: Some(a), gradient: Some(Some(b)), outline: Some(0.035), outline_color: Some(b.map(|v: u8| v / 4)), ..d() }, None);
        }
    }
    for (n, core, glow) in [("jingga", [255, 240, 224], [255, 120, 0]), ("kuning", [255, 252, 224], [255, 200, 0]), ("toska", [226, 255, 250], [0, 220, 190]), ("merah", [255, 230, 230], [255, 20, 40]), ("putih", [255; 3], [190, 200, 220]), ("limau", [246, 255, 220], [150, 255, 0]), ("magenta", [255, 226, 255], [255, 0, 220]), ("nila", [232, 230, 255], [80, 60, 255])] {
        m.add(format!("Neon {n}"), "Neon", "NEON", 0.0, TextPatch { size: Some(0.13), color: Some(core), glow: Some(Some(glow)), shadow: Some(false), spacing: Some(0.04), ..d() }, Some((AnimKind::Glitch, 0.6)));
    }
    for (i, k) in [AnimKind::SlideLeft, AnimKind::SlideRight, AnimKind::SlideDown, AnimKind::SlideUp, AnimKind::ZoomIn, AnimKind::ZoomOut, AnimKind::Spin, AnimKind::Blur, AnimKind::Glitch].into_iter().enumerate() {
        let (_, c, dark) = COLORS[(i * 5) % 8];
        let l = k.label().to_lowercase();
        m.add(format!("Judul {l}"), "Bergerak", "Judul", 0.0, TextPatch { size: Some(0.14), color: Some(c), outline: Some(0.06), outline_color: Some(dark), ..d() }, Some((k, 0.7)));
        m.add(format!("Kotak {l}"), "Bergerak", "Keterangan", 0.2, TextPatch { size: Some(0.06), color: Some(ink(c)), ..kotak(c, 1.0) }, Some((k, 0.5)));
    }
    m.0
}
