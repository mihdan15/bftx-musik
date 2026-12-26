//! Letak jendela besar dan mini player di layar, dan yang diingat darinya.
//!
//! Letaknya dalam piksel layar. Titik egui tidak bisa dipakai, karena panjang
//! satu titik berbeda di layar yang skalanya berbeda.

use egui::{Pos2, Rect, Vec2, ViewportInfo, vec2};

use crate::SMALLEST;
use crate::store::Settings;

/// Jarak mini player dari pojok jendela besar.
const MARGIN: f32 = 24.0;
/// Bilah atas jendela besar yang harus terlihat, diukur dari tepi atasnya.
const BAR: f32 = 20.0;

/// Pojok kiri atas mini player seluas `size`: letak terakhirnya, `last`,
/// selama tengahnya masih ada di layar. Kalau tidak, pojok kanan bawah jendela
/// besar yang ada di `big`. `screen` seperti [`screen`].
pub fn folded(
    last: Option<Pos2>,
    size: Vec2,
    big: Option<Rect>,
    screen: impl Fn(Pos2) -> Option<Rect>,
) -> Option<Pos2> {
    last.filter(|at| screen(*at + size / 2.0).is_some()).or_else(|| big.map(|big| big.max - size - Vec2::splat(MARGIN)))
}

/// Pojok kiri atas jendela besar seluas `size` sesudah mini player di `mini`
/// dibesarkan lagi: letaknya semula, `before`, selama bilah atasnya masih
/// terlihat. Kalau tidak, misalnya karena layarnya sudah dicabut, seluruh
/// jendelanya ditaruh di layar tempat mini player itu.
pub fn unfolded(
    before: Option<Pos2>,
    size: Vec2,
    mini: Option<Rect>,
    screen: impl Fn(Pos2) -> Option<Rect>,
) -> Option<Pos2> {
    // Mini player yang tidak ada di layar mana pun hanya ada di pemeriksaan.
    let Some((mini, area)) = mini.and_then(|mini| Some((mini, screen(mini.center())?))) else { return before };
    let seen = |at: &Pos2| [0.1, 0.5, 0.9].iter().any(|part| screen(*at + vec2(size.x * part, BAR)).is_some());
    before.filter(seen).or_else(|| Some(mini.min.min(area.max - size).max(area.min)))
}

/// Mencatat ukuran jendela besar, dan dibesarkan atau tidaknya. Benar kalau
/// catatannya berubah.
pub fn note(settings: &mut Settings, window: &ViewportInfo) -> bool {
    // Aplikasinya tidak dibuka lagi memenuhi layar.
    if window.fullscreen == Some(true) {
        return false;
    }
    // Jendela yang dikecilkan ke bilah tugas selalu disebut tidak dibesarkan.
    // Yang diingat keadaannya sebelum itu.
    let Some(maximized) = window.maximized.filter(|_| window.minimized != Some(true)) else { return false };
    let mut changed = maximized != settings.maximized;
    settings.maximized = maximized;
    if let Some(inner) = window.inner_rect.filter(|_| !maximized) {
        let size = [inner.width().round(), inner.height().round()];
        // Sesaat setelah mini player ditutup, jendelanya masih kecil.
        if size[0] >= SMALLEST[0] - 1.0 && size[1] >= SMALLEST[1] - 1.0 {
            changed |= settings.window != Some(size);
            settings.window = Some(size);
        }
    }
    changed
}

/// Mencatat letak mini player. `scale` jumlah piksel per titik. Benar kalau
/// catatannya berubah.
pub fn note_mini(settings: &mut Settings, window: &ViewportInfo, scale: f32) -> bool {
    // Letaknya kosong selama jendelanya dikecilkan ke bilah tugas.
    let Some(outer) = window.outer_rect.filter(|_| window.maximized == Some(false)) else { return false };
    let corner = outer.min * scale;
    let corner = Some([corner.x.round() as i32, corner.y.round() as i32]);
    let changed = corner != settings.mini_corner;
    settings.mini_corner = corner;
    changed
}

/// Layar tempat titik `at` berada, tanpa bilah tugasnya. Kosong kalau tidak ada
/// layar di sana.
#[cfg(windows)]
pub fn screen(at: Pos2) -> Option<Rect> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint};

    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // Aman: hanya membaca susunan layar.
    let found = unsafe {
        let screen = MonitorFromPoint(POINT { x: at.x as i32, y: at.y as i32 }, MONITOR_DEFAULTTONULL);
        !screen.is_invalid() && GetMonitorInfoW(screen, &mut about).as_bool()
    };
    let area = about.rcWork;
    let corner = |x: i32, y: i32| Pos2::new(x as f32, y as f32);
    found.then(|| Rect::from_min_max(corner(area.left, area.top), corner(area.right, area.bottom)))
}

#[cfg(not(windows))]
pub fn screen(_at: Pos2) -> Option<Rect> {
    None
}

#[cfg(test)]
mod tests {
    use egui::pos2;

    use super::*;

    const LAPTOP: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1920.0, 1032.0) };
    /// Layar kedua di kanan laptop, lebih besar dan lebih tinggi letaknya.
    const SECOND: Rect = Rect { min: pos2(1920.0, -300.0), max: pos2(4480.0, 1092.0) };
    const BIG: Vec2 = vec2(1475.0, 950.0);
    const MINI: Vec2 = vec2(400.0, 150.0);

    fn on(screens: &[Rect]) -> impl Fn(Pos2) -> Option<Rect> {
        move |at| screens.iter().copied().find(|screen| screen.contains(at))
    }

    fn mini_at(x: f32, y: f32) -> Option<Rect> {
        Some(Rect::from_min_size(pos2(x, y), MINI))
    }

    #[test]
    fn the_big_window_returns_to_its_place() {
        let before = Some(pos2(2400.0, -100.0));
        assert_eq!(unfolded(before, BIG, mini_at(1500.0, 860.0), on(&[LAPTOP, SECOND])), before);
        // Yang tadi setengah keluar dari tepi layar juga dibiarkan begitu.
        let before = Some(pos2(-900.0, 40.0));
        assert_eq!(unfolded(before, BIG, mini_at(1500.0, 860.0), on(&[LAPTOP])), before);
    }

    #[test]
    fn the_big_window_never_returns_out_of_sight() {
        let laptop = on(&[LAPTOP]);
        let whole = |at: Option<Pos2>, screen: Rect| screen.contains_rect(Rect::from_min_size(at.unwrap(), BIG));
        // Layar keduanya dicabut selama jendelanya kecil.
        let at = unfolded(Some(pos2(2400.0, -100.0)), BIG, mini_at(1500.0, 860.0), &laptop);
        assert!(whole(at, LAPTOP), "{at:?}");
        // Tadi dibesarkan, jadi letaknya tidak diketahui. Mini player di pojok
        // kanan bawah, lalu di pojok kiri atas.
        let at = unfolded(None, BIG, mini_at(1500.0, 860.0), &laptop);
        assert!(whole(at, LAPTOP), "{at:?}");
        assert_eq!(unfolded(None, BIG, mini_at(12.0, 30.0), &laptop), Some(pos2(12.0, 30.0)));
        // Di layar tempat mini player berada.
        let at = unfolded(None, BIG, mini_at(4060.0, 900.0), on(&[LAPTOP, SECOND]));
        assert!(whole(at, SECOND), "{at:?}");
        // Bilah atasnya terlihat walaupun jendelanya lebih besar daripada
        // layarnya.
        assert_eq!(unfolded(None, vec2(2400.0, 1300.0), mini_at(1500.0, 860.0), &laptop), Some(LAPTOP.min));
    }

    #[test]
    fn checks_stay_off_screen() {
        let before = Some(pos2(-20_000.0, -20_000.0));
        assert_eq!(unfolded(before, BIG, mini_at(-19_000.0, -19_500.0), on(&[LAPTOP])), before);
        assert_eq!(unfolded(None, BIG, None, on(&[LAPTOP])), None);
    }

    fn window(maximized: bool, minimized: bool, area: Rect) -> ViewportInfo {
        let area = (!minimized).then_some(area);
        ViewportInfo {
            maximized: Some(maximized),
            minimized: Some(minimized),
            inner_rect: area,
            outer_rect: area,
            ..Default::default()
        }
    }

    #[test]
    fn a_window_in_the_taskbar_is_remembered_as_it_was() {
        let area = Rect::from_min_size(pos2(80.0, 40.0), vec2(1180.0, 760.0));
        let mut settings = Settings::default();
        assert!(note(&mut settings, &window(false, false, area)));
        assert_eq!((settings.maximized, settings.window), (false, Some([1180.0, 760.0])));
        assert!(!note(&mut settings, &window(false, false, area)), "tidak ada yang berubah");
        // Dibesarkan: ukuran sebelumnya tetap diingat.
        assert!(note(&mut settings, &window(true, false, LAPTOP)));
        assert_eq!((settings.maximized, settings.window), (true, Some([1180.0, 760.0])));
        // Dikecilkan ke bilah tugas, lalu ditutup dari sana.
        assert!(!note(&mut settings, &window(false, true, LAPTOP)));
        assert!(settings.maximized);
        // Dipulihkan ke ukuran biasa.
        assert!(note(&mut settings, &window(false, false, area)));
        assert!(!settings.maximized);
        // Sesaat setelah mini player ditutup jendelanya masih kecil.
        assert!(!note(&mut settings, &window(false, false, Rect::from_min_size(area.min, MINI))));
    }

    #[test]
    fn a_full_screen_is_not_remembered() {
        let area = Rect::from_min_size(pos2(80.0, 40.0), vec2(1180.0, 760.0));
        let mut settings = Settings::default();
        note(&mut settings, &window(true, false, LAPTOP));
        let before = settings.clone();
        let full = ViewportInfo { fullscreen: Some(true), ..window(false, false, SECOND) };
        assert!(!note(&mut settings, &full));
        assert_eq!(settings, before, "dibuka lagi seperti sebelum memenuhi layar");
        assert!(note(&mut settings, &window(false, false, area)));
    }

    #[test]
    fn the_mini_player_is_remembered_in_screen_pixels() {
        let mut settings = Settings::default();
        let area = Rect::from_min_size(pos2(-320.0, 612.0), vec2(320.0, 120.0));
        assert!(note_mini(&mut settings, &window(false, false, area), 1.25));
        assert_eq!(settings.mini_corner, Some([-400, 765]));
        assert!(!note_mini(&mut settings, &window(false, false, area), 1.25));
        // Dikecilkan ke bilah tugas.
        assert!(!note_mini(&mut settings, &window(false, true, area), 1.25));
        assert_eq!(settings.mini_corner, Some([-400, 765]));
    }

    #[test]
    fn the_mini_player_opens_where_it_was_left() {
        let big = Some(Rect::from_min_size(pos2(100.0, 50.0), BIG));
        let corner = Some(pos2(100.0 + 1475.0 - 400.0 - 24.0, 50.0 + 950.0 - 150.0 - 24.0));
        let last = Some(pos2(4000.0, 200.0));
        assert_eq!(folded(last, MINI, big, on(&[LAPTOP, SECOND])), last);
        assert_eq!(folded(last, MINI, big, on(&[LAPTOP])), corner, "layar keduanya dicabut");
        assert_eq!(folded(None, MINI, big, on(&[LAPTOP])), corner);
        assert_eq!(folded(None, MINI, None, on(&[LAPTOP])), None);
    }
}
