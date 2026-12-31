//! Pengaturan wajah, tubuh, kuas bentuk, dan kuas potong latar pada satu klip.
use crate::model::{Ticks, TrackSample};
use serde::{Deserialize, Serialize};

/// Kumpulan pengatur bernama: struct f32 dengan daftar label untuk panel.
macro_rules! dials {
    ($(#[$m:meta])* $name:ident { $($f:ident = $label:literal, $lo:literal),* $(,)? } $({ $($(#[$xm:meta])* $x:ident : $t:ty),* $(,)? })?) => {
        $(#[$m])*
        #[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $name { $(#[serde(skip_serializing_if = "zero")] pub $f: f32,)* $($($(#[$xm])* pub $x: $t,)*)? }
        impl $name {
            /// (id, label, nilai terendah, baca, tulis); tertinggi selalu 1.
            #[allow(clippy::type_complexity)]
            pub const DIALS: &'static [(&'static str, &'static str, f32, fn(&$name) -> f32, fn(&mut $name, f32))] = &[$((stringify!($f), $label, $lo, |s| s.$f, |s, v| s.$f = v)),*];
            fn trim(&mut self) {
                $(self.$f = if self.$f.is_finite() { self.$f.clamp($lo, 1.0) } else { 0.0 };)*
            }
            /// Ada pengatur di antara `ids` yang tidak nol.
            pub fn any(&self, ids: &[&str]) -> bool {
                Self::DIALS.iter().any(|d| ids.contains(&d.0) && d.3(self) != 0.0)
            }
        }
    };
}
fn zero(v: &f32) -> bool {
    *v == 0.0
}

/// Warna riasan dan ketebalannya.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tint {
    pub color: [u8; 3],
    pub amount: f32,
}

dials!(
    /// Perubahan untuk satu wajah, atau semua wajah (`face` = 0).
    Beauty {
        slim = "Tirus", -1.0,
        small = "Wajah kecil", -1.0,
        jaw = "Rahang", -1.0,
        chin = "Dagu", -1.0,
        forehead = "Dahi", -1.0,
        eyes = "Ukuran mata", -1.0,
        eye_gap = "Jarak mata", -1.0,
        eye_tilt = "Sudut mata", -1.0,
        nose = "Hidung ramping", -1.0,
        nose_len = "Panjang hidung", -1.0,
        mouth = "Ukuran mulut", -1.0,
        smile = "Senyum", -1.0,
        brow = "Tinggi alis", -1.0,
        brow_tilt = "Sudut alis", -1.0,
        smooth = "Haluskan wajah", 0.0,
        blemish = "Hapus noda dan jerawat", 0.0,
        dark = "Kurangi lingkar mata", 0.0,
        teeth = "Putihkan gigi", 0.0,
        hide = "Sensor wajah", 0.0,
    }
    {
        #[serde(skip_serializing_if = "none")]
        face: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        lip: Option<Tint>,
        #[serde(skip_serializing_if = "Option::is_none")]
        blush: Option<Tint>,
        #[serde(skip_serializing_if = "Option::is_none")]
        shadow: Option<Tint>,
        /// Sensor berupa kotak-kotak, bukan buram.
        #[serde(skip_serializing_if = "no")]
        mosaic: bool,
    }
);
fn none(v: &u32) -> bool {
    *v == 0
}
fn no(v: &bool) -> bool {
    !*v
}
/// Pengatur bentuk wajah, sisanya perawatan.
pub const SHAPES: usize = 14;

dials!(
    /// Bentuk tubuh dari siluet orang.
    Body {
        slim = "Badan ramping", -1.0,
        waist = "Pinggang", -1.0,
        hips = "Pinggul", -1.0,
        shoulder = "Bahu", -1.0,
        legs = "Kaki jenjang", -1.0,
        head = "Kepala kecil", -1.0,
        muscle = "Otot tegas", 0.0,
    }
);

/// Satu sapuan kuas bentuk. Semua posisi 0..1 di gambar sumber.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Push {
    pub x: f32,
    pub y: f32,
    /// Arah dorongan.
    pub dx: f32,
    pub dy: f32,
    /// Jari-jari, bagian dari tinggi gambar.
    pub r: f32,
    /// Membesarkan (+) atau mengecilkan (-) di titik itu.
    pub k: f32,
}
pub const MAX_PUSH: usize = 600;

/// Bagian yang disapu kuas potong latar.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Paint {
    pub w: u32,
    pub h: u32,
    /// Deret "huruf + jumlah": n = tidak disentuh, k = dipertahankan, e = dihapus.
    pub map: String,
    /// Gerak objek sejak waktu `at` (waktu sumber), supaya sapuan ikut bergerak.
    pub track: Vec<TrackSample>,
    pub at: Ticks,
}
impl Paint {
    /// 0 = tidak disentuh, 1 = dipertahankan, -1 = dihapus.
    pub fn cells(&self) -> Vec<i8> {
        let n = (self.w * self.h) as usize;
        let mut v = Vec::with_capacity(n);
        let mut it = self.map.bytes().peekable();
        while let Some(c) = it.next() {
            let mut k = 0usize;
            while let Some(d) = it.peek().filter(|d| d.is_ascii_digit()) {
                k = (k * 10 + (*d - b'0') as usize).min(n);
                it.next();
            }
            let m = if c == b'k' { 1 } else if c == b'e' { -1 } else { 0 };
            v.resize((v.len() + k).min(n), m);
        }
        v.resize(n, 0);
        v
    }
    pub fn set_cells(&mut self, w: u32, h: u32, v: &[i8]) {
        (self.w, self.h) = (w, h);
        self.map.clear();
        for run in v.chunk_by(|a, b| a == b) {
            let c = match run[0] {
                1 => 'k',
                -1 => 'e',
                _ => 'n',
            };
            self.map += &format!("{c}{}", run.len());
        }
    }
    pub fn is_empty(&self) -> bool {
        !self.map.contains(['k', 'e'])
    }
    pub fn keeps(&self) -> bool {
        self.map.contains('k')
    }
}

/// Ukuran kisi kuas untuk gambar berukuran ini.
pub fn grid(w: u32, h: u32) -> (u32, u32) {
    let k = 480.0 / w.max(h).max(1) as f32;
    let e = |v: u32| ((v as f32 * k).round() as u32).max(8);
    (e(w), e(h))
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Figure {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<Beauty>,
    pub body: Body,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pushes: Vec<Push>,
    /// Waktu sumber saat kuas bentuk dipakai; bentuknya ikut wajah setelah itu.
    pub push_at: Ticks,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paint: Option<Paint>,
}
impl Figure {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.body == Body::default() && self.pushes.is_empty() && self.paint.is_none()
    }
    pub fn needs_faces(&self) -> bool {
        !self.faces.is_empty() || !self.pushes.is_empty() || self.needs_matte()
    }
    pub fn needs_matte(&self) -> bool {
        self.body != Body::default()
    }
    pub fn face(&self, id: u32) -> Beauty {
        self.faces.iter().find(|f| f.face == id).cloned().unwrap_or(Beauty { face: id, ..Default::default() })
    }
    pub fn set_face(&mut self, b: Beauty) {
        self.faces.retain(|f| f.face != b.face);
        self.faces.push(b);
        self.faces.sort_by_key(|f| f.face);
    }
    pub fn sanitized(mut self) -> Figure {
        self.body.trim();
        for f in &mut self.faces {
            f.trim();
            for t in [&mut f.lip, &mut f.blush, &mut f.shadow] {
                *t = t.map(|t| Tint { amount: if t.amount.is_finite() { t.amount.clamp(0.0, 1.0) } else { 0.0 }, ..t }).filter(|t| t.amount > 0.0);
            }
        }
        self.faces.retain(|f| *f != Beauty { face: f.face, mosaic: f.mosaic, ..Default::default() });
        self.pushes.retain(|p| [p.x, p.y, p.dx, p.dy, p.r, p.k].iter().all(|v| v.is_finite()) && p.r > 0.001);
        self.pushes.truncate(MAX_PUSH);
        for p in &mut self.pushes {
            (p.r, p.k) = (p.r.min(0.6), p.k.clamp(-0.5, 0.5));
            (p.dx, p.dy) = (p.dx.clamp(-0.3, 0.3), p.dy.clamp(-0.3, 0.3));
        }
        self.paint = self.paint.filter(|p| !p.is_empty() && p.w <= 2048 && p.h <= 2048);
        self
    }
}

/// Cahaya buatan: tempatnya 0..1 di klip.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Relight {
    pub x: f32,
    pub y: f32,
    pub color: [u8; 3],
    pub amount: f32,
    /// Lebar cahaya, bagian dari tinggi klip.
    pub radius: f32,
    /// Gelapkan yang tidak terkena cahaya.
    pub dim: f32,
}
impl Default for Relight {
    fn default() -> Self {
        Relight { x: 0.25, y: 0.25, color: [255, 214, 170], amount: 0.6, radius: 0.5, dim: 0.3 }
    }
}
impl Relight {
    pub fn sanitized(self) -> Relight {
        let k = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        Relight { x: k(self.x, -0.5, 1.5), y: k(self.y, -0.5, 1.5), amount: k(self.amount, 0.0, 1.0), radius: k(self.radius, 0.05, 2.0), dim: k(self.dim, 0.0, 1.0), ..self }
    }
}
