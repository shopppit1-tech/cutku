mod common;
use cutku::analysis;
use cutku::commands::*;
use cutku::export::{Renderer, ensure_effects};
use cutku::model::*;
use common::*;
use serde_json::json;
use std::sync::Arc;

fn go(e: &mut Editor, j: serde_json::Value) -> serde_json::Value {
    e.apply(&serde_json::from_value(j).unwrap(), &NoServices).unwrap()
}
fn shot(e: &Editor, l: &Arc<cutku::media::Library>, t: f64) -> Vec<u8> {
    let p = e.project().clone();
    Renderer::new(&p, l, 640, 360).unwrap().still(ticks(t)).unwrap()
}

#[test]
fn keyframe_masker_warna_lut_chroma() {
    let l = lib("pro-warna");
    let mut e = editor();
    let g = import(&mut e, &color_clip("0x00FF00", 640, 360, 2.0));
    let r = import(&mut e, &color_clip("0x804020", 640, 360, 2.0));
    let base = add(&mut e, r, 0.0, 0.0, 2.0);
    wait(&l, e.project());
    let mid = |e: &Editor, t| px(&shot(e, &l, t), 640, 320, 180);
    let c0 = mid(&e, 1.0);
    assert!(near(c0, [128, 64, 32], 5), "{c0:?}");
    // Warna
    go(&mut e, json!({"cmd":"set_clip","clip":base,"set":{"color":{"saturation":-1.0}}}));
    let c = mid(&e, 1.0);
    assert!((c[0] - c[2]).abs() < 4, "{c:?}");
    go(&mut e, json!({"cmd":"set_clip","clip":base,"set":{"color":{"exposure":0.5}}}));
    assert!(mid(&e, 1.0)[0] > c0[0] + 40);
    go(&mut e, json!({"cmd":"set_clip","clip":base,"set":{"color":{"temperature":0.8}}}));
    let c = mid(&e, 1.0);
    assert!(c[0] > c0[0] + 10 && c[2] < c0[2]);
    // LUT yang menukar merah dan biru
    let f = dir("media").join("tukar.cube");
    let mut s = String::from("TITLE \"tukar\"\nLUT_3D_SIZE 5\n");
    for b in 0..5 {
        for g in 0..5 {
            for r in 0..5 {
                s += &format!("{} {} {}\n", b as f32 / 4.0, g as f32 / 4.0, r as f32 / 4.0);
            }
        }
    }
    std::fs::write(&f, s).unwrap();
    go(&mut e, json!({"cmd":"set_clip","clip":base,"set":{"color":{},"lut":{"path":f,"amount":1.0}}}));
    let c = mid(&e, 1.0);
    assert!(near(c, [32, 64, 128], 6), "{c:?}");
    go(&mut e, json!({"cmd":"set_clip","clip":base,"set":{"lut":null}}));
    // Chroma key: layar hijau di track atas jadi tembus
    let v2 = go(&mut e, json!({"cmd":"add_track","kind":"video"}))["track"].as_u64().unwrap();
    let top = go(&mut e, json!({"cmd":"add_clip","media":g,"track":v2,"start":0}))["clip"].as_u64().unwrap();
    assert!(near(mid(&e, 1.0), [0, 255, 0], 6));
    go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"chroma":{"color":[0,255,0]}}}));
    assert!(near(mid(&e, 1.0), c0, 5), "{:?}", mid(&e, 1.0));
    go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"chroma":null}}));
    // Masker elips: tengah terlihat, sudut tidak
    go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"mask":{"shape":"ellipse","width":0.5,"height":0.5}}}));
    let i = shot(&e, &l, 1.0);
    assert!(near(px(&i, 640, 320, 180), [0, 255, 0], 6) && near(px(&i, 640, 30, 30), c0, 5));
    go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"mask":{"shape":"rectangle","width":0.5,"height":0.5,"invert":true}}}));
    let i = shot(&e, &l, 1.0);
    assert!(near(px(&i, 640, 320, 180), c0, 5) && near(px(&i, 640, 30, 30), [0, 255, 0], 6));
    go(&mut e, json!({"cmd":"set_clip","clip":top,"set":{"mask":null,"scale":0.25}}));
    // Keyframe posisi: kiri di 0 dtk, kanan di 1 dtk
    go(&mut e, json!({"cmd":"set_keyframe","clip":top,"prop":"x","at":0.0,"value":-0.3,"ease":"linear"}));
    go(&mut e, json!({"cmd":"set_keyframe","clip":top,"prop":"x","at":1.0,"value":0.3,"ease":"linear"}));
    let find = |i: &[u8]| {
        let v: Vec<u32> = (0..640).filter(|x| near(px(i, 640, *x, 180), [0, 255, 0], 30)).collect();
        v.iter().sum::<u32>() as f64 / v.len().max(1) as f64
    };
    for (t, x) in [(0.0, 128.0), (0.5, 320.0), (1.0, 512.0)] {
        let f = find(&shot(&e, &l, t));
        assert!((f - x).abs() < 3.0, "t={t} x={f}");
    }
}

#[test]
fn stabilisasi_meredam_guncangan() {
    // Gambar bertekstur yang digoyang; geraknya diketahui persis.
    let still = dir("media").join("tekstur.png");
    ff(&["-f", "lavfi", "-i", "mandelbrot=s=1100x700:start_scale=1.2:end_scale=1.2", "-vf", "noise=alls=12:allf=0", "-frames:v", "1"], &still);
    let p = dir("media").join("goyang.mp4");
    ff(&["-loop", "1", "-framerate", "30", "-t", "3", "-i", still.to_str().unwrap(), "-vf", "crop=960:540:'70+18*sin(n*1.7)':'80+14*sin(n*2.3)'", "-c:v", "libx264", "-crf", "14", "-pix_fmt", "yuv420p"], &p);
    let l = lib("pro-stabil");
    let mut e = editor();
    let m = import(&mut e, &p);
    let c = add(&mut e, m, 0.0, 0.0, 3.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"stabilize":0.8}}));
    ensure_effects(e.project(), &l, &Default::default()).unwrap();
    let a = l.asset(&e.project().media[0]);
    let mo = a.motion.read().unwrap().clone().unwrap();
    let want = |n: usize| (-(18.0 * (n as f64 * 1.7).sin()) / 960.0) as f32;
    let err = (0..90).map(|n| (mo.path[n][0] - want(n)).abs()).fold(0.0, f32::max);
    println!("galat ukur gerak terbesar: {:.2} px dari 960", err * 960.0);
    assert!(err * 960.0 < 3.0);
    // Setelah koreksi, sisa guncangan harus jauh lebih kecil.
    let jitter = |fix: bool| {
        let v: Vec<f32> = (0..90).map(|n| want(n) + if fix { mo.correction(ticks(n as f64 / 30.0), 0.8)[0] } else { 0.0 }).collect();
        (v[10..80].windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / 69.0).sqrt() * 960.0
    };
    println!("guncangan: {:.2} px -> {:.2} px", jitter(false), jitter(true));
    assert!(jitter(true) < jitter(false) * 0.15);
}

#[test]
fn pelacakan_gerak_dan_teks_mengikuti() {
    let p = moving_box();
    let l = lib("pro-lacak");
    let mut e = editor();
    let m = import(&mut e, &p);
    let c = add(&mut e, m, 0.0, 0.0, 3.0);
    let r = l.wait_proxy(&l.asset(&e.project().media[0]), &Default::default()).unwrap();
    let pos = |t: f64| ((480.0 + 250.0 * (t * 1.6).sin()) / 960.0, (270.0 + 120.0 * (t * 1.6).cos()) / 540.0);
    let (x, y) = pos(1.0);
    let v = analysis::track(&r, ticks(1.0), (0, ticks(3.0)), [x as f32, y as f32, 120.0 / 960.0, 120.0 / 540.0], &|| true).unwrap();
    assert!(v.len() >= 89, "{}", v.len());
    let worst = v.iter().map(|s| { let (x, y) = pos(secs(s.t)); ((s.x as f64 - x) * 960.0).hypot((s.y as f64 - y) * 540.0) }).fold(0.0, f64::max);
    println!("galat lacak terbesar: {worst:.2} px");
    assert!(worst < 8.0);
    let tr = go(&mut e, json!({"cmd":"add_tracker","clip":c,"name":"Kotak","samples":v}))["tracker"].as_u64().unwrap();
    let t = go(&mut e, json!({"cmd":"add_text","text":"X","start":0,"duration":3}))["clip"].as_u64().unwrap();
    go(&mut e, json!({"cmd":"set_clip","clip":t,"set":{"follow":{"clip":c,"tracker":tr}}}));
    let lay = cutku::scene::evaluate(e.project(), ticks(2.0), None).pop().unwrap();
    let (x, y) = pos(2.0);
    assert!((lay.x as f64 + 0.5 - x).abs() < 0.01 && (lay.y as f64 + 0.5 - y).abs() < 0.015);
}


#[test]
fn pengurang_noise_audio_dan_video() {
    // Ucapan mulai di detik 2, desis sepanjang waktu.
    let sp = speech_wav();
    let (pure, p) = (dir("media").join("bersih.wav"), dir("media").join("desis-ucapan.wav"));
    ff(&["-i", sp.to_str().unwrap(), "-af", "aresample=48000,adelay=2000:all=1,apad=pad_dur=1.5", "-ac", "2"], &pure);
    ff(&["-i", pure.to_str().unwrap(), "-f", "lavfi", "-i", "anoisesrc=c=pink:a=0.06:d=30:r=48000:seed=7", "-filter_complex", "[0][1]amix=inputs=2:duration=first:normalize=0", "-ac", "2"], &p);
    let l = lib("pro-noise");
    let mut e = editor();
    let (m0, m) = (import(&mut e, &pure), import(&mut e, &p));
    add(&mut e, m0, 0.0, 0.0, 3.0);
    let c = add(&mut e, m, 0.0, 0.0, 3.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"denoise_audio":true}}));
    ensure_effects(e.project(), &l, &Default::default()).unwrap();
    let get = |i: usize, clean: bool| -> Vec<f64> {
        let a = l.asset(&e.project().media[i]);
        let p = if clean { a.clean.read().unwrap().clone() } else { a.pcm.read().unwrap().clone() }.unwrap();
        p.samples().iter().step_by(2).map(|v| *v as f64).collect()
    };
    let (pure, raw, out) = (get(0, false), get(1, false), get(1, true));
    let rms = |s: &[f64]| (s.iter().map(|v| v * v).sum::<f64>() / s.len() as f64).sqrt();
    let pause = 48_000..90_000;
    let drop = 20.0 * (rms(&out[pause.clone()]) / rms(&raw[pause])).log10();
    // Kesamaan dengan ucapan asli, sekaligus mencari keterlambatan.
    let sp = 100_000..190_000;
    let corr = |s: &[f64], d: i64| {
        let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
        for i in sp.clone() {
            let (x, y) = (pure[i], s[(i as i64 + d) as usize]);
            xy += x * y;
            xx += x * x;
            yy += y * y;
        }
        xy / (xx * yy).sqrt()
    };
    let (d, k) = (-600..=600).step_by(4).map(|d| (d, corr(&out, d))).fold((0, 0.0), |b, x| if x.1 > b.1 { x } else { b });
    println!("desis di jeda: {drop:.1} dB; mirip ucapan asli {:.3} -> {k:.3}; geser {:.1} ms", corr(&raw, 0), d as f64 / 48.0);
    assert!(drop < -12.0 && k > 0.9 && d.abs() < 96);
    // Noise gambar
    let v = dir("media").join("bintik.mp4");
    ff(&["-f", "lavfi", "-i", "color=0x808080:s=640x360:r=30:d=1", "-vf", "noise=alls=30:allf=t", "-c:v", "libx264", "-crf", "10", "-pix_fmt", "yuv420p"], &v);
    let mut e = editor();
    let m = import(&mut e, &v);
    let c = add(&mut e, m, 0.0, 0.0, 1.0);
    let dev = |b: Vec<u8>| { let m = b.chunks(4).map(|c| c[1] as f64).sum::<f64>() / (640.0 * 360.0); (b.chunks(4).map(|c| (c[1] as f64 - m).powi(2)).sum::<f64>() / (640.0 * 360.0)).sqrt() };
    let raw = dev(shot(&e, &l, 0.5));
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"denoise_video":1.0}}));
    let clean = dev(shot(&e, &l, 0.5));
    println!("bintik: {raw:.1} -> {clean:.1}");
    assert!(clean < raw * 0.55);
}

#[test]
fn speed_ramp_mengubah_gambar_dan_durasi() {
    let mut e = editor();
    let m = import(&mut e, &sync_clip(320, 180, 30, 4));
    let l = lib("pro-ramp");
    let c = add(&mut e, m, 0.0, 0.0, 4.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"speed_ramp":[{"p":0,"v":1},{"p":0.5,"v":4},{"p":1,"v":1}]}}));
    let d = secs(e.project().duration());
    // Integral 1/v untuk dua ruas linear 1->4->1: 4 * ln(4)/3
    assert!((d - 4.0 * 4f64.ln() / 3.0).abs() < 0.001, "{d}");
    wait(&l, e.project());
    // Kilat di detik 2 sumber jatuh tepat di tengah klip.
    let lum = |t: f64| { let i = shot(&e, &l, t); i.chunks(4).map(|c| c[1] as f64).sum::<f64>() / (640.0 * 360.0) };
    assert!(lum(d / 2.0 + 0.005) > 200.0 && lum(d / 2.0 - 0.03) < 200.0);
}

#[test]
fn subtitle_otomatis_lokal() {
    let w = speech_wav();
    let l = lib("pro-ucapan");
    let mut e = editor();
    let m = import(&mut e, &w);
    let c = add(&mut e, m, 0.0, 0.0, 60.0);
    let a = l.asset(&e.project().media[0]);
    *a.transcript.write().unwrap() = None;
    cutku::speech::transcribe(&l, &a, "base", "auto");
    let t = std::time::Instant::now();
    while a.transcript.read().unwrap().is_none() {
        let err: Vec<_> = l.jobs.lock().unwrap().iter().filter_map(|j| j.error.lock().unwrap().clone()).collect();
        assert!(err.is_empty() && t.elapsed().as_secs() < 80, "{err:?}");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let v = a.transcript.read().unwrap().clone().unwrap();
    println!("{v:?}");
    let all = v.iter().map(|x| x.2.to_lowercase()).collect::<Vec<_>>().join(" ");
    assert!(all.contains("hello") && all.contains("video"), "{all}");
    let r = e.apply(&serde_json::from_value(json!({"cmd":"auto_subtitle","clips":[c]})).unwrap(), &cutku::media::LibServices(l.clone())).unwrap();
    assert!(r["count"].as_u64().unwrap() >= 1);
    assert!(e.project().tracks.iter().any(|t| t.name == "Subtitle" && !t.clips.is_empty()));
}

#[test]
fn hapus_latar_orang_sederhana() {
    // Gambar orang sederhana (kepala, badan) di atas latar berwarna.
    let img = dir("media").join("orang.png");
    let (w, h) = (640u32, 640u32);
    image::RgbImage::from_fn(w, h, |x, y| {
        let (x, y) = (x as f32, y as f32);
        let e = |cx: f32, cy: f32, rx: f32, ry: f32| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) < 1.0;
        image::Rgb(if e(295.0, 225.0, 9.0, 6.0) || e(345.0, 225.0, 9.0, 6.0) { [30, 20, 20] } else if e(320.0, 285.0, 22.0, 6.0) { [170, 60, 60] } else if e(320.0, 165.0, 82.0, 60.0) && y < 190.0 { [40, 28, 20] } else if e(320.0, 235.0, 72.0, 92.0) || (e(320.0, 330.0, 32.0, 45.0)) { [224, 172, 138] } else if e(320.0, 620.0, 190.0, 260.0) { [40, 70, 150] } else { [120 + (y / 12.0) as u8, 170, 140] })
    })
    .save(&img)
    .unwrap();
    let p = dir("media").join("orang.mp4");
    ff(&["-loop", "1", "-framerate", "30", "-t", "0.5", "-i", img.to_str().unwrap(), "-c:v", "libx264", "-crf", "12", "-pix_fmt", "yuv420p"], &p);
    let l = lib("pro-latar");
    let mut e = editor();
    let m = import(&mut e, &p);
    let c = add(&mut e, m, 0.0, 0.0, 0.5);
    go(&mut e, json!({"cmd":"set_canvas","ratio":"1:1","background":[255,0,255]}));
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"remove_bg":true}}));
    let t = std::time::Instant::now();
    ensure_effects(e.project(), &l, &Default::default()).unwrap();
    println!("hapus latar: {:.0} ms per frame", t.elapsed().as_secs_f64() * 1000.0 / 15.0);
    let pr = e.project().clone();
    let i = Renderer::new(&pr, &l, 640, 640).unwrap().still(ticks(0.2)).unwrap();
    image::save_buffer(dir("media").join("orang-hasil.png"), &i, 640, 640, image::ExtendedColorType::Rgba8).unwrap();
    assert!(near(px(&i, 640, 320, 480), [40, 70, 150], 25), "badan hilang: {:?}", px(&i, 640, 320, 480));
    assert!(near(px(&i, 640, 40, 60), [255, 0, 255], 25), "latar masih ada: {:?}", px(&i, 640, 40, 60));
}
