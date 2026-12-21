//! Mesin BFTX Musik: pencarian, alamat audio, aliran, dekode, keluaran suara,
//! dan pengendali pemutar. Antarmuka apa pun (baris perintah, jendela) hanya
//! memanggil apa yang ada di sini.

pub mod decode;
pub mod error;
pub mod http;
pub mod images;
pub mod innertube;
pub mod lyrics;
pub mod model;
pub mod output;
pub mod player;
pub mod queue;
pub mod stream;
pub mod ytdlp;

use std::path::{Path, PathBuf};
use std::time::Duration;

use ureq::Agent;

pub use crate::error::{Error, Result};

use crate::decode::AudioSource;
use crate::model::{Link, Page, Resolved, SearchKind, Shelf, Song, Target};
use crate::stream::{Progress, RangeReader};

/// Pintu masuk mesin. Satu `Engine` dipakai selama aplikasi berjalan.
pub struct Engine {
    agent: Agent,
    innertube: innertube::Client,
    ytdlp: Option<PathBuf>,
}

impl Engine {
    /// Membuat mesin dengan yt-dlp yang ditemukan di komputer ini, kalau ada.
    pub fn new() -> Engine {
        let agent = http::new_agent();
        Engine { innertube: innertube::Client::new(agent.clone()), agent, ytdlp: ytdlp::find() }
    }

    /// Letak yt-dlp yang dipakai sebagai jalur cadangan.
    pub fn ytdlp_path(&self) -> Option<&Path> {
        self.ytdlp.as_deref()
    }

    /// Mencari lagu di YouTube Music.
    pub fn search_songs(&self, query: &str) -> Result<Vec<Song>> {
        self.innertube.search_songs(query)
    }

    /// Mencari album, penyanyi, atau playlist di YouTube Music.
    pub fn search_links(&self, query: &str, kind: SearchKind) -> Result<Vec<Link>> {
        self.innertube.search_links(query, kind)
    }

    /// Rak-rak beranda YouTube Music untuk pengunjung tanpa akun.
    pub fn home(&self) -> Result<Vec<Shelf>> {
        self.innertube.home()
    }

    /// Membuka halaman album, playlist, atau penyanyi.
    pub fn open(&self, target: &Target) -> Result<Page> {
        self.innertube.open(target)
    }

    /// Mengunduh sampul atau foto dari server gambar YouTube. Isinya masih
    /// berupa berkas JPEG, PNG, atau WebP.
    pub fn fetch_image(&self, url: &str) -> Result<Vec<u8>> {
        images::fetch(&self.agent, url)
    }

    /// Lagu-lagu serupa dengan lagu `video_id`, dari radio lagu itu di
    /// YouTube Music. Lagu itu sendiri biasanya ada di urutan pertama.
    pub fn radio(&self, video_id: &str) -> Result<Vec<Song>> {
        self.innertube.radio(video_id)
    }

    /// Lirik YouTube Music saja untuk lagu `video_id`: teks tanpa waktu dan
    /// keterangan sumbernya. Untuk menguji cadangan lirik.
    pub fn youtube_lyrics(&self, video_id: &str) -> Result<Option<(String, Option<String>)>> {
        self.innertube.lyrics(video_id)
    }

    /// Lirik sebuah lagu. `length` panjang lagu dari berkas audionya, kalau
    /// sudah diketahui. `None` kalau liriknya tidak ada di mana pun.
    ///
    /// Urutannya: lirik bertimer dari LRCLIB, lalu lirik YouTube Music, lalu
    /// lirik tanpa waktu atau tanda instrumental dari LRCLIB. YouTube Music
    /// hanya ditanya kalau LRCLIB tidak punya lirik bertimer. Kalau LRCLIB
    /// tidak bisa dihubungi dan YouTube Music juga tidak memberi lirik, galat
    /// LRCLIB yang dikembalikan.
    pub fn lyrics(&self, song: &Song, length: Option<Duration>) -> Result<Option<lyrics::Found>> {
        use lyrics::{Found, Lyrics, Source};
        let lrclib = lyrics::find(&self.agent, song, length);
        if let Ok(Some(Lyrics::Synced(lines))) = lrclib {
            return Ok(Some(Found { lyrics: Lyrics::Synced(lines), source: Source::Lrclib }));
        }
        let youtube = self.innertube.lyrics(&song.video_id);
        match (lrclib, youtube) {
            (_, Ok(Some((text, credit)))) if !lyrics::plain_lines(&text).is_empty() => Ok(Some(Found {
                lyrics: Lyrics::Plain(lyrics::plain_lines(&text)),
                source: Source::YouTube { credit },
            })),
            (Ok(Some(found)), _) => Ok(Some(Found { lyrics: found, source: Source::Lrclib })),
            (Ok(None), _) => Ok(None),
            (Err(err), _) => Err(err),
        }
    }

    /// Mencari alamat audio sebuah lagu.
    ///
    /// Jalur utama meminta langsung ke YouTube. Kalau itu gagal dan yt-dlp
    /// tersedia, yt-dlp dicoba. Kalau keduanya gagal, galat jalur utama yang
    /// dikembalikan.
    pub fn resolve(&self, video_id: &str) -> Result<Resolved> {
        let primary = match self.innertube.player(video_id) {
            Ok(resolved) => return Ok(resolved),
            Err(err) => err,
        };
        if matches!(primary, Error::BadVideoId(_)) {
            return Err(primary);
        }
        match &self.ytdlp {
            Some(binary) => ytdlp::resolve(binary, video_id).map_err(|_| primary),
            None => Err(primary),
        }
    }

    /// Mencari alamat audio lewat yt-dlp saja, untuk menguji jalur cadangan.
    pub fn resolve_with_ytdlp(&self, video_id: &str) -> Result<Resolved> {
        match &self.ytdlp {
            Some(binary) => ytdlp::resolve(binary, video_id),
            None => Err(Error::YtDlp(format!(
                "tidak ditemukan; taruh di folder tools atau tunjuk lewat {}",
                ytdlp::ENV_PATH
            ))),
        }
    }

    /// Membuka audio sebuah lagu sampai siap diputar. Mengembalikan sumber
    /// audionya dan pegangan untuk melihat kemajuan unduhan.
    pub fn open_audio(&self, resolved: &Resolved) -> Result<(AudioSource, Progress)> {
        let reader = RangeReader::open(self.agent.clone(), &resolved.format.url, &resolved.user_agent)?;
        let progress = reader.progress();
        let source = AudioSource::open(Box::new(reader))?;
        Ok((source, progress))
    }
}

impl Default for Engine {
    fn default() -> Engine {
        Engine::new()
    }
}
