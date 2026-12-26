//! Jenis galat mesin.

use std::fmt;

/// Sebutan untuk berkas audio di [`Error::Status`].
pub(crate) const AUDIO_FILE: &str = "berkas audio";

/// Galat yang bisa muncul dari mesin.
#[derive(Debug)]
pub enum Error {
    /// Permintaan jaringan gagal sebelum ada jawaban yang bisa dibaca.
    Network(String),
    /// Server menjawab dengan status HTTP yang tidak diharapkan.
    Status { code: u16, what: &'static str },
    /// Bentuk jawaban server tidak dikenal.
    Parse(String),
    /// YouTube tidak mengizinkan lagu ini diputar.
    Unplayable { status: String, reason: String },
    /// Jawaban tidak memuat format audio yang bisa didekode.
    NoAudioFormat,
    /// ID lagu tidak berbentuk ID video YouTube.
    BadVideoId(String),
    /// yt-dlp tidak ada atau gagal dijalankan.
    YtDlp(String),
    /// Berkas audio tidak bisa dibaca atau didekode.
    Decode(String),
    /// Perangkat suara tidak bisa dibuka.
    Output(String),
    /// YouTube tidak mengenali sesi akun Google: belum masuk, sesinya
    /// sudah berakhir, atau pengguna mengeluarkan perangkat ini dari akunnya.
    SignedOut,
    /// Galat baca tulis.
    Io(std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Network(msg) => write!(f, "jaringan gagal: {msg}"),
            Error::Status { code, what } => write!(f, "server menjawab {code} untuk {what}"),
            Error::Parse(msg) => write!(f, "jawaban server tidak dikenal: {msg}"),
            Error::Unplayable { status, reason } if reason.is_empty() => {
                write!(f, "lagu tidak bisa diputar ({status})")
            }
            Error::Unplayable { status, reason } => {
                write!(f, "lagu tidak bisa diputar ({status}): {reason}")
            }
            Error::NoAudioFormat => write!(f, "tidak ada format audio yang bisa diputar"),
            Error::BadVideoId(id) => write!(f, "ID lagu tidak sah: {id}"),
            Error::YtDlp(msg) => write!(f, "yt-dlp gagal: {msg}"),
            Error::Decode(msg) => write!(f, "audio tidak bisa didekode: {msg}"),
            Error::Output(msg) => write!(f, "perangkat suara gagal dibuka: {msg}"),
            Error::SignedOut => write!(f, "YouTube tidak mengenali sesi akun Google ini"),
            Error::Io(err) => write!(f, "galat baca tulis: {err}"),
        }
    }
}

impl Error {
    /// Mencoba lagi bisa menolong: jaringannya tersendat, servernya sedang
    /// sibuk, atau alamat audionya kedaluwarsa.
    pub fn may_pass(&self) -> bool {
        match self {
            Error::Network(_) | Error::Io(_) => true,
            Error::Status { code, what } => matches!(code, 408 | 500..=599) || (*code == 403 && *what == AUDIO_FILE),
            _ => false,
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Error::Io(err)
    }
}

impl From<ureq::Error> for Error {
    fn from(err: ureq::Error) -> Self {
        Error::Network(err.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Error::Parse(err.to_string())
    }
}
