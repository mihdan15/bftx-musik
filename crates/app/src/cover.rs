//! Jendela lain di depan dan di belakang jendela ini.
//!
//! Jendela yang tertutup seluruhnya oleh jendela lain tidak perlu digambar.
//! Windows tidak memberi tahu kapan itu terjadi, jadi jendela-jendela di
//! atasnya dikurangkan satu per satu dari luas jendela ini. Yang dihitung hanya
//! jendela biasa yang tidak tembus pandang. Kalau ragu, jendelanya dianggap
//! terlihat.
//!
//! Panel yang selalu di depan mencari sebaliknya: jendela di belakangnya, dan
//! apakah jendela itu memenuhi layar.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWINDOWATTRIBUTE, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDNEXT, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetTopWindow, GetWindow, GetWindowLongW, IsIconic,
    IsWindowVisible, WINDOW_EX_STYLE, WINDOW_STYLE, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TRANSPARENT, WS_MAXIMIZE,
};

/// Jenis jendela Chrome, Edge, dan aplikasi yang dibuat dengan Electron.
const BROWSER: &str = "Chrome_WidgetWin_1";
/// Jenis jendela desktop dan gambar latarnya, yang selalu seluas layar.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];

/// Jendela lain yang diperiksa paling banyak. Urutannya bisa berganti selagi
/// dibaca, jadi harus ada batasnya.
const MOST: usize = 2000;

/// Benar kalau tidak ada bagian `window` yang terlihat, karena tertutup
/// jendela lain atau berada di desktop virtual lain.
pub fn covered(window: HWND) -> bool {
    if cloaked(window) {
        return true;
    }
    let Some(own) = bounds(window) else { return false };
    let mut open = vec![own];
    let mut other = window;
    for _ in 0..MOST {
        // Aman: hanya bertanya. Jendela yang sudah tutup dijawab kosong.
        let Ok(above) = (unsafe { GetWindow(other, GW_HWNDPREV) }) else { return false };
        other = above;
        if let Some(cover) = solid(above) {
            open = open.into_iter().flat_map(|area| without(area, cover)).collect();
            if open.is_empty() {
                return true;
            }
        }
    }
    false
}

/// Jendela paling depan di titik layar `at`, selain `panel`. Lapisan tembus
/// pandang di atas layar, seperti milik driver kartu grafis, dilewati.
pub fn behind(panel: HWND, at: POINT) -> Option<HWND> {
    // Aman: hanya bertanya. Jendela yang sudah tutup dijawab kosong.
    let mut next = unsafe { GetTopWindow(None) };
    for _ in 0..MOST {
        let window = next.ok()?;
        if window != panel && is_seen(window, at) {
            return Some(window);
        }
        // Aman: sama seperti di atas.
        next = unsafe { GetWindow(window, GW_HWNDNEXT) };
    }
    None
}

fn is_seen(window: HWND, at: POINT) -> bool {
    let (shown, _, extra) = about(window);
    let see_through = extra.contains(WS_EX_LAYERED) || extra.contains(WS_EX_TRANSPARENT);
    let holds = |area: RECT| (area.left..area.right).contains(&at.x) && (area.top..area.bottom).contains(&at.y);
    shown && !see_through && bounds(window).is_some_and(holds) && !cloaked(window)
}

/// `window` memenuhi seluruh layar yang memuat titik `at`, termasuk tempat
/// bilah tugasnya. Jendela yang dibesarkan biasa tidak dihitung, juga di layar
/// yang bilah tugasnya tersembunyi.
pub fn fills_screen(window: HWND, at: POINT) -> bool {
    let (_, style, _) = about(window);
    let enlarged = style.contains(WS_MAXIMIZE) && style.contains(WS_CAPTION);
    if enlarged || DESKTOP.iter().any(|kind| is_kind(window, kind)) {
        return false;
    }
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // Aman: hanya membaca susunan layar.
    let found = unsafe {
        let screen = MonitorFromPoint(at, MONITOR_DEFAULTTONULL);
        !screen.is_invalid() && GetMonitorInfoW(screen, &mut about).as_bool()
    };
    found && bounds(window).is_some_and(|area| without(about.rcMonitor, area).is_empty())
}

/// Tampil tidaknya `window`, dan sifat-sifatnya.
fn about(window: HWND) -> (bool, WINDOW_STYLE, WINDOW_EX_STYLE) {
    // Aman: hanya bertanya soal jendela orang lain.
    unsafe {
        let shown = IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool();
        let style = WINDOW_STYLE(GetWindowLongW(window, GWL_STYLE) as u32);
        (shown, style, WINDOW_EX_STYLE(GetWindowLongW(window, GWL_EXSTYLE) as u32))
    }
}

/// Luas `window` di layar, kalau yang di belakangnya pasti tidak terlihat.
fn solid(window: HWND) -> Option<RECT> {
    let (shown, style, extra) = about(window);
    let has = |mark: WINDOW_EX_STYLE| extra.contains(mark);
    // Tanda terakhir dipakai jendela yang menggambar dirinya sendiri. Sebagian
    // tembus pandang, tapi peramban yang punya judul tidak pernah.
    let see_through =
        has(WS_EX_LAYERED) || has(WS_EX_TRANSPARENT) || (has(WS_EX_NOREDIRECTIONBITMAP) && !is_kind(window, BROWSER));
    let usual = style.contains(WS_CAPTION) && !see_through;
    (shown && usual && !cloaked(window)).then(|| bounds(window)).flatten()
}

fn is_kind(window: HWND, kind: &str) -> bool {
    let mut name = [0; 64];
    // Aman: hanya bertanya nama jenis jendelanya.
    let length = unsafe { GetClassNameW(window, &mut name) }.max(0) as usize;
    kind.encode_utf16().eq(name[..length].iter().copied())
}

/// Jendelanya ada, tapi disembunyikan Windows. Misalnya karena berada di
/// desktop virtual lain.
fn cloaked(window: HWND) -> bool {
    ask::<u32>(window, DWMWA_CLOAKED).is_some_and(|why| why != 0)
}

/// Tepi jendela yang terlihat, dalam piksel layar, tanpa bayangannya.
fn bounds(window: HWND) -> Option<RECT> {
    ask::<RECT>(window, DWMWA_EXTENDED_FRAME_BOUNDS).filter(|area| area.left < area.right && area.top < area.bottom)
}

fn ask<T: Default>(window: HWND, what: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut answer = T::default();
    // Aman: `answer` seukuran jawaban yang diminta.
    unsafe { DwmGetWindowAttribute(window, what, (&raw mut answer).cast(), size_of::<T>() as u32) }.ok()?;
    Some(answer)
}

/// Bagian `area` yang tidak tertutup `cover`: paling banyak empat potong, di
/// atas, di bawah, di kiri, dan di kanannya.
fn without(area: RECT, cover: RECT) -> Vec<RECT> {
    let (left, right) = (area.left.max(cover.left), area.right.min(cover.right));
    let (top, bottom) = (area.top.max(cover.top), area.bottom.min(cover.bottom));
    if left >= right || top >= bottom {
        return vec![area];
    }
    let pieces = [
        RECT { bottom: top, ..area },
        RECT { top: bottom, ..area },
        RECT { left: area.left, top, right: left, bottom },
        RECT { left: right, top, right: area.right, bottom },
    ];
    pieces.into_iter().filter(|piece| piece.left < piece.right && piece.top < piece.bottom).collect()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SetWindowPos, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };
    use windows::core::w;

    use super::*;

    /// Apakah jendela bergaya `style` yang seluas layar utama dikenali sebagai
    /// aplikasi satu layar penuh. Jendelanya tidak punya gambar, jadi tidak
    /// terlihat, dan langsung ditutup lagi.
    fn over_the_screen(style: WINDOW_STYLE) -> bool {
        let extra = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        // Aman: jendelanya dibuat, ditanyai, dan ditutup di utas ini.
        unsafe {
            // Seperti aplikasinya: semua ukuran dalam piksel layar.
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            assert!(GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTONULL), &mut about).as_bool());
            let RECT { left, top, right, bottom } = about.rcMonitor;
            let (width, height) = (right - left, bottom - top);
            let window = CreateWindowExW(
                extra,
                w!("STATIC"),
                None,
                WS_POPUP | style,
                left,
                top,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .expect("jendelanya bisa dibuat");
            let how = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, how);
            let at = POINT { x: left + width / 2, y: top };
            let started = Instant::now();
            while behind(HWND::default(), at) != Some(window) && started.elapsed() < Duration::from_millis(300) {
                std::thread::sleep(Duration::from_millis(2));
            }
            let (front, fills) = (behind(HWND::default(), at), fills_screen(window, at));
            let below = behind(window, at);
            let _ = DestroyWindow(window);
            assert_eq!(front, Some(window), "yang paling depan");
            assert_ne!(below, Some(window), "yang dilewati tidak dihitung");
            fills
        }
    }

    #[test]
    fn a_window_over_the_whole_screen_is_noticed() {
        assert!(over_the_screen(WINDOW_STYLE::default()), "film atau permainan tanpa bingkai");
        assert!(!over_the_screen(WS_CAPTION | WS_MAXIMIZE), "jendela yang dibesarkan biasa");
    }

    const fn area(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    /// Yang masih terlihat dari `own` di bawah `covers`.
    fn seen(own: RECT, covers: &[RECT]) -> Vec<RECT> {
        covers.iter().fold(vec![own], |open, cover| open.into_iter().flat_map(|area| without(area, *cover)).collect())
    }

    #[test]
    fn a_window_is_covered_only_when_nothing_is_left() {
        let own = area(100, 100, 500, 400);
        // Jendela yang lebih besar, dan yang seukuran.
        assert_eq!(seen(own, &[area(0, 0, 1920, 1080)]), []);
        assert_eq!(seen(own, &[own]), []);
        // Dua jendela yang masing-masing menutup separuhnya.
        assert_eq!(seen(own, &[area(0, 0, 300, 900), area(300, 50, 700, 400)]), []);
        // Tersisa satu garis di antaranya.
        assert_eq!(seen(own, &[area(0, 0, 300, 900), area(301, 50, 700, 400)]), [area(300, 100, 301, 400)]);
        // Yang tidak bersinggungan tidak menutupi apa pun.
        assert_eq!(seen(own, &[area(500, 100, 900, 400), area(100, 0, 500, 100)]), [own]);
    }

    #[test]
    fn a_small_window_on_top_leaves_a_frame() {
        let left = seen(area(0, 0, 100, 100), &[area(40, 30, 60, 50)]);
        assert_eq!(
            left,
            [area(0, 0, 100, 30), area(0, 50, 100, 100), area(0, 30, 40, 50), area(60, 30, 100, 50)],
            "yang di atas, di bawah, di kiri, dan di kanan"
        );
        let size: i32 = left.iter().map(|area| (area.right - area.left) * (area.bottom - area.top)).sum();
        assert_eq!(size, 100 * 100 - 20 * 20);
    }
}
