//! Membuat assets/logo.png (ubin ikon) dan assets/cutku.ico dari logo milik pengguna
//! (assets/logo-asli.png). Jalankan: cargo run --example ikon
use image::{Rgba, RgbaImage, imageops};

fn main() {
    let src = image::open("assets/logo-asli.png").unwrap().into_rgb8();
    let bg = [8f32, 16.0, 25.0];
    // Emblem saja, tanpa tulisan di bawahnya; diperbesar dulu supaya tepinya halus.
    let part = imageops::crop_imm(&src, 168, 70, 310, 242).to_image();
    let big = imageops::resize(&part, 310 * 4, 242 * 4, imageops::FilterType::CatmullRom);
    let mut e = RgbaImage::new(big.width(), big.height());
    for (x, y, p) in big.enumerate_pixels() {
        let m = p.0.iter().copied().max().unwrap() as f32;
        let a = ((m - 60.0) / 60.0).clamp(0.0, 1.0);
        let c = [0, 1, 2].map(|i| ((p.0[i] as f32 - bg[i] * (1.0 - a)) / a.max(0.05)).clamp(0.0, 255.0) as u8);
        e.put_pixel(x, y, Rgba([c[0], c[1], c[2], (a * 255.0) as u8]));
    }
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in e.enumerate_pixels() {
        if p.0[3] > 200 {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    let e = imageops::crop_imm(&e, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    // Ubin gelap bersudut bulat dengan warna latar logo.
    const N: u32 = 1024;
    let mut tile = RgbaImage::new(N, N);
    let (r, m) = (N as f32 * 0.21, N as f32 * 0.02);
    for (x, y, p) in tile.enumerate_pixels_mut() {
        let h = N as f32 / 2.0;
        let q = |v: u32| ((v as f32 + 0.5 - h).abs() - (h - m - r)).max(0.0);
        let a = (r - q(x).hypot(q(y)) + 0.5).clamp(0.0, 1.0);
        *p = Rgba([bg[0] as u8, bg[1] as u8, bg[2] as u8, (a * 255.0) as u8]);
    }
    let w = (N as f32 * 0.80) as u32;
    let h = w * e.height() / e.width();
    let e = imageops::resize(&e, w, h, imageops::FilterType::Lanczos3);
    imageops::overlay(&mut tile, &e, ((N - w) / 2) as i64, ((N - h) / 2) as i64);
    let small = |n| imageops::resize(&tile, n, n, imageops::FilterType::Lanczos3);
    small(256).save("assets/logo.png").unwrap();

    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 256];
    let mut images = vec![];
    for n in sizes {
        let rgba = small(n).into_raw();
        let mut b = vec![];
        if n == 256 {
            RgbaImage::from_raw(n, n, rgba).unwrap().write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        } else {
            // Bitmap 32-bit, baris dari bawah, disusul topeng 1-bit.
            for v in [40u32, n, n * 2] {
                b.extend(v.to_le_bytes());
            }
            b.extend(1u16.to_le_bytes());
            b.extend(32u16.to_le_bytes());
            b.extend([0u8; 24]);
            for y in (0..n).rev() {
                for x in 0..n {
                    let i = ((y * n + x) * 4) as usize;
                    b.extend([rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
                }
            }
            b.extend(vec![0u8; (n.div_ceil(32) * 4 * n) as usize]);
        }
        images.push(b);
    }
    let mut f = vec![0u8, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len() as u32;
    for (n, b) in sizes.iter().zip(&images) {
        f.extend([*n as u8, *n as u8, 0, 0, 1, 0, 32, 0]);
        f.extend((b.len() as u32).to_le_bytes());
        f.extend(at.to_le_bytes());
        at += b.len() as u32;
    }
    f.extend(images.concat());
    std::fs::write("assets/cutku.ico", f).unwrap();
}
