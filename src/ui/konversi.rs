//! Ubah format dan perkecil video tanpa membuka proyek.
use super::App;
use super::theme::{bold, modal, pal};
use crate::export::{Progress, human};
use crate::ubah::{Format, Job, convert, target, usable};
use eframe::egui::{self, RichText, vec2};
use egui_phosphor::regular as ic;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

type Done = Vec<Result<(PathBuf, u64, u64), String>>;
struct Run {
    progress: Arc<Progress>,
    /// Hasil tiap file: (file baru, ukuran lama, ukuran baru).
    done: Arc<Mutex<Done>>,
    count: usize,
}
pub(crate) struct State {
    pub open: bool,
    /// Tujuannya memperkecil, bukan mengganti format.
    shrink: bool,
    pub files: Vec<PathBuf>,
    format: Format,
    limit: Option<f32>,
    short: Option<u32>,
    dir: Option<PathBuf>,
    run: Option<Run>,
}
impl Default for State {
    fn default() -> Self {
        State { open: false, shrink: false, files: vec![], format: Format::Mp4, limit: None, short: None, dir: None, run: None }
    }
}
impl State {
    fn running(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.done.lock().unwrap().len() < r.count)
    }
}
/// Batas ukuran yang sering dipakai (MB).
const LIMITS: [(f32, &str); 6] = [(8.0, "8 MB"), (16.0, "16 MB, WhatsApp"), (25.0, "25 MB, email"), (50.0, "50 MB"), (100.0, "100 MB"), (500.0, "500 MB")];

impl App {
    pub(crate) fn open_convert(&mut self, shrink: bool) {
        let s = &mut self.konversi;
        s.open = true;
        if !s.running() {
            *s = State { open: true, shrink, limit: shrink.then_some(16.0), ..Default::default() };
        }
    }
    pub(crate) fn convert_dialog(&mut self, ctx: &egui::Context) {
        if !self.konversi.open {
            return;
        }
        let c = pal(ctx);
        let (mut close, mut pick, mut start) = (false, false, false);
        let r = modal(ctx, "konversi").show(ctx, |ui| {
            super::theme::fit(ui, 470.0);
            let s = &mut self.konversi;
            ui.heading(if s.shrink { "Perkecil video" } else { "Ubah format" });
            if let Some(r) = &s.run {
                let done = r.done.lock().unwrap().clone();
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for d in &done {
                        match d {
                            Ok((f, a, b)) => {
                                ui.label(RichText::new(format!("{} {}", ic::CHECK_CIRCLE, f.file_name().unwrap_or_default().to_string_lossy())).color(c.ok));
                                ui.label(RichText::new(format!("{} menjadi {}", human(*a), human(*b))).color(c.dim).small());
                            }
                            Err(e) => {
                                ui.label(RichText::new(format!("{} {e}", ic::WARNING)).color(c.danger));
                            }
                        }
                    }
                });
                if done.len() < r.count {
                    let k = r.progress.fraction();
                    ui.label(format!("File {} dari {}", done.len() + 1, r.count));
                    ui.add(egui::ProgressBar::new(k).text(format!("{:.0}%", k * 100.0)));
                    ui.horizontal(|ui| {
                        if ui.button("Batalkan").clicked() {
                            r.progress.cancel.store(true, Relaxed);
                        }
                        if ui.button("Sembunyikan").on_hover_text("Tetap berjalan").clicked() {
                            close = true;
                        }
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
                } else {
                    let last = done.iter().rev().find_map(|d| d.as_ref().ok()).map(|d| d.0.clone());
                    ui.horizontal(|ui| {
                        if let Some(f) = last {
                            if ui.add(egui::Button::new(bold(if crate::sistem::PONSEL { "Buka" } else { "Buka folder" }).color(c.on_accent)).fill(c.accent)).clicked() {
                                crate::sistem::reveal(&f.to_string_lossy());
                            }
                            #[cfg(target_os = "android")]
                            if ui.button("Bagikan").clicked() {
                                crate::sistem::share(&f.to_string_lossy(), "");
                            }
                        }
                        if ui.button("File lain").clicked() {
                            s.run = None;
                            s.files.clear();
                        }
                        if ui.button("Tutup").clicked() {
                            close = true;
                        }
                    });
                }
                return;
            }
            ui.label(RichText::new(if s.shrink { "Pilih ukuran paling besar; mutunya disesuaikan supaya pas. File asli tidak diubah." } else { "Video atau suara apa pun menjadi format lain. File asli tidak diubah." }).color(c.dim));
            ui.horizontal(|ui| {
                pick = ui.button(format!("{} Pilih file…", ic::FOLDER_OPEN)).clicked();
                ui.add(egui::Label::new(match s.files.len() {
                    0 => "Belum ada file".to_string(),
                    1 => s.files[0].file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    n => format!("{n} file"),
                }).truncate());
            });
            egui::Grid::new("atur-konversi").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                ui.label("Format");
                egui::ComboBox::from_id_salt("format-hasil").width(170.0).selected_text(s.format.label()).show_ui(ui, |ui| {
                    for f in usable().iter().filter(|f| !s.shrink || !matches!(f, Format::Gif | Format::Wav | Format::Flac)) {
                        ui.selectable_value(&mut s.format, *f, f.label());
                    }
                });
                ui.end_row();
                if s.format.picture() {
                    ui.label("Resolusi");
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut s.short, None, if s.shrink { "Otomatis" } else { "Seperti asli" });
                        for (v, l) in [(1080, "1080p"), (720, "720p"), (480, "480p"), (360, "360p")] {
                            ui.selectable_value(&mut s.short, Some(v), l);
                        }
                    });
                    ui.end_row();
                }
                if s.shrink {
                    ui.label("Paling besar");
                    ui.horizontal_wrapped(|ui| {
                        for (v, l) in LIMITS {
                            ui.selectable_value(&mut s.limit, Some(v), l);
                        }
                        let mut v = s.limit.unwrap_or(16.0);
                        if ui.add(egui::DragValue::new(&mut v).range(1.0..=4000.0).speed(1.0).max_decimals(0).suffix(" MB")).changed() {
                            s.limit = Some(v);
                        }
                    });
                    ui.end_row();
                }
                if !crate::sistem::PONSEL {
                    ui.label("Simpan ke");
                    ui.horizontal(|ui| {
                        let at = s.dir.clone().or_else(|| s.files.first().and_then(|f| f.parent()).map(|p| p.to_path_buf()));
                        ui.add(egui::Label::new(at.map_or("Folder yang sama".into(), |d| d.display().to_string())).truncate());
                    });
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                start = ui.add_enabled(!s.files.is_empty(), egui::Button::new(bold(if s.shrink { "Perkecil" } else { "Ubah" }).color(c.on_accent)).fill(c.accent).min_size(vec2(120.0, 32.0))).clicked();
                close |= ui.add(egui::Button::new("Batal").min_size(vec2(70.0, 32.0))).clicked();
            });
        });
        if pick {
            self.ask(super::Want::Convert);
        }
        if start {
            self.start_convert();
        }
        if close || r.should_close() {
            self.konversi.open = false;
        }
    }
    /// File yang dipilih atau dikirim dari luar.
    pub fn convert_files(&mut self, v: Vec<PathBuf>) {
        self.konversi.files = v;
    }
    fn start_convert(&mut self) {
        let s = &mut self.konversi;
        let r = Run { progress: Default::default(), done: Default::default(), count: s.files.len() };
        let (pr, done, files, dir) = (r.progress.clone(), r.done.clone(), s.files.clone(), s.dir.clone());
        let job = Job { format: s.format, limit: s.limit.map(|m| (m * 1e6) as u64), short: s.short };
        s.run = Some(r);
        let lib = self.lib.clone();
        std::thread::spawn(move || {
            crate::sistem::busy(true);
            for f in files {
                pr.done.store(0, Relaxed);
                let v = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let d = if crate::sistem::PONSEL { crate::sistem::video_dir() } else { dir.clone().or_else(|| f.parent().map(|p| p.to_path_buf())).unwrap_or_default() };
                    std::fs::create_dir_all(&d)?;
                    let old = std::fs::metadata(&f)?.len();
                    let out = convert(&f, &target(&f, &d, job.format), &job, &pr)?;
                    let new = std::fs::metadata(&out)?.len();
                    Ok((PathBuf::from(crate::sistem::publish(&out)?), old, new))
                }))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Terjadi galat di dalam program")));
                let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
                done.lock().unwrap().push(v.map_err(|e| format!("{name}: {e:#}")));
                lib.ping();
            }
            crate::sistem::busy(false);
        });
    }
    /// Benar selama file masih diolah.
    pub fn converting(&self) -> bool {
        self.konversi.running()
    }
}
