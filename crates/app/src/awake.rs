//! Menjaga layar tetap menyala selama liriknya memenuhi layar.
//!
//! Windows mematikan layar setelah tetikus dan papan ketik didiamkan beberapa
//! menit, padahal orang yang membaca lirik memang tidak menyentuh keduanya.

/// Permintaan ke Windows supaya layarnya tidak dimatikan.
#[derive(Default)]
pub struct Awake {
    asked: bool,
}

impl Awake {
    /// Meminta layarnya tetap menyala, atau melepas permintaan itu. Windows
    /// mengingatnya sampai diganti, jadi cukup dikirim saat berubah. Harus
    /// selalu dari utas yang sama.
    pub fn keep(&mut self, on: bool) {
        if std::mem::replace(&mut self.asked, on) != on {
            ask(on);
        }
    }
}

#[cfg(windows)]
fn ask(on: bool) {
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState};
    let state = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
    // Aman: hanya mengganti permintaan utas ini. Kalau ditolak, layarnya mati
    // seperti biasa.
    unsafe {
        SetThreadExecutionState(state);
    }
}

#[cfg(not(windows))]
fn ask(_on: bool) {}
