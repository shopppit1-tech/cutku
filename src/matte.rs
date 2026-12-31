//! Hapus latar belakang secara lokal dengan MODNet (Apache-2.0).
//! Hasilnya berupa deretan gambar alfa di cache; file asli tidak berubah.
use crate::media::{Asset, Frame, Library, ReelWriter};
use anyhow::{Context, Result, anyhow, bail};
use rayon::prelude::*;
use std::path::PathBuf;
use std::sync::Arc;
use tract_onnx::prelude::*;

pub fn model_path() -> Option<PathBuf> {
    crate::tools::find("models", "modnet.onnx")
}

type Plan = Arc<TypedRunnableModel>;

/// Ukuran masukan: sisi panjang 512, kelipatan 32.
fn input_size(w: u32, h: u32) -> (usize, usize) {
    let k = 512.0 / w.max(h) as f32;
    let e = |v: u32| (((v as f32 * k / 32.0).round() as usize) * 32).max(64);
    (e(w), e(h))
}
fn load(w: usize, h: usize) -> Result<Plan> {
    let p = model_path().ok_or_else(|| anyhow!("Model hapus latar tidak ditemukan. Pasang ulang CutKu."))?;
    tract_onnx::onnx()
        .model_for_path(p)
        .context("Model hapus latar rusak")?
        .with_input_fact(0, f32::fact([1, 3, h, w]).into())?
        .into_optimized()?
        .into_runnable()
}

fn infer(plan: &Plan, f: &Frame, w: usize, h: usize) -> Result<Vec<u8>> {
    let (fw, fh) = (f.w as usize, f.h as usize);
    let mut t = Tensor::zero::<f32>(&[1, 3, h, w])?;
    {
        let mut v = t.to_plain_array_view_mut::<f32>()?;
        for y in 0..h {
            for x in 0..w {
                // Rata-rata 2x2 sampel cukup untuk pengecilan 960 -> 512.
                let sx = (x as f32 + 0.5) * fw as f32 / w as f32 - 0.5;
                let sy = (y as f32 + 0.5) * fh as f32 / h as f32 - 0.5;
                let (x0, y0) = (sx.max(0.0) as usize, sy.max(0.0) as usize);
                let (x1, y1) = ((x0 + 1).min(fw - 1), (y0 + 1).min(fh - 1));
                for c in 0..3 {
                    let g = |x: usize, y: usize| f.data[(y * fw + x) * 4 + c] as f32;
                    v[[0, c, y, x]] = (g(x0, y0) + g(x1, y0) + g(x0, y1) + g(x1, y1)) / 510.0 - 1.0;
                }
            }
        }
    }
    let out = plan.run(tvec!(t.into()))?;
    let a = out[0].to_plain_array_view::<f32>()?;
    Ok(a.iter().map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8).collect())
}

pub fn start(lib: &Arc<Library>, a: &Arc<Asset>) {
    if a.matte.read().unwrap().is_some() {
        return;
    }
    if a.media.kind == crate::model::MediaKind::Audio {
        return;
    }
    lib.job(a, "matte", format!("Hapus latar {}", a.media.name), |l, a, j| {
        if a.media.kind == crate::model::MediaKind::Image {
            l.wait_ready(a, &j.cancel)?;
            let f = a.image.read().unwrap().clone().ok_or_else(|| anyhow!("Gambar belum siap"))?;
            let (w, h) = input_size(f.w, f.h);
            let m = infer(&load(w, h)?, &f, w, h)?;
            let mut jpg = vec![];
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 95).encode(&m, w as u32, h as u32, image::ExtendedColorType::L8)?;
            let reel = l.new_reel(a, "matte", 1.0);
            let mut wr = ReelWriter::new(reel.clone())?;
            wr.push(&jpg)?;
            wr.finish()?;
            *a.matte.write().unwrap() = Some(reel);
            return Ok(());
        }
        let src = l.wait_proxy(a, &j.cancel)?;
        let (w, h) = input_size(a.media.width, a.media.height);
        let plan = load(w, h)?;
        let reel = l.new_reel(a, "matte", src.fps);
        let mut wr = ReelWriter::new(reel.clone())?;
        // Untuk 50/60 fps, satu alfa dipakai dua frame.
        let every = if src.fps > 40.0 { 2 } else { 1 };
        let n = src.len();
        let picks: Vec<usize> = (0..n).step_by(every).collect();
        let mut prev: Option<Vec<u8>> = None;
        for group in picks.chunks(rayon::current_num_threads().clamp(2, 12)) {
            if j.cancelled() {
                bail!("Dibatalkan");
            }
            let out: Result<Vec<Vec<u8>>> = group.par_iter().map(|&i| infer(&plan, &src.decode(i)?, w, h)).collect();
            for (k, mut m) in out?.into_iter().enumerate() {
                // Redam kedipan kecil antar-frame, tetapi biarkan gerakan besar.
                if let Some(p) = &prev {
                    for (a, b) in m.iter_mut().zip(p) {
                        if a.abs_diff(*b) < 48 {
                            *a = ((*a as u16 * 2 + *b as u16) / 3) as u8;
                        }
                    }
                }
                let mut jpg = vec![];
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90).encode(&m, w as u32, h as u32, image::ExtendedColorType::L8)?;
                for r in 0..every {
                    if group[k] + r < n {
                        wr.push(&jpg)?;
                    }
                }
                prev = Some(m);
            }
            j.set(reel.len() as f32 / n as f32);
        }
        wr.finish()?;
        *a.matte.write().unwrap() = Some(reel);
        Ok(())
    });
}

/// Jalur subjek untuk bingkai otomatis: (waktu sumber, x, y) 0..1 di gambar sumber.
/// Orang dicari dengan model yang sama; tanpa orang, dipakai bagian yang bergerak.
pub fn subject(lib: &Arc<Library>, a: &Arc<Asset>, range: (crate::model::Ticks, crate::model::Ticks), cancel: &std::sync::atomic::AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<Vec<(crate::model::Ticks, f32, f32)>> {
    let r = lib.wait_proxy(a, cancel)?;
    let (from, to) = (r.index(range.0).min(r.len() - 1), r.index(range.1).min(r.len()).max(1));
    let every = ((r.fps * 0.4) as usize).max(1);
    let picks: Vec<usize> = (from..to.max(from + 1)).step_by(every).collect();
    let (w, h) = input_size(a.media.width, a.media.height);
    let plan = load(w, h)?;
    let done = std::sync::atomic::AtomicUsize::new(0);
    let center = |v: &[f32], w: usize| {
        let (mut s, mut x, mut y) = (0f32, 0f32, 0f32);
        let h = v.len() / w;
        for (i, m) in v.iter().enumerate() {
            s += m;
            x += m * ((i % w) as f32 + 0.5) / w as f32;
            y += m * ((i / w) as f32 + 0.5) / h as f32;
        }
        (s / v.len() as f32, x / s.max(1e-6), y / s.max(1e-6))
    };
    let raw: Result<Vec<Option<(f32, f32)>>> = picks
        .par_iter()
        .map(|&i| {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                bail!("Dibatalkan");
            }
            let f = r.decode(i)?;
            let m: Vec<f32> = infer(&plan, &f, w, h)?.iter().map(|v| if *v > 128 { 1.0 } else { 0.0 }).collect();
            let mut c = center(&m, w);
            if !(0.008..0.85).contains(&c.0) {
                // Selisih dengan frame berikutnya, diperkecil 8x.
                let g = r.decode((i + 2).min(r.len() - 1))?;
                let gw = f.w as usize / 8;
                let v: Vec<f32> = (0..gw * (f.h as usize / 8))
                    .map(|k| {
                        let p = ((k / gw) * 8 * f.w as usize + (k % gw) * 8) * 4;
                        let d: i32 = (0..3).map(|q| (f.data[p + q] as i32 - g.data[p + q] as i32).abs()).sum();
                        if d > 60 { d as f32 } else { 0.0 }
                    })
                    .collect();
                c = center(&v, gw);
                c.0 = if c.0 > 0.3 { 0.5 } else { 0.0 };
            }
            progress(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as f32 / picks.len() as f32);
            Ok((c.0 > 0.0).then_some((c.1, c.2)))
        })
        .collect();
    let raw = raw?;
    // Yang kosong mengikuti temuan terdekat.
    let near = |i: usize| (0..raw.len()).find_map(|d| i.checked_sub(d).and_then(|j| raw[j]).or_else(|| raw.get(i + d).copied().flatten()));
    let full: Vec<(f32, f32)> = (0..raw.len()).map(|i| near(i).unwrap_or((0.5, 0.5))).collect();
    // Dihaluskan supaya kamera tidak gelisah.
    Ok(picks
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let (mut x, mut y, mut s) = (0.0, 0.0, 0.0);
            for (j, v) in full.iter().enumerate() {
                let k = (-0.5 * ((j as f32 - i as f32) / 1.1).powi(2)).exp();
                x += v.0 * k;
                y += v.1 * k;
                s += k;
            }
            (r.time(*f), x / s, y / s)
        })
        .collect())
}
