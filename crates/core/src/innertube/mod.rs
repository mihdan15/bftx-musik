//! Klien InnerTube, API yang dipakai situs dan aplikasi YouTube sendiri.
//!
//! Dua klien dipakai. Pencarian, beranda, dan halaman album, playlist, dan
//! penyanyi memakai klien web YouTube Music (`WEB_REMIX`) karena hanya klien
//! itu yang mengembalikan hasil berbentuk lagu, album, dan penyanyi. Alamat
//! audio memakai klien visionOS karena jawabannya memuat alamat yang langsung
//! bisa diambil, tanpa tanda tangan yang harus dipecahkan dengan menjalankan
//! JavaScript pemutar YouTube.
//!
//! Setelah pengguna masuk dengan akun Google, permintaan klien web membawa
//! sesi akun itu, jadi beranda dan halaman playlist pribadi ikut terbaca.
//! Permintaan alamat audio tetap tanpa akun.
//!
//! YouTube tidak menolak sesi yang tidak dikenalinya. Jawabannya tetap 200,
//! berisi halaman untuk pengunjung biasa dengan tanda `logged_in` bernilai 0.
//! Tanda itu yang dibaca di sini. Satu jawaban seperti itu belum berarti
//! sesinya berakhir: jam komputer bisa meleset, atau YouTube sedang
//! terganggu. Yang memutuskan adalah [`Client::account`], setelah beberapa
//! kali bertanya.

mod browse;
mod library;
mod next;
mod player;
mod search;

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use ureq::Agent;

use crate::account::{ORIGIN, Session};
use crate::error::{Error, Result};
use crate::http::{self, UA_WEB};
use crate::model::{
    Account, AccountLibrary, Explore, HomeMusic, Link, Mood, Page, Resolved, SearchKind, Shelf, Song, Target,
    is_video_id,
};
use crate::recording;

pub use browse::{parse_feed, parse_moods, parse_page, parse_related};
pub use library::{library_continuation, parse_account, parse_library_links, parse_library_songs};
pub use next::{parse_lyrics_id, parse_lyrics_page, parse_radio, parse_related_id};
pub use player::{parse_formats, parse_player};
pub use search::{parse_search_links, parse_search_songs, parse_suggestions};

const MUSIC_API: &str = "https://music.youtube.com/youtubei/v1";
const YOUTUBE_API: &str = "https://www.youtube.com/youtubei/v1";

/// Jam komputer yang meleset paling sedikit sekian detik dari jam server
/// dikoreksi. Tanda tangan sesi akun memuat waktu, dan YouTube tidak mengenali
/// sesi yang waktunya terlalu jauh.
const CLOCK_SLACK: i64 = 30;
/// Jeda sebelum sesi yang tidak dikenali ditanyakan lagi. Kalau pertanyaan
/// yang terakhir pun dijawab sama, sesinya dianggap berakhir.
const CONFIRM_WAITS: [Duration; 2] = [Duration::from_millis(1500), Duration::from_secs(4)];

/// Batas menunggu YouTube mulai menjawab. Biasanya kurang dari sedetik.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

/// Saringan "Lagu" pada pencarian YouTube Music.
const FILTER_SONGS: &str = "EgWKAQIIAWoMEA4QChADEAQQCRAF";
/// Saringan "Album".
const FILTER_ALBUMS: &str = "EgWKAQIYAWoMEA4QChADEAQQCRAF";
/// Saringan "Artis".
const FILTER_ARTISTS: &str = "EgWKAQIgAWoMEA4QChADEAQQCRAF";
/// Saringan "Playlist unggulan", yaitu playlist susunan YouTube Music.
const FILTER_FEATURED_PLAYLISTS: &str = "EgeKAQQoADgBagwQDhAKEAMQBBAJEAU=";
/// Saringan "Playlist komunitas", yaitu playlist buatan pengguna.
const FILTER_COMMUNITY_PLAYLISTS: &str = "EgeKAQQoAEABagwQDhAKEAMQBBAJEAU=";

/// Halaman yang isinya dijadikan rak beranda.
const BROWSE_HOME: &str = "FEmusic_home";
const BROWSE_EXPLORE: &str = "FEmusic_explore";
const BROWSE_CHARTS: &str = "FEmusic_charts";
/// Halaman satu suasana atau jenis musik.
const BROWSE_MOOD: &str = "FEmusic_moods_and_genres_category";

/// Halaman pustaka akun: playlist, album yang disimpan, penyanyi yang
/// diikuti, dan riwayat putar.
const BROWSE_LIBRARY_PLAYLISTS: &str = "FEmusic_liked_playlists";
const BROWSE_LIBRARY_ALBUMS: &str = "FEmusic_liked_albums";
const BROWSE_LIBRARY_ARTISTS: &str = "FEmusic_library_corpus_artists";
const BROWSE_HISTORY: &str = "FEmusic_history";
/// Paling banyak halaman yang diminta untuk satu daftar pustaka. Tiap
/// halaman berisi sekitar 25 butir.
const MAX_LIBRARY_PAGES: usize = 8;

/// Paling banyak rak di beranda.
const MAX_HOME_SHELVES: usize = 12;
/// Umpan beranda tanpa akun tidak dilanjutkan lagi kalau raknya sudah sebanyak
/// ini.
const ENOUGH_FEED_SHELVES: usize = 5;
/// Paling banyak lanjutan umpan beranda yang diminta. Tiap lanjutan berisi
/// sekitar tiga rak.
const MAX_FEED_CONTINUATIONS: usize = 4;

/// Playlist "Pop Certified" susunan YouTube Music, sumber lagu di beranda yang
/// mendahulukan musik luar negeri.
const WORLD_SONGS: &str = "VLRDCLAK5uy_lBNUteBRencHzKelu5iDHwLF6mYqjL-JU";
const WORLD_SONGS_TITLE: &str = "Lagu internasional";
/// Negara asal tangga lagu di beranda itu, dan namanya. Tangga lagu seluruh
/// dunia tidak dipakai: isinya hampir semua dari India, yang penonton
/// YouTube-nya paling banyak.
const WORLD_CHARTS: (&str, &str) = ("US", "Amerika Serikat");

const VISIONOS_NAME: &str = "VISIONOS";
const VISIONOS_NAME_ID: &str = "101";
const VISIONOS_VERSION: &str = "1.02";

/// User-Agent klien visionOS. Alamat audio dari klien ini harus diambil dengan
/// User-Agent yang sama.
pub const UA_VISIONOS: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

/// Klien InnerTube. Tanpa akun sampai diberi sesi lewat
/// [`Client::set_session`].
pub struct Client {
    agent: Agent,
    hl: String,
    gl: String,
    /// Pengenal pengunjung anonim dari YouTube, untuk meminta alamat audio.
    /// Diminta sekali lewat [`Client::greet`] dan dipakai ulang selama
    /// aplikasi berjalan.
    visitor: Mutex<Option<String>>,
    /// Sesi akun Google, kalau pengguna sudah masuk.
    session: RwLock<Option<Held>>,
    /// Nomor sesi terakhir yang dipasang.
    sessions: AtomicU64,
    /// Selisih jam server terhadap jam komputer ini, dalam detik.
    clock: AtomicI64,
    /// Ada permintaan yang dijawab YouTube seolah-olah belum masuk, sejak
    /// terakhir ditanya lewat [`Client::take_doubt`].
    doubted: AtomicBool,
    /// Kuki sesinya diperbarui YouTube sejak terakhir ditanya lewat
    /// [`Client::take_refreshed`].
    refreshed: AtomicBool,
    /// Alamat API YouTube Music dan YouTube, dan jeda pemeriksaan sesi. Hanya
    /// berbeda di pengujian.
    music_api: String,
    youtube_api: String,
    confirm_waits: [Duration; 2],
}

/// Sesi akun yang sedang dipakai.
#[derive(Clone)]
struct Held {
    /// Berganti tiap sesi lain dipasang, dan tetap sama saat kukinya hanya
    /// diperbarui.
    id: u64,
    session: Arc<Session>,
}

/// Permintaan sebagai klien web YouTube Music.
struct WebRequest {
    url: String,
    visitor: Option<String>,
    body: Value,
}

impl WebRequest {
    /// Header yang selalu dikirim, juga tanpa akun.
    fn headers(&self) -> Vec<(&str, &str)> {
        let mut headers = vec![("User-Agent", UA_WEB), ("Origin", ORIGIN)];
        headers.extend(self.visitor.as_deref().map(|visitor| ("X-Goog-Visitor-Id", visitor)));
        headers
    }
}

/// Jawaban server, dengan status apa pun.
struct Reply {
    code: u16,
    /// Header-header `Set-Cookie`.
    cookies: Vec<String>,
    /// Isinya, kalau statusnya 200.
    body: Option<Value>,
}

/// Jawaban untuk permintaan atas nama akun.
enum Reception {
    /// YouTube mengenali sesinya.
    Known(Value),
    /// YouTube tidak mengenali sesinya. Isinya jawaban untuk pengunjung
    /// biasa, kalau ada.
    Unknown(Option<Value>),
}

impl Client {
    pub fn new(agent: Agent) -> Client {
        Client {
            agent,
            hl: "id".to_owned(),
            gl: "ID".to_owned(),
            visitor: Mutex::new(None),
            session: RwLock::new(None),
            sessions: AtomicU64::new(0),
            clock: AtomicI64::new(0),
            doubted: AtomicBool::new(false),
            refreshed: AtomicBool::new(false),
            music_api: MUSIC_API.to_owned(),
            youtube_api: YOUTUBE_API.to_owned(),
            confirm_waits: CONFIRM_WAITS,
        }
    }

    /// Memakai sesi akun Google untuk permintaan berikutnya, atau kembali
    /// tanpa akun.
    pub fn set_session(&self, session: Option<Session>) {
        let id = self.sessions.fetch_add(1, Ordering::Relaxed) + 1;
        let held = session.map(|session| Held { id, session: Arc::new(session) });
        *self.session.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = held;
        self.doubted.store(false, Ordering::Relaxed);
        self.refreshed.store(false, Ordering::Relaxed);
    }

    /// Ada sesi akun yang dipakai.
    pub fn signed_in(&self) -> bool {
        self.held().is_some()
    }

    /// Benar sekali setelah sebuah permintaan atas nama akun dijawab
    /// seolah-olah belum masuk. Sesinya tetap dipakai; [`Client::account`]
    /// yang memastikan masih berlaku atau tidak.
    pub fn take_doubt(&self) -> bool {
        self.doubted.swap(false, Ordering::Relaxed)
    }

    /// Sesi yang sedang dipakai, kalau YouTube memperbarui kukinya sejak
    /// terakhir ditanya. Nilai barunya perlu disimpan.
    pub fn take_refreshed(&self) -> Option<Session> {
        if !self.refreshed.swap(false, Ordering::Relaxed) {
            return None;
        }
        self.held().map(|held| (*held.session).clone())
    }

    /// Nama dan foto akun yang sedang dipakai. Sekaligus memastikan YouTube
    /// masih mengenali sesinya.
    ///
    /// [`Error::SignedOut`] baru dikembalikan setelah YouTube beberapa kali
    /// menjawab tidak mengenal sesinya, jadi bisa butuh beberapa detik.
    pub fn account(&self) -> Result<Account> {
        let mut waits = self.confirm_waits.iter();
        loop {
            match self.ask_account() {
                Err(Error::SignedOut) => {
                    let Some(wait) = waits.next().filter(|_| self.signed_in()) else { return Err(Error::SignedOut) };
                    thread::sleep(*wait);
                }
                answer => {
                    if answer.is_ok() {
                        self.doubted.store(false, Ordering::Relaxed);
                    }
                    return answer;
                }
            }
        }
    }

    /// Nama dan foto akun `session`, tanpa memakai sesi itu untuk permintaan
    /// lain. Sesinya dikembalikan dengan kuki terbarunya. Galatnya sama
    /// seperti [`Client::account`].
    pub fn recognize(&self, session: Session) -> Result<(Session, Account)> {
        let client = Client {
            hl: self.hl.clone(),
            gl: self.gl.clone(),
            clock: AtomicI64::new(self.clock.load(Ordering::Relaxed)),
            music_api: self.music_api.clone(),
            confirm_waits: self.confirm_waits,
            ..Client::new(self.agent.clone())
        };
        client.set_session(Some(session.clone()));
        let account = client.account()?;
        Ok((client.take_refreshed().unwrap_or(session), account))
    }

    /// Menanyakan akunnya sekali.
    fn ask_account(&self) -> Result<Account> {
        let held = self.held().ok_or(Error::SignedOut)?;
        let request = self.web_request("account/account_menu", None, json!({}));
        let answer = match self.as_account(&held, &request, "akun")? {
            Reception::Known(answer) | Reception::Unknown(Some(answer)) => answer,
            Reception::Unknown(None) => return Err(Error::SignedOut),
        };
        match parse_account(&answer) {
            Some(account) => Ok(account),
            // Bentuk jawabannya berganti, tetapi sesinya dikenali.
            None if logged_in(&answer) == Some(true) => Err(Error::Parse("nama akun tidak terbaca".to_owned())),
            None => Err(Error::SignedOut),
        }
    }

    /// Isi pustaka akun: playlist, album, penyanyi yang diikuti, dan riwayat
    /// putar. Keempatnya diminta bersamaan. Bagian yang gagal dibiarkan
    /// kosong; galat hanya dikembalikan kalau semuanya gagal.
    pub fn library(&self) -> Result<AccountLibrary> {
        if !self.signed_in() {
            return Err(Error::SignedOut);
        }
        let ([playlists, albums, artists], history) = thread::scope(|scope| {
            let links = |id: &'static str| scope.spawn(move || self.library_links(id));
            let playlists = links(BROWSE_LIBRARY_PLAYLISTS);
            let albums = links(BROWSE_LIBRARY_ALBUMS);
            let artists = links(BROWSE_LIBRARY_ARTISTS);
            let history = self
                .personal("browse", json!({ "browseId": BROWSE_HISTORY }), "riwayat")
                .map(|answer| parse_library_songs(&answer));
            ([joined(playlists), joined(albums), joined(artists)], history)
        });

        let mut failure = None;
        let mut take = |found: Result<Vec<Link>>, keep: fn(&Target) -> bool| match found {
            Ok(links) => links.into_iter().filter(|link| keep(&link.target)).collect(),
            Err(err) => {
                failure.get_or_insert(err);
                Vec::new()
            }
        };
        let library = AccountLibrary {
            playlists: take(playlists, |target| matches!(target, Target::Playlist(_))),
            albums: take(albums, |target| matches!(target, Target::Album(_))),
            artists: take(artists, |target| matches!(target, Target::Artist(_))),
            history: Vec::new(),
        };
        let library = match history {
            Ok(history) => AccountLibrary { history, ..library },
            Err(err) => {
                failure.get_or_insert(err);
                library
            }
        };
        match failure {
            Some(err) if library.is_empty() => Err(err),
            _ => Ok(library),
        }
    }

    /// Mengganti bahasa (`hl`) dan negara (`gl`) yang dikirim ke YouTube.
    pub fn with_locale(mut self, hl: &str, gl: &str) -> Client {
        self.hl = hl.to_owned();
        self.gl = gl.to_owned();
        self
    }

    /// Mencari lagu di YouTube Music.
    pub fn search_songs(&self, query: &str) -> Result<Vec<Song>> {
        let answer = self.search(query, FILTER_SONGS)?;
        Ok(parse_search_songs(&answer))
    }

    /// Saran kata kunci YouTube Music untuk `input` yang sedang diketik.
    pub fn search_suggestions(&self, input: &str) -> Result<Vec<String>> {
        let input = input.trim();
        if input.is_empty() {
            return Ok(Vec::new());
        }
        let answer = self.music("music/get_search_suggestions", None, json!({ "input": input }), "saran cari")?;
        Ok(parse_suggestions(&answer))
    }

    /// Mencari album, penyanyi, atau playlist di YouTube Music.
    ///
    /// YouTube Music memisahkan playlist susunannya sendiri dari playlist
    /// buatan pengguna, jadi pencarian playlist meminta keduanya sekaligus dan
    /// menyelang-nyeling hasilnya. Kalau salah satu gagal, hasil yang satunya
    /// tetap dikembalikan.
    pub fn search_links(&self, query: &str, kind: SearchKind) -> Result<Vec<Link>> {
        let filter = match kind {
            SearchKind::Albums => FILTER_ALBUMS,
            SearchKind::Artists => FILTER_ARTISTS,
            SearchKind::Playlists => {
                let (featured, community) = thread::scope(|scope| {
                    let community = scope.spawn(|| self.search(query, FILTER_COMMUNITY_PLAYLISTS));
                    let featured = self.search(query, FILTER_FEATURED_PLAYLISTS);
                    (featured, joined(community))
                });
                let links = |answer: Result<Value>| answer.map(|answer| parse_search_links(&answer, kind));
                return match (links(featured), links(community)) {
                    (Ok(featured), Ok(community)) => Ok(search::interleave(featured, community)),
                    (Ok(found), Err(_)) | (Err(_), Ok(found)) => Ok(found),
                    (Err(err), Err(_)) => Err(err),
                };
            }
        };
        let answer = self.search(query, filter)?;
        Ok(parse_search_links(&answer, kind))
    }

    /// Rak-rak beranda, paling banyak dua belas.
    ///
    /// Dengan akun, isinya umpan akun itu. Umpan yang masih pendek, misalnya
    /// punya akun baru, dilengkapi seperti beranda tanpa akun.
    ///
    /// Tanpa akun, YouTube Music menyusun umpannya menurut letak jaringan
    /// pendengarnya. Negara yang dikirim aplikasi tidak dipakai, kecuali di
    /// halaman tangga lagu. Jadi `music` yang menentukan apa yang didahulukan:
    /// musik luar negeri, atau yang sedang ramai di negara itu.
    ///
    /// Sumber yang gagal dilewati. Galat hanya dikembalikan kalau tidak ada
    /// rak sama sekali.
    pub fn home(&self, music: HomeMusic) -> Result<Vec<Shelf>> {
        if !self.signed_in() {
            return self.home_for_visitors(music);
        }
        let own = self.home_feed(|shelves| shelves.len() >= MAX_HOME_SHELVES).unwrap_or_default();
        let more = if own.len() < ENOUGH_FEED_SHELVES { self.home_for_visitors(music) } else { Ok(Vec::new()) };
        match more {
            Err(err) if own.is_empty() => Err(err),
            more => {
                let all = own.into_iter().chain(more.unwrap_or_default());
                Ok(browse::arrange(vec![all.collect()], MAX_HOME_SHELVES))
            }
        }
    }

    fn home_for_visitors(&self, music: HomeMusic) -> Result<Vec<Shelf>> {
        let mut failure = None;
        let mut or_none = |source: Result<Vec<Shelf>>| {
            source.unwrap_or_else(|err| {
                failure.get_or_insert(err);
                Vec::new()
            })
        };
        let shelves = match music {
            HomeMusic::World => {
                let (feed, songs, charts) = thread::scope(|scope| {
                    let songs = scope.spawn(|| self.open(&Target::Playlist(WORLD_SONGS.to_owned())));
                    let charts = scope.spawn(|| self.charts(WORLD_CHARTS.0));
                    let enough = |shelves: &[Shelf]| {
                        shelves.len() >= ENOUGH_FEED_SHELVES && shelves.iter().any(browse::is_world)
                    };
                    (self.home_feed(enough), joined(songs), joined(charts))
                });
                let songs = songs.map(|page| browse::songs_shelf(page, WORLD_SONGS_TITLE).into_iter().collect());
                let charts = browse::country_shelves(or_none(charts), WORLD_CHARTS.1);
                browse::world_first(or_none(feed), or_none(songs).pop(), charts, MAX_HOME_SHELVES)
            }
            // Umpan, jelajah, dan tangga lagu diambil bergiliran.
            HomeMusic::Local => {
                let sources = thread::scope(|scope| {
                    let explore = scope.spawn(|| self.feed(BROWSE_EXPLORE));
                    let charts = scope.spawn(|| self.feed(BROWSE_CHARTS));
                    let feed = self.home_feed(|shelves| shelves.len() >= ENOUGH_FEED_SHELVES);
                    [feed, joined(explore), joined(charts)]
                });
                browse::arrange(sources.map(or_none).into(), MAX_HOME_SHELVES)
            }
        };
        if shelves.is_empty() {
            return Err(failure.unwrap_or_else(|| Error::Parse("beranda tidak memuat rak yang dikenal".to_owned())));
        }
        Ok(shelves)
    }

    /// Rekaman album lagu `song` yang berupa video musik, dicari dengan judul
    /// dan penyanyinya. `None` kalau tidak ada yang sama.
    ///
    /// Pencariannya selalu tanpa akun, supaya kata kunci yang tidak diketik
    /// pengguna tidak masuk riwayat pencarian akunnya.
    pub fn album_recording(&self, song: &Song) -> Result<Option<Song>> {
        let Some(query) = recording::query(song) else { return Ok(None) };
        let request = self.web_request("search", None, json!({ "query": query, "params": FILTER_SONGS }));
        let answer = self.post(&request.url, &request.headers(), &request.body, "pencarian")?;
        Ok(recording::pick(song, parse_search_songs(&answer)))
    }

    /// Rak-rak halaman tangga lagu sebuah negara, dari kode dua hurufnya.
    fn charts(&self, country: &str) -> Result<Vec<Shelf>> {
        let fields = json!({ "browseId": BROWSE_CHARTS, "formData": { "selectedValues": [country] } });
        Ok(parse_feed(&self.music("browse", None, fields, "tangga lagu")?))
    }

    /// Halaman jelajah: suasana dan jenis musik, rilis baru, lagu yang sedang
    /// ramai, dan tangga lagu. Tangga lagu yang gagal dimuat dilewati.
    pub fn explore(&self) -> Result<Explore> {
        let (explore, charts) = thread::scope(|scope| {
            let charts = scope.spawn(|| self.feed(BROWSE_CHARTS));
            let explore = self.browse(BROWSE_EXPLORE, "jelajah");
            (explore, joined(charts))
        });
        let explore = explore?;
        let found = Explore {
            moods: parse_moods(&explore),
            shelves: browse::arrange(vec![parse_feed(&explore), charts.unwrap_or_default()], MAX_HOME_SHELVES),
        };
        if found.moods.is_empty() && found.shelves.is_empty() {
            return Err(Error::Parse("halaman jelajah tidak memuat rak yang dikenal".to_owned()));
        }
        Ok(found)
    }

    /// Rak-rak satu suasana atau jenis musik.
    pub fn mood(&self, mood: &Mood) -> Result<Vec<Shelf>> {
        let fields = json!({ "browseId": BROWSE_MOOD, "params": mood.params });
        let shelves = parse_feed(&self.music("browse", None, fields, "jelajah")?);
        if shelves.is_empty() {
            return Err(Error::Parse(format!("halaman {} tidak memuat rak yang dikenal", mood.title)));
        }
        Ok(shelves)
    }

    /// Membuka halaman album, playlist, atau penyanyi.
    ///
    /// Playlist hanya dibaca halaman pertamanya, paling banyak seratus lagu.
    pub fn open(&self, target: &Target) -> Result<Page> {
        let answer = self.browse(target.browse_id(), "halaman")?;
        parse_page(&answer, target)
    }

    /// Lagu-lagu dari radio sebuah lagu, yaitu daftar yang diputar YouTube
    /// Music setelah lagu itu. Biasanya sekitar 50 lagu, dimulai dari lagu itu
    /// sendiri.
    pub fn radio(&self, video_id: &str) -> Result<Vec<Song>> {
        if !is_video_id(video_id) {
            return Err(Error::BadVideoId(video_id.to_owned()));
        }
        let fields = json!({
            "videoId": video_id,
            "playlistId": format!("RDAMVM{video_id}"),
            "isAudioOnly": true,
        });
        let answer = self.music("next", None, fields, "lagu serupa")?;
        Ok(parse_radio(&answer))
    }

    /// Yang terkait dengan sebuah lagu menurut YouTube Music: lagu yang mirip
    /// di rak pertama, lalu biasanya penampilan lain, penyanyi serupa, album
    /// penyanyinya, dan playlist. Kosong kalau YouTube Music tidak punya
    /// halamannya.
    pub fn related(&self, video_id: &str) -> Result<Vec<Shelf>> {
        const WHAT: &str = "lagu terkait";
        if !is_video_id(video_id) {
            return Err(Error::BadVideoId(video_id.to_owned()));
        }
        let next = self.music("next", None, json!({ "videoId": video_id, "isAudioOnly": true }), WHAT)?;
        let Some(page) = parse_related_id(&next) else { return Ok(Vec::new()) };
        Ok(parse_related(&self.browse(&page, WHAT)?, video_id))
    }

    /// Lirik sebuah lagu dari YouTube Music: teksnya, tanpa waktu, dan
    /// keterangan sumbernya. `None` kalau YouTube Music tidak punya liriknya.
    pub fn lyrics(&self, video_id: &str) -> Result<Option<(String, Option<String>)>> {
        if !is_video_id(video_id) {
            return Err(Error::BadVideoId(video_id.to_owned()));
        }
        let next = self.music("next", None, json!({ "videoId": video_id, "isAudioOnly": true }), "lirik")?;
        let Some(page) = parse_lyrics_id(&next) else { return Ok(None) };
        Ok(parse_lyrics_page(&self.browse(&page, "lirik")?))
    }

    /// Isi satu daftar pustaka, dengan halaman-halaman lanjutannya. Lanjutan
    /// yang gagal tidak membatalkan yang sudah didapat.
    fn library_links(&self, browse_id: &str) -> Result<Vec<Link>> {
        let mut answer = self.personal("browse", json!({ "browseId": browse_id }), "pustaka")?;
        let mut links = parse_library_links(&answer);
        for _ in 1..MAX_LIBRARY_PAGES {
            let Some(token) = library_continuation(&answer) else { break };
            let Ok(next) = self.personal("browse", json!({ "continuation": token }), "pustaka") else { break };
            let more = parse_library_links(&next);
            if more.is_empty() {
                break;
            }
            for link in more {
                if !links.iter().any(|kept| kept.target == link.target) {
                    links.push(link);
                }
            }
            answer = next;
        }
        Ok(links)
    }

    /// Umpan beranda, ditambah lanjutannya sampai isinya `enough`.
    fn home_feed(&self, enough: impl Fn(&[Shelf]) -> bool) -> Result<Vec<Shelf>> {
        let mut answer = self.browse(BROWSE_HOME, "beranda")?;
        let mut shelves = parse_feed(&answer);

        // Lanjutan hanya dijawab kalau permintaannya membawa pengenal
        // pengunjung anonim dari jawaban pertama. Pengenal itu dipakai untuk
        // lanjutan umpan ini saja dan tidak disimpan.
        let Some(visitor) = visitor_data(&answer) else { return Ok(shelves) };
        for _ in 0..MAX_FEED_CONTINUATIONS {
            if enough(&shelves) {
                break;
            }
            let Some(token) = browse::next_continuation(&answer).map(str::to_owned) else { break };
            // Lanjutan yang gagal tidak membatalkan rak yang sudah didapat.
            let Ok(next) = self.music("browse", Some(&visitor), json!({ "continuation": token }), "beranda") else {
                break;
            };
            shelves.extend(parse_feed(&next));
            answer = next;
        }
        Ok(shelves)
    }

    /// Rak-rak dari satu halaman berbentuk umpan.
    fn feed(&self, browse_id: &str) -> Result<Vec<Shelf>> {
        Ok(parse_feed(&self.browse(browse_id, "beranda")?))
    }

    fn search(&self, query: &str, filter: &str) -> Result<Value> {
        self.music("search", None, json!({ "query": query, "params": filter }), "pencarian")
    }

    fn browse(&self, browse_id: &str, what: &'static str) -> Result<Value> {
        self.music("browse", None, json!({ "browseId": browse_id }), what)
    }

    /// Mengirim permintaan sebagai klien web YouTube Music, atas nama akun
    /// kalau ada sesi. `fields` adalah isi permintaan selain keterangan
    /// klien.
    ///
    /// Kalau YouTube tidak mengenali sesinya, jawaban untuk pengunjung biasa
    /// yang dikembalikan, dan sesinya ditandai meragukan.
    fn music(&self, endpoint: &str, visitor: Option<&str>, fields: Value, what: &'static str) -> Result<Value> {
        let request = self.web_request(endpoint, visitor, fields);
        if let Some(held) = self.held() {
            match self.as_account(&held, &request, what)? {
                Reception::Known(answer) => return Ok(answer),
                Reception::Unknown(answer) => {
                    self.doubted.store(true, Ordering::Relaxed);
                    if let Some(answer) = answer {
                        return Ok(answer);
                    }
                }
            }
        }
        self.post(&request.url, &request.headers(), &request.body, what)
    }

    /// Seperti [`Client::music`], untuk isi yang hanya ada di akun. Kalau
    /// sesinya tidak ada atau tidak dikenali, jawabannya
    /// [`Error::SignedOut`], bukan daftar kosong untuk pengunjung biasa.
    fn personal(&self, endpoint: &str, fields: Value, what: &'static str) -> Result<Value> {
        let held = self.held().ok_or(Error::SignedOut)?;
        match self.as_account(&held, &self.web_request(endpoint, None, fields), what)? {
            Reception::Known(answer) => Ok(answer),
            Reception::Unknown(_) => {
                self.doubted.store(true, Ordering::Relaxed);
                Err(Error::SignedOut)
            }
        }
    }

    fn web_request(&self, endpoint: &str, visitor: Option<&str>, fields: Value) -> WebRequest {
        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": web_remix_version(),
            "hl": self.hl,
            "gl": self.gl,
        });
        if let Some(visitor) = visitor {
            client["visitorData"] = Value::from(visitor);
        }
        let mut body = fields;
        body["context"] = json!({ "client": client });
        let url = format!("{}/{endpoint}?prettyPrint=false", self.music_api);
        WebRequest { url, visitor: visitor.map(str::to_owned), body }
    }

    /// Mengirim `request` atas nama akun. Kalau YouTube tidak mengenali
    /// sesinya dan jam komputer ini ternyata meleset, permintaannya diulang
    /// sekali dengan jam server.
    fn as_account(&self, held: &Held, request: &WebRequest, what: &'static str) -> Result<Reception> {
        let mut skew = self.skew();
        let mut corrected = false;
        loop {
            // Kukinya bisa sudah diperbarui oleh jawaban permintaan lain.
            let session = self.held().filter(|now| now.id == held.id).unwrap_or_else(|| held.clone()).session;
            let (cookie, authorization) = (session.cookie_header(), session.authorization_at(unix_now() + skew));
            let mut headers = request.headers();
            headers.extend([
                ("Cookie", cookie.as_str()),
                ("Authorization", authorization.as_str()),
                ("X-Goog-AuthUser", "0"),
                ("X-Origin", ORIGIN),
            ]);
            let reply = self.send(&request.url, &headers, &request.body)?;
            self.renew(held.id, &reply.cookies);
            let answer = match (reply.code, reply.body) {
                (200, Some(answer)) if logged_in(&answer) != Some(false) => return Ok(Reception::Known(answer)),
                (200, answer) => answer,
                (401, _) => None,
                (code, _) => return Err(Error::Status { code, what }),
            };
            let measured = self.skew();
            if corrected || (measured - skew).abs() < CLOCK_SLACK {
                return Ok(Reception::Unknown(answer));
            }
            (skew, corrected) = (measured, true);
        }
    }

    /// Sesi yang sedang dipakai.
    fn held(&self) -> Option<Held> {
        self.session.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Memakai kuki yang diperbarui YouTube untuk sesi nomor `id`, kalau sesi
    /// itu belum diganti.
    fn renew(&self, id: u64, cookies: &[String]) {
        if cookies.is_empty() {
            return;
        }
        let now = unix_now() + self.clock.load(Ordering::Relaxed);
        let mut current = self.session.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(held) = current.as_mut().filter(|held| held.id == id)
            && let Some(session) = held.session.refreshed(cookies.iter().map(String::as_str), now)
        {
            held.session = Arc::new(session);
            self.refreshed.store(true, Ordering::Relaxed);
        }
    }

    /// Koreksi untuk jam komputer ini, dalam detik. Nol kalau jamnya cukup
    /// tepat, atau belum ada jawaban server untuk membandingkannya.
    fn skew(&self) -> i64 {
        let clock = self.clock.load(Ordering::Relaxed);
        if clock.abs() < CLOCK_SLACK { 0 } else { clock }
    }

    /// Meminta pengenal pengunjung anonim, kalau belum punya, dan
    /// mengembalikannya. YouTube menolak permintaan alamat audio pertama dari
    /// pengunjung yang tidak dikenalnya, jadi pengenal ini diminta selagi
    /// aplikasi baru dibuka. Pemanggil lain selama itu menunggu jawaban yang
    /// sama.
    pub fn greet(&self) -> Result<String> {
        let mut visitor = self.visitor.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(known) = &*visitor {
            return Ok(known.clone());
        }
        let answer = self.ask_visionos("visitor_id", None, json!({}), "pengenal pengunjung")?;
        let given = visitor_data(&answer)
            .ok_or_else(|| Error::Parse("jawaban YouTube tidak memuat pengenal pengunjung".to_owned()))?;
        *visitor = Some(given.clone());
        Ok(given)
    }

    /// Meminta alamat audio sebuah lagu.
    ///
    /// YouTube menolak permintaan yang tidak membawa pengenal pengunjung yang
    /// dikenalnya dengan status `LOGIN_REQUIRED`, tetapi jawaban penolakan itu
    /// membawa pengenal baru. Permintaan kedua dengan pengenal itu diterima.
    /// Lebih dari dua kali tidak pernah diminta.
    pub fn player(&self, video_id: &str) -> Result<Resolved> {
        if !is_video_id(video_id) {
            return Err(Error::BadVideoId(video_id.to_owned()));
        }

        let known = match self.greet() {
            Ok(visitor) => Some(visitor),
            Err(err @ (Error::Network(_) | Error::Io(_))) => return Err(err),
            Err(_) => None,
        };
        let mut answer = self.player_request(video_id, known.as_deref())?;

        if playability_status(&answer) == Some("LOGIN_REQUIRED")
            && let Some(fresh) = visitor_data(&answer).filter(|fresh| known.as_deref() != Some(fresh.as_str()))
        {
            answer = self.player_request(video_id, Some(fresh.as_str()))?;
            *self.visitor.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(fresh);
        }

        parse_player(&answer, video_id)
    }

    fn player_request(&self, video_id: &str, visitor: Option<&str>) -> Result<Value> {
        let fields = json!({ "videoId": video_id, "contentCheckOk": true, "racyCheckOk": true });
        self.ask_visionos("player", visitor, fields, "alamat audio")
    }

    /// Mengirim permintaan sebagai klien visionOS, selalu tanpa akun.
    fn ask_visionos(&self, endpoint: &str, visitor: Option<&str>, fields: Value, what: &'static str) -> Result<Value> {
        let mut client = json!({
            "clientName": VISIONOS_NAME,
            "clientVersion": VISIONOS_VERSION,
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "userAgent": UA_VISIONOS,
            "hl": self.hl,
            "gl": self.gl,
        });
        let mut headers = vec![
            ("User-Agent", UA_VISIONOS),
            ("X-YouTube-Client-Name", VISIONOS_NAME_ID),
            ("X-YouTube-Client-Version", VISIONOS_VERSION),
            ("Origin", "https://www.youtube.com"),
        ];
        if let Some(visitor) = visitor {
            client["visitorData"] = Value::from(visitor);
            headers.push(("X-Goog-Visitor-Id", visitor));
        }
        let mut body = fields;
        body["context"] = json!({ "client": client });
        let url = format!("{}/{endpoint}?prettyPrint=false", self.youtube_api);
        self.post(&url, &headers, &body, what)
    }

    fn post(&self, url: &str, headers: &[(&str, &str)], body: &Value, what: &'static str) -> Result<Value> {
        let reply = self.send(url, headers, body)?;
        reply.body.ok_or(Error::Status { code: reply.code, what })
    }

    /// Mengirim permintaan dan membaca jawabannya, dengan status apa pun.
    ///
    /// Sambungan yang putus sebelum dijawab dicoba sekali lagi. Itu terjadi
    /// kalau server baru saja menutup sambungan lama yang dipakai ulang, atau
    /// komputernya baru bangun dari tidur. Semua permintaan di sini hanya
    /// membaca, jadi aman dikirim dua kali.
    fn send(&self, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Reply> {
        let reply = match self.exchange(url, headers, body) {
            Err(ureq::Error::Io(_) | ureq::Error::ConnectionFailed) => self.exchange(url, headers, body),
            answer => answer,
        };
        Ok(reply?)
    }

    /// Satu permintaan dan jawabannya. Jam server dari jawaban itu dicatat.
    fn exchange(&self, url: &str, headers: &[(&str, &str)], body: &Value) -> std::result::Result<Reply, ureq::Error> {
        let mut request = self.agent.post(url).config().timeout_recv_response(Some(ANSWER_WITHIN)).build();
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = request.send_json(body)?;
        let code = response.status().as_u16();
        let date = response.headers().get("date").and_then(|date| http::parse_date(date.to_str().ok()?));
        if let Some(date) = date {
            self.clock.store(date - unix_now(), Ordering::Relaxed);
        }
        let cookies = response.headers().get_all("set-cookie");
        let cookies = cookies.iter().filter_map(|cookie| cookie.to_str().ok()).map(str::to_owned).collect();
        let body = if code == 200 { Some(response.body_mut().read_json::<Value>()?) } else { None };
        Ok(Reply { code, cookies, body })
    }
}

/// Benar atau salah menurut tanda `logged_in` di jawaban YouTube: apakah
/// jawabannya disusun untuk akun yang sudah masuk. `None` kalau tandanya
/// tidak ada.
fn logged_in(answer: &Value) -> Option<bool> {
    let services = answer.pointer("/responseContext/serviceTrackingParams")?.as_array()?;
    let mut params = services.iter().filter_map(|service| service.get("params")?.as_array()).flatten();
    let param = params.find(|param| param.get("key").and_then(Value::as_str) == Some("logged_in"))?;
    match param.get("value")?.as_str()? {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// Jam komputer ini, dalam detik sejak 1970.
fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64)
}

/// Pengenal pengunjung yang diberikan YouTube di jawabannya.
fn visitor_data(answer: &Value) -> Option<String> {
    answer.pointer("/responseContext/visitorData").and_then(Value::as_str).map(str::to_owned)
}

fn playability_status(answer: &Value) -> Option<&str> {
    answer.pointer("/playabilityStatus/status").and_then(Value::as_str)
}

/// Hasil permintaan yang dijalankan di utas lain. Utas yang berhenti karena
/// panik dianggap permintaan yang gagal.
fn joined<T>(handle: thread::ScopedJoinHandle<'_, Result<T>>) -> Result<T> {
    handle.join().unwrap_or_else(|_| Err(Error::Network("permintaan terhenti sebelum selesai".to_owned())))
}

/// Versi klien web YouTube Music berbentuk `1.TTTTBBHH.01.00`. Server menerima
/// tanggal hari ini (UTC), jadi nomor ini tidak perlu diperbarui lewat rilis
/// aplikasi.
fn web_remix_version() -> String {
    let (year, month, day) = civil_from_days(unix_now() / 86_400);
    format!("1.{year:04}{month:02}{day:02}.01.00")
}

/// Tanggal kalender dari jumlah hari sejak 1 Januari 1970, dengan algoritma
/// `civil_from_days` Howard Hinnant.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// Permintaan yang sampai di YouTube tiruan.
    #[derive(Debug, Clone, Default)]
    struct Asked {
        path: String,
        cookie: String,
        authorization: String,
        visitor: String,
        body: Value,
    }

    impl Asked {
        /// Detik yang ditandatangani, atau nol kalau tanpa tanda tangan.
        fn signed_at(&self) -> i64 {
            let time = self.authorization.strip_prefix("SAPISIDHASH ").and_then(|rest| rest.split('_').next());
            time.map_or(0, |time| time.parse().unwrap())
        }
    }

    /// Jawaban YouTube tiruan: status, header tambahan, dan isi.
    type Said = (u16, Vec<(&'static str, String)>, Value);

    /// YouTube tiruan di komputer ini. `answer` menjawab tiap permintaan.
    /// Mengembalikan klien yang bertanya ke situ dan catatan permintaannya.
    fn fake_youtube(answer: impl Fn(usize, &Asked) -> Said + Send + 'static) -> (Client, Arc<Mutex<Vec<Asked>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let log = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&log);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut asked = Asked { path: line.split(' ').nth(1).unwrap_or("").to_owned(), ..Asked::default() };
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let Some((name, value)) = line.trim_end().split_once(": ") else { break };
                    match name.to_ascii_lowercase().as_str() {
                        "cookie" => asked.cookie = value.to_owned(),
                        "authorization" => asked.authorization = value.to_owned(),
                        "x-goog-visitor-id" => asked.visitor = value.to_owned(),
                        "content-length" => length = value.parse().unwrap(),
                        _ => {}
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                asked.body = serde_json::from_slice(&body).unwrap_or_default();
                let order = seen.lock().unwrap().len();
                seen.lock().unwrap().push(asked.clone());
                let (code, headers, body) = answer(order, &asked);
                let body = body.to_string();
                let mut head =
                    format!("HTTP/1.1 {code} Uji\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
                for (name, value) in headers {
                    head += &format!("{name}: {value}\r\n");
                }
                let _ = stream.write_all(format!("{head}\r\n{body}").as_bytes());
            }
        });
        let agent = Agent::config_builder().http_status_as_error(false).build().new_agent();
        let mut client = Client::new(agent);
        client.music_api = format!("http://{address}");
        client.youtube_api = client.music_api.clone();
        client.confirm_waits = [Duration::from_millis(5); 2];
        let session =
            Session::new(vec![("SAPISID".to_owned(), "kunci/abc".to_owned()), ("SIDCC".to_owned(), "lama".to_owned())]);
        client.set_session(session);
        (client, log)
    }

    /// Jawaban dengan tanda masuk `logged_in`, dan nama akun kalau masuk.
    fn answered(logged_in: bool) -> Value {
        let mut answer = json!({ "responseContext": { "serviceTrackingParams": [
            { "service": "CSI", "params": [{ "key": "c", "value": "WEB_REMIX" }] },
            { "service": "GFEEDBACK", "params": [{ "key": "logged_in", "value": if logged_in { "1" } else { "0" } }] },
        ] } });
        if logged_in {
            answer["header"] =
                json!({ "activeAccountHeaderRenderer": { "accountName": { "simpleText": "Nama Rekaan" } } });
        }
        answer
    }

    /// Header `Date` untuk detik `seconds` sejak 1970, di hari yang sama
    /// dengan contohnya.
    fn date(seconds: i64) -> (&'static str, String) {
        const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
        let rest = seconds.rem_euclid(86_400);
        let (hour, minute, second) = (rest / 3600, rest / 60 % 60, rest % 60);
        let month = MONTHS[month as usize - 1];
        ("Date", format!("Wed, {day:02} {month} {year} {hour:02}:{minute:02}:{second:02} GMT"))
    }

    #[test]
    fn one_unrecognized_answer_does_not_end_the_session() {
        let (client, log) = fake_youtube(|order, _| (200, vec![], answered(order > 0)));
        assert_eq!(client.account().unwrap().name, "Nama Rekaan");
        assert_eq!(log.lock().unwrap().len(), 2, "ditanyakan lagi setelah jawaban pertama");
        assert!(client.signed_in());
        assert!(!client.take_doubt());
    }

    #[test]
    fn the_session_ends_after_every_check_fails() {
        let (client, log) = fake_youtube(|_, _| (200, vec![], answered(false)));
        assert!(matches!(client.account(), Err(Error::SignedOut)));
        assert_eq!(log.lock().unwrap().len(), 1 + CONFIRM_WAITS.len());
        assert!(client.signed_in(), "yang melepas sesinya aplikasi, bukan mesin");
    }

    #[test]
    fn a_wrong_computer_clock_is_corrected() {
        const HOURS: i64 = 7 * 3600;
        // Server hanya mengenali tanda tangan yang waktunya cocok dengan jamnya.
        let (client, log) = fake_youtube(|_, asked| {
            let server = unix_now() + HOURS;
            (200, vec![date(server)], answered((asked.signed_at() - server).abs() < 60))
        });
        assert_eq!(client.account().unwrap().name, "Nama Rekaan");
        assert_eq!(log.lock().unwrap().len(), 2, "sekali dengan jam komputer, sekali dengan jam server");
        client.account().unwrap();
        assert_eq!(log.lock().unwrap().len(), 3, "sesudahnya langsung dengan jam server");
    }

    #[test]
    fn a_clock_that_is_nearly_right_is_left_alone() {
        let (client, log) = fake_youtube(|_, _| (200, vec![date(unix_now() + 5)], answered(true)));
        client.account().unwrap();
        client.account().unwrap();
        let off = log.lock().unwrap().iter().map(|asked| (asked.signed_at() - unix_now()).abs()).max().unwrap();
        assert!(off < 4, "meleset {off} detik");
    }

    #[test]
    fn renewed_cookies_are_sent_and_handed_over_once() {
        let (client, log) = fake_youtube(|order, _| {
            let cookie = format!("SIDCC=baru{order}; Domain=.youtube.com; Path=/; Max-Age=31536000");
            (200, vec![("Set-Cookie", cookie), ("Set-Cookie", "LAIN=1; Domain=.google.com".to_owned())], answered(true))
        });
        client.account().unwrap();
        client.account().unwrap();
        let sent: Vec<String> = log.lock().unwrap().iter().map(|asked| asked.cookie.clone()).collect();
        assert_eq!(sent, ["SAPISID=kunci/abc; SIDCC=lama", "SAPISID=kunci/abc; SIDCC=baru0"]);
        assert_eq!(client.take_refreshed().unwrap().cookie_header(), "SAPISID=kunci/abc; SIDCC=baru1");
        assert_eq!(client.take_refreshed(), None);
    }

    #[test]
    fn cookies_for_an_earlier_session_are_dropped() {
        let (client, _) = fake_youtube(|_, _| (200, vec![], answered(true)));
        let earlier = client.held().unwrap();
        client.set_session(Session::new(vec![("SAPISID".to_owned(), "akun/lain".to_owned())]));
        client.renew(earlier.id, &["SIDCC=punya-akun-lama; Path=/".to_owned()]);
        assert_eq!(client.held().unwrap().session.cookie_header(), "SAPISID=akun/lain");
        assert_eq!(client.take_refreshed(), None);
    }

    #[test]
    fn asks_about_a_session_without_using_it() {
        let (client, log) = fake_youtube(|_, asked| {
            let cookie = ("Set-Cookie", "SIDCC=baru; Path=/".to_owned());
            (200, vec![cookie], answered(asked.cookie.starts_with("SAPISID=akun/lain")))
        });
        client.set_session(None);
        let other = Session::new(vec![("SAPISID".to_owned(), "akun/lain".to_owned())]).unwrap();
        let (session, account) = client.recognize(other).unwrap();
        assert_eq!(account.name, "Nama Rekaan");
        assert_eq!(session.cookie_header(), "SAPISID=akun/lain; SIDCC=baru");
        assert!(!client.signed_in() && client.take_refreshed().is_none());

        let unknown = Session::new(vec![("SAPISID".to_owned(), "tidak/dikenal".to_owned())]).unwrap();
        assert!(matches!(client.recognize(unknown), Err(Error::SignedOut)));
        assert!(!client.take_doubt());
        assert_eq!(log.lock().unwrap().len(), 1 + 1 + CONFIRM_WAITS.len());
    }

    #[test]
    fn pages_for_visitors_raise_a_doubt() {
        let (client, log) = fake_youtube(|_, _| (200, vec![], answered(false)));
        client.browse(BROWSE_HOME, "beranda").unwrap();
        assert_eq!(log.lock().unwrap().len(), 1, "isinya sudah bisa dipakai, tidak ditanyakan ulang");
        assert!(client.take_doubt());
        assert!(!client.take_doubt(), "hanya sekali");
        assert!(matches!(client.library_links(BROWSE_LIBRARY_ALBUMS), Err(Error::SignedOut)), "bukan daftar kosong");
        assert!(matches!(client.library(), Err(Error::SignedOut)));
        assert!(client.take_doubt());
    }

    #[test]
    fn refused_requests_are_repeated_without_the_account() {
        let (client, log) = fake_youtube(|_, asked| {
            if asked.cookie.is_empty() { (200, vec![], answered(false)) } else { (401, vec![], json!({})) }
        });
        client.browse(BROWSE_HOME, "beranda").unwrap();
        let sent: Vec<bool> = log.lock().unwrap().iter().map(|asked| asked.cookie.is_empty()).collect();
        assert_eq!(sent, [false, true]);
        assert!(client.take_doubt());
        assert!(matches!(client.account(), Err(Error::SignedOut)));
    }

    #[test]
    fn other_failures_say_nothing_about_the_session() {
        let (client, log) = fake_youtube(|_, _| (503, vec![], json!({})));
        assert!(matches!(client.account(), Err(Error::Status { code: 503, .. })));
        assert_eq!(log.lock().unwrap().len(), 1);
        assert!(!client.take_doubt());
        assert!(matches!(client.library(), Err(Error::Status { code: 503, .. })));
        assert!(!client.take_doubt());
    }

    #[test]
    fn a_known_session_with_an_unfamiliar_answer_stays() {
        let mut odd = answered(true);
        odd.as_object_mut().unwrap().remove("header");
        let (client, _) = fake_youtube(move |_, _| (200, vec![], odd.clone()));
        assert!(matches!(client.account(), Err(Error::Parse(_))));
        assert!(!client.take_doubt());
    }

    #[test]
    fn requests_name_the_page_they_want() {
        let (client, log) = fake_youtube(|_, _| (200, vec![], answered(true)));
        client.account().unwrap();
        client.set_session(None);
        client.browse(BROWSE_HOME, "beranda").unwrap();
        let log = log.lock().unwrap();
        assert_eq!(log[0].path, "/account/account_menu?prettyPrint=false");
        assert_eq!(log[1].path, "/browse?prettyPrint=false");
        assert!(log[1].cookie.is_empty() && log[1].authorization.is_empty(), "tanpa akun tidak membawa sesi");
    }

    /// Satu rak kartu. Yang dibuka tiap kartunya menurut awalan ID-nya.
    fn carousel(title: &str, ids: &[&str]) -> Value {
        let card = |id: &&str| {
            json!({ "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": format!("Isi {id}") }] },
                "navigationEndpoint": { "browseEndpoint": { "browseId": id } },
            } })
        };
        json!({ "musicCarouselShelfRenderer": {
            "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": { "runs": [{ "text": title }] } } },
            "contents": ids.iter().map(card).collect::<Vec<_>>(),
        } })
    }

    /// Halaman umpan berisi rak-rak `shelves`, dengan lanjutan `next` kalau
    /// ada.
    fn feed(shelves: Vec<Value>, next: Option<&str>) -> Value {
        let mut list = json!({ "contents": shelves });
        if let Some(token) = next {
            list["continuations"] = json!([{ "nextContinuationData": { "continuation": token } }]);
        }
        json!({
            "responseContext": { "visitorData": "pengunjung" },
            "contents": { "singleColumnBrowseResultsRenderer": { "tabs": [
                { "tabRenderer": { "content": { "sectionListRenderer": list } } },
            ] } },
        })
    }

    fn continued(shelves: Vec<Value>, next: Option<&str>) -> Value {
        let list = &feed(shelves, next)["contents"]["singleColumnBrowseResultsRenderer"]["tabs"][0]["tabRenderer"]["content"]
            ["sectionListRenderer"];
        json!({ "continuationContents": { "sectionListContinuation": list } })
    }

    /// Halaman playlist dengan lagu-lagu `ids`.
    fn playlist(ids: &[&str]) -> Value {
        let row = |id: &&str| {
            json!({ "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": id },
                "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": {
                    "text": { "runs": [{ "text": format!("Lagu {id}") }] },
                } }],
            } })
        };
        json!({ "contents": { "twoColumnBrowseResultsRenderer": {
            "tabs": [{ "tabRenderer": { "content": { "sectionListRenderer": { "contents": [
                { "musicResponsiveHeaderRenderer": { "title": { "runs": [{ "text": "Playlist" }] } } },
            ] } } } }],
            "secondaryContents": { "sectionListRenderer": { "contents": [
                { "musicPlaylistShelfRenderer": { "contents": ids.iter().map(row).collect::<Vec<_>>() } },
            ] } },
        } } })
    }

    /// Beranda tiruan. Umpannya tiga halaman, dan rak internasionalnya baru ada
    /// di halaman kedua.
    fn fake_home(asked: &Asked) -> Value {
        let body = &asked.body;
        if let Some(token) = body["continuation"].as_str() {
            let page = match token {
                "dua" => vec![carousel("Rilis baru", &["MPREb_a"]), carousel("Hits Internasional", &["VLpop"])],
                _ => vec![carousel("Hits Sepanjang Masa", &["VLlama"]), carousel("Pesta", &["VLpesta"])],
            };
            return continued(page, (token == "dua").then_some("tiga"));
        }
        match body["browseId"].as_str().unwrap_or("") {
            BROWSE_HOME => {
                let shelves = ["Mix lagu", "Hits Indonesia", "Hujan"].map(|title| carousel(title, &["VLlokal"]));
                feed(shelves.into(), Some("dua"))
            }
            BROWSE_EXPLORE => feed(vec![carousel("Album terbaru", &["MPREb_b"])], None),
            BROWSE_CHARTS => {
                let country = body["formData"]["selectedValues"][0].as_str().unwrap_or("ID");
                let artist = format!("UC{country}");
                let podcast = carousel("Podcast", &["MPSPx"]);
                feed(
                    vec![carousel("Tangga lagu", &["VLtop"]), carousel("Artis teratas", &[artist.as_str()]), podcast],
                    None,
                )
            }
            WORLD_SONGS => playlist(&["_BJpBN9ZReQ", "DPEodkHzH-s"]),
            _ => json!({}),
        }
    }

    /// Satu baris lagu dengan judul, penyanyi, dan gambar.
    fn song_row(id: &str, title: &str, artist: &str, picture: &str) -> Value {
        let column = |text: &str| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": text }] } } });
        json!({ "musicResponsiveListItemRenderer": {
            "playlistItemData": { "videoId": id },
            "flexColumns": [column(title), column(artist)],
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [{ "url": picture, "width": 400 }] } } },
        } })
    }

    fn search_answer(rows: Vec<Value>) -> Value {
        json!({ "contents": { "tabbedSearchResultsRenderer": { "tabs": [{ "tabRenderer": { "content": {
            "sectionListRenderer": { "contents": [{ "musicShelfRenderer": { "contents": rows } }] },
        } } }] } } })
    }

    const STILL: &str = "https://i.ytimg.com/vi/_BJpBN9ZReQ/hqdefault.jpg";
    const COVER: &str = "https://lh3.googleusercontent.com/sampul=w120-h120-l90-rj";

    fn titles(shelves: &[Shelf]) -> Vec<&str> {
        shelves.iter().map(|shelf| shelf.title.as_str()).collect()
    }

    #[test]
    fn home_starts_with_music_from_abroad() {
        let (client, log) = fake_youtube(|_, asked| (200, vec![], fake_home(asked)));
        client.set_session(None);
        let shelves = client.home(HomeMusic::World).unwrap();
        let first = ["Lagu internasional", "Hits Internasional", "Artis teratas di Amerika Serikat"];
        assert_eq!(titles(&shelves)[..3], first);
        assert_eq!(
            titles(&shelves)[3..],
            ["Tangga lagu di Amerika Serikat", "Mix lagu", "Hits Indonesia", "Hujan", "Rilis baru"]
        );
        assert!(shelves[0].cards.iter().all(|card| matches!(card, crate::model::Card::Song(_))));
        assert_eq!(shelves[0].cards.len(), 2);
        assert_eq!(shelves[2].cards[0].title(), "Isi UCUS", "penyanyi dari tangga lagu Amerika");
        // Lanjutan kedua tidak diminta: raknya sudah lima, dan yang
        // internasional sudah ada.
        assert_eq!(log.lock().unwrap().len(), 4);
    }

    #[test]
    fn album_recordings_are_looked_up_without_the_account() {
        let (client, log) = fake_youtube(|_, _| {
            let rows = vec![
                song_row("aaaaaaaaaa1", "Kota Hujan (Live)", "Rara", COVER),
                song_row("aaaaaaaaaa2", "Kota Hujan", "Rara", COVER),
            ];
            (200, vec![], search_answer(rows))
        });
        let rows = search_answer(vec![song_row("bbbbbbbbbb1", "Kota Hujan (Official Video)", "Rara", STILL)]);
        let video = parse_search_songs(&rows).remove(0);
        assert!(client.signed_in());
        assert_eq!(client.album_recording(&video).unwrap().unwrap().video_id, "aaaaaaaaaa2");
        let other = Song { title: "Lagu Lain".to_owned(), ..video };
        assert_eq!(client.album_recording(&other).unwrap(), None);
        let log = log.lock().unwrap();
        assert_eq!(log[0].body["query"], "Kota Hujan Rara");
        assert!(log.iter().all(|asked| asked.cookie.is_empty() && asked.authorization.is_empty()));
    }

    #[test]
    fn home_can_start_with_what_is_popular_nearby() {
        let (client, _) = fake_youtube(|_, asked| (200, vec![], fake_home(asked)));
        client.set_session(None);
        let shelves = client.home(HomeMusic::Local).unwrap();
        assert_eq!(titles(&shelves)[..4], ["Mix lagu", "Album terbaru", "Tangga lagu", "Hits Indonesia"]);
        assert!(!titles(&shelves).contains(&"Lagu internasional"));
        assert_eq!(shelves.iter().find(|shelf| shelf.title == "Artis teratas").unwrap().cards[0].title(), "Isi UCID");
    }

    #[test]
    fn home_of_an_account_is_its_own_feed() {
        let (client, log) = fake_youtube(|_, asked| (200, vec![], fake_home(asked)));
        let shelves = client.home(HomeMusic::World).unwrap();
        assert_eq!(titles(&shelves)[..3], ["Mix lagu", "Hits Indonesia", "Hujan"], "urutannya dari YouTube");
        assert_eq!(shelves.len(), 7);
        assert_eq!(log.lock().unwrap().len(), 3, "umpannya saja, sampai habis");

        // Umpan akun baru yang hanya berisi satu rak dilengkapi.
        let (client, _) = fake_youtube(|_, asked| {
            let own = asked.body["browseId"] == BROWSE_HOME && !asked.cookie.is_empty();
            let short = || feed(vec![carousel("Putar lagi", &["VLsendiri"])], None);
            (200, vec![], if own { short() } else { fake_home(asked) })
        });
        let shelves = client.home(HomeMusic::World).unwrap();
        assert_eq!(titles(&shelves)[..3], ["Putar lagi", "Lagu internasional", "Artis teratas di Amerika Serikat"]);
    }

    #[test]
    fn home_leaves_out_what_does_not_load() {
        let (client, _) = fake_youtube(|_, asked| {
            let fine = asked.body["browseId"] == BROWSE_HOME || asked.body["continuation"].is_string();
            if fine { (200, vec![], fake_home(asked)) } else { (500, vec![], json!({})) }
        });
        client.set_session(None);
        let shelves = client.home(HomeMusic::World).unwrap();
        assert_eq!(titles(&shelves)[..2], ["Hits Internasional", "Mix lagu"]);

        let (client, _) = fake_youtube(|_, _| (500, vec![], json!({})));
        client.set_session(None);
        for music in [HomeMusic::World, HomeMusic::Local] {
            assert!(matches!(client.home(music), Err(Error::Status { code: 500, .. })));
        }
    }

    /// Jawaban `player` atau `visitor_id` tiruan yang memberi pengenal
    /// `visitor`.
    fn greeted(visitor: &str, status: &str) -> Value {
        json!({ "responseContext": { "visitorData": visitor }, "playabilityStatus": { "status": status } })
    }

    #[test]
    fn songs_are_asked_for_once_after_a_greeting() {
        let (client, log) = fake_youtube(|_, _| (200, vec![], greeted("pengunjung", "UNPLAYABLE")));
        assert_eq!(client.greet().unwrap(), "pengunjung");
        for _ in 0..2 {
            assert!(matches!(client.player("_BJpBN9ZReQ"), Err(Error::Unplayable { .. })));
        }
        let asked = log.lock().unwrap().clone();
        let paths: Vec<&str> = asked.iter().map(|asked| asked.path.split('?').next().unwrap()).collect();
        assert_eq!(paths, ["/visitor_id", "/player", "/player"], "salamnya hanya sekali");
        assert_eq!(asked[2].visitor, "pengunjung");
        assert!(asked.iter().all(|asked| asked.cookie.is_empty() && asked.authorization.is_empty()), "tanpa akun");
    }

    #[test]
    fn a_refused_visitor_is_replaced_once() {
        let (client, log) = fake_youtube(|order, _| match order {
            0 => (404, vec![], json!({})),
            order => (200, vec![], greeted(&format!("baru{order}"), "LOGIN_REQUIRED")),
        });
        // Tanpa salam pun tetap bisa, tetapi tidak pernah lebih dari dua kali.
        assert!(
            matches!(client.player("_BJpBN9ZReQ"), Err(Error::Unplayable { status, .. }) if status == "LOGIN_REQUIRED")
        );
        let visitors: Vec<String> = log.lock().unwrap().iter().map(|asked| asked.visitor.clone()).collect();
        assert_eq!(visitors, ["", "", "baru1"]);
        assert_eq!(client.greet().unwrap(), "baru1");
    }

    #[test]
    fn a_dropped_connection_is_tried_once_more() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let count = Arc::new(AtomicU64::new(0));
        let seen = Arc::clone(&count);
        thread::spawn(move || {
            for stream in listener.incoming() {
                drop(stream);
                seen.fetch_add(1, Ordering::Relaxed);
            }
        });
        let mut client = Client::new(Agent::config_builder().build().new_agent());
        client.youtube_api = format!("http://{address}");
        assert!(matches!(client.player("_BJpBN9ZReQ"), Err(Error::Network(_))));
        assert_eq!(count.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn calendar_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(civil_from_days(20_808), (2026, 12, 21));
        assert_eq!(civil_from_days(20_819), (2027, 1, 1));
        assert_eq!(civil_from_days(47_541), (2100, 3, 1));
    }

    #[test]
    fn client_version_shape() {
        let version = web_remix_version();
        let parts: Vec<&str> = version.split('.').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[0], "1");
        assert_eq!(parts[1].len(), 8);
        assert!(parts[1].bytes().all(|b| b.is_ascii_digit()));
        assert_eq!(&parts[2..], ["01", "00"]);
    }

    #[test]
    fn rejects_bad_video_id_without_network() {
        let client = Client::new(crate::http::new_agent());
        assert!(matches!(client.player("bukan id"), Err(Error::BadVideoId(_))));
    }
}
