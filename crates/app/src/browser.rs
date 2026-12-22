//! Membuka halaman web di peramban bawaan komputer ini.
//!
//! Kalau variabel lingkungan `BFTX_MUSIK_TAUTAN` berisi nama berkas, alamatnya
//! ditulis ke sana dan perambannya tidak dibuka. Dipakai pemeriksaan.

use std::io::Write as _;
use std::thread;

/// Berkas pengganti peramban.
pub const ENV_FILE: &str = "BFTX_MUSIK_TAUTAN";

/// Membuka halaman `address`. Hanya alamat https yang dibuka, karena lewat
/// jalan yang sama Windows juga membuka berkas dan menjalankan program.
pub fn open(address: &str) {
    if !is_page(address) {
        return;
    }
    if let Some(file) = std::env::var_os(ENV_FILE) {
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).create(true).open(file) {
            let _ = writeln!(file, "{address}");
        }
        return;
    }
    let address = address.to_owned();
    // Peramban yang belum jalan bisa lama terbukanya.
    let _ = thread::Builder::new().name("peramban".to_owned()).spawn(move || open_now(&address));
}

fn is_page(address: &str) -> bool {
    let odd = |letter: char| letter.is_whitespace() || letter.is_control() || letter == '"';
    address.strip_prefix("https://").is_some_and(|rest| !rest.is_empty() && !rest.contains(odd))
}

#[cfg(windows)]
fn open_now(address: &str) {
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    let address = HSTRING::from(address);
    let mut request = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Utasnya berakhir sesudah ini, jadi Windows diminta menuntaskannya
        // dulu.
        fMask: SEE_MASK_NOASYNC,
        lpVerb: w!("open"),
        lpFile: PCWSTR(address.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // Aman: alamatnya hidup sampai Windows selesai membukanya.
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        // Kalau tidak ada peramban, Windows sendiri yang memberi tahu.
        let _ = ShellExecuteExW(&mut request);
        if ready.is_ok() {
            CoUninitialize();
        }
    }
}

#[cfg(not(windows))]
fn open_now(address: &str) {
    eprintln!("Halaman yang dibuka: {address}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_are_opened() {
        for page in ["https://musik.bftx.site", "https://github.com/mihdan15/bftx-musik/releases?a=1#b"] {
            assert!(is_page(page), "{page}");
        }
        for other in [
            "",
            "https://",
            "http://musik.bftx.site",
            "musik.bftx.site",
            "C:\\Windows\\System32\\calc.exe",
            "file:///C:/Windows/System32/calc.exe",
            "https://musik.bftx.site\" --lain",
            "https://musik.bftx.site\n",
        ] {
            assert!(!is_page(other), "{other:?}");
        }
    }
}
