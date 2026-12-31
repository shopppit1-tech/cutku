//! Pustaka efek, filter, transisi, dan gaya caption. Lembar contohnya disimpan di target/tmp/lembar/.
mod common;
use cutku::commands::*;
use cutku::compositor::Compositor;
use cutku::export::{Renderer, ensure_effects};
use cutku::media::Library;
use cutku::model::*;
use common::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn go(e: &mut Editor, j: Value) -> Value {
    e.apply(&serde_json::from_value(j).unwrap(), &NoServices).unwrap()
}
const W: u32 = 480;
const H: u32 = 270;

/// Satu GPU dipakai berulang supaya ratusan gambar selesai cepat.
struct Draw {
    comp: Option<Compositor>,
    lib: Arc<Library>,
}
impl Draw {
    fn new(lib: &Arc<Library>) -> Draw {
        let t = Instant::now();
        let comp = Some(Compositor::headless().unwrap());
        println!("  menyiapkan GPU: {} ms", t.elapsed().as_millis());
        Draw { comp, lib: lib.clone() }
    }
    fn at(&mut self, p: &Project, t: f64) -> Vec<u8> {
        self.sized(p, t, W, H)
    }
    fn sized(&mut self, p: &Project, t: f64, w: u32, h: u32) -> Vec<u8> {
        let mut r = Renderer::with(p, &self.lib, w, h, self.comp.take().unwrap());
        let i = r.still(ticks(t)).unwrap();
        self.comp = Some(r.comp);
        i
    }
}
/// Pemandangan buatan: langit, bukit, matahari, warna kulit, dan garis merah putih.
fn scene(name: &str, warm: bool) -> PathBuf {
    let p = dir("media").join(format!("{name}.png"));
    let i = image::RgbImage::from_fn(960, 540, |x, y| {
        let (u, v) = (x as f32 / 960.0, y as f32 / 540.0);
        let hill = 0.62 + 0.1 * (u * 7.0).sin() + 0.04 * (u * 23.0).sin();
        let mut c = if warm { [250.0 - 40.0 * v, 150.0 + 40.0 * v, 110.0 + 60.0 * v] } else { [90.0 + 120.0 * v, 150.0 + 60.0 * v, 225.0 - 40.0 * v] };
        if (u - 0.8).hypot((v - 0.2) * 0.5625) < 0.06 {
            c = [255.0, 240.0, 190.0];
        }
        if v > hill {
            let k = 1.0 - (v - hill) * 1.2 + 0.08 * ((u * 90.0).sin() * (v * 70.0).cos());
            c = if warm { [120.0 * k, 60.0 * k, 90.0 * k] } else { [70.0 * k, 130.0 * k, 60.0 * k] };
        }
        if (u - 0.4).hypot((v - 0.5) * 0.5625) < 0.13 {
            c = [214.0, 164.0, 134.0];
        }
        if (0.55..0.7).contains(&u) && (0.55..0.85).contains(&v) {
            c = if (u * 40.0) as i32 % 2 == 0 { [200.0, 40.0, 50.0] } else { [240.0, 240.0, 240.0] };
        }
        image::Rgb(c.map(|v| v.clamp(0.0, 255.0) as u8))
    });
    i.save(&p).unwrap();
    p
}
/// Beberapa lembar berisi 24 gambar supaya mudah diperiksa mata.
fn sheets(name: &str, w: u32, h: u32, cells: &[Vec<u8>]) {
    for (n, part) in cells.chunks(24).enumerate() {
        let (cw, ch) = (330, 330 * h / w);
        let mut o = image::RgbaImage::new(4 * (cw + 4), (part.len() as u32).div_ceil(4) * (ch + 4));
        for (i, c) in part.iter().enumerate() {
            let s = image::imageops::thumbnail(&image::RgbaImage::from_raw(w, h, c.clone()).unwrap(), cw, ch);
            image::imageops::replace(&mut o, &s, ((i as u32 % 4) * (cw + 4)) as i64, ((i as u32 / 4) * (ch + 4)) as i64);
        }
        o.save(dir("lembar").join(format!("{name}-{}.png", n + 1))).unwrap();
    }
}
fn diff(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (*x as f64 - *y as f64).abs()).sum::<f64>() / a.len() as f64
}

#[test]
fn semua_efek_terlihat_dan_ringan() {
    let l = lib("pustaka-efek");
    let mut e = editor();
    let m = import(&mut e, &scene("adegan-a", false));
    let c = add(&mut e, m, 0.0, 0.0, 4.0);
    wait(&l, e.project());
    let mut d = Draw::new(&l);
    let mut p = Project::clone(e.project());
    // Efek yang berdenyut boleh tenang di satu saat, tetapi tidak di kedua waktu ini.
    let base = [1.03, 2.55].map(|t| d.at(&p, t));
    let (mut cells, mut bad) = (vec![], vec![]);
    for k in FxKind::ALL.iter().filter(|k| !k.body()) {
        let mut on = |a: f32, t: f64| {
            p.clip_mut(c).unwrap().fx = vec![Fx { kind: *k, amount: a, speed: 1.0 }];
            d.at(&p, t)
        };
        let v = [on(0.7, 1.03), on(0.7, 2.55)];
        let far = [diff(&v[0], &base[0]), diff(&v[1], &base[1])];
        let n = (far[1] > far[0]) as usize;
        let i = v[n].clone();
        if far[n] < 0.6 {
            bad.push(format!("{} tidak terlihat: {far:?}", k.label()));
        }
        assert!(i.chunks_exact(4).all(|p| p[3] == 255), "{k:?}");
        // Kekuatannya terasa: penuh tidak sama dengan sedikit.
        let t = [1.03, 2.55][n];
        if diff(&on(1.0, t), &on(0.15, t)) < 0.1 && !matches!(k, FxKind::Split2 | FxKind::Split3 | FxKind::Split4 | FxKind::Split9 | FxKind::Mirror) {
            bad.push(format!("{} tidak menuruti kekuatan", k.label()));
        }
        cells.push(i);
    }
    sheets("efek", W, H, &cells);
    assert!(bad.is_empty(), "{bad:#?}");
    // Beban GPU pada 4K, dibanding gambar tanpa efek.
    let mut cost = |k: Option<FxKind>| {
        p.clip_mut(c).unwrap().fx = k.map(|kind| Fx { kind, amount: 0.7, speed: 1.0 }).into_iter().collect();
        let t = Instant::now();
        d.sized(&p, 1.03, 3840, 2160);
        t.elapsed().as_secs_f64() * 1000.0
    };
    // Pemakaian pertama tidak dihitung.
    cost(Some(FxKind::Blur));
    cost(None);
    let plain = cost(None);
    let mut v: Vec<(f64, FxKind)> = FxKind::ALL.iter().filter(|k| !k.body()).map(|k| (cost(Some(*k)) - plain, *k)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("  4K tanpa efek {plain:.0} ms; tambahan terberat: {}", v[..6].iter().map(|x| format!("{} {:.0} ms", x.1.label(), x.0)).collect::<Vec<_>>().join(", "));
}

#[test]
fn semua_filter_berbeda() {
    let l = lib("pustaka-filter");
    let mut e = editor();
    let m = import(&mut e, &scene("adegan-b", false));
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    wait(&l, e.project());
    let mut d = Draw::new(&l);
    let mut p = Project::clone(e.project());
    let base = d.at(&p, 1.0);
    let cells: Vec<Vec<u8>> = cutku::look::FILTERS
        .iter()
        .map(|f| {
            p.clip_mut(c).unwrap().filter = Some(Filter { name: f.id.into(), amount: 1.0 });
            d.at(&p, 1.0)
        })
        .collect();
    let mut near = vec![];
    for (i, a) in cells.iter().enumerate() {
        assert!(diff(a, &base) > 1.0, "filter {} tidak terlihat", cutku::look::FILTERS[i].label);
        for (j, b) in cells[..i].iter().enumerate() {
            near.push((diff(a, b), cutku::look::FILTERS[j].label, cutku::look::FILTERS[i].label));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("  paling mirip: {:?}", &near[..4]);
    assert!(near[0].0 > 0.8, "dua filter nyaris sama: {:?}", near[0]);
    sheets("filter", W, H, &cells);
}

#[test]
fn semua_transisi_mulus_di_kedua_ujung() {
    let l = lib("pustaka-transisi");
    let mut e = editor();
    let a = import(&mut e, &scene("adegan-c", false));
    let b = import(&mut e, &scene("adegan-d", true));
    add(&mut e, a, 0.0, 0.0, 3.0);
    let n = add(&mut e, b, 3.0, 0.0, 3.0);
    wait(&l, e.project());
    let mut d = Draw::new(&l);
    let mut p = Project::clone(e.project());
    let (old, new) = (d.at(&p, 1.0), d.at(&p, 4.5));
    let mut cells = vec![];
    let mut bad = vec![];
    for k in TransitionKind::ALL {
        p.clip_mut(n).unwrap().transition = Some(Transition { kind: *k, duration: TPS });
        // Awal jendela = gambar lama, akhir jendela = gambar baru, tengah = sedang berganti.
        let (s, z) = (diff(&d.at(&p, 2.501), &old), diff(&d.at(&p, 3.499), &new));
        let i = d.at(&p, 2.8);
        if s > 4.0 || z > 4.0 {
            bad.push(format!("{k:?}: awal {s:.1}, akhir {z:.1}"));
        }
        let (x, y) = (diff(&i, &old), diff(&i, &new));
        if x < 0.8 || y < 0.8 {
            bad.push(format!("{k:?}: di tengah tidak terlihat ({x:.1}, {y:.1})"));
        }
        cells.push(i);
    }
    sheets("transisi", W, H, &cells);
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn efek_tubuh_mengikuti_orang() {
    let img = dir("media").join("orang-tubuh.png");
    let (w, h) = (640u32, 640u32);
    image::RgbImage::from_fn(w, h, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let e = |cx: f32, cy: f32, rx: f32, ry: f32| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) < 1.0;
        image::Rgb(if e(295.0, 225.0, 9.0, 6.0) || e(345.0, 225.0, 9.0, 6.0) { [30, 20, 20] } else if e(320.0, 285.0, 22.0, 6.0) { [170, 60, 60] } else if e(320.0, 165.0, 82.0, 60.0) && y < 190.0 { [40, 28, 20] } else if e(320.0, 235.0, 72.0, 92.0) || (e(320.0, 330.0, 32.0, 45.0)) { [224, 172, 138] } else if e(320.0, 620.0, 190.0, 260.0) { [40, 70, 150] } else { [90 + (x / 6.0) as u8, 170, 140] })
    })
    .save(&img)
    .unwrap();
    let v = dir("media").join("orang-tubuh.mp4");
    ff(&["-loop", "1", "-framerate", "30", "-t", "0.5", "-i", img.to_str().unwrap(), "-c:v", "libx264", "-crf", "12", "-pix_fmt", "yuv420p"], &v);
    let l = lib("pustaka-tubuh");
    let mut e = editor();
    let m = import(&mut e, &v);
    let c = add(&mut e, m, 0.0, 0.0, 0.5);
    go(&mut e, json!({"cmd":"set_canvas","ratio":"1:1"}));
    wait(&l, e.project());
    let mut d = Draw::new(&l);
    let base = d.sized(e.project(), 0.2, 360, 360);
    // Efek tubuh memicu pemisahan latar sendiri, seperti saat ekspor.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"fx":[{"kind":"body_color","amount":1.0}]}}));
    assert!(e.project().clip(c).unwrap().needs_matte());
    ensure_effects(e.project(), &l, &Default::default()).unwrap();
    let mut p = Project::clone(e.project());
    let mut cells = vec![];
    for k in FxKind::ALL.iter().filter(|k| k.body()) {
        p.clip_mut(c).unwrap().fx = vec![Fx { kind: *k, amount: 0.8, speed: 1.0 }];
        let i = d.sized(&p, 0.2, 360, 360);
        assert!(diff(&i, &base) > 0.6, "{k:?} tidak terlihat: {}", diff(&i, &base));
        // Dada orangnya tidak berubah; hanya sekelilingnya.
        assert!(near(px(&i, 360, 180, 285), px(&base, 360, 180, 285), 10), "{k:?} mengenai orangnya");
        cells.push(i);
    }
    sheets("tubuh", 360, 360, &cells);
    p.clip_mut(c).unwrap().fx = vec![Fx { kind: FxKind::BodyColor, amount: 1.0, speed: 1.0 }];
    let i = d.sized(&p, 0.2, 360, 360);
    let (far, body) = (px(&i, 360, 30, 40), px(&i, 360, 180, 285));
    assert!((far[0] - far[1]).abs() < 6 && (body[2] - body[0]) > 60, "{far:?} {body:?}");
}

#[test]
fn kata_ditonjolkan_mengikuti_ucapan() {
    let l = lib("pustaka-kata");
    let mut d = Draw::new(&l);
    let mut e = editor();
    let t = go(&mut e, json!({"cmd":"add_text","text":"satu dua tiga","start":0,"duration":3,"style":{"size":0.16,"shadow":false,"color":[255,255,255],"highlight":[255,0,0]}}))["clip"].as_u64().unwrap();
    let find = |i: &[u8], f: &dyn Fn([i32; 3]) -> bool| -> Vec<u32> { (0..W * H).filter(|k| f(px(i, W, k % W, k / W))).map(|k| k % W).collect() };
    let red = |c: [i32; 3]| c[0] > 170 && c[1] < 90;
    let white = |c: [i32; 3]| c[0] > 180 && c[1] > 180;
    let mean = |v: &[u32]| v.iter().sum::<u32>() as f64 / v.len().max(1) as f64;
    let mut cells = vec![];
    for k in WordFx::ALL {
        go(&mut e, json!({"cmd":"set_text","clip":t,"set":{"word":k}}));
        let v: Vec<Vec<u8>> = [0.7, 1.5, 2.8].map(|t| d.at(e.project(), t)).into();
        let (r, w): (Vec<_>, Vec<_>) = v.iter().map(|i| (find(i, &red), find(i, &white))).unzip();
        assert!(r.iter().all(|r| r.len() > 60), "{k:?}: {:?}", r.iter().map(Vec::len).collect::<Vec<_>>());
        match k {
            WordFx::Karaoke => assert!(r[0].len() < r[1].len() && r[1].len() < r[2].len() && w[2].len() < w[0].len(), "karaoke harus terus bertambah"),
            WordFx::Reveal => assert!(w[0].is_empty() && w[1].len() > 60 && w[2].len() > w[1].len(), "kata muncul satu per satu"),
            WordFx::Single => assert!(w.iter().all(Vec::is_empty) && r.iter().all(|r| (mean(r) - W as f64 / 2.0).abs() < 14.0), "satu kata selalu di tengah"),
            _ => assert!(mean(&r[0]) < mean(&r[1]) && mean(&r[1]) < mean(&r[2]), "{k:?} harus berjalan ke kanan"),
        }
        cells.extend(v);
    }
    sheets("kata", W, H, &cells);
    // Huruf besar hanya mengubah tampilan, bukan teks aslinya.
    go(&mut e, json!({"cmd":"set_text","clip":t,"set":{"highlight":null,"upper":true}}));
    assert_eq!(e.project().clip(t).unwrap().text().unwrap().text, "satu dua tiga");
    let up = d.at(e.project(), 1.5);
    go(&mut e, json!({"cmd":"set_text","clip":t,"set":{"text":"SATU DUA TIGA","upper":false}}));
    assert!(diff(&up, &d.at(e.project(), 1.5)) < 0.01);
}
