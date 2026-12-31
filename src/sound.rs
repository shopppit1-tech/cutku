//! Pengolahan suara lanjutan: pengubah suara, equalizer, pisah vokal, penyama keras,
//! ketukan musik, dan pencocokan dua rekaman.
use crate::media::Pcm;
use crate::model::*;
use rustfft::{FftPlanner, num_complex::Complex32};
use std::f32::consts::{PI, TAU};

type Stereo = [f32; 2];
const SR: f32 = SAMPLE_RATE as f32;

// ---------- Filter dasar ----------

#[derive(Clone, Copy)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [[f32; 2]; 2],
}
impl Biquad {
    fn new(b: [f32; 3], a: [f32; 3]) -> Self {
        Biquad { b: b.map(|v| v / a[0]), a: [a[1] / a[0], a[2] / a[0]], z: [[0.0; 2]; 2] }
    }
    fn low(f: f32, q: f32) -> Self {
        let (s, c) = (TAU * f / SR).sin_cos();
        let al = s / (2.0 * q);
        Self::new([(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn high(f: f32, q: f32) -> Self {
        let (s, c) = (TAU * f / SR).sin_cos();
        let al = s / (2.0 * q);
        Self::new([(1.0 + c) / 2.0, -1.0 - c, (1.0 + c) / 2.0], [1.0 + al, -2.0 * c, 1.0 - al])
    }
    fn peak(f: f32, q: f32, db: f32) -> Self {
        let g = 10f32.powf(db / 40.0);
        let (s, c) = (TAU * f / SR).sin_cos();
        let al = s / (2.0 * q);
        Self::new([1.0 + al * g, -2.0 * c, 1.0 - al * g], [1.0 + al / g, -2.0 * c, 1.0 - al / g])
    }
    /// Rak: `high` menaikkan sisi tinggi, selain itu sisi rendah.
    fn shelf(f: f32, db: f32, high: bool) -> Self {
        let g = 10f32.powf(db / 40.0);
        let (s, c) = (TAU * f / SR).sin_cos();
        let k = s * 2f32.sqrt() * g.sqrt();
        let m = if high { -1.0 } else { 1.0 };
        Self::new(
            [g * ((g + 1.0) - m * (g - 1.0) * c + k), m * 2.0 * g * ((g - 1.0) - m * (g + 1.0) * c), g * ((g + 1.0) - m * (g - 1.0) * c - k)],
            [(g + 1.0) + m * (g - 1.0) * c + k, m * -2.0 * ((g - 1.0) + m * (g + 1.0) * c), (g + 1.0) + m * (g - 1.0) * c - k],
        )
    }
    #[inline]
    fn run(&mut self, v: Stereo) -> Stereo {
        std::array::from_fn(|i| {
            let z = &mut self.z[i];
            let y = self.b[0] * v[i] + z[0];
            z[0] = self.b[1] * v[i] - self.a[0] * y + z[1];
            z[1] = self.b[2] * v[i] - self.a[1] * y;
            y
        })
    }
}
fn filter(d: &mut [Stereo], f: &[Biquad]) {
    let mut f = f.to_vec();
    for v in d {
        for q in &mut f {
            *v = q.run(*v);
        }
    }
}

// ---------- Pengubah suara ----------

/// Nada yang harus digeser untuk satu pengaturan, dalam setengah nada.
pub fn pitch(s: &Sound) -> f32 {
    s.pitch
        + match s.voice {
            Voice::Deep => -4.0,
            Voice::High => 7.0,
            Voice::Monster => -9.0,
            Voice::Chipmunk => 11.0,
            Voice::Trickster => 4.0,
            Voice::Elf => 6.0,
            Voice::LoFi => -0.4,
            _ => 0.0,
        }
}

fn delay(d: &mut [Stereo], secs: f32, back: f32, wet: f32) {
    let n = (secs * SR) as usize;
    let mut line = vec![[0f32; 2]; n.max(1)];
    for (i, v) in d.iter_mut().enumerate() {
        let k = i % line.len();
        let o = line[k];
        line[k] = [v[0] + o[0] * back, v[1] + o[1] * back];
        *v = [v[0] + o[0] * wet, v[1] + o[1] * wet];
    }
}
/// Gema ruang: empat sisir sejajar dan dua peluluh.
pub(crate) fn hall(d: &mut [Stereo]) {
    let dry = d.to_vec();
    let mut sum = vec![[0f32; 2]; d.len()];
    for (k, n) in [1687usize, 1601, 2053, 2251].into_iter().enumerate() {
        for ch in 0..2 {
            let mut line = vec![0f32; n + ch * 23];
            let mut lp = 0.0;
            let l = line.len();
            for (i, v) in dry.iter().enumerate() {
                let o = line[i % l];
                lp += (o - lp) * 0.55;
                line[i % l] = v[ch] + lp * (0.86 - k as f32 * 0.01);
                sum[i][ch] += o * 0.25;
            }
        }
    }
    for n in [241usize, 83] {
        for ch in 0..2 {
            let mut line = vec![0f32; n];
            for (i, s) in sum.iter_mut().enumerate() {
                let o = line[i % n];
                let x = s[ch] + o * 0.6;
                line[i % n] = x;
                s[ch] = o - x * 0.6;
            }
        }
    }
    for (v, s) in d.iter_mut().zip(sum) {
        *v = [v[0] * 0.75 + s[0] * 0.55, v[1] * 0.75 + s[1] * 0.55];
    }
}

/// Desis dan bunyi piringan hitam, dengan tinggi nada yang sedikit bergoyang.
pub(crate) fn vinyl(d: &mut [Stereo]) {
    wobble(d, 0.55, 0.0011);
    filter(d, &[Biquad::high(70.0, 0.7), Biquad::low(6200.0, 0.7)]);
    let mut r = 0x2545_F491u32;
    let mut pop = 0f32;
    for v in d.iter_mut() {
        r ^= r << 13;
        r ^= r >> 17;
        r ^= r << 5;
        let n = r as f32 / u32::MAX as f32;
        if n > 0.99994 {
            pop = 0.05;
        }
        pop *= -0.82;
        *v = v.map(|x| x + pop + (n - 0.5) * 0.005);
    }
}
/// Tunda yang panjangnya berayun: `hz` kali per detik, sedalam `depth` detik.
fn wobble(d: &mut [Stereo], hz: f32, depth: f32) {
    let src = d.to_vec();
    for (i, v) in d.iter_mut().enumerate() {
        let back = depth * SR * (1.0 + (TAU * hz * i as f32 / SR).sin()) + 1.0;
        let x = i as f32 - back;
        if x < 0.0 {
            continue;
        }
        let (j, k) = (x as usize, x.fract());
        let (a, b) = (src[j], src[(j + 1).min(src.len() - 1)]);
        *v = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
    }
}
/// Vokoder: kerasnya tiap pita suara dipakai membentuk bunyi synth.
fn vocoder(d: &mut [Stereo], notes: &[f32]) {
    const BANDS: usize = 18;
    let mut bank: Vec<(Biquad, Biquad, f32)> = (0..BANDS)
        .map(|i| {
            let f = 110.0 * 70f32.powf(i as f32 / (BANDS - 1) as f32);
            let b = {
                let (s, c) = (TAU * f / SR).sin_cos();
                let al = s / 9.0;
                Biquad::new([al, 0.0, -al], [1.0 + al, -2.0 * c, 1.0 - al])
            };
            (b, b, 0.0)
        })
        .collect();
    let mut ph = vec![0f32; notes.len()];
    let mut air = 0x1357_9BDFu32;
    for v in d.iter_mut() {
        let mut car = 0.0;
        for (p, f) in ph.iter_mut().zip(notes) {
            *p = (*p + f / SR).fract();
            car += 2.0 * *p - 1.0;
        }
        air ^= air << 13;
        air ^= air >> 17;
        air ^= air << 5;
        car = car / notes.len() as f32 + (air as f32 / u32::MAX as f32 - 0.5) * 0.25;
        let m = (v[0] + v[1]) * 0.5;
        let mut o = 0.0;
        for (a, c, e) in &mut bank {
            let x = a.run([m, 0.0])[0].abs();
            *e += (x - *e) * if x > *e { 0.02 } else { 0.0025 };
            o += c.run([car, 0.0])[0] * *e;
        }
        *v = [o * 9.0, o * 9.0];
    }
}

/// Penguat suara bicara: buang gemuruh dan sengau, ratakan kerasnya, dan tambah kejernihan.
fn enhance(d: &mut [Stereo], k: f32) {
    let dry = d.to_vec();
    filter(d, &[Biquad::high(85.0, 0.7), Biquad::shelf(160.0, 1.5, false), Biquad::peak(320.0, 1.0, -3.5), Biquad::peak(3400.0, 0.9, 4.0), Biquad::shelf(9500.0, 3.0, true)]);
    // Desis "s" diredam hanya saat muncul.
    let mut side = Biquad::high(5500.0, 0.8);
    let mut es = 0f32;
    let l = loudness(d);
    let level = if l > -60.0 { 10f32.powf(l / 20.0) } else { 0.05 };
    let mut env = 0f32;
    for v in d.iter_mut() {
        let h = side.run(*v);
        let x = h[0].abs().max(h[1].abs());
        es += (x - es) * if x > es { 0.05 } else { 0.002 };
        let cut = (es / (level * 0.9)).max(1.0).powf(-0.6);
        *v = [v[0] - h[0] * (1.0 - cut), v[1] - h[1] * (1.0 - cut)];
        // Kompresor 3:1, dan bagian yang sangat pelan (dengung ruangan) diturunkan.
        let x = v[0].abs().max(v[1].abs());
        env += (x - env) * if x > env { 0.01 } else { 0.0002 };
        let over = env / (level * 1.4);
        let mut g = if over > 1.0 { over.powf(-0.66) } else { 1.0 };
        let floor = env / (level * 0.12);
        if floor < 1.0 {
            g *= 0.35 + 0.65 * floor;
        }
        *v = v.map(|x| x * g);
    }
    let after = loudness(d);
    let g = if after > -60.0 { 10f32.powf((l.max(-20.0) + 2.0 - after) / 20.0).clamp(0.3, 8.0) } else { 1.0 };
    for (v, o) in d.iter_mut().zip(dry) {
        *v = [0, 1].map(|i| (v[i] * g).clamp(-1.2, 1.2) * k + o[i] * (1.0 - k));
    }
}

/// Terapkan semua pengolahan kecuali nada (nada dikerjakan bersama ubah kecepatan).
pub fn process(d: &mut Vec<Stereo>, s: &Sound) {
    if s.vocals != Vocals::Keep {
        vocals(d, s.vocals == Vocals::Only);
    }
    if s.eq != [0.0; 3] {
        filter(d, &[Biquad::shelf(180.0, s.eq[0], false), Biquad::peak(1200.0, 0.7, s.eq[1]), Biquad::shelf(5000.0, s.eq[2], true)]);
    }
    let drive = |d: &mut [Stereo], k: f32| d.iter_mut().for_each(|v| *v = v.map(|x| (x * k).tanh() / k.sqrt().max(1.0)));
    if s.enhance > 0.0 {
        enhance(d, s.enhance);
    }
    match s.voice {
        Voice::Off | Voice::High => {}
        Voice::LoFi => {
            filter(d, &[Biquad::high(160.0, 0.8), Biquad::low(3600.0, 0.7), Biquad::low(5000.0, 0.7)]);
            drive(d, 1.6);
            // Turunkan ketelitian seperti kaset murah.
            let mut keep = [0f32; 2];
            for (i, v) in d.iter_mut().enumerate() {
                if i % 4 == 0 {
                    keep = v.map(|x| (x * 48.0).round() / 48.0);
                }
                *v = [v[0] * 0.55 + keep[0] * 0.45, v[1] * 0.55 + keep[1] * 0.45];
            }
            vinyl(d);
        }
        Voice::Electronic => {
            let mut p = 0f32;
            for v in d.iter_mut() {
                p = (p + 116.5 / SR).fract();
                let m = 0.4 + 0.75 * (2.0 * p - 1.0);
                *v = v.map(|x| (x * m * 1.5).clamp(-1.0, 1.0));
            }
            filter(d, &[Biquad::peak(2400.0, 1.2, 5.0)]);
            delay(d, 0.005, 0.7, 0.7);
            wobble(d, 0.8, 0.0009);
        }
        Voice::Synth => vocoder(d, &[110.0, 164.8, 220.0, 277.2]),
        Voice::Tremble => {
            wobble(d, 6.4, 0.0011);
            for (i, v) in d.iter_mut().enumerate() {
                let m = 0.62 + 0.38 * (TAU * 6.4 * i as f32 / SR).sin();
                *v = v.map(|x| x * m * 1.25);
            }
        }
        Voice::Chipmunk => filter(d, &[Biquad::high(220.0, 0.7), Biquad::shelf(4000.0, 2.0, true)]),
        Voice::Trickster => {
            drive(d, 1.7);
            wobble(d, 3.1, 0.0016);
            delay(d, 0.021, 0.35, 0.45);
            filter(d, &[Biquad::peak(1500.0, 1.1, 5.0)]);
        }
        Voice::Elf => {
            filter(d, &[Biquad::high(260.0, 0.7), Biquad::shelf(5200.0, 5.0, true)]);
            delay(d, 0.13, 0.35, 0.28);
            hall(d);
        }
        Voice::Deep => filter(d, &[Biquad::shelf(200.0, 3.0, false)]),
        Voice::Monster => {
            drive(d, 2.0);
            filter(d, &[Biquad::shelf(160.0, 5.0, false), Biquad::low(5000.0, 0.7)]);
        }
        Voice::Robot => {
            for (i, v) in d.iter_mut().enumerate() {
                let t = i as f32 / SR;
                let m = 0.35 + 0.65 * (TAU * 52.0 * t).sin();
                *v = v.map(|x| x * m * 1.4);
            }
            delay(d, 0.009, 0.6, 0.6);
        }
        Voice::Echo => delay(d, 0.28, 0.42, 0.5),
        Voice::Hall => hall(d),
        Voice::Phone => {
            filter(d, &[Biquad::high(380.0, 0.8), Biquad::high(380.0, 0.8), Biquad::low(3300.0, 0.8), Biquad::low(3300.0, 0.8)]);
            drive(d, 1.8);
        }
        Voice::Megaphone => {
            filter(d, &[Biquad::high(500.0, 0.9), Biquad::low(4200.0, 1.0), Biquad::peak(1800.0, 1.0, 8.0)]);
            drive(d, 5.0);
            delay(d, 0.06, 0.2, 0.25);
        }
        Voice::Radio => {
            filter(d, &[Biquad::high(250.0, 0.8), Biquad::low(3800.0, 0.7)]);
            drive(d, 2.5);
            let mut r = 0x1234_5678u32;
            for v in d.iter_mut() {
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                let n = (r as f32 / u32::MAX as f32 - 0.5) * 0.012;
                *v = v.map(|x| x + n);
            }
        }
        Voice::Underwater => {
            filter(d, &[Biquad::low(520.0, 1.2), Biquad::low(700.0, 0.8)]);
            for (i, v) in d.iter_mut().enumerate() {
                let m = 1.3 + 0.35 * (TAU * 3.1 * i as f32 / SR).sin();
                *v = v.map(|x| x * m);
            }
        }
    }
    if s.level {
        let l = loudness(d);
        if l > -60.0 {
            let g = 10f32.powf((-14.0 - l) / 20.0).clamp(0.1, 10.0);
            d.iter_mut().for_each(|v| *v = v.map(|x| x * g));
        }
    }
}

/// Keras suara terpadu dalam LUFS (ITU-R BS.1770, dengan gerbang).
pub fn loudness(d: &[Stereo]) -> f32 {
    let mut w = d.to_vec();
    filter(&mut w, &[Biquad::new([1.535_124_9, -2.691_696_2, 1.198_392_8], [1.0, -1.690_659_3, 0.732_480_8]), Biquad::new([1.0, -2.0, 1.0], [1.0, -1.990_047_5, 0.990_072_25])]);
    // Blok 400 ms, bergeser 100 ms.
    let step = SR as usize / 10;
    let part: Vec<f64> = w.chunks(step).map(|c| c.iter().map(|v| (v[0] * v[0] + v[1] * v[1]) as f64).sum::<f64>() / step as f64).collect();
    let mut blocks: Vec<f64> = if part.len() < 4 { vec![part.iter().sum::<f64>() / part.len().max(1) as f64] } else { part.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect() };
    let lufs = |p: f64| -0.691 + 10.0 * p.max(1e-12).log10();
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
    blocks.retain(|p| lufs(*p) > -70.0);
    let rel = lufs(mean(&blocks)) - 10.0;
    blocks.retain(|p| lufs(*p) > rel);
    if blocks.is_empty() { -70.0 } else { lufs(mean(&blocks)) as f32 }
}

// ---------- Vokal ----------

/// Vokal musik stereo biasanya tepat di tengah. Pisahkan isi tengah dari isi samping
/// per pita frekuensi. Rekaman mono dibiarkan apa adanya.
fn vocals(d: &mut [Stereo], only: bool) {
    let (mut mid, mut side) = (0f64, 0f64);
    for v in d.iter() {
        mid += ((v[0] + v[1]) as f64).powi(2);
        side += ((v[0] - v[1]) as f64).powi(2);
    }
    if side < mid * 1e-4 {
        return;
    }
    const N: usize = 4096;
    const H: usize = N / 4;
    let mut plan = FftPlanner::<f32>::new();
    let (fw, bw) = (plan.plan_fft_forward(N), plan.plan_fft_inverse(N));
    let win: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos()).collect();
    let n = d.len();
    let mut out = vec![[0f32; 2]; n + 2 * N];
    let src = d.to_vec();
    let mut at = 0usize;
    while at < n + N {
        // Kiri di bagian nyata, kanan di bagian khayal: sekali FFT untuk dua kanal.
        let mut b: Vec<Complex32> = (0..N)
            .map(|i| match (at + i).checked_sub(N).and_then(|j| src.get(j)) {
                Some(v) => Complex32::new(v[0], v[1]) * win[i],
                None => Complex32::default(),
            })
            .collect();
        fw.process(&mut b);
        let z = b.clone();
        for k in 0..=N / 2 {
            let m = (N - k) % N;
            let (l, r) = ((z[k] + z[m].conj()) * 0.5, (z[k] - z[m].conj()) * Complex32::new(0.0, -0.5));
            let p = l.norm_sqr() + r.norm_sqr();
            let f = k as f32 * SR / N as f32;
            let like = if p > 1e-12 { (2.0 * (l * r.conj()).re / p).max(0.0) } else { 0.0 };
            // Bas dan simbal bukan vokal.
            let band = ((f - 90.0) / 80.0).clamp(0.0, 1.0) * (1.0 - ((f - 11_000.0) / 3000.0).clamp(0.0, 1.0));
            let g = ((like - 0.75) / 0.23).clamp(0.0, 1.0) * band;
            let c = (l + r) * 0.5 * g;
            let (l, r) = if only { (c, c) } else { (l - c, r - c) };
            let i = Complex32::new(0.0, 1.0);
            b[k] = l + i * r;
            if m != k {
                b[m] = l.conj() + i * r.conj();
            }
        }
        bw.process(&mut b);
        for (i, v) in b.iter().enumerate() {
            let o = &mut out[at + i];
            let g = win[i] / (N as f32 * 1.5);
            o[0] += v.re * g;
            o[1] += v.im * g;
        }
        at += H;
    }
    d.copy_from_slice(&out[N..N + n]);
}

// ---------- Suara jadi lagu ----------

/// Tinggi nada tiap 10 ms (Hz), 0 bila tidak bernada. `d` 48 kHz.
pub fn notes(d: &[f32]) -> Vec<f32> {
    use rayon::prelude::*;
    // 12 kHz cukup untuk suara orang.
    let low: Vec<f32> = d.chunks(4).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    const R: f32 = 12_000.0;
    const W: usize = 480;
    let raw: Vec<f32> = (0..low.len() / 120)
        .into_par_iter()
        .map(|f| {
            let at = f * 120;
            let Some(x) = low.get(at..at + W * 2) else { return 0.0 };
            let e: f32 = x[..W].iter().map(|v| v * v).sum();
            if e < W as f32 * 2e-5 {
                return 0.0;
            }
            let lags = (R / 480.0) as usize..=(R / 70.0) as usize;
            let c: Vec<f32> = lags
                .clone()
                .map(|l| {
                    let (mut xy, mut yy) = (0f32, 1e-9f32);
                    for i in 0..W {
                        xy += x[i] * x[i + l];
                        yy += x[i + l] * x[i + l];
                    }
                    xy / (e * yy).sqrt()
                })
                .collect();
            let top = c.iter().copied().fold(0.0, f32::max);
            if top < 0.55 {
                return 0.0;
            }
            // Puncak pertama yang hampir setinggi yang tertinggi: bukan oktaf di bawahnya.
            let i = (1..c.len() - 1).find(|i| c[*i] > top * 0.9 && c[*i] >= c[i - 1] && c[*i] >= c[i + 1]).unwrap_or(0);
            if i == 0 {
                return 0.0;
            }
            let (a, b, g) = (c[i - 1], c[i], c[i + 1]);
            let fine = 0.5 * (a - g) / (a - 2.0 * b + g).min(-1e-6);
            R / (*lags.start() as f32 + i as f32 + fine)
        })
        .collect();
    // Buang loncatan satu-dua bingkai.
    (0..raw.len())
        .map(|i| {
            let mut w: Vec<f32> = raw[i.saturating_sub(2)..(i + 3).min(raw.len())].to_vec();
            w.sort_by(f32::total_cmp);
            if raw[i] > 0.0 { w[w.len() / 2] } else { 0.0 }
        })
        .collect()
}

/// Ubah tinggi nada mengikuti `want` (Hz pada tiap sampel) tanpa mengubah tempo dan warna suara (PSOLA).
fn retune(d: &[f32], f0: &[f32], want: impl Fn(usize) -> f32) -> Vec<f32> {
    let n = d.len();
    let at = |i: usize| f0.get(i / 480).copied().unwrap_or(0.0);
    // Tanda di puncak tiap getaran.
    let mut marks: Vec<(usize, usize, bool)> = vec![];
    let mut i = 0usize;
    while i < n {
        let f = at(i);
        let p = if f > 0.0 { (SR / f) as usize } else { 480 };
        let mut m = i;
        if f > 0.0 && marks.last().is_some_and(|m| m.2) {
            let r = p / 5;
            m = (i.saturating_sub(r)..(i + r).min(n)).max_by(|a, b| d[*a].total_cmp(&d[*b])).unwrap_or(i);
        } else if f > 0.0 {
            m = (i..(i + p).min(n)).max_by(|a, b| d[*a].total_cmp(&d[*b])).unwrap_or(i);
        }
        if marks.last().is_none_or(|l| m > l.0) {
            marks.push((m, p, f > 0.0));
        }
        i = m.max(i) + p.max(24);
    }
    let mut out = vec![0f32; n];
    let mut sum = vec![0f32; n];
    let (mut t, mut k) = (0f32, 0usize);
    while (t as usize) < n && !marks.is_empty() {
        while k + 1 < marks.len() && (marks[k + 1].0 as f32 - t).abs() <= (marks[k].0 as f32 - t).abs() {
            k += 1;
        }
        let (m, p, voiced) = marks[k];
        let step = if voiced { (SR / want(t as usize).max(50.0)).clamp(40.0, 1200.0) } else { p as f32 };
        for j in 0..p * 2 {
            let (Some(s), Some(o)) = ((m + j).checked_sub(p), (t as usize + j).checked_sub(p)) else { continue };
            if s < n && o < n {
                let w = 0.5 - 0.5 * (TAU * (j as f32 + 0.5) / (p * 2) as f32).cos();
                out[o] += d[s] * w;
                sum[o] += w;
            }
        }
        t += step;
    }
    // Butiran yang rapat menumpuk; kembalikan ke keras semula.
    out.iter().zip(&sum).map(|(v, s)| if *s > 1.0 { v / s.powf(0.7) } else { *v }).collect()
}

/// Ucapan dinyanyikan mengikuti akor, dengan iringan yang dibuat sendiri.
pub fn song(d: &[Stereo], mood: crate::musik::Mood) -> Vec<Stereo> {
    let mono: Vec<f32> = d.iter().map(|v| (v[0] + v[1]) * 0.5).collect();
    let f0 = notes(&mono);
    let mut v: Vec<f32> = f0.iter().copied().filter(|f| *f > 0.0).collect();
    v.sort_by(f32::total_cmp);
    let middle = v.get(v.len() / 2).copied().unwrap_or(160.0);
    let (mut out, bpm, chords) = crate::musik::backing(mood, d.len() as f32 / SR);
    let beat = 60.0 / bpm * SR;
    // Melodi: nada akor berganti tiap ketuk mengikuti pola, di oktaf yang dekat dengan suara aslinya.
    const SHAPE: [usize; 16] = [0, 0, 1, 2, 2, 1, 1, 0, 2, 2, 1, 1, 0, 1, 2, 2];
    let goal = |i: usize| {
        let b = (i as f32 / beat) as usize;
        let c = chords[(b / 4).min(chords.len() - 1)][SHAPE[b % 16]];
        let f = 440.0 * 2f32.powf((c - 69.0) / 12.0);
        f * 2f32.powf((middle * 1.12 / f).log2().round())
    };
    // Perpindahan nada meluncur 60 ms, dan nada panjang sedikit bergetar.
    let mut line = vec![0f32; mono.len() / 240 + 2];
    let mut now = goal(0).ln();
    for (k, l) in line.iter_mut().enumerate() {
        now += (goal(k * 240).ln() - now) * 0.16;
        *l = now.exp() * (1.0 + 0.007 * (TAU * 5.4 * k as f32 * 240.0 / SR).sin());
    }
    let sung = retune(&mono, &f0, |i| line[i / 240]);
    let mut voice: Vec<Stereo> = sung.iter().map(|v| [*v; 2]).collect();
    enhance(&mut voice, 0.7);
    let mut room = voice.clone();
    hall(&mut room);
    let (lv, lb) = (loudness(&voice), loudness(&out));
    let (gv, gb) = (10f32.powf((-15.0 - lv.max(-50.0)) / 20.0), 10f32.powf((-22.0 - lb.max(-50.0)) / 20.0));
    for (i, o) in out.iter_mut().enumerate() {
        let (a, b) = (voice.get(i).copied().unwrap_or_default(), room.get(i).copied().unwrap_or_default());
        for c in 0..2 {
            o[c] = ((a[c] * 0.8 + b[c] * 0.3) * gv + o[c] * gb).tanh();
        }
    }
    out
}

// ---------- Ketukan ----------

const HOP: usize = 480;

/// Kekuatan awal nada tiap 10 ms.
fn onsets(p: &Pcm) -> Vec<f32> {
    use rayon::prelude::*;
    const N: usize = 1024;
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
    let frames = p.len() / HOP;
    let mags: Vec<[f32; 24]> = (0..frames)
        .into_par_iter()
        .map(|f| {
            let mut b: Vec<Complex32> = (0..N)
                .map(|i| {
                    let v = p.get((f * HOP + i) as i64 - (N / 2) as i64);
                    Complex32::new((v[0] + v[1]) * 0.5 * (0.5 - 0.5 * (TAU * i as f32 / N as f32).cos()), 0.0)
                })
                .collect();
            fft.process(&mut b);
            let mut m = [0f32; 24];
            for (i, m) in m.iter_mut().enumerate() {
                // Pita kira-kira logaritmik, 40 Hz sampai 16 kHz.
                let e = |i: usize| (40.0 * 400f32.powf(i as f32 / 24.0) * N as f32 / SR) as usize;
                let (a, z) = (e(i).max(1), e(i + 1).max(e(i) + 1).max(2));
                *m = (1.0 + 100.0 * b[a..z.min(N / 2)].iter().map(|c| c.norm()).sum::<f32>() / (z - a) as f32).ln();
            }
            m
        })
        .collect();
    let mut o = vec![0f32; frames];
    for f in 1..frames {
        o[f] = (0..24).map(|i| (mags[f][i] - mags[f - 1][i]).max(0.0) * if i < 6 { 1.6 } else { 1.0 }).sum();
    }
    // Kurangi rata-rata sekitar supaya bagian ramai dan sepi setara.
    let w = 40;
    let mut acc = vec![0f64; frames + 1];
    for i in 0..frames {
        acc[i + 1] = acc[i] + o[i] as f64;
    }
    (0..frames)
        .map(|i| {
            let (a, b) = (i.saturating_sub(w), (i + w).min(frames));
            (o[i] - ((acc[b] - acc[a]) / (b - a).max(1) as f64) as f32).max(0.0)
        })
        .collect()
}

/// Waktu ketukan: cari tempo, lalu urutan ketukan terbaik dengan pemrograman dinamis.
pub fn beats(p: &Pcm) -> Vec<Ticks> {
    let o = onsets(p);
    let n = o.len();
    let peak = o.iter().copied().fold(0.0, f32::max);
    if n < 100 || peak < 0.5 {
        return vec![];
    }
    let mean = o.iter().sum::<f32>() / n as f32;
    let sd = (o.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n as f32).sqrt().max(1e-6);
    let s: Vec<f32> = (0..n).map(|i| (o[i] * 0.5 + (o[i.saturating_sub(1)] + o[(i + 1).min(n - 1)]) * 0.25) / sd).collect();
    // 60 sampai 200 ketukan per menit, condong ke 120.
    let mut best = (f32::MIN, 50usize);
    for lag in 30..=100usize {
        if lag * 2 >= n {
            break;
        }
        let c: f32 = (lag..n).map(|i| s[i] * s[i - lag]).sum::<f32>() / (n - lag) as f32;
        let w = (-0.5 * ((lag as f32 / 50.0).log2() / 0.9).powi(2)).exp();
        if c * w > best.0 {
            best = (c * w, lag);
        }
    }
    let period = best.1 as f32;
    let (mut score, mut from) = (s.clone(), vec![usize::MAX; n]);
    for i in 0..n {
        let (a, b) = ((period * 0.5) as usize, (period * 2.0) as usize);
        let mut top = (0.0, usize::MAX);
        for d in a..=b {
            let Some(j) = i.checked_sub(d) else { break };
            let v = score[j] - 100.0 * (d as f32 / period).ln().powi(2);
            if v > top.0 {
                top = (v, j);
            }
        }
        if top.1 != usize::MAX {
            score[i] += top.0;
            from[i] = top.1;
        }
    }
    let start = n.saturating_sub((period * 1.5) as usize);
    let mut i = (start..n).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(n - 1);
    let mut v = vec![];
    while i != usize::MAX {
        v.push(i);
        i = from[i];
    }
    v.reverse();
    // Bagian yang benar-benar sunyi tidak diberi ketukan.
    v.retain(|i| p.peaks.get(i.saturating_sub(4)..(i + 12).min(p.peaks.len())).is_some_and(|s| s.iter().any(|v| *v > 3)));
    v.into_iter().map(|i| (i * HOP) as i64 * TICKS_PER_SAMPLE).collect()
}

// ---------- Cocokkan dua rekaman ----------

/// Waktu di `a` = waktu di `b` + hasil. Tidak ada hasil bila suaranya berbeda.
pub fn offset(a: &Pcm, b: &Pcm) -> Option<Ticks> {
    // Kasar: selubung perubahan keras per 10 ms, korelasi silang lewat FFT.
    let env = |p: &Pcm| -> Vec<f32> {
        let v: Vec<f32> = p.samples().chunks(HOP * 2).map(|c| (c.iter().map(|s| (*s as f32 / 32768.0).powi(2)).sum::<f32>() / c.len() as f32 + 1e-7).ln()).collect();
        v.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect()
    };
    let (ea, eb) = (env(a), env(b));
    if ea.len() < 20 || eb.len() < 20 {
        return None;
    }
    let n = (ea.len() + eb.len()).next_power_of_two();
    let mut plan = FftPlanner::<f32>::new();
    let pad = |v: &[f32]| {
        let m = v.iter().sum::<f32>() / v.len() as f32;
        let mut o: Vec<Complex32> = v.iter().map(|x| Complex32::new(x - m, 0.0)).collect();
        o.resize(n, Complex32::default());
        o
    };
    let (mut fa, mut fb) = (pad(&ea), pad(&eb));
    let f = plan.plan_fft_forward(n);
    f.process(&mut fa);
    f.process(&mut fb);
    for (x, y) in fa.iter_mut().zip(&fb) {
        *x *= y.conj();
    }
    plan.plan_fft_inverse(n).process(&mut fa);
    let c: Vec<f32> = fa.iter().map(|v| v.re).collect();
    let i = (0..n).max_by(|x, y| c[*x].total_cmp(&c[*y]))?;
    let sd = (c.iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt();
    if c[i] < sd * 5.0 {
        return None;
    }
    let coarse = if i > n / 2 { i as i64 - n as i64 } else { i as i64 } * HOP as i64;
    // Halus: cocokkan gelombangnya di sekitar bagian terkeras yang ada di kedua rekaman.
    const W: i64 = 24_000;
    let (lo, hi) = ((-coarse).max(0), (a.len() as i64 - coarse).min(b.len() as i64) - W);
    let power = |s: i64| (0..W).step_by(37).map(|k| b.get(s + k)[0].powi(2)).sum::<f32>();
    let at = (lo..hi.max(lo + 1)).step_by(W as usize / 2).max_by(|x, y| power(*x).total_cmp(&power(*y)))?;
    let mono = |p: &Pcm, i: i64| {
        let v = p.get(i);
        v[0] + v[1]
    };
    let y: Vec<f32> = (0..W).map(|k| mono(b, at + k)).collect();
    use rayon::prelude::*;
    let fine = (-960i64..=960)
        .into_par_iter()
        .map(|d| {
            let (mut xy, mut xx) = (0f32, 1e-6f32);
            for (k, y) in y.iter().enumerate() {
                let x = mono(a, at + coarse + d + k as i64);
                xy += x * y;
                xx += x * x;
            }
            (xy / xx.sqrt(), d)
        })
        .max_by(|x, y| x.0.total_cmp(&y.0))?
        .1;
    Some((coarse + fine) * TICKS_PER_SAMPLE)
}

/// Untuk tes: kekuatan satu frekuensi (Goertzel), 1 = gelombang penuh.
pub fn tone(d: &[f32], hz: f32) -> f32 {
    let w = 2.0 * PI * hz / SR;
    let (mut re, mut im) = (0f64, 0f64);
    for (i, v) in d.iter().enumerate() {
        let a = (w as f64) * i as f64;
        re += *v as f64 * a.cos();
        im += *v as f64 * a.sin();
    }
    (2.0 * (re * re + im * im).sqrt() / d.len().max(1) as f64) as f32
}
