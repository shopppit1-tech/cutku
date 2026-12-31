//! Mencari musik dan efek suara berlisensi bebas di Openverse (Jamendo, Freesound, Wikimedia).
//! Yang dikirim hanya kata yang dicari. Tidak perlu akun.
use crate::media::probe;
use crate::model::*;
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

const API: &str = "https://api.openverse.org/v1/audio/";

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    pub creator: String,
    /// Mis. "CC BY 4.0".
    pub license: String,
    pub url: String,
    pub page: String,
    pub seconds: f32,
    pub credit: String,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(12))).timeout_recv_response(Some(Duration::from_secs(25))).user_agent("Mozilla/5.0 (video-editor)").build().into()
}

/// Cari lagu (`music`) atau efek suara. Hanya lisensi yang boleh dipakai untuk usaha dan boleh diubah.
pub fn search(words: &str, music: bool, page: u32) -> Result<(Vec<Hit>, u64)> {
    let words = words.trim();
    if words.is_empty() {
        bail!("Tulis dulu apa yang dicari");
    }
    let mut r = agent()
        .get(API)
        .query("q", words)
        .query("page", page.to_string())
        .query("page_size", "20")
        .query("license_type", "commercial,modification")
        // Openverse tidak menandai efek suara, jadi yang dipilih adalah sumbernya.
        .query(if music { "category" } else { "source" }, if music { "music" } else { "freesound" })
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(429) => anyhow::anyhow!("Terlalu banyak pencarian. Coba lagi beberapa menit lagi."),
            _ => anyhow::anyhow!("Pustaka daring tidak bisa dihubungi. Periksa internet."),
        })?;
    let j: serde_json::Value = r.body_mut().read_json().context("Jawaban pustaka daring tidak dikenal")?;
    Ok(parse(&j))
}

pub fn parse(j: &serde_json::Value) -> (Vec<Hit>, u64) {
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().trim().to_string();
    let v = j["results"].as_array().map_or(vec![], |a| {
        a.iter()
            .filter_map(|x| {
                let url = s(&x["url"]);
                let code = s(&x["license"]);
                // Hanya alamat aman; lisensi yang melarang usaha atau perubahan tidak ditampilkan.
                if !url.starts_with("https://") || code.contains("nc") || code.contains("nd") {
                    return None;
                }
                let license = match code.as_str() {
                    "cc0" => "CC0 (bebas)".to_string(),
                    "pdm" => "Domain publik".to_string(),
                    c => format!("CC {} {}", c.to_uppercase(), s(&x["license_version"])),
                };
                let title = Some(s(&x["title"])).filter(|t| !t.is_empty()).unwrap_or("Tanpa judul".into());
                let creator = Some(s(&x["creator"])).filter(|t| !t.is_empty()).unwrap_or("Tanpa nama".into());
                let page = s(&x["foreign_landing_url"]);
                Some(Hit { credit: format!("\"{title}\" oleh {creator}, {license}, {page}"), title, creator, license, url, page, seconds: x["duration"].as_f64().unwrap_or(0.0) as f32 / 1000.0 })
            })
            .collect()
    });
    (v, j["result_count"].as_u64().unwrap_or(0))
}

/// Unduh satu suara ke `dir` dan kenali isinya.
pub fn fetch(h: &Hit, dir: &Path, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Media> {
    const MOST: u64 = 120_000_000;
    std::fs::create_dir_all(dir)?;
    let id: String = Sha256::digest(&h.url)[..8].iter().map(|b| format!("{b:02x}")).collect();
    let out = dir.join(format!("{id}.audio"));
    if !out.exists() {
        let tmp = dir.join(format!("{id}.part"));
        let r = agent().get(&h.url).call().map_err(|_| anyhow::anyhow!("Suara ini tidak bisa diunduh sekarang"))?;
        let size = r.body().content_length();
        let mut b = r.into_body().into_reader();
        let mut f = std::fs::File::create(&tmp)?;
        let (mut buf, mut n) = (vec![0u8; 1 << 16], 0u64);
        loop {
            let k = b.read(&mut buf).context("Unduhan terputus")?;
            n += k as u64;
            if cancel.load(Relaxed) || n > MOST {
                drop(f);
                let _ = std::fs::remove_file(&tmp);
                bail!("{}", if n > MOST { "Filenya terlalu besar" } else { "Dibatalkan" });
            }
            if k == 0 {
                break;
            }
            f.write_all(&buf[..k])?;
            progress(size.map_or(0.5, |s| n as f32 / s.max(1) as f32));
        }
        f.sync_all()?;
        drop(f);
        // Yang bukan suara tidak disimpan.
        if !probe(&tmp).is_ok_and(|m| m.has_audio) {
            let _ = std::fs::remove_file(&tmp);
            bail!("File yang diterima bukan suara");
        }
        std::fs::rename(&tmp, &out)?;
    }
    let m = probe(&out)?;
    Ok(Media { name: format!("{} - {}", h.title, h.creator), kind: MediaKind::Audio, width: 0, height: 0, fps: 0.0, credit: h.credit.clone(), ..m })
}

/// Hasil pemeriksaan hak cipta satu suara di proyek.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rights {
    /// Buatan CutKu atau rekaman sendiri.
    Own,
    /// Bebas dipakai, tetapi pembuatnya harus disebut.
    Credit,
    /// File dari luar tanpa keterangan.
    Unknown,
    /// Keterangan di dalam filenya menyebut lagu atau pemegang hak.
    Risk,
}

/// Periksa satu media bersuara. Kamera dan rekaman suara biasanya tidak punya keterangan lagu.
pub fn rights(m: &Media, own: &[&Path]) -> (Rights, String) {
    if !m.credit.is_empty() {
        return if m.credit.contains("CC0") || m.credit.contains("Domain publik") { (Rights::Own, m.credit.clone()) } else { (Rights::Credit, m.credit.clone()) };
    }
    let p = Path::new(&m.path);
    if own.iter().any(|d| p.starts_with(d)) {
        return (Rights::Own, "Dibuat atau direkam di CutKu".into());
    }
    let tags = tags(p);
    let get = |k: &str| tags.iter().find(|t| t.0.eq_ignore_ascii_case(k)).map(|t| t.1.clone()).filter(|v| !v.trim().is_empty());
    let who = get("copyright").or_else(|| get("artist")).or_else(|| get("album_artist")).or_else(|| get("tsrc")).or_else(|| get("isrc")).or_else(|| get("publisher"));
    match (who, m.kind) {
        (Some(w), _) => (Rights::Risk, format!("Filenya mencantumkan: {}{}", get("title").map_or(String::new(), |t| format!("{t}, ")), w)),
        (None, MediaKind::Audio) => (Rights::Unknown, "File suara dari luar tanpa keterangan hak".into()),
        (None, _) => (Rights::Unknown, "Suara bawaan video. Aman bila video ini rekamanmu sendiri".into()),
    }
}
/// Keterangan di dalam file (judul, artis, hak cipta).
fn tags(p: &Path) -> Vec<(String, String)> {
    let Ok(mut c) = crate::media::tool("ffprobe") else { return vec![] };
    let Ok(o) = c.args(["-v", "error", "-show_entries", "format_tags:stream_tags", "-of", "json"]).arg(p).output() else { return vec![] };
    let Ok(j) = serde_json::from_slice::<serde_json::Value>(&o.stdout) else { return vec![] };
    let mut v = vec![];
    for t in std::iter::once(&j["format"]["tags"]).chain(j["streams"].as_array().into_iter().flatten().map(|s| &s["tags"])) {
        v.extend(t.as_object().into_iter().flatten().filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_string()))));
    }
    v
}
