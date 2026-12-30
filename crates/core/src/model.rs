//! Bentuk data yang dipakai di seluruh mesin.

use serde::{Deserialize, Serialize};

/// Nama yang punya halaman sendiri di YouTube Music: penyanyi atau album.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    /// ID halaman. Kosong kalau YouTube tidak menautkannya.
    pub browse_id: Option<String>,
}

/// Satu lagu dari hasil pencarian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Song {
    pub video_id: String,
    pub title: String,
    pub artists: Vec<Named>,
    pub album: Option<Named>,
    pub duration_secs: Option<u32>,
    /// Alamat sampul ukuran terbesar yang dikirim server.
    pub thumbnail: Option<String>,
    pub explicit: bool,
}

impl Song {
    /// Nama semua penyanyi, digabung dengan koma.
    pub fn artist_line(&self) -> String {
        self.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

/// Halaman yang bisa dibuka dari sebuah kartu.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    /// Album. ID halamannya berawalan `MPREb_`.
    Album(String),
    /// Playlist. ID halamannya berawalan `VL`.
    Playlist(String),
    /// Penyanyi. ID halamannya berawalan `UC`.
    Artist(String),
}

impl Target {
    /// ID halaman (`browseId`) yang dikirim ke YouTube.
    pub fn browse_id(&self) -> &str {
        match self {
            Target::Album(id) | Target::Playlist(id) | Target::Artist(id) => id,
        }
    }

    /// Mengenali jenis halaman dari awalan ID-nya. ID yang awalannya tidak
    /// dikenal, atau yang memuat huruf di luar yang dipakai YouTube, ditolak.
    pub fn from_browse_id(id: &str) -> Option<Target> {
        let plain =
            id.len() <= 128 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
        if !plain {
            return None;
        }
        let id = id.to_owned();
        if id.starts_with("MPREb_") {
            Some(Target::Album(id))
        } else if id.starts_with("VL") && id.len() > 2 {
            Some(Target::Playlist(id))
        } else if id.starts_with("UC") && id.len() > 2 {
            Some(Target::Artist(id))
        } else {
            None
        }
    }
}

/// Tautan ke sebuah halaman, dengan gambar dan dua baris teksnya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub target: Target,
    pub title: String,
    /// Baris kedua seperti yang dikirim YouTube, misalnya
    /// "Album • Hindia • 2019". Boleh kosong.
    pub subtitle: String,
    /// Alamat gambar ukuran terbesar yang dikirim server.
    pub thumbnail: Option<String>,
}

/// Satu kartu bergambar: lagu yang langsung bisa diputar, atau tautan ke
/// halaman album, playlist, atau penyanyi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Card {
    Song(Song),
    Link(Link),
}

impl Card {
    pub fn title(&self) -> &str {
        match self {
            Card::Song(song) => &song.title,
            Card::Link(link) => &link.title,
        }
    }

    /// Baris kedua kartu: penyanyi untuk lagu, keterangan untuk tautan.
    pub fn subtitle(&self) -> String {
        match self {
            Card::Song(song) => song.artist_line(),
            Card::Link(link) => link.subtitle.clone(),
        }
    }

    pub fn thumbnail(&self) -> Option<&str> {
        match self {
            Card::Song(song) => song.thumbnail.as_deref(),
            Card::Link(link) => link.thumbnail.as_deref(),
        }
    }
}

/// Satu rak: judul dan deretan kartunya, misalnya "Rilis baru".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shelf {
    pub title: String,
    pub cards: Vec<Card>,
}

impl Shelf {
    /// Lagu-lagu di rak ini, kalau isinya hanya lagu.
    pub fn songs(&self) -> Option<Vec<&Song>> {
        let cards = self.cards.iter();
        cards.map(|card| if let Card::Song(song) = card { Some(song) } else { None }).collect()
    }
}

/// Musik yang didahulukan di beranda selama belum ada akun.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HomeMusic {
    /// Lagu, playlist, dan penyanyi dari luar negeri.
    #[default]
    World,
    /// Yang sedang ramai di negara pendengarnya, menurut letak jaringannya.
    Local,
}

/// Satu suasana atau jenis musik di halaman jelajah, misalnya "Santai" atau
/// "Dangdut".
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mood {
    pub title: String,
    /// Penanda halamannya di YouTube Music.
    pub params: String,
    /// Warna dari YouTube Music: merah, hijau, biru.
    pub color: [u8; 3],
}

/// Isi halaman jelajah.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Explore {
    pub moods: Vec<Mood>,
    /// Rilis baru, lagu yang sedang ramai, tangga lagu, dan video baru.
    pub shelves: Vec<Shelf>,
}

/// Isi halaman album, playlist, atau penyanyi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Page {
    pub target: Target,
    pub title: String,
    /// Keterangan di bawah judul, misalnya "Album • 2019 • 12 lagu". Boleh
    /// kosong.
    pub subtitle: String,
    /// Sampul album atau playlist, atau foto penyanyi.
    pub thumbnail: Option<String>,
    /// Lagu yang bisa diputar dari halaman ini, berurutan. Untuk penyanyi,
    /// ini lagu-lagu teratasnya.
    pub songs: Vec<Song>,
    /// Rak tambahan, misalnya album dan singel di halaman penyanyi.
    pub shelves: Vec<Shelf>,
}

/// Akun Google yang sedang dipakai di YouTube Music.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// Nama yang tampil di YouTube.
    pub name: String,
    /// Nama kanal berawalan `@`, kalau ada.
    pub handle: Option<String>,
    /// Alamat foto profil.
    pub photo: Option<String>,
}

/// Isi pustaka akun di YouTube Music. Urutannya seperti di YouTube Music.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AccountLibrary {
    /// Playlist yang dibuat atau disimpan, termasuk playlist lagu yang disukai.
    pub playlists: Vec<Link>,
    /// Album yang disimpan.
    pub albums: Vec<Link>,
    /// Penyanyi yang diikuti.
    pub artists: Vec<Link>,
    /// Lagu yang baru diputar di YouTube Music, tanpa kembar.
    pub history: Vec<Song>,
}

impl AccountLibrary {
    pub fn is_empty(&self) -> bool {
        self.playlists.is_empty() && self.albums.is_empty() && self.artists.is_empty() && self.history.is_empty()
    }
}

/// Jenis hasil pencarian selain lagu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum SearchKind {
    Albums,
    Artists,
    Playlists,
}

/// Satu format audio yang ditawarkan server untuk sebuah lagu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudioFormat {
    pub itag: u32,
    /// Jenis wadah, misalnya `audio/mp4`.
    pub mime: String,
    /// Kodek, misalnya `mp4a.40.2`.
    pub codecs: String,
    /// Bit per detik, rata-rata kalau server memberikannya.
    pub bitrate: u32,
    pub content_length: Option<u64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    pub duration_ms: Option<u64>,
    /// Selisih kenyaringan lagu terhadap acuan YouTube, dalam dB. Nilai positif
    /// berarti lagu lebih nyaring dari acuan.
    pub loudness_db: Option<f32>,
    /// Versi dengan pemampat rentang dinamis.
    pub is_drc: bool,
    /// Salah untuk trek sulih suara yang bukan bawaan.
    pub is_default_track: bool,
    pub url: String,
}

impl AudioFormat {
    /// Benar kalau dekoder kita bisa memutar format ini. Saat ini hanya AAC-LC
    /// dalam MP4. HE-AAC (`mp4a.40.5`) dan Opus belum.
    pub fn is_decodable(&self) -> bool {
        self.mime == "audio/mp4" && self.codecs == "mp4a.40.2"
    }
}

/// Dari mana alamat audio didapat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ResolveSource {
    /// Diminta langsung ke YouTube oleh mesin.
    InnerTube,
    /// Lewat yt-dlp, jalur cadangan.
    YtDlp,
}

/// Alamat audio sebuah lagu, siap diambil.
#[derive(Debug, Clone, Serialize)]
pub struct Resolved {
    pub video_id: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub duration_secs: Option<u32>,
    pub format: AudioFormat,
    /// Berapa detik lagi alamat ini berlaku, dihitung dari saat diminta.
    pub expires_in_secs: Option<u64>,
    pub source: ResolveSource,
    /// User-Agent yang harus dipakai saat mengambil `format.url`.
    pub user_agent: String,
    /// Alamat daftar HLS lagu yang sama, kalau jawaban YouTube membawanya.
    /// Dipakai saat berkas utuhnya dipotong.
    pub hls_manifest: Option<String>,
}

/// Benar kalau `s` berbentuk ID video YouTube: 11 karakter dari huruf, angka,
/// `-`, dan `_`.
pub fn is_video_id(s: &str) -> bool {
    s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Memilih format terbaik yang bisa kita dekode: trek bawaan, tanpa pemampat
/// rentang dinamis, lalu bitrate tertinggi.
pub fn pick_format(formats: &[AudioFormat]) -> Option<&AudioFormat> {
    formats.iter().filter(|f| f.is_decodable()).max_by_key(|f| (f.is_default_track, !f.is_drc, f.bitrate))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(itag: u32, codecs: &str, bitrate: u32) -> AudioFormat {
        AudioFormat {
            itag,
            mime: if codecs == "opus" { "audio/webm".into() } else { "audio/mp4".into() },
            codecs: codecs.into(),
            bitrate,
            content_length: None,
            sample_rate: None,
            channels: None,
            duration_ms: None,
            loudness_db: None,
            is_drc: false,
            is_default_track: true,
            url: String::new(),
        }
    }

    #[test]
    fn video_id_shape() {
        assert!(is_video_id("_BJpBN9ZReQ"));
        assert!(is_video_id("z-XHpftdXEE"));
        assert!(!is_video_id("hindia"));
        assert!(!is_video_id("_BJpBN9ZReQ1"));
        assert!(!is_video_id("_BJpBN9ZRe "));
        assert!(!is_video_id("évaluasi12"));
    }

    #[test]
    fn picks_aac_lc_over_better_undecodable_formats() {
        let formats =
            [format(139, "mp4a.40.5", 48_000), format(140, "mp4a.40.2", 129_000), format(251, "opus", 133_000)];
        assert_eq!(pick_format(&formats).map(|f| f.itag), Some(140));
    }

    #[test]
    fn prefers_default_track_without_drc() {
        let mut drc = format(140, "mp4a.40.2", 129_000);
        drc.is_drc = true;
        let mut dub = format(140, "mp4a.40.2", 200_000);
        dub.is_default_track = false;
        let plain = format(140, "mp4a.40.2", 128_000);
        let formats = [drc, dub, plain.clone()];
        assert_eq!(pick_format(&formats), Some(&plain));
    }

    #[test]
    fn nothing_to_pick_without_aac_lc() {
        let formats = [format(139, "mp4a.40.5", 48_000), format(251, "opus", 133_000)];
        assert_eq!(pick_format(&formats), None);
    }

    #[test]
    fn page_kind_from_id() {
        assert_eq!(Target::from_browse_id("MPREb_HqjvbBKX781"), Some(Target::Album("MPREb_HqjvbBKX781".to_owned())));
        assert_eq!(Target::from_browse_id("VLPL1234-abc_"), Some(Target::Playlist("VLPL1234-abc_".to_owned())));
        assert_eq!(
            Target::from_browse_id("UCzhVLh7xVyH3MpqO_KY6SYg"),
            Some(Target::Artist("UCzhVLh7xVyH3MpqO_KY6SYg".to_owned()))
        );
        assert_eq!(Target::from_browse_id("UCzhVLh7xVyH3MpqO_KY6SYg").unwrap().browse_id(), "UCzhVLh7xVyH3MpqO_KY6SYg");

        for id in ["", "UC", "VL", "FEmusic_home", "MPREb", "UC abc", "UCabc/../x", "MPREb_\u{e9}"] {
            assert_eq!(Target::from_browse_id(id), None, "{id:?}");
        }
        assert_eq!(Target::from_browse_id(&format!("UC{}", "a".repeat(200))), None);
    }

    #[test]
    fn card_texts() {
        let song = Song {
            video_id: "abcdefghijk".to_owned(),
            title: "Judul".to_owned(),
            artists: vec![
                Named { name: "Satu".to_owned(), browse_id: None },
                Named { name: "Dua".to_owned(), browse_id: None },
            ],
            album: None,
            duration_secs: None,
            thumbnail: Some("https://lh3.googleusercontent.com/a=w60-h60".to_owned()),
            explicit: false,
        };
        let card = Card::Song(song);
        assert_eq!((card.title(), card.subtitle().as_str()), ("Judul", "Satu, Dua"));
        assert_eq!(card.thumbnail(), Some("https://lh3.googleusercontent.com/a=w60-h60"));

        let link = Card::Link(Link {
            target: Target::Album("MPREb_x".to_owned()),
            title: "Album".to_owned(),
            subtitle: "Album \u{2022} Satu \u{2022} 2019".to_owned(),
            thumbnail: None,
        });
        assert_eq!((link.title(), link.subtitle().as_str()), ("Album", "Album \u{2022} Satu \u{2022} 2019"));
        assert_eq!(link.thumbnail(), None);
    }
}
