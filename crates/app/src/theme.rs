//! Tampilan BFTX Musik: warna, huruf, gaya dasar egui, dan ikon jendela.
//!
//! Warnanya gelap dengan satu warna aksen, pink, tanpa gradasi. Hurufnya Plus
//! Jakarta Sans, sama dengan aplikasi BFTX lain.

use std::sync::Arc;

use eframe::egui::style::ScrollStyle;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals, vec2,
};

/// Warna aksen: tombol utama, lagu yang sedang diputar, batang posisi, tanda
/// hati, dan cahaya di bawah tombol.
pub const PINK: Color32 = Color32::from_rgb(0xEC, 0x48, 0x99);
pub const WHITE: Color32 = Color32::WHITE;

/// Latar jendela: bilah atas, sisi kiri, dan bilah pemutar.
pub const BG: Color32 = Color32::from_rgb(0x06, 0x08, 0x17);
/// Lembar isi di tengah jendela.
pub const PANEL: Color32 = Color32::from_rgb(0x0D, 0x10, 0x27);
/// Permukaan yang terangkat: kolom cari, kartu yang ditunjuk, dan sampul yang
/// belum dimuat.
pub const SURFACE: Color32 = Color32::from_rgb(0x17, 0x1B, 0x3B);
/// Permukaan terangkat saat ditunjuk.
pub const SURFACE_HIGH: Color32 = Color32::from_rgb(0x22, 0x27, 0x52);
/// Garis tipis pemisah.
pub const LINE: Color32 = Color32::from_rgb(0x1C, 0x21, 0x46);

/// Teks utama.
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF6, 0xFF);
/// Teks sekunder: penyanyi, keterangan, waktu.
pub const MUTED: Color32 = Color32::from_rgb(0xA3, 0xAA, 0xCF);
/// Teks paling redup: petunjuk di kolom cari dan nomor urut.
pub const FAINT: Color32 = Color32::from_rgb(0x67, 0x6F, 0x98);
/// Pink muda yang terbaca sebagai teks di atas latar gelap: tepi kolom cari
/// yang sedang dipakai, judul lagu yang sedang diputar, dan nama aplikasi.
pub const ACCENT: Color32 = Color32::from_rgb(0xF9, 0xA8, 0xD4);
/// Teks peringatan.
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xA8, 0xB8);
/// Tombol tutup jendela saat ditunjuk.
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x3E, 0x52);

const REGULAR: &str = "jakarta";
const SEMIBOLD: &str = "jakarta-semibold";
const BOLD: &str = "jakarta-bold";
const MONO: &str = "geist-mono";

/// Plus Jakarta Sans biasa.
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Plus Jakarta Sans setengah tebal, untuk judul lagu dan tombol.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// Plus Jakarta Sans tebal, untuk nama aplikasi dan judul halaman.
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Geist Mono, untuk angka waktu supaya lebarnya tidak berubah-ubah.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Campuran dua warna. `t` 0 memberi `a`, 1 memberi `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |from: u8, to: u8| (f32::from(from) + (f32::from(to) - f32::from(from)) * t).round() as u8;
    Color32::from_rgba_premultiplied(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()), lerp(a.a(), b.a()))
}

/// Memasang huruf dan gaya BFTX. Dipanggil sekali sebelum bingkai pertama.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    // Tampilannya selalu gelap, apa pun tema sistem. Gaya yang sama dipasang
    // untuk kedua tema egui supaya tidak ada jalur yang memakai gaya bawaan.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(style);
    // Animasi bawaan egui ikut dimatikan kalau Windows mematikan animasi.
    if !crate::gerak::enabled() {
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
    }
}

/// Ikon jendela dan bilah tugas: persegi pink bersudut bulat dengan tanda
/// putar putih. Digambar di sini, jadi tidak ada berkas
/// gambar yang dibawa.
pub fn icon() -> egui::IconData {
    icon_sized(256)
}

/// Ikon aplikasi selebar `side` piksel.
pub fn icon_sized(side: usize) -> egui::IconData {
    /// Tiap piksel dicuplik sebanyak ini ke samping dan ke bawah, supaya
    /// tepinya halus.
    const GRID: usize = 4;

    // Ukuran dalam satuan 0 sampai 1 dari sisi ikon. Perseginya bersetengah
    // sisi 0,46 dengan sudut berjari-jari 0,21.
    let in_tile = |x: f32, y: f32| {
        let (dx, dy) = ((x - 0.5).abs() - 0.25, (y - 0.5).abs() - 0.25);
        dx.max(0.0).hypot(dy.max(0.0)) <= 0.21
    };
    // Segitiga dengan puncak di kanan.
    let in_mark = |x: f32, y: f32| x >= 0.40 && (y - 0.5).abs() <= (0.74 - x) * (0.21 / 0.34);

    let samples = (GRID * GRID) as f32;
    let mut rgba = Vec::with_capacity(side * side * 4);
    for row in 0..side {
        for column in 0..side {
            let (mut tile, mut mark) = (0.0, 0.0);
            for sample in 0..GRID * GRID {
                let at = |cell: usize, part: usize| (cell as f32 + (part as f32 + 0.5) / GRID as f32) / side as f32;
                let (x, y) = (at(column, sample % GRID), at(row, sample / GRID));
                tile += f32::from(in_tile(x, y));
                mark += f32::from(in_mark(x, y));
            }
            let paint = PINK;
            let white = mark / samples;
            let mix = |part: u8| (f32::from(part) * (1.0 - white) + 255.0 * white).round() as u8;
            rgba.extend([mix(paint.r()), mix(paint.g()), mix(paint.b()), (tile / samples * 255.0).round() as u8]);
        }
    }
    egui::IconData { rgba, width: side as u32, height: side as u32 }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(REGULAR, include_bytes!("../assets/font/PlusJakartaSans-Regular.ttf"));
    add(SEMIBOLD, include_bytes!("../assets/font/PlusJakartaSans-SemiBold.ttf"));
    add(BOLD, include_bytes!("../assets/font/PlusJakartaSans-Bold.ttf"));
    add(MONO, include_bytes!("../assets/font/GeistMono-Regular.ttf"));

    // Huruf bawaan egui tetap dipakai sebagai cadangan untuk karakter yang
    // tidak ada di huruf kita.
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let with_fallback =
        |first: &str| -> Vec<String> { std::iter::once(first.to_owned()).chain(fallback.iter().cloned()).collect() };
    fonts.families.insert(FontFamily::Proportional, with_fallback(REGULAR));
    fonts.families.insert(FontFamily::Name(SEMIBOLD.into()), with_fallback(SEMIBOLD));
    fonts.families.insert(FontFamily::Name(BOLD.into()), with_fallback(BOLD));
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, MONO.to_owned());
    fonts
}

fn style(style: &mut egui::Style) {
    style.text_styles = [
        (TextStyle::Small, regular(12.5)),
        (TextStyle::Body, regular(14.5)),
        (TextStyle::Button, semibold(14.5)),
        (TextStyle::Heading, bold(21.0)),
        (TextStyle::Monospace, mono(13.0)),
    ]
    .into();

    style.spacing.item_spacing = vec2(10.0, 8.0);
    style.spacing.button_padding = vec2(18.0, 9.0);
    style.spacing.interact_size.y = 38.0;
    // Batang gulung tipis yang melayang di atas isi, dan hanya terang saat
    // dipakai.
    style.spacing.scroll = ScrollStyle { bar_width: 8.0, floating_width: 3.0, ..ScrollStyle::floating() };
    // Teks tidak bisa diblok, supaya klik pada judul lagu sampai ke barisnya.
    style.interaction.selectable_labels = false;

    style.visuals = Visuals::dark();
    let visuals = &mut style.visuals;
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.extreme_bg_color = SURFACE;
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = PINK.gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.5, ACCENT);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = WARN;

    let radius = CornerRadius::same(12);
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = radius;
    }
    visuals.widgets.noninteractive.bg_fill = PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    visuals.widgets.inactive.bg_fill = SURFACE;
    visuals.widgets.inactive.weak_bg_fill = SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = SURFACE_HIGH;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_HIGH;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, WHITE);
    visuals.widgets.active.bg_fill = SURFACE_HIGH;
    visuals.widgets.active.weak_bg_fill = SURFACE_HIGH;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_a_pink_tile_with_a_white_mark() {
        let icon = icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        let pixel = |x: usize, y: usize| {
            let at = (y * 256 + x) * 4;
            [icon.rgba[at], icon.rgba[at + 1], icon.rgba[at + 2], icon.rgba[at + 3]]
        };
        assert_eq!(pixel(0, 0)[3], 0, "sudutnya tembus pandang");
        assert_eq!(pixel(128, 128), [255, 255, 255, 255], "tanda putar di tengah");
        // Kiri atas dan kanan bawah sama pink, tanpa gradasi.
        let pink = [PINK.r(), PINK.g(), PINK.b(), 255];
        assert_eq!(pixel(44, 44), pink);
        assert_eq!(pixel(212, 212), pink);
    }

    #[test]
    fn mixing_runs_between_two_colors() {
        assert_eq!(mix(PINK, WHITE, 0.0), PINK);
        assert_eq!(mix(PINK, WHITE, 1.0), WHITE);
        assert_eq!(mix(PINK, WHITE, -3.0), PINK);
    }
}
