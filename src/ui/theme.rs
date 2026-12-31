//! Warna, huruf, dan ukuran untuk tema gelap dan terang.
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme, ThemePreference};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub video: Color32,
    pub audio: Color32,
    pub title: Color32,
    /// Lapisan penyesuaian di timeline.
    pub fx: Color32,
    /// Garis klip terpilih.
    pub chosen: Color32,
    pub danger: Color32,
    pub ok: Color32,
    pub stage: Color32,
}

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Satu pilihan tema warna antarmuka.
pub struct Tema {
    pub id: &'static str,
    pub label: &'static str,
    pub terang: bool,
    pub palet: Palette,
}

const fn palet(bg: u32, panel: u32, raised: u32, hover: u32, line: u32, text: u32, dim: u32, accent: u32, on_accent: u32, video: u32, audio: u32, title: u32, fx: u32, chosen: u32, stage: u32) -> Palette {
    Palette { bg: c(bg), panel: c(panel), raised: c(raised), hover: c(hover), line: c(line), text: c(text), dim: c(dim), accent: c(accent), on_accent: c(on_accent), video: c(video), audio: c(audio), title: c(title), fx: c(fx), chosen: c(chosen), danger: c(0xFF6B6B), ok: c(0x5CCB95), stage: c(stage) }
}

/// Pilihan tema CutKu; yang pertama bawaan.
pub const TEMA: &[Tema] = &[
    Tema { id: "oranye-merah", label: "Oranye Merah", terang: false, palet: palet(0x140B08, 0x211410, 0x332019, 0x452B20, 0x3D271C, 0xF5E9E2, 0xBFA79B, 0xFF6A2B, 0x2A1002, 0x7A3418, 0x2A4C8C, 0xB04A24, 0x69489C, 0xFFFFFF, 0x180D09) },
    Tema { id: "unggu-merah-muda", label: "Unggu Merah Muda", terang: false, palet: palet(0x150A1E, 0x221133, 0x321A4A, 0x43235F, 0x3B2454, 0xF6EAF7, 0xC3A8CC, 0xFF5FA2, 0x2E0A1C, 0x5B2A86, 0x2A4C8C, 0xA83A72, 0x7A3FA0, 0xFFFFFF, 0x1A0E26) },
    Tema { id: "biru-laut", label: "Biru Laut", terang: false, palet: palet(0x06131C, 0x0D2231, 0x16344A, 0x1F4562, 0x1C3A52, 0xE6F2F8, 0x9DBCCB, 0x22B8E6, 0x03222E, 0x14586E, 0x1D4E89, 0x2A7A9C, 0x3D5A9C, 0xFFFFFF, 0x081A26) },
    Tema { id: "hijau-zamrud", label: "Hijau Zamrud", terang: false, palet: palet(0x07150F, 0x0F261B, 0x183A2A, 0x214D38, 0x1D4230, 0xE8F5EC, 0xA3C4AF, 0x2ED573, 0x04240F, 0x1C6B4A, 0x2A5C8C, 0x8C7A2A, 0x3F7A5C, 0xFFFFFF, 0x0A1D14) },
    Tema { id: "hitam-emas", label: "Hitam Emas", terang: false, palet: palet(0x0A0906, 0x171510, 0x262219, 0x363021, 0x322B1C, 0xF5EEDC, 0xB8AB8A, 0xE6B93D, 0x2A1F02, 0x6B5518, 0x2A4C8C, 0x9C7A24, 0x69489C, 0xFFFFFF, 0x100E08) },
    Tema { id: "putih-terang", label: "Putih Terang", terang: true, palet: Palette { bg: c(0xE8E6E3), panel: c(0xFFFFFF), raised: c(0xF2EFEA), hover: c(0xE6E0D8), line: c(0xDAD4CC), text: c(0x211A14), dim: c(0x6B6055), accent: c(0xE85A17), on_accent: c(0xFFFFFF), video: c(0xF5C4A8), audio: c(0xA9C0EC), title: c(0xF0C4A3), fx: c(0xCFBBEE), chosen: c(0x8A3403), danger: c(0xC22F2F), ok: c(0x1C7D50), stage: c(0xF5F2EE) } },
];

static AKTIF: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Indeks tema dari id tersimpan; id lama "dark"/"light"/"system" dipetakan ke tema terdekat.
pub fn indeks(id: &str) -> usize {
    match id {
        "light" => TEMA.len() - 1,
        "dark" | "system" => 0,
        _ => TEMA.iter().position(|t| t.id == id).unwrap_or(0),
    }
}

pub fn pal(_ctx: &egui::Context) -> Palette {
    TEMA[AKTIF.load(std::sync::atomic::Ordering::Relaxed)].palet
}

pub fn apply(ctx: &egui::Context, name: &str) {
    let i = indeks(name);
    AKTIF.store(i, std::sync::atomic::Ordering::Relaxed);
    let t = &TEMA[i];
    #[cfg(target_os = "android")]
    crate::sistem::light_bars(t.terang);
    ctx.set_theme(if t.terang { ThemePreference::Light } else { ThemePreference::Dark });
    gaya(ctx, if t.terang { Theme::Light } else { Theme::Dark }, t.palet);
}

pub fn setup(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    for (name, font) in ["ui", "ui-bold"].into_iter().zip(crate::sistem::ui_fonts()) {
        if let Some((b, weight)) = font {
            let mut d = FontData::from_owned(b);
            if weight > 0.0 {
                d.tweak.coords.push(b"wght", weight);
            }
            f.font_data.insert(name.into(), Arc::new(d));
        }
    }
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    if f.font_data.contains_key("ui") {
        f.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
    }
    let mut bold = f.families[&FontFamily::Proportional].clone();
    if f.font_data.contains_key("ui-bold") {
        bold.insert(0, "ui-bold".into());
    }
    f.families.insert(FontFamily::Name("bold".into()), bold);
    ctx.set_fonts(f);

    gaya(ctx, Theme::Dark, TEMA[0].palet);
    gaya(ctx, Theme::Light, TEMA[TEMA.len() - 1].palet);
}

fn gaya(ctx: &egui::Context, theme: Theme, p: Palette) {
        ctx.style_mut_of(theme, |s| {
            s.text_styles = [
                (TextStyle::Small, FontId::proportional(11.5)),
                (TextStyle::Body, FontId::proportional(13.5)),
                (TextStyle::Button, FontId::proportional(13.5)),
                (TextStyle::Heading, FontId::new(18.0, FontFamily::Name("bold".into()))),
                (TextStyle::Monospace, FontId::monospace(12.5)),
            ]
            .into();
            s.spacing.item_spacing = egui::vec2(8.0, 7.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.interact_size.y = 26.0;
            s.spacing.slider_width = 130.0;
            s.spacing.combo_width = 90.0;
            let v = &mut s.visuals;
            v.panel_fill = p.panel;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.extreme_bg_color = p.bg;
            v.faint_bg_color = p.raised;
            v.override_text_color = Some(p.text);
            v.hyperlink_color = p.accent;
            v.selection.bg_fill = p.accent.gamma_multiply(if theme == Theme::Dark { 0.45 } else { 0.28 });
            v.selection.stroke = Stroke::new(1.0, p.accent);
            v.window_corner_radius = CornerRadius::same(12);
            let w = &mut v.widgets;
            for (x, fill) in [(&mut w.noninteractive, p.panel), (&mut w.inactive, p.raised), (&mut w.hovered, p.hover), (&mut w.active, p.hover), (&mut w.open, p.hover)] {
                x.bg_fill = fill;
                x.weak_bg_fill = fill;
                x.corner_radius = CornerRadius::same(6);
                x.bg_stroke = Stroke::NONE;
                x.fg_stroke = Stroke::new(1.0, p.text);
                x.expansion = 0.0;
            }
            w.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
            // Kotak centang dan rel slider: lebih kontras daripada tombol.
            w.inactive.bg_fill = if theme == Theme::Dark { c(0x4A4E56) } else { c(0xBFC5CD) };
            // Fokus papan ketik harus selalu terlihat.
            w.hovered.bg_stroke = Stroke::new(1.0, p.accent.gamma_multiply(0.6));
            w.active.bg_stroke = Stroke::new(1.5, p.accent);
        });
}

/// Dialog di tengah layar dengan jarak tepi yang lega.
pub fn modal(ctx: &egui::Context, id: &str) -> egui::Modal {
    egui::Modal::new(egui::Id::unique(id)).frame(egui::Frame::popup(&ctx.global_style()).inner_margin(20).corner_radius(12))
}

/// Lebar dialog, tidak pernah melebihi layar HP.
pub fn fit(ui: &mut egui::Ui, w: f32) {
    ui.set_width(w.min(ui.ctx().content_rect().width() - 56.0));
}

/// Tombol utama selebar panel.
pub fn wide(ui: &mut egui::Ui, on: bool, text: &str) -> bool {
    let c = pal(ui.ctx());
    let size = egui::vec2(ui.available_width(), 34.0);
    ui.add_enabled_ui(on, |ui| ui.add_sized(size, egui::Button::new(bold(text).color(c.on_accent)).fill(c.accent)).clicked()).inner
}

/// Panel bersudut bulat dengan celah tipis di sekelilingnya.
pub fn card(c: &Palette, inner: i8) -> egui::Frame {
    egui::Frame::new().fill(c.panel).corner_radius(8).outer_margin(2).inner_margin(inner)
}

/// Deretan tab teks dengan garis bawah pada yang aktif. Mengembalikan benar bila pilihan berubah.
pub fn tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, items: &[(T, &str)], cur: &mut T, size: f32) -> bool {
    let c = pal(ui.ctx());
    let old = *cur;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(size * 0.9, 2.0);
        for (v, l) in items {
            let on = *cur == *v;
            let f = FontId::new(size, FontFamily::Name("bold".into()));
            let g = ui.painter().layout_no_wrap((*l).into(), f, Color32::PLACEHOLDER);
            let (r, resp) = ui.allocate_exact_size(g.size() + egui::vec2(0.0, 12.0), egui::Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, *l));
            let hot = on || resp.hovered() || resp.has_focus();
            ui.painter().galley(egui::pos2(r.left(), r.top() + 4.0), g, if hot { c.text } else { c.dim });
            if on || resp.has_focus() {
                ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 2.0), r.max), 1, c.accent);
            }
            if resp.clicked() {
                *cur = *v;
            }
        }
    });
    old != *cur
}
/// Pilihan bersegmen di dalam satu kotak, untuk sub-halaman.
pub fn segments<T: PartialEq + Copy>(ui: &mut egui::Ui, items: &[(T, &str)], cur: &mut T) -> bool {
    let c = pal(ui.ctx());
    let old = *cur;
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 28.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 6, c.raised);
    let one = w / items.len() as f32;
    for (i, (v, l)) in items.iter().enumerate() {
        let b = egui::Rect::from_min_size(r.min + egui::vec2(one * i as f32, 0.0), egui::vec2(one, 28.0)).shrink(2.0);
        let resp = ui.interact(b, ui.scope_id().with(("segmen", *l)), egui::Sense::click());
        let on = *cur == *v;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, *l));
        if on || resp.hovered() {
            ui.painter().rect_filled(b, 5, if on { c.panel } else { c.hover });
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(b, 5, Stroke::new(1.5, c.accent), egui::StrokeKind::Inside);
        }
        ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, *l, FontId::proportional(12.0), if on { c.text } else { c.dim });
        if resp.clicked() {
            *cur = *v;
        }
    }
    old != *cur
}
/// Ukuran tombol ikon: lebih besar di layar sentuh.
pub fn finger(ui: &egui::Ui) -> egui::Vec2 {
    if ui.spacing().interact_size.y > 30.0 { egui::vec2(38.0, 36.0) } else { egui::vec2(28.0, 26.0) }
}
/// Tombol ikon tanpa bingkai.
pub fn icon_btn(ui: &mut egui::Ui, on: bool, icon: &str, name: &str, tip: &str) -> bool {
    let r = ui.add_enabled(on, egui::Button::new(egui::RichText::new(icon).size(17.0)).fill(Color32::TRANSPARENT).min_size(finger(ui)));
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, name));
    r.on_hover_text(if tip.is_empty() { name.to_string() } else { format!("{name} ({tip})") }).clicked()
}

pub fn bold(t: impl Into<String>) -> egui::RichText {
    egui::RichText::new(t).family(FontFamily::Name("bold".into()))
}

/// Di dalam area gulir: saat papan ketik HP muncul, kolom yang sedang diisi digulir ke tempat yang terlihat.
pub fn reveal(ui: &egui::Ui) {
    if !crate::sistem::PONSEL {
        return;
    }
    let ctx = ui.ctx();
    let id = egui::Id::unique("tinggi-layar");
    let (h, now) = (ctx.content_rect().height(), ctx.input(|i| i.time));
    let (old, at) = ctx.data(|d| d.get_temp::<(f32, f64)>(id)).unwrap_or((h, -9.0));
    let at = if old == h { at } else { now };
    ctx.data_mut(|d| d.insert_temp(id, (h, at)));
    if now - at < 0.6
        && let Some(r) = ctx.memory(|m| m.focused()).and_then(|f| ctx.read_response(f))
    {
        ui.scroll_to_rect(r.rect.expand(10.0), None);
        ctx.request_repaint();
    }
}
