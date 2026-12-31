//! Teks menjadi suara memakai suara yang terpasang di sistem. Semuanya di perangkat ini.
use crate::media::probe;
use crate::model::Media;
pub use crate::sistem::VoiceInfo;
use anyhow::{Result, bail};
use sha2::{Digest, Sha256};
use std::path::Path;

pub fn voices() -> Vec<VoiceInfo> {
    let mut v = crate::sistem::voices();
    // Suara Indonesia paling atas.
    v.sort_by_key(|x| (!x.language.starts_with("id"), x.language.clone(), x.name.clone()));
    v
}

/// Ucapkan `text` ke file WAV di `dir`. `rate` 0,5..2.
pub fn speak(dir: &Path, text: &str, voice: &str, rate: f32) -> Result<Media> {
    let text = text.trim();
    if text.is_empty() {
        bail!("Tulis dulu kalimatnya");
    }
    std::fs::create_dir_all(dir)?;
    let h = Sha256::digest(format!("v1|{voice}|{rate:.2}|{text}"));
    let out = dir.join(format!("suara-{}.wav", h[..8].iter().map(|b| format!("{b:02x}")).collect::<String>()));
    if !out.exists() {
        crate::sistem::speak(&out, text, voice, rate)?;
    }
    let mut m = probe(&out)?;
    let short: String = text.chars().take(28).collect();
    m.name = format!("Suara: {short}{}", if text.chars().count() > 28 { "…" } else { "" });
    Ok(m)
}
