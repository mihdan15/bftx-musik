//! Jendela sebuah panel: tembus pandang, tanpa bingkai, selalu di depan, tanpa
//! tombol di bilah tugas, dan tidak pernah mengambil fokus.
//!
//! winit tidak punya jendela seperti itu, jadi gayanya diganti sesudah
//! jendelanya jadi. Sejak itu tampil, letak, dan ukurannya diatur dari sini.
//! winit mengembalikan gaya bawaannya kalau ikut mengaturnya.

use egui::Rect;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, SetWindowRgn};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowRect, HWND_TOPMOST, SET_WINDOW_POS_FLAGS, SWP_FRAMECHANGED, SWP_HIDEWINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetWindowLongW, SetWindowPos,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::error::OsError;
use winit::event_loop::ActiveEventLoop;
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{Window, WindowLevel};

use super::Panel;
use super::shell::handle_of;

/// Nama jenis jendelanya di Windows.
const CLASS: &str = "BFTX Musik Panel";

/// Bagian jendela yang menerima klik, seperti yang terakhir dipasang: tepi
/// kiri, atas, kanan, dan bawahnya dalam piksel dari pojok jendelanya.
pub type Clip = Option<[i32; 4]>;

/// Membuat jendela untuk `panel` tanpa menampilkannya. Langsung dibuat di
/// layarnya, supaya skalanya sudah benar.
pub fn create(events: &ActiveEventLoop, title: &str, panel: &Panel) -> Result<Window, OsError> {
    let about = Window::default_attributes()
        .with_title(title)
        .with_class_name(CLASS)
        .with_position(PhysicalPosition::new(panel.corner.x.round() as i32, panel.corner.y.round() as i32))
        .with_inner_size(LogicalSize::new(panel.size.x, panel.size.y))
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_active(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_no_redirection_bitmap(true)
        .with_drag_and_drop(false);
    let window = events.create_window(about)?;
    let style = WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
    let extra = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
    let handle = handle_of(&window);
    // Aman: jendela sendiri yang baru dibuat di utas ini.
    unsafe {
        SetWindowLongW(handle, GWL_STYLE, style.0 as i32);
        SetWindowLongW(handle, GWL_EXSTYLE, extra.0 as i32);
    }
    arrange(handle, None, SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED);
    Ok(window)
}

/// Menampilkan jendelanya di depan semua jendela lain, atau
/// menyembunyikannya.
pub fn show(window: HWND, shown: bool) {
    let shows = if shown { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW | SWP_NOZORDER };
    arrange(window, None, SWP_NOMOVE | SWP_NOSIZE | shows);
}

/// Memasang letak, ukuran, dan bentuknya, kalau berbeda dari yang sudah
/// terpasang. `scale` jumlah piksel per titik.
pub fn place(window: HWND, panel: &Panel, scale: f32, clipped: &mut Clip) {
    let wanted = placed(panel, scale);
    if bounds(window) != Some(wanted) {
        arrange(window, Some(wanted), SWP_NOZORDER);
    }
    if let Some(area) = panel.area.map(|area| covering(area, scale))
        && *clipped != Some(area)
    {
        *clipped = Some(area);
        clip(window, area);
    }
}

/// Titik tengah tepi atasnya di layar.
pub fn middle(window: HWND) -> POINT {
    let RECT { left, top, right, .. } = bounds(window).unwrap_or_default();
    POINT { x: left + (right - left) / 2, y: top }
}

/// Tempat `panel` di layar, dalam piksel utuh.
fn placed(panel: &Panel, scale: f32) -> RECT {
    let [left, top] = [panel.corner.x, panel.corner.y].map(|at| at.round() as i32);
    let [width, height] = [panel.size.x, panel.size.y].map(|side| (side * scale).ceil().max(1.0) as i32);
    RECT { left, top, right: left + width, bottom: top + height }
}

fn bounds(window: HWND) -> Option<RECT> {
    let mut area = RECT::default();
    // Aman: hanya membaca letak jendela sendiri.
    unsafe { GetWindowRect(window, &mut area) }.is_ok().then_some(area)
}

/// Piksel-piksel yang tersentuh `area`: tepi kiri, atas, kanan, dan bawahnya.
fn covering(area: Rect, scale: f32) -> [i32; 4] {
    let [left, top] = [area.left(), area.top()].map(|at| (at * scale).floor() as i32);
    let [right, bottom] = [area.right(), area.bottom()].map(|at| (at * scale).ceil() as i32);
    [left, top, right, bottom]
}

fn arrange(window: HWND, place: Option<RECT>, how: SET_WINDOW_POS_FLAGS) {
    let RECT { left, top, right, bottom } = place.unwrap_or_default();
    let (width, height) = (right - left, bottom - top);
    // Aman: jendela sendiri, di utasnya sendiri. Kalau ditolak, jendelanya
    // tetap seperti sebelumnya.
    let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), left, top, width, height, how | SWP_NOACTIVATE) };
}

/// Di luar `area` jendelanya dianggap tidak ada, jadi kliknya sampai ke
/// jendela di belakangnya.
fn clip(window: HWND, [left, top, right, bottom]: [i32; 4]) {
    // Aman: bentuk yang berhasil dipasang menjadi milik Windows. Yang ditolak
    // dilepas lagi.
    unsafe {
        let shape = CreateRectRgn(left, top, right, bottom);
        if SetWindowRgn(window, Some(shape), false) == 0 {
            let _ = DeleteObject(shape.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{pos2, vec2};

    use super::*;

    #[test]
    fn a_panel_covers_whole_pixels() {
        let panel = Panel { corner: pos2(697.4, -300.0), size: vec2(420.0, 150.0), area: None };
        assert_eq!(placed(&panel, 1.25), RECT { left: 697, top: -300, right: 697 + 525, bottom: -300 + 188 });
        let area = Rect::from_min_max(pos2(115.0, 0.0), pos2(305.0, 34.0));
        assert_eq!(covering(area, 1.0), [115, 0, 305, 34]);
        assert_eq!(covering(area, 1.25), [143, 0, 382, 43]);
    }
}
