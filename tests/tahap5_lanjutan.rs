//! Fitur Pro lanjutan. Lembar contoh efek, filter, dan transisi disimpan di target/tmp/lembar/.
mod common;
use cutku::commands::*;
use cutku::derive;
use cutku::export::Renderer;
use cutku::media::{LibServices, Library};
use cutku::model::*;
use cutku::sound;
use common::*;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

fn go(e: &mut Editor, j: Value) -> Value {
    e.apply(&serde_json::from_value(j).unwrap(), &NoServices).unwrap()
}
fn with(e: &mut Editor, l: &Arc<Library>, j: Value) -> anyhow::Result<Value> {
    e.apply(&serde_json::from_value(j).unwrap(), &LibServices(l.clone()))
}
fn shot(e: &Editor, l: &Arc<Library>, t: f64) -> Vec<u8> {
    let p = e.project().clone();
    let (w, h) = p.ratio.size(360);
    Renderer::new(&p, l, w, h).unwrap().still(ticks(t)).unwrap()
}
/// Pemandangan buatan: langit bergradasi, bukit, matahari, dan warna kulit di tengah.
fn scene_png() -> PathBuf {
    let p = dir("media").join("pemandangan.png");
    if !p.exists() {
        let i = image::RgbImage::from_fn(1280, 720, |x, y| {
            let (u, v) = (x as f32 / 1280.0, y as f32 / 720.0);
            let hill = 0.62 + 0.1 * (u * 7.0).sin() + 0.04 * (u * 23.0).sin();
            let mut c = [90.0 + 120.0 * v, 150.0 + 60.0 * v, 225.0 - 40.0 * v];
            if (u - 0.8).hypot((v - 0.2) * 0.5625) < 0.06 {
                c = [255.0, 240.0, 190.0];
            }
            if v > hill {
                let k = 1.0 - (v - hill) * 1.2 + 0.08 * ((u * 90.0).sin() * (v * 70.0).cos());
                c = [70.0 * k, 130.0 * k, 60.0 * k];
            }
            if (u - 0.4).hypot((v - 0.5) * 0.5625) < 0.13 {
                let n = 10.0 * ((u * 400.0).sin() * (v * 260.0).sin());
                c = [214.0 + n, 164.0 + n, 134.0 + n];
            }
            if (0.55..0.7).contains(&u) && (0.55..0.85).contains(&v) {
                c = if (u * 40.0) as i32 % 2 == 0 { [200.0, 40.0, 50.0] } else { [240.0, 240.0, 240.0] };
            }
            image::Rgb(c.map(|v| v.clamp(0.0, 255.0) as u8))
        });
        i.save(&p).unwrap();
    }
    p
}
#[test]
fn campuran_lapisan_penyesuaian_dan_latar_buram() {
    let l = lib("lanjut-campur");
    let mut e = editor();
    let a = import(&mut e, &color_clip("0x808080", 640, 360, 2.0));
    let b = import(&mut e, &color_clip("0xC04020", 640, 360, 2.0));
    add(&mut e, a, 0.0, 0.0, 2.0);
    let v2 = go(&mut e, json!({"cmd":"add_track","kind":"video"}))["track"].as_u64().unwrap();
    let top = go(&mut e, json!({"cmd":"add_clip","media":b,"track":v2,"start":0}))["clip"].as_u64().unwrap();
    wait(&l, e.project());
    let mid = |e: &Editor| px(&shot(e, &l, 1.0), 640, 320, 180);
    // Rumus baku tiap mode dengan latar 128 dan lapisan 192, 64, 32.
    for (k, want) in [("multiply", [96, 32, 16]), ("screen", [224, 160, 144]), ("lighten", [192, 128, 128]), ("darken", [128, 64, 32]), ("difference", [64, 64, 96]), ("add", [255, 192, 160]), ("overlay", [193, 65, 33]), ("normal", [192, 64, 32])] {
        go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"blend":k}}));
        let c = mid(&e);
        assert!(near(c, want, 5), "{k}: {c:?} seharusnya {want:?}");
    }
    // Setengah tembus: rata-rata latar dan hasil campuran.
    go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"blend":"multiply","opacity":0.5}}));
    assert!(near(mid(&e), [112, 80, 72], 5), "{:?}", mid(&e));
    go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"blend":"normal","opacity":1.0,"scale":0.5}}));
    // Lapisan penyesuaian mengenai semua di bawahnya, hanya pada waktunya.
    let v = go(&mut e, json!({"cmd":"add_adjustment","start":0.5,"duration":1.0,"set":{"color":{"saturation":-1.0}}}));
    let id = v["clip"].as_u64().unwrap();
    let c = mid(&e);
    assert!((c[0] - c[2]).abs() < 4, "{c:?}");
    assert!(near(px(&shot(&e, &l, 0.2), 640, 320, 180), [192, 64, 32], 5));
    go(&mut e, json!({"cmd":"set_clip","clip":id,"set":{"color":{},"fx":[{"kind":"invert","amount":1.0}]}}));
    assert!(near(mid(&e), [63, 191, 223], 5), "{:?}", mid(&e));
    assert!(near(px(&shot(&e, &l, 1.0), 640, 20, 20), [127, 127, 127], 5));
    // Rasio tegak: tepi kosong diisi klip utama yang diburamkan.
    let mut e = editor();
    let m = import(&mut e, &scene_png());
    add(&mut e, m, 0.0, 0.0, 2.0);
    wait(&l, e.project());
    go(&mut e, json!({"cmd":"set_canvas","ratio":"9:16"}));
    let i = shot(&e, &l, 1.0);
    assert!(near(px(&i, 360, 180, 60), [0, 0, 0], 1));
    go(&mut e, json!({"cmd":"set_canvas","background_blur":0.7}));
    let i = shot(&e, &l, 1.0);
    let sky = px(&i, 360, 60, 40);
    assert!(sky[2] > 120 && sky[2] > sky[0], "{sky:?}");
    image::RgbaImage::from_raw(360, 640, i).unwrap().save(dir("lembar").join("latar-buram.png")).unwrap();
}

#[test]
fn animasi_hsl_kurva_roda_dan_warna_otomatis() {
    let l = lib("lanjut-warna");
    let mut e = editor();
    let r = import(&mut e, &color_clip("0xC04020", 640, 360, 4.0));
    let c = add(&mut e, r, 0.0, 0.0, 4.0);
    wait(&l, e.project());
    let mid = |e: &Editor, t| px(&shot(e, &l, t), 640, 320, 180);
    // Hanya warna merah-jingga yang kehilangan saturasi; biru tidak tersentuh.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"grade":{"hsl":[[0,-1,0],[0,-1,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0]]}}}));
    let v = mid(&e, 1.0);
    assert!((v[0] - v[2]).abs() < 8, "{v:?}");
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"grade":{"hsl":[[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,-1,0],[0,-1,0],[0,0,0],[0,0,0]]}}}));
    assert!(near(mid(&e, 1.0), [192, 64, 32], 5));
    // Kurva: titik (0,25 -> 0,5) menaikkan hijau dari 64 ke 128.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"grade":{"curves":[[],[],[[0,0],[0.251,0.5],[1,1]],[]]}}}));
    assert!(near(mid(&e, 1.0), [192, 128, 32], 6), "{:?}", mid(&e, 1.0));
    // Roda: seluruh nada digeser ke biru.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"grade":{"wheels":[[-0.5,-0.86,0],[-0.5,-0.86,0],[-0.5,-0.86,0]]}}}));
    let v = mid(&e, 1.0);
    assert!(v[2] > 45 && v[0] < 190, "{v:?}");
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"grade":null}}));
    assert_eq!(e.project().clip(c).unwrap().grade, None);
    // Animasi masuk, keluar, dan berulang.
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"anim_in":{"kind":"slide_left","duration":1.0},"anim_out":{"kind":"fade","duration":1.0}}}));
    let left = |e: &Editor, t| px(&shot(e, &l, t), 640, 10, 180);
    assert!(near(left(&e, 0.1), [0, 0, 0], 3) && near(left(&e, 2.0), [192, 64, 32], 5));
    let half = mid(&e, 3.5);
    assert!(near(half, [96, 32, 16], 6), "{half:?}");
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"anim_in":null,"anim_out":null,"scale":0.5,"anim_loop":{"kind":"pulse","duration":1.0}}}));
    let width = |t| (0..640).filter(|x| px(&shot(&e, &l, t), 640, *x, 180)[0] > 100).count() as f64;
    let _ = &width;
    let (a, b) = (shot(&e, &l, 1.25), shot(&e, &l, 1.75));
    let count = |i: &[u8]| (0..640).filter(|x| px(i, 640, *x, 180)[0] > 100).count() as f64;
    assert!((count(&a) - 345.6).abs() < 4.0 && (count(&b) - 294.4).abs() < 4.0, "{} {}", count(&a), count(&b));
    // Animasi berulang tidak boleh dipasang sebagai animasi masuk.
    assert!(e.apply(&serde_json::from_value(json!({"cmd":"set_clip","clip":c,"set":{"anim_in":{"kind":"pulse","duration":1.0}}})).unwrap(), &NoServices).is_err());

    // Warna otomatis: gambar gelap kebiruan menjadi lebih terang dan netral.
    let dark = dir("media").join("gelap-biru.png");
    ff(&["-i", scene_png().to_str().unwrap(), "-vf", "colorchannelmixer=rr=0.32:gg=0.4:bb=0.55"], &dark);
    let m = import(&mut e, &dark);
    let s = import(&mut e, &scene_png());
    let x = add(&mut e, m, 5.0, 0.0, 2.0);
    let y = add(&mut e, s, 8.0, 0.0, 2.0);
    wait(&l, e.project());
    let mean = |i: &[u8]| {
        let mut s = [0f64; 3];
        i.chunks_exact(4).for_each(|p| (0..3).for_each(|k| s[k] += p[k] as f64));
        s.map(|v| v / (i.len() / 4) as f64)
    };
    let before = mean(&shot(&e, &l, 6.0));
    with(&mut e, &l, json!({"cmd":"auto_color","clip":x})).unwrap();
    let auto = mean(&shot(&e, &l, 6.0));
    println!("  warna otomatis: {before:.0?} -> {auto:.0?}");
    assert!(auto[1] > before[1] * 1.4 && auto[2] / auto[0] < before[2] / before[0]);
    // Cocokkan: rata-ratanya mendekati klip acuan.
    go(&mut e, json!({"cmd":"set_clip","clip":x,"set":{"color":{}}}));
    with(&mut e, &l, json!({"cmd":"match_color","clip":x,"reference":y})).unwrap();
    let (got, want) = (mean(&shot(&e, &l, 6.0)), mean(&shot(&e, &l, 9.0)));
    println!("  cocokkan warna: {got:.0?} acuan {want:.0?}");
    assert!((0..3).all(|i| (got[i] - want[i]).abs() < 9.0));
}

#[test]
fn teks_mesin_ketik_sorotan_gradasi_dan_stiker() {
    let l = lib("lanjut-teks");
    let mut e = editor();
    let t = go(&mut e, json!({"cmd":"add_text","text":"Halo dunia baru","start":0,"duration":3,"style":{"size":0.16,"shadow":false,"highlight":[255,0,0]}}))["clip"].as_u64().unwrap();
    let ink = |i: &[u8], f: &dyn Fn([i32; 3]) -> bool| (0..640 * 360u32).filter(|k| f(px(i, 640, k % 640, k / 640))).map(|k| k % 640).collect::<Vec<_>>();
    let red = |c: [i32; 3]| c[0] > 180 && c[1] < 70;
    let white = |c: [i32; 3]| c[0] > 180 && c[1] > 180;
    // Kata yang disorot berjalan dari kiri ke kanan.
    let at = |e: &Editor, s: f64| {
        let v = ink(&shot(e, &l, s), &red);
        v.iter().sum::<u32>() as f64 / v.len().max(1) as f64
    };
    let (a, b, c) = (at(&e, 0.2), at(&e, 1.5), at(&e, 2.8));
    assert!(a > 50.0 && a < b && b < c, "{a} {b} {c}");
    // Mesin ketik: huruf bertambah, susunannya tidak bergeser.
    go(&mut e, json!({"cmd":"set_text","clip":t,"set":{"highlight":null}}));
    let full = ink(&shot(&e, &l, 2.0), &white);
    go(&mut e, json!({"cmd":"set_clip","clip":t,"set":{"anim_in":{"kind":"typewriter","duration":2.0}}}));
    let some = ink(&shot(&e, &l, 1.0), &white);
    assert!(some.len() > full.len() / 4 && some.len() < full.len() * 3 / 4);
    assert_eq!(some.iter().min(), full.iter().min());
    assert_eq!(ink(&shot(&e, &l, 2.5), &white).len(), full.len());
    // Gradasi, cahaya, jarak huruf, dan stiker bentuk serta emoji.
    go(&mut e, json!({"cmd":"set_text","clip":t,"set":{"text":"NEON","color":[255,255,0],"gradient":[255,0,200],"glow":[0,120,255],"spacing":0.2}}));
    let i = shot(&e, &l, 2.5);
    image::RgbaImage::from_raw(640, 360, i.clone()).unwrap().save(dir("lembar").join("teks.png")).unwrap();
    assert!(ink(&i, &|c| c[0] > 200 && c[1] > 180 && c[2] < 80).len() > 50 && ink(&i, &|c| c[0] > 200 && c[1] < 90 && c[2] > 130).len() > 50);
    assert!(ink(&i, &|c| c[2] > 60 && c[0] < 40).len() > 500);
    let mut e = editor();
    go(&mut e, json!({"cmd":"add_text","text":egui_phosphor::fill::HEART,"start":0,"duration":3,"x":-0.2,"style":{"size":0.4,"font":"Phosphor-Fill","bold":false,"shadow":false,"color":[255,60,90]}}));
    go(&mut e, json!({"cmd":"add_text","text":"😀","start":0,"duration":3,"x":0.2,"style":{"size":0.4,"font":"Segoe UI Emoji","bold":false,"shadow":false}}));
    let i = shot(&e, &l, 1.0);
    image::RgbaImage::from_raw(640, 360, i.clone()).unwrap().save(dir("lembar").join("stiker.png")).unwrap();
    assert!(ink(&i, &|c| near(c, [255, 60, 90], 4)).len() > 4000);
    assert!(ink(&i, &|c| c[0] > 200 && c[1] > 150 && c[2] < 120).len() > 2000, "emoji berwarna");
}

/// Audio campuran untuk satu proyek, `s` detik.
fn mixed(e: &Editor, l: &Arc<Library>, s: usize) -> Vec<[f32; 2]> {
    let m: Arc<cutku::audio::Mixer> = Default::default();
    let mut o = vec![[0f32; 2]; s * 48_000];
    m.build(e.project(), l, true).unwrap().fill(0, &mut o);
    o
}

#[test]
fn suara_nada_eq_vokal_dan_keras() {
    let l = lib("lanjut-suara");
    let mut e = editor();
    let f = dir("media").join("nada-440b.wav");
    ff(&["-f", "lavfi", "-i", "aevalsrc='0.2*sin(2*PI*440*t)|0.2*sin(2*PI*440*t)':s=48000:d=4"], &f);
    // "Vokal" 700 Hz di tengah, instrumen berbeda di kiri dan kanan.
    let v = dir("media").join("lagu-stereo.wav");
    ff(&["-f", "lavfi", "-i", "aevalsrc='0.2*sin(2*PI*700*t)+0.2*sin(2*PI*300*t)|0.2*sin(2*PI*700*t)+0.2*sin(2*PI*1500*t)':s=48000:d=4"], &v);
    let (a, b) = (import(&mut e, &f), import(&mut e, &v));
    let c = add(&mut e, a, 0.0, 0.0, 4.0);
    wait(&l, e.project());
    let level = |o: &[[f32; 2]], ch: usize, hz: f32| sound::tone(&o[48_000..96_000].iter().map(|v| v[ch]).collect::<Vec<_>>(), hz);
    let set = |e: &mut Editor, c: u64, s: Value| {
        go(e, json!({"cmd":"set_clip","clip":c,"set":{"sound":s}}));
    };
    set(&mut e, c, json!({"pitch": 12}));
    let o = mixed(&e, &l, 4);
    assert!(level(&o, 0, 880.0) > 0.15 && level(&o, 0, 440.0) < 0.02, "{} {}", level(&o, 0, 880.0), level(&o, 0, 440.0));
    set(&mut e, c, json!({"pitch": -5}));
    let hz = 440.0 * 2f32.powf(-5.0 / 12.0);
    assert!(level(&mixed(&e, &l, 4), 0, hz.round()) > 0.14);
    set(&mut e, c, json!({"eq": [0, 0, -12]}));
    assert!((level(&mixed(&e, &l, 4), 0, 440.0) - 0.2).abs() < 0.02);
    set(&mut e, c, json!({"eq": [0, 12, 0]}));
    assert!(level(&mixed(&e, &l, 4), 0, 440.0) > 0.25);
    set(&mut e, c, json!({"level": true}));
    let lufs = sound::loudness(&mixed(&e, &l, 4)[..180_000]);
    println!("  keras setelah disamakan: {lufs:.2} LUFS");
    assert!((lufs + 14.0).abs() < 0.6);
    // Semua pengubah suara menghasilkan suara yang berbeda dan wajar.
    let plain = {
        set(&mut e, c, json!({}));
        mixed(&e, &l, 4)
    };
    for k in Voice::ALL.iter().skip(1) {
        set(&mut e, c, json!({"voice": k.id()}));
        let o = mixed(&e, &l, 4);
        let rms = (o.iter().map(|v| v[0] * v[0]).sum::<f32>() / o.len() as f32).sqrt();
        let d = o.iter().zip(&plain).map(|(a, b)| (a[0] - b[0]).abs()).sum::<f32>() / o.len() as f32;
        assert!((0.01..0.6).contains(&rms) && d > 0.005, "{k:?} rms {rms} beda {d}");
    }
    let mut e2 = editor();
    let b2 = import(&mut e2, &v);
    let _ = b;
    let c = add(&mut e2, b2, 0.0, 0.0, 4.0);
    wait(&l, e2.project());
    set(&mut e2, c, json!({"vocals": "remove"}));
    let o = mixed(&e2, &l, 4);
    println!("  kurangi vokal: tengah {:.4}, kiri {:.3}, kanan {:.3}", level(&o, 0, 700.0), level(&o, 0, 300.0), level(&o, 1, 1500.0));
    assert!(level(&o, 0, 700.0) < 0.02 && level(&o, 0, 300.0) > 0.17 && level(&o, 1, 1500.0) > 0.17);
    set(&mut e2, c, json!({"vocals": "only"}));
    let o = mixed(&e2, &l, 4);
    assert!(level(&o, 0, 700.0) > 0.17 && level(&o, 0, 300.0) < 0.02 && level(&o, 1, 1500.0) < 0.02);
}

#[test]
fn ketukan_ducking_sinkron_dan_adegan() {
    let l = lib("lanjut-irama");
    let mut e = editor();
    // Ketukan 100 per menit (tiap 0,6 dtk) mulai 0,3 dtk, di atas nada tetap.
    let k = dir("media").join("ketukan.wav");
    ff(&["-f", "lavfi", "-i", "aevalsrc='0.05*sin(2*PI*220*t)+0.7*sin(2*PI*90*t)*exp(-30*mod(t+0.3,0.6))*gte(t,0.3)':s=48000:d=12", "-ac", "2"], &k);
    let m = import(&mut e, &k);
    let music = add(&mut e, m, 0.0, 0.0, 12.0);
    wait(&l, e.project());
    with(&mut e, &l, json!({"cmd":"add_beats","clip":music})).unwrap();
    let marks: Vec<f64> = e.project().markers.iter().map(|t| secs(*t)).collect();
    let worst = marks.iter().map(|t| ((t - 0.3) / 0.6 - ((t - 0.3) / 0.6).round()).abs() * 0.6).fold(0.0, f64::max);
    println!("  {} ketukan, meleset paling jauh {:.0} ms", marks.len(), worst * 1000.0);
    assert!((18..=21).contains(&marks.len()) && worst < 0.03, "{marks:?}");
    // Potong mengikuti ketukan.
    let v = import(&mut e, &sync_clip(320, 180, 30, 3));
    for i in 0..3 {
        add(&mut e, v, i as f64 * 2.0, 0.0, 2.0);
    }
    let track = e.project().tracks.iter().find(|t| t.kind == TrackKind::Video).unwrap().id;
    go(&mut e, json!({"cmd":"cut_to_beat","track":track}));
    let t = e.project().track(track).unwrap();
    for (i, c) in t.clips.iter().enumerate() {
        assert!(e.project().markers.iter().any(|m| (m - c.end()).abs() < TPS / 500), "klip {i} berakhir di {}", secs(c.end()));
        assert!(i == 0 || c.start == t.clips[i - 1].end());
    }
    // Ducking: musik mengecil hanya saat ucapan terdengar.
    let sp = import(&mut e, &speech_wav());
    wait(&l, e.project());
    let s = go(&mut e, json!({"cmd":"add_clip","media":sp,"start":5}))["clip"].as_u64().unwrap();
    with(&mut e, &l, json!({"cmd":"duck","clip":music,"level":0.2})).unwrap();
    let c = e.project().clip(music).unwrap().clone();
    let end = e.project().clip(s).unwrap().end();
    assert!((c.value(Prop::Volume, ticks(3.0)) - 1.0).abs() < 0.01);
    assert!((c.value(Prop::Volume, ticks(6.0)) - 0.2).abs() < 0.01);
    assert!((c.value(Prop::Volume, end + TPS) - 1.0).abs() < 0.01);
    e.undo();
    assert!(e.project().clip(music).unwrap().keys.is_empty());

    // Dua rekaman ucapan yang sama; yang kedua mulai 0,7341 dtk lebih awal.
    let late = dir("media").join("ucapan-lambat.wav");
    ff(&["-i", speech_wav().to_str().unwrap(), "-af", "aresample=48000,adelay=734.1:all=1,volume=0.5", "-ar", "48000"], &late);
    let q = import(&mut e, &late);
    wait(&l, e.project());
    let r = go(&mut e, json!({"cmd":"add_clip","media":q,"start":20}))["clip"].as_u64().unwrap();
    let x = with(&mut e, &l, json!({"cmd":"sync_audio","clip":s,"reference":r})).unwrap();
    println!("  selisih rekaman {:.4} dtk", x["offset"].as_f64().unwrap());
    assert!((x["offset"].as_f64().unwrap() - 0.7341).abs() < 0.002);
    assert!((secs(e.project().clip(s).unwrap().start) - 20.7341).abs() < 0.002);

    // Tiga adegan dalam satu file.
    let sc = dir("media").join("adegan.mp4");
    ff(&["-f", "lavfi", "-i", "testsrc2=s=640x360:r=30:d=1.5", "-f", "lavfi", "-i", "mandelbrot=s=640x360:r=30", "-f", "lavfi", "-i", "gradients=s=640x360:r=30:d=2:c0=red:c1=blue", "-filter_complex", "[1]trim=duration=2,setpts=PTS-STARTPTS[b];[0][b][2]concat=n=3:v=1", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "16"], &sc);
    let mut e = editor();
    let m = import(&mut e, &sc);
    let c = add(&mut e, m, 0.0, 0.0, 5.5);
    // Hasil dari tes sebelumnya dibuang supaya analisisnya benar-benar diuji lagi.
    let _ = std::fs::remove_file(l.file(&Library::key(&e.project().media[0]), "scenes.json"));
    let a = l.asset(&e.project().media[0]);
    assert!(with(&mut e, &l, json!({"cmd":"split_scenes","clip":c})).is_err());
    cutku::analysis::scenes(&l, &a);
    while a.scenes.read().unwrap().is_none() {
        assert!(l.is_running(&a, "scenes"));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    with(&mut e, &l, json!({"cmd":"split_scenes","clip":c})).unwrap();
    let mut v: Vec<f64> = e.project().clips().map(|c| secs(c.start)).collect();
    v.sort_by(f64::total_cmp);
    assert!(v.len() == 3 && (v[1] - 1.5).abs() < 0.04 && (v[2] - 3.5).abs() < 0.04, "{v:?}");
    // Buang rentang (edit lewat transkrip).
    let first = e.project().clips().min_by_key(|c| c.start).unwrap().id;
    go(&mut e, json!({"cmd":"cut_ranges","clip":first,"ranges":[[0.3,0.6],[1.0,1.2]]}));
    assert!((secs(e.project().duration()) - 5.0).abs() < 0.01, "{}", secs(e.project().duration()));
}

#[test]
fn balik_gerak_halus_dan_gambar_diam() {
    let l = lib("lanjut-olah");
    let out = dir("lanjut-olah").join("turunan");
    let src = sync_clip(640, 360, 30, 6);
    let sum = hash(&src);
    let mut e = editor();
    let m = import(&mut e, &src);
    let c = add(&mut e, m, 0.0, 0.5, 5.5);
    wait(&l, e.project());
    let med = e.project().media[0].clone();
    let range = (ticks(0.5), ticks(5.5));
    let no = Default::default();
    // Balik: kilat dan bunyi di detik 1..5 pindah ke cerminannya dan tetap sinkron.
    let r = derive::make(&l, &out, &med, derive::Kind::Reverse, range, &no, &|_| {}).unwrap();
    assert!((secs(r.duration) - 5.0).abs() < 0.04 && r.has_audio, "{r:?}");
    let j = info(std::path::Path::new(&r.path));
    assert_eq!(j["streams"][0]["nb_read_packets"], "150");
    let (flash, beep) = sync_marks(std::path::Path::new(&r.path));
    println!("  dibalik: kilat {flash:.3?}, bunyi {beep:.3?}");
    assert_eq!((flash.len(), beep.len()), (5, 5));
    for (i, (f, b)) in flash.iter().zip(&beep).enumerate() {
        // Kilat 0,1 dtk yang tadinya mulai di t kini mulai di 5,5 - t - 0,1.
        let want = 5.5 - (5 - i) as f64 - 0.1;
        assert!((f - want).abs() < 0.035 && (b - want).abs() < 0.035, "{f} {b} {want}");
    }
    e.apply(&Command::ReplaceSource { clip: c, media: r, reversed: true }, &NoServices).unwrap();
    assert!((secs(e.project().clip(c).unwrap().duration()) - 5.0).abs() < 0.04);
    e.undo();
    // Gerak halus: laju frame naik, lama tetap, dan gambar antaranya benar-benar di tengah.
    let ball = dir("media").join("bola.mp4");
    ff(&["-f", "lavfi", "-i", "color=0x202830:s=320x180:r=15:d=1.6", "-f", "lavfi", "-i", "color=white:s=24x24:r=15:d=1.6", "-filter_complex", "[0][1]overlay=x='40+120*t':y=78", "-c:v", "libx264", "-crf", "8", "-pix_fmt", "yuv420p"], &ball);
    let bm = cutku::media::probe(&ball).unwrap();
    let s = derive::make(&l, &out, &bm, derive::Kind::Smooth(60), (0, ticks(1.6)), &no, &|_| {}).unwrap();
    assert!((s.fps - 60.0).abs() < 0.01 && (secs(s.duration) - 1.6).abs() < 0.03, "{s:?}");
    let raw = cutku::media::tool("ffmpeg").unwrap().args(["-v", "error", "-i", &s.path, "-f", "rawvideo", "-pix_fmt", "gray", "-"]).output().unwrap().stdout;
    let xs: Vec<f64> = raw
        .chunks_exact(320 * 180)
        .map(|f| {
            let row = &f[90 * 320..91 * 320];
            let (mut s, mut w) = (0.0, 0.0);
            row.iter().enumerate().for_each(|(i, v)| {
                let k = (*v as f64 - 60.0).max(0.0);
                s += k * i as f64;
                w += k;
            });
            s / w
        })
        .collect();
    println!("  posisi bola: {:.1?}, seharusnya mulai 51,5", &xs[..12]);
    assert_eq!(xs.len(), 96);
    assert!((xs[0] - 51.5).abs() < 2.5 && (xs[60] - 171.5).abs() < 4.0, "{} {}", xs[0], xs[60]);
    let steps: Vec<f64> = xs[8..80].windows(2).map(|w| w[1] - w[0]).collect();
    let even = steps.iter().filter(|d| (1.0..3.2).contains(*d)).count();
    println!("  gerak halus: {even} dari {} langkah merata (~2 px)", steps.len());
    assert!(even * 10 >= steps.len() * 8, "{steps:.1?}");
    let d = derive::make(&l, &out, &bm, derive::Kind::Deflicker, (0, ticks(1.6)), &no, &|_| {}).unwrap();
    assert!((secs(d.duration) - 1.6).abs() < 0.03);
    // Gambar diam di tengah kilat (detik 2,05 sumber) tersisip dan mendorong sisanya.
    let still = derive::freeze(&out, &med, ticks(2.05)).unwrap();
    assert_eq!((still.kind, still.width, still.height), (MediaKind::Image, 640, 360));
    e.apply(&Command::Freeze { clip: c, media: still, at: 1.55, duration: 2.0 }, &NoServices).unwrap();
    let mut v: Vec<(f64, f64)> = e.project().clips().map(|c| (secs(c.start), secs(c.duration()))).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(v.len() == 3 && (v[1].0 - 1.55).abs() < 0.01 && (v[2].0 - 3.55).abs() < 0.01, "{v:?}");
    wait(&l, e.project());
    assert!(px(&shot(&e, &l, 2.5), 640, 320, 180)[0] > 240);
    e.undo();
    assert_eq!(e.project().clips().count(), 1);
    assert_eq!(hash(&src), sum, "file asli berubah");
    assert!(std::fs::read_dir(&out).unwrap().flatten().all(|f| f.path().is_file()), "sisa folder kerja");
}

#[test]
fn bingkai_otomatis_mengikuti_objek() {
    let l = lib("lanjut-bingkai");
    let mut e = editor();
    let m = import(&mut e, &moving_box());
    let c = add(&mut e, m, 0.0, 0.0, 3.0);
    go(&mut e, json!({"cmd":"set_canvas","ratio":"9:16"}));
    let a = l.asset(&e.project().media[0]);
    let path = cutku::matte::subject(&l, &a, (0, ticks(3.0)), &Default::default(), &|_| {}).unwrap();
    let p = e.project().clone();
    let (s, x, y) = cutku::scene::reframe(&p, p.clip(c).unwrap(), &path).unwrap();
    assert!((s - 3.1605).abs() < 0.01, "{s}");
    println!("  {} titik kamera dari {} pengukuran", x.len(), path.len());
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"scale":s}}));
    go(&mut e, json!({"cmd":"set_keys","clip":c,"prop":"x","keys":x,"ease":"linear"}));
    go(&mut e, json!({"cmd":"set_keys","clip":c,"prop":"y","keys":y,"ease":"linear"}));
    // Objek selalu berada di dalam bingkai tegak.
    let p = e.project().clone();
    for i in 0..15 {
        let t = i as f64 * 0.2;
        let (ox, _) = ((480.0 + 250.0 * (t * 1.6).sin()) / 960.0, 0.0);
        let q = cutku::scene::source_to_canvas(&p, p.clip(c).unwrap(), ticks(t), ox as f32, 0.5).unwrap();
        assert!(q.0.abs() < 0.42, "t={t}: objek di {:.2}", q.0);
    }
}

#[test]
fn teks_menjadi_suara_dan_terbaca_lagi() {
    let v = cutku::tts::voices();
    println!("  suara: {:?}", v.iter().map(|v| format!("{} {}", v.language, v.name)).collect::<Vec<_>>());
    assert!(!v.is_empty());
    let d = dir("lanjut-tts");
    let m = cutku::tts::speak(&d, "Hello world. This is a test.", &v[0].id, 1.0).unwrap();
    let f = cutku::tts::speak(&d, "Hello world. This is a test.", &v[0].id, 2.0).unwrap();
    assert!(m.kind == MediaKind::Audio && secs(m.duration) > 1.0, "{m:?}");
    assert!(f.duration < m.duration * 8 / 10);
    let l = lib("lanjut-tts");
    let a = l.asset(&m);
    l.wait_ready(&a, &Default::default()).unwrap();
    let p = a.pcm.read().unwrap().clone().unwrap();
    assert!(p.peaks.iter().any(|v| *v > 40));
}
