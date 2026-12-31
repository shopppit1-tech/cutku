//! Contoh gambar untuk kartu efek, filter, transisi, dan animasi: pohon yang bergoyang ditiup angin.
//! Semuanya dihitung dari kode sekali saja, di latar belakang, lalu diputar berulang.
use crate::media::Frame;
use rayon::prelude::*;
use std::f32::consts::TAU;
use std::sync::{Arc, Once, OnceLock};

pub(crate) const W: u32 = 256;
pub(crate) const H: u32 = 144;
/// Satu putaran 4 detik.
pub(crate) const LOOP: f64 = 4.0;
const N: usize = 48;

type Rgb = [f32; 3];
struct Scene {
    sky: [Rgb; 3],
    sun: (f32, f32, f32, Rgb),
    cloud: Rgb,
    hills: [Rgb; 3],
    trunk: [Rgb; 2],
    /// Gelap, sedang, terang.
    leaf: [Rgb; 3],
    fruit: Option<Rgb>,
    flip: f32,
}
const DAY: Scene = Scene {
    sky: [[58.0, 134.0, 222.0], [148.0, 204.0, 242.0], [255.0, 226.0, 176.0]],
    sun: (-0.60, 0.20, 0.075, [255.0, 244.0, 196.0]),
    cloud: [255.0, 252.0, 246.0],
    hills: [[122.0, 160.0, 190.0], [116.0, 176.0, 92.0], [70.0, 136.0, 64.0]],
    trunk: [[88.0, 56.0, 40.0], [164.0, 112.0, 74.0]],
    leaf: [[26.0, 88.0, 54.0], [60.0, 148.0, 64.0], [162.0, 212.0, 88.0]],
    fruit: Some([224.0, 44.0, 46.0]),
    flip: 1.0,
};
const DUSK: Scene = Scene {
    sky: [[52.0, 38.0, 112.0], [168.0, 84.0, 158.0], [255.0, 168.0, 120.0]],
    sun: (-0.56, 0.48, 0.12, [255.0, 220.0, 160.0]),
    cloud: [236.0, 150.0, 176.0],
    hills: [[112.0, 72.0, 142.0], [74.0, 60.0, 118.0], [44.0, 42.0, 86.0]],
    trunk: [[50.0, 30.0, 50.0], [118.0, 72.0, 84.0]],
    leaf: [[168.0, 62.0, 122.0], [238.0, 134.0, 176.0], [255.0, 214.0, 224.0]],
    fruit: None,
    flip: -1.0,
};
/// Gumpalan daun: x, y, jari-jari.
const CLUMPS: [(f32, f32, f32); 13] = [
    (0.02, 0.19, 0.14), (-0.15, 0.23, 0.12), (0.18, 0.24, 0.12), (-0.29, 0.34, 0.12), (0.31, 0.35, 0.12), (-0.05, 0.31, 0.15), (0.12, 0.33, 0.14),
    (-0.18, 0.39, 0.13), (0.22, 0.44, 0.11), (-0.30, 0.45, 0.09), (0.02, 0.44, 0.12), (-0.12, 0.49, 0.09), (0.34, 0.45, 0.08),
];
const FRUIT: [(f32, f32); 9] = [(-0.27, 0.31), (-0.12, 0.22), (0.05, 0.15), (0.20, 0.25), (0.33, 0.37), (0.10, 0.36), (-0.08, 0.40), (-0.24, 0.46), (0.21, 0.48)];
/// Batang dan dahan: dari, ke, tebal awal dan akhir.
const WOOD: [((f32, f32), (f32, f32), f32, f32); 4] = [((0.0, 0.83), (0.01, 0.44), 0.046, 0.026), ((0.0, 0.60), (-0.17, 0.42), 0.022, 0.012), ((0.01, 0.56), (0.18, 0.40), 0.022, 0.012), ((0.01, 0.46), (0.03, 0.26), 0.022, 0.010)];

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k)
}
fn noise(x: f32, y: f32) -> f32 {
    ((x * 127.1 + y * 311.7).sin() * 43758.547).rem_euclid(1.0)
}

/// Satu titik: warna, dan apakah bagian dari pohonnya. `t` 0..1 sepanjang putaran.
fn at(s: &Scene, x0: f32, y: f32, t: f32) -> (Rgb, bool) {
    let x = x0 * s.flip;
    let a = TAU * t;
    // Langit, matahari, awan.
    let mut c = if y < 0.4 { mix(s.sky[0], s.sky[1], y / 0.4) } else { mix(s.sky[1], s.sky[2], (y - 0.4) / 0.3) };
    let d = (x - s.sun.0).hypot(y - s.sun.1);
    c = mix(c, s.sun.3, (1.0 - d / 0.42).max(0.0).powi(2) * 0.6);
    if d < s.sun.2 {
        c = s.sun.3;
    }
    for (i, (cx, cy, k)) in [(-0.34, 0.12, 1.0), (0.66, 0.17, 1.2), (-0.78, 0.36, 0.8)].into_iter().enumerate() {
        let cx = cx + 0.03 * (a + i as f32 * 2.1).sin();
        let puff = |dx: f32, dy: f32, r: f32| (x - cx - dx * k).hypot((y - cy - dy * k) * 1.25) < r * k;
        if y < cy + 0.028 * k && (puff(0.0, 0.0, 0.055) || puff(-0.07, 0.015, 0.038) || puff(0.065, 0.012, 0.042) || puff(0.12, 0.022, 0.024)) {
            c = mix(c, s.cloud, 0.88);
        }
    }
    // Bukit jauh dan padang rumput.
    if y > 0.66 - 0.05 * (x * 3.1 + 0.6).sin() - 0.02 * (x * 7.3).sin() {
        c = s.hills[0];
    }
    let ground = 0.745 + 0.03 * (x * 2.2 + 1.0).sin();
    let blade = 0.012 * noise((x * 90.0).floor(), 3.0) * (0.7 + 0.3 * (a + x * 9.0).sin());
    if y > ground - blade {
        c = mix(s.hills[1], s.hills[2], (y - ground) / 0.24);
        if noise((x * 70.0).floor(), (y * 40.0).floor()) > 0.86 {
            c = mix(c, s.leaf[2], 0.35);
        }
        // Bayangan pohon.
        let k = ((x - 0.05) / 0.36).powi(2) + ((y - 0.835) / 0.035).powi(2);
        c = mix(c, s.hills[2].map(|v| v * 0.55), (1.0 - k).max(0.0) * 1.3);
    }
    // Angin: makin tinggi makin condong.
    let wind = 0.050 * a.sin() + 0.016 * (2.0 * a + 1.0).sin();
    let bend = |y: f32| wind * ((0.83 - y) / 0.62).max(0.0).powf(1.6);
    let mut tree = false;
    let px = x - bend(y);
    for ((ax, ay), (bx, by), ra, rb) in WOOD {
        let (vx, vy) = (bx - ax, by - ay);
        let k = (((px - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
        let (dx, dy) = (px - ax - vx * k, y - ay - vy * k);
        // Pangkal batang melebar ke akar.
        let r = ra + (rb - ra) * k + if ra > 0.04 { 0.035 * (1.0 - k * 7.0).max(0.0).powi(2) } else { 0.0 };
        if dx.hypot(dy) < r && y < 0.845 {
            let stripe = noise((px * 110.0).floor(), 1.0) * 0.25;
            c = mix(s.trunk[1], s.trunk[0], 0.45 + 0.6 * dx / r + stripe);
            tree = true;
        }
    }
    // Daun: gumpalan bulat yang disinari dari kiri atas.
    if y < 0.64 && px.abs() < 0.52 {
        let mut best: Option<(f32, f32)> = None;
        for (i, (cx, cy, r)) in CLUMPS.into_iter().enumerate() {
            let f = i as f32;
            let (dx, dy) = (px - cx - 0.008 * (a * 2.0 + f * 1.7).sin(), y - cy - 0.006 * (a + f * 2.3).cos());
            let d = dx.hypot(dy);
            if d > r * 1.2 {
                continue;
            }
            let ang = dy.atan2(dx);
            let edge = r * (1.0 + 0.07 * (ang * 9.0 + f).sin() + 0.05 * (ang * 17.0 + f * 3.0).sin());
            if d < edge {
                let z = (1.0 - (d / edge).powi(2)).sqrt();
                let light = (-0.50 * dx - 0.66 * dy) / r + 0.50 * z;
                // Gumpalan yang lebih rendah berada di depan.
                let depth = z * r + cy * 0.35;
                if best.is_none_or(|b| depth > b.0) {
                    best = Some((depth, light));
                }
            }
        }
        if let Some((_, light)) = best {
            let (gx, gy) = (px * 34.0, y * 34.0);
            let spot = noise((gx + 0.5 * (gy.floor() % 2.0)).floor(), gy.floor()) - 0.5;
            let k = light + spot * 0.42 + 0.10;
            c = if k < 0.35 { mix(s.leaf[0], s.leaf[1], k / 0.35) } else { mix(s.leaf[1], s.leaf[2], (k - 0.35) / 0.6) };
            tree = true;
        }
        if let Some(red) = s.fruit {
            for (i, (fx, fy)) in FRUIT.into_iter().enumerate() {
                let (dx, dy) = (px - fx - 0.010 * (a * 2.0 + i as f32).sin(), y - fy);
                if dx.hypot(dy) < 0.027 {
                    c = if (dx + 0.009).hypot(dy + 0.009) < 0.007 { [255.0, 214.0, 204.0] } else { mix(red, red.map(|v| v * 0.6), (dx + dy) / 0.04) };
                }
            }
        }
    }
    // Daun atau kelopak yang gugur terbawa angin.
    for i in 0..7 {
        let f = i as f32;
        let k = (t + f / 7.0).fract();
        let (lx, ly) = (-0.36 + 0.115 * f + 0.34 * k + 0.03 * (TAU * k * 2.0 + f).sin(), 0.46 + 0.42 * k);
        let turn = TAU * k * 2.0 + f;
        let (dx, dy) = (x - lx, y - ly);
        let (u, v) = (dx * turn.cos() + dy * turn.sin(), dy * turn.cos() - dx * turn.sin());
        if (u / 0.019).powi(2) + (v / 0.009).powi(2) < 1.0 {
            c = mix(s.leaf[2], s.leaf[1], (i % 3) as f32 * 0.35);
        }
    }
    (c, tree)
}

/// Gambar dan siluet pohonnya (setengah ukuran).
fn draw(s: &Scene, t: f32) -> (Frame, Frame) {
    let (w, h) = (W as usize, H as usize);
    let mut img = Vec::with_capacity(w * h * 4);
    let mut cover = vec![0u32; (w / 2) * (h / 2)];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0; 3];
            // Empat titik per piksel supaya tepinya halus.
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (c, tree) = at(s, (x as f32 + ox - w as f32 / 2.0) / h as f32, (y as f32 + oy) / h as f32, t);
                (0..3).for_each(|i| sum[i] += c[i] / 4.0);
                cover[(y / 2) * (w / 2) + x / 2] += tree as u32;
            }
            img.extend(sum.map(|v| v.round().clamp(0.0, 255.0) as u8));
            img.push(255);
        }
    }
    let cut = cover.iter().flat_map(|v| [(v * 255 / 16) as u8; 4]).collect();
    (Frame::new(W, H, img), Frame::new(W / 2, H / 2, cut))
}

pub(crate) struct Trees {
    day: Vec<Arc<Frame>>,
    cut: Vec<Arc<Frame>>,
    dusk: Vec<Arc<Frame>>,
}
impl Trees {
    /// Pohon pada satu waktu (detik): siang, siluetnya, dan senja.
    pub fn at(&self, time: f64) -> [&Arc<Frame>; 3] {
        let i = (time.rem_euclid(LOOP) / LOOP * N as f64) as usize % N;
        [&self.day[i], &self.cut[i], &self.dusk[i]]
    }
}
/// Pohonnya, bila sudah selesai digambar. Panggilan pertama memulainya di latar belakang.
pub(crate) fn trees() -> Option<&'static Trees> {
    static T: OnceLock<Trees> = OnceLock::new();
    static GO: Once = Once::new();
    GO.call_once(|| {
        // Separuh inti saja supaya pembukaan program tidak tersendat.
        let half = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
        std::thread::spawn(move || match rayon::ThreadPoolBuilder::new().num_threads(half).build() {
            Ok(p) => T.set(p.install(make)),
            Err(_) => T.set(make()),
        });
    });
    T.get()
}
fn make() -> Trees {
    let v: Vec<_> = (0..N).into_par_iter().map(|i| (draw(&DAY, i as f32 / N as f32), draw(&DUSK, i as f32 / N as f32).0)).collect();
    let mut t = Trees { day: vec![], cut: vec![], dusk: vec![] };
    for ((a, m), b) in v {
        t.day.push(a.into());
        t.cut.push(m.into());
        t.dusk.push(b.into());
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pohon_bergoyang_dan_putarannya_menyambung() {
        let started = std::time::Instant::now();
        let t = make();
        println!("48 gambar x 2: {:.2} dtk", started.elapsed().as_secs_f32());
        let diff = |a: &Frame, b: &Frame| a.data.iter().zip(&b.data).map(|(a, b)| a.abs_diff(*b) as f64).sum::<f64>() / a.data.len() as f64;
        for v in [&t.day, &t.dusk] {
            assert!(diff(&v[0], &v[N / 4]) > 1.5, "harus bergerak");
            // Sambungan akhir ke awal sehalus langkah biasa.
            assert!(diff(&v[N - 1], &v[0]) < diff(&v[0], &v[1]) * 1.6);
        }
        assert!(diff(&t.day[0], &t.dusk[0]) > 25.0, "kedua pohon harus mudah dibedakan");
        let part = t.cut[0].data.iter().filter(|v| **v > 127).count() as f64 / t.cut[0].data.len() as f64;
        assert!((0.12..0.40).contains(&part), "luas pohon {part}");
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp/pohon");
        std::fs::create_dir_all(&d).unwrap();
        for (n, f) in [("siang", &t.day[0]), ("siang-condong", &t.day[N / 4]), ("senja", &t.dusk[0]), ("siluet", &t.cut[0])] {
            image::save_buffer(d.join(format!("{n}.png")), &f.data, f.w, f.h, image::ColorType::Rgba8).unwrap();
        }
    }
}
