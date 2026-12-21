//! Tampilan BFTX: warna, huruf, dan gaya dasar egui.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals, vec2,
};

pub const BLUE: Color32 = Color32::from_rgb(0x25, 0x63, 0xFF);
pub const NAVY: Color32 = Color32::from_rgb(0x0F, 0x18, 0x3D);
pub const OFF_WHITE: Color32 = Color32::from_rgb(0xF7, 0xF9, 0xFF);
pub const CORAL: Color32 = Color32::from_rgb(0xFF, 0x4D, 0x6D);
pub const WHITE: Color32 = Color32::WHITE;

/// Latar isi jendela.
pub const BG: Color32 = Color32::from_rgb(0x0A, 0x10, 0x28);
/// Latar sisi kiri, sedikit lebih gelap dari isi jendela.
pub const SIDE: Color32 = Color32::from_rgb(0x07, 0x0B, 0x1E);
/// Latar panel pemutar.
pub const BAR: Color32 = NAVY;
/// Permukaan yang terangkat: kolom cari, baris dan kartu yang ditunjuk, dan
/// sampul yang belum dimuat.
pub const RAISED: Color32 = Color32::from_rgb(0x16, 0x20, 0x4A);
/// Permukaan terangkat saat ditunjuk atau ditekan.
pub const RAISED_HIGH: Color32 = Color32::from_rgb(0x20, 0x2C, 0x62);
/// Garis tipis pemisah.
pub const LINE: Color32 = Color32::from_rgb(0x1C, 0x27, 0x52);

/// Teks utama.
pub const TEXT: Color32 = OFF_WHITE;
/// Teks sekunder: penyanyi, keterangan, waktu.
pub const MUTED: Color32 = Color32::from_rgb(0xA9, 0xB3, 0xD9);
/// Teks paling redup: petunjuk di kolom cari dan nomor urut.
pub const FAINT: Color32 = Color32::from_rgb(0x74, 0x7F, 0xAD);
/// Biru yang terbaca di atas latar gelap, untuk lagu yang sedang diputar dan
/// menu yang sedang dibuka.
pub const BLUE_LIGHT: Color32 = Color32::from_rgb(0x8F, 0xAE, 0xFF);
/// Tombol coral saat ditunjuk.
pub const CORAL_HOVER: Color32 = Color32::from_rgb(0xFF, 0x66, 0x82);
/// Teks peringatan.
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xA8, 0xB8);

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

/// Memasang huruf dan gaya BFTX. Dipanggil sekali sebelum bingkai pertama.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    // Tampilannya selalu gelap, apa pun tema sistem. Gaya yang sama dipasang
    // untuk kedua tema egui supaya tidak ada jalur yang memakai gaya bawaan.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.all_styles_mut(style);
}

/// Ikon jendela dan bilah tugas: persegi biru bersudut bulat dengan tanda
/// putar putih. Digambar di sini, jadi tidak ada berkas gambar yang dibawa.
pub fn icon() -> egui::IconData {
    const SIDE: usize = 256;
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
    let mut rgba = Vec::with_capacity(SIDE * SIDE * 4);
    for row in 0..SIDE {
        for column in 0..SIDE {
            let (mut tile, mut mark) = (0.0, 0.0);
            for sample in 0..GRID * GRID {
                let at = |cell: usize, part: usize| (cell as f32 + (part as f32 + 0.5) / GRID as f32) / SIDE as f32;
                let (x, y) = (at(column, sample % GRID), at(row, sample / GRID));
                tile += f32::from(in_tile(x, y));
                mark += f32::from(in_mark(x, y));
            }
            let white = mark / samples;
            let mix = |blue: u8| (f32::from(blue) * (1.0 - white) + 255.0 * white).round() as u8;
            rgba.extend([mix(BLUE.r()), mix(BLUE.g()), mix(BLUE.b()), (tile / samples * 255.0).round() as u8]);
        }
    }
    egui::IconData { rgba, width: SIDE as u32, height: SIDE as u32 }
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
    let with_fallback = |first: &str| -> Vec<String> {
        std::iter::once(first.to_owned()).chain(fallback.iter().cloned()).collect()
    };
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
        (TextStyle::Heading, bold(20.0)),
        (TextStyle::Monospace, mono(13.0)),
    ]
    .into();

    style.spacing.item_spacing = vec2(10.0, 8.0);
    style.spacing.button_padding = vec2(18.0, 9.0);
    style.spacing.interact_size.y = 38.0;
    // Teks tidak bisa diblok, supaya klik pada judul lagu sampai ke barisnya.
    style.interaction.selectable_labels = false;

    style.visuals = Visuals::dark();
    let visuals = &mut style.visuals;
    visuals.panel_fill = BG;
    visuals.window_fill = RAISED;
    visuals.window_stroke = Stroke::new(1.0, LINE);
    visuals.extreme_bg_color = RAISED;
    visuals.faint_bg_color = RAISED;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = BLUE.gamma_multiply(0.55);
    visuals.selection.stroke = Stroke::new(1.5, BLUE_LIGHT);
    visuals.hyperlink_color = BLUE_LIGHT;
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
    visuals.widgets.noninteractive.bg_fill = BG;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    visuals.widgets.inactive.bg_fill = RAISED;
    visuals.widgets.inactive.weak_bg_fill = RAISED;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = RAISED_HIGH;
    visuals.widgets.hovered.weak_bg_fill = RAISED_HIGH;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, WHITE);
    visuals.widgets.active.bg_fill = RAISED_HIGH;
    visuals.widgets.active.weak_bg_fill = RAISED_HIGH;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, BLUE_LIGHT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_a_blue_tile_with_a_white_mark() {
        let icon = icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        let pixel = |x: usize, y: usize| {
            let at = (y * 256 + x) * 4;
            [icon.rgba[at], icon.rgba[at + 1], icon.rgba[at + 2], icon.rgba[at + 3]]
        };
        assert_eq!(pixel(0, 0)[3], 0, "sudutnya tembus pandang");
        assert_eq!(pixel(128, 20), [BLUE.r(), BLUE.g(), BLUE.b(), 255]);
        assert_eq!(pixel(128, 128), [255, 255, 255, 255]);
    }
}
