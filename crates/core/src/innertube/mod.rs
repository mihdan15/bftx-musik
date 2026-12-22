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

mod browse;
mod library;
mod next;
mod player;
mod search;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use ureq::Agent;

use crate::account::{ORIGIN, Session};
use crate::error::{Error, Result};
use crate::http::UA_WEB;
use crate::model::{
    Account, AccountLibrary, Explore, Link, Mood, Page, Resolved, SearchKind, Shelf, Song, Target, is_video_id,
};

pub use browse::{parse_feed, parse_moods, parse_page};
pub use library::{library_continuation, parse_account, parse_library_links, parse_library_songs};
pub use next::{parse_lyrics_id, parse_lyrics_page, parse_radio};
pub use player::{parse_formats, parse_player};
pub use search::{parse_search_links, parse_search_songs, parse_suggestions};

const MUSIC_API: &str = "https://music.youtube.com/youtubei/v1";
const YOUTUBE_API: &str = "https://www.youtube.com/youtubei/v1";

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
const MAX_HOME_SHELVES: usize = 10;
/// Umpan beranda tidak dilanjutkan lagi kalau raknya sudah sebanyak ini.
const ENOUGH_FEED_SHELVES: usize = 5;
/// Paling banyak lanjutan umpan beranda yang diminta.
const MAX_FEED_CONTINUATIONS: usize = 2;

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
    /// Pengenal pengunjung anonim dari YouTube. Diisi oleh jawaban pertama
    /// `player` dan dipakai ulang selama aplikasi berjalan.
    visitor: Mutex<Option<String>>,
    /// Sesi akun Google, kalau pengguna sudah masuk.
    session: RwLock<Option<Arc<Session>>>,
    /// YouTube menolak sesi akun sejak terakhir ditanya lewat
    /// [`Client::take_rejected`].
    rejected: AtomicBool,
}

impl Client {
    pub fn new(agent: Agent) -> Client {
        Client {
            agent,
            hl: "id".to_owned(),
            gl: "ID".to_owned(),
            visitor: Mutex::new(None),
            session: RwLock::new(None),
            rejected: AtomicBool::new(false),
        }
    }

    /// Memakai sesi akun Google untuk permintaan berikutnya, atau kembali
    /// tanpa akun.
    pub fn set_session(&self, session: Option<Session>) {
        *self.session.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = session.map(Arc::new);
        self.rejected.store(false, Ordering::Relaxed);
    }

    /// Ada sesi akun yang dipakai.
    pub fn signed_in(&self) -> bool {
        self.session().is_some()
    }

    /// Benar sekali setelah YouTube menolak sesi akun. Sesinya sudah
    /// dilepas saat itu, dan permintaannya diulang tanpa akun.
    pub fn take_rejected(&self) -> bool {
        self.rejected.swap(false, Ordering::Relaxed)
    }

    /// Nama dan foto akun yang sedang dipakai. Sekaligus memastikan YouTube
    /// masih mengenali sesinya.
    pub fn account(&self) -> Result<Account> {
        if !self.signed_in() {
            return Err(Error::SignedOut);
        }
        let answer = self.music("account/account_menu", None, json!({}), "akun")?;
        if !self.signed_in() {
            return Err(Error::SignedOut);
        }
        parse_account(&answer).ok_or(Error::SignedOut)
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
            let history = self.browse(BROWSE_HISTORY, "riwayat").map(|answer| parse_library_songs(&answer));
            ([joined(playlists), joined(albums), joined(artists)], history)
        });
        if !self.signed_in() {
            return Err(Error::SignedOut);
        }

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

    /// Rak-rak beranda YouTube Music untuk pengunjung tanpa akun.
    ///
    /// Umpan beranda tanpa akun hanya berisi beberapa rak, jadi halaman
    /// jelajah dan tangga lagu ikut diminta, bersamaan. Rak dari ketiganya
    /// diambil bergiliran sampai paling banyak sepuluh. Sumber yang gagal
    /// dilewati. Galat hanya dikembalikan kalau tidak ada rak sama sekali.
    pub fn home(&self) -> Result<Vec<Shelf>> {
        let sources = thread::scope(|scope| {
            let explore = scope.spawn(|| self.feed(BROWSE_EXPLORE));
            let charts = scope.spawn(|| self.feed(BROWSE_CHARTS));
            let feed = self.home_feed();
            [feed, joined(explore), joined(charts)]
        });

        let mut failure = None;
        let mut found = Vec::new();
        for source in sources {
            match source {
                Ok(shelves) => found.push(shelves),
                Err(err) => failure = failure.or(Some(err)),
            }
        }
        let shelves = browse::arrange(found, MAX_HOME_SHELVES);
        if shelves.is_empty() {
            return Err(failure.unwrap_or_else(|| Error::Parse("beranda tidak memuat rak yang dikenal".to_owned())));
        }
        Ok(shelves)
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
        let mut answer = self.browse(browse_id, "pustaka")?;
        let mut links = parse_library_links(&answer);
        for _ in 1..MAX_LIBRARY_PAGES {
            let Some(token) = library_continuation(&answer) else { break };
            let Ok(next) = self.music("browse", None, json!({ "continuation": token }), "pustaka") else { break };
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

    /// Umpan beranda, ditambah lanjutannya selama raknya masih sedikit.
    fn home_feed(&self) -> Result<Vec<Shelf>> {
        let mut answer = self.browse(BROWSE_HOME, "beranda")?;
        let mut shelves = parse_feed(&answer);

        // Lanjutan hanya dijawab kalau permintaannya membawa pengenal
        // pengunjung anonim dari jawaban pertama. Pengenal itu dipakai untuk
        // lanjutan umpan ini saja dan tidak disimpan.
        let visitor = answer.pointer("/responseContext/visitorData").and_then(Value::as_str).map(str::to_owned);
        let Some(visitor) = visitor else { return Ok(shelves) };
        for _ in 0..MAX_FEED_CONTINUATIONS {
            if shelves.len() >= ENOUGH_FEED_SHELVES {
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
    /// Kalau YouTube menolak sesinya (401), sesi itu dilepas, ditandai
    /// ditolak, dan permintaannya diulang tanpa akun.
    fn music(&self, endpoint: &str, visitor: Option<&str>, fields: Value, what: &'static str) -> Result<Value> {
        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": web_remix_version(),
            "hl": self.hl,
            "gl": self.gl,
        });
        let mut headers = vec![("User-Agent", UA_WEB), ("Origin", ORIGIN)];
        if let Some(visitor) = visitor {
            client["visitorData"] = Value::from(visitor);
            headers.push(("X-Goog-Visitor-Id", visitor));
        }
        let mut body = fields;
        body["context"] = json!({ "client": client });
        let url = format!("{MUSIC_API}/{endpoint}?prettyPrint=false");

        let Some(session) = self.session() else { return self.post(&url, &headers, &body, what) };
        let (cookie, authorization) = (session.cookie_header(), session.authorization());
        let mut signed = headers.clone();
        signed.extend([
            ("Cookie", cookie.as_str()),
            ("Authorization", authorization.as_str()),
            ("X-Goog-AuthUser", "0"),
            ("X-Origin", ORIGIN),
        ]);
        match self.post(&url, &signed, &body, what) {
            Err(Error::Status { code: 401, .. }) => {
                self.drop_session(&session);
                self.post(&url, &headers, &body, what)
            }
            outcome => outcome,
        }
    }

    fn session(&self) -> Option<Arc<Session>> {
        self.session.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Melepas `session` yang ditolak YouTube, kalau belum diganti sesi lain.
    fn drop_session(&self, session: &Arc<Session>) {
        let mut current = self.session.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        if current.as_ref().is_some_and(|current| Arc::ptr_eq(current, session)) {
            *current = None;
            self.rejected.store(true, Ordering::Relaxed);
        }
    }

    /// Meminta alamat audio sebuah lagu.
    ///
    /// YouTube menolak permintaan yang tidak membawa `visitorData` yang
    /// dikenalnya dengan status `LOGIN_REQUIRED`, tetapi jawaban penolakan itu
    /// membawa `visitorData` baru. Permintaan kedua dengan nilai itu diterima.
    /// Jadi permintaan pertama sejak aplikasi dibuka butuh dua kali jalan,
    /// sesudahnya satu kali.
    pub fn player(&self, video_id: &str) -> Result<Resolved> {
        if !is_video_id(video_id) {
            return Err(Error::BadVideoId(video_id.to_owned()));
        }

        let known = self.visitor();
        let mut answer = self.player_request(video_id, known.as_deref())?;

        if playability_status(&answer) == Some("LOGIN_REQUIRED") {
            let fresh = answer.pointer("/responseContext/visitorData").and_then(Value::as_str).map(str::to_owned);
            if let Some(fresh) = fresh
                && known.as_deref() != Some(fresh.as_str())
            {
                answer = self.player_request(video_id, Some(fresh.as_str()))?;
                self.set_visitor(Some(fresh));
            }
        }

        parse_player(&answer, video_id)
    }

    fn player_request(&self, video_id: &str, visitor: Option<&str>) -> Result<Value> {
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
        let body = json!({
            "context": { "client": client },
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        let url = format!("{YOUTUBE_API}/player?prettyPrint=false");
        self.post(&url, &headers, &body, "alamat audio")
    }

    fn post(&self, url: &str, headers: &[(&str, &str)], body: &Value, what: &'static str) -> Result<Value> {
        let mut request = self.agent.post(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = request.send_json(body)?;
        let code = response.status().as_u16();
        if code != 200 {
            return Err(Error::Status { code, what });
        }
        Ok(response.body_mut().read_json::<Value>()?)
    }

    fn visitor(&self) -> Option<String> {
        self.visitor.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn set_visitor(&self, visitor: Option<String>) {
        *self.visitor.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = visitor;
    }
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
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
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
    use super::*;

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
