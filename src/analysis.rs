//! Analisis lokal: bagian hening, gerak kamera (stabilisasi), dan pelacakan objek.
use crate::media::{Asset, Frame, Library, Pcm, Reel};
use crate::model::*;
use anyhow::{Result, bail};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::*};

pub fn silences(p: &Pcm, threshold_db: f32, min: Ticks) -> Vec<(Ticks, Ticks)> {
    const W: usize = 960; // 20 ms
    let thr = 10f32.powf(threshold_db / 20.0);
    let quiet: Vec<bool> = p
        .samples()
        .par_chunks(W * 2)
        .map(|c| {
            let s: f32 = c.iter().map(|v| (*v as f32 / 32768.0).powi(2)).sum();
            (s / c.len() as f32).sqrt() < thr
        })
        .collect();
    let mut out = vec![];
    let mut from = None;
    for (i, q) in quiet.iter().copied().chain([false]).enumerate() {
        match (q, from) {
            (true, None) => from = Some(i),
            (false, Some(a)) => {
                let t = |i: usize| (i * W).min(p.len()) as i64 * TICKS_PER_SAMPLE;
                if t(i) - t(a) >= min {
                    out.push((t(a), t(i)));
                }
                from = None;
            }
            _ => {}
        }
    }
    out
}

// ---------- Aliran optik ----------

#[derive(Clone)]
struct Gray {
    w: usize,
    h: usize,
    d: Vec<f32>,
}
impl Gray {
    fn from(f: &Frame) -> Gray {
        // Setengah ukuran proxy sudah cukup dan jauh lebih cepat.
        let (w, h) = (f.w as usize / 2, f.h as usize / 2);
        let sw = f.w as usize;
        let mut d = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut s = 0u32;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let i = ((y * 2 + dy) * sw + x * 2 + dx) * 4;
                    s += f.data[i] as u32 * 54 + f.data[i + 1] as u32 * 183 + f.data[i + 2] as u32 * 19;
                }
                d[y * w + x] = s as f32 / 1024.0;
            }
        }
        Gray { w, h, d }
    }
    fn half(&self) -> Gray {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut d = vec![0f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = y * 2 * self.w + x * 2;
                d[y * w + x] = (self.d[i] + self.d[i + 1] + self.d[i + self.w] + self.d[i + self.w + 1]) * 0.25;
            }
        }
        Gray { w, h, d }
    }
    #[inline]
    fn at(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, self.w as f32 - 1.001);
        let y = y.clamp(0.0, self.h as f32 - 1.001);
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let i = yi * self.w + xi;
        let (a, b) = (self.d[i] + (self.d[i + 1] - self.d[i]) * fx, self.d[i + self.w] + (self.d[i + self.w + 1] - self.d[i + self.w]) * fx);
        a + (b - a) * fy
    }
}
struct Pyramid(Vec<Gray>);
impl Pyramid {
    fn new(f: &Frame) -> Pyramid {
        let mut v = vec![Gray::from(f)];
        while v.len() < 4 && v.last().unwrap().w.min(v.last().unwrap().h) > 48 {
            v.push(v.last().unwrap().half());
        }
        Pyramid(v)
    }
}
type P2 = (f32, f32);

/// Sudut terkuat di tiap petak `gx`x`gy` dalam kotak.
fn corners(g: &Gray, x0: usize, y0: usize, x1: usize, y1: usize, gx: usize, gy: usize) -> Vec<P2> {
    let mut out = vec![];
    let step = ((x1.saturating_sub(x0) * y1.saturating_sub(y0)) as f32 / 8000.0).sqrt().ceil().max(1.0) as usize;
    for cy in 0..gy {
        for cx in 0..gx {
            let (ax, bx) = (x0 + (x1 - x0) * cx / gx, x0 + (x1 - x0) * (cx + 1) / gx);
            let (ay, by) = (y0 + (y1 - y0) * cy / gy, y0 + (y1 - y0) * (cy + 1) / gy);
            let mut best = (0f32, 0, 0);
            for y in (ay.max(5)..by.min(g.h.saturating_sub(5))).step_by(step) {
                for x in (ax.max(5)..bx.min(g.w.saturating_sub(5))).step_by(step) {
                    let (mut a, mut b, mut c) = (0f32, 0f32, 0f32);
                    for j in y - 3..=y + 3 {
                        for i in x - 3..=x + 3 {
                            let k = j * g.w + i;
                            let (dx, dy) = (g.d[k + 1] - g.d[k - 1], g.d[k + g.w] - g.d[k - g.w]);
                            a += dx * dx;
                            b += dx * dy;
                            c += dy * dy;
                        }
                    }
                    let e = (a + c) / 2.0 - (((a - c) / 2.0).powi(2) + b * b).sqrt();
                    if e > best.0 {
                        best = (e, x, y);
                    }
                }
            }
            if best.0 > 400.0 {
                out.push((best.1 as f32, best.2 as f32));
            }
        }
    }
    out
}

/// Lucas-Kanade bertingkat untuk satu titik.
fn flow(a: &Pyramid, b: &Pyramid, p: P2, r: i32) -> Option<P2> {
    let (mut dx, mut dy) = (0f32, 0f32);
    for l in (0..a.0.len()).rev() {
        let (ga, gb) = (&a.0[l], &b.0[l]);
        let k = 1.0 / (1 << l) as f32;
        let (px, py) = ((p.0 + 0.5) * k - 0.5, (p.1 + 0.5) * k - 0.5);
        let n = ((2 * r + 1) * (2 * r + 1)) as usize;
        let mut w = Vec::with_capacity(n);
        let (mut xx, mut xy, mut yy) = (0f32, 0f32, 0f32);
        for j in -r..=r {
            for i in -r..=r {
                let (x, y) = (px + i as f32, py + j as f32);
                let (gx, gy) = ((ga.at(x + 1.0, y) - ga.at(x - 1.0, y)) * 0.5, (ga.at(x, y + 1.0) - ga.at(x, y - 1.0)) * 0.5);
                xx += gx * gx;
                xy += gx * gy;
                yy += gy * gy;
                w.push((i as f32, j as f32, ga.at(x, y), gx, gy));
            }
        }
        let det = xx * yy - xy * xy;
        if det < 1e-3 * n as f32 {
            if l == 0 {
                return None;
            }
            dx *= 2.0;
            dy *= 2.0;
            continue;
        }
        for _ in 0..12 {
            let (mut bx, mut by) = (0f32, 0f32);
            for (i, j, v, gx, gy) in &w {
                let e = v - gb.at(px + dx + i, py + dy + j);
                bx += e * gx;
                by += e * gy;
            }
            let (ux, uy) = ((yy * bx - xy * by) / det, (xx * by - xy * bx) / det);
            dx += ux;
            dy += uy;
            if ux * ux + uy * uy < 0.0004 {
                break;
            }
        }
        if l > 0 {
            dx *= 2.0;
            dy *= 2.0;
        }
    }
    let q = (p.0 + dx, p.1 + dy);
    let g = &a.0[0];
    (dx.is_finite() && dy.is_finite() && q.0 >= 0.0 && q.1 >= 0.0 && q.0 < g.w as f32 && q.1 < g.h as f32).then_some(q)
}

/// Similaritas (a, b, tx, ty): x' = a x - b y + tx, y' = b x + a y + ty.
fn similarity(m: &[(P2, P2)]) -> Option<[f32; 4]> {
    let n = m.len() as f32;
    if m.len() < 2 {
        return None;
    }
    let (mut cx, mut cy, mut dx, mut dy) = (0f32, 0f32, 0f32, 0f32);
    for (p, q) in m {
        cx += p.0 / n;
        cy += p.1 / n;
        dx += q.0 / n;
        dy += q.1 / n;
    }
    let (mut s, mut a, mut b) = (0f32, 0f32, 0f32);
    for (p, q) in m {
        let (x, y, u, v) = (p.0 - cx, p.1 - cy, q.0 - dx, q.1 - dy);
        s += x * x + y * y;
        a += x * u + y * v;
        b += x * v - y * u;
    }
    if s < 1e-3 {
        return None;
    }
    (a, b) = (a / s, b / s);
    Some([a, b, dx - a * cx + b * cy, dy - b * cx - a * cy])
}
fn residual(t: &[f32; 4], m: &(P2, P2)) -> f32 {
    let (x, y) = m.0;
    ((t[0] * x - t[1] * y + t[2] - m.1.0).powi(2) + (t[1] * x + t[0] * y + t[3] - m.1.1).powi(2)).sqrt()
}
/// RANSAC: gerak terbanyak menang, objek yang bergerak sendiri diabaikan.
fn robust(m: &[(P2, P2)], tol: f32) -> Option<([f32; 4], usize)> {
    if m.len() < 3 {
        return None;
    }
    let mut rng = 0x9E37_79B9u32;
    let mut next = |n: usize| {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        rng as usize % n
    };
    let mut best: Vec<(P2, P2)> = vec![];
    for _ in 0..80 {
        let (i, j) = (next(m.len()), next(m.len()));
        if i == j {
            continue;
        }
        if let Some(t) = similarity(&[m[i], m[j]]) {
            let v: Vec<_> = m.iter().filter(|x| residual(&t, x) < tol).copied().collect();
            if v.len() > best.len() {
                best = v;
            }
        }
    }
    similarity(&best).map(|t| (t, best.len()))
}

// ---------- Stabilisasi ----------

/// Jejak gerak kamera: x, y (bagian lebar/tinggi), sudut, log skala.
#[derive(Clone, Serialize, Deserialize)]
pub struct Motion {
    pub fps: f64,
    pub path: Vec<[f32; 4]>,
}
impl Motion {
    /// Koreksi pada waktu sumber: geser x, y, sudut, skala (termasuk zoom penutup tepi).
    pub fn correction(&self, t: Ticks, strength: f32) -> [f32; 4] {
        let zoom = 1.0 + 0.25 * strength;
        let n = self.path.len();
        if n == 0 || strength <= 0.0 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let i = ((secs(t.max(0)) * self.fps + 1e-3) as usize).min(n - 1);
        let sigma = (0.3 + 0.9 * strength) * self.fps as f32;
        let r = (sigma * 2.5) as usize;
        // Jendela simetris supaya jalur tidak melenceng di awal dan akhir.
        let r = r.min(i).min(n - 1 - i);
        let (mut s, mut w) = ([0f32; 4], 0f32);
        for (j, p) in self.path[i - r..=i + r].iter().enumerate() {
            let d = (j as f32 - r as f32) / sigma;
            let k = (-0.5 * d * d).exp();
            w += k;
            for c in 0..4 {
                s[c] += p[c] * k;
            }
        }
        let d: Vec<f32> = (0..4).map(|c| s[c] / w - self.path[i][c]).collect();
        let m = (zoom - 1.0) / 2.0;
        [d[0].clamp(-m * 0.75, m * 0.75), d[1].clamp(-m * 0.75, m * 0.75), d[2].clamp(-m * 0.28, m * 0.28), zoom * d[3].clamp(-m * 0.2, m * 0.2).exp()]
    }
}

pub fn measure_motion(reel: &Reel, tick: &(dyn Fn(usize) -> bool + Sync)) -> Result<Motion> {
    let n = reel.len();
    if n < 2 {
        bail!("Video terlalu pendek");
    }
    const CHUNK: usize = 24;
    let done = AtomicUsize::new(0);
    let parts: Result<Vec<Vec<[f32; 4]>>> = (0..n.div_ceil(CHUNK))
        .into_par_iter()
        .map(|c| {
            let (from, to) = (c * CHUNK, ((c + 1) * CHUNK).min(n));
            let mut prev = Pyramid::new(&reel.decode(from.saturating_sub(1))?);
            let mut v = vec![];
            for i in from..to {
                if i == 0 {
                    v.push([0.0; 4]);
                    continue;
                }
                let cur = Pyramid::new(&reel.decode(i)?);
                let g = &prev.0[0];
                let (w, h) = (g.w as f32, g.h as f32);
                let m: Vec<_> = corners(g, 0, 0, g.w, g.h, 12, 8)
                    .into_iter()
                    .filter_map(|p| {
                        let q = flow(&prev, &cur, p, 7)?;
                        let b = flow(&cur, &prev, q, 7)?;
                        ((b.0 - p.0).powi(2) + (b.1 - p.1).powi(2) < 1.0).then_some((p, q))
                    })
                    .map(|(p, q)| ((p.0 - w / 2.0, p.1 - h / 2.0), (q.0 - w / 2.0, q.1 - h / 2.0)))
                    .collect();
                // Pergantian adegan atau gambar polos: anggap kamera diam.
                v.push(match robust(&m, 1.5) {
                    Some((t, k)) if k >= 6 && k * 3 > m.len() && t[2].abs() < w * 0.3 && t[3].abs() < h * 0.3 => {
                        [t[2] / w, t[3] / h, t[1].atan2(t[0]), (t[0] * t[0] + t[1] * t[1]).sqrt().max(0.01).ln()]
                    }
                    _ => [0.0; 4],
                });
                prev = cur;
                if !tick(done.fetch_add(1, Relaxed)) {
                    bail!("Dibatalkan");
                }
            }
            Ok(v)
        })
        .collect();
    let mut acc = [0f64; 4];
    let path = parts?
        .into_iter()
        .flatten()
        .map(|s| {
            for c in 0..4 {
                acc[c] += s[c] as f64;
            }
            acc.map(|v| v as f32)
        })
        .collect();
    Ok(Motion { fps: reel.fps, path })
}

pub fn stabilize(lib: &Arc<Library>, a: &Arc<Asset>) {
    if a.media.kind != MediaKind::Video || a.motion.read().unwrap().is_some() {
        return;
    }
    lib.job(a, "motion", format!("Stabilisasi {}", a.media.name), |l, a, j| {
        let r = l.wait_proxy(a, &j.cancel)?;
        let n = r.len() as f32;
        let m = measure_motion(&r, &|i| {
            j.set(i as f32 / n);
            !j.cancelled()
        })?;
        std::fs::write(l.file(&a.key, "motion.json"), serde_json::to_vec(&m)?)?;
        *a.motion.write().unwrap() = Some(Arc::new(m));
        Ok(())
    });
}

// ---------- Pelacakan objek ----------

/// Tambalan 24x24 yang dinormalkan, untuk mengecek apakah objeknya masih sama.
fn patch(g: &Gray, x: f32, y: f32, w: f32, h: f32) -> Vec<f32> {
    const N: usize = 24;
    let mut v: Vec<f32> = (0..N * N).map(|i| g.at(x + ((i % N) as f32 + 0.5) / N as f32 * w - w / 2.0, y + ((i / N) as f32 + 0.5) / N as f32 * h - h / 2.0)).collect();
    let m = v.iter().sum::<f32>() / v.len() as f32;
    let s = v.iter().map(|x| (x - m).powi(2)).sum::<f32>().sqrt().max(1e-3);
    v.iter_mut().for_each(|x| *x = (*x - m) / s);
    v
}
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Lacak kotak (pusat dan ukuran 0..1 dari gambar sumber) dari frame `start` ke arah `dir`.
fn follow(reel: &Reel, start: usize, end: usize, bx: [f32; 4], tick: &dyn Fn() -> bool) -> Result<Vec<TrackSample>> {
    let mut prev = Pyramid::new(&reel.decode(start)?);
    let (w, h) = (prev.0[0].w as f32, prev.0[0].h as f32);
    let (mut x, mut y, bw, bh) = (bx[0] * w, bx[1] * h, (bx[2] * w).max(12.0), (bx[3] * h).max(12.0));
    let mut scale = 1f32;
    let first = patch(&prev.0[0], x, y, bw, bh);
    let mut out = vec![];
    let mut i = start;
    while i != end {
        if !tick() {
            bail!("Dibatalkan");
        }
        i = if end > start { i + 1 } else { i - 1 };
        let cur = Pyramid::new(&reel.decode(i)?);
        let g = &prev.0[0];
        let (hw, hh) = (bw * scale / 2.0, bh * scale / 2.0);
        let c = |v: f32, m: usize| v.clamp(0.0, m as f32) as usize;
        let pts = corners(g, c(x - hw, g.w), c(y - hh, g.h), c(x + hw, g.w), c(y + hh, g.h), 7, 7);
        let m: Vec<(P2, P2)> = pts
            .into_iter()
            .filter_map(|p| {
                let q = flow(&prev, &cur, p, 6)?;
                let b = flow(&cur, &prev, q, 6)?;
                ((b.0 - p.0).powi(2) + (b.1 - p.1).powi(2) < 1.0).then_some(((p.0 - x, p.1 - y), (q.0 - x, q.1 - y)))
            })
            .collect();
        let (mut nx, mut ny, mut ns) = (x, y, scale);
        if let Some((t, k)) = robust(&m, 1.5)
            && k >= 4
        {
            nx += t[2];
            ny += t[3];
            ns *= (t[0] * t[0] + t[1] * t[1]).sqrt().clamp(0.9, 1.1);
        }
        // Betulkan pergeseran kecil yang menumpuk dengan membandingkan ke tambalan awal.
        let g = &cur.0[0];
        let mut best = (f32::MIN, nx, ny);
        let reach = if m.len() < 4 { 12 } else { 3 };
        for step in [if reach > 3 { 2.0 } else { 1.0 }, 0.5, 0.25] {
            let (cx, cy) = (best.1, best.2);
            let n = if step >= 1.0 { reach as f32 / step } else { 2.0 } as i32;
            for dy in -n..=n {
                for dx in -n..=n {
                    let (px, py) = (cx + dx as f32 * step, cy + dy as f32 * step);
                    let s = dot(&first, &patch(g, px, py, bw * ns, bh * ns));
                    if s > best.0 {
                        best = (s, px, py);
                    }
                }
            }
        }
        if best.0 > 0.6 {
            (nx, ny) = (best.1, best.2);
        } else if best.0 < 0.2 && m.len() < 4 {
            break; // Objek hilang.
        }
        (x, y, scale) = (nx, ny, ns.clamp(0.1, 10.0));
        if x < -hw || y < -hh || x > w + hw || y > h + hh {
            break;
        }
        out.push(TrackSample { t: reel.time(i), x: x / w, y: y / h, scale });
        prev = cur;
    }
    Ok(out)
}

/// Lacak ke dua arah dari `at` di dalam rentang sumber klip.
pub fn track(reel: &Reel, at: Ticks, range: (Ticks, Ticks), bx: [f32; 4], tick: &dyn Fn() -> bool) -> Result<Vec<TrackSample>> {
    let n = reel.len();
    if n < 2 {
        bail!("Video terlalu pendek");
    }
    let i = reel.index(at).min(n - 1);
    let (a, b) = (reel.index(range.0).min(i), reel.index(range.1).min(n - 1).max(i));
    let mut v = follow(reel, i, a, bx, tick)?;
    v.reverse();
    v.push(TrackSample { t: reel.time(i), x: bx[0], y: bx[1], scale: 1.0 });
    v.extend(follow(reel, i, b, bx, tick)?);
    if v.len() < 2 {
        bail!("Objek tidak bisa dilacak. Pilih bagian dengan detail yang lebih jelas.");
    }
    Ok(v)
}

// ---------- Pergantian adegan ----------

/// Cari sambungan keras: gambar berubah mendadak dibanding perubahan di sekitarnya.
pub fn scenes(lib: &Arc<Library>, a: &Arc<Asset>) {
    if a.media.kind != MediaKind::Video || a.scenes.read().unwrap().is_some() {
        return;
    }
    lib.job(a, "scenes", format!("Mencari adegan di {}", a.media.name), |l, a, j| {
        let r = l.wait_proxy(a, &j.cancel)?;
        let n = r.len();
        let done = AtomicUsize::new(0);
        const G: usize = 12;
        let sig: Result<Vec<Vec<f32>>> = (0..n)
            .into_par_iter()
            .map(|i| {
                if j.cancelled() {
                    bail!("Dibatalkan");
                }
                let f = r.decode(i)?;
                j.set(done.fetch_add(1, Relaxed) as f32 / n as f32);
                // Rata-rata warna 12x12 petak dari sebagian piksel.
                let (w, h) = (f.w as usize, f.h as usize);
                let mut s = vec![0f32; G * G * 3];
                for gy in 0..G {
                    for gx in 0..G {
                        let mut c = [0u32; 3];
                        for k in 0..36 {
                            let x = ((gx * 6 + k % 6) * w + w / 2) / (G * 6);
                            let y = ((gy * 6 + k / 6) * h + h / 2) / (G * 6);
                            let p = (y.min(h - 1) * w + x.min(w - 1)) * 4;
                            for (q, v) in c.iter_mut().enumerate() {
                                *v += f.data[p + q] as u32;
                            }
                        }
                        for (q, v) in c.iter().enumerate() {
                            s[(gy * G + gx) * 3 + q] = *v as f32 / (36.0 * 255.0);
                        }
                    }
                }
                Ok(s)
            })
            .collect();
        let sig = sig?;
        let d: Vec<f32> = (0..n).map(|i| if i == 0 { 0.0 } else { sig[i].iter().zip(&sig[i - 1]).map(|(a, b)| (a - b).abs()).sum::<f32>() / sig[i].len() as f32 }).collect();
        let mut v: Vec<Ticks> = vec![];
        for i in 1..n {
            let near = (i.saturating_sub(8)..(i + 9).min(n)).filter(|k| *k != i).map(|k| d[k]).sum::<f32>() / 16.0;
            if d[i] > 0.06 && d[i] > near * 4.0 + 0.02 && v.last().is_none_or(|t| r.time(i) - t > TPS / 3) {
                v.push(r.time(i));
            }
        }
        std::fs::write(l.file(&a.key, "scenes.json"), serde_json::to_vec(&v)?)?;
        *a.scenes.write().unwrap() = Some(Arc::new(v));
        Ok(())
    });
}
