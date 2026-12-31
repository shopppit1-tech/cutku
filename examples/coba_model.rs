//! Alat periksa: cari wajah di satu gambar dan tandai titiknya.
//! Pemakaian: cargo run --example coba_model -- gambar.png hasil.png
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let [_, from, to] = &a[..] else { anyhow::bail!("Pemakaian: coba_model gambar.png hasil.png") };
    let f = cutku::media::load_image(std::path::Path::new(from), 2048)?;
    let t = std::time::Instant::now();
    let finder = cutku::wajah::Finder::new(f.w, f.h)?;
    println!("menyiapkan {} ms", t.elapsed().as_millis());
    let t = std::time::Instant::now();
    let v = finder.picture(&f)?;
    println!("{} wajah, {} ms", v.len(), t.elapsed().as_millis());
    let mut i = image::RgbaImage::from_raw(f.w, f.h, f.data.to_vec()).unwrap();
    for w in &v {
        println!("wajah {} {:?}", w.id, w.bounds());
        for (n, p) in w.pts.iter().enumerate() {
            let (x, y) = ((p[0] * f.w as f32) as i32, (p[1] * f.h as f32) as i32);
            // Mata, bibir, dan garis luar diberi warna berbeda supaya mudah diperiksa.
            let c = match n {
                33 | 133 | 159 | 145 | 263 | 362 | 386 | 374 => [255, 0, 0, 255],
                61 | 291 | 0 | 17 | 13 | 14 => [0, 0, 255, 255],
                10 | 152 | 234 | 454 => [255, 255, 0, 255],
                _ => [0, 255, 0, 255],
            };
            let r = if c == [0, 255, 0, 255] { 0 } else { 2 };
            for (dx, dy) in (-r..=r).flat_map(|a| (-r..=r).map(move |b| (a, b))) {
                if let Some(q) = i.get_pixel_mut_checked((x + dx) as u32, (y + dy) as u32) {
                    *q = image::Rgba(c);
                }
            }
        }
    }
    i.save(to)?;
    Ok(())
}
