//! Jendela aplikasi, dan yang dijalankan di dalamnya.
//!
//! Yang dijalankan adalah satu [`Program`]. Selama tidak ada yang berubah,
//! tidak ada yang dijalankan sama sekali. Selama jendelanya disembunyikan atau
//! dikecilkan ke bilah tugas, hanya [`Program::logic`] yang jalan dan tidak
//! ada yang digambar. Jendela yang tertutup seluruhnya oleh jendela lain
//! digambar sesekali saja, untuk gambar kecilnya di bilah tugas.

use std::cell::Cell;
use std::fmt;

use egui::{Color32, Context, IconData, RawInput, Ui, ViewportBuilder};

/// Isi jendela.
pub trait Program {
    /// Pekerjaan yang tidak menggambar. Dijalankan di awal tiap bingkai, dan
    /// juga selama jendelanya tidak tampil.
    fn logic(&mut self, ctx: &Context, frame: &Frame);

    /// Menyusun satu bingkai. Hanya dipanggil kalau bingkainya digambar.
    fn ui(&mut self, ui: &mut Ui);

    /// Mengubah masukan sebelum dibaca egui. Dipakai program pemeriksa untuk
    /// mengeklik dan mengetik.
    fn input(&mut self, _ctx: &Context, _input: &mut RawInput) {}

    /// Warna jendela di belakang isinya.
    fn background(&self) -> Color32;

    /// Jendelanya baru saja disembunyikan. Yang hanya dibutuhkan untuk
    /// menggambar boleh dilepas.
    fn rest(&mut self) {}

    /// Jendelanya akan ditutup.
    fn closing(&mut self) {}
}

/// Yang bisa ditanyakan ke jendelanya.
pub struct Frame {
    window: isize,
    card: String,
    broken: Cell<bool>,
}

impl Frame {
    /// Pegangan jendelanya (HWND), untuk fungsi Windows.
    pub fn handle(&self) -> isize {
        self.window
    }

    /// Kartu grafis yang menggambarnya dan versi drivernya.
    pub fn graphics(&self) -> &str {
        &self.card
    }

    /// Menganggap kartu grafisnya terputus mulai bingkai ini. Untuk
    /// pemeriksaan.
    pub fn lose_graphics(&self) {
        self.broken.set(true);
    }
}

/// Jendela yang tidak bisa dibuka.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Kartu grafisnya tidak bisa dipakai.
    Graphics(String),
    /// Jendelanya sendiri tidak bisa dibuat.
    Window(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Graphics(detail) => write!(f, "kartu grafis tidak bisa dipakai: {detail}"),
            Error::Window(detail) => write!(f, "jendela tidak bisa dibuat: {detail}"),
        }
    }
}

impl std::error::Error for Error {}

/// Pengaturan jendela saat dibuka.
pub struct Options {
    pub viewport: ViewportBuilder,
    /// Ikonnya, menurut lebarnya dalam piksel.
    pub icon: fn(usize) -> IconData,
    /// Dipanggil kalau kartu grafisnya terputus, dengan keterangannya.
    /// Sesudah itu jendelanya tidak bisa digambar lagi.
    pub graphics_lost: fn(String),
}

/// Membuka jendela dan menjalankan program dari `create` sampai jendelanya
/// ditutup.
pub fn run<'a>(options: Options, create: impl FnOnce(&Context, &Frame) -> Box<dyn Program> + 'a) -> Result<(), Error> {
    #[cfg(windows)]
    return shell::run(options, Box::new(create));
    #[cfg(not(windows))]
    {
        let _ = (options, create);
        Err(Error::Window("jendela ini hanya ada untuk Windows".to_owned()))
    }
}

#[cfg(windows)]
mod shell;
