//! Ikon di baki sistem Windows, di dekat jam.
//!
//! Klik ikonnya membuka jendela lagi. Klik kanan membuka menu: buka jendela,
//! putar atau jeda, lagu berikutnya, lagu sebelumnya, dan keluar. Windows
//! mengirim klik itu ke jendela tersembunyi milik ikon ini, di utas yang sama
//! dengan jendela aplikasi. Perintahnya diteruskan lewat saluran dan dibaca
//! aplikasi di bingkai berikutnya, juga selama jendela aplikasi disembunyikan.

use std::sync::mpsc::{self, Receiver};

/// Yang dipilih dari ikon baki.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    /// Tampilkan jendela lagi.
    Show,
    TogglePause,
    Next,
    Previous,
    /// Tutup aplikasi sungguhan.
    Quit,
}

/// Nomor tiap pilihan di menu ikon baki.
const MENU: [(usize, TrayCommand); 5] = [
    (1, TrayCommand::Show),
    (2, TrayCommand::TogglePause),
    (3, TrayCommand::Next),
    (4, TrayCommand::Previous),
    (5, TrayCommand::Quit),
];

/// Perintah untuk nomor pilihan menu `id`.
fn menu_command(id: usize) -> Option<TrayCommand> {
    MENU.iter().find(|(number, _)| *number == id).map(|(_, command)| *command)
}

/// Nomor pilihan menu untuk `command`.
pub fn menu_id(command: TrayCommand) -> usize {
    MENU.iter().find(|(_, known)| *known == command).map_or(0, |(number, _)| *number)
}

/// Teks dalam UTF-16 untuk kolom berukuran `N`, dipotong supaya muat
/// bersama penutupnya.
fn utf16_field<const N: usize>(text: &str) -> [u16; N] {
    let mut field = [0u16; N];
    for (slot, unit) in field.iter_mut().take(N - 1).zip(text.encode_utf16()) {
        *slot = unit;
    }
    field
}

/// Sisi ikon baki dalam piksel, menurut skala layar. Ikon yang digambar
/// seukuran ini tidak dikecilkan lagi oleh Windows.
pub fn icon_side() -> usize {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSMICON};
        // Aman: hanya membaca ukuran dari Windows.
        let side = unsafe { GetSystemMetrics(SM_CXSMICON) };
        usize::try_from(side).unwrap_or_default().clamp(16, 256)
    }
    #[cfg(not(windows))]
    16
}

pub struct Tray {
    commands: Receiver<TrayCommand>,
    #[cfg(windows)]
    inner: windows_tray::Inner,
}

impl Tray {
    /// Pilihan yang dibuat sejak bingkai lalu.
    pub fn commands(&self) -> Vec<TrayCommand> {
        self.commands.try_iter().collect()
    }
}

#[cfg(not(windows))]
impl Tray {
    pub fn create(
        _icon: &eframe::egui::IconData,
        _tip: &str,
        _wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Tray, String> {
        Err("ikon baki hanya ada di Windows".to_owned())
    }

    pub fn set_tip(&mut self, _tip: &str) {}

    pub fn set_playing(&mut self, _playing: bool) {}

    pub fn notify(&mut self, _title: &str, _text: &str) {}

    pub fn window(&self) -> isize {
        0
    }
}

#[cfg(windows)]
impl Tray {
    /// Memasang ikon `icon` di baki sistem dengan keterangan `tip`. `wake`
    /// dipanggil tiap ada pilihan, supaya aplikasi segera membacanya.
    pub fn create(
        icon: &eframe::egui::IconData,
        tip: &str,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Tray, String> {
        let (sender, commands) = mpsc::channel();
        let inner = windows_tray::Inner::create(icon, tip, sender, Box::new(wake)).map_err(|err| err.message())?;
        Ok(Tray { commands, inner })
    }

    /// Mengganti keterangan yang muncul saat ikonnya ditunjuk.
    pub fn set_tip(&mut self, tip: &str) {
        self.inner.set_tip(tip);
    }

    /// Menu berisi "Jeda" selama lagu berjalan, "Putar" selain itu.
    pub fn set_playing(&mut self, playing: bool) {
        self.inner.set_playing(playing);
    }

    /// Pemberitahuan singkat dari ikon baki.
    pub fn notify(&mut self, title: &str, text: &str) {
        self.inner.notify(title, text);
    }

    /// Jendela tersembunyi milik ikon ini (HWND), untuk pemeriksaan.
    pub fn window(&self) -> isize {
        self.inner.window()
    }
}

/// Melepas ikon baki yang masih terpasang, dari utas mana pun. Dipakai saat
/// aplikasinya berhenti mendadak, supaya ikonnya tidak tertinggal.
pub fn remove_installed() {
    #[cfg(windows)]
    windows_tray::remove_installed();
}

#[cfg(windows)]
mod windows_tray {
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicPtr, Ordering};
    use std::sync::mpsc::Sender;

    use eframe::egui::IconData;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_BITFIELDS, BITMAPINFO, BITMAPV5HEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject, GetDC,
        HGDIOBJ, ReleaseDC,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
        DestroyWindow, GWLP_USERDATA, GetCursorPos, GetWindowLongPtrW, HICON, ICONINFO, MF_SEPARATOR, MF_STRING,
        PostMessageW, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem,
        SetWindowLongPtrW, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_COMMAND,
        WM_CONTEXTMENU, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };
    use windows::core::{BOOL, HSTRING, PCWSTR, w};

    use super::{TrayCommand, menu_command, menu_id, utf16_field};

    /// Pesan yang dikirim Windows ke jendela ikon saat ikonnya diklik.
    const CALLBACK: u32 = WM_APP + 1;
    /// Versi 0.4.0 dan sebelumnya memakai `BftxMusikBaki`. Namanya berbeda
    /// supaya `single` mengenali versi lama yang masih berjalan.
    const CLASS: PCWSTR = w!("BftxMusikIkonBaki");

    /// Nomor ikon di jendelanya.
    const ICON: u32 = 1;

    /// Jendela ikon yang sedang terpasang.
    static INSTALLED: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

    pub fn remove_installed() {
        let window = INSTALLED.swap(null_mut(), Ordering::SeqCst);
        if window.is_null() {
            return;
        }
        let size = size_of::<NOTIFYICONDATAW>() as u32;
        let data = NOTIFYICONDATAW { cbSize: size, hWnd: HWND(window), uID: ICON, ..Default::default() };
        // Aman: ikonnya dikenali dari jendela dan nomornya saja.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
    }

    /// Keadaan yang dibaca prosedur jendela ikon.
    struct State {
        sender: Sender<TrayCommand>,
        wake: Box<dyn Fn() + Send + Sync>,
        /// Lagu sedang berjalan, untuk tulisan Putar atau Jeda di menu.
        playing: Cell<bool>,
        /// Pesan yang dikirim Windows setelah bilah tugas dibuat ulang,
        /// misalnya setelah Explorer dimulai ulang.
        taskbar_created: u32,
        /// Data ikon, untuk memasangnya lagi setelah bilah tugas dibuat ulang.
        data: Cell<NOTIFYICONDATAW>,
    }

    impl State {
        fn send(&self, command: TrayCommand) {
            let _ = self.sender.send(command);
            (self.wake)();
        }
    }

    pub struct Inner {
        window: HWND,
        icon: HICON,
        state: Box<State>,
    }

    impl Inner {
        pub fn create(
            icon: &IconData,
            tip: &str,
            sender: Sender<TrayCommand>,
            wake: Box<dyn Fn() + Send + Sync>,
        ) -> windows::core::Result<Inner> {
            // Aman: semua panggilan Windows di sini memakai pegangan yang baru
            // dibuat di fungsi ini, dan `state` hidup selama jendelanya.
            unsafe {
                let instance = GetModuleHandleW(None)?.into();
                let class = WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: instance,
                    lpszClassName: CLASS,
                    ..Default::default()
                };
                // Gagal kalau kelasnya sudah terdaftar dari ikon sebelumnya.
                // Itu tidak apa-apa.
                RegisterClassW(&class);
                let window = CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    CLASS,
                    w!("BFTX Musik"),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(instance),
                    None,
                )?;
                let icon = match make_icon(icon) {
                    Ok(icon) => icon,
                    Err(err) => {
                        let _ = DestroyWindow(window);
                        return Err(err);
                    }
                };

                let mut data = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: window,
                    uID: ICON,
                    uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                    uCallbackMessage: CALLBACK,
                    hIcon: icon,
                    ..Default::default()
                };
                data.szTip = utf16_field(tip);
                let state = Box::new(State {
                    sender,
                    wake,
                    playing: Cell::new(false),
                    taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                    data: Cell::new(data),
                });
                SetWindowLongPtrW(window, GWLP_USERDATA, &*state as *const State as isize);
                if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                    SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                    let _ = DestroyWindow(window);
                    let _ = DestroyIcon(icon);
                    return Err(windows::core::Error::from_thread());
                }
                INSTALLED.store(window.0, Ordering::SeqCst);
                Ok(Inner { window, icon, state })
            }
        }

        pub fn set_tip(&mut self, tip: &str) {
            let mut data = self.state.data.get();
            data.szTip = utf16_field(tip);
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            self.state.data.set(data);
            // Aman: data menunjuk jendela dan ikon milik ikon baki ini.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            }
        }

        pub fn set_playing(&mut self, playing: bool) {
            self.state.playing.set(playing);
        }

        pub fn notify(&mut self, title: &str, text: &str) {
            let mut data = self.state.data.get();
            data.uFlags = NIF_INFO;
            data.szInfoTitle = utf16_field(title);
            data.szInfo = utf16_field(text);
            data.dwInfoFlags = NIIF_INFO;
            // Aman: sama seperti `set_tip`.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            }
        }

        pub fn window(&self) -> isize {
            self.window.0 as isize
        }
    }

    impl Drop for Inner {
        fn drop(&mut self) {
            INSTALLED.store(null_mut(), Ordering::SeqCst);
            let data = self.state.data.get();
            // Aman: ikon, jendela, dan gambar ikon ini milik `Inner` dan belum
            // dilepas. Penunjuk keadaan dicabut sebelum jendelanya ditutup.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.window);
                let _ = DestroyIcon(self.icon);
            }
        }
    }

    /// Prosedur jendela ikon: klik ikon, pilihan menu, dan bilah tugas yang
    /// dibuat ulang.
    unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // Aman: nilai ini penunjuk ke `State` milik `Inner`, atau nol sebelum
        // diisi dan setelah dicabut.
        let state = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const State).as_ref() };
        let Some(state) = state else {
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        };
        match message {
            CALLBACK => {
                match lparam.0 as u32 {
                    WM_LBUTTONUP => state.send(TrayCommand::Show),
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(window, state),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                if let Some(command) = menu_command(wparam.0 & 0xFFFF) {
                    state.send(command);
                }
                LRESULT(0)
            }
            _ if message == state.taskbar_created && state.taskbar_created != 0 => {
                let data = state.data.get();
                // Aman: data ikon ini, dipasang lagi di bilah tugas yang baru.
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_ADD, &data);
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }

    /// Menu klik kanan di posisi tetikus. Pilihannya datang sebagai
    /// `WM_COMMAND` ke jendela ikon.
    fn show_menu(window: HWND, state: &State) {
        let items: [(TrayCommand, &str); 5] = [
            (TrayCommand::Show, "Buka BFTX Musik"),
            (TrayCommand::TogglePause, if state.playing.get() { "Jeda" } else { "Putar" }),
            (TrayCommand::Next, "Lagu berikutnya"),
            (TrayCommand::Previous, "Lagu sebelumnya"),
            (TrayCommand::Quit, "Keluar"),
        ];
        // Aman: menu dibuat, dipakai, dan dilepas di sini.
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            for (command, label) in items {
                if command == TrayCommand::Quit {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
                let _ = AppendMenuW(menu, MF_STRING, menu_id(command), &HSTRING::from(label));
                if command == TrayCommand::Show {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
            }
            let _ = SetMenuDefaultItem(menu, menu_id(TrayCommand::Show) as u32, 0);
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            // Menu ikon baki baru tertutup sendiri saat klik di luar menu
            // kalau jendelanya di depan.
            let _ = SetForegroundWindow(window);
            let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, point.x, point.y, None, window, None);
            let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
    }

    /// Ikon Windows dari gambar RGBA, dengan tembus pandang per piksel.
    fn make_icon(icon: &IconData) -> windows::core::Result<HICON> {
        let (width, height) = (icon.width as i32, icon.height as i32);
        let header = BITMAPV5HEADER {
            bV5Size: size_of::<BITMAPV5HEADER>() as u32,
            bV5Width: width,
            // Tinggi negatif: baris pertama di atas.
            bV5Height: -height,
            bV5Planes: 1,
            bV5BitCount: 32,
            bV5Compression: BI_BITFIELDS,
            bV5RedMask: 0x00FF_0000,
            bV5GreenMask: 0x0000_FF00,
            bV5BlueMask: 0x0000_00FF,
            bV5AlphaMask: 0xFF00_0000,
            ..Default::default()
        };
        // Aman: gambar warna ditulis tepat selebar dan setinggi yang dipesan,
        // dan semua gambar sementara dilepas sebelum kembali.
        unsafe {
            let screen = GetDC(None);
            let mut bits = std::ptr::null_mut();
            let color = CreateDIBSection(
                Some(screen),
                &header as *const BITMAPV5HEADER as *const BITMAPINFO,
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            );
            ReleaseDC(None, screen);
            let color = color?;
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, icon.rgba.len());
            for (target, source) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(icon.rgba.as_chunks::<4>().0) {
                *target = [source[2], source[1], source[0], source[3]];
            }
            let mask = CreateBitmap(width, height, 1, 1, None);
            let info = ICONINFO { fIcon: BOOL(1), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let made = CreateIconIndirect(&info);
            let _ = DeleteObject(HGDIOBJ(color.0));
            let _ = DeleteObject(HGDIOBJ(mask.0));
            made
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_numbers_map_both_ways() {
        for command in
            [TrayCommand::Show, TrayCommand::TogglePause, TrayCommand::Next, TrayCommand::Previous, TrayCommand::Quit]
        {
            assert_eq!(menu_command(menu_id(command)), Some(command));
        }
        assert_eq!(menu_command(0), None);
        assert_eq!(menu_command(99), None);
    }

    #[test]
    fn text_fields_are_cut_to_fit() {
        let field: [u16; 8] = utf16_field("Judul lagu yang panjang");
        assert_eq!(String::from_utf16_lossy(&field[..7]), "Judul l");
        assert_eq!(field[7], 0, "selalu ada penutup");
        let short: [u16; 8] = utf16_field("Hai");
        assert_eq!(&short[..4], &[u16::from(b'H'), u16::from(b'a'), u16::from(b'i'), 0]);
    }
}
