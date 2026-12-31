//! Campuran audio (dipakai pratinjau dan ekspor), ubah kecepatan, pengurang noise, dan pemutar.
use crate::media::{Library, Pcm};
use crate::model::*;
use crate::scene::transition_window;
use anyhow::{Result, anyhow, bail};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

type Stereo = [f32; 2];

/// Audio klip yang kecepatannya diubah, sudah jadi untuk rentang klip.
struct Warped {
    data: Vec<Stereo>,
}

#[derive(Default)]
pub struct Mixer {
    warped: RwLock<HashMap<String, Arc<Warped>>>,
    pending: Mutex<HashSet<String>>,
    /// Suara klip gabungan yang sudah dicampur.
    groups: RwLock<HashMap<String, Arc<Pcm>>>,
}

struct Part {
    clip: Clip,
    pcm: Arc<Pcm>,
    warped: Option<Arc<Warped>>,
    from: Ticks,
    to: Ticks,
    cross_in: Option<(Ticks, Ticks)>,
    cross_out: Option<(Ticks, Ticks)>,
}

/// Potret timeline yang siap dicampur.
pub struct Mix {
    parts: Vec<Part>,
}

fn warp_key(a: &str, c: &Clip, clean: bool) -> String {
    format!("{a}|{}|{}|{:?}|{}|{clean}|{:?}", c.src_in, c.src_out, c.speed, c.keep_pitch, c.sound)
}

impl Mixer {
    /// `wait`: hitung semua sekarang (ekspor). Tanpa itu, hasil menyusul di latar.
    pub fn build(self: &Arc<Self>, p: &Project, lib: &Arc<Library>, wait: bool) -> Result<Mix> {
        let mut parts = vec![];
        for t in p.tracks.iter().filter(|t| !t.muted && t.kind != TrackKind::Text) {
            for (i, c) in t.clips.iter().enumerate() {
                if c.muted {
                    continue;
                }
                let (pcm, akey, is_clean) = if let Content::Group(inner) = &c.content {
                    let Some((pcm, key)) = self.group(p, inner, lib, wait)? else { continue };
                    (pcm, key, false)
                } else {
                    let Some(m) = c.media_id().and_then(|m| p.media(m)).filter(|m| m.has_audio) else { continue };
                    let a = lib.asset(m);
                    let clean = if c.denoise_audio { a.clean.read().unwrap().clone() } else { None };
                    let is_clean = clean.is_some();
                    if wait && c.denoise_audio && !is_clean {
                        bail!("Audio bersih untuk {} belum siap", m.name);
                    }
                    let Some(pcm) = clean.or_else(|| a.pcm.read().unwrap().clone()) else {
                        if wait {
                            bail!("Audio {} belum siap", m.name);
                        }
                        continue;
                    };
                    (pcm, a.key.clone(), is_clean)
                };
                let mut warped = None;
                if !c.speed.is_normal() || !c.sound.is_empty() {
                    let key = warp_key(&akey, c, is_clean);
                    warped = self.warped.read().unwrap().get(&key).cloned();
                    if warped.is_none() {
                        if wait {
                            let w = Arc::new(warp(&pcm, c));
                            self.warped.write().unwrap().insert(key, w.clone());
                            warped = Some(w);
                        } else if self.pending.lock().unwrap().insert(key.clone()) {
                            let (me, pcm, c, lib) = (self.clone(), pcm.clone(), c.clone(), lib.clone());
                            std::thread::spawn(move || {
                                let w = Arc::new(warp(&pcm, &c));
                                let mut g = me.warped.write().unwrap();
                                if g.len() > 40 {
                                    g.clear();
                                }
                                g.insert(key.clone(), w);
                                drop(g);
                                me.pending.lock().unwrap().remove(&key);
                                lib.ping();
                            });
                        }
                    }
                }
                let cross_in = transition_window(t, i).filter(|w| w.2).map(|w| (w.0, w.0 + w.1));
                let cross_out = (i + 1 < t.clips.len()).then(|| transition_window(t, i + 1)).flatten().filter(|w| w.2).map(|w| (w.0, w.0 + w.1));
                parts.push(Part { from: cross_in.map_or(c.start, |x| x.0), to: cross_out.map_or(c.end(), |x| x.1), clip: c.clone(), pcm, warped, cross_in, cross_out });
            }
        }
        Ok(Mix { parts })
    }
    /// Campur isi klip gabungan menjadi satu rekaman di cache; `None` bila bisu atau belum siap.
    fn group(self: &Arc<Self>, p: &Project, inner: &[Track], lib: &Arc<Library>, wait: bool) -> Result<Option<(Arc<Pcm>, String)>> {
        use sha2::Digest;
        let sub = Project { tracks: inner.to_vec(), markers: vec![], ..p.clone() };
        let media: Vec<&Media> = sub.all_clips().into_iter().filter(|c| !c.muted).filter_map(|c| p.media(c.media_id()?)).filter(|m| m.has_audio).collect();
        if media.is_empty() {
            return Ok(None);
        }
        let mut h = sha2::Sha256::new();
        h.update(serde_json::to_vec(inner)?);
        media.iter().for_each(|m| h.update(Library::key(m)));
        let key: String = h.finalize()[..10].iter().map(|b| format!("{b:02x}")).collect();
        if let Some(g) = self.groups.read().unwrap().get(&key) {
            return Ok(Some((g.clone(), key)));
        }
        let file = lib.file(&key, "grup.pcm");
        let make = {
            let (me, lib, key, sub, file) = (self.clone(), lib.clone(), key.clone(), sub.clone(), file.clone());
            move || -> Result<Arc<Pcm>> {
                if !file.exists() {
                    let mix = me.build(&sub, &lib, true)?;
                    let tmp = lib.file(&key, &format!("grup-{}.part", crate::store::new_id()));
                    let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
                    let (n, mut at) = (sub.duration() / TICKS_PER_SAMPLE + 1, 0);
                    let mut buf = vec![[0f32; 2]; 48_000];
                    while at < n {
                        let k = (n - at).min(48_000) as usize;
                        mix.fill(at, &mut buf[..k]);
                        let b: Vec<i16> = buf[..k].iter().flatten().map(|v| (v.clamp(-1.0, 1.0) * 32767.0).round() as i16).collect();
                        f.write_all(bytemuck::cast_slice(&b))?;
                        at += k as i64;
                    }
                    f.flush()?;
                    drop(f);
                    std::fs::rename(&tmp, &file)?;
                }
                let g = Arc::new(Pcm::open(&file)?);
                let mut w = me.groups.write().unwrap();
                if w.len() > 24 {
                    w.clear();
                }
                w.insert(key.clone(), g.clone());
                Ok(g)
            }
        };
        if wait {
            return Ok(Some((make()?, key)));
        }
        if self.pending.lock().unwrap().insert(key.clone()) {
            let (me, lib) = (self.clone(), lib.clone());
            std::thread::spawn(move || {
                // Isinya mungkin masih disiapkan: coba lagi beberapa kali.
                for _ in 0..120 {
                    if make().is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                me.pending.lock().unwrap().remove(&key);
                lib.ping();
            });
        }
        Ok(None)
    }
}

impl Mix {
    /// Isi `out` mulai dari sampel timeline `start` (48 kHz).
    pub fn fill(&self, start: i64, out: &mut [Stereo]) {
        out.fill([0.0; 2]);
        let end = start + out.len() as i64;
        for p in &self.parts {
            let c = &p.clip;
            let (a, b) = (p.from / TICKS_PER_SAMPLE, p.to / TICKS_PER_SAMPLE);
            let (s, e) = (a.max(start), b.min(end));
            if s >= e {
                continue;
            }
            let clip0 = c.start / TICKS_PER_SAMPLE;
            let normal = c.speed.is_normal() && (c.sound.is_empty() || p.warped.is_none());
            let src0 = c.src_in / TICKS_PER_SAMPLE;
            let mut gain = 0.0;
            for n in s..e {
                let t = n * TICKS_PER_SAMPLE;
                // Penguatan cukup dihitung tiap 16 sampel.
                if n == s || n % 16 == 0 {
                    gain = c.value(Prop::Volume, t);
                    if c.fade_in > 0 {
                        gain *= ((t - c.start) as f32 / c.fade_in as f32).clamp(0.0, 1.0);
                    }
                    if c.fade_out > 0 {
                        gain *= ((c.end() - t) as f32 / c.fade_out as f32).clamp(0.0, 1.0);
                    }
                    if let Some((x, y)) = p.cross_in {
                        gain *= (((t - x) as f32 / (y - x) as f32).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin();
                    }
                    if let Some((x, y)) = p.cross_out {
                        gain *= (((t - x) as f32 / (y - x) as f32).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).cos();
                    }
                }
                if gain == 0.0 {
                    continue;
                }
                let v = if normal {
                    p.pcm.get(src0 + n - clip0)
                } else if let Some(w) = &p.warped {
                    usize::try_from(n - clip0).ok().and_then(|i| w.data.get(i)).copied().unwrap_or_default()
                } else {
                    lerp(&p.pcm, c.source_time(t) as f64 / TICKS_PER_SAMPLE as f64)
                };
                let o = &mut out[(n - start) as usize];
                o[0] += v[0] * gain;
                o[1] += v[1] * gain;
            }
        }
        for o in out.iter_mut() {
            *o = o.map(limit);
        }
    }
}

/// Batas halus supaya campuran keras tidak pecah.
fn limit(v: f32) -> f32 {
    const K: f32 = 0.9;
    let a = v.abs();
    if a <= K { v } else { v.signum() * (K + (1.0 - K) * ((a - K) / (1.0 - K)).tanh()) }
}

fn lerp(p: &Pcm, x: f64) -> Stereo {
    let i = x.floor();
    let k = (x - i) as f32;
    let (a, b) = (p.get(i as i64), p.get(i as i64 + 1));
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}

/// Render audio klip dengan kecepatan, nada, dan pengubah suara.
fn warp(p: &Pcm, c: &Clip) -> Warped {
    let n = (c.duration() / TICKS_PER_SAMPLE) as usize;
    let mut data = {
        let len = c.src_len();
        let src = |i: f64| (c.src_in as f64 + c.speed.src_at(i * TICKS_PER_SAMPLE as f64, len)) / TICKS_PER_SAMPLE as f64;
        // Geser nada: regangkan dulu sebesar r, lalu baca r kali lebih cepat.
        let mut r = 2f64.powf(crate::sound::pitch(&c.sound) as f64 / 12.0);
        if let (false, Speed::Constant(v)) = (c.keep_pitch, &c.speed) {
            r *= v;
        }
        if (r - 1.0).abs() < 1e-6 && c.speed.is_normal() {
            (0..n).map(|i| p.get(c.src_in / TICKS_PER_SAMPLE + i as i64)).collect()
        } else if !c.keep_pitch && c.sound.pitch == 0.0 && crate::sound::pitch(&c.sound) == 0.0 {
            (0..n).map(|i| lerp(p, src(i as f64))).collect()
        } else {
            let long = stretch(p, |i| src(i / r), (n as f64 * r).ceil() as usize + 2);
            if (r - 1.0).abs() < 1e-6 {
                let mut l = long;
                l.truncate(n);
                l
            } else {
                (0..n)
                    .map(|i| {
                        let x = i as f64 * r;
                        let (j, k) = (x as usize, (x - x.floor()) as f32);
                        let g = |j: usize| long.get(j).copied().unwrap_or_default();
                        let (a, b) = (g(j), g(j + 1));
                        [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
                    })
                    .collect()
            }
        }
    };
    if !c.sound.is_empty() {
        crate::sound::process(&mut data, &c.sound);
    }
    Warped { data }
}

/// WSOLA: ubah waktu menurut `src` tanpa mengubah nada.
fn stretch(p: &Pcm, src: impl Fn(f64) -> f64, n: usize) -> Vec<Stereo> {
    const HOP: usize = 720;
    const WIN: usize = HOP * 2;
    const SEEK: i64 = 480;
    let mono = |i: i64| {
        let v = p.get(i);
        v[0] + v[1]
    };
    let win: Vec<f32> = (0..WIN).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * (i as f32 + 0.5) / WIN as f32).cos()).collect();
    let mut out = vec![[0f32; 2]; n + WIN];
    let mut prev: Option<i64> = None;
    let mut k = 0usize;
    // Butir pertama dipusatkan di sampel 0 supaya awal klip langsung penuh.
    while k * HOP < n + HOP {
        let center = k as f64 * HOP as f64;
        let want = src(center).round() as i64 - HOP as i64;
        let at = match prev {
            None => want,
            Some(pv) => {
                // Cari potongan yang paling menyambung dengan butir sebelumnya.
                let next = pv + HOP as i64;
                let score = |d: i64, step: usize| {
                    let (mut xy, mut yy) = (0f32, 1e-6f32);
                    for j in (0..HOP).step_by(step) {
                        let (x, y) = (mono(next + j as i64), mono(want + d + j as i64));
                        xy += x * y;
                        yy += y * y;
                    }
                    xy / yy.sqrt()
                };
                let best = |it: &mut dyn Iterator<Item = i64>, step| it.map(|d| (d, score(d, step))).fold((0, f32::MIN), |b, x| if x.1 > b.1 { x } else { b }).0;
                let coarse = best(&mut (-SEEK..=SEEK).step_by(8), 8);
                want + best(&mut (coarse - 7..=coarse + 7), 3)
            }
        };
        for (j, w) in win.iter().enumerate() {
            if let Some(i) = (k * HOP + j).checked_sub(HOP)
                && let Some(o) = out.get_mut(i)
            {
                let v = p.get(at + j as i64);
                o[0] += v[0] * w;
                o[1] += v[1] * w;
            }
        }
        prev = Some(at);
        k += 1;
    }
    out.truncate(n);
    out
}

/// Kurangi noise satu media (RNNoise) dan simpan sebagai PCM baru di cache.
pub fn denoise(lib: &Arc<Library>, a: &Arc<crate::media::Asset>) {
    if a.clean.read().unwrap().is_some() || !a.media.has_audio {
        return;
    }
    lib.job(a, "clean", format!("Bersihkan suara {}", a.media.name), |l, a, j| {
        l.wait_ready(a, &j.cancel)?;
        let pcm = a.pcm.read().unwrap().clone().ok_or_else(|| anyhow!("Audio belum siap"))?;
        const N: usize = nnnoiseless::DenoiseState::FRAME_SIZE;
        let mut st = [nnnoiseless::DenoiseState::new(), nnnoiseless::DenoiseState::new()];
        let (tmp, out) = (l.file(&a.key, "clean.part"), l.file(&a.key, "clean.pcm"));
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        let frames = pcm.len().div_ceil(N);
        let (mut inp, mut res) = ([0f32; N], [[0f32; N]; 2]);
        // Keluaran RNNoise terlambat satu blok; blok pertama dibuang supaya tetap sinkron.
        for i in 0..=frames {
            if i % 200 == 0 {
                if j.cancelled() {
                    bail!("Dibatalkan");
                }
                j.set(i as f32 / frames as f32);
            }
            for ch in 0..2 {
                for (k, v) in inp.iter_mut().enumerate() {
                    *v = pcm.get((i * N + k) as i64)[ch] * 32768.0;
                }
                st[ch].process_frame(&mut res[ch], &inp);
            }
            if i > 0 {
                let mut b = Vec::with_capacity(N * 4);
                for k in 0..N {
                    for r in &res {
                        b.extend_from_slice(&(r[k].clamp(-32768.0, 32767.0) as i16).to_le_bytes());
                    }
                }
                f.write_all(&b)?;
            }
        }
        f.flush()?;
        drop(f);
        std::fs::rename(&tmp, &out)?;
        *a.clean.write().unwrap() = Some(Arc::new(Pcm::open(&out)?));
        Ok(())
    });
}

// ---------- Pemutar ----------

struct Shared {
    queue: Mutex<VecDeque<Stereo>>,
    mix: RwLock<Option<Arc<Mix>>>,
    playing: AtomicBool,
    stop: AtomicBool,
    clock: Mutex<Clock>,
    /// Sampel timeline berikutnya yang akan diisi.
    fill: Mutex<i64>,
    level: [AtomicU32; 2],
}
struct Clock {
    /// Sampel timeline yang terdengar pada `at`.
    pos: f64,
    at: Instant,
    running: bool,
}

pub struct Player {
    s: Arc<Shared>,
    _stream: Option<cpal::Stream>,
    pub has_device: bool,
}

const AHEAD: usize = 9600;

impl Player {
    pub fn new(sound: bool) -> Player {
        let s = Arc::new(Shared {
            queue: Mutex::new(VecDeque::new()),
            mix: RwLock::new(None),
            playing: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            clock: Mutex::new(Clock { pos: 0.0, at: Instant::now(), running: false }),
            fill: Mutex::new(0),
            level: Default::default(),
        });
        let stream = if sound { open(s.clone()).ok() } else { None };
        let has_device = stream.is_some();
        let w = s.clone();
        std::thread::spawn(move || {
            let mut buf = vec![[0f32; 2]; 960];
            while !w.stop.load(Relaxed) {
                if !w.playing.load(Relaxed) || !has_device || w.queue.lock().unwrap().len() >= AHEAD {
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }
                let mut f = w.fill.lock().unwrap();
                let at = *f;
                let mix = w.mix.read().unwrap().clone();
                match mix {
                    Some(m) => m.fill(at, &mut buf),
                    None => buf.fill([0.0; 2]),
                }
                w.queue.lock().unwrap().extend(&buf);
                *f += buf.len() as i64;
            }
        });
        Player { s, _stream: stream, has_device }
    }
    pub fn set_mix(&self, m: Arc<Mix>) {
        *self.s.mix.write().unwrap() = Some(m);
    }
    pub fn play(&self, from: Ticks) {
        let n = from / TICKS_PER_SAMPLE;
        let mut f = self.s.fill.lock().unwrap();
        *f = n;
        self.s.queue.lock().unwrap().clear();
        *self.s.clock.lock().unwrap() = Clock { pos: n as f64, at: Instant::now(), running: !self.has_device };
        self.s.playing.store(true, Relaxed);
    }
    pub fn pause(&self) {
        self.s.playing.store(false, Relaxed);
        self.s.queue.lock().unwrap().clear();
        for l in &self.s.level {
            l.store(0, Relaxed);
        }
    }
    pub fn playing(&self) -> bool {
        self.s.playing.load(Relaxed)
    }
    /// Posisi yang sedang terdengar; jam audio adalah patokan gambar.
    pub fn position(&self) -> Ticks {
        let c = self.s.clock.lock().unwrap();
        let run = if c.running && self.playing() { c.at.elapsed().as_secs_f64().min(if self.has_device { 0.25 } else { f64::MAX }) } else { 0.0 };
        ((c.pos + run * SAMPLE_RATE as f64) * TICKS_PER_SAMPLE as f64) as Ticks
    }
    pub fn level(&self) -> [f32; 2] {
        [0, 1].map(|i| f32::from_bits(self.s.level[i].load(Relaxed)))
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.s.stop.store(true, Relaxed);
    }
}

fn open(s: Arc<Shared>) -> Result<cpal::Stream> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let dev = cpal::default_host().default_output_device().ok_or_else(|| anyhow!("Tidak ada perangkat suara"))?;
    let cfg = dev.default_output_config()?;
    if cfg.sample_format() != cpal::SampleFormat::F32 {
        bail!("Format suara perangkat tidak didukung");
    }
    let (rate, ch) = (cfg.sample_rate() as f64, cfg.channels() as usize);
    let step = SAMPLE_RATE as f64 / rate;
    let (mut frac, mut cur, mut next) = (1.0f64, [0f32; 2], [0f32; 2]);
    let stream = dev.build_output_stream(
        cfg.config(),
        move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
            out.fill(0.0);
            if !s.playing.load(Relaxed) {
                return;
            }
            let Ok(mut q) = s.queue.lock() else { return };
            let mut used = 0usize;
            let mut peak = [0f32; 2];
            for o in out.chunks_mut(ch) {
                frac += step;
                while frac >= 1.0 {
                    frac -= 1.0;
                    cur = next;
                    let Some(v) = q.pop_front() else { break };
                    next = v;
                    used += 1;
                }
                for i in 0..2 {
                    let v = cur[i] + (next[i] - cur[i]) * frac as f32;
                    peak[i] = peak[i].max(v.abs());
                    if ch == 1 {
                        o[0] += v * 0.5;
                    } else {
                        o[i] = v;
                    }
                }
            }
            drop(q);
            if used > 0
                && let Ok(mut c) = s.clock.lock()
            {
                let t = info.timestamp();
                let delay = t.playback.checked_duration_since(t.callback).unwrap_or_default().min(Duration::from_millis(400));
                if !c.running {
                    // Sampel pertama baru terdengar setelah jeda perangkat.
                    c.pos -= delay.as_secs_f64() * SAMPLE_RATE as f64;
                    c.running = true;
                    c.at = Instant::now();
                } else {
                    let now = c.pos + c.at.elapsed().as_secs_f64() * SAMPLE_RATE as f64;
                    let played = c.pos + used as f64;
                    // Ikuti jam perangkat, tetapi haluskan getaran waktunya.
                    c.pos = if (now - played).abs() > 2400.0 { played } else { now + (played - now) * 0.1 };
                    c.at = Instant::now();
                }
            }
            for i in 0..2 {
                let old = f32::from_bits(s.level[i].load(Relaxed));
                s.level[i].store(peak[i].max(old * 0.85).to_bits(), Relaxed);
            }
        },
        |_| {},
        None,
    )?;
    stream.play()?;
    Ok(stream)
}
