//! Kartu bergambar untuk efek, filter, transisi, animasi, teks, dan stiker.
//! Gambarnya dibuat oleh compositor yang sama dengan pratinjau, jadi hasilnya persis seperti di video.
use super::{App, pohon};
use super::theme::pal;
use crate::commands::{ClipPatch, Command, TextPatch};
use crate::look::FILTERS;
use crate::model::*;
use eframe::egui::{self, Color32, FontId, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use egui_phosphor::fill as sh;
use std::sync::LazyLock;
use std::time::Duration;

pub struct TextPreset {
    pub name: &'static str,
    pub group: &'static str,
    pub(super) sample: &'static str,
    pub(super) y: f32,
    pub style: TextPatch,
    pub(super) anim: Option<(AnimKind, f32)>,
}
/// Contoh teks yang ditulis satu per satu di bawah.
struct Seed {
    name: &'static str,
    group: &'static str,
    sample: &'static str,
    y: f32,
    style: fn() -> TextPatch,
    anim: Option<(AnimKind, f32)>,
}
const fn t(name: &'static str, group: &'static str, sample: &'static str, y: f32, style: fn() -> TextPatch, anim: Option<(AnimKind, f32)>) -> Seed {
    Seed { name, group, sample, y, style, anim }
}
fn d() -> TextPatch {
    TextPatch::default()
}
fn neon(core: [u8; 3], glow: [u8; 3]) -> TextPatch {
    TextPatch { size: Some(0.13), color: Some(core), glow: Some(Some(glow)), shadow: Some(false), spacing: Some(0.04), ..d() }
}
/// Dasar gaya caption: semua hiasan dikembalikan dulu supaya gaya lama tidak tersisa.
fn sub() -> TextPatch {
    TextPatch {
        font: Some("Segoe UI".into()),
        size: Some(0.058),
        bold: Some(true),
        italic: Some(false),
        color: Some([255; 3]),
        outline: Some(0.0),
        outline_color: Some([0; 3]),
        shadow: Some(false),
        background: Some(false),
        spacing: Some(0.0),
        gradient: Some(None),
        glow: Some(None),
        highlight: Some(None),
        word: Some(WordFx::Color),
        upper: Some(false),
        bubble: Some(None),
        ..d()
    }
}
const SEEDS: [Seed; 70] = [
    t("Judul besar", "Dasar", "Judul", 0.0, || TextPatch { size: Some(0.14), ..d() }, None),
    t("Teks biasa", "Dasar", "Teks", 0.0, || TextPatch { size: Some(0.07), bold: Some(false), ..d() }, None),
    t("Keterangan bawah", "Dasar", "Nama · Keterangan", 0.34, || TextPatch { size: Some(0.05), background: Some(true), shadow: Some(false), ..d() }, None),
    t("Kutipan miring", "Dasar", "Sebuah kutipan", 0.0, || TextPatch { size: Some(0.07), font: Some("Georgia".into()), italic: Some(true), bold: Some(false), ..d() }, None),
    t("Garis tepi", "Judul", "Seru!", -0.2, || TextPatch { size: Some(0.12), outline: Some(0.1), color: Some([255, 226, 92]), ..d() }, None),
    t("Label terang", "Judul", "Baru", -0.36, || TextPatch { size: Some(0.055), color: Some([24, 24, 26]), background: Some(true), background_color: Some([255; 3]), background_opacity: Some(1.0), shadow: Some(false), ..d() }, None),
    t("Gradasi senja", "Judul", "SENJA", 0.0, || TextPatch { size: Some(0.15), color: Some([255, 214, 90]), gradient: Some(Some([255, 74, 130])), ..d() }, None),
    t("Emas", "Judul", "EMAS", 0.0, || TextPatch { size: Some(0.14), font: Some("Georgia".into()), color: Some([255, 240, 178]), gradient: Some(Some([190, 128, 34])), outline: Some(0.03), outline_color: Some([70, 42, 6]), ..d() }, None),
    t("Es", "Judul", "DINGIN", 0.0, || TextPatch { size: Some(0.13), color: Some([255; 3]), gradient: Some(Some([90, 190, 255])), outline: Some(0.04), outline_color: Some([18, 60, 120]), ..d() }, None),
    t("Lega", "Judul", "SINEMA", 0.0, || TextPatch { size: Some(0.08), bold: Some(false), spacing: Some(0.45), ..d() }, Some((AnimKind::Fade, 1.0))),
    t("Komik", "Judul", "BUM!", -0.1, || TextPatch { size: Some(0.16), font: Some("Impact".into()), color: Some([255, 232, 60]), outline: Some(0.12), outline_color: Some([200, 30, 30]), ..d() }, Some((AnimKind::Bounce, 0.6))),
    t("Neon biru", "Neon", "NEON", 0.0, || neon([225, 250, 255], [0, 140, 255]), None),
    t("Neon merah muda", "Neon", "MALAM", 0.0, || neon([255, 232, 246], [255, 40, 150]), None),
    t("Neon hijau", "Neon", "LEVEL", 0.0, || neon([236, 255, 232], [40, 230, 90]), None),
    t("Lampu berkedip", "Neon", "BUKA", 0.0, || neon([255, 244, 214], [255, 130, 0]), Some((AnimKind::Glitch, 0.8))),
    t("Mesin ketik", "Bergerak", "Mengetik...", 0.0, || TextPatch { size: Some(0.08), font: Some("Consolas".into()), bold: Some(false), background: Some(true), ..d() }, Some((AnimKind::Typewriter, 1.4))),
    t("Loncat masuk", "Bergerak", "Halo!", 0.0, || TextPatch { size: Some(0.14), color: Some([255, 120, 90]), outline: Some(0.08), outline_color: Some([255; 3]), ..d() }, Some((AnimKind::Bounce, 0.7))),
    t("Tersingkap", "Bergerak", "Bab Satu", 0.0, || TextPatch { size: Some(0.11), ..d() }, Some((AnimKind::Wipe, 0.9))),
    t("Subtitle bersih", "Subtitle", "Halo semuanya", 0.36, || TextPatch { outline: Some(0.07), ..sub() }, None),
    t("Subtitle kotak", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.055), background: Some(true), background_color: Some([0; 3]), background_opacity: Some(0.72), ..sub() }, None),
    t("Subtitle kuning", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), color: Some([255, 226, 60]), outline: Some(0.09), shadow: Some(true), ..sub() }, None),
    t("Subtitle sorot kata", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), outline: Some(0.09), highlight: Some(Some([64, 224, 208])), ..sub() }, None),
    t("Subtitle tebal", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.07), outline: Some(0.12), ..sub() }, None),
    t("Subtitle tipis", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.052), bold: Some(false), shadow: Some(true), ..sub() }, None),
    t("Subtitle miring", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.056), italic: Some(true), bold: Some(false), shadow: Some(true), font: Some("Georgia".into()), ..sub() }, None),
    t("Pita putih", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.055), color: Some([20, 20, 24]), background: Some(true), background_color: Some([255, 255, 255]), background_opacity: Some(1.0), ..sub() }, None),
    t("Pita kuning", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.055), color: Some([24, 22, 10]), background: Some(true), background_color: Some([255, 220, 50]), background_opacity: Some(1.0), ..sub() }, None),
    t("Pita merah", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.055), background: Some(true), background_color: Some([220, 38, 50]), background_opacity: Some(1.0), ..sub() }, None),
    t("Pita biru", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.055), background: Some(true), background_color: Some([32, 96, 230]), background_opacity: Some(1.0), ..sub() }, None),
    t("Kaca gelap", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.052), bold: Some(false), background: Some(true), background_color: Some([20, 22, 30]), background_opacity: Some(0.45), ..sub() }, None),
    t("Huruf besar", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.06), upper: Some(true), outline: Some(0.1), ..sub() }, None),
    t("Dokumenter", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.05), bold: Some(false), spacing: Some(0.05), shadow: Some(true), ..sub() }, None),
    t("Berita", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.052), background: Some(true), background_color: Some([14, 36, 84]), background_opacity: Some(0.92), color: Some([255, 255, 255]), ..sub() }, None),
    t("Mesin ketik lama", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.05), font: Some("Consolas".into()), bold: Some(false), background: Some(true), background_color: Some([0, 0, 0]), background_opacity: Some(0.6), ..sub() }, Some((AnimKind::Typewriter, 0.5))),
    t("Hijau layar", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.055), font: Some("Consolas".into()), color: Some([90, 255, 130]), glow: Some(Some([0, 200, 80])), ..sub() }, None),
    t("Neon biru muda", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.06), color: Some([230, 252, 255]), glow: Some(Some([0, 170, 255])), ..sub() }, None),
    t("Neon ungu", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.06), color: Some([252, 236, 255]), glow: Some(Some([180, 60, 255])), ..sub() }, None),
    t("Gradasi api", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.066), color: Some([255, 226, 90]), gradient: Some(Some([255, 70, 30])), outline: Some(0.07), ..sub() }, None),
    t("Gradasi laut", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.066), color: Some([190, 255, 246]), gradient: Some(Some([40, 120, 255])), outline: Some(0.07), ..sub() }, None),
    t("Gradasi permen", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.066), color: Some([255, 220, 240]), gradient: Some(Some([255, 70, 170])), outline: Some(0.07), outline_color: Some([90, 10, 60]), ..sub() }, None),
    t("Tepi putih", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.064), color: Some([30, 30, 36]), outline: Some(0.11), outline_color: Some([255, 255, 255]), ..sub() }, None),
    t("Tepi merah muda", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.064), outline: Some(0.11), outline_color: Some([240, 60, 140]), ..sub() }, None),
    t("Komik lucu", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.07), font: Some("Comic Sans MS".into()), color: Some([255, 236, 80]), outline: Some(0.11), ..sub() }, Some((AnimKind::Bounce, 0.35))),
    t("Poster", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.08), font: Some("Impact".into()), bold: Some(false), upper: Some(true), outline: Some(0.05), ..sub() }, None),
    t("Naik halus", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.058), outline: Some(0.07), ..sub() }, Some((AnimKind::SlideUp, 0.25))),
    t("Muncul memantul", "Subtitle", "Halo semuanya", 0.36, || TextPatch { size: Some(0.064), outline: Some(0.09), ..sub() }, Some((AnimKind::Bounce, 0.4))),
    t("Kotak kata toska", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Box), highlight: Some(Some([0, 170, 180])), outline: Some(0.05), ..sub() }, None),
    t("Kotak kata merah", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Box), highlight: Some(Some([230, 40, 60])), upper: Some(true), ..sub() }, None),
    t("Kotak kata ungu", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Box), highlight: Some(Some([124, 70, 240])), ..sub() }, None),
    t("Kotak kata hijau", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Box), highlight: Some(Some([30, 160, 80])), upper: Some(true), font: Some("Arial Black".into()), ..sub() }, None),
    t("Membesar kuning", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Pop), highlight: Some(Some([255, 226, 60])), outline: Some(0.1), ..sub() }, None),
    t("Membesar hijau", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.066), word: Some(WordFx::Pop), highlight: Some(Some([80, 255, 120])), outline: Some(0.12), upper: Some(true), font: Some("Impact".into()), bold: Some(false), ..sub() }, None),
    t("Membesar jingga", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Pop), highlight: Some(Some([255, 140, 40])), outline: Some(0.09), ..sub() }, None),
    t("Garis bawah kuning", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.06), word: Some(WordFx::Underline), highlight: Some(Some([255, 214, 50])), shadow: Some(true), ..sub() }, None),
    t("Garis bawah merah", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.06), word: Some(WordFx::Underline), highlight: Some(Some([255, 70, 80])), shadow: Some(true), ..sub() }, None),
    t("Karaoke biru", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.064), word: Some(WordFx::Karaoke), highlight: Some(Some([70, 170, 255])), outline: Some(0.1), ..sub() }, None),
    t("Karaoke merah muda", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.064), word: Some(WordFx::Karaoke), highlight: Some(Some([255, 90, 170])), outline: Some(0.1), outline_color: Some([60, 0, 40]), ..sub() }, None),
    t("Karaoke emas", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.064), word: Some(WordFx::Karaoke), highlight: Some(Some([255, 200, 60])), outline: Some(0.08), font: Some("Georgia".into()), ..sub() }, None),
    t("Muncul per kata", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Reveal), highlight: Some(Some([255, 255, 255])), outline: Some(0.08), ..sub() }, None),
    t("Muncul berwarna", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Reveal), highlight: Some(Some([64, 224, 208])), outline: Some(0.08), ..sub() }, None),
    t("Satu kata besar", "Kata", "Halo semuanya", 0.3, || TextPatch { size: Some(0.12), word: Some(WordFx::Single), highlight: Some(Some([255, 255, 255])), outline: Some(0.1), upper: Some(true), ..sub() }, None),
    t("Satu kata kuning", "Kata", "Halo semuanya", 0.3, || TextPatch { size: Some(0.12), word: Some(WordFx::Single), highlight: Some(Some([255, 226, 60])), outline: Some(0.12), upper: Some(true), font: Some("Impact".into()), bold: Some(false), ..sub() }, None),
    t("Satu kata neon", "Kata", "Halo semuanya", 0.3, || TextPatch { size: Some(0.11), word: Some(WordFx::Single), highlight: Some(Some([232, 252, 255])), glow: Some(Some([0, 160, 255])), ..sub() }, None),
    t("Menyala biru", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Glow), highlight: Some(Some([90, 210, 255])), ..sub() }, None),
    t("Menyala jingga", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Glow), highlight: Some(Some([255, 170, 60])), ..sub() }, None),
    t("Menyala merah muda", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Glow), highlight: Some(Some([255, 120, 200])), ..sub() }, None),
    t("Fokus putih", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Dim), highlight: Some(Some([255, 255, 255])), shadow: Some(true), ..sub() }, None),
    t("Fokus kuning", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Dim), highlight: Some(Some([255, 226, 60])), shadow: Some(true), ..sub() }, None),
    t("Sorot merah", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Color), highlight: Some(Some([255, 80, 80])), outline: Some(0.09), ..sub() }, None),
    t("Sorot hijau", "Kata", "Halo semuanya", 0.36, || TextPatch { size: Some(0.062), word: Some(WordFx::Color), highlight: Some(Some([90, 255, 120])), outline: Some(0.09), upper: Some(true), ..sub() }, None),
];
pub static TEXTS: LazyLock<Vec<TextPreset>> = LazyLock::new(|| {
    let mut v: Vec<TextPreset> = SEEDS.iter().map(|s| TextPreset { name: s.name, group: s.group, sample: s.sample, y: s.y, style: (s.style)(), anim: s.anim }).collect();
    v.extend(super::gaya::more());
    v
});
pub const TEXT_GROUPS: [&str; 9] = ["Dasar", "Judul", "Neon", "Bergerak", "Sepertiga bawah", "Kinetik", "Balon", "Sosial", "Momen"];

pub struct Sticker {
    pub name: &'static str,
    pub group: &'static str,
    glyph: &'static str,
    /// `None` = emoji berwarna dari sistem.
    color: Option<[u8; 3]>,
}
const fn s(group: &'static str, name: &'static str, glyph: &'static str, color: [u8; 3]) -> Sticker {
    Sticker { name, group, glyph, color: Some(color) }
}
const fn e(group: &'static str, name: &'static str, glyph: &'static str) -> Sticker {
    Sticker { name, group, glyph, color: None }
}
const RED: [u8; 3] = [255, 72, 92];
const YELLOW: [u8; 3] = [255, 209, 64];
const TEAL: [u8; 3] = [58, 214, 224];
const WHITE: [u8; 3] = [255; 3];
const GREEN: [u8; 3] = [74, 214, 120];
const BLUE: [u8; 3] = [88, 150, 255];
pub const STICKERS: [Sticker; 72] = [
    e("Wajah", "Tertawa", "😂"),
    e("Wajah", "Senyum", "😊"),
    e("Wajah", "Mata cinta", "😍"),
    e("Wajah", "Keren", "😎"),
    e("Wajah", "Kaget", "😱"),
    e("Wajah", "Menangis", "😭"),
    e("Wajah", "Marah", "😡"),
    e("Wajah", "Berpikir", "🤔"),
    e("Wajah", "Pesta", "🥳"),
    e("Wajah", "Mengantuk", "😴"),
    e("Wajah", "Malu", "😳"),
    e("Wajah", "Tengkorak", "💀"),
    e("Tangan", "Jempol", "👍"),
    e("Tangan", "Tepuk tangan", "👏"),
    e("Tangan", "Berdoa", "🙏"),
    e("Tangan", "Kuat", "💪"),
    e("Tangan", "Lambai", "👋"),
    e("Tangan", "Tunjuk kanan", "👉"),
    e("Tangan", "Tunjuk bawah", "👇"),
    e("Tangan", "Oke", "👌"),
    e("Tangan", "Semoga", "🤞"),
    e("Tangan", "Jabat tangan", "🤝"),
    e("Benda", "Api", "🔥"),
    e("Benda", "Kilau", "✨"),
    e("Benda", "Seratus", "💯"),
    e("Benda", "Hadiah", "🎁"),
    e("Benda", "Balon", "🎈"),
    e("Benda", "Konfeti", "🎉"),
    e("Benda", "Piala", "🏆"),
    e("Benda", "Roket", "🚀"),
    e("Benda", "Kamera foto", "📷"),
    e("Benda", "Uang", "💰"),
    e("Benda", "Kopi", "☕"),
    e("Benda", "Kue", "🎂"),
    e("Alam", "Matahari", "🌞"),
    e("Alam", "Pelangi", "🌈"),
    e("Alam", "Pantai", "🌴"),
    e("Alam", "Bunga", "🌸"),
    e("Alam", "Kucing", "🐱"),
    e("Alam", "Anjing", "🐶"),
    e("Alam", "Kupu-kupu", "🦋"),
    e("Alam", "Bumi", "🌍"),
    s("Bentuk", "Hati", sh::HEART, RED),
    s("Bentuk", "Bintang", sh::STAR, YELLOW),
    s("Bentuk", "Lingkaran", sh::CIRCLE, WHITE),
    s("Bentuk", "Kotak", sh::SQUARE, WHITE),
    s("Bentuk", "Segitiga", sh::TRIANGLE, TEAL),
    s("Bentuk", "Segi enam", sh::HEXAGON, BLUE),
    s("Bentuk", "Ketupat", sh::DIAMOND, TEAL),
    s("Bentuk", "Awan", sh::CLOUD, WHITE),
    s("Bentuk", "Kilat", sh::LIGHTNING, YELLOW),
    s("Bentuk", "Mahkota", sh::CROWN, YELLOW),
    s("Panah", "Panah kanan", sh::ARROW_FAT_RIGHT, RED),
    s("Panah", "Panah kiri", sh::ARROW_FAT_LEFT, RED),
    s("Panah", "Panah atas", sh::ARROW_FAT_UP, YELLOW),
    s("Panah", "Panah bawah", sh::ARROW_FAT_DOWN, YELLOW),
    s("Panah", "Lingkar kanan", sh::ARROW_CIRCLE_RIGHT, TEAL),
    s("Panah", "Lingkar bawah", sh::ARROW_CIRCLE_DOWN, TEAL),
    s("Panah", "Belok turun", sh::ARROW_BEND_DOWN_RIGHT, WHITE),
    s("Panah", "Klik di sini", sh::CURSOR_CLICK, WHITE),
    s("Tanda", "Centang", sh::CHECK_CIRCLE, GREEN),
    s("Tanda", "Silang", sh::X_CIRCLE, RED),
    s("Tanda", "Awas", sh::WARNING, YELLOW),
    s("Tanda", "Tanya", sh::QUESTION, BLUE),
    s("Tanda", "Lonceng", sh::BELL, YELLOW),
    s("Tanda", "Balon obrolan", sh::CHAT_CIRCLE_DOTS, WHITE),
    s("Tanda", "Suka", sh::THUMBS_UP, BLUE),
    s("Tanda", "Lokasi", sh::MAP_PIN, RED),
    s("Tanda", "Putar", sh::PLAY_CIRCLE, WHITE),
    s("Tanda", "Pengeras", sh::MEGAPHONE, RED),
    s("Tanda", "Keranjang", sh::SHOPPING_CART, TEAL),
    s("Tanda", "Diskon", sh::PERCENT, RED),
];
pub const STICKER_GROUPS: [&str; 7] = ["Wajah", "Tangan", "Benda", "Alam", "Bentuk", "Panah", "Tanda"];
const EMOJI: &str = "Segoe UI Emoji";
const SHAPES: &str = "Phosphor-Fill";

/// Stiker disimpan sebagai teks satu tanda dengan huruf khusus.
pub(crate) fn is_sticker(s: &TextStyle) -> bool {
    s.font == EMOJI || s.font == SHAPES
}
/// Nama klip untuk ditampilkan.
pub(crate) fn clip_name(p: &Project, c: &Clip) -> String {
    match &c.content {
        Content::Text(s) if is_sticker(s) => STICKERS.iter().find(|x| x.glyph == s.text).map_or("Stiker".into(), |x| format!("Stiker {}", x.name)),
        Content::Text(s) => s.text.replace('\n', " "),
        Content::Adjust => match (&c.filter, c.fx.first()) {
            (Some(f), _) => format!("Filter {}", crate::look::recipe(&f.name).map_or("", |r| r.label)),
            (_, Some(f)) => format!("Efek {}", f.kind.label()),
            _ => "Penyesuaian".into(),
        },
        Content::Media(m) => p.media(*m).map_or("Media hilang".into(), |m| m.name.clone()),
        Content::Group(t) => format!("Gabungan {} klip", t.iter().map(|t| t.clips.len()).sum::<usize>()),
    }
}

/// Satu kartu yang bisa diklik atau ditarik ke timeline.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Card {
    Fx(FxKind),
    Filter(usize),
    Transition(TransitionKind),
    Text(usize),
    /// Gaya untuk semua subtitle sekaligus.
    Subtitle(usize),
    Sticker(usize),
    /// 0 = masuk, 1 = keluar, 2 = berulang; benar = untuk teks.
    Anim(AnimKind, u8, bool),
}

/// Pohon siang dan pohon senja (lihat `pohon.rs`).
pub(crate) const A: u64 = 901;
pub(crate) const B: u64 = 902;
/// Nomor klip contoh, jauh dari nomor klip proyek supaya tidak berebut tekstur.
const K: u64 = 1 << 40;
fn media(id: u64) -> Media {
    Media { id, path: String::new(), name: String::new(), kind: MediaKind::Image, duration: 5 * TPS, width: pohon::W, height: pohon::H, fps: 0.0, has_audio: false, hdr: false, size: 0, mtime: 0, credit: String::new() }
}
fn styled(patch: &TextPatch, text: &str) -> TextStyle {
    let mut s = TextStyle { text: text.into(), ..Default::default() };
    patch.apply(&mut s);
    s
}

impl Card {
    pub fn label(self) -> &'static str {
        match self {
            Card::Fx(k) => k.label(),
            Card::Filter(i) => FILTERS[i].label,
            Card::Transition(k) => k.label(),
            Card::Text(i) | Card::Subtitle(i) => TEXTS[i].name,
            Card::Sticker(i) => STICKERS[i].name,
            Card::Anim(k, ..) => k.label(),
        }
    }
    /// Proyek mini, waktu diamnya, dan rentang yang diputar berulang.
    fn scene(self) -> (Project, Ticks, (Ticks, Ticks)) {
        let mut p = Project::new("kartu", "kartu");
        p.background = [36, 38, 43];
        let two = 2 * TPS;
        let mut c = Clip::new(K, Content::Media(A), 0, 0, two);
        let mut rest = TPS;
        let mut span = (0, two);
        match self {
            Card::Fx(kind) => {
                c.fx = vec![Fx { kind, amount: 0.7, speed: 1.0 }];
                if kind != FxKind::Opening {
                    // Lebih panjang supaya efek yang pelan sempat terlihat.
                    c = Clip { fx: c.fx, ..Clip::new(K, Content::Media(A), 0, 0, 2 * two) };
                    span.1 = 2 * two;
                }
                // Saat efek yang berdenyut sedang terlihat jelas.
                rest = match kind {
                    FxKind::Shake | FxKind::ZoomPulse => TPS * 23 / 20,
                    FxKind::Strobe | FxKind::Flash => TPS * 105 / 100,
                    FxKind::PushIn | FxKind::SlowSpin => TPS * 38 / 10,
                    FxKind::Storm => TPS * 19 / 10,
                    FxKind::Opening => TPS / 3,
                    FxKind::Fireworks => TPS * 4 / 10,
                    _ => TPS,
                };
            }
            Card::Filter(i) => {
                // Gambar asli lewat sebentar supaya bedanya terlihat: filter, asli, filter lagi.
                c.filter = Some(Filter { name: FILTERS[i].id.into(), amount: 1.0 });
                let t = p.tracks.iter_mut().find(|t| t.kind == TrackKind::Video).unwrap();
                c.src_out = 5 * TPS;
                for (n, start, len, filter) in [(1, 5 * TPS, two, None), (2, 7 * TPS, 5 * TPS, c.filter.clone())] {
                    let usap = Some(Transition { kind: TransitionKind::WipeLeft, duration: TPS * 7 / 10 });
                    t.clips.push(Clip { filter, transition: usap, ..Clip::new(K + n, Content::Media(A), start, 0, len) });
                }
                span = (two, 9 * TPS);
            }
            Card::Transition(kind) => {
                p.media.push(media(B));
                // Siang, senja, lalu siang lagi supaya putarannya menyambung.
                let len = TPS * 18 / 10;
                c.src_out = len;
                let t = p.tracks.iter_mut().find(|t| t.kind == TrackKind::Video).unwrap();
                for (n, m) in [(1, B), (2, A)] {
                    t.clips.push(Clip { transition: Some(Transition { kind, duration: TPS }), ..Clip::new(K + n as u64, Content::Media(m), len * n, 0, len) });
                }
                rest = len - TPS / if kind == TransitionKind::Cube || kind == TransitionKind::CubeUp || kind == TransitionKind::Drop { 6 } else { 12 };
                span = (len / 2, len * 5 / 2);
            }
            Card::Text(i) | Card::Subtitle(i) => {
                let x = &TEXTS[i];
                let mut s = styled(&x.style, x.sample);
                // Teks tiap kartu berbeda, jadi teksturnya sendiri-sendiri.
                c.id = K + 100 + i as u64;
                // Diperbesar supaya terbaca di kartu kecil.
                s.size = if self == Card::Subtitle(i) || s.size < 0.09 { s.size * 2.2 } else { s.size * 1.7 };
                c.content = Content::Text(s);
                c.anim_in = x.anim.map(|(kind, duration)| Anim { kind, duration });
                rest = TPS * 3 / 2;
            }
            Card::Sticker(i) => {
                c.id = K + 5000 + i as u64;
                c.content = Content::Text(sticker(&STICKERS[i], 0.62));
            }
            Card::Anim(kind, slot, text) => {
                if text {
                    c.content = Content::Text(TextStyle { text: "Teks".into(), size: 0.36, ..Default::default() });
                } else {
                    c.transform.scale = 0.72;
                }
                let a = Some(Anim { kind, duration: 1.0 });
                match slot {
                    0 => (c.anim_in, rest, span) = (a, TPS * 45 / 100, (0, two)),
                    1 => (c.anim_out, rest, span) = (a, two - TPS * 45 / 100, (0, two)),
                    _ => (c.anim_loop, rest) = (a, TPS * 22 / 100),
                }
            }
        }
        let kind = if c.text().is_some() { TrackKind::Text } else { TrackKind::Video };
        if kind == TrackKind::Text {
            p.add_track(TrackKind::Text);
        }
        p.media.push(media(A));
        p.tracks.iter_mut().find(|t| t.kind == kind).unwrap().clips.insert(0, c);
        (p, rest, span)
    }
    /// Benar bila gambarnya memang bergerak.
    fn moves(self) -> bool {
        match self {
            Card::Sticker(_) => false,
            Card::Text(i) | Card::Subtitle(i) => TEXTS[i].anim.is_some() || TEXTS[i].style.highlight.flatten().is_some(),
            _ => true,
        }
    }
    /// Geseran waktu (detik) supaya kartu yang berdampingan tidak bergerak serempak.
    fn phase(self) -> f64 {
        match self {
            Card::Fx(k) => k as usize as f64 * 0.37,
            Card::Filter(i) => i as f64 * -0.45,
            Card::Transition(k) => k as usize as f64 * 0.31,
            Card::Text(i) | Card::Subtitle(i) => i as f64 * 0.23,
            Card::Anim(k, ..) => k as usize as f64 * 0.17,
            Card::Sticker(_) => 0.0,
        }
    }
    fn key(self) -> String {
        match self {
            Card::Fx(k) => format!("fx{k:?}"),
            Card::Filter(i) => format!("filter{i}"),
            Card::Transition(k) => format!("tr{k:?}"),
            Card::Text(i) => format!("teks{i}"),
            Card::Subtitle(i) => format!("sub{i}"),
            Card::Sticker(i) => format!("st{i}"),
            Card::Anim(k, s, t) => format!("an{k:?}{s}{t}"),
        }
    }
}
fn sticker(x: &Sticker, size: f32) -> TextStyle {
    TextStyle { text: x.glyph.into(), font: if x.color.is_some() { SHAPES } else { EMOJI }.into(), size, bold: false, shadow: false, color: x.color.unwrap_or(WHITE), ..Default::default() }
}

impl App {
    /// Kisi kartu. Mengembalikan kartu yang diklik.
    pub(crate) fn card_grid(&mut self, ui: &mut egui::Ui, cards: &[Card], on: impl Fn(Card) -> bool) -> Option<Card> {
        let mut out = None;
        let gap = 8.0;
        let min = if matches!(cards.first(), Some(Card::Sticker(_))) { 62.0 } else { 88.0 };
        let n = ((ui.available_width() + gap) / (min + gap)).floor().max(2.0);
        let w = ((ui.available_width() - gap * (n - 1.0)) / n).floor();
        ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true), |ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 8.0);
            for &k in cards {
                if self.card(ui, k, w, on(k)) {
                    out = Some(k);
                }
            }
        });
        out
    }
    fn card(&mut self, ui: &mut egui::Ui, k: Card, w: f32, on: bool) -> bool {
        let c = pal(ui.ctx());
        let square = matches!(k, Card::Sticker(_));
        let ih = if square { w } else { (w * 0.6).round() };
        let (r, resp) = ui.allocate_exact_size(vec2(w, ih + 19.0), if self.small || matches!(k, Card::Anim(..) | Card::Subtitle(_)) { Sense::click() } else { Sense::click_and_drag() });
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, k.label()));
        if !ui.is_rect_visible(r) {
            return false;
        }
        let img = Rect::from_min_size(r.min, vec2(w, ih));
        let hot = resp.hovered() || resp.has_focus();
        let paint = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        paint.rect_filled(img, 6, Color32::from_rgb(36, 38, 43));
        if let Some(t) = self.card_picture(ui, k, resp.hovered()) {
            // Potong 16:9 ke bentuk kartu.
            let a = img.width() / img.height() / (16.0 / 9.0);
            let uv = if a < 1.0 { Rect::from_min_max(pos2(0.5 - a / 2.0, 0.0), pos2(0.5 + a / 2.0, 1.0)) } else { Rect::from_min_max(pos2(0.0, 0.5 - 0.5 / a), pos2(1.0, 0.5 + 0.5 / a)) };
            paint.add(egui::epaint::RectShape::filled(img, 6, Color32::WHITE).with_texture(t, uv));
        }
        if on || hot {
            paint.rect_stroke(img, 6, Stroke::new(if on { 2.0 } else { 1.5 }, if on { c.accent } else { c.accent.gamma_multiply(0.7) }), StrokeKind::Inside);
        }
        let mut g = paint.layout_no_wrap(k.label().into(), FontId::proportional(11.0), if on || hot { c.text } else { c.dim });
        if g.size().x > w {
            g = paint.layout_job(egui::text::LayoutJob { wrap: egui::text::TextWrapping::truncate_at_width(w), ..egui::text::LayoutJob::single_section(k.label().into(), egui::TextFormat::simple(FontId::proportional(11.0), c.dim)) });
        }
        paint.galley(pos2(r.center().x - g.size().x / 2.0, img.bottom() + 3.0), g, c.text);
        if !self.small {
            resp.dnd_set_drag_payload(k);
        }
        resp.clicked()
    }
    /// Kartu berhenti bergerak selama komputer atau HP dibutuhkan untuk hal lain.
    fn cards_run(&self, ui: &egui::Ui) -> bool {
        self.settings.moving_cards && (crate::sistem::PONSEL || ui.input(|i| i.focused)) && !self.player.playing() && !self.export.running() && self.recorder.is_none()
    }
    fn card_picture(&mut self, ui: &egui::Ui, k: Card, hot: bool) -> Option<egui::TextureId> {
        let run = k.moves() && (hot || self.cards_run(ui));
        // Yang sedang dijeda tetap pada gambar terakhirnya.
        let hold = k.moves() && self.settings.moving_cards;
        let tick = if self.small { 0.1 } else { 0.05 };
        let pv = self.preview.as_mut()?;
        let key = k.key();
        let ctx = ui.ctx();
        let Some(trees) = pohon::trees() else {
            ctx.request_repaint_after(Duration::from_millis(60));
            return None;
        };
        let now = ui.input(|i| i.time);
        let next = pv.turn(now, ctx.cumulative_pass_nr(), tick);
        if run {
            ctx.request_repaint_after(Duration::from_secs_f64(next));
        }
        let old = pv.picture(&key);
        if let Some((id, shown)) = old
            && if run { shown.beat == pv.beat.n } else { !shown.pending && (hold || shown.still) }
        {
            return Some(id);
        }
        // Jatah waktu per gambar layar; sisanya dilanjutkan pada gambar berikutnya.
        if pv.beat.spent > 0.006 && !hot {
            pv.beat.left = true;
            ctx.request_repaint();
            return old.map(|o| o.0);
        }
        let (p, rest, (a, b)) = k.scene();
        let (at, wind) = if run { (a + (((pv.beat.at + k.phase()) * TPS as f64) as i64).rem_euclid(b - a), pv.beat.at) } else { (rest, 1.0) };
        let id = pv.card(&key, &p, at, trees.at(wind), !run);
        if pv.preparing() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        Some(id)
    }

    /// Klip gambar atau teks yang sedang dipilih.
    pub(crate) fn visual_selection(&self) -> Option<u64> {
        self.selection.first().copied().filter(|id| self.p.find(*id).is_some_and(|(t, _)| t.kind != TrackKind::Audio))
    }
    /// Pasang kartu ke klip, atau buat klip/lapisan baru pada waktu `at`.
    pub(crate) fn apply_card(&mut self, k: Card, clip: Option<u64>, at: Ticks) {
        let start = secs(at.max(0));
        let made = match k {
            Card::Fx(kind) => {
                let fx = Fx { kind, amount: 0.6, speed: 1.0 };
                let person = clip.and_then(|c| self.p.clip(c)?.media_id()).and_then(|m| self.p.media(m)).is_some_and(|m| m.kind != MediaKind::Audio);
                if kind.body() && !person {
                    self.fail("Efek tubuh butuh klip video atau foto yang ada orangnya. Pilih klipnya dulu.");
                    return;
                }
                match clip.and_then(|c| self.p.clip(c)).cloned() {
                    Some(c) => {
                        let mut v = c.fx.clone();
                        if v.iter().any(|f| f.kind == kind) {
                            v.retain(|f| f.kind != kind);
                        } else if v.len() >= MAX_FX {
                            self.fail(format!("Paling banyak {MAX_FX} efek per klip. Hapus salah satu dulu."));
                            return;
                        } else {
                            v.push(fx);
                        }
                        self.run(Command::SetClip { clip: c.id, set: ClipPatch { fx: Some(v), ..Default::default() } });
                        self.side = super::Side::Effects;
                        None
                    }
                    None => self.run(Command::AddAdjustment { start, duration: 3.0, set: Box::new(ClipPatch { fx: Some(vec![fx]), ..Default::default() }) }),
                }
            }
            Card::Filter(i) => {
                let f = Filter { name: FILTERS[i].id.into(), amount: 0.8 };
                match clip.and_then(|c| self.p.clip(c)).cloned() {
                    Some(c) => {
                        let same = c.filter.as_ref().is_some_and(|x| x.name == f.name);
                        self.run(Command::SetClip { clip: c.id, set: ClipPatch { filter: Some((!same).then_some(f)), ..Default::default() } });
                        None
                    }
                    None => self.run(Command::AddAdjustment { start, duration: 3.0, set: Box::new(ClipPatch { filter: Some(Some(f)), ..Default::default() }) }),
                }
            }
            Card::Transition(kind) => {
                let Some(c) = clip.and_then(|c| self.p.clip(c)).cloned() else {
                    self.fail("Pilih klip kedua dari sambungan dulu, lalu klik transisinya.");
                    return;
                };
                let duration = c.transition.map_or(0.6, |t| secs(t.duration));
                self.run(Command::SetTransition { clip: c.id, kind: Some(kind), duration: Some(duration) });
                self.seek(c.start);
                None
            }
            Card::Text(i) => {
                let x = &TEXTS[i];
                // Teks dan animasinya jadi satu langkah undo.
                let key = Some(format!("teks-baru-{}", self.editor.lock().unwrap().revision));
                let v = self.run_merged(Command::AddText { text: x.sample.into(), start, duration: 3.0, track: None, style: x.style.clone(), x: 0.0, y: x.y }, key.clone());
                if let (Some((kind, duration)), Some(clip)) = (x.anim, v.as_ref().and_then(|v| v["clip"].as_u64())) {
                    self.run_merged(Command::SetClip { clip, set: ClipPatch { anim_in: Some(Some(Anim { kind, duration })), ..Default::default() } }, key);
                }
                self.seal();
                v
            }
            Card::Sticker(i) => {
                let x = &STICKERS[i];
                let s = sticker(x, 0.3);
                self.run(Command::AddText { text: x.glyph.into(), start, duration: 3.0, track: None, style: TextPatch::style_of(&s), x: 0.0, y: 0.0 })
            }
            Card::Subtitle(i) => {
                let set = TEXTS[i].style.clone();
                let move_in = TEXTS[i].anim.map(|(kind, duration)| Anim { kind, duration });
                let subs = self.p.clips().filter(|c| c.text().is_some_and(|t| t.subtitle));
                let commands: Vec<Command> = subs.flat_map(|c| [Command::SetText { clip: c.id, set: set.clone() }, Command::SetClip { clip: c.id, set: ClipPatch { anim_in: Some(move_in), ..Default::default() } }]).collect();
                if commands.is_empty() {
                    self.fail("Belum ada subtitle. Buat dulu di bagian Otomatis.");
                    return;
                }
                self.run(Command::Batch { label: "Gaya subtitle".into(), commands, atomic: true });
                None
            }
            Card::Anim(kind, slot, _) => {
                let Some(c) = clip.and_then(|c| self.p.clip(c)).cloned() else { return };
                let old = [c.anim_in, c.anim_out, c.anim_loop][slot as usize];
                let a = Some(Some(Anim { kind, duration: old.map_or(if slot == 2 { 1.0 } else { 0.5 }, |a| a.duration) }));
                let mut set = ClipPatch::default();
                *[&mut set.anim_in, &mut set.anim_out, &mut set.anim_loop][slot as usize] = a;
                self.run(Command::SetClip { clip: c.id, set });
                None
            }
        };
        if let Some(id) = made.and_then(|v| v["clip"].as_u64()) {
            self.selection = vec![id];
        }
    }
}
