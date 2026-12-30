//! Yang baru di tiap versi, ditampilkan sekali sesudah aplikasinya diperbarui.
//!
//! Sebelum versi baru dirilis, perubahannya ditulis paling atas di
//! [`RELEASES`]. Yang ditulis hanya yang terlihat atau terasa pengguna, dan
//! kalimatnya menyebut di mana menemukannya.

use crate::update::is_newer;

/// Gambar di samping sebuah perubahan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Offline,
    Mini,
    Lyrics,
    Queue,
    Related,
    Home,
}

impl Mark {
    /// Namanya untuk aplikasi Android.
    pub fn key(self) -> &'static str {
        match self {
            Mark::Offline => "offline",
            Mark::Mini => "mini",
            Mark::Lyrics => "lyrics",
            Mark::Queue => "queue",
            Mark::Related => "related",
            Mark::Home => "home",
        }
    }
}

/// Satu perubahan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    pub mark: Mark,
    pub title: &'static str,
    pub text: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Android,
}

/// Yang baru di satu versi, untuk satu jenis perangkat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct News {
    pub version: &'static str,
    pub changes: &'static [Change],
}

struct Release {
    version: &'static str,
    windows: &'static [Change],
    android: &'static [Change],
}

const OFFLINE: Change = Change {
    mark: Mark::Offline,
    title: "Simpan offline",
    text: "Tombolnya di samping tanda hati. Lagu yang disimpan ada di Koleksi dan bisa diputar tanpa internet.",
};

const RELATED: Change = Change {
    mark: Mark::Related,
    title: "Terkait",
    text: "Tab baru di samping Antrean, di halaman Sedang diputar. Isinya lagu yang mirip dan penyanyi serupa.",
};

/// Yang terbaru lebih dulu.
const RELEASES: &[Release] = &[
    Release {
        version: "0.9.0",
        windows: &[
            RELATED,
            Change {
                mark: Mark::Home,
                title: "Kembali ke Beranda",
                text: "Klik lagu di kiri bawah membuka Sedang diputar. Klik sekali lagi untuk kembali ke Beranda.",
            },
        ],
        android: &[RELATED],
    },
    Release {
        version: "0.8.0",
        windows: &[
            OFFLINE,
            Change {
                mark: Mark::Mini,
                title: "Panel atas",
                text: "Mini player bisa menempel di tepi atas layar. Bentuknya dipilih di Pengaturan, bagian Mini player.",
            },
            Change {
                mark: Mark::Lyrics,
                title: "Lirik di mini player",
                text: "Baris yang tidak muat sekarang tampil bergantian.",
            },
        ],
        android: &[
            OFFLINE,
            Change {
                mark: Mark::Queue,
                title: "Antrean",
                text: "Sesudah acak ditekan, daftarnya langsung menampilkan lagu yang sedang diputar.",
            },
        ],
    },
];

/// Yang baru di versi-versi sesudah `seen` sampai versi `running`, yang terbaru
/// lebih dulu. `seen` versi yang terakhir dibuka, kosong kalau tidak diketahui.
pub fn since(seen: Option<&str>, running: &str, platform: Platform) -> Vec<News> {
    RELEASES
        .iter()
        .filter(|release| {
            !is_newer(release.version, running) && seen.is_none_or(|seen| is_newer(release.version, seen))
        })
        .map(|release| News {
            version: release.version,
            changes: match platform {
                Platform::Windows => release.windows,
                Platform::Android => release.android,
            },
        })
        .filter(|news| !news.changes.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::RUNNING;

    const PLATFORMS: [Platform; 2] = [Platform::Windows, Platform::Android];

    #[test]
    fn only_versions_since_the_last_one_are_told() {
        let versions = |seen: Option<&str>, running: &str| -> Vec<&str> {
            since(seen, running, Platform::Windows).iter().map(|news| news.version).collect()
        };
        assert_eq!(versions(None, "0.8.0"), ["0.8.0"], "versi lama belum mencatat versinya");
        assert_eq!(versions(Some("0.7.0"), "0.8.0"), ["0.8.0"]);
        assert_eq!(versions(Some("0.8.0"), "0.8.0"), [] as [&str; 0]);
        assert_eq!(versions(None, "0.7.0"), [] as [&str; 0], "versi yang belum terpasang tidak diceritakan");
        assert_eq!(versions(Some("0.9.0"), "0.8.0"), [] as [&str; 0], "kembali ke versi lama");
    }

    #[test]
    fn the_next_release_has_its_news() {
        assert!(!is_newer(RUNNING, RELEASES[0].version), "tulis dulu yang baru di versi {RUNNING}");
        assert!(RELEASES.windows(2).all(|pair| is_newer(pair[0].version, pair[1].version)), "yang terbaru di atas");
    }

    #[test]
    fn news_is_written_plainly() {
        for news in PLATFORMS.iter().flat_map(|platform| since(None, "999.0.0", *platform)) {
            for change in news.changes {
                let texts = [change.title, change.text];
                assert!(texts.iter().all(|text| !text.contains(['\u{2013}', '\u{2014}', '!'])), "{texts:?}");
                assert!(!change.title.ends_with('.') && change.text.ends_with('.'), "{texts:?}");
                assert!(change.text.chars().count() <= 130, "terlalu panjang: {texts:?}");
            }
        }
    }
}
