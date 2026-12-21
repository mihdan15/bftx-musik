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

/// Teks sekunder di atas latar terang.
pub const MUTED: Color32 = Color32::from_rgb(0x5C, 0x66, 0x8A);
/// Garis tipis antar baris dan tepi kolom isian.
pub const LINE: Color32 = Color32::from_rgb(0xE2, 0xE7, 0xF5);
/// Latar baris yang sedang ditunjuk.
pub const ROW_HOVER: Color32 = Color32::from_rgb(0xEC, 0xF0, 0xFE);
/// Teks sekunder di atas panel navy.
pub const ON_NAVY_MUTED: Color32 = Color32::from_rgb(0xA9, 0xB3, 0xD9);
/// Teks peringatan di atas panel navy.
pub const ON_NAVY_WARN: Color32 = Color32::from_rgb(0xFF, 0xA8, 0xB8);
/// Tombol coral saat ditunjuk.
pub const CORAL_HOVER: Color32 = Color32::from_rgb(0xFF, 0x66, 0x82);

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

/// Plus Jakarta Sans tebal, untuk nama aplikasi.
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
    // Tampilannya selalu terang, apa pun tema sistem. Gaya yang sama dipasang
    // untuk kedua tema egui supaya tidak ada jalur yang memakai gaya bawaan.
    ctx.set_theme(egui::ThemePreference::Light);
    ctx.all_styles_mut(style);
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
        (TextStyle::Body, regular(15.0)),
        (TextStyle::Button, semibold(15.0)),
        (TextStyle::Heading, bold(20.0)),
        (TextStyle::Monospace, mono(13.0)),
    ]
    .into();

    style.spacing.item_spacing = vec2(10.0, 8.0);
    style.spacing.button_padding = vec2(20.0, 10.0);
    style.spacing.interact_size.y = 40.0;
    // Teks tidak bisa diblok, supaya klik pada judul lagu sampai ke barisnya.
    style.interaction.selectable_labels = false;

    style.visuals = Visuals::light();
    let visuals = &mut style.visuals;
    visuals.panel_fill = OFF_WHITE;
    visuals.window_fill = WHITE;
    visuals.extreme_bg_color = WHITE;
    visuals.override_text_color = Some(NAVY);
    visuals.selection.bg_fill = BLUE.gamma_multiply(0.25);
    visuals.selection.stroke = Stroke::new(1.5, BLUE);
    visuals.hyperlink_color = BLUE;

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
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, MUTED);
}
