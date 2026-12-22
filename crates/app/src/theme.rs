//! Tampilan BFTX Musik: warna tema yang dipakai, huruf, gaya dasar egui, dan
//! ikon jendela.
//!
//! Daftar tema dan perhitungannya ada di [`bftx_musik_core::palette`],
//! supaya sama dengan versi Android. Di sini warnanya diambil lewat fungsi
//! seperti [`accent`] dan [`panel`], yang selalu memberi warna tema yang
//! sedang dipakai. Hurufnya Plus Jakarta Sans, sama dengan aplikasi BFTX
//! lain.

use std::cell::Cell;
use std::sync::Arc;

use bftx_musik_core::palette::{self, Palette, Rgb};
use eframe::egui::style::ScrollStyle;
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Stroke, TextStyle, Visuals, vec2,
};

use crate::gerak;

/// Warna ikon aplikasi. Tidak ikut berganti dengan tema.
const PINK: Color32 = Color32::from_rgb(0xEC, 0x48, 0x99);
/// Tulisan dan ikon di atas gambar yang digelapkan, sama di semua tema.
pub const WHITE: Color32 = Color32::WHITE;

thread_local! {
    /// Warna yang sedang dipakai menggambar. Jendela digambar di satu utas,
    /// jadi cukup satu untuk tiap utas.
    static CURRENT: Cell<Palette> = Cell::new(palette::resolve(palette::DEFAULT, None, None));
    /// Warna tema jendela, tanpa warna sementara dari [`Inks`].
    static WINDOW: Cell<Palette> = Cell::new(palette::resolve(palette::DEFAULT, None, None));
}

/// Warna sRGB untuk egui.
pub fn rgb([red, green, blue]: Rgb) -> Color32 {
    Color32::from_rgb(red, green, blue)
}

/// Semua warna yang sedang dipakai.
pub fn current() -> Palette {
    CURRENT.get()
}

/// Warna aksen: tombol utama, lagu yang sedang diputar, batang posisi, tanda
/// hati, dan cahaya di bawah tombol.
pub fn accent() -> Color32 {
    rgb(current().accent)
}

/// Tulisan dan ikon di atas warna aksen.
pub fn on_accent() -> Color32 {
    rgb(current().on_accent)
}

/// Warna aksen yang terbaca sebagai tulisan: tepi kolom cari yang sedang
/// dipakai, judul lagu yang sedang diputar, dan nama aplikasi.
pub fn accent_text() -> Color32 {
    rgb(current().accent_text)
}

/// Latar jendela: bilah atas, sisi kiri, dan bilah pemutar.
pub fn bg() -> Color32 {
    rgb(current().bg)
}

/// Lembar isi di tengah jendela.
pub fn panel() -> Color32 {
    rgb(current().panel)
}

/// Permukaan yang terangkat: kolom cari, menu, dan sampul yang belum dimuat.
pub fn surface() -> Color32 {
    rgb(current().surface)
}

/// Permukaan terangkat saat ditunjuk.
pub fn surface_high() -> Color32 {
    rgb(current().surface_high)
}

/// Garis tipis pemisah.
pub fn line() -> Color32 {
    rgb(current().line)
}

/// Tulisan paling jelas: judul halaman, tombol, dan baris yang ditunjuk.
pub fn strong() -> Color32 {
    rgb(current().strong)
}

/// Teks utama.
pub fn text() -> Color32 {
    rgb(current().text)
}

/// Teks sekunder: penyanyi, keterangan, waktu.
pub fn muted() -> Color32 {
    rgb(current().muted)
}

/// Teks paling redup: petunjuk di kolom cari dan nomor urut.
pub fn faint() -> Color32 {
    rgb(current().faint)
}

/// Teks peringatan.
pub fn warn() -> Color32 {
    rgb(current().warn)
}

/// Tombol tutup jendela saat ditunjuk.
pub fn danger() -> Color32 {
    rgb(current().danger)
}

/// Selubung tipis untuk kendali yang ditunjuk: putih tembus pandang di tema
/// gelap, hitam tembus pandang di tema terang.
pub fn veil(alpha: u8) -> Color32 {
    if current().dark { Color32::from_white_alpha(alpha) } else { Color32::from_black_alpha(alpha) }
}

/// Bayangan hitam di bawah menu dan dialog yang melayang. Di tema terang
/// bayangannya lebih samar.
pub fn shadow(alpha: u8) -> Color32 {
    let strength = if current().dark { 1.0 } else { 0.4 };
    Color32::from_black_alpha((f32::from(alpha) * strength) as u8)
}

/// Latar `fill` untuk isi yang digambar di atas bidang yang dicat sendiri,
/// supaya tepi daftar yang bisa digulung memudar ke warna yang benar.
pub fn on_fill(fill: Color32) -> egui::UiStackInfo {
    egui::UiStackInfo::new(egui::UiKind::Frame).with_frame(egui::Frame::new().fill(fill))
}

/// Warna sementara untuk sebagian isi. Warna sebelumnya kembali saat nilai
/// ini dilepas.
#[must_use = "warnanya langsung kembali kalau nilai ini tidak dipegang"]
pub struct Inks(Palette);

impl Drop for Inks {
    fn drop(&mut self) {
        CURRENT.set(self.0);
    }
}

fn swapped(palette: Palette) -> Inks {
    Inks(CURRENT.replace(palette))
}

/// Warna untuk isi di atas foto atau sampul: tulisannya terang juga di tema
/// terang.
pub fn over_picture() -> Inks {
    swapped(current().over_picture())
}

/// Warna untuk isi di atas bidang aksen, seperti baris lagu yang sedang
/// diputar.
pub fn over_accent() -> Inks {
    swapped(current().over_accent())
}

/// Warna tema jendela, untuk menu yang melayang. Menunya bisa dibuka dari
/// isi di atas gambar, yang sedang memakai [`over_picture`].
pub fn floating() -> Inks {
    swapped(WINDOW.get())
}

/// Warna sebuah tema untuk menggambar contohnya.
pub fn preview(palette: Palette) -> Inks {
    swapped(palette)
}

/// Pergantian tema yang sedang berjalan.
#[derive(Clone, Copy)]
struct Turn {
    from: Palette,
    to: Palette,
    since: f64,
}

/// Memakai warna `target` mulai bingkai ini. Tema yang berganti berpindah
/// perlahan, kecuali di bingkai pertama jendela.
pub fn follow(ctx: &egui::Context, target: Palette) {
    let id = Id::unique("bftx-musik-tema");
    let before = ctx.data(|data| data.get_temp::<Turn>(id));
    let turn = match before {
        Some(turn) if turn.to == target => turn,
        Some(_) => Turn { from: current(), to: target, since: ctx.input(|input| input.time) },
        None => Turn { from: target, to: target, since: f64::NEG_INFINITY },
    };
    ctx.data_mut(|data| data.insert_temp(id, turn));
    let done = gerak::linear(ctx, turn.since, gerak::THEME);
    let palette = if done >= 1.0 { turn.to } else { turn.from.mix(turn.to, done) };
    if before.is_none() || palette != current() {
        use_everywhere(palette);
        restyle(ctx);
    }
}

fn use_everywhere(palette: Palette) {
    CURRENT.set(palette);
    WINDOW.set(palette);
}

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
    // Warnanya menurut tema pilihan pengguna, bukan tema sistem.
    ctx.set_theme(egui::ThemePreference::Dark);
    use_everywhere(palette::resolve(palette::DEFAULT, None, None));
    restyle(ctx);
}

/// Memasang gaya dengan warna yang sedang dipakai. Gaya yang sama dipasang
/// untuk kedua tema egui supaya tidak ada jalur yang memakai gaya bawaan.
fn restyle(ctx: &egui::Context) {
    ctx.all_styles_mut(style);
    // Animasi bawaan egui ikut dimatikan kalau Windows mematikan animasi.
    if !gerak::enabled() {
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

    style.visuals = if current().dark { Visuals::dark() } else { Visuals::light() };
    let visuals = &mut style.visuals;
    visuals.panel_fill = bg();
    visuals.window_fill = surface();
    visuals.window_stroke = Stroke::new(1.0, line());
    visuals.extreme_bg_color = surface();
    visuals.faint_bg_color = surface();
    visuals.override_text_color = Some(text());
    visuals.selection.bg_fill = accent().gamma_multiply(0.45);
    visuals.selection.stroke = Stroke::new(1.5, accent_text());
    visuals.hyperlink_color = accent_text();
    visuals.text_cursor.stroke = Stroke::new(2.0, accent_text());
    visuals.warn_fg_color = warn();
    visuals.error_fg_color = warn();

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
    visuals.widgets.noninteractive.bg_fill = panel();
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, line());
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, muted());
    visuals.widgets.inactive.bg_fill = surface();
    visuals.widgets.inactive.weak_bg_fill = surface();
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, text());
    visuals.widgets.hovered.bg_fill = surface_high();
    visuals.widgets.hovered.weak_bg_fill = surface_high();
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, strong());
    visuals.widgets.active.bg_fill = surface_high();
    visuals.widgets.active.weak_bg_fill = surface_high();
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, accent_text());
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, strong());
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

    #[test]
    fn borrowed_inks_are_given_back() {
        let ctx = egui::Context::default();
        install(&ctx);
        assert_eq!(accent(), PINK, "aksen bawaan sewarna ikon");
        let light = palette::resolve("terang", None, None);
        follow(&ctx, light);
        assert_eq!(current(), light, "tema pertama langsung dipakai");
        assert_eq!(veil(20), Color32::from_black_alpha(20));
        {
            let _inks = over_picture();
            assert_eq!(strong(), WHITE);
            assert_eq!(veil(20), Color32::from_white_alpha(20));
            {
                let _inks = over_accent();
                assert_eq!(accent(), rgb(light.on_accent));
            }
            {
                let _inks = floating();
                assert_eq!(current(), light, "menu melayang memakai warna tema");
            }
            assert_eq!(strong(), WHITE);
            assert_eq!(accent(), rgb(light.accent));
        }
        assert_eq!(current(), light);
        assert_eq!(ctx.global_style().visuals.panel_fill, bg(), "gaya egui ikut berganti");
    }
}
