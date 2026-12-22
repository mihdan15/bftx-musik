//! Pesan yang berdiri sendiri, tanpa jendela aplikasi.
//!
//! Dipakai saat jendela aplikasinya tidak ada: gagal dibuka, berhenti
//! mendadak, atau dipegang aplikasi lain yang tidak menjawab. Pesannya
//! digambar Windows sendiri, jadi tetap muncul walaupun kartu grafisnya
//! bermasalah.
//!
//! Kalau variabel lingkungan `BFTX_MUSIK_PESAN` berisi nama berkas, pesannya
//! ditulis ke sana dan dianggap ditutup. Dipakai pengujian.

use std::io::Write as _;

/// Isi sebuah pesan.
#[derive(Debug, Clone, Copy)]
pub struct Message<'a> {
    pub title: &'a str,
    pub text: &'a str,
    /// Tombol dari kiri ke kanan. Yang pertama tombol bawaan.
    pub buttons: &'a [&'a str],
}

/// Menampilkan `message` dan menunggu jawabannya: urutan tombol yang ditekan,
/// atau kosong kalau pesannya ditutup.
pub fn tell(message: &Message) -> Option<usize> {
    tell_with(message, None, |_| false)
}

/// Seperti [`tell`]. Pesannya tetap terbuka setelah tombol yang `stays`-nya
/// benar ditekan. `place` memindahkannya ke titik itu di layar, untuk
/// pemeriksaan.
pub fn tell_with(message: &Message, place: Option<[i32; 2]>, stays: impl Fn(usize) -> bool) -> Option<usize> {
    if let Some(file) = std::env::var_os("BFTX_MUSIK_PESAN") {
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).create(true).open(file) {
            let _ = writeln!(file, "{}\n{}\n[{}]", message.title, message.text, message.buttons.join("] ["));
        }
        return None;
    }
    #[cfg(windows)]
    {
        native::show(message, place, &stays)
    }
    #[cfg(not(windows))]
    {
        let _ = (place, stays);
        eprintln!("{}\n{}", message.title, message.text);
        None
    }
}

#[cfg(windows)]
mod native {
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, S_FALSE, S_OK, WPARAM};
    use windows::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows::Win32::UI::Controls::{
        TASKDIALOG_BUTTON, TASKDIALOG_FLAGS, TASKDIALOG_NOTIFICATIONS, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0,
        TDF_ALLOW_DIALOG_CANCELLATION, TDF_USE_HICON_MAIN, TDN_BUTTON_CLICKED, TDN_CREATED,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, HICON, IDOK, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, MB_ICONWARNING, MB_OK, MB_OKCANCEL,
        MB_SETFOREGROUND, MessageBoxW, SM_CXICON, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
        SetWindowPos,
    };
    use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, s, w};

    use super::Message;
    use crate::NAME;
    use crate::identity::ICON;

    /// Nomor tombol pertama. Nomor di bawahnya dipakai Windows, misalnya untuk
    /// pesan yang ditutup.
    const FIRST: i32 = 100;

    /// `TaskDialogIndirect` diambil saat dipakai, bukan saat program dimuat.
    /// Fungsi itu hanya ada di comctl32 versi 6, yang dipilih lewat manifes
    /// `bftx-musik.exe`. Contoh dan uji tidak punya manifes itu.
    type TaskDialogIndirect =
        unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

    struct Manner<'a> {
        place: Option<[i32; 2]>,
        stays: &'a dyn Fn(usize) -> bool,
    }

    pub fn show(message: &Message, place: Option<[i32; 2]>, stays: &dyn Fn(usize) -> bool) -> Option<usize> {
        match task_dialog(message, &Manner { place, stays }) {
            Some(pressed) => usize::try_from(pressed - FIRST).ok().filter(|index| *index < message.buttons.len()),
            None => message_box(message),
        }
    }

    /// Nomor tombol yang ditekan. Kosong kalau pesannya tidak bisa tampil.
    fn task_dialog(message: &Message, manner: &Manner) -> Option<i32> {
        let title = HSTRING::from(message.title);
        let text = HSTRING::from(message.text);
        let labels: Vec<HSTRING> = message.buttons.iter().map(|label| HSTRING::from(*label)).collect();
        let buttons: Vec<TASKDIALOG_BUTTON> = (FIRST..)
            .zip(&labels)
            .map(|(id, label)| TASKDIALOG_BUTTON { nButtonID: id, pszButtonText: PCWSTR(label.as_ptr()) })
            .collect();
        // Aman: semua teks, tombol, dan `manner` hidup sampai pesannya
        // ditutup, karena TaskDialogIndirect baru kembali setelah itu.
        unsafe {
            let library = LoadLibraryExW(w!("comctl32.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let function = GetProcAddress(library, s!("TaskDialogIndirect"))?;
            let function = std::mem::transmute::<unsafe extern "system" fn() -> isize, TaskDialogIndirect>(function);
            let icon = app_icon();
            let with_icon = if icon.is_some() { TDF_USE_HICON_MAIN } else { TASKDIALOG_FLAGS::default() };
            let config = TASKDIALOGCONFIG {
                cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
                dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | with_icon,
                pszWindowTitle: w!("BFTX Musik"),
                Anonymous1: TASKDIALOGCONFIG_0 { hMainIcon: icon.unwrap_or_default() },
                pszMainInstruction: PCWSTR(title.as_ptr()),
                pszContent: PCWSTR(text.as_ptr()),
                cButtons: buttons.len() as u32,
                pButtons: buttons.as_ptr(),
                nDefaultButton: FIRST,
                pfCallback: Some(happened),
                lpCallbackData: manner as *const Manner as isize,
                ..Default::default()
            };
            let mut pressed = 0;
            function(&config, &mut pressed, std::ptr::null_mut(), std::ptr::null_mut()).is_ok().then_some(pressed)
        }
    }

    /// Dipanggil Windows selama pesannya terbuka. `S_FALSE` menahan pesannya
    /// tetap terbuka.
    unsafe extern "system" fn happened(
        window: HWND,
        what: TASKDIALOG_NOTIFICATIONS,
        wparam: WPARAM,
        _lparam: LPARAM,
        data: isize,
    ) -> HRESULT {
        // Aman: `data` penunjuk ke `Manner` yang hidup selama pesannya terbuka.
        let manner = unsafe { &*(data as *const Manner) };
        if what == TDN_CREATED {
            // Aman: jendela pesan ini sendiri.
            unsafe {
                match manner.place {
                    Some([x, y]) => {
                        let _ = SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                    None => {
                        let _ = SetForegroundWindow(window);
                    }
                }
            }
        } else if what == TDN_BUTTON_CLICKED
            && let Ok(index) = usize::try_from(wparam.0 as i32 - FIRST)
            && (manner.stays)(index)
        {
            return S_FALSE;
        }
        S_OK
    }

    /// Ikon aplikasi dari `bftx-musik.exe`, seukuran ikon pesan. Kosong di
    /// contoh dan uji, yang tidak punya ikon.
    fn app_icon() -> Option<HICON> {
        // Aman: hanya membaca ikon dari program ini. Ikonnya dipakai sampai
        // proses ini berakhir.
        unsafe {
            let program = HINSTANCE(GetModuleHandleW(None).ok()?.0);
            let side = GetSystemMetrics(SM_CXICON);
            let number = PCWSTR(usize::from(ICON) as *const u16);
            let icon = LoadImageW(Some(program), number, IMAGE_ICON, side, side, LR_DEFAULTCOLOR);
            icon.ok().map(|icon| HICON(icon.0))
        }
    }

    /// Pesan yang lebih sederhana, kalau yang di atas tidak bisa tampil.
    /// Tombolnya hanya OK dan Batal, jadi kegunaannya disebut di pesannya.
    fn message_box(message: &Message) -> Option<usize> {
        let mut text = format!("{}\n\n{}", message.title, message.text);
        let mut style = MB_ICONWARNING | MB_SETFOREGROUND | MB_OK;
        if let [action, _, ..] = message.buttons {
            text.push_str(&format!("\n\nOK: {action}."));
            style |= MB_OKCANCEL;
        }
        // Aman: teksnya hidup selama panggilan ini.
        let pressed = unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(NAME), style) };
        (pressed == IDOK && message.buttons.len() > 1).then_some(0)
    }
}
