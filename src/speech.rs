//! Subtitle otomatis lokal dengan whisper.cpp. Suara tidak pernah keluar dari komputer.
use crate::media::{Asset, Job, Library, spawn, tail, tool};
use crate::model::*;
use anyhow::{Context, Result, anyhow, bail};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

pub fn available() -> bool {
    crate::tools::program("whisper", "whisper-cli").is_some()
}

/// Bahasa yang dikenali: kode dan namanya. Yang paling sering dipakai di sini ada di atas.
pub const LANGUAGES: [(&str, &str); 100] = [
    ("id", "Indonesia"), ("en", "Inggris"), ("jv", "Jawa"), ("su", "Sunda"), ("ms", "Melayu"), ("ar", "Arab"), ("ja", "Jepang"), ("ko", "Korea"), ("zh", "Mandarin"), ("auto", "Deteksi otomatis"),
    ("af", "Afrikaans"), ("sq", "Albania"), ("am", "Amhar"), ("hy", "Armenia"), ("as", "Assam"), ("az", "Azerbaijan"), ("ba", "Bashkir"), ("eu", "Basque"), ("be", "Belarus"), ("nl", "Belanda"),
    ("bn", "Bengali"), ("bs", "Bosnia"), ("br", "Breton"), ("bg", "Bulgaria"), ("my", "Burma"), ("cs", "Ceko"), ("da", "Denmark"), ("et", "Estonia"), ("fo", "Faroe"), ("fi", "Finlandia"),
    ("gl", "Galisia"), ("ka", "Georgia"), ("gu", "Gujarat"), ("ha", "Hausa"), ("haw", "Hawaii"), ("hi", "Hindi"), ("hu", "Hungaria"), ("he", "Ibrani"), ("is", "Islandia"), ("it", "Italia"),
    ("de", "Jerman"), ("kn", "Kannada"), ("yue", "Kanton"), ("ca", "Katalan"), ("kk", "Kazakh"), ("km", "Khmer"), ("hr", "Kroasia"), ("ht", "Kreol Haiti"), ("lo", "Lao"), ("la", "Latin"),
    ("lv", "Latvia"), ("ln", "Lingala"), ("lt", "Lithuania"), ("lb", "Luksemburg"), ("mk", "Makedonia"), ("mg", "Malagasi"), ("ml", "Malayalam"), ("mt", "Malta"), ("mi", "Maori"), ("mr", "Marathi"),
    ("mn", "Mongolia"), ("ne", "Nepal"), ("no", "Norwegia"), ("nn", "Nynorsk"), ("oc", "Oksitan"), ("ps", "Pashto"), ("fa", "Persia"), ("pl", "Polandia"), ("pt", "Portugis"), ("fr", "Prancis"),
    ("pa", "Punjabi"), ("ro", "Rumania"), ("ru", "Rusia"), ("sa", "Sanskerta"), ("sr", "Serbia"), ("sn", "Shona"), ("sd", "Sindhi"), ("si", "Sinhala"), ("sk", "Slovakia"), ("sl", "Slovenia"),
    ("so", "Somalia"), ("es", "Spanyol"), ("sw", "Swahili"), ("sv", "Swedia"), ("tl", "Tagalog"), ("tg", "Tajik"), ("ta", "Tamil"), ("tt", "Tatar"), ("te", "Telugu"), ("th", "Thai"),
    ("bo", "Tibet"), ("tr", "Turki"), ("tk", "Turkmen"), ("uk", "Ukraina"), ("ur", "Urdu"), ("uz", "Uzbek"), ("vi", "Vietnam"), ("cy", "Wales"), ("yi", "Yiddi"), ("yo", "Yoruba"),
];

/// Siapkan model suara; diunduh bila pengguna baru pertama memakainya.
fn model(j: &Job, id: &str) -> Result<std::path::PathBuf> {
    if let Some(m) = crate::tools::speech_model(id)
        && crate::tools::speech_model_path(m.id).is_none()
    {
        crate::tools::download_model(m.id, &j.cancel, &|p| j.set(p * 0.3))?;
    }
    crate::tools::speech_model_path(id).ok_or_else(|| anyhow!("Model suara belum ada"))
}
/// Dengarkan sebuah WAV 16 kHz; hasilnya JSON dari whisper.cpp.
fn listen(l: &Library, wav: &Path, mp: &Path, lang: &str, extra: &[&str], length: f64, j: &Job) -> Result<String> {
    let exe = crate::tools::program("whisper", "whisper-cli").ok_or_else(|| anyhow!("Mesin subtitle tidak ditemukan. Pasang ulang CutKu."))?;
    let base = l.dir.join(format!("dengar-{}", crate::store::new_id()));
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).max(2));
    let mut c = Command::new(&exe);
    crate::media::background(&mut c).current_dir(exe.parent().unwrap());
    c.arg("-m").arg(mp).arg("-f").arg(wav).args(["-l", lang, "-t", &threads.to_string()]).args(extra).args(["-oj", "-pp", "-np", "-of"]).arg(&base);
    let mut r = spawn(c, false, true)?;
    // Kemajuan ditulis ke stderr; stdout dibuang sambil memantau pembatalan.
    let o = r.output.take().unwrap();
    let t = std::thread::spawn(move || BufReader::new(o).lines().map_while(Result::ok).count());
    let start = std::time::Instant::now();
    while r.child.try_wait()?.is_none() {
        if j.cancelled() {
            let _ = r.child.kill();
            let _ = r.child.wait();
            bail!("Dibatalkan");
        }
        let k = start.elapsed().as_secs_f64() / (length.max(1.0) * 0.4 + 5.0);
        j.set(0.3 + 0.7 * (1.0 - (-k).exp()) as f32);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = t.join();
    let (ok, msg) = r.wait()?;
    if !ok {
        bail!("Transkrip gagal: {}", tail(&msg));
    }
    let json = l.dir.join(format!("{}.json", base.file_name().unwrap().to_string_lossy()));
    let b = std::fs::read(&json).context("Hasil transkrip tidak terbaca")?;
    let _ = std::fs::remove_file(&json);
    Ok(String::from_utf8_lossy(&b).into_owned())
}
/// Suara satu media sebagai WAV 16 kHz untuk didengarkan.
fn voice(l: &Library, a: &Asset, name: &str) -> Result<std::path::PathBuf> {
    let wav = l.file(&a.key, name);
    let out = tool("ffmpeg")?.args(["-v", "error", "-y", "-f", "s16le", "-ar", "48000", "-ac", "2", "-i"]).arg(l.file(&a.key, "pcm")).args(["-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"]).arg(&wav).output()?;
    if !out.status.success() {
        bail!("{}", tail(&String::from_utf8_lossy(&out.stderr)));
    }
    Ok(wav)
}

pub fn transcribe(lib: &Arc<Library>, a: &Arc<Asset>, id: &str, lang: &str) {
    let (id, lang) = (id.to_string(), lang.to_string());
    lib.job(a, "transcript", format!("Transkrip {}", a.media.name), move |l, a, j| {
        let mp = model(j, &id)?;
        l.wait_ready(a, &j.cancel)?;
        let wav = voice(l, a, "speech.wav")?;
        // Potongan pendek per kata supaya enak dibaca sebagai subtitle.
        let r = listen(l, &wav, &mp, &lang, &["-ml", "42", "-sow"], secs(a.media.duration), j);
        let _ = std::fs::remove_file(&wav);
        let v = parse(&r?)?;
        std::fs::write(l.file(&a.key, "transcript.json"), serde_json::to_vec(&v)?)?;
        *a.transcript.write().unwrap() = Some(Arc::new(v));
        // Boleh diulang, misalnya dengan model yang lebih besar.
        l.finish(a, "transcript");
        Ok(())
    });
}

/// Dengarkan kata demi kata, termasuk bunyi ragu seperti "eee" dan "um".
pub fn words(lib: &Arc<Library>, a: &Arc<Asset>, id: &str, lang: &str) {
    let (id, lang) = (id.to_string(), lang.to_string());
    lib.job(a, "words", format!("Mencari kata pengisi di {}", a.media.name), move |l, a, j| {
        let mp = model(j, &id)?;
        l.wait_ready(a, &j.cancel)?;
        let wav = voice(l, a, "words.wav")?;
        // Contoh kalimat membuat mesin menuliskan bunyi ragu, yang biasanya dilewati.
        let hint = if lang == "id" { "Eee, jadi, em, anu... hmm, ya, ehm, begitu. Um, uh, eee, terus..." } else { "Um, so, uh, like... hmm, you know, er, ah. Umm, uhh, well..." };
        let r = listen(l, &wav, &mp, &lang, &["-ml", "1", "-sow", "--prompt", hint], secs(a.media.duration), j);
        let _ = std::fs::remove_file(&wav);
        let v = parse(&r?)?;
        std::fs::write(l.file(&a.key, "words.json"), serde_json::to_vec(&v)?)?;
        *a.words.write().unwrap() = Some(Arc::new(v));
        l.finish(a, "words");
        Ok(())
    });
}

/// Lirik sebuah lagu: vokalnya ditonjolkan dulu, lalu didengarkan. Waktu dihitung dari awal rentang.
pub fn lyrics(l: &Arc<Library>, m: &Media, range: (Ticks, Ticks), id: &str, lang: &str, j: &Job) -> Result<Vec<(Ticks, Ticks, String)>> {
    let a = l.asset(m);
    let mp = model(j, id)?;
    l.wait_ready(&a, &j.cancel)?;
    let pcm = a.pcm.read().unwrap().clone().ok_or_else(|| anyhow!("Klip ini tidak punya suara"))?;
    let mut d: Vec<[f32; 2]> = (range.0 / TICKS_PER_SAMPLE..range.1 / TICKS_PER_SAMPLE).map(|i| pcm.get(i)).collect();
    // Hanya lagu stereo yang vokalnya bisa ditonjolkan; rekaman mono didengarkan apa adanya.
    let side = d.iter().step_by(7).map(|v| (v[0] - v[1]).abs()).sum::<f32>() / d.iter().step_by(7).map(|v| v[0].abs() + v[1].abs()).sum::<f32>().max(1e-6);
    if side > 0.05 {
        let v = d.clone();
        crate::sound::process(&mut d, &Sound { vocals: Vocals::Only, ..Default::default() });
        d.iter_mut().zip(v).for_each(|(x, o)| *x = [x[0] + o[0] * 0.15, x[1] + o[1] * 0.15]);
    }
    let (full, wav) = (l.file(&a.key, "lirik48.wav"), l.file(&a.key, "lirik.wav"));
    crate::derive::wav(&full, d.iter().copied(), d.len())?;
    let o = tool("ffmpeg")?.args(["-v", "error", "-y", "-i"]).arg(&full).args(["-ar", "16000", "-ac", "1"]).arg(&wav).output()?;
    let _ = std::fs::remove_file(&full);
    if !o.status.success() {
        bail!("{}", tail(&String::from_utf8_lossy(&o.stderr)));
    }
    let hint = if lang == "id" { "Lirik lagu:" } else { "Song lyrics:" };
    let r = listen(l, &wav, &mp, lang, &["-ml", "46", "-sow", "--prompt", hint], secs(range.1 - range.0), j);
    let _ = std::fs::remove_file(&wav);
    let v: Vec<_> = parse(&r?)?;
    if v.is_empty() {
        bail!("Tidak ada kata yang terdengar jelas di lagu ini");
    }
    Ok(v)
}

/// Baca keluaran JSON whisper.cpp; buang penanda bunyi seperti [MUSIC].
pub fn parse(s: &str) -> Result<Vec<(Ticks, Ticks, String)>> {
    let j: serde_json::Value = serde_json::from_str(s)?;
    let items = j["transcription"].as_array().ok_or_else(|| anyhow!("Format transkrip tidak dikenal"))?;
    Ok(items
        .iter()
        .filter_map(|i| {
            let (a, b) = (i["offsets"]["from"].as_i64()?, i["offsets"]["to"].as_i64()?);
            let t = i["text"].as_str()?.trim();
            // Lirik ditulis di antara not balok; hanya notnya yang dibuang.
            let t = if t.starts_with('♪') { t.trim_matches(|c: char| c == '♪' || c.is_whitespace()) } else { t };
            let noise = t.is_empty() || (t.starts_with(['[', '(', '*']) && t.ends_with([']', ')', '*']));
            (!noise && b > a).then(|| (a * TPS / 1000, b * TPS / 1000, t.to_string()))
        })
        .collect())
}
