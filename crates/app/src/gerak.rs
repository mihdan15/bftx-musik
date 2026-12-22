//! Animasi kecil: halaman yang memudar masuk, keterangan yang muncul dan
//! hilang, sorotan yang bergeser, dan tanda hati yang membesar sesaat.
//!
//! Semuanya pendek, di bawah setengah detik, supaya terasa halus tanpa
//! membuat pengguna menunggu. Kalau animasi dimatikan di pengaturan Windows
//! (Aksesibilitas, Efek visual, Efek animasi), semuanya langsung selesai.

use std::sync::OnceLock;

use eframe::egui::{Context, Ui};

/// Lama halaman memudar masuk.
pub const PAGE: f64 = 0.2;
/// Lama keterangan singkat muncul atau hilang.
pub const NOTICE: f64 = 0.18;
/// Lama sorotan atau warna berpindah.
pub const SHIFT: f32 = 0.16;
/// Lama tanda hati membesar lalu kembali.
pub const POP: f64 = 0.3;
/// Lama warna berpindah ke tema lain, atau ke warna sampul lagu berikutnya.
pub const THEME: f64 = 0.4;

/// Kurva perlambatan: cepat di awal, pelan di akhir.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Kemajuan animasi yang mulai pada waktu egui `since` dan berlangsung
/// `length` detik, dari 0 sampai 1 tanpa kurva. Selama belum selesai,
/// bingkai berikutnya diminta.
pub fn linear(ctx: &Context, since: f64, length: f64) -> f32 {
    if !enabled() || length <= 0.0 {
        return 1.0;
    }
    let now = ctx.input(|input| input.time);
    let t = ((now - since) / length).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint();
    }
    t
}

/// Seperti [`linear`], dengan kurva perlambatan.
pub fn progress(ctx: &Context, since: f64, length: f64) -> f32 {
    ease_out(linear(ctx, since, length))
}

/// Waktu egui pada bingkai ini.
pub fn now(ui: &Ui) -> f64 {
    ui.input(|input| input.time)
}

/// Animasi menyala, kecuali dimatikan di pengaturan Windows.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(system_allows)
}

#[cfg(windows)]
fn system_allows() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows::core::BOOL;
    let mut on = BOOL(1);
    // Kalau Windows tidak menjawab, animasi dianggap menyala seperti bawaannya.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_err() || on.as_bool()
}

#[cfg(not(windows))]
fn system_allows() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_starts_fast_and_ends_at_one() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert_eq!(ease_out(2.0), 1.0);
        assert!(ease_out(0.5) > 0.8, "separuh waktu sudah lebih dari 80 persen jalan");
    }
}
