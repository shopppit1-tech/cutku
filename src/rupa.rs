//! Peta geseran dan peta riasan untuk satu gambar: bentuk wajah, tubuh, kuas bentuk, makeup, dan potong latar.
//! Dihitung di CPU dengan ukuran kecil, lalu dipakai shader untuk semua ukuran gambar.
use crate::media::Frame;
use crate::model::*;
use crate::wajah::{Face, Faces};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub struct Maps {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    /// Geseran x, y (bagian dari gambar), kuas potong latar (-1..1), kosong; f16.
    pub warp: Vec<[u16; 4]>,
    /// Warna riasan dan ketebalannya.
    pub tint: Vec<u8>,
    /// Gigi, bawah mata, kulit wajah, sensor.
    pub touch: Vec<u8>,
}

static JARING: &[u8] = include_bytes!("jaring.bin");
const OVAL: [usize; 36] = [10, 338, 297, 332, 284, 251, 389, 356, 454, 323, 361, 288, 397, 365, 379, 378, 400, 377, 152, 148, 176, 149, 150, 136, 172, 58, 132, 93, 234, 127, 162, 21, 54, 103, 67, 109];
const LIPS: [usize; 20] = [61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 409, 270, 269, 267, 0, 37, 39, 40, 185];
const MOUTH: [usize; 20] = [78, 95, 88, 178, 87, 14, 317, 402, 318, 324, 308, 415, 310, 311, 312, 13, 82, 81, 80, 191];
const EYES: [[usize; 16]; 2] = [[33, 7, 163, 144, 145, 153, 154, 155, 133, 173, 157, 158, 159, 160, 161, 246], [263, 249, 390, 373, 374, 380, 381, 382, 362, 398, 384, 385, 386, 387, 388, 466]];
const BROWS: [[usize; 10]; 2] = [[46, 53, 52, 65, 55, 107, 66, 105, 63, 70], [276, 283, 282, 295, 285, 336, 296, 334, 293, 300]];
/// Kelopak atas sampai bawah alis.
const LIDS: [[usize; 18]; 2] = [[33, 246, 161, 160, 159, 158, 157, 173, 133, 243, 190, 56, 28, 27, 29, 30, 247, 226], [263, 466, 388, 387, 386, 385, 384, 398, 362, 463, 414, 286, 258, 257, 259, 260, 467, 446]];
/// Kelopak bawah sampai kantung mata.
const BAGS: [[usize; 18]; 2] = [[33, 7, 163, 144, 145, 153, 154, 155, 133, 244, 233, 232, 231, 230, 229, 228, 31, 226], [263, 249, 390, 373, 374, 380, 381, 382, 362, 464, 453, 452, 451, 450, 449, 448, 261, 446]];
const CHEEKS: [[usize; 3]; 2] = [[50, 117, 205], [280, 346, 425]];

/// f32 ke f16 bertanda; cukup untuk geseran kecil.
fn half(v: f32) -> u16 {
    let b = v.abs().min(1000.0).to_bits();
    let e = ((b >> 23) & 0xff) as i32 - 112;
    let m = if e <= 0 { 0 } else { ((e as u32) << 10) | ((b >> 13) & 0x3ff) };
    m as u16 | if v < 0.0 { 0x8000 } else { 0 }
}

/// Ukuran peta untuk gambar berasio `a`.
fn size(a: f32) -> (usize, usize) {
    const N: f32 = 640.0;
    if a >= 1.0 { (N as usize, ((N / a) as usize).max(16)) } else { (((N * a) as usize).max(16), N as usize) }
}

type P = [f32; 2];
fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn mean(p: &[P], i: &[usize]) -> P {
    let s = i.iter().fold([0.0; 2], |s, i| add(s, p[*i]));
    [s[0] / i.len() as f32, s[1] / i.len() as f32]
}
fn len(a: P) -> f32 {
    a[0].hypot(a[1])
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let k = ((x - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Geseran tiap titik wajah (satuan tinggi gambar).
fn shape(b: &Beauty, p: &[P]) -> Vec<P> {
    let eye = [mean(p, &EYES[0]), mean(p, &EYES[1])];
    // Sumbu wajah: x sepanjang garis mata, y ke dagu, satuannya lebar wajah.
    let ax = sub(eye[1], eye[0]);
    let l = len(ax).max(1e-5);
    let (ux, uy) = ([ax[0] / l, ax[1] / l], [-ax[1] / l, ax[0] / l]);
    let mid = [(eye[0][0] + eye[1][0]) / 2.0, (eye[0][1] + eye[1][1]) / 2.0];
    let f = len(sub(p[454], p[234])).max(l * 1.6);
    let to = |q: P| {
        let d = sub(q, mid);
        [(d[0] * ux[0] + d[1] * ux[1]) / f, (d[0] * uy[0] + d[1] * uy[1]) / f]
    };
    let q: Vec<P> = p.iter().map(|v| to(*v)).collect();
    let (chin, top, tip, mouth, center) = (q[152], q[10], q[4], mean(&q, &LIPS), mean(&q, &OVAL));
    let eyes = [to(eye[0]), to(eye[1])];
    let brows = [mean(&q, &BROWS[0]), mean(&q, &BROWS[1])];
    let bell = |a: P, b: P, r: f32| (-(len(sub(a, b)) / r).powi(2)).exp();
    q.iter()
        .map(|v| {
            let mut d = [0f32; 2];
            let axis = v[0] - center[0];
            let low = step(eyes[0][1], mouth[1], v[1]);
            d[0] -= axis * 0.2 * b.slim * low * (1.0 - 0.45 * step(mouth[1], chin[1], v[1]));
            d[0] -= axis * 0.24 * b.jaw * step(tip[1], mouth[1] + 0.06, v[1]);
            let c = sub(*v, center);
            d = sub(d, [c[0] * 0.13 * b.small, c[1] * 0.13 * b.small]);
            d[1] += 0.13 * b.chin * bell(*v, chin, 0.3);
            d[1] -= 0.13 * b.forehead * bell(*v, top, 0.42);
            for (i, e) in eyes.iter().enumerate() {
                let side = if i == 0 { -1.0 } else { 1.0 };
                let r = sub(*v, *e);
                let w = 1.0 - step(0.1, 0.24, len(r));
                d = add(d, [r[0] * 0.32 * b.eyes * w, r[1] * 0.32 * b.eyes * w]);
                d[0] += side * 0.05 * b.eye_gap * (1.0 - step(0.12, 0.3, len(r)));
                d[1] -= 0.05 * b.eye_tilt * bell(*v, q[[33, 263][i]], 0.11);
                d[1] -= 0.07 * b.brow * bell(*v, brows[i], 0.2);
                d[1] -= 0.06 * b.brow_tilt * bell(*v, q[[46, 276][i]], 0.12);
            }
            let r = sub(*v, tip);
            d[0] -= r[0] * 0.42 * b.nose * (1.0 - step(0.1, 0.27, len([r[0], r[1] * 0.75])));
            d[1] += 0.08 * b.nose_len * bell(*v, tip, 0.17);
            let r = sub(*v, mouth);
            let w = 1.0 - step(0.18, 0.42, len(r));
            d = add(d, [r[0] * 0.3 * b.mouth * w, r[1] * 0.3 * b.mouth * w]);
            for (i, s) in [(61, -1.0), (291, 1.0)] {
                let w = bell(*v, q[i], 0.11) * b.smile;
                d = add(d, [s * 0.03 * w, -0.06 * w]);
            }
            [(d[0] * ux[0] + d[1] * uy[0]) * f, (d[0] * ux[1] + d[1] * uy[1]) * f]
        })
        .collect()
}

struct Canvas {
    w: usize,
    h: usize,
    /// Geseran dalam satuan tinggi gambar.
    warp: Vec<P>,
    tint: Vec<[f32; 4]>,
    touch: Vec<[f32; 4]>,
}
impl Canvas {
    /// Segitiga dengan nilai di tiap sudutnya.
    fn tri(&mut self, t: [P; 3], v: [P; 3]) {
        let k = self.h as f32;
        let t = t.map(|p| [p[0] * k - 0.5, p[1] * k - 0.5]);
        let area = (t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1]);
        if area.abs() < 1e-6 {
            return;
        }
        let r = |i: usize, n: usize| {
            let (a, b) = (t[0][i].min(t[1][i]).min(t[2][i]), t[0][i].max(t[1][i]).max(t[2][i]));
            (a.floor().max(0.0) as usize, (b.ceil() + 1.0).clamp(0.0, n as f32) as usize)
        };
        let ((x0, x1), (y0, y1)) = (r(0, self.w), r(1, self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (x as f32, y as f32);
                let e = |a: P, b: P| ((b[0] - a[0]) * (py - a[1]) - (px - a[0]) * (b[1] - a[1])) / area;
                let (c, a) = (e(t[0], t[1]), e(t[1], t[2]));
                let b = 1.0 - a - c;
                if a >= -1e-3 && b >= -1e-3 && c >= -1e-3 {
                    self.warp[y * self.w + x] = [v[0][0] * a + v[1][0] * b + v[2][0] * c, v[0][1] * a + v[1][1] * b + v[2][1] * c];
                }
            }
        }
    }
    /// Isi poligon dengan tepi lembut `soft` (satuan tinggi gambar); mengembalikan kotak dan cakupannya.
    fn area(&self, poly: &[P], holes: &[Vec<P>], soft: f32) -> ([usize; 4], Vec<f32>) {
        let k = self.h as f32;
        let r = ((soft * k).ceil() as usize).max(1);
        let edge = |i: usize, n: usize| {
            let (a, b) = poly.iter().fold((f32::MAX, f32::MIN), |s, p| (s.0.min(p[i]), s.1.max(p[i])));
            (((a * k).floor() - r as f32 * 2.0).clamp(0.0, n as f32) as usize, ((b * k).ceil() + r as f32 * 2.0).clamp(0.0, n as f32) as usize)
        };
        let ((x0, x1), (y0, y1)) = (edge(0, self.w), edge(1, self.h));
        let (bw, bh) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let mut m = vec![0f32; bw * bh];
        const S: usize = 3;
        let mut xs: Vec<f32> = vec![];
        for y in 0..bh {
            for s in 0..S {
                let py = ((y + y0) as f32 + (s as f32 + 0.5) / S as f32) / k;
                for (p, v) in std::iter::once((poly, 1f32)).chain(holes.iter().map(|h| (h.as_slice(), -1f32))) {
                    xs.clear();
                    for i in 0..p.len() {
                        let (a, b) = (p[i], p[(i + 1) % p.len()]);
                        if (a[1] <= py) != (b[1] <= py) {
                            xs.push((a[0] + (b[0] - a[0]) * (py - a[1]) / (b[1] - a[1])) * k - x0 as f32);
                        }
                    }
                    xs.sort_by(f32::total_cmp);
                    for q in xs.chunks_exact(2) {
                        let (a, b) = (q[0].clamp(0.0, bw as f32), q[1].clamp(0.0, bw as f32));
                        for x in a as usize..(b.ceil() as usize).min(bw) {
                            let c = (b.min(x as f32 + 1.0) - a.max(x as f32)).clamp(0.0, 1.0);
                            m[y * bw + x] += v * c / S as f32;
                        }
                    }
                }
            }
        }
        m.iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0));
        if soft > 0.0 && bw > 0 && bh > 0 {
            m = blur(&m, bw, bh, r);
        }
        ([x0, y0, bw, bh], m)
    }
    fn touch(&mut self, ch: usize, v: f32, ([x0, y0, w, h], m): &([usize; 4], Vec<f32>)) {
        for y in 0..*h {
            for x in 0..*w {
                let o = &mut self.touch[(y + y0) * self.w + x + x0][ch];
                *o = o.max(m[y * w + x] * v);
            }
        }
    }
    fn paint(&mut self, t: Tint, ([x0, y0, w, h], m): &([usize; 4], Vec<f32>)) {
        for y in 0..*h {
            for x in 0..*w {
                let a = m[y * w + x] * t.amount;
                if a > 0.0 {
                    let o = &mut self.tint[(y + y0) * self.w + x + x0];
                    let sum = a + o[3] * (1.0 - a);
                    for i in 0..3 {
                        o[i] = (t.color[i] as f32 / 255.0 * a + o[i] * o[3] * (1.0 - a)) / sum;
                    }
                    o[3] = sum;
                }
            }
        }
    }
}
fn blur(a: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut s = a.to_vec();
    let mut line = vec![];
    for _ in 0..2 {
        for (len, count, step, stride) in [(w, h, 1, w), (h, w, w, 1)] {
            for l in 0..count {
                let at = |i: usize| l * stride + i * step;
                line.clear();
                line.extend((0..len).map(|i| s[at(i)]));
                let get = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
                let mut sum: f32 = (-(r as isize)..=r as isize).map(get).sum();
                for i in 0..len {
                    s[at(i)] = (sum / (2 * r + 1) as f32).clamp(0.0, 1.0);
                    sum += get((i + r + 1) as isize) - get(i as isize - r as isize);
                }
            }
        }
    }
    s
}

fn face(cv: &mut Canvas, b: &Beauty, f: &[P]) {
    let pick = |v: &[usize]| v.iter().map(|i| f[*i]).collect::<Vec<P>>();
    let l = len(sub(f[454], f[234])).max(len(sub(f[152], f[10])) * 0.6).max(1e-4);
    if b.any(&["slim", "small", "jaw", "chin", "forehead", "eyes", "eye_gap", "eye_tilt", "nose", "nose_len", "mouth", "smile", "brow", "brow_tilt"]) {
        let d = shape(b, f);
        let new: Vec<P> = f.iter().zip(&d).map(|(p, d)| add(*p, *d)).collect();
        let back: Vec<P> = d.iter().map(|d| [-d[0], -d[1]]).collect();
        for t in JARING.chunks_exact(6) {
            let i: [usize; 3] = std::array::from_fn(|k| u16::from_le_bytes([t[k * 2], t[k * 2 + 1]]) as usize);
            cv.tri(i.map(|i| new[i]), i.map(|i| back[i]));
        }
        // Di luar garis wajah geserannya memudar sampai nol.
        let c = mean(f, &OVAL);
        let out = |i: usize| add(c, sub(f[i], c).map(|v| v * 1.6));
        for k in 0..OVAL.len() {
            let (i, j) = (OVAL[k], OVAL[(k + 1) % OVAL.len()]);
            let (oi, oj) = (out(i), out(j));
            cv.tri([new[i], new[j], oi], [back[i], back[j], [0.0; 2]]);
            cv.tri([new[j], oj, oi], [back[j], [0.0; 2], [0.0; 2]]);
        }
    }
    if b.teeth > 0.0 {
        let m = cv.area(&pick(&MOUTH), &[], l * 0.006);
        cv.touch(0, b.teeth, &m);
    }
    if b.dark > 0.0 {
        for e in &BAGS {
            let m = cv.area(&pick(e), &[], l * 0.02);
            cv.touch(1, b.dark, &m);
        }
    }
    if b.smooth > 0.0 || b.blemish > 0.0 {
        let holes: Vec<Vec<P>> = EYES.iter().map(|e| pick(e)).chain(BROWS.iter().map(|e| pick(e))).chain([pick(&LIPS)]).collect();
        let m = cv.area(&pick(&OVAL), &holes, l * 0.02);
        cv.touch(2, b.smooth.max(b.blemish), &m);
    }
    if b.hide > 0.0 {
        let c = mean(f, &OVAL);
        let big: Vec<P> = OVAL.iter().map(|i| add(c, sub(f[*i], c).map(|v| v * 1.14))).collect();
        let m = cv.area(&big, &[], l * 0.03);
        cv.touch(3, 1.0, &m);
    }
    if let Some(t) = b.lip {
        let m = cv.area(&pick(&LIPS), &[pick(&MOUTH)], l * 0.008);
        cv.paint(t, &m);
    }
    if let Some(t) = b.shadow {
        for e in &LIDS {
            let m = cv.area(&pick(e), &[], l * 0.018);
            cv.paint(Tint { amount: t.amount * 0.9, ..t }, &m);
        }
    }
    if let Some(t) = b.blush {
        for e in &CHEEKS {
            let c = mean(f, e);
            let ring: Vec<P> = (0..20).map(|i| (i as f32 / 20.0 * std::f32::consts::TAU).sin_cos()).map(|(s, k)| [c[0] + k * l * 0.1, c[1] + s * l * 0.075]).collect();
            let m = cv.area(&ring, &[], l * 0.06);
            cv.paint(Tint { amount: t.amount * 0.75, ..t }, &m);
        }
    }
}

/// Ukuran tubuh per baris dari siluet: tengah dan setengah lebar (satuan tinggi gambar).
struct Torso {
    top: f32,
    bottom: f32,
    rows: Vec<(f32, f32)>,
}
fn torso(m: &Frame, a: f32) -> Option<Torso> {
    let (w, h) = (m.w as usize, m.h as usize);
    let mut rows = vec![(0f32, 0f32); h];
    let (mut top, mut bottom) = (h, 0);
    for y in 0..h {
        let (mut n, mut s, mut s2) = (0f32, 0f32, 0f32);
        for x in 0..w {
            let v = m.data[(y * w + x) * 4] as f32 / 255.0;
            if v > 0.4 {
                n += v;
                s += v * (x as f32 + 0.5);
                s2 += v * (x as f32 + 0.5).powi(2);
            }
        }
        if n > w as f32 * 0.012 {
            let c = s / n;
            // Sebaran, bukan tepi terluar: tangan yang terentang tidak ikut dihitung penuh.
            let sd = (s2 / n - c * c).max(0.0).sqrt();
            rows[y] = (c / w as f32 * a, sd * 1.75 / w as f32 * a);
            top = top.min(y);
            bottom = y;
        }
    }
    if bottom <= top + h / 12 {
        return None;
    }
    // Isi baris kosong lalu haluskan supaya tidak bergerigi.
    let mut last = rows[top];
    for y in top..=bottom {
        if rows[y].1 <= 0.0 { rows[y] = last } else { last = rows[y] }
    }
    let r = (h / 40).max(2) as isize;
    let soft = (0..h as isize)
        .map(|y| {
            let v: Vec<(f32, f32)> = (-r..=r).map(|d| rows[(y + d).clamp(top as isize, bottom as isize) as usize]).collect();
            let n = v.len() as f32;
            (v.iter().map(|x| x.0).sum::<f32>() / n, v.iter().map(|x| x.1).sum::<f32>() / n)
        })
        .collect();
    Some(Torso { top: top as f32 / h as f32, bottom: (bottom + 1) as f32 / h as f32, rows: soft })
}

/// Geseran tubuh di titik (x, y), satuan tinggi gambar.
fn body(b: &Body, t: &Torso, head: Option<f32>, x: f32, y: f32) -> P {
    let mut d = [0f32; 2];
    // Setengah badan saja yang terlihat bila kakinya terpotong tepi bawah dan kepalanya besar.
    let tall = match head {
        Some(h) if t.bottom > 0.985 => (h * 7.6).max(t.bottom - t.top),
        _ => t.bottom - t.top,
    };
    let at = |k: f32| t.top + tall * k;
    let hip = at(0.5);
    let mut y0 = y;
    if b.legs != 0.0 && t.bottom > hip {
        // Kaki ditarik, badan bagian atas naik; berhenti sebelum kepala keluar gambar.
        let room = if b.legs > 0.0 { t.top * 0.85 } else { 1.0 };
        let up = (b.legs * 0.16 * (t.bottom - hip)).min(room);
        let line = hip - up;
        d[1] += if y >= line {
            up * ((t.bottom - y) / (t.bottom - line).max(1e-3)).clamp(0.0, 1.0)
        } else if y >= t.top - up {
            up
        } else {
            up * (y / (t.top - up).max(1e-3)).clamp(0.0, 1.0)
        };
        y0 = y + d[1];
    }
    let i = ((y0 * t.rows.len() as f32) as usize).min(t.rows.len() - 1);
    let (c, w) = t.rows[i];
    if y0 < t.top - 0.02 || y0 > t.bottom + 0.02 || w < 1e-4 {
        return d;
    }
    let bell = |c: f32, r: f32| (-((y0 - at(c)) / (tall * r)).powi(2)).exp();
    let below = step(at(0.13), at(0.19), y0);
    // Lebar baru dibanding lebar semula.
    let k = (1.0 - 0.17 * b.slim * below) * (1.0 - 0.24 * b.waist * bell(0.38, 0.075)) * (1.0 + 0.2 * b.hips * bell(0.5, 0.07)) * (1.0 + 0.2 * b.shoulder * bell(0.2, 0.055)) * (1.0 + 0.1 * b.muscle * bell(0.25, 0.09)) * (1.0 - 0.2 * b.head * (1.0 - step(at(0.1), at(0.15), y0)));
    let (u, new) = (x - c, w * k);
    if u.abs() <= new {
        d[0] += u / k - u;
    } else {
        // Latar di sampingnya ditarik sedikit sampai kembali lurus.
        let far = w * 1.5 + 0.05;
        let q = ((u.abs() - new) / (far * 2.0 - new).max(1e-3)).clamp(0.0, 1.0);
        d[0] += u.signum() * (w - new) * (1.0 - q) * (1.0 - q);
    }
    d
}

/// Perpindahan wajah sejak sapuan kuas dibuat: dari pusat lama ke pusat baru, dengan putaran dan skala.
fn moved(then: &[Face], now: &[Face], a: f32, x: f32, y: f32) -> Option<impl Fn(P) -> P + use<>> {
    let px = |f: &Face, i: usize| [f.pts[i][0] * a, f.pts[i][1]];
    let f = then.iter().min_by(|p, q| len(sub(px(p, 4), [x, y])).total_cmp(&len(sub(px(q, 4), [x, y]))))?;
    let g = now.iter().find(|g| g.id == f.id)?;
    let (a0, a1, b0, b1) = (px(f, 33), px(f, 263), px(g, 33), px(g, 263));
    let (u, v) = (sub(a1, a0), sub(b1, b0));
    let n = (u[0] * u[0] + u[1] * u[1]).max(1e-9);
    let (re, im) = ((u[0] * v[0] + u[1] * v[1]) / n, (u[0] * v[1] - u[1] * v[0]) / n);
    let (c0, c1) = (px(f, 4), px(g, 4));
    Some(move |p: P| {
        let d = sub(p, c0);
        [c1[0] + d[0] * re - d[1] * im, c1[1] + d[0] * im + d[1] * re]
    })
}

/// Bangun semua peta. `a` = rasio gambar sumber, `then` = wajah saat kuas bentuk dipakai.
pub fn build(f: &Figure, a: f32, now: &[Face], then: &[Face], matte: Option<&Frame>, time: Ticks) -> Maps {
    use rayon::prelude::*;
    let (w, h) = size(a);
    let n = w * h;
    let mut cv = Canvas { w, h, warp: vec![[0.0; 2]; n], tint: vec![[0.0; 4]; n], touch: vec![[0.0; 4]; n] };
    let all: Vec<(u32, Vec<P>)> = now.iter().map(|x| (x.id, x.pts.iter().map(|p| [p[0] * a, p[1]]).collect())).collect();
    for (id, pts) in &all {
        for b in f.faces.iter().filter(|b| b.face == 0 || b.face == *id) {
            // Bila wajah ini punya pengaturan sendiri, geserannya menambah yang umum.
            if b.face == 0 && f.faces.iter().any(|o| o.face == *id) {
                let own = f.face(*id);
                let mut sum = b.clone();
                for d in Beauty::DIALS {
                    let v = if own.any(&[d.0]) { d.3(&own) } else { d.3(b) };
                    d.4(&mut sum, v);
                }
                (sum.lip, sum.blush, sum.shadow) = (own.lip.or(b.lip), own.blush.or(b.blush), own.shadow.or(b.shadow));
                face(&mut cv, &sum, pts);
            } else if b.face == 0 || !f.faces.iter().any(|o| o.face == 0) {
                face(&mut cv, b, pts);
            }
        }
    }
    // Kuas bentuk, ditambahkan satu per satu.
    if !f.pushes.is_empty() {
        let (cx, cy) = f.pushes.iter().fold((0.0, 0.0), |s, p| (s.0 + p.x * a, s.1 + p.y));
        let m = f.pushes.len() as f32;
        let go = moved(then, now, a, cx / m, cy / m);
        for p in &f.pushes {
            let (mut c, mut r, mut v) = ([p.x * a, p.y], p.r, [p.dx * a, p.dy]);
            if let Some(go) = &go {
                let e = go(add(c, v));
                let q = go([c[0] + r, c[1]]);
                c = go(c);
                v = sub(e, c);
                r = len(sub(q, c));
            }
            let k = h as f32;
            let lim = |x: f32, n: usize| (x * k).clamp(0.0, n as f32) as usize;
            for y in lim(c[1] - r, h)..lim(c[1] + r + 1.0 / k, h) {
                for x in lim(c[0] - r, w)..lim(c[0] + r + 1.0 / k, w) {
                    let d = sub([(x as f32 + 0.5) / k, (y as f32 + 0.5) / k], c);
                    let g = (1.0 - (len(d) / r).powi(2)).max(0.0).powi(2);
                    let o = &mut cv.warp[y * w + x];
                    *o = [o[0] - v[0] * g - d[0] * p.k * g, o[1] - v[1] * g - d[1] * p.k * g];
                }
            }
        }
    }
    if f.needs_matte()
        && let Some(t) = matte.and_then(|m| torso(m, a))
    {
        let head = now.iter().map(|f| f.bounds()).map(|b| (b[3] - b[1]) * 1.25).reduce(f32::max);
        let base = std::mem::take(&mut cv.warp);
        let k = h as f32;
        let at = |p: P| -> P {
            let (x, y) = ((p[0] * k - 0.5).clamp(0.0, w as f32 - 1.0), (p[1] * k - 0.5).clamp(0.0, h as f32 - 1.0));
            let (i, j, u, v) = (x as usize, y as usize, x.fract(), y.fract());
            let g = |i: usize, j: usize| base[j.min(h - 1) * w + i.min(w - 1)];
            std::array::from_fn(|c| (g(i, j)[c] * (1.0 - u) + g(i + 1, j)[c] * u) * (1.0 - v) + (g(i, j + 1)[c] * (1.0 - u) + g(i + 1, j + 1)[c] * u) * v)
        };
        cv.warp = (0..n)
            .into_par_iter()
            .map(|i| {
                let p = [((i % w) as f32 + 0.5) / k, ((i / w) as f32 + 0.5) / k];
                let d = body(&f.body, &t, head, p[0], p[1]);
                add(d, at(add(p, d)))
            })
            .collect();
    }
    let cut = f.paint.as_ref().filter(|p| !p.is_empty()).map(|p| {
        let cells: Vec<f32> = p.cells().iter().map(|v| (*v as f32 + 1.0) / 2.0).collect();
        let (pw, ph) = (p.w as usize, p.h as usize);
        let cells = blur(&cells, pw, ph, 1);
        let tr = Tracker { id: 0, name: String::new(), samples: p.track.clone() };
        // Objek yang bergerak: baca kisi di tempat objek itu berada saat disapu.
        let (from, to) = (tr.at(p.at), tr.at(time));
        (0..n)
            .into_par_iter()
            .map(|i| {
                let (mut x, mut y) = (((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32);
                if let (Some(f), Some(t)) = (from, to) {
                    let s = (f.scale / t.scale.max(0.05)).clamp(0.1, 10.0);
                    (x, y) = (f.x + (x - t.x) * s, f.y + (y - t.y) * s);
                }
                let (x, y) = (x * pw as f32 - 0.5, y * ph as f32 - 0.5);
                if x < -1.0 || y < -1.0 || x > pw as f32 || y > ph as f32 {
                    return 0.0;
                }
                let (i, j) = (x.max(0.0) as usize, y.max(0.0) as usize);
                let (u, v) = ((x - i as f32).clamp(0.0, 1.0), (y - j as f32).clamp(0.0, 1.0));
                let g = |i: usize, j: usize| cells[j.min(ph - 1) * pw + i.min(pw - 1)];
                ((g(i, j) * (1.0 - u) + g(i + 1, j) * u) * (1.0 - v) + (g(i, j + 1) * (1.0 - u) + g(i + 1, j + 1) * u) * v) * 2.0 - 1.0
            })
            .collect::<Vec<f32>>()
    });
    let byte = |v: &[[f32; 4]]| v.iter().flatten().map(|v| (v * 255.0 + 0.5) as u8).collect();
    let warp = cv.warp.par_iter().enumerate().map(|(i, d)| [half(d[0] / a), half(d[1]), half(cut.as_ref().map_or(0.0, |c| c[i])), 0]).collect();
    static ID: AtomicU64 = AtomicU64::new(1);
    Maps { id: ID.fetch_add(1, Relaxed), w: w as u32, h: h as u32, warp, tint: byte(&cv.tint), touch: byte(&cv.touch) }
}

/// Peta terakhir tiap klip, supaya gambar yang sama tidak dihitung dua kali.
#[derive(Default)]
pub struct Rupa {
    last: HashMap<u64, (Figure, (u64, i64, i64), Arc<Maps>, u64)>,
    clock: u64,
}
impl Rupa {
    /// `faces` boleh kosong selama analisis wajah belum selesai.
    pub fn get(&mut self, clip: u64, f: &Figure, m: &Media, time: Ticks, faces: Option<&Arc<Faces>>, matte: Option<&Frame>) -> Option<Arc<Maps>> {
        if f.is_empty() {
            return None;
        }
        self.clock += 1;
        let need = f.needs_faces() || (f.needs_matte() && faces.is_some());
        let moving = (need && m.kind == MediaKind::Video) || f.paint.as_ref().is_some_and(|p| !p.track.is_empty());
        // Tiap frame sumber punya wajahnya sendiri.
        let step = if moving { (secs(time) * m.fps.max(1.0) + 1e-3).floor() as i64 } else { 0 };
        let key = (matte.filter(|_| f.needs_matte()).map_or(0, |m| m.id), step, faces.map_or(-1, |f| f.frames.len() as i64));
        if let Some(e) = self.last.get_mut(&clip)
            && e.1 == key
            && e.0 == *f
        {
            e.3 = self.clock;
            return Some(e.2.clone());
        }
        let at = |t: Ticks| faces.filter(|_| need).map_or(vec![], |f| f.at(t));
        let time = if moving { ticks(step as f64 / m.fps.max(1.0)) } else { time };
        let a = m.width.max(1) as f32 / m.height.max(1) as f32;
        let r = Arc::new(build(f, a, &at(time), &if f.pushes.is_empty() { vec![] } else { at(f.push_at) }, matte, time));
        let c = self.clock;
        self.last.insert(clip, (f.clone(), key, r.clone(), c));
        self.last.retain(|_, e| e.3 + 240 > c);
        Some(r)
    }
}

/// Isi daerah sewarna di sekitar sapuan (kuas cepat): menyebar dari titik yang disapu
/// sampai warnanya berubah jelas. Mengembalikan sel yang terkena.
pub fn grow(f: &Frame, w: usize, h: usize, seeds: &[usize]) -> Vec<bool> {
    let px = |i: usize| -> [f32; 3] {
        let (x, y) = (((i % w) as f32 + 0.5) / w as f32 * f.w as f32, ((i / w) as f32 + 0.5) / h as f32 * f.h as f32);
        let k = (y as usize).min(f.h as usize - 1) * f.w as usize + (x as usize).min(f.w as usize - 1);
        std::array::from_fn(|c| f.data[k * 4 + c] as f32)
    };
    let mut out = vec![false; w * h];
    if seeds.is_empty() {
        return out;
    }
    // Beberapa warna wakil dari sapuan.
    let mut reps: Vec<[f32; 3]> = vec![];
    let dist = |a: &[f32; 3], b: &[f32; 3]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    for s in seeds.iter().step_by((seeds.len() / 200).max(1)) {
        let c = px(*s);
        if reps.len() < 24 && reps.iter().all(|r| dist(r, &c) > 26.0) {
            reps.push(c);
        }
    }
    let mut todo: Vec<usize> = seeds.to_vec();
    seeds.iter().for_each(|s| out[*s] = true);
    while let Some(i) = todo.pop() {
        let here = px(i);
        let (x, y) = (i % w, i / w);
        for j in [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (y + 1 < h).then(|| i + w)].into_iter().flatten() {
            if !out[j] {
                let c = px(j);
                if dist(&here, &c) < 22.0 && reps.iter().any(|r| dist(r, &c) < 34.0) {
                    out[j] = true;
                    todo.push(j);
                }
            }
        }
    }
    out
}
