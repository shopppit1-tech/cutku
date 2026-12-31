//! Wajah, tubuh, kuas, cahaya, dan gambar gabungan. Semua orang di sini digambar rumus.
mod common;
use cutku::commands::*;
use cutku::export::{Renderer, ensure_effects};
use cutku::media::Library;
use cutku::model::*;
use common::*;
use serde_json::{Value, json};
use std::sync::Arc;

fn go(e: &mut Editor, j: Value) -> Value {
    e.apply(&serde_json::from_value(j).unwrap(), &NoServices).unwrap()
}
const W: u32 = 1280;
fn shot(e: &Editor, l: &Arc<Library>, t: f64) -> Vec<u8> {
    let p = e.project().clone();
    ensure_effects(&p, l, &Default::default()).unwrap();
    let (w, h) = p.ratio.size(720);
    Renderer::new(&p, l, w, h).unwrap().still(ticks(t)).unwrap()
}
fn save(name: &str, b: &[u8]) {
    image::RgbaImage::from_raw(W, b.len() as u32 / 4 / W, b.to_vec()).unwrap().save(dir("wajah").join(format!("{name}.png"))).unwrap();
}
/// Rata-rata beda warna di dalam kotak.
fn diff(a: &[u8], b: &[u8], r: [u32; 4]) -> f64 {
    let (mut s, mut n) = (0u64, 0u64);
    for y in r[1]..r[3] {
        for x in r[0]..r[2] {
            let i = ((y * W + x) * 4) as usize;
            s += (0..3).map(|c| a[i + c].abs_diff(b[i + c]) as u64).sum::<u64>();
            n += 3;
        }
    }
    s as f64 / n as f64
}
const FAR: [u32; 4] = [0, 0, 250, 720];

#[test]
fn wajah_ditemukan_di_tempatnya() {
    let l = lib("wajah-cari");
    let mut e = editor();
    let m = import(&mut e, &face_png());
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"faces":[{"eyes":0.5}]}}}));
    ensure_effects(e.project(), &l, &Default::default()).unwrap();
    let f = l.asset(&e.project().media[0]).faces.read().unwrap().clone().unwrap();
    assert_eq!(f.frames[0].len(), 1);
    let p = &f.frames[0][0].pts;
    // Mata kiri-kanan di gambar, puncak hidung, dan mulut dari rumus gambarnya.
    let at = |i: usize| [p[i][0] * 1280.0, p[i][1] * 720.0];
    for (i, want) in [(159, [574.0, 290.0]), (386, [706.0, 290.0]), (13, [640.0, 447.0]), (1, [640.0, 385.0])] {
        let q = at(i);
        assert!((q[0] - want[0]).hypot(q[1] - want[1]) < 26.0, "titik {i}: {q:?} seharusnya dekat {want:?}");
    }
    // Dua orang: dua nomor berbeda, dari kiri ke kanan.
    let mut e = editor();
    let m = import(&mut e, &pair_png());
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"faces":[{"face":2,"hide":1.0}]}}}));
    let b = shot(&e, &l, 1.0);
    let f = l.asset(&e.project().media[0]).faces.read().unwrap().clone().unwrap();
    assert_eq!(f.people(), [1, 2]);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{}}}));
    let a = shot(&e, &l, 1.0);
    save("sensor-orang-kedua", &b);
    // Hanya orang kedua yang disensor.
    assert!(diff(&a, &b, [300, 200, 480, 480]) < 0.5);
    assert!(diff(&a, &b, [800, 260, 980, 460]) > 6.0, "{}", diff(&a, &b, [800, 260, 980, 460]));
}

#[test]
fn retouch_bentuk_dan_riasan() {
    let l = lib("wajah-ubah");
    let mut e = editor();
    let m = import(&mut e, &face_png());
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    let a = shot(&e, &l, 1.0);
    save("asli", &a);
    let face = [480, 110, 800, 560];
    let mut worst = vec![];
    for d in cutku::figure::Beauty::DIALS {
        go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"faces":[{(d.0):1.0}]}}}));
        let b = shot(&e, &l, 1.0);
        save(d.0, &b);
        let k = diff(&a, &b, face);
        println!("{:>10} {k:.2}", d.0);
        if k < 0.04 {
            worst.push(d.0);
        }
        assert!(diff(&a, &b, FAR) < 0.05, "{} mengubah latar yang jauh", d.0);
    }
    assert!(worst.is_empty(), "tidak terlihat: {worst:?}");
    // Mata lebih besar: titik putih mata melebar.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"faces":[{"lip":{"color":[200,10,60],"amount":1.0},"blush":{"color":[240,110,110],"amount":1.0},"shadow":{"color":[120,60,170],"amount":1.0}}]}}}));
    let b = shot(&e, &l, 1.0);
    save("riasan", &b);
    let (p, q) = (px(&a, W, 640, 458), px(&b, W, 640, 458));
    assert!(q[1] < p[1] - 25, "bibir {p:?} -> {q:?}");
    assert!(diff(&a, &b, [600, 150, 680, 200]) < 2.0, "dahi ikut berwarna");
    // Kulit: cerah dan rona.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{},"skin_bright":1.0}}));
    let b = shot(&e, &l, 1.0);
    assert!(px(&b, W, 640, 200)[1] > px(&a, W, 640, 200)[1] + 6);
    assert!(diff(&a, &b, FAR) < 1.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"skin_bright":0.0,"skin_tone":1.0}}));
    let b = shot(&e, &l, 1.0);
    save("rona", &b);
    assert!(diff(&a, &b, face) > 1.0);
}

#[test]
fn wajah_bergerak_tetap_disensor() {
    let l = lib("wajah-gerak");
    let mut e = editor();
    let m = import(&mut e, &face_clip());
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    let t = std::time::Instant::now();
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"faces":[{"hide":1.0,"mosaic":true}]}}}));
    ensure_effects(e.project(), &l, &Default::default()).unwrap();
    println!("melacak 2 detik: {} ms", t.elapsed().as_millis());
    let hidden: Vec<_> = [0.1, 1.0, 1.9].map(|t| shot(&e, &l, t)).to_vec();
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{}}}));
    for (i, t) in [0.1f64, 1.0, 1.9].into_iter().enumerate() {
        let a = shot(&e, &l, t);
        save(&format!("mosaik-{i}"), &hidden[i]);
        let x = (340.0 + 120.0 * t) as u32;
        let k = diff(&a, &hidden[i], [x - 90, 230, x + 90, 460]);
        assert!(k > 5.0, "detik {t}: {k}");
        assert!(diff(&a, &hidden[i], [900, 0, 1280, 720]) < 1.0);
    }
}

#[test]
fn kuas_potong_kuas_bentuk_dan_cahaya() {
    let l = lib("wajah-kuas");
    let mut e = editor();
    let m = import(&mut e, &face_png());
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    let a = shot(&e, &l, 1.0);
    // Pertahankan separuh kiri, hapus sisanya.
    let (w, h) = cutku::figure::grid(1280, 720);
    let mut p = cutku::figure::Paint::default();
    let v: Vec<i8> = (0..w * h).map(|i| if i % w < w / 2 { 1 } else { 0 }).collect();
    p.set_cells(w, h, &v);
    assert_eq!(p.cells(), v);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"paint":p}}}));
    let b = shot(&e, &l, 1.0);
    save("kuas-potong", &b);
    assert!(near(px(&b, W, 1000, 300), [0, 0, 0], 2) && near(px(&b, W, 300, 300), px(&a, W, 300, 300), 2));
    // Dorong pipi ke kanan.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"pushes":[{"x":0.4,"y":0.45,"dx":0.05,"r":0.15}]}}}));
    let b = shot(&e, &l, 1.0);
    save("kuas-bentuk", &b);
    assert!(diff(&a, &b, [440, 220, 640, 430]) > 1.0);
    assert!(diff(&a, &b, [900, 0, 1280, 720]) < 0.05);
    // Cahaya dari kiri: kiri lebih terang dari sebelumnya, kanan lebih gelap.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{},"relight":{"x":0.2,"y":0.4,"color":[255,200,150],"amount":1.0,"radius":0.4,"dim":0.8}}}));
    let b = shot(&e, &l, 1.0);
    save("cahaya", &b);
    let sum = |c: [i32; 3]| c.iter().sum::<i32>();
    assert!(sum(px(&b, W, 260, 290)) > sum(px(&a, W, 260, 290)) + 30);
    assert!(sum(px(&b, W, 1200, 300)) < sum(px(&a, W, 1200, 300)) - 40);
}

#[test]
fn bentuk_tubuh_dari_siluet() {
    let l = lib("tubuh");
    let mut e = editor();
    let m = import(&mut e, &face_clip());
    let c = add(&mut e, m, 0.0, 0.0, 1.0);
    let a = shot(&e, &l, 0.5);
    for d in cutku::figure::Body::DIALS {
        go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"body":{(d.0):1.0}}}}));
        let b = shot(&e, &l, 0.5);
        save(&format!("tubuh-{}", d.0), &b);
        println!("{:>10} {:.2}", d.0, diff(&a, &b, [100, 0, 800, 720]));
    }
}

/// Orang berdiri seluruh badan: tiap pengatur mengubah bagian yang benar.
#[test]
fn bentuk_tubuh_seluruh_badan() {
    let f = dir("media").join("orang-berdiri.png");
    let (bw, bh) = (720u32, 1280u32);
    let skin = [222.0f32, 174.0, 146.0];
    let head = portrait(bw, 420, &[(360.0, 180.0, 78.0, KULIT)], [58.0, 84.0, 150.0]);
    image::RgbImage::from_fn(bw, bh, |x, y| {
        let (u, v) = (x as f32 - 360.0, y as f32);
        let el = |cx: f32, cy: f32, a: f32, b: f32| ((u.abs() - cx) / a).hypot((v - cy) / b) < 1.0;
        // Bahu, pinggang, pinggul, kaki.
        let half = if v < 330.0 { 118.0 } else if v < 480.0 { 118.0 - (v - 330.0) * 0.27 } else if v < 640.0 { 78.0 + (v - 480.0) * 0.2 } else { 110.0 };
        let shade = 1.0 - 0.35 * (u / 130.0).powi(2);
        if (300.0..650.0).contains(&v) && u.abs() < half {
            return image::Rgb([58.0, 84.0, 150.0].map(|c: f32| (c * shade) as u8));
        }
        if (650.0..1190.0).contains(&v) && (u.abs() - 58.0).abs() < 50.0 - (v - 650.0) * 0.03 {
            return image::Rgb([46.0, 46.0, 58.0].map(|c: f32| (c * shade) as u8));
        }
        if el(60.0, 1200.0, 44.0, 22.0) {
            return image::Rgb([30, 24, 22]);
        }
        if (310.0..700.0).contains(&v) && (u.abs() - 118.0 - (v - 310.0) * 0.1).abs() < 24.0 {
            return image::Rgb(if v < 430.0 { [58, 84, 150] } else { skin.map(|c| (c * 0.92) as u8) });
        }
        if v < 262.0 || (v < 320.0 && u.abs() < 30.0) { *head.get_pixel(x, y) } else { image::Rgb([(96.0 + 40.0 * x as f32 / 720.0) as u8, (118.0 + 10.0 * v / 420.0) as u8, (128.0 + 20.0 * x as f32 / 720.0) as u8]) }
    })
    .save(&f)
    .unwrap();
    let l = lib("tubuh-penuh");
    let mut e = editor();
    let m = import(&mut e, &f);
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    go(&mut e, json!({"cmd":"set_canvas","ratio":"9:16"}));
    let shot = |e: &Editor| {
        let p = e.project().clone();
        ensure_effects(&p, &l, &Default::default()).unwrap();
        Renderer::new(&p, &l, 720, 1280).unwrap().still(ticks(1.0)).unwrap()
    };
    let part = |a: &[u8], b: &[u8], y0: usize, y1: usize| (y0 * 720 * 4..y1 * 720 * 4).map(|i| a[i].abs_diff(b[i]) as u64).sum::<u64>() as f64 / ((y1 - y0) * 720 * 4) as f64;
    let a = shot(&e);
    let mut bad = vec![];
    for d in cutku::figure::Body::DIALS {
        go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"figure":{"body":{(d.0):1.0}}}}));
        let b = shot(&e);
        image::RgbaImage::from_raw(720, 1280, b.clone()).unwrap().save(dir("wajah").join(format!("berdiri-{}.png", d.0))).unwrap();
        let v = [part(&a, &b, 80, 260), part(&a, &b, 280, 440), part(&a, &b, 440, 580), part(&a, &b, 580, 760), part(&a, &b, 760, 1230)];
        println!("{:>10} kepala {:.2} bahu {:.2} pinggang {:.2} pinggul {:.2} kaki {:.2}", d.0, v[0], v[1], v[2], v[3], v[4]);
        let want = match d.0 {
            "head" => 0,
            "shoulder" | "muscle" => 1,
            "waist" => 2,
            "hips" => 3,
            // Kaki yang jenjang menggeser batas pinggul ke atas.
            "legs" => 3,
            _ => 2,
        };
        if v[want] < 0.5 {
            bad.push(d.0);
        }
    }
    assert!(bad.is_empty(), "tidak terlihat: {bad:?}");
}
