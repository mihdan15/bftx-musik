//! Kapan panelnya perlu menyingkir.
//!
//! Ada dua saat. Yang pertama selama aplikasi di belakangnya memenuhi layar,
//! misalnya film atau permainan. Yang kedua selama sebuah jendela diseret:
//! Windows 11 menaruh pilihan tata letaknya di tengah tepi atas layar, tepat di
//! tempat panelnya.
//!
//! Windows mengabari kalau jendela yang dipakai berganti, dan kalau ada jendela
//! yang mulai atau selesai diseret. Aplikasi yang memenuhi layar tanpa berganti
//! jendela, seperti video di peramban, tidak dikabarkan. Karena itu layarnya
//! juga diperiksa sendiri tiap [`EVERY`].

use std::cell::{Cell, RefCell};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZESTART, GUI_INMOVESIZE, GUITHREADINFO,
    GetGUIThreadInfo, GetWindowThreadProcessId, WINEVENT_OUTOFCONTEXT,
};

use crate::cover;

/// Seberapa sering layarnya diperiksa.
pub const EVERY: Duration = Duration::from_secs(1);

type Tell = Box<dyn Fn()>;

thread_local! {
    /// Yang dikabari. Windows memanggil [`heard`] di utas pemasangnya, tanpa
    /// keterangan apa pun dari yang memasang.
    static TELL: RefCell<Option<Tell>> = const { RefCell::new(None) };
    /// Jendela yang sedang diseret.
    static DRAGGED: Cell<Option<HWND>> = const { Cell::new(None) };
}

/// Pengamat jendela lain, selama panelnya dipakai.
pub struct Lookout {
    hooks: Vec<HWINEVENTHOOK>,
}

impl Lookout {
    /// `tell` dipanggil di utas ini tiap kali ada yang mungkin mengubah
    /// jawaban [`Lookout::aside`].
    pub fn new(tell: impl Fn() + 'static) -> Lookout {
        TELL.set(Some(Box::new(tell)));
        DRAGGED.set(None);
        let wanted = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
        ];
        // Aman: [`heard`] hidup selama programnya, dan dipanggil di utas ini.
        let hook =
            |(first, last)| unsafe { SetWinEventHook(first, last, None, Some(heard), 0, 0, WINEVENT_OUTOFCONTEXT) };
        // Kalau ditolak, tinggal pemeriksaan sendiri tiap [`EVERY`].
        Lookout { hooks: wanted.into_iter().map(hook).filter(|hook| !hook.is_invalid()).collect() }
    }

    /// Panel `panel`, yang tempatnya di titik layar `at`, perlu menyingkir.
    pub fn aside(&self, panel: HWND, at: POINT) -> bool {
        let dragged = DRAGGED.get().is_some_and(is_dragged);
        if !dragged {
            DRAGGED.set(None);
        }
        dragged || cover::behind(panel, at).is_some_and(|window| cover::fills_screen(window, at))
    }
}

impl Drop for Lookout {
    fn drop(&mut self) {
        for hook in self.hooks.drain(..) {
            // Aman: dipasang oleh utas yang sama.
            let _ = unsafe { UnhookWinEvent(hook) };
        }
        TELL.set(None);
    }
}

extern "system" fn heard(_: HWINEVENTHOOK, event: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    match event {
        EVENT_SYSTEM_MOVESIZESTART => DRAGGED.set(Some(window)),
        EVENT_SYSTEM_MOVESIZEEND => DRAGGED.set(None),
        _ => {}
    }
    TELL.with_borrow(|tell| {
        if let Some(tell) = tell {
            tell();
        }
    });
}

/// `window` masih diseret. Aplikasinya bisa saja mati di tengah jalan tanpa
/// kabar.
fn is_dragged(window: HWND) -> bool {
    let mut about = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // Aman: hanya bertanya. Jendela yang sudah tutup dijawab nol.
    unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        thread != 0 && GetGUIThreadInfo(thread, &mut about).is_ok() && about.flags.contains(GUI_INMOVESIZE)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Instant;

    use windows::Win32::UI::Accessibility::NotifyWinEvent;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
        QS_ALLINPUT, WINDOW_EX_STYLE, WS_POPUP,
    };
    use windows::core::w;

    use super::*;

    /// Kabar dari jendela lain langsung membangunkan utas yang sedang menunggu
    /// dengan cara winit menunggu, tanpa menunggu pemeriksaan berikutnya.
    #[test]
    fn other_windows_wake_the_waiting_thread() {
        let told = Rc::new(Cell::new(0));
        let count = Rc::clone(&told);
        let lookout = Lookout::new(move || count.set(count.get() + 1));
        assert_eq!(lookout.hooks.len(), 2, "Windows menerima kedua pengamatnya");
        let other = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(80));
            // Aman: jendela kecil yang tidak pernah tampil, dibuat dan ditutup
            // di utas ini.
            unsafe {
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    w!("STATIC"),
                    None,
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("jendelanya bisa dibuat");
                let at = Instant::now();
                NotifyWinEvent(EVENT_SYSTEM_MOVESIZEEND, window, 0, 0);
                std::thread::sleep(Duration::from_millis(400));
                let _ = DestroyWindow(window);
                at
            }
        });
        let started = Instant::now();
        while told.get() == 0 && started.elapsed() < Duration::from_secs(5) {
            // Aman: hanya menunggu dan menjalankan pesan utas ini sendiri.
            unsafe {
                MsgWaitForMultipleObjectsEx(None, 5000, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {}
            }
        }
        let heard = Instant::now();
        let sent = other.join().unwrap();
        assert!(told.get() > 0, "kabarnya tidak sampai");
        assert!(heard - sent < Duration::from_millis(300), "sampainya sesudah {:?}", heard - sent);
    }
}
