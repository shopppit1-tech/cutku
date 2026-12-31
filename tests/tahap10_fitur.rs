//! Rasio, gabung klip, layar terbagi, ekspor terpisah, konverter, subtitle dari file, dan pustaka suara.
mod common;
use cutku::commands::*;
use cutku::export::{Codec, Progress, Renderer, Settings, ensure_effects, recommended_kbps, run, run_audio};
use cutku::media::{Library, probe};
use cutku::model::*;
use cutku::{musik, sound, takarir, ubah};
use common::*;
use serde_json::{Value, json};
use std::sync::Arc;

fn go(e: &mut Editor, j: Value) -> Value {
    e.apply(&serde_json::from_value(j).unwrap(), &NoServices).unwrap()
}
fn shot(e: &Editor, l: &Arc<Library>, t: f64) -> (Vec<u8>, u32, u32) {
    let p = e.project().clone();
    ensure_effects(&p, l, &Default::default()).unwrap();
    let (w, h) = p.ratio.size(360);
    (Renderer::new(&p, l, w, h).unwrap().still(ticks(t)).unwrap(), w, h)
}
fn differs(a: &[u8], b: &[u8]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>() as f64 / a.len() as f64
}
fn mixed(e: &Editor, l: &Arc<Library>, s: usize) -> Vec<[f32; 2]> {
    let m: Arc<cutku::audio::Mixer> = Default::default();
    let mut o = vec![[0f32; 2]; s * 48_000];
    m.build(e.project(), l, true).unwrap().fill(0, &mut o);
    o
}

#[test]
fn rasio_mengikuti_klip_pertama() {
    let mut e = editor();
    go(&mut e, json!({"cmd":"set_canvas","follow":true}));
    let tall = import(&mut e, &color_clip("red", 360, 640, 1.0));
    let a = add(&mut e, tall, 0.0, 0.0, 1.0);
    assert_eq!(e.project().ratio, Ratio::Tall);
    // Ukuran yang tidak ada di daftar tetap diikuti persis.
    go(&mut e, json!({"cmd":"delete_clips","clips":[a]}));
    let odd = import(&mut e, &color_clip("blue", 600, 400, 1.0));
    add(&mut e, odd, 0.0, 0.0, 1.0);
    let (w, h) = e.project().ratio.size(400);
    assert_eq!((w, h), (600, 400));
    // Rasio yang dipilih sendiri tidak berubah lagi oleh klip.
    for r in Ratio::ALL {
        go(&mut e, json!({"cmd":"set_canvas","ratio":r}));
        assert!(!e.project().follow);
        let (w, h) = r.size(1080);
        assert!(w % 2 == 0 && h % 2 == 0 && (800..=1080).contains(&w.min(h)), "{} {w}x{h}", r.label());
        let j = serde_json::to_value(e.project()).unwrap();
        assert_eq!(serde_json::from_value::<Project>(j).unwrap().ratio, r);
    }
    go(&mut e, json!({"cmd":"set_canvas","ratio":"1080:1350"}));
    assert_eq!(e.project().ratio, Ratio::Feed);
    go(&mut e, json!({"cmd":"set_canvas","follow":true}));
    assert_eq!(e.project().ratio.size(400), (600, 400));
    // Proyek lama tanpa tanda "follow" tetap memakai rasio lamanya.
    let mut j = serde_json::to_value(Project::new("lama", "Lama")).unwrap();
    j["ratio"] = json!("9:16");
    j.as_object_mut().unwrap().remove("follow");
    let p: Project = serde_json::from_value(j).unwrap();
    assert!(p.ratio == Ratio::Tall && !p.follow);
}

#[test]
fn gabung_klip_dan_klip_gabungan() {
    let l = lib("fitur-gabung");
    let mut e = editor();
    let m = import(&mut e, &sync_clip(640, 360, 30, 5));
    let a = add(&mut e, m, 0.0, 0.0, 4.0);
    go(&mut e, json!({"cmd":"split_clip","clip":a,"at":1.5}));
    let ids: Vec<u64> = e.project().clips().map(|c| c.id).collect();
    assert_eq!(ids.len(), 2);
    go(&mut e, json!({"cmd":"merge_clips","clips":ids}));
    let v: Vec<_> = e.project().clips().cloned().collect();
    assert_eq!((v.len(), v[0].duration()), (1, 4 * TPS));
    // Gabungan: gambar dan suaranya sama dengan sebelum digabung.
    go(&mut e, json!({"cmd":"add_text","text":"Halo","start":0.5,"duration":2.0,"style":{"size":0.2}}));
    wait(&l, e.project());
    let (before, sound) = (shot(&e, &l, 1.2), mixed(&e, &l, 4));
    let ids: Vec<u64> = e.project().clips().map(|c| c.id).collect();
    let undo = e.project().clone();
    go(&mut e, json!({"cmd":"group_clips","clips":ids}));
    let g: Vec<_> = e.project().clips().cloned().collect();
    assert_eq!(g.len(), 1);
    assert!(matches!(g[0].content, Content::Group(_)) && g[0].duration() == 4 * TPS);
    assert!(differs(&before.0, &shot(&e, &l, 1.2).0) < 0.6);
    let s2 = mixed(&e, &l, 4);
    let off = sound.iter().zip(&s2).map(|(a, b)| (a[0] - b[0]).abs()).fold(0.0, f32::max);
    assert!(off < 0.01, "suara gabungan berbeda {off}");
    // Skala berlaku untuk semuanya sekaligus.
    go(&mut e, json!({"cmd":"set_clip","clip":g[0].id,"set":{"scale":0.5}}));
    let (b, w, _) = shot(&e, &l, 1.2);
    assert!(near(px(&b, w, 20, 20), [0; 3], 3));
    go(&mut e, json!({"cmd":"set_clip","clip":g[0].id,"set":{"scale":1.0}}));
    go(&mut e, json!({"cmd":"ungroup","clip":g[0].id}));
    let spans = |p: &Project| {
        let mut v: Vec<_> = p.clips().map(|c| (c.start, c.duration())).collect();
        v.sort();
        v
    };
    assert_eq!(spans(e.project()), spans(&undo));
    assert!(differs(&before.0, &shot(&e, &l, 1.2).0) < 0.6);
}

#[test]
fn layar_terbagi_dan_buram_gerak() {
    let l = lib("fitur-layar");
    let mut e = editor();
    let colors = ["red", "blue", "yellow", "white"];
    let mut ids = vec![];
    for (i, c) in colors.iter().enumerate() {
        let m = import(&mut e, &color_clip(c, 640, 360, 2.0));
        ids.push(add(&mut e, m, i as f64 * 2.0, 0.0, 2.0));
    }
    let undo = e.project().clone();
    for l2 in Layout::ALL {
        let mut e = Editor::new(undo.clone());
        let n = l2.cells().len().min(4);
        if n < 4 {
            let too_many: Command = serde_json::from_value(json!({"cmd":"split_screen","clips":ids,"layout":l2})).unwrap();
            assert!(e.apply(&too_many, &NoServices).is_err());
            assert_eq!(e.project(), &undo);
            go(&mut e, json!({"cmd":"delete_clips","clips":ids[n..]}));
        }
        go(&mut e, json!({"cmd":"split_screen","clips":ids[..n],"layout":l2}));
        let (b, w, h) = shot(&e, &l, 1.0);
        for (i, [x, y, cw, ch]) in l2.cells().iter().enumerate().take(4) {
            let want = [[254, 0, 0], [0, 0, 254], [255, 255, 0], [255; 3]][i];
            // Pojok kanan bawah tiap kotak: di susunan sudut, kotak kecil menutupi tengahnya.
            let at = [((x + cw * 0.3) * w as f32) as u32, ((y + ch * 0.3) * h as f32) as u32];
            assert!(near(px(&b, w, at[0], at[1]), want, 12), "{l2:?} kotak {i}: {:?}", px(&b, w, at[0], at[1]));
        }
    }
    // Buram gerak hanya terasa saat klipnya bergerak.
    let mut e = editor();
    let m = import(&mut e, &color_clip("white", 640, 360, 2.0));
    let c = add(&mut e, m, 0.0, 0.0, 2.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"scale":0.3}}));
    let half = |b: &[u8]| b.chunks(4).filter(|p| (30..225).contains(&p[1])).count();
    let still = shot(&e, &l, 1.0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"motion_blur":1.0}}));
    assert!(differs(&still.0, &shot(&e, &l, 1.0).0) < 0.05);
    go(&mut e, json!({"cmd":"set_keys","clip":c,"prop":"x","keys":[[0.8,-0.4],[1.2,0.4]]}));
    let on = half(&shot(&e, &l, 1.0).0);
    go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"motion_blur":0.0}}));
    let off = half(&shot(&e, &l, 1.0).0);
    println!("piksel setengah terang: {off} tanpa, {on} dengan buram gerak");
    assert!(on > off + 2000);
}

#[test]
fn ekspor_mov_suara_dan_subtitle() {
    let l = lib("fitur-ekspor");
    let mut e = editor();
    let m = import(&mut e, &sync_clip(640, 360, 30, 5));
    add(&mut e, m, 0.0, 0.0, 3.0);
    go(&mut e, json!({"cmd":"set_canvas","fps":25}));
    go(&mut e, json!({"cmd":"add_subtitles","items":[{"start":0.5,"end":1.5,"text":"Halo semua"},{"start":61.25,"end":63.0,"text":"Baris dua\nbaris tiga"}]}));
    let late = e.project().clips().find(|c| c.start > 10 * TPS).unwrap().id;
    go(&mut e, json!({"cmd":"delete_clips","clips":[late]}));
    let d = dir("ekspor-fitur");
    let pr = Progress::default();
    let s = Settings { path: d.join("hasil.mov"), short: 480, fps: 25, codec: Codec::H264, video_kbps: recommended_kbps(480, 25, Codec::H264), audio_kbps: 192, engine: None };
    let r = run(e.project(), &l, &s, &pr).unwrap();
    let j = info(&r.path);
    let v = j["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "video").unwrap();
    assert_eq!((v["height"].as_u64(), rate(&v["r_frame_rate"])), (Some(480), 25.0));
    let b = std::fs::read(&r.path).unwrap();
    assert_eq!(&b[4..12], b"ftypqt  ", "kemasannya harus QuickTime");
    for f in ubah::usable().iter().filter(|f| !f.picture()) {
        let p = d.join(format!("suara.{}", f.ext()));
        let _ = std::fs::remove_file(&p);
        run_audio(e.project(), &l, &p, *f, 192, &pr).unwrap();
        let j = info(&p);
        assert_eq!(j["streams"].as_array().unwrap().len(), 1);
        let m = probe(&p).unwrap();
        assert!(m.kind == MediaKind::Audio && (secs(m.duration) - 3.0).abs() < 0.08, "{f:?} {}", secs(m.duration));
    }
    for ext in ["srt", "txt"] {
        let f = d.join(format!("takarir.{ext}"));
        takarir::save(e.project(), &f).unwrap();
        let v = takarir::read(&takarir::decode(&std::fs::read(&f).unwrap())).unwrap();
        assert!(!v.is_empty() && v[0].2 == "Halo semua", "{v:?}");
    }
}

#[test]
fn ubah_format_dan_perkecil() {
    let d = dir("konversi");
    let src = sync_clip(1280, 720, 30, 6);
    let old = std::fs::metadata(&src).unwrap().len();
    let pr = Progress::default();
    for f in ubah::usable() {
        let out = d.join(format!("hasil.{}", f.ext()));
        let _ = std::fs::remove_file(&out);
        let t = std::time::Instant::now();
        let p = ubah::convert(&src, &out, &ubah::Job { format: *f, limit: None, short: f.picture().then_some(360) }, &pr).unwrap();
        let m = probe(&p).unwrap();
        println!("{:<22} {:>8} byte {:>5} ms", f.label(), std::fs::metadata(&p).unwrap().len(), t.elapsed().as_millis());
        assert!((secs(m.duration) - 6.0).abs() < 0.15, "{f:?} {}", secs(m.duration));
        if f.picture() {
            assert_eq!(m.height, 360, "{f:?}");
        }
    }
    for mb in [0.4, 1.0] {
        let out = d.join(format!("kecil-{mb}.mp4"));
        let _ = std::fs::remove_file(&out);
        let limit = (mb * 1e6) as u64;
        let p = ubah::convert(&src, &out, &ubah::Job { format: ubah::Format::Mp4, limit: Some(limit), short: None }, &pr).unwrap();
        let n = std::fs::metadata(&p).unwrap().len();
        println!("batas {limit}: {n} dari {old}, {}p", probe(&p).unwrap().height);
        assert!(n <= limit && n > limit / 3);
    }
    assert!(ubah::convert(&src, &d.join("mustahil.mp4"), &ubah::Job { format: ubah::Format::Mp4, limit: Some(20_000), short: None }, &pr).is_err());
    // File asli tidak tersentuh, dan nama hasil tidak pernah menimpa.
    assert_eq!(std::fs::metadata(&src).unwrap().len(), old);
    assert_ne!(ubah::target(&src, src.parent().unwrap(), ubah::Format::Mp4), src);
}

#[test]
fn subtitle_dari_file_dan_pencarian() {
    let t = |s: &str| takarir::read(s).unwrap().into_iter().map(|(a, b, t)| (secs(a), secs(b), t)).collect::<Vec<_>>();
    assert_eq!(t("1\n00:00:01,500 --> 00:00:03,000\n<i>Halo</i>\nsemua\n\n2\n00:01:00,000 --> 00:01:02,250\n2024\n"), [(1.5, 3.0, "Halo\nsemua".into()), (60.0, 62.25, "2024".into())]);
    assert_eq!(t("WEBVTT\n\nNOTE catatan\n\n00:01.000 --> 00:02.000 align:start position:0%\nHai\n"), [(1.0, 2.0, "Hai".into())]);
    assert_eq!(t("[ar:Uji]\n[00:01.50]Baris satu\n[00:04.00]Baris dua\n"), [(1.5, 4.0, "Baris satu".into()), (4.0, 7.0, "Baris dua".into())]);
    assert_eq!(t("00:05 Halo\n00:08 Dunia\n")[0], (5.0, 8.0, "Halo".into()));
    assert!(takarir::read("cuma teks biasa").is_err());
    assert_eq!(takarir::decode(b"\xff\xfeH\0a\0i\0"), "Hai");
    assert_eq!(takarir::decode(b"caf\xe9"), "café");
    for w in ["um", "Uhh,", "eee", "hmm...", "Ehm"] {
        assert!(takarir::filler(w), "{w}");
    }
    for w in ["ember", "umum", "emas", "aman", "ibu", "ah-li", "ham"] {
        assert!(!takarir::filler(w), "{w}");
    }
    let w: Vec<takarir::Line> = [(0.0, 0.4, "Saya"), (0.5, 0.9, "um"), (1.0, 1.4, "suka"), (3.4, 3.9, "kopi")].map(|(a, b, t)| (ticks(a), ticks(b), t.to_string())).to_vec();
    let v = takarir::clutter(&w, None, (0, 4 * TPS), 1.0);
    assert_eq!(v.iter().map(|c| c.pause).collect::<Vec<_>>(), [false, true]);
    assert!(secs(v[1].to - v[1].from) > 1.6 && secs(v[1].to - v[1].from) < 2.0);
    // Salah ketik tetap ketemu, kata lain tidak.
    assert!(takarir::score("saya pergi ke pasar pagi", "pasar") > takarir::score("saya pergi ke pasar pagi", "psar"));
    assert!(takarir::score("saya pergi ke pasar pagi", "psar") > 0.3);
    assert!(takarir::score("saya pergi ke pasar pagi", "gunung") < 0.3);
}

#[test]
fn musik_dan_efek_suara_layak_dengar() {
    use rayon::prelude::*;
    let d = dir("suara");
    assert_eq!(musik::Song::all().len(), 72);
    let songs: Vec<_> = musik::Song::all().into_iter().enumerate().filter(|(i, _)| i % 7 == 0 || i % 6 == 0).map(|x| x.1).collect();
    let bad: Vec<String> = songs
        .par_iter()
        .filter_map(|s| {
            let o = s.render();
            let peak = o.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
            let l = sound::loudness(&o);
            // Bagian tengah tidak boleh bolong lebih dari satu detik.
            let gap = o[48_000..o.len() - 3 * 48_000].chunks(48_000).filter(|c| c.iter().all(|v| v[0].abs() < 0.003)).count();
            let hz: f32 = o.iter().map(|v| v[0]).sum::<f32>() / o.len() as f32;
            println!("{:<9} {:<22} {:>5.1} dtk puncak {peak:.2} keras {l:>6.1} LUFS bolong {gap} geser {hz:.4}", format!("{:?}", s.mood), s.name(), o.len() as f32 / 48e3);
            (!(0.2..=1.0).contains(&peak) || !(-26.0..=-9.0).contains(&l) || gap > 0 || hz.abs() > 0.02 || !o.iter().flatten().all(|v| v.is_finite())).then(|| s.name().to_string())
        })
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
    let names: std::collections::HashSet<_> = musik::Song::all().iter().map(|s| s.name()).collect();
    assert_eq!(names.len(), 72);
    // Ketukan yang dibaca dari lagunya cocok dengan temponya.
    let s = musik::Song { mood: musik::Mood::Edm, n: 0 };
    let f = d.join("edm.wav");
    write_wav(&f, &s.render()[..20 * 48_000]);
    let l = lib("fitur-musik");
    let a = l.asset(&probe(&f).unwrap());
    l.wait_ready(&a, &Default::default()).unwrap();
    let b = sound::beats(a.pcm.read().unwrap().as_ref().unwrap());
    let step = secs(b[b.len() - 1] - b[0]) / (b.len() - 1) as f64;
    println!("tempo {} BPM, terbaca {:.1}", s.bpm(), 60.0 / step);
    assert!([1.0, 2.0, 0.5].iter().any(|k| (60.0 / step * k - s.bpm() as f64).abs() < 2.0));
    let mut seen = std::collections::HashSet::new();
    for x in musik::SFX {
        assert!(seen.insert(x.name) && x.group < musik::SFX_GROUPS.len());
        let o = x.render();
        let peak = o.iter().flatten().fold(0f32, |m, v| m.max(v.abs()));
        let e: f32 = o.iter().map(|v| v[0] * v[0]).sum::<f32>();
        assert!((0.8..=0.9).contains(&peak) && e > 1.0 && x.seconds() < 20.0, "{} puncak {peak} tenaga {e} {} dtk", x.name, x.seconds());
    }
    println!("{} efek suara", musik::SFX.len());
}
fn write_wav(f: &std::path::Path, d: &[[f32; 2]]) {
    let n = d.len() as u32 * 4;
    let mut b = [&b"RIFF"[..], &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &2u16.to_le_bytes(), &48_000u32.to_le_bytes(), &192_000u32.to_le_bytes(), &4u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &n.to_le_bytes()].concat();
    b.extend(d.iter().flatten().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
    std::fs::write(f, b).unwrap();
}

/// Ucapan menjadi nyanyian: nadanya jatuh di tangga nada dan ada iringannya.
#[test]
fn ucapan_menjadi_lagu_dan_suara_dijernihkan() {
    let l = lib("fitur-lagu");
    let mut e = editor();
    let m = import(&mut e, &speech_wav());
    let d = secs(e.project().media[0].duration);
    let c = add(&mut e, m, 0.0, 0.0, d);
    wait(&l, e.project());
    let n = d as usize;
    let plain = mixed(&e, &l, n);
    for (k, set) in [("jernih", json!({"enhance":1.0})), ("pelan", json!({"pitch":-3}))] {
        go(&mut e, json!({"cmd":"set_clip","clip":c,"set":{"sound":set}}));
        let o = mixed(&e, &l, n);
        let d = o.iter().zip(&plain).map(|(a, b)| (a[0] - b[0]).abs()).sum::<f32>() / o.len() as f32;
        assert!(d > 0.0005, "{k} {d}");
    }
    for mood in [musik::Mood::Pop, musik::Mood::Lofi] {
        let t = std::time::Instant::now();
        let o = sound::song(&plain, mood);
        let l = sound::loudness(&o);
        println!("{mood:?}: {:.1} dtk ucapan, {:.1} dtk lagu, {l:.1} LUFS, {} ms", n, o.len() as f64 / 48e3, t.elapsed().as_millis());
        assert!(o.len() + 48_000 >= plain.len() && (-24.0..=-8.0).contains(&l));
        assert!(o.iter().flatten().all(|v| v.abs() <= 1.0));
        write_wav(&dir("suara").join(format!("lagu-{mood:?}.wav")), &o);
    }
}

#[test]
fn mode_proxy_bisa_dimatikan() {
    let l = lib("fitur-proxy");
    let m = probe(&sync_clip(1920, 1080, 30, 2)).unwrap();
    for (light, want) in [(true, 960), (false, 1920), (true, 960)] {
        cutku::media::set_proxy(light);
        l.reload();
        let a = l.asset(&m);
        l.wait_ready(&a, &Default::default()).unwrap();
        let r = l.wait_proxy(&a, &Default::default()).unwrap();
        assert_eq!(image::load_from_memory(&r.bytes(0).unwrap()).unwrap().width(), want);
    }
}

/// Butuh internet: `cargo test --test tahap10_fitur daring -- --ignored`.
#[test]
#[ignore]
fn pustaka_daring_nyata() {
    let d = dir("daring");
    for music in [true, false] {
        let (v, n) = cutku::pustaka::search(if music { "guitar" } else { "rain" }, music, 1).unwrap();
        println!("{} hasil dari {n}", v.len());
        assert!(v.len() > 3);
        let m = v.iter().take(4).find_map(|h| cutku::pustaka::fetch(h, &d, &Default::default(), &|_| ()).inspect_err(|e| println!("{e:#}")).ok()).unwrap();
        println!("{} {:.1} dtk {:?}", m.name, secs(m.duration), cutku::pustaka::rights(&m, &[]));
        assert!(m.has_audio);
    }
}
