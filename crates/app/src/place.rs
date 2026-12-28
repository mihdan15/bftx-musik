//! Letak jendela besar dan kedua bentuk mini player di layar, dan yang diingat
//! darinya.
//!
//! Letaknya dalam piksel layar. Titik egui tidak bisa dipakai, karena panjang
//! satu titik berbeda di layar yang skalanya berbeda.

use egui::{Pos2, Rect, Vec2, ViewportInfo, pos2, vec2};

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

/// Tempat panel atas di layar seluas `area`: tengah jendelanya, dan jarak
/// tempat panelnya dari sana. `part` letaknya di sepanjang tepi atas layar,
/// dari 0 sampai 1. Panel selebar `small` boleh sampai ke ujung layar, tetapi
/// jendelanya selalu menyisakan tempat untuk panel selebar `widest`.
pub fn on_top(area: Rect, part: f32, small: f32, widest: f32) -> (Pos2, f32) {
    let within = |x: f32, width: f32| {
        let room = ((area.width() - width) / 2.0).max(0.0);
        x.clamp(area.center().x - room, area.center().x + room)
    };
    let wanted = within(area.left() + area.width() * part.clamp(0.0, 1.0), small);
    let middle = within(wanted, widest);
    (pos2(middle, area.top()), wanted - middle)
}

/// Letak panel atas yang tengahnya digeser ke `x` di layar seluas `area`.
/// Kurang dari `near` dari tengah layar, panelnya ditarik ke tengah.
pub fn part_of(area: Rect, x: f32, near: f32) -> f32 {
    let x = if (x - area.center().x).abs() < near { area.center().x } else { x };
    ((x - area.left()) / area.width().max(1.0)).clamp(0.0, 1.0)
}

/// Letak penunjuk tetikus di layar.
#[cfg(windows)]
pub fn cursor() -> Option<Pos2> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut at = POINT::default();
    // Aman: hanya membaca letaknya.
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some(pos2(at.x as f32, at.y as f32))
}

#[cfg(not(windows))]
pub fn cursor() -> Option<Pos2> {
    None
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
    fn the_top_panel_stays_on_its_screen() {
        // Di tengah: panelnya tepat di tengah jendelanya.
        assert_eq!(on_top(LAPTOP, 0.5, 190.0, 400.0), (pos2(960.0, 0.0), 0.0));
        assert_eq!(on_top(SECOND, 0.5, 190.0, 400.0), (pos2(3200.0, -300.0), 0.0));
        // Di ujung kiri: jendelanya berhenti, dan panel kecilnya di tepi layar.
        assert_eq!(on_top(LAPTOP, 0.0, 190.0, 400.0), (pos2(200.0, 0.0), -105.0));
        assert_eq!(on_top(LAPTOP, 1.0, 190.0, 400.0), (pos2(1720.0, 0.0), 105.0));
        assert_eq!(on_top(LAPTOP, 0.08, 190.0, 400.0).0, pos2(200.0, 0.0));
        // Layar yang lebih sempit daripada panelnya.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 600.0));
        assert_eq!(on_top(narrow, 0.9, 190.0, 400.0), (pos2(150.0, 0.0), 55.0));
    }

    #[test]
    fn the_top_panel_is_drawn_to_the_middle() {
        assert_eq!(part_of(LAPTOP, 480.0, 25.0), 0.25);
        assert_eq!(part_of(LAPTOP, 940.0, 25.0), 0.5);
        assert!((part_of(LAPTOP, 930.0, 25.0) - 930.0 / 1920.0).abs() < 1e-6);
        assert_eq!(part_of(SECOND, 1920.0 - 50.0, 25.0), 0.0);
        assert_eq!(part_of(SECOND, 9000.0, 25.0), 1.0);
        // Yang disimpan mengembalikan tempat yang sama.
        let part = part_of(LAPTOP, 700.0, 25.0);
        assert!((on_top(LAPTOP, part, 190.0, 400.0).0.x - 700.0).abs() < 0.01);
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
