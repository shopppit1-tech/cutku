//! Menghitung lapisan yang terlihat pada satu waktu. Dipakai pratinjau dan ekspor.
use crate::media::Library;
use crate::model::*;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Wipe {
    #[default]
    None,
    Left(f32),
    Up(f32),
    Circle(f32),
    Right(f32),
    Down(f32),
    Split(f32),
    Clock(f32),
    Blinds(f32),
    Diagonal(f32),
    Star(f32),
    /// Bentuk lain menurut nomornya di shader.
    Shape(u8, f32),
}

#[derive(Clone, Debug)]
pub enum Source {
    Media { media: Media, time: Ticks },
    Text(TextStyle),
    /// Gambar yang sudah tergabung di bawahnya.
    Adjust,
    /// Beberapa lapisan digambar dulu ke satu gambar seukuran kanvas. Lebih dari satu
    /// lintasan dirata-rata (buram gerak); satu lintasan = klip gabungan.
    Group(Vec<Vec<Layer>>),
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub clip: u64,
    pub source: Source,
    /// Titik tengah; 0,0 = tengah kanvas, 0.5 = tepi.
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub rotation: f32,
    pub opacity: f32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub crop: Crop,
    pub color: ColorAdj,
    pub lut: Option<Lut>,
    pub chroma: Option<Chroma>,
    pub mask: Option<Mask>,
    pub denoise: f32,
    pub remove_bg: bool,
    /// Koreksi stabilisasi di ruang gambar: dx, dy, sudut, skala.
    pub stab: Option<[f32; 4]>,
    pub wipe: Wipe,
    /// Usapan dihitung di ruang klip, bukan kanvas (animasi).
    pub wipe_local: bool,
    pub blend: Blend,
    /// Efek yang berjalan; speed 0 = tidak bergerak.
    pub fx: Vec<Fx>,
    /// Detik sejak awal klip, untuk efek yang bergerak.
    pub time: f32,
    pub filter: Option<Filter>,
    pub grade: Option<Grade>,
    pub skin: f32,
    pub bg_blur: f32,
    pub cutout: Option<Outline>,
    /// Bagian teks yang sudah muncul (mesin ketik), 0..1.
    pub reveal: f32,
    /// Posisi di dalam klip 0..1, untuk kata yang disorot.
    pub progress: f32,
    /// Salinan klip utama yang diburamkan untuk mengisi tepi kanvas: kekuatannya.
    pub ghost: f32,
    /// Lebar dan tinggi yang dimampatkan atau ditarik transisi.
    pub stretch: (f32, f32),
    pub skin_bright: f32,
    pub skin_tone: f32,
    pub figure: Figure,
    pub relight: Option<Relight>,
    /// Pembesaran terbesar yang mungkin dibutuhkan klip ini, untuk ukuran dekode.
    pub reach: f32,
}
impl Layer {
    /// Perlu siluet orang.
    pub fn needs_matte(&self) -> bool {
        self.remove_bg || self.bg_blur > 0.0 || self.figure.needs_matte() || self.fx.iter().any(|f| f.kind.body())
    }
    /// Lapisan kosong di tengah kanvas.
    fn plain(clip: u64, source: Source) -> Layer {
        Layer {
            clip,
            source,
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            opacity: 1.0,
            flip_h: false,
            flip_v: false,
            crop: Crop::default(),
            color: ColorAdj::default(),
            lut: None,
            chroma: None,
            mask: None,
            denoise: 0.0,
            remove_bg: false,
            stab: None,
            wipe: Wipe::None,
            wipe_local: false,
            blend: Blend::Normal,
            fx: vec![],
            time: 0.0,
            filter: None,
            grade: None,
            skin: 0.0,
            bg_blur: 0.0,
            cutout: None,
            reveal: 1.0,
            progress: 0.0,
            ghost: 0.0,
            stretch: (1.0, 1.0),
            skin_bright: 0.0,
            skin_tone: 0.0,
            figure: Figure::default(),
            relight: None,
            reach: 1.0,
        }
    }
    /// Lapisan media di dalamnya, sampai yang paling dalam.
    pub fn leaves(&self) -> Vec<&Layer> {
        match &self.source {
            Source::Group(v) => v.iter().flatten().flat_map(|l| l.leaves()).collect(),
            _ => vec![self],
        }
    }
}

/// Posisi titik sumber (0..1) di kanvas untuk satu klip media.
pub fn source_to_canvas(p: &Project, c: &Clip, t: Ticks, sx: f32, sy: f32) -> Option<(f32, f32)> {
    let m = p.media(c.media_id()?)?;
    let a = p.ratio.aspect() as f32;
    let (w, h) = fitted(a, m.width as f32 / m.height.max(1) as f32, c.crop);
    let s = c.value(Prop::Scale, t);
    let (cw, ch) = ((1.0 - c.crop.left - c.crop.right).max(0.01), (1.0 - c.crop.top - c.crop.bottom).max(0.01));
    let mut u = (sx - c.crop.left) / cw - 0.5;
    let mut v = (sy - c.crop.top) / ch - 0.5;
    if c.transform.flip_h {
        u = -u;
    }
    if c.transform.flip_v {
        v = -v;
    }
    let (dx, dy) = (u * w * s * a, v * h * s);
    let r = c.value(Prop::Rotation, t).to_radians();
    let (rx, ry) = (dx * r.cos() - dy * r.sin(), dx * r.sin() + dy * r.cos());
    Some((c.value(Prop::X, t) + rx / a, c.value(Prop::Y, t) + ry))
}

/// Kebalikan `source_to_canvas`: titik kanvas ke titik sumber (0..1).
pub fn canvas_to_source(p: &Project, c: &Clip, t: Ticks, x: f32, y: f32) -> Option<(f32, f32)> {
    let m = p.media(c.media_id()?)?;
    let a = p.ratio.aspect() as f32;
    let (w, h) = fitted(a, m.width as f32 / m.height.max(1) as f32, c.crop);
    let s = c.value(Prop::Scale, t).max(0.001);
    let (rx, ry) = ((x - c.value(Prop::X, t)) * a, y - c.value(Prop::Y, t));
    let r = -c.value(Prop::Rotation, t).to_radians();
    let (dx, dy) = (rx * r.cos() - ry * r.sin(), rx * r.sin() + ry * r.cos());
    let (mut u, mut v) = (dx / (w * s * a), dy / (h * s));
    if c.transform.flip_h {
        u = -u;
    }
    if c.transform.flip_v {
        v = -v;
    }
    Some(((u + 0.5) * (1.0 - c.crop.left - c.crop.right) + c.crop.left, (v + 0.5) * (1.0 - c.crop.top - c.crop.bottom) + c.crop.top))
}

/// Ukuran klip (bagian dari kanvas) saat dipaskan utuh ke kanvas.
pub fn fitted(canvas: f32, media: f32, crop: Crop) -> (f32, f32) {
    let a = media * (1.0 - crop.left - crop.right).max(0.01) / (1.0 - crop.top - crop.bottom).max(0.01);
    if a >= canvas { (1.0, canvas / a) } else { (a / canvas, 1.0) }
}

/// (jenis transisi, progres 0..1, apakah klip ini yang masuk)
pub type InTransition = Option<(TransitionKind, f32, bool)>;

/// Jendela transisi di awal klip ke-`i`: (mulai, lama, ada klip sebelumnya).
pub fn transition_window(t: &Track, i: usize) -> Option<(Ticks, Ticks, bool)> {
    let c = &t.clips[i];
    let tr = c.transition?;
    let prev = i.checked_sub(1).map(|j| &t.clips[j]).filter(|p| (p.end() - c.start).abs() <= TPS / 50);
    Some(match prev {
        Some(p) => {
            let d = tr.duration.min(p.duration()).min(c.duration()).max(1);
            (c.start - d / 2, d, true)
        }
        None => (c.start, tr.duration.min(c.duration()).max(1), false),
    })
}

/// Klip aktif pada track, termasuk pasangan transisinya.
pub fn active(t: &Track, at: Ticks) -> Vec<(&Clip, InTransition)> {
    let mut out: Vec<(&Clip, InTransition)> = vec![];
    for (i, c) in t.clips.iter().enumerate() {
        if let Some((a, d, paired)) = transition_window(t, i)
            && at >= a
            && at < a + d
        {
            let kind = c.transition.unwrap().kind;
            let k = (at - a) as f32 / d as f32;
            if paired {
                let p = &t.clips[i - 1];
                out.retain(|x| x.0.id != p.id);
                out.push((p, Some((kind, k, false))));
            }
            out.push((c, Some((kind, k, true))));
        } else if at >= c.start && at < c.end() && !out.iter().any(|x| x.0.id == c.id) {
            out.push((c, None));
        }
    }
    out
}

fn smooth(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}
/// Cepat di awal, lembut di akhir.
fn settle(k: f32) -> f32 {
    1.0 - (1.0 - k).powi(3)
}
fn still(kind: FxKind, amount: f32) -> Fx {
    Fx { kind, amount, speed: 0.0 }
}

/// `k` = 0 saat klip belum terlihat, 1 saat sudah di tempatnya. `out`: arah keluar.
fn animate(l: &mut Layer, kind: AnimKind, k: f32, out: bool, text: bool) {
    use AnimKind::*;
    let e = settle(k);
    let far = 1.0 - e;
    let dir = if out { -1.0 } else { 1.0 };
    match kind {
        Fade => l.opacity *= k,
        SlideLeft => l.x += far * dir,
        SlideRight => l.x -= far * dir,
        SlideUp => l.y += far * dir,
        SlideDown => l.y -= far * dir,
        ZoomIn => {
            l.scale *= 0.3 + 0.7 * e;
            l.opacity *= (k * 2.0).min(1.0);
        }
        ZoomOut => {
            l.scale *= 1.0 + far;
            l.opacity *= (k * 2.0).min(1.0);
        }
        Spin => {
            l.rotation -= far * 180.0 * dir;
            l.scale *= 0.2 + 0.8 * e;
            l.opacity *= (k * 2.0).min(1.0);
        }
        Bounce => {
            // Pegas teredam yang berakhir tepat di ukuran asli.
            let b = 1.0 - (-6.0 * k).exp() * (k * 14.0).cos() * (1.0 - k);
            l.scale *= b.max(0.0);
        }
        Blur => {
            l.fx.insert(0, still(FxKind::Blur, 1.0 - k));
            l.opacity *= (k * 1.5).min(1.0);
        }
        Wipe => {
            l.wipe_local = true;
            l.wipe = if out { crate::scene::Wipe::Left(e) } else { crate::scene::Wipe::Right(e) };
        }
        Glitch => {
            l.fx.insert(0, Fx { kind: FxKind::Glitch, amount: 1.0 - k, speed: 2.0 });
            l.opacity *= (k * 3.0).min(1.0);
        }
        Typewriter if text => l.reveal = l.reveal.min(k),
        Typewriter => {
            l.wipe_local = true;
            l.wipe = crate::scene::Wipe::Right(k);
        }
        _ => {}
    }
}
/// `t`: putaran ke berapa (1 = satu periode).
fn looping(l: &mut Layer, kind: AnimKind, t: f32) {
    use AnimKind::*;
    let w = (t * std::f32::consts::TAU).sin();
    match kind {
        Pulse => l.scale *= 1.0 + 0.08 * w,
        Sway => l.rotation += 7.0 * w,
        Float => l.y += 0.025 * w,
        Shake => {
            l.x += 0.008 * (t * 41.0).sin();
            l.y += 0.008 * (t * 53.0).cos();
            l.rotation += 1.2 * (t * 47.0).sin();
        }
        Rotate => l.rotation += t.fract() * 360.0,
        Blink => l.opacity *= 0.5 + 0.5 * (t * std::f32::consts::TAU).cos(),
        Heartbeat => {
            let p = t.fract();
            let b = |c: f32| (-((p - c) / 0.06).powi(2)).exp();
            l.scale *= 1.0 + 0.16 * b(0.12) + 0.1 * b(0.34);
        }
        _ => {}
    }
}

/// Nomor bentuk usapan di shader.
fn shape(kind: TransitionKind) -> u8 {
    use TransitionKind as T;
    match kind {
        T::Heart => 11,
        T::Diamond => 12,
        T::Hexagons => 13,
        T::VBlinds => 14,
        T::Checker => 15,
        T::Mosaic => 16,
        T::Ink => 17,
        T::WaveEdge => 18,
        T::Cross => 19,
        T::SplitV => 20,
        T::DiagonalBack => 21,
        T::Fan => 22,
        T::Stripes => 23,
        T::Dots => 24,
        T::Spiral => 25,
        T::Zigzag => 26,
        T::Burn => 27,
        T::Triangle => 28,
        T::Slices => 29,
        T::Brush => 30,
        T::Clouds => 31,
        T::Iris => 32,
        T::Box => 33,
        T::Scatter => 34,
        T::Bars => 35,
        T::BarsUp => 36,
        T::Curtain => 37,
        T::Ring => 38,
        _ => 0,
    }
}
/// Pantulan bola jatuh, 0 ke 1.
fn bounce(k: f32) -> f32 {
    let q = |a: f32, b: f32| 7.5625 * (k - a) * (k - a) + b;
    if k < 1.0 / 2.75 {
        q(0.0, 0.0)
    } else if k < 2.0 / 2.75 {
        q(1.5 / 2.75, 0.75)
    } else if k < 2.5 / 2.75 {
        q(2.25 / 2.75, 0.9375)
    } else {
        q(2.625 / 2.75, 0.984375)
    }
}
/// Transisi lanjutan. `k` = 0 di awal jendela, 1 di akhir.
fn more(l: &mut Layer, kind: TransitionKind, k: f32, incoming: bool) {
    use TransitionKind as T;
    let e = smooth(k);
    let far = 1.0 - e;
    let peak = 1.0 - (2.0 * k - 1.0).abs();
    let n = shape(kind);
    if n > 0 {
        if incoming {
            l.wipe = Wipe::Shape(n, if matches!(kind, T::Checker | T::Slices | T::Hexagons | T::Dots | T::Brush | T::Spiral | T::Box | T::Scatter | T::Ink | T::Clouds) { k } else { e });
        }
        return;
    }
    // Ganti klip tepat di tengah, saat efeknya paling kuat.
    let swap = |l: &mut Layer| l.opacity *= if (k >= 0.5) == incoming { 1.0 } else { 0.0 };
    // Larut biasa dengan efek di atasnya.
    let melt = |l: &mut Layer| {
        if incoming {
            l.opacity *= e;
        }
    };
    let moving = |kind: FxKind, amount: f32, speed: f32| Fx { kind, amount, speed };
    match kind {
        T::SlideRight if incoming => l.x -= far,
        T::SlideDown if incoming => l.y -= far,
        T::PushRight => l.x += if incoming { -far } else { e },
        T::PushDown => l.y += if incoming { -far } else { e },
        T::WhipRight => {
            l.x += if incoming { -far } else { e };
            l.fx.insert(0, still(FxKind::MotionBlur, peak));
        }
        T::WhipUp | T::WhipDown => {
            let d = if kind == T::WhipUp { 1.0 } else { -1.0 };
            l.y += if incoming { far * d } else { -e * d };
            l.fx.insert(0, still(FxKind::VBlur, peak));
        }
        T::ZoomOut if incoming => {
            l.scale *= 1.0 + 0.8 * far;
            l.opacity *= e;
        }
        T::ZoomOut => l.scale *= 1.0 - 0.35 * e,
        T::ZoomSpin if incoming => {
            l.scale *= 0.05 + 0.95 * e;
            l.rotation -= 200.0 * far;
            l.opacity *= (k * 3.0).min(1.0);
        }
        T::SpinBack => {
            swap(l);
            l.rotation += if incoming { 90.0 * far } else { -90.0 * e };
            l.scale *= 1.0 + 0.8 * peak;
            l.fx.insert(0, still(FxKind::SpinBlur, peak * 0.6));
        }
        T::PanZoom => {
            swap(l);
            l.scale *= if incoming { 0.55 + 0.45 * e } else { 1.0 + 1.2 * e };
            l.fx.insert(0, still(FxKind::ZoomBlur, peak * 0.7));
        }
        T::PanTilt => {
            swap(l);
            l.y += if incoming { 0.5 * far } else { -0.5 * e };
            l.scale *= 1.0 + 0.9 * peak;
            l.fx.insert(0, still(FxKind::VBlur, peak * 0.6));
        }
        T::Roll => {
            swap(l);
            l.rotation += if incoming { -180.0 * far } else { 180.0 * e };
            l.scale *= 1.0 + 0.9 * peak;
            l.fx.insert(0, still(FxKind::SpinBlur, peak * 0.5));
        }
        T::Swing if incoming => {
            // Cepat di awal, melambat saat tiba.
            let far = (1.0 - k).powi(3);
            l.rotation += 70.0 * far;
            l.x += 1.1 * far;
            l.y -= 0.6 * far;
        }
        T::Drop if incoming => l.y -= 1.0 - bounce(k),
        T::FlipH | T::FlipV => {
            swap(l);
            let s = (std::f32::consts::PI * e).cos().abs().max(0.002);
            if kind == T::FlipH { l.stretch.0 *= s } else { l.stretch.1 *= s }
            l.scale *= 1.0 - 0.12 * peak;
        }
        T::Cube | T::CubeUp => {
            let (s, d) = if incoming { (e, far / 2.0) } else { (far, -e / 2.0) };
            if kind == T::Cube {
                l.stretch.0 *= s.max(0.002);
                l.x += d;
            } else {
                l.stretch.1 *= s.max(0.002);
                l.y += d;
            }
            l.color.exposure -= 0.5 * (1.0 - s);
        }
        T::Stretch | T::StretchUp => {
            swap(l);
            let s = 1.0 + 5.0 * peak * peak;
            if kind == T::Stretch { l.stretch.0 *= s } else { l.stretch.1 *= s }
            l.fx.insert(0, still(if kind == T::Stretch { FxKind::MotionBlur } else { FxKind::VBlur }, peak * 0.5));
        }
        T::Bloom => {
            swap(l);
            l.color.exposure += 1.6 * peak;
            l.fx.insert(0, still(FxKind::Glow, peak));
        }
        T::LightLeak | T::Flare | T::Rays => {
            melt(l);
            let f = match kind {
                T::LightLeak => FxKind::LightLeak,
                T::Flare => FxKind::Flare,
                _ => FxKind::Rays,
            };
            l.fx.insert(0, moving(f, smooth(peak), 2.0));
            l.color.exposure += 0.5 * peak;
        }
        T::Ripple | T::Heat | T::Wave => {
            melt(l);
            let f = match kind {
                T::Ripple => FxKind::Ripple,
                T::Heat => FxKind::Heat,
                _ => FxKind::Wave,
            };
            l.fx.insert(0, moving(f, peak, 1.5));
        }
        T::Confetti | T::Hearts | T::Petals | T::Bubbles | T::Snowfall | T::Sparkles => {
            melt(l);
            let f = match kind {
                T::Confetti => FxKind::Confetti,
                T::Hearts => FxKind::Hearts,
                T::Petals => FxKind::Petals,
                T::Snowfall => FxKind::Snow,
                T::Sparkles => FxKind::Sparkle,
                _ => FxKind::Bubbles,
            };
            // Butirnya digambar sekali saja, di lapisan paling atas.
            if incoming || k < 0.02 {
                l.fx.insert(0, moving(f, (peak * 1.6).min(1.0), 1.4));
            }
        }
        _ => {
            let (f, a, s) = match kind {
                T::Shake => (FxKind::Shake, peak, 1.0),
                T::SpinBlur => (FxKind::SpinBlur, peak, 0.0),
                T::MotionBlur => (FxKind::MotionBlur, peak, 0.0),
                T::Strobe => (FxKind::Strobe, peak, 2.0),
                T::Neon => (FxKind::Neon, peak, 1.0),
                T::Invert => (FxKind::Invert, (peak * 1.5).min(1.0), 0.0),
                T::RgbSplit => (FxKind::RgbSplit, peak, 0.0),
                T::Static => (FxKind::Static, peak, 1.0),
                T::Blocks => (FxKind::BrokenBlocks, peak, 2.0),
                T::Vhs => (FxKind::Vhs, peak, 2.0),
                T::Hologram => (FxKind::Hologram, peak, 1.0),
                T::Swirl => (FxKind::Swirl, peak, 0.0),
                T::Shatter => (FxKind::Shatter, peak, 0.0),
                T::Fisheye => (FxKind::Fisheye, peak, 0.0),
                T::Glass => (FxKind::Glass, peak, 0.0),
                T::GlassBlocks => (FxKind::GlassBlocks, peak, 0.0),
                T::Fog => (FxKind::Fog, peak, 1.0),
                T::Film => (FxKind::OldFilm, (peak * 1.4).min(1.0), 1.0),
                T::Mirror => (FxKind::Mirror, 0.5, -peak.max(1e-4)),
                T::Kaleido => (FxKind::Kaleido, 0.5, -peak.max(1e-4)),
                _ => return,
            };
            swap(l);
            l.fx.insert(0, moving(f, a, s));
        }
    }
}

pub fn evaluate(p: &Project, at: Ticks, lib: Option<&Arc<Library>>) -> Vec<Layer> {
    layers(p, &p.tracks, at, lib, 0)
}
/// `salt` membedakan klip yang sama di dalam klip gabungan yang berbeda.
fn layers(p: &Project, tracks: &[Track], at: Ticks, lib: Option<&Arc<Library>>, salt: u64) -> Vec<Layer> {
    let mut out: Vec<Layer> = vec![];
    for t in tracks.iter().filter(|t| t.kind != TrackKind::Audio && !t.hidden) {
        for (c, tr) in active(t, at) {
            let Some(l) = one(p, tracks, c, tr, at, lib, salt) else { continue };
            if p.background_blur > 0.0
                && salt == 0
                && let Some(g) = ghost(p, &l, out.iter().any(|x| x.ghost > 0.0))
            {
                out.insert(0, g);
            }
            out.push(if c.motion_blur > 0.0 { swept(p, tracks, c, tr, at, lib, salt, l) } else { l });
        }
    }
    out
}

/// Rana kamera terbuka selama sebagian waktu satu frame: gambarnya rata-rata dari beberapa saat.
#[allow(clippy::too_many_arguments)]
fn swept(p: &Project, tracks: &[Track], c: &Clip, tr: InTransition, at: Ticks, lib: Option<&Arc<Library>>, salt: u64, l: Layer) -> Layer {
    const N: i64 = 8;
    let open = p.frame_ticks() as f32 * c.motion_blur;
    let last = c.end().max(at + 1) - 1;
    let v: Vec<Layer> = (0..N).filter_map(|i| one(p, tracks, c, tr, (at + (open * i as f32 / N as f32) as Ticks).min(last), lib, salt)).collect();
    let place = |l: &Layer| {
        let f = match &l.source {
            Source::Media { media, time } => (secs(*time) * media.fps + 1e-3).floor() as i64,
            Source::Group(_) => -1,
            _ => 0,
        };
        (l.x, l.y, l.scale, l.rotation, l.stretch, f)
    };
    if v.len() < 2 || matches!(l.source, Source::Group(_) | Source::Adjust) || v.iter().all(|x| place(x) == place(&v[0])) {
        return l;
    }
    let blend = l.blend;
    Layer { blend, ..Layer::plain(l.clip, Source::Group(v.into_iter().map(|x| vec![Layer { blend: Blend::Normal, ..x }]).collect())) }
}

fn one(p: &Project, tracks: &[Track], c: &Clip, tr: InTransition, at: Ticks, lib: Option<&Arc<Library>>, salt: u64) -> Option<Layer> {
    let source = match &c.content {
        Content::Text(s) => Source::Text(s.clone()),
        Content::Adjust => Source::Adjust,
        Content::Media(m) => {
            let m = p.media(*m)?;
            let max = if m.kind == MediaKind::Image { i64::MAX } else { m.duration };
            Source::Media { media: m.clone(), time: c.source_time(at).clamp(0, max) }
        }
        Content::Group(t) => Source::Group(vec![layers(p, t, c.source_time(at).max(0), lib, salt.wrapping_add(c.id).wrapping_mul(1_000_003))]),
    };
    let mut color = c.color;
    for k in Prop::COLOR.into_iter().filter(|k| c.keys.contains_key(k)) {
        color.set(k, c.value(k, at));
    }
    let mut l = Layer {
        clip: if salt == 0 { c.id } else { salt.wrapping_add(c.id) },
        source,
        x: c.value(Prop::X, at),
        y: c.value(Prop::Y, at),
        scale: c.value(Prop::Scale, at).max(0.0),
        rotation: c.value(Prop::Rotation, at),
        opacity: c.value(Prop::Opacity, at).clamp(0.0, 1.0),
        flip_h: c.transform.flip_h,
        flip_v: c.transform.flip_v,
        crop: c.crop,
        color,
        lut: c.lut.clone(),
        chroma: c.chroma,
        mask: c.mask,
        denoise: c.denoise_video,
        remove_bg: c.remove_bg,
        stab: None,
        wipe: Wipe::None,
        wipe_local: false,
        blend: c.blend,
        fx: c.fx.iter().filter(|f| f.amount > 0.0).take(MAX_FX).copied().collect(),
        time: secs(at - c.start) as f32,
        filter: c.filter.clone(),
        grade: c.grade.clone(),
        skin: c.skin,
        bg_blur: c.bg_blur,
        cutout: c.cutout.filter(|_| c.remove_bg),
        reveal: 1.0,
        progress: ((at - c.start) as f32 / c.duration() as f32).clamp(0.0, 1.0),
        ghost: 0.0,
        stretch: (1.0, 1.0),
        skin_bright: c.skin_bright,
        skin_tone: c.skin_tone,
        figure: c.figure.clone(),
        relight: c.relight.filter(|r| r.amount > 0.0 || r.dim > 0.0),
        reach: c.keys.get(&Prop::Scale).map_or(c.transform.scale, |k| k.iter().map(|k| k.v).fold(0.0, f32::max)) * if c.stabilize > 0.0 { 1.25 } else { 1.0 },
    };
    let rel = at - c.start;
    if c.video_fade_in > 0 && rel < c.video_fade_in {
        l.opacity *= (rel as f32 / c.video_fade_in as f32).clamp(0.0, 1.0);
    }
    let left = c.end() - at;
    if c.video_fade_out > 0 && left < c.video_fade_out {
        l.opacity *= (left as f32 / c.video_fade_out as f32).clamp(0.0, 1.0);
    }
    if let Some(f) = c.follow
        && let Some(src) = tracks.iter().flat_map(|t| &t.clips).find(|x| x.id == f.clip)
        && let Some(s) = src.trackers.iter().find(|t| t.id == f.tracker).and_then(|t| t.at(src.source_time(at)))
        && let Some((x, y)) = source_to_canvas(p, src, at, s.x, s.y)
    {
        l.x += x;
        l.y += y;
        l.scale *= s.scale;
    }
    let text = c.text().is_some();
    if let Some(a) = c.anim_in.filter(|a| rel < a.ticks()) {
        animate(&mut l, a.kind, (rel as f32 / a.ticks() as f32).clamp(0.0, 1.0), false, text);
    }
    if let Some(a) = c.anim_out.filter(|a| left < a.ticks()) {
        animate(&mut l, a.kind, (left as f32 / a.ticks() as f32).clamp(0.0, 1.0), true, text);
    }
    if let Some(a) = c.anim_loop {
        let t = l.time / a.duration.max(0.05);
        looping(&mut l, a.kind, t);
    }
    if matches!(l.source, Source::Adjust) {
        // Selalu menutup seluruh kanvas.
        (l.x, l.y, l.scale, l.rotation, l.flip_h, l.flip_v, l.crop) = (0.0, 0.0, 1.0, 0.0, false, false, Crop::default());
    }
    if c.stabilize > 0.0
        && let (Source::Media { media, time }, Some(lib)) = (&l.source, lib)
        && media.kind == MediaKind::Video
    {
        l.stab = lib.asset(media).motion.read().unwrap().as_ref().map(|m| m.correction(*time, c.stabilize));
    }
    if let Some((kind, k, incoming)) = tr {
        let e = smooth(k);
        use TransitionKind as T;
        // Efek yang memuncak di tengah lalu berganti klip.
        let peak = 1.0 - (2.0 * k - 1.0).abs();
        let swap = |l: &mut Layer| l.opacity *= if (k >= 0.5) == incoming { 1.0 } else { 0.0 };
        match (kind, incoming) {
            (T::FadeWhite, _) => {
                swap(&mut l);
                l.fx.insert(0, still(FxKind::Flash, peak));
            }
            (T::Blur, _) => {
                swap(&mut l);
                l.fx.insert(0, still(FxKind::Blur, peak));
            }
            (T::Pixelate, _) => {
                swap(&mut l);
                l.fx.insert(0, still(FxKind::Mosaic, peak));
            }
            (T::Glitch, _) => {
                swap(&mut l);
                l.fx.insert(0, Fx { kind: FxKind::Glitch, amount: peak, speed: 2.0 });
            }
            (T::ZoomBlur, _) => {
                swap(&mut l);
                l.scale *= if incoming { 1.0 + 0.5 * (1.0 - e) } else { 1.0 + 0.5 * e };
                l.fx.insert(0, still(FxKind::ZoomBlur, peak));
            }
            (T::Spin, _) => {
                swap(&mut l);
                l.rotation += if incoming { -90.0 * (1.0 - e) } else { 90.0 * e };
                l.scale *= 1.0 + 0.8 * peak;
                l.fx.insert(0, still(FxKind::MotionBlur, peak * 0.4));
            }
            (T::Whip, _) => {
                l.x += if incoming { 1.0 - e } else { -e };
                l.fx.insert(0, still(FxKind::MotionBlur, peak));
            }
            (T::WipeRight, true) => l.wipe = Wipe::Right(e),
            (T::WipeDown, true) => l.wipe = Wipe::Down(e),
            (T::Split, true) => l.wipe = Wipe::Split(e),
            (T::Clock, true) => l.wipe = Wipe::Clock(k),
            (T::Blinds, true) => l.wipe = Wipe::Blinds(e),
            (T::Diagonal, true) => l.wipe = Wipe::Diagonal(e),
            (T::Star, true) => l.wipe = Wipe::Star(e),
            (T::SlideUp | T::PushUp, true) => l.y += 1.0 - e,
            (T::PushUp, false) => l.y -= e,
            // Klip lama tetap penuh di bawah supaya tidak menggelap di tengah.
            (TransitionKind::Dissolve, true) => l.opacity *= k,
            (TransitionKind::FadeBlack, true) => l.opacity *= ((k - 0.5) * 2.0).clamp(0.0, 1.0),
            (TransitionKind::FadeBlack, false) => l.opacity *= (1.0 - k * 2.0).clamp(0.0, 1.0),
            (TransitionKind::WipeLeft, true) => l.wipe = Wipe::Left(e),
            (TransitionKind::WipeUp, true) => l.wipe = Wipe::Up(e),
            (TransitionKind::Circle, true) => l.wipe = Wipe::Circle(e),
            (TransitionKind::Slide | TransitionKind::Push, true) => l.x += 1.0 - e,
            (TransitionKind::Push, false) => l.x -= e,
            (TransitionKind::Zoom, true) => {
                l.scale *= 0.6 + 0.4 * e;
                l.opacity *= e;
            }
            (TransitionKind::Zoom, false) => l.scale *= 1.0 + 0.6 * e,
            _ => more(&mut l, kind, k, incoming),
        }
    }
    (l.opacity > 0.0005 && l.scale > 0.0).then_some(l)
}

/// Salinan klip paling belakang yang memenuhi kanvas, untuk latar buram.
fn ghost(p: &Project, l: &Layer, have: bool) -> Option<Layer> {
    let Source::Media { media, .. } = &l.source else { return None };
    if have || media.kind == MediaKind::Audio {
        return None;
    }
    let (w, h) = fitted(p.ratio.aspect() as f32, media.width as f32 / media.height.max(1) as f32, l.crop);
    if (w.min(h) * l.scale - 1.0).abs() < 0.004 && l.x == 0.0 && l.y == 0.0 && l.rotation == 0.0 && l.opacity > 0.999 {
        return None; // Sudah memenuhi kanvas.
    }
    Some(Layer {
        x: 0.0,
        y: 0.0,
        scale: 1.04 / w.min(h),
        rotation: 0.0,
        opacity: 1.0,
        mask: None,
        chroma: None,
        remove_bg: false,
        bg_blur: 0.0,
        cutout: None,
        wipe: Wipe::None,
        blend: Blend::Normal,
        fx: vec![],
        skin: 0.0,
        denoise: 0.0,
        ghost: p.background_blur.clamp(0.0, 1.0),
        stretch: (1.0, 1.0),
        figure: Figure::default(),
        relight: None,
        ..l.clone()
    })
}

/// Skala penuh kanvas dan keyframe X/Y yang mengikuti subjek (detik timeline, nilai).
pub fn reframe(p: &Project, c: &Clip, path: &[(Ticks, f32, f32)]) -> Option<(f32, Vec<(f64, f32)>, Vec<(f64, f32)>)> {
    let m = p.media(c.media_id()?)?;
    let (w, h) = fitted(p.ratio.aspect() as f32, m.width as f32 / m.height.max(1) as f32, c.crop);
    let s = 1.0 / w.min(h);
    let one = |size: f32, v: f32| {
        let room = ((size * s - 1.0) / 2.0).max(0.0);
        (-(v - 0.5) * size * s).clamp(-room, room)
    };
    let pick = |f: &dyn Fn(&(Ticks, f32, f32)) -> f32| {
        let v: Vec<(f64, f32)> = path.iter().filter(|q| q.0 >= c.src_in && q.0 <= c.src_out).map(|q| (secs(c.timeline_time(q.0)), f(q))).collect();
        thin(&v, 0.004)
    };
    Some((s, pick(&|q| one(w, q.1)), pick(&|q| one(h, q.2))))
}
/// Kunci kamera: objek yang dilacak ditahan di tempatnya sekarang. `size` juga menahan ukurannya.
/// Mengembalikan keyframe X, Y, dan skala (detik timeline, nilai).
#[allow(clippy::type_complexity)]
pub fn lock_on(p: &Project, c: &Clip, tr: &Tracker, at: Ticks, center: bool, size: bool) -> Option<[Vec<(f64, f32)>; 3]> {
    let now = tr.at(c.source_time(at))?;
    // Letak objek di kanvas bila klip belum digeser atau diperbesar oleh keyframe.
    let mut flat = c.clone();
    for k in Prop::PLACE {
        flat.keys.remove(&k);
        flat.set_base(k, c.value(k, at));
    }
    (flat.transform.x, flat.transform.y) = (0.0, 0.0);
    let base = flat.transform.scale;
    let goal = source_to_canvas(p, &flat, at, now.x, now.y).map(|g| if center { (0.0, 0.0) } else { (g.0 + c.value(Prop::X, at), g.1 + c.value(Prop::Y, at)) })?;
    let mut v = [vec![], vec![], vec![]];
    for s in tr.samples.iter().filter(|s| s.t >= c.src_in && s.t <= c.src_out) {
        let k = if size { (now.scale / s.scale.max(0.05)).clamp(0.2, 5.0) } else { 1.0 };
        flat.transform.scale = base * k;
        let q = source_to_canvas(p, &flat, at, s.x, s.y)?;
        let t = secs(c.timeline_time(s.t));
        v[0].push((t, (goal.0 - q.0).clamp(-3.0, 3.0)));
        v[1].push((t, (goal.1 - q.1).clamp(-3.0, 3.0)));
        v[2].push((t, base * k));
    }
    (v[0].len() > 1).then(|| v.map(|v| thin(&v, 0.0015)))
}
/// Buang titik yang hampir segaris (Douglas-Peucker).
fn thin(v: &[(f64, f32)], tol: f32) -> Vec<(f64, f32)> {
    if v.len() < 3 {
        return v.to_vec();
    }
    let (a, b) = (v[0], v[v.len() - 1]);
    let off = |q: &(f64, f32)| (q.1 - (a.1 + (b.1 - a.1) * ((q.0 - a.0) / (b.0 - a.0).max(1e-9)) as f32)).abs();
    let i = (1..v.len() - 1).max_by(|x, y| off(&v[*x]).total_cmp(&off(&v[*y]))).unwrap();
    if off(&v[i]) <= tol {
        return vec![a, b];
    }
    let mut l = thin(&v[..=i], tol);
    l.pop();
    l.extend(thin(&v[i..], tol));
    l
}
