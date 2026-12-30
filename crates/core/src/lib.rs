//! Mesin BFTX Musik: pencarian, alamat audio, aliran, dekode, keluaran suara,
//! dan pengendali pemutar. Antarmuka apa pun (baris perintah, jendela) hanya
//! memanggil apa yang ada di sini.

pub mod account;
#[cfg(feature = "playback")]
pub mod decode;
pub mod equalizer;
pub mod error;
pub mod guard;
pub mod hls;
pub mod http;
pub mod images;
pub mod innertube;
pub mod lyrics;
mod lyricsfile;
pub mod model;
pub mod news;
pub mod offline;
#[cfg(feature = "playback")]
pub mod output;
pub mod palette;
#[cfg(feature = "playback")]
pub mod player;
pub mod queue;
pub mod recording;
#[cfg(feature = "playback")]
pub mod stream;
pub mod translate;
pub mod update;
pub mod ytdlp;

use std::path::{Path, PathBuf};
#[cfg(feature = "playback")]
use std::sync::Arc;
use std::sync::Mutex;
#[cfg(feature = "playback")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(feature = "playback")]
use std::sync::mpsc;
#[cfg(feature = "playback")]
use std::thread;
use std::time::{Duration, Instant};

use ureq::Agent;

pub use crate::error::{Error, Result};

use crate::account::Session;
#[cfg(feature = "playback")]
use crate::decode::AudioSource;
use crate::model::{
    Account, AccountLibrary, Explore, HomeMusic, Link, Mood, Page, Resolved, SearchKind, Shelf, Song, Target,
};
#[cfg(feature = "playback")]
use crate::stream::{Progress, RangeReader};

/// Posisi byte yang diminta untuk memeriksa potongan berkas utuh: di luar
/// bagian yang selalu dilayani (704 KiB) dan di luar batas potongannya
/// (sekitar 1 MiB).
#[cfg(feature = "playback")]
const CUT_PROBE_AT: u64 = 1_200_000;
/// Setelah berkas utuhnya siap, hasil pemeriksaan potongan masih ditunggu
/// selama ini.
#[cfg(feature = "playback")]
const PROBE_GRACE: Duration = Duration::from_millis(300);
/// Setelah sebuah layanan menolak permintaan yang bukan keharusan, layanan itu
/// tidak ditanya lagi selama ini. Bertanya terus hanya memperpanjang
/// penolakannya.
const REFUSED_REST: Duration = Duration::from_secs(10 * 60);

/// Kapan sebuah layanan terakhir menolak permintaan.
#[derive(Default)]
struct Refusal(Mutex<Option<Instant>>);

impl Refusal {
    /// Menjalankan `ask`, kecuali layanannya baru saja menolak.
    fn unless_refused<T>(&self, what: &'static str, ask: impl FnOnce() -> Result<T>) -> Result<T> {
        let refused = || self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if refused().is_some_and(|at| at.elapsed() < REFUSED_REST) {
            return Err(Error::Status { code: 429, what });
        }
        let answer = ask();
        if matches!(answer, Err(Error::Status { code: 403 | 429 | 503, .. })) {
            *refused() = Some(Instant::now());
        }
        answer
    }
}

/// Pintu masuk mesin. Satu `Engine` dipakai selama aplikasi berjalan.
pub struct Engine {
    agent: Agent,
    innertube: innertube::Client,
    ytdlp: Option<PathBuf>,
    /// Penolakan Google Terjemahan.
    translate_refused: Refusal,
    /// Penolakan YouTube untuk pencarian rekaman album. Pencarian yang diketik
    /// pengguna tetap dikirim.
    recording_refused: Refusal,
    /// Server memotong berkas utuh di sesi ini: ketahuan dari pemeriksaan,
    /// atau dari unduhan yang ditolak dengan 403. Sesudahnya lagu diputar
    /// lewat HLS.
    #[cfg(feature = "playback")]
    cut: Arc<AtomicBool>,
    /// Pemeriksaan potongan sudah dijalankan sekali.
    #[cfg(feature = "playback")]
    cut_checked: Arc<AtomicBool>,
}

impl Engine {
    /// Membuat mesin dengan yt-dlp yang ditemukan di komputer ini, kalau ada.
    pub fn new() -> Engine {
        let agent = http::new_agent();
        Engine {
            innertube: innertube::Client::new(agent.clone()),
            agent,
            ytdlp: ytdlp::find(),
            translate_refused: Refusal::default(),
            recording_refused: Refusal::default(),
            #[cfg(feature = "playback")]
            cut: Arc::new(AtomicBool::new(false)),
            #[cfg(feature = "playback")]
            cut_checked: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Letak yt-dlp yang dipakai sebagai jalur cadangan.
    pub fn ytdlp_path(&self) -> Option<&Path> {
        self.ytdlp.as_deref()
    }

    /// Mencari lagu di YouTube Music.
    pub fn search_songs(&self, query: &str) -> Result<Vec<Song>> {
        self.innertube.search_songs(query)
    }

    /// Saran kata kunci YouTube Music untuk teks yang sedang diketik.
    pub fn search_suggestions(&self, input: &str) -> Result<Vec<String>> {
        self.innertube.search_suggestions(input)
    }

    /// Mencari album, penyanyi, atau playlist di YouTube Music.
    pub fn search_links(&self, query: &str, kind: SearchKind) -> Result<Vec<Link>> {
        self.innertube.search_links(query, kind)
    }

    /// Memakai sesi akun Google untuk permintaan berikutnya, atau kembali
    /// tanpa akun. Alamat audio selalu diminta tanpa akun.
    pub fn set_session(&self, session: Option<Session>) {
        self.innertube.set_session(session);
    }

    /// Ada sesi akun Google yang dipakai.
    pub fn signed_in(&self) -> bool {
        self.innertube.signed_in()
    }

    /// Benar sekali setelah YouTube menjawab sebuah permintaan seolah-olah
    /// belum masuk. Pastikan dengan [`Engine::account`].
    pub fn take_session_doubt(&self) -> bool {
        self.innertube.take_doubt()
    }

    /// Sesi yang kukinya diperbarui YouTube sejak terakhir ditanya, untuk
    /// disimpan.
    pub fn take_refreshed_session(&self) -> Option<Session> {
        self.innertube.take_refreshed()
    }

    /// Nama dan foto akun Google yang sedang dipakai. [`Error::SignedOut`]
    /// kalau YouTube beberapa kali menjawab tidak mengenal sesinya.
    pub fn account(&self) -> Result<Account> {
        self.innertube.account()
    }

    /// Nama dan foto akun `session`, tanpa memakainya untuk permintaan lain.
    /// Sesinya dikembalikan dengan kuki terbarunya. Galatnya sama seperti
    /// [`Engine::account`].
    pub fn recognize(&self, session: Session) -> Result<(Session, Account)> {
        self.innertube.recognize(session)
    }

    /// Playlist, album, penyanyi yang diikuti, dan riwayat putar akun di
    /// YouTube Music.
    pub fn youtube_library(&self) -> Result<AccountLibrary> {
        self.innertube.library()
    }

    /// Rak-rak beranda YouTube Music untuk akun yang dipakai. Tanpa akun,
    /// `music` menentukan apa yang didahulukan.
    pub fn home(&self, music: HomeMusic) -> Result<Vec<Shelf>> {
        self.innertube.home(music)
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

    /// Rak-rak yang terkait dengan lagu `video_id` di YouTube Music: lagu yang
    /// mirip, lalu biasanya penampilan lain, penyanyi serupa, album
    /// penyanyinya, dan playlist. Kosong kalau YouTube Music tidak punya.
    pub fn related(&self, video_id: &str) -> Result<Vec<Shelf>> {
        self.innertube.related(video_id)
    }

    /// Rekaman album dari lagu yang berupa video musik (lihat
    /// [`recording::is_video`]). `None` kalau tidak ada yang judul dan
    /// penyanyinya sama.
    ///
    /// Tiap lagu butuh satu pencarian, dan YouTube menahan pencarian dari
    /// jaringan yang mengirimnya terlalu banyak. Jadi panggil hanya untuk lagu
    /// yang benar-benar diputar, dan simpan hasilnya.
    pub fn album_recording(&self, song: &Song) -> Result<Option<Song>> {
        self.recording_refused.unless_refused("rekaman album", || self.innertube.album_recording(song))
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

    /// Halaman jelajah YouTube Music: suasana dan jenis musik, rilis baru,
    /// lagu yang sedang ramai, dan tangga lagu.
    pub fn explore(&self) -> Result<Explore> {
        self.innertube.explore()
    }

    /// Rak-rak satu suasana atau jenis musik dari halaman jelajah.
    pub fn mood(&self, mood: &Mood) -> Result<Vec<Shelf>> {
        self.innertube.mood(mood)
    }

    /// Menerjemahkan baris-baris lirik ke bahasa `to`, salah satu kode di
    /// [`translate::LANGUAGES`].
    pub fn translate_lyrics(&self, lines: &[String], to: &str) -> Result<translate::Translation> {
        self.translate_refused.unless_refused("terjemahan", || translate::translate(&self.agent, lines, to))
    }

    /// Bacaan Latin baris-baris lirik. `None` untuk baris yang sudah berhuruf
    /// Latin.
    pub fn romanize_lyrics(&self, lines: &[String]) -> Result<Vec<Option<String>>> {
        self.translate_refused.unless_refused("terjemahan", || translate::romanize(&self.agent, lines))
    }

    /// Versi rilis terbaru di GitHub, misalnya "0.4.0".
    pub fn latest_version(&self) -> Result<String> {
        update::latest(&self.agent)
    }

    /// Menyiapkan permintaan lagu pertama: menyambung ke YouTube dan meminta
    /// pengenal pengunjung. Dipanggil di latar saat aplikasi dibuka. Kalau
    /// gagal, lagu pertama mengerjakannya sendiri. Benar kalau YouTube
    /// menjawab.
    pub fn warm_up(&self) -> bool {
        self.innertube.greet().is_ok()
    }

    /// Seperti [`Engine::warm_up`], untuk server daftar HLS. Hanya diperlukan
    /// pemutar Android, yang selalu mulai dari daftar itu.
    pub fn warm_up_hls(&self) {
        hls::connect(&self.agent);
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

    /// Alamat daftar audio HLS (AAC, itag 234) untuk lagu yang sudah dicari
    /// alamatnya. Dipakai pemutar Android, yang memutar daftar itu sendiri.
    ///
    /// Permintaan yang gagal dicoba sekali lagi. Tanpa daftar ini Android
    /// memakai berkas utuhnya, yang dipotong server di tengah lagu.
    pub fn hls_audio_playlist(&self, resolved: &Resolved) -> Result<String> {
        let manifest = resolved
            .hls_manifest
            .as_deref()
            .ok_or_else(|| Error::Parse("jawaban YouTube tidak membawa daftar HLS".to_owned()))?;
        let ask = || hls::audio_playlist_url(&self.agent, manifest, &resolved.user_agent);
        match ask() {
            Err(Error::Network(_) | Error::Io(_) | Error::Status { .. }) => ask(),
            answer => answer,
        }
    }

    /// Mengambil seluruh audio lagu `video_id` untuk disimpan dengan
    /// [`offline::save`]. Menunggu jaringan beberapa detik.
    pub fn download(&self, video_id: &str, saving: &offline::Saving) -> Result<offline::Audio> {
        let resolved = self.resolve(video_id)?;
        saving.answered();
        let playlist = resolved.hls_manifest.as_ref().map(|_| self.hls_audio_playlist(&resolved)).transpose()?;
        offline::download(&self.agent, &resolved, playlist.as_deref(), saving)
    }

    /// Membuka audio sebuah lagu sampai siap diputar. Mengembalikan sumber
    /// audionya dan pegangan untuk melihat kemajuan unduhan. Hanya awal
    /// lagunya yang diunduh sampai [`Progress::take_all`] dipanggil.
    ///
    /// Biasanya berkas utuh yang diambil. Kalau server memotong berkas utuh di
    /// sesi ini, versi HLS lagu yang sama yang diputar: format yang dikirim
    /// YouTube sendiri dalam jawaban yang sama, yang segmennya tetap dilayani.
    /// Kalau HLS gagal dibuka, berkas utuh tetap dicoba.
    #[cfg(feature = "playback")]
    pub fn open_audio(&self, resolved: &Resolved) -> Result<(AudioSource, Progress)> {
        let Some(manifest) = resolved.hls_manifest.as_deref() else { return self.open_file(resolved) };
        if self.cut.load(Ordering::Relaxed)
            && let Ok(opened) = self.open_hls(manifest, &resolved.user_agent)
        {
            return Ok(opened);
        }
        // Berkasnya dibuka selagi potongannya diperiksa, supaya lagu pertama
        // tidak menunggu keduanya bergantian.
        let probe = self.probe_cut(resolved);
        let opened = self.open_file(resolved);
        if probe.is_some_and(|probe| probe.recv_timeout(PROBE_GRACE) == Ok(true))
            && let Ok(opened) = self.open_hls(manifest, &resolved.user_agent)
        {
            return Ok(opened);
        }
        opened
    }

    /// Membuka berkas utuh.
    #[cfg(feature = "playback")]
    fn open_file(&self, resolved: &Resolved) -> Result<(AudioSource, Progress)> {
        let reader = RangeReader::open_watched(
            self.agent.clone(),
            &resolved.format.url,
            &resolved.user_agent,
            Some(Arc::clone(&self.cut)),
        )?;
        let progress = reader.progress();
        let source = AudioSource::open(Box::new(reader)).map_err(|err| blame_network(err, &progress))?;
        Ok((source, progress))
    }

    /// Membuka audio HLS dari daftar `manifest`.
    #[cfg(feature = "playback")]
    pub fn open_hls(&self, manifest: &str, user_agent: &str) -> Result<(AudioSource, Progress)> {
        let opened = hls::open(self.agent.clone(), manifest, user_agent)?;
        let progress = opened.reader.progress();
        let source =
            AudioSource::open_as(Box::new(opened.reader), "aac").map_err(|err| blame_network(err, &progress))?;
        Ok((source.with_duration(opened.duration), progress))
    }

    /// Benar kalau server memotong berkas utuh di sesi ini. Potongan itu
    /// menempel pada pengenal pengunjung yang dipakai selama aplikasi
    /// berjalan, jadi cukup diperiksa sekali, dengan meminta satu byte di
    /// luar batas potongannya. Unduhan yang kemudian ditolak dengan 403 juga
    /// menandai sesi ini terpotong.
    #[cfg(feature = "playback")]
    pub fn progressive_is_cut(&self, resolved: &Resolved) -> bool {
        self.cut.load(Ordering::Relaxed) || self.probe_cut(resolved).is_some_and(|probe| probe.recv() == Ok(true))
    }

    /// Memeriksa potongan di utas lain. Kosong kalau tidak perlu: sudah pernah
    /// diperiksa, atau berkasnya lebih pendek dari batas potongannya.
    #[cfg(feature = "playback")]
    fn probe_cut(&self, resolved: &Resolved) -> Option<mpsc::Receiver<bool>> {
        let long = resolved.format.content_length.is_some_and(|length| length > CUT_PROBE_AT);
        if !long || self.cut_checked.load(Ordering::Relaxed) {
            return None;
        }
        let (cut, checked) = (Arc::clone(&self.cut), Arc::clone(&self.cut_checked));
        let (agent, url, user_agent) = (self.agent.clone(), resolved.format.url.clone(), resolved.user_agent.clone());
        let (answer, probe) = mpsc::channel();
        let check = move || {
            let Some(refused) = stream::probe_refused(&agent, &url, &user_agent, CUT_PROBE_AT) else { return };
            checked.store(true, Ordering::Relaxed);
            if refused {
                cut.store(true, Ordering::Relaxed);
            }
            let _ = answer.send(refused);
        };
        thread::Builder::new().name("bftx-musik-periksa".to_owned()).spawn(check).ok()?;
        Some(probe)
    }
}

/// Galat saat membuka audio. Kalau datanya memang tidak datang, itu galat
/// jaringan dan boleh dicoba lagi, bukan berkas yang rusak.
#[cfg(feature = "playback")]
fn blame_network(err: Error, progress: &Progress) -> Error {
    match progress.error().or_else(|| progress.trouble()) {
        Some(detail) => Error::Network(detail),
        None => err,
    }
}

impl Default for Engine {
    fn default() -> Engine {
        Engine::new()
    }
}
