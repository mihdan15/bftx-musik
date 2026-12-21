//! Bentuk data yang dipakai di seluruh mesin.

use serde::Serialize;

/// Nama yang punya halaman sendiri di YouTube Music: penyanyi atau album.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Named {
    pub name: String,
    /// ID halaman. Kosong kalau YouTube tidak menautkannya.
    pub browse_id: Option<String>,
}

/// Satu lagu dari hasil pencarian.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
}

/// Benar kalau `s` berbentuk ID video YouTube: 11 karakter dari huruf, angka,
/// `-`, dan `_`.
pub fn is_video_id(s: &str) -> bool {
    s.len() == 11 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Memilih format terbaik yang bisa kita dekode: trek bawaan, tanpa pemampat
/// rentang dinamis, lalu bitrate tertinggi.
pub fn pick_format(formats: &[AudioFormat]) -> Option<&AudioFormat> {
    formats
        .iter()
        .filter(|f| f.is_decodable())
        .max_by_key(|f| (f.is_default_track, !f.is_drc, f.bitrate))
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
        let formats = [
            format(139, "mp4a.40.5", 48_000),
            format(140, "mp4a.40.2", 129_000),
            format(251, "opus", 133_000),
        ];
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
}
