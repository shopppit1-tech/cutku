//! Rekam suara dari mikrofon. Hanya berjalan setelah pengguna menekan tombol rekam.
use crate::media::{probe, tail, tool};
use crate::model::Media;
use anyhow::{Result, anyhow, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

pub struct Recorder {
    stream: cpal::Stream,
    buf: Arc<Mutex<Vec<f32>>>,
    level: Arc<AtomicU32>,
    rate: u32,
    channels: u16,
}

impl Recorder {
    pub fn start() -> Result<Recorder> {
        let dev = cpal::default_host().default_input_device().ok_or_else(|| anyhow!("Mikrofon tidak ditemukan"))?;
        let cfg = dev.default_input_config().map_err(|_| anyhow!("Mikrofon tidak bisa dibuka. {}", crate::sistem::IZIN_MIK))?;
        let (rate, channels) = (cfg.sample_rate(), cfg.channels());
        let buf: Arc<Mutex<Vec<f32>>> = Default::default();
        let level: Arc<AtomicU32> = Default::default();
        let (b, l) = (buf.clone(), level.clone());
        let push = move |it: &mut dyn Iterator<Item = f32>| {
            let Ok(mut b) = b.lock() else { return };
            let from = b.len();
            b.extend(it);
            let peak = b[from..].iter().fold(0f32, |a, v| a.max(v.abs()));
            l.store(peak.max(f32::from_bits(l.load(Relaxed)) * 0.85).to_bits(), Relaxed);
        };
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(cfg.config(), move |d: &[f32], _: &cpal::InputCallbackInfo| push(&mut d.iter().copied()), |_| {}, None),
            cpal::SampleFormat::I16 => dev.build_input_stream(cfg.config(), move |d: &[i16], _: &cpal::InputCallbackInfo| push(&mut d.iter().map(|v| *v as f32 / 32768.0)), |_| {}, None),
            _ => bail!("Format mikrofon ini tidak didukung"),
        }
        .map_err(|_| anyhow!("Mikrofon tidak bisa dibuka. {}", crate::sistem::IZIN_MIK))?;
        stream.play()?;
        Ok(Recorder { stream, buf, level, rate, channels })
    }
    pub fn seconds(&self) -> f64 {
        self.buf.lock().map_or(0, |b| b.len()) as f64 / self.channels.max(1) as f64 / self.rate as f64
    }
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Relaxed))
    }
    pub fn stop(self, dir: &Path) -> Result<Media> {
        drop(self.stream);
        let b = std::mem::take(&mut *self.buf.lock().map_err(|_| anyhow!("Rekaman rusak"))?);
        save(dir, &b, self.rate, self.channels)
    }
}

/// Simpan sampel mentah sebagai WAV 48 kHz stereo.
pub fn save(dir: &Path, samples: &[f32], rate: u32, channels: u16) -> Result<Media> {
    if samples.len() < rate as usize / 10 * channels.max(1) as usize {
        bail!("Rekamannya terlalu pendek");
    }
    std::fs::create_dir_all(dir)?;
    let id = crate::store::new_id();
    let raw = dir.join(format!("rekaman-{id}.raw"));
    let out = dir.join(format!("rekaman-{id}.wav"));
    std::fs::write(&raw, bytemuck::cast_slice::<f32, u8>(samples))?;
    let r = tool("ffmpeg")?.args(["-v", "error", "-y", "-f", "f32le", "-ar", &rate.to_string(), "-ac", &channels.to_string(), "-i"]).arg(&raw).args(["-ar", "48000", "-ac", "2", "-c:a", "pcm_s16le"]).arg(&out).output();
    let _ = std::fs::remove_file(&raw);
    let r = r?;
    if !r.status.success() {
        bail!("Rekaman tidak bisa disimpan: {}", tail(&String::from_utf8_lossy(&r.stderr)));
    }
    Ok(Media { name: "Rekaman suara".into(), ..probe(&out)? })
}
