mod common;
use cutku::audio::Mixer;
use cutku::commands::*;
use cutku::export::Renderer;
use cutku::media::Pcm;
use cutku::model::*;
use cutku::store::Store;
use common::*;
use std::sync::Arc;

fn fake(kind: MediaKind, secs: f64) -> Media {
    Media { id: 0, path: format!("x{secs}"), name: "x".into(), kind, duration: ticks(secs), width: 1920, height: 1080, fps: 30.0, has_audio: true, hdr: false, size: 1, mtime: 1, credit: String::new() }
}
fn with(secs: f64) -> (Editor, u64) {
    let mut e = editor();
    let m = e.apply(&Command::AddMedia { media: fake(MediaKind::Video, secs) }, &NoServices).unwrap()["media"].as_u64().unwrap();
    (e, m)
}
fn cmd(j: serde_json::Value) -> Command {
    serde_json::from_value(j).unwrap()
}
use serde_json::json;

#[test]
fn potong_trim_geser_undo() {
    let (mut e, m) = with(10.0);
    let c = add(&mut e, m, 0.0, 0.0, 10.0);
    let r = e.apply(&cmd(json!({"cmd":"split_clip","clip":c,"at":4.0})), &NoServices).unwrap();
    let right = r["new_clips"][0].as_u64().unwrap();
    assert_eq!(e.project().clip(c).unwrap().end(), ticks(4.0));
    assert_eq!(e.project().clip(right).unwrap().src_in, ticks(4.0));
    // trim dengan ripple menarik klip kanan
    e.apply(&cmd(json!({"cmd":"trim_clip","clip":c,"edge":"end","to":3.0,"ripple":true})), &NoServices).unwrap();
    assert_eq!(e.project().clip(right).unwrap().start, ticks(3.0));
    // trim awal tidak boleh melewati awal media, dan tidak menabrak tetangga
    e.apply(&cmd(json!({"cmd":"trim_clip","clip":right,"edge":"start","to":0.0})), &NoServices).unwrap();
    assert_eq!(e.project().clip(right).unwrap().start, ticks(3.0));
    // geser ke tempat yang terisi: pindah ke track baru, tidak menimpa
    e.apply(&cmd(json!({"cmd":"move_clip","clip":right,"start":1.0})), &NoServices).unwrap();
    let (t1, t2) = (e.project().find(c).unwrap().0.id, e.project().find(right).unwrap().0.id);
    assert_ne!(t1, t2);
    let last = e.project().clone();
    let mut n = 0;
    while e.undo().is_some() {
        n += 1;
    }
    assert_eq!(n, e_undo_expected());
    assert_eq!(e.project().clips().count(), 0);
    while e.redo().is_some() {}
    assert_eq!(*e.project(), last);
}
fn e_undo_expected() -> usize {
    // media, klip, potong, trim, geser (trim awal yang tertahan tidak mengubah apa pun)
    5
}

#[test]
fn klip_tidak_pernah_bertumpuk() {
    // Urutan perintah acak; aturan dasar timeline harus selalu benar.
    let (mut e, m) = with(20.0);
    let mut r = 12345u64;
    let mut rnd = |n: u64| {
        r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (r >> 33) % n
    };
    for _ in 0..1500 {
        let ids: Vec<u64> = e.project().clips().map(|c| c.id).collect();
        let pick = |x: u64| ids.get(x as usize % ids.len().max(1)).copied().unwrap_or(0);
        let t = rnd(3000) as f64 / 100.0;
        let id = pick(rnd(1000));
        let c = match rnd(9) {
            0 | 1 => json!({"cmd":"add_clip","media":m,"start":t,"in":1.0,"out":1.0 + rnd(500) as f64 / 100.0 + 0.1}),
            2 => json!({"cmd":"split_clip","clip":id,"at":t}),
            3 => json!({"cmd":"move_clip","clip":id,"start":t}),
            4 => json!({"cmd":"trim_clip","clip":id,"edge":"start","to":t,"ripple":rnd(2)==0}),
            5 => json!({"cmd":"trim_clip","clip":id,"edge":"end","to":t,"ripple":rnd(2)==0}),
            6 => json!({"cmd":"set_clip","clip":id,"set":{"speed":0.25 + rnd(300) as f64 / 100.0}}),
            7 => json!({"cmd":"set_clip","clip":id,"set":{"speed_ramp":[{"p":0.0,"v":1.0},{"p":0.5,"v":0.3 + rnd(40) as f64 / 10.0},{"p":1.0,"v":1.0}]}}),
            _ => json!({"cmd":"delete_clips","clips":[id],"ripple":rnd(2)==0}),
        };
        let _ = e.apply(&cmd(c.clone()), &NoServices);
        for t in &e.project().tracks {
            for w in t.clips.windows(2) {
                assert!(w[0].end() <= w[1].start, "tumpang tindih setelah {c}: {} > {}", w[0].end(), w[1].start);
            }
            for c in &t.clips {
                assert!(c.start >= 0 && c.src_in >= 0 && c.src_out <= ticks(20.0) && c.src_out > c.src_in, "{c:?}");
            }
        }
    }
    let end = e.project().clone();
    while e.undo().is_some() {}
    while e.redo().is_some() {}
    // Undo dibatasi 500 langkah, tetapi hasil akhirnya harus kembali sama.
    assert_eq!(*e.project(), end);
}

#[test]
fn kurva_kecepatan_konsisten() {
    let s = Speed::Ramp(vec![SpeedPoint { p: 0.0, v: 1.0 }, SpeedPoint { p: 0.4, v: 4.0 }, SpeedPoint { p: 0.6, v: 0.5 }, SpeedPoint { p: 1.0, v: 1.0 }]).sanitized();
    let len = 2_400_000.0;
    let mut last = -1.0;
    for i in 0..=100 {
        let x = len * i as f64 / 100.0;
        let t = s.time_at(x, len);
        assert!(t > last);
        last = t;
        assert!((s.src_at(t, len) - x).abs() < 1.0, "{x}");
    }
    let (a, b) = s.split(0.5);
    let whole = s.time_at(len, len);
    let halves = a.time_at(len / 2.0, len / 2.0) + b.time_at(len / 2.0, len / 2.0);
    assert!((whole - halves).abs() < 2.0);
}

#[test]
fn simpan_otomatis_dan_pulih_setelah_crash() {
    let d = dir("simpan").join(format!("{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    // Proses anak menyimpan lalu mati tanpa menutup sesi.
    let mut s = Store::new(d.clone()).unwrap();
    let (mut e, m) = with(5.0);
    s.begin_session("tes").unwrap();
    add(&mut e, m, 0.0, 0.0, 5.0);
    s.save(e.snapshot());
    s.flush();
    assert!(Store::new(d.clone()).unwrap().crashed().is_empty(), "sesi yang masih hidup bukan crash");
    // Tiru mati mendadak: kunci lepas, file sesi tertinggal.
    let left: Vec<_> = std::fs::read_dir(d.join("sessions")).unwrap().flatten().map(|e| e.path()).collect();
    s.end_session();
    std::fs::write(&left[0], "tes").unwrap();
    let s2 = Store::new(d.clone()).unwrap();
    assert_eq!(s2.crashed(), vec!["tes".to_string()]);
    assert_eq!(s2.load("tes").unwrap(), *e.project());
    // File utama rusak: cadangan dipakai.
    s2.save(e.snapshot());
    s2.flush();
    std::fs::write(cutku::store::project_path(&d, "tes"), b"{rusak").unwrap();
    assert_eq!(s2.load("tes").unwrap(), *e.project());
}

#[test]
fn proxy_cepat_dan_file_asli_utuh() {
    let p = sync_clip(1280, 720, 30, 4);
    let before = hash(&p);
    let l = lib("proxy");
    let mut e = editor();
    let m = import(&mut e, &p);
    let media = e.project().media(m).unwrap().clone();
    assert_eq!((media.width, media.height, media.fps.round() as i32, media.has_audio), (1280, 720, 30, true));
    let a = l.asset(&media);
    let r = l.wait_proxy(&a, &Default::default()).unwrap();
    assert_eq!(r.len(), 120);
    assert_eq!((r.decode(0).unwrap().w, r.decode(0).unwrap().h), (960, 540));
    // Kilat harus muncul tepat di frame 30 (1,0 dtk).
    let lum = |i: usize| r.decode(i).unwrap().data.chunks(4).map(|c| c[1] as f64).sum::<f64>() / (960.0 * 540.0);
    assert!(lum(29) < 180.0 && lum(30) > 240.0, "{} {}", lum(29), lum(30));
    let t = std::time::Instant::now();
    for i in 0..60 {
        r.decode(i).unwrap();
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / 60.0;
    println!("dekode proxy: {ms:.2} ms per frame");
    assert!(ms < 16.0);
    assert_eq!(before, hash(&p));
}

#[test]
fn campuran_audio() {
    let p = sync_clip(320, 180, 30, 4);
    let l = lib("audio");
    let mut e = editor();
    let m = import(&mut e, &p);
    let c = add(&mut e, m, 1.0, 0.0, 4.0);
    wait(&l, e.project());
    let render = |e: &Editor, from: f64, len: f64| {
        let mix = Arc::new(Mixer::default()).build(e.project(), &l, true).unwrap();
        let mut b = vec![[0f32; 2]; (len * 48000.0) as usize];
        mix.fill((from * 48000.0) as i64, &mut b);
        b
    };
    let onset = |b: &[[f32; 2]]| b.iter().position(|v| v[0].abs() > 0.2).map(|i| i as f64 / 48000.0);
    let rms = |b: &[[f32; 2]]| (b.iter().map(|v| v[0] * v[0]).sum::<f32>() / b.len() as f32).sqrt();
    // Bunyi di detik 1 sumber = detik 2 timeline.
    let t = onset(&render(&e, 0.0, 5.0)).unwrap();
    assert!((t - 2.0).abs() < 0.003, "{t}");
    let full = rms(&render(&e, 2.02, 0.05));
    e.apply(&cmd(json!({"cmd":"set_clip","clip":c,"set":{"volume":0.5}})), &NoServices).unwrap();
    assert!((rms(&render(&e, 2.02, 0.05)) / full - 0.5).abs() < 0.02);
    e.apply(&cmd(json!({"cmd":"set_clip","clip":c,"set":{"fade_in":2.0}})), &NoServices).unwrap();
    assert!((rms(&render(&e, 2.0, 0.1)) / full - 0.25).abs() < 0.06);
    e.undo();
    e.undo();
    // Kecepatan 2x dengan nada dijaga: bunyi maju, frekuensinya tetap 1 kHz.
    for (keep, hz) in [(true, 1000.0), (false, 2000.0)] {
        e.apply(&cmd(json!({"cmd":"set_clip","clip":c,"set":{"speed":2.0,"keep_pitch":keep}})), &NoServices).unwrap();
        let b = render(&e, 0.0, 4.0);
        let t = onset(&b).unwrap();
        assert!((t - 1.5).abs() < 0.025, "nada dijaga={keep}: {t}");
        let i = (1.51 * 48000.0) as usize;
        let z = b[i..i + 960].windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count() as f64 / 0.02;
        assert!((z - hz).abs() < hz * 0.12, "nada dijaga={keep}: {z} Hz");
    }
    // Campuran keras tetap di bawah 1.
    e.apply(&cmd(json!({"cmd":"set_clip","clip":c,"set":{"speed":1.0,"volume":4.0}})), &NoServices).unwrap();
    assert!(render(&e, 0.0, 5.0).iter().all(|v| v[0].abs() <= 1.0));
    let _ = Pcm::open(std::path::Path::new("tidak-ada")).is_err();
}

/// Gambar tembus pandang tetap berwarna: oranye 50% di atas kanvas hitam menjadi oranye gelap.
#[test]
fn gambar_tembus_pandang_tetap_berwarna() {
    let l = lib("tembus");
    let f = dir("media").join("tembus.png");
    ff(&["-f", "lavfi", "-i", "color=c=0xFF8020@0.5:s=640x360,format=rgba", "-frames:v", "1"], &f);
    let mut e = editor();
    let m = import(&mut e, &f);
    add(&mut e, m, 0.0, 0.0, 2.0);
    wait(&l, e.project());
    let i = Renderer::new(e.project(), &l, 640, 360).unwrap().still(ticks(1.0)).unwrap();
    assert!(near(px(&i, 640, 320, 180), [128, 64, 16], 4), "{:?}", px(&i, 640, 320, 180));
}

#[test]
fn gambar_rasio_crop_teks_dan_transisi() {
    let l = lib("gambar");
    let (red, blue) = (color_clip("red", 640, 360, 2.0), color_clip("blue", 640, 360, 2.0));
    let mut e = editor();
    let (r, b) = (import(&mut e, &red), import(&mut e, &blue));
    let (c1, c2) = (add(&mut e, r, 0.0, 0.0, 2.0), add(&mut e, b, 2.0, 0.0, 2.0));
    wait(&l, e.project());
    let shot = |e: &Editor, t: f64| {
        let (w, h) = e.project().ratio.size(360);
        let p = e.project().clone();
        (Renderer::new(&p, &l, w, h).unwrap().still(ticks(t)).unwrap(), w, h)
    };
    let (i, w, _) = shot(&e, 1.0);
    assert!(near(px(&i, w, 320, 180), [255, 0, 0], 6), "{:?}", px(&i, w, 320, 180));
    // 9:16: klip lebar dipaskan, atas-bawah hitam
    e.apply(&cmd(json!({"cmd":"set_canvas","ratio":"9:16"})), &NoServices).unwrap();
    let (i, w, h) = shot(&e, 1.0);
    assert_eq!((w, h), (360, 640));
    assert!(near(px(&i, w, 180, 320), [255, 0, 0], 6) && near(px(&i, w, 180, 20), [0, 0, 0], 2));
    e.apply(&cmd(json!({"cmd":"set_canvas","ratio":"1:1"})), &NoServices).unwrap();
    assert_eq!(shot(&e, 1.0).1, 360);
    e.apply(&cmd(json!({"cmd":"set_canvas","ratio":"16:9"})), &NoServices).unwrap();
    // Crop kiri-kanan separuh: bingkai jadi lebih sempit
    e.apply(&cmd(json!({"cmd":"set_clip","clip":c1,"set":{"crop":{"left":0.25,"right":0.25}}})), &NoServices).unwrap();
    let (i, w, _) = shot(&e, 1.0);
    assert!(near(px(&i, w, 320, 180), [255, 0, 0], 6) && near(px(&i, w, 60, 180), [0, 0, 0], 2));
    e.undo();
    // Transisi larut: tepat di potongan, campuran separuh
    e.apply(&cmd(json!({"cmd":"set_transition","clip":c2,"kind":"dissolve","duration":1.0})), &NoServices).unwrap();
    let (i, w, _) = shot(&e, 2.0);
    let c = px(&i, w, 320, 180);
    assert!((c[0] - 128).abs() < 12 && (c[2] - 128).abs() < 12, "{c:?}");
    e.apply(&cmd(json!({"cmd":"set_transition","clip":c2,"kind":"wipe_left","duration":1.0})), &NoServices).unwrap();
    let (i, w, _) = shot(&e, 2.0);
    assert!(px(&i, w, 20, 180)[0] > 240 && px(&i, w, 620, 180)[2] > 240);
    // Teks tampak di depan
    e.apply(&cmd(json!({"cmd":"add_text","text":"HALO","start":0.0,"duration":2.0,"style":{"size":0.3,"shadow":false}})), &NoServices).unwrap();
    let (i, _, _) = shot(&e, 1.0);
    let white = i.chunks(4).filter(|c| c[0] > 240 && c[1] > 240 && c[2] > 240).count();
    assert!(white > 3000, "piksel teks: {white}");
    // Fade video
    e.apply(&cmd(json!({"cmd":"set_clip","clip":c1,"set":{"video_fade_in":1.0}})), &NoServices).unwrap();
    let (i, w, _) = shot(&e, 0.5);
    assert!((px(&i, w, 20, 20)[0] - 128).abs() < 10);
}
