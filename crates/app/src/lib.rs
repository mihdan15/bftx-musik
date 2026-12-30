//! Jendela aplikasi BFTX Musik.
//!
//! [`view`] menggambar jendela dari keadaan yang diberikan. [`App`]
//! menyambungkannya ke mesin: beranda, hasil cari, dan halaman dimuat di utas
//! sendiri, sampul dimuat oleh [`images`], dan lagu diputar oleh pengendali
//! pemutar di mesin.
//!
//! Pekerjaan yang tidak menggambar, seperti mencatat riwayat putar, kontrol
//! media Windows, dan ikon baki, dijalankan di [`App::tick`]. Bagian itu tetap
//! jalan selama jendelanya disembunyikan ke baki.

pub mod browser;
mod checkup;
#[cfg(windows)]
mod cover;
pub mod crash;
pub mod dialog;
mod explore;
mod gerak;
#[cfg(windows)]
pub mod gpu;
pub mod identity;
pub mod images;
pub mod island;
pub mod login;
pub mod logo;
pub mod media;
mod mini;
pub mod news;
pub mod offline;
mod own;
mod pages;
mod paint;
mod parts;
mod place;
mod playing;
pub mod playlists;
mod profile;
mod reorder;
mod roll;
mod scale;
mod settings;
pub mod sing;
pub mod single;
mod soft;
mod stage;
pub mod store;
pub mod theme;
mod ticker;
pub mod tray;
pub mod vault;
pub mod view;
mod widgets;
pub mod window;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use bftx_musik_core::account::Session;
use bftx_musik_core::lyrics::Found;
use bftx_musik_core::model::{
    Account, AccountLibrary, Explore, HomeMusic, Link, Mood, Page, SearchKind, Shelf, Song, Target,
};
use bftx_musik_core::offline::Saving;
use bftx_musik_core::player::{Change, Player, Snapshot, Status};
use bftx_musik_core::translate::Translation;
use bftx_musik_core::{Engine, Error, equalizer, guard, palette, recording, update};

use crate::checkup::Checkups;
use crate::images::{Fetcher, Images};
use crate::media::{Command, MediaControls};
use crate::offline::{Files, Kept, LIMIT, Offline, Trouble, Turns, Verdict};
use crate::playlists::{PlaylistId, Playlists};
use crate::single::{Ask, Asks};
use crate::store::{Library, MiniLook, SavedAccount, Session as LastSession, Settings, Store};
use crate::tray::{Tray, TrayCommand};
use crate::view::{
    AccountState, Action, Content, Load, Route, SearchResults, Setting, SleepChoice, SleepShown, Slide, UpdateState,
    ViewState, WindowAction,
};

/// Nama aplikasi, dipakai untuk judul jendela.
pub const NAME: &str = "BFTX Musik";

/// Ukuran jendela saat pertama kali dibuka, dan yang paling kecil.
const WINDOW: [f32; 2] = [1180.0, 760.0];
const SMALLEST: [f32; 2] = [900.0, 600.0];

/// Pengaturan jendela dengan ukuran jendela terakhir yang diingat `store`.
pub fn options_for(store: &Store) -> window::Options {
    let settings = store.load_settings();
    let size = settings.window.map_or(WINDOW, |[width, height]| [width.max(SMALLEST[0]), height.max(SMALLEST[1])]);
    let viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_inner_size(size)
        .with_maximized(settings.maximized)
        .with_min_inner_size(SMALLEST)
        // Bilah judul Windows diganti bilah atas aplikasi sendiri.
        .with_decorations(false);
    window::Options { viewport, icon: logo::icon, graphics_lost: crash::lose_graphics }
}

/// Membuka jendela dan menjalankan aplikasi sampai jendelanya ditutup.
///
/// Kalau aplikasinya sudah terbuka dengan folder data yang sama, jendela itu
/// yang ditampilkan dan fungsi ini langsung kembali. Kalau jendelanya tidak
/// bisa dibuka, pesannya sudah tampil saat fungsi ini kembali.
///
/// Sebelum jendelanya dibuat, aplikasi ini memakai pengenal `BFTX.Musik` dan
/// memastikan pintasannya ada di menu Start, kalau pintasan itu dipakai. Dari
/// situ Windows membaca namanya untuk kontrol media.
pub fn run() -> Result<(), window::Error> {
    run_as(Store::locate(), |_| {}, |app| Box::new(app))
}

/// Seperti [`run`] dengan simpanan `store`. `place` mengubah pengaturan
/// jendelanya dan `wrap` membungkus aplikasinya, untuk pemeriksaan.
pub fn run_as(
    store: Store,
    place: impl FnOnce(&mut window::Options),
    wrap: impl FnOnce(App) -> Box<dyn window::Program>,
) -> Result<(), window::Error> {
    crash::watch(&store);
    let Some(held) = single::claim(&store) else { return Ok(()) };
    login::clean_leftovers();
    if store.wants_start_menu(&store.load_settings()) {
        identity::prepare();
    }
    let mut options = options_for(&store);
    place(&mut options);
    let listener = &held;
    let outcome = window::run(options, move |ctx, frame| {
        crash::uses_graphics(frame.graphics());
        let mut app = App::with_store(ctx, store);
        let wake = ctx.clone();
        app.asks = listener.listen(move || wake.request_repaint());
        wrap(app)
    });
    crash::closing();
    if let Err(err) = &outcome {
        crash::window_failed(err);
    }
    outcome
}

/// Halaman yang disimpan, supaya kembali ke sana tidak memuat ulang.
const PAGES_KEPT: usize = 24;
/// Panjang riwayat untuk tombol kembali.
const HISTORY_KEPT: usize = 60;
/// Lirik yang diingat, untuk lagu-lagu terakhir. Terjemahan dan bacaan
/// Latinnya masing-masing sebanyak ini juga.
const LYRICS_KEPT: usize = 40;
/// Lagu yang isi tab Terkait-nya diingat.
const RELATED_KEPT: usize = 24;
/// Halaman suasana yang diingat.
const MOODS_KEPT: usize = 24;
/// Versi baru dicari sesering ini.
const UPDATE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Pengaturan yang berubah disimpan setelah tidak berubah selama ini.
const SETTINGS_SETTLE: Duration = Duration::from_secs(2);
/// Saran pencarian diminta setelah pengetikan berhenti selama ini.
const SUGGEST_WAIT: Duration = Duration::from_millis(180);
/// Lama keterangan singkat di atas bilah pemutar tampil, dan lama untuk tiap
/// hurufnya kalau panjang.
const NOTICE_SHOWN: Duration = Duration::from_millis(2600);
const NOTICE_LETTER: Duration = Duration::from_millis(60);
/// Selama lagu berjalan, posisinya di sesi terakhir diperbarui sesering ini.
const SESSION_EVERY: Duration = Duration::from_secs(20);
/// Lagu offline yang belum sempat tersimpan dilanjutkan sesudah aplikasinya
/// terbuka selama ini, supaya tidak berebut jaringan dengan lagu pertama.
const OFFLINE_AFTER: Duration = Duration::from_secs(10);
/// Kuki sesi akun yang diperbarui YouTube disimpan paling sering sekali dalam
/// selang ini.
const ACCOUNT_EVERY: Duration = Duration::from_secs(60);
/// Nama akun sebelum YouTube Music memberi tahu namanya.
const UNNAMED: &str = "Akun Google";

/// Yang diminta ke mesin. Dijalankan di utas tersendiri.
#[derive(Clone)]
enum Request {
    /// `home` membedakan permintaan beranda yang sudah disusul yang lain.
    Home {
        home: u64,
        music: HomeMusic,
    },
    Songs {
        search: u64,
        query: String,
    },
    Links {
        search: u64,
        kind: SearchKind,
        query: String,
    },
    Page(Target),
    Lyrics {
        song: Song,
        length: Option<Duration>,
    },
    /// Nama akun Google yang dipakai dan isi pustaka YouTube Music-nya.
    /// `generation` membedakan jawaban untuk sesi yang sudah diganti.
    Account {
        generation: u64,
    },
    /// Buka jendela masuk Google dan tunggu sampai selesai.
    SignIn,
    /// Akun `session`, yang belum dipakai: sesi yang baru didapat, atau yang
    /// terakhir ditolak YouTube.
    Recognize {
        generation: u64,
        session: Session,
    },
    /// Saran pencarian untuk teks yang sedang diketik.
    Suggest {
        text: String,
    },
    /// Radio lagu `song`. `radio` membedakan radio yang sudah disusul
    /// pilihan lain.
    Radio {
        radio: u64,
        song: Song,
    },
    Explore,
    Mood(Mood),
    /// Rekaman album dari lagu yang gambarnya cuplikan video, untuk
    /// sampulnya.
    Recording(Song),
    /// Terjemahan baris-baris lirik `lines` ke bahasa `to`.
    Translate {
        video_id: String,
        to: String,
        lines: Vec<String>,
    },
    /// Bacaan Latin baris-baris lirik `lines`.
    Latin {
        video_id: String,
        lines: Vec<String>,
    },
    /// Yang terkait dengan lagu ini.
    Related {
        video_id: String,
    },
    /// Simpan `song` untuk didengar tanpa internet, dengan gambar di
    /// `covers`. `lyrics` liriknya, kalau sudah ada. `number` nomor
    /// penyimpanannya.
    Keep {
        number: u64,
        song: Song,
        covers: Vec<String>,
        lyrics: Option<Found>,
        saving: Arc<Saving>,
    },
    /// Simpan gambar ini untuk sebuah lagu offline.
    KeepCover(String),
    /// Nomor versi terbaru aplikasi.
    Update,
}

/// Jawaban sebuah [`Request`].
enum Arrival {
    Home {
        home: u64,
        shelves: Load<Vec<Shelf>>,
    },
    Songs {
        search: u64,
        songs: Load<Vec<Song>>,
    },
    Links {
        search: u64,
        kind: SearchKind,
        links: Load<Vec<Link>>,
    },
    Page {
        target: Target,
        page: Load<Page>,
    },
    Lyrics {
        video_id: String,
        lyrics: Load<Option<Found>>,
    },
    Related {
        video_id: String,
        shelves: Load<Vec<Shelf>>,
    },
    Account {
        generation: u64,
        outcome: Result<(Account, Load<AccountLibrary>), Error>,
    },
    SignIn(login::SignIn),
    /// Akun `session`. Sesi di dalam hasilnya membawa kuki terbarunya.
    Recognize {
        generation: u64,
        session: Session,
        outcome: Result<(Session, Account), Error>,
    },
    Suggest {
        text: String,
        found: Vec<String>,
    },
    Radio {
        radio: u64,
        song: Song,
        songs: Result<Vec<Song>, Error>,
    },
    Explore(Load<Explore>),
    Mood {
        params: String,
        shelves: Load<Vec<Shelf>>,
    },
    Recording {
        video_id: String,
        found: Result<Option<Song>, Error>,
    },
    Translate {
        video_id: String,
        to: String,
        found: Load<Translation>,
    },
    Latin {
        video_id: String,
        found: Load<Vec<Option<String>>>,
    },
    Kept {
        number: u64,
        video_id: String,
        outcome: Result<(), Trouble>,
    },
    KeptCover,
    Update(Result<String, Error>),
}

impl Request {
    /// Menjalankan permintaan. Boleh menunggu jaringan.
    fn run(self, engine: &Engine, files: &Files) -> Arrival {
        match self {
            Request::Home { home, music } => Arrival::Home { home, shelves: loaded(engine.home(music)) },
            Request::Songs { search, query } => Arrival::Songs { search, songs: loaded(engine.search_songs(&query)) },
            Request::Links { search, kind, query } => {
                Arrival::Links { search, kind, links: loaded(engine.search_links(&query, kind)) }
            }
            Request::Page(target) => {
                let page = loaded(engine.open(&target));
                Arrival::Page { target, page }
            }
            Request::Lyrics { song, length } => {
                let kept = files.lyrics(&song.video_id);
                let lyrics = kept.map_or_else(|| loaded(engine.lyrics(&song, length)), |kept| Load::Ready(Some(kept)));
                Arrival::Lyrics { video_id: song.video_id, lyrics }
            }
            Request::Account { generation } => {
                let outcome = engine.account().map(|account| (account, loaded(engine.youtube_library())));
                Arrival::Account { generation, outcome }
            }
            Request::SignIn => Arrival::SignIn(login::sign_in()),
            Request::Recognize { generation, session } => {
                let outcome = engine.recognize(session.clone());
                Arrival::Recognize { generation, session, outcome }
            }
            // Saran yang gagal dimuat tidak perlu diberitahukan: kolom cari
            // tetap bisa dipakai tanpanya.
            Request::Suggest { text } => {
                let found = engine.search_suggestions(&text).unwrap_or_default();
                Arrival::Suggest { text, found }
            }
            Request::Radio { radio, song } => {
                let songs = engine.radio(&song.video_id);
                Arrival::Radio { radio, song, songs }
            }
            Request::Explore => Arrival::Explore(loaded(engine.explore())),
            Request::Mood(mood) => {
                let shelves = loaded(engine.mood(&mood));
                Arrival::Mood { params: mood.params, shelves }
            }
            Request::Recording(song) => {
                let found = engine.album_recording(&song);
                Arrival::Recording { video_id: song.video_id, found }
            }
            Request::Translate { video_id, to, lines } => {
                let found = translated(engine.translate_lyrics(&lines, &to));
                Arrival::Translate { video_id, to, found }
            }
            Request::Latin { video_id, lines } => {
                let found = translated(engine.romanize_lyrics(&lines));
                Arrival::Latin { video_id, found }
            }
            Request::Related { video_id } => {
                let shelves = loaded(engine.related(&video_id));
                Arrival::Related { video_id, shelves }
            }
            Request::Keep { number, song, covers, lyrics, saving } => {
                let outcome = files.keep(engine, &song, &covers, lyrics, &saving);
                Arrival::Kept { number, video_id: song.video_id, outcome }
            }
            Request::KeepCover(url) => {
                files.keep_cover(engine, &url);
                Arrival::KeptCover
            }
            Request::Update => Arrival::Update(engine.latest_version()),
        }
    }

    /// Jawaban untuk permintaan yang tidak sempat dijalankan.
    fn failed(self, detail: &str) -> Arrival {
        match self {
            Request::Home { home, .. } => Arrival::Home { home, shelves: failed(detail) },
            Request::Songs { search, .. } => Arrival::Songs { search, songs: failed(detail) },
            Request::Links { search, kind, .. } => Arrival::Links { search, kind, links: failed(detail) },
            Request::Page(target) => Arrival::Page { target, page: failed(detail) },
            Request::Lyrics { song, .. } => Arrival::Lyrics { video_id: song.video_id, lyrics: failed(detail) },
            Request::Account { generation } => {
                Arrival::Account { generation, outcome: Err(Error::Network(detail.to_owned())) }
            }
            Request::SignIn => Arrival::SignIn(login::SignIn::Failed(login::STOPPED.to_owned())),
            Request::Recognize { generation, session } => {
                Arrival::Recognize { generation, session, outcome: Err(Error::Network(detail.to_owned())) }
            }
            Request::Suggest { text } => Arrival::Suggest { text, found: Vec::new() },
            Request::Radio { radio, song } => {
                Arrival::Radio { radio, song, songs: Err(Error::Network(detail.to_owned())) }
            }
            Request::Explore => Arrival::Explore(failed(detail)),
            Request::Mood(mood) => Arrival::Mood { params: mood.params, shelves: failed(detail) },
            Request::Recording(song) => {
                Arrival::Recording { video_id: song.video_id, found: Err(Error::Network(detail.to_owned())) }
            }
            Request::Translate { video_id, to, .. } => Arrival::Translate { video_id, to, found: failed(detail) },
            Request::Latin { video_id, .. } => Arrival::Latin { video_id, found: failed(detail) },
            Request::Related { video_id } => Arrival::Related { video_id, shelves: failed(detail) },
            Request::Keep { number, song, .. } => {
                Arrival::Kept { number, video_id: song.video_id, outcome: Err(Trouble::Never) }
            }
            Request::KeepCover(_) => Arrival::KeptCover,
            Request::Update => Arrival::Update(Err(Error::Network(detail.to_owned()))),
        }
    }
}

fn loaded<T>(outcome: Result<T, Error>) -> Load<T> {
    match outcome {
        Ok(value) => Load::Ready(value),
        Err(err) => Load::Failed { offline: matches!(err, Error::Network(_)), detail: err.to_string() },
    }
}

fn failed<T>(detail: &str) -> Load<T> {
    Load::Failed { offline: false, detail: detail.to_owned() }
}

/// Seperti [`loaded`] untuk Google Terjemahan, dengan keterangan yang bisa
/// ditampilkan di atas lirik.
fn translated<T>(outcome: Result<T, Error>) -> Load<T> {
    let detail = match &outcome {
        Err(Error::Status { code: 403 | 429 | 503, .. }) => {
            "Google Terjemahan sedang menolak permintaan. Coba lagi beberapa menit lagi."
        }
        Err(Error::Network(_)) | Ok(_) => return loaded(outcome),
        Err(_) => "Google Terjemahan tidak memberi jawaban yang bisa dibaca.",
    };
    failed(detail)
}

/// Detik sejak 1970 menurut jam komputer.
fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Lama sampai versi baru perlu dicari lagi, kalau terakhir dicari pada detik
/// `checked`. Jam komputer yang mundur dianggap sudah waktunya.
fn until_update_check(checked: Option<u64>, now: u64) -> Duration {
    match checked.and_then(|checked| now.checked_sub(checked)) {
        Some(since) => UPDATE_EVERY.saturating_sub(Duration::from_secs(since)),
        None => Duration::ZERO,
    }
}

/// Kartu kecil untuk sebuah halaman yang sudah dimuat.
pub(crate) fn link_to(page: &Page) -> Link {
    Link {
        target: page.target.clone(),
        title: page.title.clone(),
        subtitle: page.subtitle.clone(),
        thumbnail: page.thumbnail.clone(),
    }
}

/// Antrean radio: lagu `song` lebih dulu, lalu lagu serupanya tanpa lagu itu
/// sendiri.
fn radio_queue(song: Song, similar: Vec<Song>) -> Vec<Song> {
    let mut queue = vec![song];
    for found in similar {
        if !queue.iter().any(|kept| kept.video_id == found.video_id) {
            queue.push(found);
        }
    }
    queue
}

/// Bilangan mana saja di bawah `count`, dari jam komputer.
fn any_below(count: usize) -> usize {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.subsec_nanos());
    // Jam Windows maju tiap 100 nanodetik.
    (nanos / 100) as usize % count.max(1)
}

/// Menit timer tidur sebagai teks: `30 menit` atau `1 jam`.
fn minutes_text(minutes: u32) -> String {
    if minutes.is_multiple_of(60) { format!("{} jam", minutes / 60) } else { format!("{minutes} menit") }
}

/// Gambar lagu yang sedang diputar: sampul albumnya, atau gambar lagunya
/// sendiri kalau albumnya belum ketemu.
fn cover_of<'a>(library: &'a Library, player: &'a Snapshot) -> Option<&'a str> {
    let song = player.song.as_ref()?;
    library.cover_of(&song.video_id).or(song.thumbnail.as_deref())
}

/// Judul jendela: lagu yang sedang dimuat atau diputar, supaya terbaca dari
/// bilah tugas. Tanpa lagu, nama aplikasi.
fn window_title(player: &Snapshot) -> String {
    match &player.song {
        None => NAME.to_owned(),
        Some(song) => {
            let artists = song.artist_line();
            if artists.is_empty() { song.title.clone() } else { format!("{} \u{00B7} {artists}", song.title) }
        }
    }
}

/// Layar tempat titik `at`, dalam piksel. Kalau layarnya sudah dicabut, layar
/// utama.
fn top_screen(at: egui::Pos2) -> egui::Rect {
    let main = || place::screen(egui::Pos2::ZERO);
    place::screen(at).or_else(main).unwrap_or(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0)))
}

/// Lapisan jendela mini player.
fn mini_level(on_top: bool) -> egui::WindowLevel {
    if on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal }
}

/// Panel atas yang digeser ke dekat tengah layar menempel di tengahnya. Dalam
/// titik.
const DRAWN_IN: f32 = 24.0;

/// Mini player yang menggantikan jendela besarnya.
#[derive(Debug, Clone, Copy)]
enum Mini {
    /// Jendelanya sendiri mengecil menjadi kartu. Isinya jendela besarnya
    /// sebelum itu.
    Card(BigWindow),
    Top(TopPanel),
}

/// Panel di tepi atas layar. Jendela besarnya disembunyikan utuh.
#[derive(Debug, Clone, Copy)]
struct TopPanel {
    /// Titik di layar tempat panelnya, dalam piksel layar. Hanya untuk
    /// mengenali layarnya. Letaknya di pengaturan.
    screen: egui::Pos2,
    /// Jarak penunjuk dari tengah panelnya selama digeser, dalam piksel.
    grip: Option<f32>,
    /// Panelnya perlu menyingkir.
    aside: bool,
}

/// Jendela besar sebelum mengecil menjadi kartu.
#[derive(Debug, Clone, Copy)]
struct BigWindow {
    /// Ukuran isinya, dalam titik.
    size: egui::Vec2,
    /// Pojok kiri atasnya, dalam piksel layar. Kosong kalau sedang dibesarkan.
    corner: Option<egui::Pos2>,
    maximized: bool,
}

pub struct App {
    engine: Arc<Engine>,
    player: Player,
    images: Images,
    view: ViewState,
    /// Halaman yang sedang dibuka.
    route: Route,
    /// Halaman-halaman sebelumnya, untuk tombol kembali.
    history: Vec<Route>,
    /// Halaman yang ditinggalkan dengan tombol kembali, untuk tombol maju.
    forward: Vec<Route>,
    /// Tempat pengaturan dan koleksi disimpan.
    store: Store,
    settings: Settings,
    /// Saat pengaturan terakhir berubah, selama belum disimpan.
    settings_changed: Option<Instant>,
    /// Lagu disukai, halaman tersimpan, riwayat putar, dan halaman yang baru
    /// dibuka.
    library: Library,
    /// Playlist buatan sendiri.
    playlists: Playlists,
    /// Lagu offline, berkas-berkasnya, dan giliran menyimpannya.
    offline: Offline,
    files: Arc<Files>,
    turns: Turns,
    /// Lagu terakhir yang dicatat di riwayat putar.
    last_played: Option<String>,
    /// Lagu terakhir yang sampul albumnya sudah diurus.
    cover_sought: Option<String>,
    /// Lirik per ID lagu.
    lyrics: HashMap<String, Load<Option<Found>>>,
    /// Yang terkait dengan lagu-lagu terakhir, menurut ID videonya.
    related: HashMap<String, Load<Vec<Shelf>>>,
    /// Terjemahan lirik per ID lagu dan bahasa tujuan.
    translations: HashMap<(String, String), Load<Translation>>,
    /// Bacaan Latin lirik per ID lagu.
    latin: HashMap<String, Load<Vec<Option<String>>>>,
    /// Isi halaman Jelajahi. Kosong sebelum halamannya dibuka.
    explore: Option<Load<Explore>>,
    /// Isi halaman tiap suasana, menurut penandanya.
    moods: HashMap<String, Load<Vec<Shelf>>>,
    /// Hasil pemeriksaan versi baru, dan kapan versi baru dicari lagi.
    update: UpdateState,
    update_due: Instant,
    /// Mini player, selama dipakai.
    mini: Option<Mini>,
    /// Panel atas tidak bisa dibuka di komputer ini, jadi yang dipakai kartu.
    no_panel: bool,
    /// Akun Google dan pustaka YouTube Music-nya.
    account: AccountState,
    /// Bertambah tiap kali sesi akun berganti, supaya jawaban untuk sesi
    /// lama dilewati.
    account_generation: u64,
    /// Kapan akunnya ditanyakan ke YouTube lagi.
    checkups: Checkups,
    /// Sesi akun yang kukinya diperbarui YouTube dan belum disimpan, dan
    /// kapan terakhir disimpan.
    renewed_session: Option<Session>,
    renewed_saved: Option<Instant>,
    /// Kontrol media Windows. Kosong sebelum jendelanya ada, dan kalau
    /// Windows menolak.
    media: Option<MediaControls>,
    /// Sudah dicoba mendaftar ke kontrol media Windows.
    media_tried: bool,
    /// Ikon di baki sistem. Ada selama "tutup ke baki" menyala.
    tray: Option<Tray>,
    /// Keterangan dan keadaan putar yang terakhir dikirim ke ikon baki.
    tray_shown: Option<(String, bool)>,
    /// Aplikasi sedang ditutup sungguhan: penutupan jendelanya tidak ditahan
    /// lagi.
    quitting: bool,
    /// Jendela sedang disembunyikan ke baki.
    hidden: bool,
    /// Permintaan dari aplikasi yang dibuka belakangan. Kosong di pengujian.
    asks: Option<Asks>,
    /// Isi jendelanya sudah pernah digambar.
    drawn: bool,
    /// Halaman yang lagunya diputar begitu halamannya selesai dimuat.
    play_when_loaded: Option<Target>,
    home: Load<Vec<Shelf>>,
    /// Nomor permintaan beranda yang terakhir.
    home_id: u64,
    search: Option<SearchResults>,
    /// Nomor urut pencarian terakhir.
    search_id: u64,
    pages: HashMap<Target, Load<Page>>,
    /// Judul jendela yang terakhir dipasang.
    title: String,
    /// Saran pencarian terakhir: teks yang dimintai saran dan sarannya.
    suggestions: Option<(String, Vec<String>)>,
    /// Teks yang akan dimintai saran, dan kapan permintaannya dikirim.
    suggest_due: Option<(String, Instant)>,
    /// Teks terakhir yang dimintai saran. Saran untuk teks lain dilewati.
    suggest_sent: Option<String>,
    /// Nomor radio terakhir yang diminta.
    radio_id: u64,
    /// Radio yang sedang dimuat. Kosong lagi kalau pengguna memutar lagu lain
    /// sebelum radionya datang.
    radio_waiting: Option<u64>,
    /// Saat timer tidur menjeda musik.
    sleep_at: Option<Instant>,
    /// Keterangan singkat di atas bilah pemutar, dan kapan hilangnya.
    notice: Option<(String, Instant)>,
    /// Sesi terakhir yang disimpan: antreannya, lagu ke berapa, dan sedang
    /// berjalan atau tidak, lalu kapan disimpan.
    session_saved: Option<(Arc<Vec<Song>>, usize, bool, Instant)>,
    arrivals: Receiver<Arrival>,
    for_arrivals: Sender<Arrival>,
    ctx: egui::Context,
    /// Di pengujian modul ini permintaan hanya dicatat, tidak dijalankan.
    #[cfg(test)]
    sent: Vec<Request>,
}

impl App {
    /// Aplikasi dengan pengaturan dan koleksi dari folder data biasa.
    pub fn new(ctx: &egui::Context) -> App {
        App::with_store(ctx, Store::locate())
    }

    /// Aplikasi dengan pengaturan dan koleksi dari `store`.
    pub fn with_store(ctx: &egui::Context, store: Store) -> App {
        theme::install(ctx);
        let engine = Arc::new(Engine::new());
        let files = Arc::new(Files::open(&store));
        let offline = files.load();
        let repaint = ctx.clone();
        let for_songs = Arc::clone(&files);
        // Posisi lagu cukup digambar sekali. Perubahan lain digambar dua kali,
        // karena egui baru menata ukuran barunya di bingkai kedua.
        let player = Player::with_saved(
            Arc::clone(&engine),
            move |song| for_songs.song(&song.video_id),
            move |change| match change {
                Change::State => repaint.request_repaint(),
                Change::Progress => repaint.request_repaint_after(Duration::from_millis(1)),
            },
        );
        let (for_images, for_covers) = (Arc::clone(&engine), Arc::clone(&files));
        let fetch: Fetcher = Arc::new(move |url: &str| {
            for_covers.picture(url, |url| for_images.fetch_image(url).map_err(|err| err.to_string()))
        });
        let (for_arrivals, arrivals) = mpsc::channel();
        let used = store.was_used();
        let mut settings = store.load_settings();
        let library = store.load_library();
        let playlists = store.load_playlists();
        // Temanya sudah terpasang sebelum jendelanya digambar pertama kali.
        theme::follow(ctx, palette::resolve(&settings.theme, settings.accent.as_deref(), None));
        player.set_volume(settings.volume);
        player.set_shuffle(settings.shuffle);
        player.set_repeat(settings.repeat);
        player.set_autoplay(settings.autoplay);
        player.set_normalize(settings.normalize);
        player.set_equalizer(settings.applied_gains());
        // Antrean dan posisi terakhir kembali, tanpa langsung diputar.
        if let Some(last) = store.load_session() {
            player.restore(last.queue, last.index, Duration::from_secs_f64(last.position.max(0.0)));
        }
        // Sesi akun dipasang sebelum beranda diminta, supaya beranda yang
        // dimuat adalah beranda akun itu.
        let account = match store.load_account() {
            Some(saved) if saved.rejected => AccountState::Expired,
            Some(saved) => match Session::new(saved.cookies) {
                Some(session) => {
                    engine.set_session(Some(session));
                    AccountState::SignedIn { account: saved.account, library: Load::Loading }
                }
                None => AccountState::SignedOut,
            },
            None => AccountState::SignedOut,
        };
        // Versi baru yang sudah pernah ditemukan langsung diberitahukan lagi.
        let update = match &settings.update_found {
            Some(found) if settings.check_updates && update::is_newer(found, update::RUNNING) => {
                UpdateState::Newer(found.clone())
            }
            _ => UpdateState::Unknown,
        };
        let update_due = Instant::now() + until_update_check(settings.update_checked, unix_now());
        // Yang baru diceritakan sekali sesudah aplikasinya diperbarui.
        let seen = settings.seen_version.as_deref();
        let mut view = ViewState::default();
        view.tell(news::untold(seen, used, update::RUNNING));
        let first_time = seen.is_none_or(|seen| update::is_newer(update::RUNNING, seen));
        if first_time {
            settings.seen_version = Some(update::RUNNING.to_owned());
        }
        let mut app = App {
            engine,
            player,
            images: Images::new(ctx, fetch),
            view,
            route: Route::Home,
            history: Vec::new(),
            forward: Vec::new(),
            store,
            settings,
            settings_changed: first_time.then(Instant::now),
            library,
            playlists,
            offline,
            files,
            turns: Turns::starting(Instant::now() + OFFLINE_AFTER),
            last_played: None,
            cover_sought: None,
            lyrics: HashMap::new(),
            related: HashMap::new(),
            translations: HashMap::new(),
            latin: HashMap::new(),
            explore: None,
            moods: HashMap::new(),
            update,
            update_due,
            mini: None,
            no_panel: false,
            account,
            account_generation: 0,
            checkups: Checkups::default(),
            renewed_session: None,
            renewed_saved: None,
            media: None,
            media_tried: false,
            tray: None,
            tray_shown: None,
            quitting: false,
            hidden: false,
            asks: None,
            drawn: false,
            play_when_loaded: None,
            home: Load::Loading,
            home_id: 0,
            search: None,
            search_id: 0,
            pages: HashMap::new(),
            title: NAME.to_owned(),
            suggestions: None,
            suggest_due: None,
            suggest_sent: None,
            radio_id: 0,
            radio_waiting: None,
            sleep_at: None,
            notice: None,
            session_saved: None,
            arrivals,
            for_arrivals,
            ctx: ctx.clone(),
            #[cfg(test)]
            sent: Vec::new(),
        };
        app.tidy_offline();
        app.greet();
        app.load_home();
        app.ask_account();
        app
    }

    /// Menyambung ke YouTube selagi jendelanya baru dibuka, supaya lagu
    /// pertama tidak menunggunya.
    fn greet(&self) {
        if cfg!(not(test)) {
            let engine = Arc::clone(&self.engine);
            let _ = thread::Builder::new().name("bftx-musik-salam".to_owned()).spawn(move || engine.warm_up());
        }
    }

    pub fn player(&self) -> &Player {
        &self.player
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    pub fn home(&self) -> &Load<Vec<Shelf>> {
        &self.home
    }

    /// Pencarian terakhir. Kosong sebelum ada pencarian.
    pub fn search(&self) -> Option<&SearchResults> {
        self.search.as_ref()
    }

    /// Isi halaman `target`, kalau halaman itu pernah dibuka dan masih disimpan.
    pub fn page(&self, target: &Target) -> Option<&Load<Page>> {
        self.pages.get(target)
    }

    /// Antrean pemutar dalam urutan putar.
    pub fn queue(&self) -> Arc<Vec<Song>> {
        self.player.snapshot().queue
    }

    /// Jendelanya sedang disembunyikan ke baki.
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Ikon baki, kalau terpasang.
    pub fn tray(&self) -> Option<&Tray> {
        self.tray.as_ref()
    }

    /// Menutup aplikasi sungguhan, tanpa disembunyikan ke baki.
    pub fn quit(&mut self, ctx: &egui::Context) {
        self.quitting = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    }

    /// Halaman yang baru dibuka, yang terbaru lebih dulu.
    pub fn recent(&self) -> &[Link] {
        &self.library.recent
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Playlist buatan sendiri.
    pub fn playlists(&self) -> &Playlists {
        &self.playlists
    }

    /// Lagu-lagu offline.
    pub fn offline(&self) -> &Offline {
        &self.offline
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Akun Google dan pustaka YouTube Music-nya.
    pub fn account(&self) -> &AccountState {
        &self.account
    }

    /// Lirik lagu `video_id`, kalau pernah diminta.
    pub fn lyrics(&self, video_id: &str) -> Option<&Load<Option<Found>>> {
        self.lyrics.get(video_id)
    }

    /// Terjemahan lirik lagu `video_id` ke bahasa pilihan, kalau pernah
    /// diminta.
    pub fn translation(&self, video_id: &str) -> Option<&Load<Translation>> {
        self.translations.get(&(video_id.to_owned(), self.settings.translate_to.clone()))
    }

    /// Bacaan Latin lirik lagu `video_id` per baris, kalau pernah diminta.
    pub fn latin(&self, video_id: &str) -> Option<&Load<Vec<Option<String>>>> {
        self.latin.get(video_id)
    }

    /// Yang terkait dengan lagu `video_id`, kalau pernah diminta.
    pub fn related(&self, video_id: &str) -> Option<&Load<Vec<Shelf>>> {
        self.related.get(video_id)
    }

    /// Isi halaman Jelajahi, kalau pernah dibuka.
    pub fn explore(&self) -> Option<&Load<Explore>> {
        self.explore.as_ref()
    }

    /// Isi halaman suasana `mood`, kalau pernah dibuka.
    pub fn mood(&self, mood: &Mood) -> Option<&Load<Vec<Shelf>>> {
        self.moods.get(&mood.params)
    }

    /// Hasil pemeriksaan versi baru.
    pub fn update(&self) -> &UpdateState {
        &self.update
    }

    /// Mini player sedang menggantikan jendela besarnya.
    pub fn is_mini(&self) -> bool {
        self.mini.is_some()
    }

    /// Layar lirik sedang terbuka.
    pub fn shows_lyrics(&self) -> bool {
        self.view.stage.is_some()
    }

    pub fn images(&self) -> &Images {
        &self.images
    }

    /// Jendelanya sudah terdaftar di kontrol media Windows.
    pub fn media_attached(&self) -> bool {
        self.media.is_some()
    }

    /// Pekerjaan satu bingkai yang tidak menggambar: jawaban dari jaringan,
    /// riwayat putar, ukuran jendela, kontrol media, ikon baki, dan permintaan
    /// menutup jendela. Juga dijalankan selama jendelanya tersembunyi.
    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok(arrival) = self.arrivals.try_recv() {
            self.accept(arrival);
        }
        self.keep_account(ctx);

        let snapshot = self.player.snapshot();
        let title = window_title(&snapshot);
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        self.record_play(&snapshot);
        self.find_cover(&snapshot);
        if !self.hidden {
            self.follow_window(ctx);
        }
        let commands = self.media.as_ref().map(MediaControls::commands).unwrap_or_default();
        for command in commands {
            self.media_command(command, &snapshot);
        }
        if let Some(media) = &mut self.media {
            media.update(&snapshot, cover_of(&self.library, &snapshot));
        }
        self.tray_tick(ctx, &snapshot);
        self.close_to_tray(ctx);
        self.answer_asks(ctx);
        if let Some(changed) = self.settings_changed {
            let waited = changed.elapsed();
            if waited >= SETTINGS_SETTLE {
                self.save_settings();
            } else {
                ctx.request_repaint_after(SETTINGS_SETTLE - waited);
            }
        }
        self.sleep_tick(ctx, &snapshot);
        self.keep_offline(ctx);
        self.keep_session(&snapshot, false);
        let now = Instant::now();
        if self.settings.check_updates && now >= self.update_due {
            self.check_update();
        }
        if let Some((_, until)) = &self.notice {
            if now >= *until {
                self.notice = None;
            } else {
                ctx.request_repaint_after(*until - now);
            }
        }
        if let Some((text, due)) = &self.suggest_due {
            if now >= *due {
                let text = text.clone();
                self.suggest_due = None;
                self.suggest_sent = Some(text.clone());
                self.send(Request::Suggest { text });
            } else {
                ctx.request_repaint_after(*due - now);
            }
        }
    }

    /// Menjaga sesi akun: menyimpan kuki yang diperbarui YouTube, dan
    /// menanyakan akunnya kalau ada jawaban yang meragukan atau sudah waktunya
    /// ditanyakan lagi.
    fn keep_account(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(session) = self.engine.take_refreshed_session() {
            self.renewed_session = Some(session);
        }
        if self.renewed_session.is_some() {
            let since = self.renewed_saved.map_or(ACCOUNT_EVERY, |at| now.saturating_duration_since(at));
            if since >= ACCOUNT_EVERY {
                self.save_renewed_session();
            } else {
                ctx.request_repaint_after(ACCOUNT_EVERY - since);
            }
        }
        let doubted = self.engine.take_session_doubt() && self.account.is_signed_in() && self.checkups.doubt(now);
        match self.checkups.due(now) {
            _ if doubted => self.ask_account(),
            Some(Duration::ZERO) => self.ask_account(),
            Some(wait) => ctx.request_repaint_after(wait),
            None => {}
        }
    }

    /// Menyimpan sesi akun yang kukinya diperbarui YouTube.
    fn save_renewed_session(&mut self) {
        let Some(session) = self.renewed_session.take() else { return };
        if let AccountState::SignedIn { account, .. } = &self.account {
            let saved = self.store.save_account(&SavedAccount::new(&session, account.clone()));
            self.renewed_saved = Some(Instant::now());
            if saved.is_err() {
                // Dicoba lagi nanti.
                self.renewed_session = Some(session);
            }
        }
    }

    /// Menanyakan akunnya ke YouTube: akun yang sedang dipakai dengan isi
    /// pustakanya, atau akun tersimpan yang terakhir ditolak.
    fn ask_account(&mut self) {
        let generation = self.account_generation;
        let request = match &self.account {
            AccountState::SignedIn { .. } => Request::Account { generation },
            AccountState::Expired | AccountState::Failed(_) => {
                let Some(session) = self.store.load_account().and_then(|saved| Session::new(saved.cookies)) else {
                    self.checkups = Checkups::default();
                    return;
                };
                Request::Recognize { generation, session }
            }
            AccountState::SignedOut | AccountState::SigningIn | AccountState::Checking => return,
        };
        self.checkups.asked();
        self.send(request);
    }

    /// Menyimpan lagu offline berikutnya yang menunggu, satu per satu.
    fn keep_offline(&mut self, ctx: &egui::Context) {
        self.offline.progress = self.turns.progress();
        let (Some(song), Some(wait)) = (self.offline.next().cloned(), self.turns.wait(Instant::now())) else { return };
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        let (number, saving) = self.turns.start();
        self.offline.progress = self.turns.progress();
        let covers = self.covers_of(&song);
        let lyrics = self.lyrics.get(&song.video_id).and_then(Load::ready).cloned().flatten();
        self.send(Request::Keep { number, song, covers, lyrics, saving });
    }

    /// Gambar-gambar yang tampil untuk `song`.
    fn covers_of(&self, song: &Song) -> Vec<String> {
        song.thumbnail.as_deref().into_iter().chain(self.library.cover_of(&song.video_id)).map(str::to_owned).collect()
    }

    /// Hasil penyimpanan sebuah lagu offline.
    fn offline_kept(&mut self, number: u64, video_id: &str, outcome: Result<(), Trouble>) {
        match self.turns.ended(number, outcome, Instant::now()) {
            Some(Verdict::Again) => return,
            Some(Verdict::Kept) => self.offline.kept(video_id),
            Some(Verdict::Dropped) => {
                if let Some(song) = self.offline.remove(video_id) {
                    self.notify(format!("{} tidak bisa disimpan offline.", song.title));
                }
            }
            Some(Verdict::NoRoom) => {
                self.offline.stop_waiting();
                self.notify("Lagu tidak bisa disimpan ke folder data.");
            }
            None => {}
        }
        self.offline.progress = None;
        self.files.save(&self.offline);
        self.tidy_offline();
    }

    /// Menghapus berkas lagu offline yang sudah tidak dipakai.
    fn tidy_offline(&self) {
        let covers: Vec<String> = self.offline.songs.iter().flat_map(|song| self.covers_of(song)).collect();
        self.files.tidy(&self.offline.songs, &covers);
    }

    /// Timer tidur: menjeda musik begitu waktunya habis. Lagu yang masih
    /// dimuat dijeda begitu mulai berjalan.
    fn sleep_tick(&mut self, ctx: &egui::Context, snapshot: &Snapshot) {
        let Some(at) = self.sleep_at else { return };
        let now = Instant::now();
        if now < at {
            ctx.request_repaint_after((at - now).min(Duration::from_secs(1)));
            return;
        }
        match snapshot.status {
            Status::Playing => {
                self.player.toggle_pause();
                self.sleep_at = None;
            }
            Status::Loading => ctx.request_repaint_after(Duration::from_millis(200)),
            Status::Paused | Status::Idle => self.sleep_at = None,
        }
    }

    /// Menyimpan antrean dan posisi lagu untuk dibuka lagi lain kali: saat
    /// lagu atau antrean berganti, saat dijeda, dan tiap beberapa detik
    /// selama lagu berjalan.
    fn keep_session(&mut self, snapshot: &Snapshot, now: bool) {
        if snapshot.song.is_none() || snapshot.queue.is_empty() {
            return;
        }
        let playing = snapshot.status == Status::Playing;
        // Pemutar membuat salinan antrean yang baru tiap kali isinya berubah.
        let due = self.session_saved.as_ref().is_none_or(|(queue, index, ran, at)| {
            !Arc::ptr_eq(queue, &snapshot.queue)
                || (*index, *ran) != (snapshot.index, playing)
                || (playing && at.elapsed() >= SESSION_EVERY)
        });
        if !(now || due) {
            return;
        }
        if let Some(session) = LastSession::of(&snapshot.queue, snapshot.index, snapshot.position) {
            // Kalau gagal, sesinya hanya tidak dilanjutkan lain kali.
            let _ = self.store.save_session(&session);
        }
        self.session_saved = Some((Arc::clone(&snapshot.queue), snapshot.index, playing, Instant::now()));
    }

    /// Menampilkan keterangan singkat di atas bilah pemutar.
    fn notify(&mut self, text: impl Into<String>) {
        let text = text.into();
        let shown = NOTICE_SHOWN.max(NOTICE_LETTER * text.chars().count() as u32);
        self.notice = Some((text, Instant::now() + shown));
        self.ctx.request_repaint();
    }

    /// Keterangan singkat yang sedang tampil.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(text, _)| text.as_str())
    }

    /// Saran pencarian terakhir.
    pub fn suggestions(&self) -> Option<&(String, Vec<String>)> {
        self.suggestions.as_ref()
    }

    /// Timer tidur yang sedang berjalan.
    pub fn sleep(&self) -> Option<SleepShown> {
        match self.sleep_at {
            Some(at) => Some(SleepShown::Remaining(at.saturating_duration_since(Instant::now()))),
            None if self.player.snapshot().stop_after_current => Some(SleepShown::EndOfSong),
            None => None,
        }
    }

    /// Menggambar satu bingkai dan menjalankan apa yang diminta pengguna.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        self.images.begin_frame();
        let snapshot = self.player.snapshot();
        let content = Content {
            route: &self.route,
            can_go_back: !self.history.is_empty(),
            can_go_forward: !self.forward.is_empty(),
            home: &self.home,
            search: self.search.as_ref(),
            page: match &self.route {
                Route::Page(target) => self.pages.get(target),
                _ => None,
            },
            explore: self.explore.as_ref(),
            mood: match &self.route {
                Route::Mood(mood) => self.moods.get(&mood.params),
                _ => None,
            },
            queue: &snapshot.queue,
            recent: &self.library.recent,
            settings: &self.settings,
            start_menu: self.store.wants_start_menu(&self.settings),
            data_folder: self.store.folder(),
            account: &self.account,
            library: &self.library,
            playlists: &self.playlists,
            offline: &self.offline,
            lyrics: snapshot.song.as_ref().and_then(|song| self.lyrics.get(&song.video_id)),
            translation: snapshot
                .song
                .as_ref()
                .and_then(|song| self.translations.get(&(song.video_id.clone(), self.settings.translate_to.clone()))),
            latin: snapshot.song.as_ref().and_then(|song| self.latin.get(&song.video_id)),
            related: snapshot.song.as_ref().and_then(|song| self.related.get(&song.video_id)),
            update: &self.update,
            mini: self.mini.map(|mini| match mini {
                Mini::Card(_) => view::Mini::Card,
                Mini::Top(top) => {
                    let lean = self.top_place(top).1 / self.ctx.pixels_per_point();
                    view::Mini::Top { lean, aside: top.aside }
                }
            }),
            player: &snapshot,
            cover: cover_of(&self.library, &snapshot),
            suggestions: self.suggestions.as_ref(),
            sleep: self.sleep(),
            notice: self.notice.as_ref().map(|(text, _)| text.as_str()),
        };
        for action in view::draw(ui, &mut self.view, &mut self.images, &content) {
            self.apply(action);
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Go(route) => self.go(route),
            Action::Back => {
                if let Some(route) = self.history.pop() {
                    let left = std::mem::replace(&mut self.route, route);
                    self.forward.push(left);
                    self.entered();
                }
            }
            Action::Forward => {
                if let Some(route) = self.forward.pop() {
                    let left = std::mem::replace(&mut self.route, route);
                    self.history.push(left);
                    self.entered();
                }
            }
            Action::Search(query) => {
                self.library.searched(&query);
                self.save_library();
                self.start_search(query);
                self.go(Route::Search);
            }
            Action::Play { songs, index } => {
                self.play_when_loaded = None;
                self.radio_waiting = None;
                self.player.play(songs, index);
            }
            Action::Prepare(song) => self.player.prepare(song),
            Action::JumpTo(position) => {
                self.radio_waiting = None;
                self.player.jump_to(position);
            }
            Action::PlayNext(song) => {
                let snapshot = self.player.snapshot();
                let now = snapshot.song.as_ref().is_some_and(|now| now.video_id == song.video_id);
                self.player.play_next(song);
                if now && !snapshot.queue.is_empty() {
                    self.notify("Lagu ini sedang diputar.");
                } else if !snapshot.queue.is_empty() {
                    self.notify("Lagu ini diputar sesudah lagu yang sekarang.");
                }
            }
            Action::Enqueue(song) => {
                let snapshot = self.player.snapshot();
                let queued = snapshot.queue.iter().any(|queued| queued.video_id == song.video_id);
                self.player.enqueue(song);
                if queued {
                    self.notify("Lagu ini sudah ada di antrean.");
                } else if !snapshot.queue.is_empty() {
                    self.notify("Lagu ditambahkan di akhir antrean.");
                }
            }
            Action::MoveInQueue { from, to } => self.player.move_song(from, to),
            Action::RemoveFromQueue(position) => self.player.remove(position),
            Action::ClearUpcoming => self.player.clear_upcoming(),
            Action::StartRadio(song) => {
                self.radio_id += 1;
                self.radio_waiting = Some(self.radio_id);
                self.play_when_loaded = None;
                self.notify("Memuat radio lagu ini.");
                self.send(Request::Radio { radio: self.radio_id, song });
            }
            Action::Suggest(text) => {
                let text = text.trim().to_owned();
                let known = self.suggestions.as_ref().is_some_and(|(asked, _)| *asked == text);
                if text.is_empty() || known || self.suggest_sent.as_ref() == Some(&text) {
                    self.suggest_due = None;
                } else {
                    self.suggest_due = Some((text, Instant::now() + SUGGEST_WAIT));
                    self.ctx.request_repaint_after(SUGGEST_WAIT);
                }
            }
            Action::ClearSearches => {
                self.library.clear_searches();
                self.save_library();
            }
            Action::Sleep(choice) => match choice {
                SleepChoice::Off => {
                    self.sleep_at = None;
                    self.player.stop_after_current(false);
                    self.notify("Timer tidur dimatikan.");
                }
                SleepChoice::Minutes(minutes) => {
                    self.player.stop_after_current(false);
                    self.sleep_at = Some(Instant::now() + Duration::from_secs(u64::from(minutes) * 60));
                    self.notify(format!("Musik berhenti dalam {}.", minutes_text(minutes)));
                }
                SleepChoice::EndOfSong => {
                    self.sleep_at = None;
                    self.player.stop_after_current(true);
                    self.notify("Musik berhenti di akhir lagu ini.");
                }
            },
            Action::Notify(text) => self.notify(text),
            Action::PlayTarget(target) => match self.pages.get(&target) {
                Some(Load::Ready(page)) => {
                    let songs = page.songs.clone();
                    self.play_when_loaded = None;
                    self.radio_waiting = None;
                    if !songs.is_empty() {
                        self.player.play(songs, 0);
                    }
                }
                Some(Load::Loading) => self.play_when_loaded = Some(target),
                _ => {
                    self.play_when_loaded = Some(target.clone());
                    self.load_page(target);
                }
            },
            Action::PlayShuffled(songs) => {
                if songs.is_empty() {
                    return;
                }
                self.play_when_loaded = None;
                self.radio_waiting = None;
                self.player.set_shuffle(true);
                self.settings.shuffle = true;
                self.save_settings();
                let first = any_below(songs.len());
                self.player.play(songs, first);
            }
            Action::TogglePause => self.player.toggle_pause(),
            Action::Next => self.player.next(),
            Action::Previous => self.player.previous(),
            Action::Seek(position) => self.player.seek(position),
            Action::SetVolume(volume) => {
                self.player.set_volume(volume);
                self.settings.volume = volume;
                self.settings_changed = Some(Instant::now());
            }
            Action::ToggleShuffle => {
                let on = !self.player.snapshot().shuffle;
                self.player.set_shuffle(on);
                self.settings.shuffle = on;
                self.save_settings();
            }
            Action::CycleRepeat => {
                let repeat = self.player.snapshot().repeat.next();
                self.player.set_repeat(repeat);
                self.settings.repeat = repeat;
                self.save_settings();
            }
            Action::SetAutoplay(on) => {
                self.player.set_autoplay(on);
                self.settings.autoplay = on;
                self.save_settings();
            }
            Action::SetNormalize(on) => {
                self.player.set_normalize(on);
                self.settings.normalize = on;
                self.save_settings();
            }
            Action::SetCloseToTray(on) => {
                self.settings.close_to_tray = on;
                if !on {
                    self.tray = None;
                    self.tray_shown = None;
                }
                self.save_settings();
            }
            Action::SetStartMenu(on) => {
                self.settings.start_menu = Some(on);
                self.save_settings();
                let shortcut = identity::shortcut_path(identity::SHORTCUT_NAME);
                let exe = std::env::current_exe().ok();
                let _ = thread::Builder::new().name("bftx-musik-pintasan".to_owned()).spawn(move || {
                    let Some(shortcut) = shortcut else { return };
                    match (on, exe) {
                        (true, Some(exe)) => {
                            let _ = identity::ensure_shortcut(&shortcut, &exe, identity::APP_ID);
                        }
                        (false, _) => {
                            let _ = identity::remove_shortcut(&shortcut);
                        }
                        (true, None) => {}
                    }
                });
            }
            Action::Set(setting) => self.set(setting),
            Action::ToggleMini => self.toggle_mini(),
            Action::SlideMini(slide) => self.slide_mini(slide, place::cursor()),
            Action::CheckUpdate => self.check_update(),
            Action::OpenDataFolder => {
                if let Some(folder) = self.store.folder() {
                    let _ = std::fs::create_dir_all(folder);
                    let _ = std::process::Command::new("explorer").arg(folder).spawn();
                }
            }
            Action::ToggleLike(song) => {
                self.library.toggle_like(&song);
                self.save_library();
            }
            Action::KeepOffline(song) => {
                if self.offline.is_full() && self.offline.of(&song.video_id) == Kept::No {
                    self.notify(format!("Sudah {LIMIT} lagu offline. Hapus salah satu dulu."));
                    return;
                }
                self.offline.ask(song);
                self.files.save(&self.offline);
                self.turns.hurry(Instant::now());
                self.ctx.request_repaint();
            }
            Action::DropOffline(video_id) => {
                if self.offline.waiting.first() == Some(&video_id) {
                    self.turns.stop(Instant::now());
                }
                self.offline.remove(&video_id);
                self.files.save(&self.offline);
                self.tidy_offline();
            }
            Action::ToggleSave(link) => {
                self.library.toggle_save(&link);
                self.save_library();
            }
            Action::ClearHistory => {
                self.library.clear_history();
                self.save_library();
            }
            // Dialognya milik tampilan, dan diambil di sana.
            Action::AskPlaylist(_) | Action::ShowNews => {}
            Action::CreatePlaylist { name, songs } => {
                let Some(id) = self.playlists.create(&name, &songs) else { return };
                let saved = self.save_playlists();
                if songs.is_empty() {
                    self.go(Route::Own(id));
                } else if saved {
                    // Playlist baru tidak mungkin sudah berisi lagu ini.
                    let count = self.playlists.get(id).map_or(0, |playlist| playlist.songs.len());
                    self.notify(own::added_text(&name, count, count));
                }
            }
            Action::RenamePlaylist { id, name } => {
                if self.playlists.rename(id, &name) {
                    self.save_playlists();
                }
            }
            Action::DeletePlaylist(id) => self.delete_playlist(id),
            Action::AddToPlaylist { id, songs } => {
                let added = self.playlists.add(id, &songs);
                let Some(name) = self.playlists.get(id).map(|playlist| playlist.name.clone()) else { return };
                if added == 0 || self.save_playlists() {
                    self.notify(own::added_text(&name, added, songs.len()));
                }
            }
            Action::RemoveFromPlaylist { id, index, video_id } => {
                if self.playlists.remove(id, index, &video_id) {
                    self.save_playlists();
                }
            }
            Action::MoveInPlaylist { id, from, to } => {
                if self.playlists.move_song(id, from, to) {
                    self.save_playlists();
                }
            }
            Action::SignIn => {
                if self.account.can_sign_in() {
                    self.account = AccountState::SigningIn;
                    // Jawaban untuk akun yang tersimpan tidak dipakai lagi.
                    // Kalau jendelanya ditutup, akun itu ditanyakan lagi.
                    self.account_generation += 1;
                    self.checkups.failed(Instant::now());
                    self.send(Request::SignIn);
                }
            }
            Action::SignOut => {
                self.engine.set_session(None);
                self.store.clear_account();
                self.account = AccountState::SignedOut;
                self.account_changed();
            }
            Action::NeedLyrics { song, length } => {
                if !self.lyrics.contains_key(&song.video_id) {
                    if self.lyrics.len() >= LYRICS_KEPT {
                        self.lyrics.clear();
                    }
                    self.lyrics.insert(song.video_id.clone(), Load::Loading);
                    self.send(Request::Lyrics { song, length });
                }
            }
            Action::NeedTranslation(song) => {
                let to = self.settings.translate_to.clone();
                let key = (song.video_id, to);
                if let Some(lines) = self.words_of(&key.0).filter(|_| !self.translations.contains_key(&key)) {
                    if self.translations.len() >= LYRICS_KEPT {
                        self.translations.clear();
                    }
                    self.translations.insert(key.clone(), Load::Loading);
                    let (video_id, to) = key;
                    self.send(Request::Translate { video_id, to, lines });
                }
            }
            Action::NeedLatin(song) => {
                let video_id = song.video_id;
                if let Some(lines) = self.words_of(&video_id).filter(|_| !self.latin.contains_key(&video_id)) {
                    if self.latin.len() >= LYRICS_KEPT {
                        self.latin.clear();
                    }
                    self.latin.insert(video_id.clone(), Load::Loading);
                    self.send(Request::Latin { video_id, lines });
                }
            }
            Action::NeedRelated(Song { video_id, .. }) => {
                if !self.related.contains_key(&video_id) {
                    if self.related.len() >= RELATED_KEPT {
                        self.related.clear();
                    }
                    self.related.insert(video_id.clone(), Load::Loading);
                    self.send(Request::Related { video_id });
                }
            }
            Action::RetryRelated => {
                if let Some(song) = self.player.snapshot().song {
                    self.related.remove(&song.video_id);
                }
            }
            // Yang gagal dibuang, lalu halaman liriknya memintanya lagi.
            Action::RetryLyrics => {
                if let Some(song) = self.player.snapshot().song {
                    self.lyrics.remove(&song.video_id);
                }
            }
            Action::RetryTranslation => {
                self.translations.retain(|_, found| found.failure().is_none());
                self.latin.retain(|_, found| found.failure().is_none());
            }
            Action::Retry => match self.route.clone() {
                Route::Home => self.load_home(),
                Route::Search => {
                    if let Some(query) = self.search.as_ref().map(|search| search.query.clone()) {
                        self.start_search(query);
                    }
                }
                Route::Page(target) => self.load_page(target),
                Route::Explore => self.load_explore(),
                Route::Mood(mood) => self.load_mood(mood),
                Route::Library => {
                    if let AccountState::SignedIn { library, .. } = &mut self.account {
                        *library = Load::Loading;
                        self.ask_account();
                    }
                }
                Route::Playing | Route::Own(_) => {}
            },
            Action::Window(action) => {
                let command = match action {
                    WindowAction::Minimize => egui::ViewportCommand::Minimized(true),
                    WindowAction::ToggleMaximize => {
                        let maximized = self.ctx.input(|input| input.viewport().maximized.unwrap_or(false));
                        egui::ViewportCommand::Maximized(!maximized)
                    }
                    WindowAction::Close => egui::ViewportCommand::Close,
                    WindowAction::Drag => egui::ViewportCommand::StartDrag,
                    WindowAction::Resize(direction) => egui::ViewportCommand::BeginResize(direction),
                };
                self.ctx.send_viewport_cmd(command);
            }
        }
    }

    /// Mengganti satu pengaturan dan langsung menjalankannya.
    fn set(&mut self, setting: Setting) {
        let settings = &mut self.settings;
        match setting {
            Setting::Theme(id) => settings.theme = id.to_owned(),
            Setting::Accent(id) => settings.accent = id.map(str::to_owned),
            Setting::BlurredBackdrop(on) => settings.blurred_backdrop = on,
            Setting::SideOpen(on) => settings.side_open = on,
            Setting::SideCover(on) => settings.side_cover = on,
            Setting::HomeMusic(music) => {
                settings.home_music = music;
                // Beranda sebuah akun tidak bergantung pada pilihan ini.
                if !self.engine.signed_in() {
                    self.load_home();
                }
            }
            Setting::Equalizer(on) => {
                settings.equalizer = on;
                self.player.set_equalizer(settings.applied_gains());
            }
            Setting::Gains(gains) => {
                settings.gains = equalizer::clamped(gains);
                settings.equalizer = true;
                self.player.set_equalizer(settings.applied_gains());
                // Pita bisa berubah tiap bingkai selama digeser, jadi
                // disimpan setelah tenang.
                self.settings_changed = Some(Instant::now());
                return;
            }
            Setting::Translate(on) => settings.translate = on,
            Setting::TranslateTo(code) => settings.translate_to = code.to_owned(),
            Setting::Latin(on) => settings.latin = on,
            Setting::LyricsSize(size) => settings.lyrics_size = size,
            Setting::MiniLook(look) => settings.mini_look = look,
            Setting::MiniOnTop(on) => {
                settings.mini_on_top = on;
                if matches!(self.mini, Some(Mini::Card(_))) {
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(mini_level(on)));
                }
            }
            Setting::MiniLyrics(on) => settings.mini_lyrics = on,
            Setting::CheckUpdates(on) => settings.check_updates = on,
        }
        self.save_settings();
    }

    /// Baris-baris lirik lagu `video_id`, kalau liriknya sudah ada dan punya
    /// kata-kata.
    fn words_of(&self, video_id: &str) -> Option<Vec<String>> {
        let found = self.lyrics.get(video_id)?.ready()?.as_ref()?;
        Some(found.lyrics.texts()).filter(|lines| lines.iter().any(|line| !line.trim().is_empty()))
    }

    /// Mencari versi terbaru aplikasi. Yang berikutnya sehari lagi.
    fn check_update(&mut self) {
        self.update_due = Instant::now() + UPDATE_EVERY;
        if self.update != UpdateState::Checking {
            // Versi baru yang sudah diketahui tetap ditampilkan selagi dicek.
            if !matches!(self.update, UpdateState::Newer(_)) {
                self.update = UpdateState::Checking;
            }
            self.send(Request::Update);
        }
    }

    /// Membuka mini player dengan bentuk pilihan pengguna, atau kembali ke
    /// jendela besarnya.
    fn toggle_mini(&mut self) {
        match (self.mini, self.settings.mini_look) {
            (Some(Mini::Top(_)), _) => self.mini = None,
            (None, MiniLook::Top) if !self.no_panel => {
                // Di layar tempat jendela besarnya.
                let screen = self.ctx.input(|input| {
                    let outer = input.viewport().outer_rect;
                    outer.map(|outer| outer.center() * input.pixels_per_point())
                });
                let screen = screen.unwrap_or_default();
                self.mini = Some(Mini::Top(TopPanel { screen, grip: None, aside: false }));
            }
            _ => self.toggle_card(),
        }
        self.ctx.request_repaint();
    }

    /// Tengah jendela panel atas di layar, dan jarak tempat panelnya dari sana.
    /// Keduanya dalam piksel.
    fn top_place(&self, top: TopPanel) -> (egui::Pos2, f32) {
        let scale = self.ctx.pixels_per_point();
        place::on_top(top_screen(top.screen), self.settings.mini_top, island::SMALL * scale, island::WIDEST * scale)
    }

    /// Menggeser panel atas mengikuti penunjuk yang ada di `cursor`. Panelnya
    /// bisa dibawa ke layar lain.
    fn slide_mini(&mut self, slide: Slide, cursor: Option<egui::Pos2>) {
        let (Some(Mini::Top(mut top)), Some(cursor)) = (self.mini, cursor) else { return };
        match (slide, top.grip) {
            (Slide::Start, _) => {
                let (middle, lean) = self.top_place(top);
                top.grip = Some(cursor.x - middle.x - lean);
            }
            (Slide::Move, Some(grip)) => {
                top.screen = cursor;
                let near = DRAWN_IN * self.ctx.pixels_per_point();
                self.settings.mini_top = place::part_of(top_screen(cursor), cursor.x - grip, near);
                self.settings_changed = Some(Instant::now());
            }
            (Slide::Move, None) => {}
            (Slide::End, _) => top.grip = None,
        }
        self.mini = Some(Mini::Top(top));
        self.ctx.request_repaint();
    }

    /// Mengecilkan jendelanya menjadi kartu, atau mengembalikan jendela
    /// besarnya ke ukuran dan tempat semula.
    fn toggle_card(&mut self) {
        use egui::ViewportCommand as Command;
        let ctx = self.ctx.clone();
        let send = |command: Command| ctx.send_viewport_cmd(command);
        // Mini player yang ditarik ke tepi layar tidak ikut dilebarkan
        // Windows menjadi separuh atau sepenuh layar.
        let snaps = |on: bool| {
            send(Command::Resizable(on));
            send(Command::EnableButtons { close: true, minimized: true, maximize: on });
        };
        let (outer, maximized, scale) = ctx.input(|input| {
            let viewport = input.viewport();
            (viewport.outer_rect, viewport.maximized.unwrap_or(false), input.pixels_per_point())
        });
        // Dalam piksel layar.
        let now = outer.map(|outer| outer * scale);
        if let Some(Mini::Card(big)) = self.mini.take() {
            snaps(true);
            send(Command::WindowLevel(egui::WindowLevel::Normal));
            // Dipindahkan dulu, supaya ukurannya dihitung dengan skala layar
            // tujuannya.
            if let Some(corner) = place::unfolded(big.corner, big.size * scale, now, place::screen) {
                send(Command::OuterPosition(corner / scale));
            }
            send(Command::MinInnerSize(SMALLEST.into()));
            send(Command::InnerSize(big.size));
            if big.maximized {
                send(Command::Maximized(true));
            }
            return;
        }
        let size = mini::size(&self.settings);
        let last = self.settings.mini_corner.map(|[x, y]| egui::pos2(x as f32, y as f32));
        let corner = place::folded(last, size * scale, now, place::screen);
        self.mini = Some(Mini::Card(BigWindow {
            size: self.settings.window.unwrap_or(WINDOW).into(),
            corner: now.filter(|_| !maximized).map(|now| now.min),
            maximized,
        }));
        if maximized {
            send(Command::Maximized(false));
        }
        snaps(false);
        send(Command::MinInnerSize(size));
        send(Command::InnerSize(size));
        if let Some(corner) = corner {
            send(Command::OuterPosition(corner / scale));
        }
        send(Command::WindowLevel(mini_level(self.settings.mini_on_top)));
    }

    /// YouTube tidak mengenali sesi akunnya lagi: sesinya dilepas, dan pengguna
    /// diminta masuk lagi. Sesinya tetap disimpan, karena penolakannya bisa
    /// sementara. Kalau nanti dikenali lagi, akunnya dipakai lagi.
    fn session_ended(&mut self) {
        self.save_renewed_session();
        self.engine.set_session(None);
        if let Some(saved) = self.store.load_account() {
            let _ = self.store.save_account(&SavedAccount { rejected: true, ..saved });
        }
        self.account = AccountState::Expired;
        self.account_changed();
        self.checkups.failed(Instant::now());
    }

    /// Memakai sesi yang baru didapat atau yang dikenali lagi, dan
    /// menyimpannya. Kalau tidak bisa disimpan hasilnya `false`, dan akunnya
    /// dipakai sampai aplikasi ditutup.
    fn use_account(&mut self, session: Session, account: Account) -> bool {
        let stored = self.store.save_account(&SavedAccount::new(&session, account.clone())).is_ok();
        self.engine.set_session(Some(session));
        self.account = AccountState::SignedIn { account, library: Load::Loading };
        self.account_changed();
        self.ask_account();
        stored
    }

    /// Masuk gagal karena `detail`. Menu akunnya dibuka supaya sebabnya
    /// terbaca, kecuali Pengaturan sedang terbuka dan menampilkannya.
    fn sign_in_failed(&mut self, detail: String) {
        self.account = AccountState::Failed(detail);
        if self.view.settings.is_none() {
            egui::Popup::open_id(&self.ctx, profile::menu_id());
        }
    }

    /// Hasil jendela masuk Google.
    fn signed_in(&mut self, outcome: login::SignIn) {
        match outcome {
            login::SignIn::Signed(session) => {
                // Disimpan sebelum ditanyakan, supaya tidak hilang kalau
                // aplikasinya ditutup selagi menunggu jawabannya.
                let account = Account { name: UNNAMED.to_owned(), handle: None, photo: None };
                let _ = self.store.save_account(&SavedAccount::new(&session, account));
                self.account = AccountState::Checking;
                self.send(Request::Recognize { generation: self.account_generation, session });
            }
            login::SignIn::Cancelled if self.store.load_account().is_some() => self.account = AccountState::Expired,
            login::SignIn::Cancelled => self.account = AccountState::SignedOut,
            login::SignIn::Failed(detail) => self.sign_in_failed(detail),
        }
    }

    /// Jawaban YouTube tentang sesi yang baru didapat, atau yang terakhir
    /// ditolak.
    fn recognized(&mut self, session: Session, outcome: Result<(Session, Account), Error>) {
        let new = self.account == AccountState::Checking;
        match outcome {
            Ok((session, account)) => {
                let name = account.name.clone();
                let stored = self.use_account(session, account);
                if new && stored {
                    self.notify(format!("Masuk sebagai {name}."));
                } else if new {
                    self.notify(format!(
                        "Masuk sebagai {name}, tetapi akunnya tidak bisa disimpan di komputer ini. \
                         Anda perlu masuk lagi setelah aplikasi ditutup."
                    ));
                }
            }
            Err(Error::SignedOut) if new => {
                self.store.clear_account();
                let detail = "Google menerima masuknya, tetapi YouTube Music tidak mengenali sesinya.";
                self.sign_in_failed(detail.to_owned());
            }
            // Masuknya sudah selesai. Namanya menyusul begitu YouTube bisa
            // dihubungi.
            Err(_) if new => {
                self.use_account(session, Account { name: UNNAMED.to_owned(), handle: None, photo: None });
                self.notify("Masuk berhasil, tetapi YouTube Music belum bisa dihubungi.");
            }
            Err(_) => self.checkups.failed(Instant::now()),
        }
    }

    /// Jawaban YouTube tentang akun yang sedang dipakai dan isi pustakanya.
    fn account_answered(&mut self, outcome: Result<(Account, Load<AccountLibrary>), Error>) {
        let AccountState::SignedIn { account, library } = &mut self.account else { return };
        match outcome {
            Ok((found, answer)) => {
                // Pustaka yang sudah tampil tidak diganti jawaban yang gagal.
                if answer.failure().is_none() || library.ready().is_none() {
                    *library = answer;
                }
                // Nama atau foto yang berganti di YouTube ikut diingat.
                if *account != found {
                    *account = found.clone();
                    if let Some(saved) = self.store.load_account() {
                        let _ = self.store.save_account(&SavedAccount { account: found, ..saved });
                    }
                }
                if self.checkups.recognized(Instant::now()) {
                    self.reload();
                }
            }
            Err(Error::SignedOut) => self.session_ended(),
            Err(err) => {
                if library.ready().is_none() {
                    *library = loaded(Err(err));
                }
                self.checkups.failed(Instant::now());
            }
        }
    }

    /// Sesi akun berganti. Jawaban dan kuki untuk sesi lama dilewati.
    fn account_changed(&mut self) {
        self.account_generation += 1;
        self.checkups = Checkups::default();
        self.renewed_session = None;
        self.reload();
    }

    fn load_home(&mut self) {
        self.home = Load::Loading;
        self.home_id += 1;
        self.send(Request::Home { home: self.home_id, music: self.settings.home_music });
    }

    /// Memuat ulang beranda dan halaman yang tersimpan, karena isinya
    /// bergantung pada akun.
    fn reload(&mut self) {
        self.load_home();
        self.pages.clear();
        self.explore = None;
        self.moods.clear();
        self.related.clear();
        match self.route.clone() {
            Route::Page(target) => self.load_page(target),
            Route::Explore => self.load_explore(),
            Route::Mood(mood) => self.load_mood(mood),
            _ => {}
        }
    }

    fn go(&mut self, route: Route) {
        if route == self.route {
            return;
        }
        let from = std::mem::replace(&mut self.route, route);
        self.history.push(from);
        if self.history.len() > HISTORY_KEPT {
            self.history.remove(0);
        }
        self.forward.clear();
        self.entered();
    }

    /// Dipanggil tiap halaman yang dibuka berganti: memuat isinya kalau belum
    /// ada, atau kalau tadi gagal.
    fn entered(&mut self) {
        let target = match self.route.clone() {
            Route::Page(target) => target,
            Route::Explore => {
                if self.explore.as_ref().is_none_or(|explore| explore.failure().is_some()) {
                    self.load_explore();
                }
                return;
            }
            Route::Mood(mood) => {
                if self.moods.get(&mood.params).is_none_or(|shelves| shelves.failure().is_some()) {
                    self.load_mood(mood);
                }
                return;
            }
            _ => return,
        };
        match self.pages.get(&target) {
            Some(Load::Ready(page)) => {
                let link = link_to(page);
                self.remember(link);
            }
            Some(Load::Loading) => {}
            _ => self.load_page(target),
        }
    }

    /// Mencatat halaman yang dibuka untuk daftar Baru dibuka.
    fn remember(&mut self, link: Link) {
        self.library.opened(link);
        self.save_library();
    }

    /// Tombol dari kontrol media Windows.
    fn media_command(&mut self, command: Command, snapshot: &Snapshot) {
        use bftx_musik_core::player::Status;
        match command {
            Command::Play if matches!(snapshot.status, Status::Paused | Status::Idle) => self.player.toggle_pause(),
            Command::Pause if snapshot.status == Status::Playing => self.player.toggle_pause(),
            Command::Play | Command::Pause => {}
            Command::Next => self.player.next(),
            Command::Previous => self.player.previous(),
            Command::Seek(position) => self.player.seek(position),
        }
    }

    /// Memasang ikon baki kalau "tutup ke baki" menyala, lalu menjalankan
    /// pilihan dari ikon itu dan memperbarui keterangannya.
    fn tray_tick(&mut self, ctx: &egui::Context, snapshot: &Snapshot) {
        if self.settings.close_to_tray && self.tray.is_none() && !self.quitting {
            let wake = ctx.clone();
            let picture = logo::icon(tray::icon_side());
            self.tray = Tray::create(&picture, &self.title, move || wake.request_repaint()).ok();
            self.tray_shown = None;
        }
        let commands = self.tray.as_ref().map(Tray::commands).unwrap_or_default();
        for command in commands {
            match command {
                TrayCommand::Show => self.show_window(ctx),
                TrayCommand::TogglePause => self.player.toggle_pause(),
                TrayCommand::Next => self.player.next(),
                TrayCommand::Previous => self.player.previous(),
                TrayCommand::Quit => self.quit(ctx),
            }
        }
        let shown = (self.title.clone(), snapshot.status == Status::Playing);
        if let Some(tray) = &mut self.tray
            && self.tray_shown.as_ref() != Some(&shown)
        {
            tray.set_tip(&shown.0);
            tray.set_playing(shown.1);
            self.tray_shown = Some(shown);
        }
    }

    /// Menahan penutupan jendela dan menyembunyikannya ke baki, selama "tutup
    /// ke baki" menyala dan ikonnya terpasang. Pertama kali terjadi, ikon baki
    /// memberi tahu bahwa musiknya tetap berjalan.
    fn close_to_tray(&mut self, ctx: &egui::Context) {
        if !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        let stays = !self.quitting && self.settings.close_to_tray;
        let Some(tray) = self.tray.as_mut().filter(|_| stays) else {
            self.quitting = true;
            return;
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        self.hidden = true;
        if !self.settings.tray_hint_shown {
            tray.notify(
                "BFTX Musik masih berjalan",
                "Klik ikon ini untuk membuka jendelanya lagi. Untuk menutup aplikasi, klik kanan ikon ini lalu pilih Keluar.",
            );
            self.settings.tray_hint_shown = true;
            self.save_settings();
        }
    }

    /// Menjalankan permintaan dari aplikasi yang dibuka belakangan. Aplikasi
    /// yang sedang ditutup tidak menjawab. Yang meminta lalu menunggu sampai
    /// folder datanya dilepas, dan terbuka sendiri.
    fn answer_asks(&mut self, ctx: &egui::Context) {
        let asked = self.asks.as_ref().map(Asks::take).unwrap_or_default();
        for ask in asked {
            match ask {
                Ask::Quit => self.quit(ctx),
                Ask::Show if self.quitting => {}
                Ask::Show => {
                    self.show_window(ctx);
                    if let Some(asks) = &self.asks {
                        asks.shown();
                    }
                }
            }
        }
    }

    /// Menampilkan jendelanya. Panel atas ditutup, karena panelnya sendiri
    /// sudah selalu terlihat: yang dicari pengguna jendela besarnya.
    fn show_window(&mut self, ctx: &egui::Context) {
        if matches!(self.mini, Some(Mini::Top(_))) {
            self.mini = None;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.hidden = false;
    }

    /// Mendaftarkan jendela ke kontrol media Windows, sekali saja.
    fn attach_media(&mut self, window: isize) {
        if self.media_tried {
            return;
        }
        self.media_tried = true;
        let repaint = self.ctx.clone();
        self.media = MediaControls::attach(window, move || repaint.request_repaint()).ok();
    }

    /// Mencatat lagu yang mulai berjalan di riwayat putar.
    fn record_play(&mut self, snapshot: &Snapshot) {
        let Some(song) = snapshot.song.as_ref().filter(|_| snapshot.status == bftx_musik_core::player::Status::Playing)
        else {
            return;
        };
        if self.last_played.as_deref() != Some(song.video_id.as_str()) {
            self.last_played = Some(song.video_id.clone());
            self.library.played(song);
            self.save_library();
        }
    }

    /// Mencari sampul album lagu yang baru dimuat, kalau gambarnya cuplikan
    /// video. Yang gagal dicari dicoba lagi waktu lagunya diputar lain kali.
    fn find_cover(&mut self, snapshot: &Snapshot) {
        let Some(song) = &snapshot.song else { return };
        if self.cover_sought.as_ref() == Some(&song.video_id) {
            return;
        }
        self.cover_sought = Some(song.video_id.clone());
        if recording::is_video(song) && self.library.cover_of(&song.video_id).is_none() {
            self.send(Request::Recording(song.clone()));
        }
    }

    /// Mencatat ukuran dan letak jendelanya, untuk dibuka seperti itu lain
    /// kali. Letak panel atas dicatat waktu digeser.
    fn follow_window(&mut self, ctx: &egui::Context) {
        let mini = match self.mini {
            None => false,
            Some(Mini::Card(_)) => true,
            Some(Mini::Top(_)) => return,
        };
        let settings = &mut self.settings;
        let changed = ctx.input(|input| {
            let window = input.viewport();
            if mini {
                place::note_mini(settings, window, input.pixels_per_point())
            } else {
                place::note(settings, window)
            }
        });
        if changed {
            self.settings_changed = Some(Instant::now());
        }
        if mini {
            self.fit_mini(ctx);
        }
    }

    /// Tinggi mini player mengikuti ada tidaknya baris lirik.
    fn fit_mini(&self, ctx: &egui::Context) {
        let size = mini::size(&self.settings);
        let inner = ctx.input(|input| input.viewport().inner_rect);
        if inner.is_some_and(|inner| (inner.height() - size.y).abs() > 1.5 || (inner.width() - size.x).abs() > 1.5) {
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(size));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
    }

    /// Menyimpan yang belum tersimpan sebelum aplikasi ditutup: pengaturan
    /// yang baru berubah, antrean, posisi lagunya, dan kuki sesi akun.
    fn save_all(&mut self) {
        if self.settings_changed.is_some() {
            self.save_settings();
        }
        let snapshot = self.player.snapshot();
        self.keep_session(&snapshot, true);
        if let Some(session) = self.engine.take_refreshed_session() {
            self.renewed_session = Some(session);
        }
        self.save_renewed_session();
    }

    fn save_settings(&mut self) {
        self.settings_changed = None;
        // Kalau gagal, pengaturan hanya tidak diingat. Aplikasi tetap jalan.
        let _ = self.store.save_settings(&self.settings);
    }

    fn save_library(&self) {
        let _ = self.store.save_library(&self.library);
    }

    /// Menyimpan playlist buatan sendiri. Mengembalikan benar kalau berhasil.
    /// Kalau gagal, penggunanya diberi tahu, karena susunan lagunya tidak bisa
    /// diambil lagi dari mana pun.
    fn save_playlists(&mut self) -> bool {
        let saved = self.store.save_playlists(&self.playlists).is_ok();
        if !saved {
            self.notify("Playlist tidak bisa disimpan ke folder data.");
        }
        saved
    }

    /// Menghapus playlist buatan sendiri. Tombol kembali dan maju tidak
    /// sampai ke halamannya lagi.
    fn delete_playlist(&mut self, id: PlaylistId) {
        let Some(gone) = self.playlists.delete(id) else { return };
        let page = Route::Own(id);
        if self.route == page {
            self.route = Route::Library;
        }
        for kept in [&mut self.history, &mut self.forward] {
            kept.retain(|route| *route != page);
            kept.dedup();
            while kept.last() == Some(&self.route) {
                kept.pop();
            }
        }
        if self.save_playlists() {
            self.notify(format!("Playlist {} dihapus.", gone.name));
        }
    }

    fn load_explore(&mut self) {
        self.explore = Some(Load::Loading);
        self.send(Request::Explore);
    }

    fn load_mood(&mut self, mood: Mood) {
        if self.moods.len() >= MOODS_KEPT {
            self.moods.clear();
        }
        self.moods.insert(mood.params.clone(), Load::Loading);
        self.send(Request::Mood(mood));
    }

    fn load_page(&mut self, target: Target) {
        if self.pages.len() >= PAGES_KEPT {
            // Yang dibuang hanya halaman yang sudah tidak bisa dicapai dengan
            // tombol kembali.
            let (history, forward, route) = (&self.history, &self.forward, &self.route);
            let waiting = self.play_when_loaded.as_ref();
            let reachable = |kept: &Target| {
                waiting == Some(kept)
                    || history
                        .iter()
                        .chain(forward)
                        .chain([route])
                        .any(|route| matches!(route, Route::Page(target) if target == kept))
            };
            self.pages.retain(|kept, _| reachable(kept));
        }
        self.pages.insert(target.clone(), Load::Loading);
        self.send(Request::Page(target));
    }

    /// Mengirim empat pencarian sekaligus: lagu, album, penyanyi, dan playlist.
    fn start_search(&mut self, query: String) {
        self.search_id += 1;
        let search = self.search_id;
        self.search = Some(SearchResults::started(search, query.clone()));
        self.send(Request::Songs { search, query: query.clone() });
        for kind in [SearchKind::Albums, SearchKind::Artists, SearchKind::Playlists] {
            self.send(Request::Links { search, kind, query: query.clone() });
        }
    }

    /// Menjalankan permintaan di utas sendiri, supaya jendela tidak menunggu
    /// jaringan. Jawabannya diambil [`App::frame`].
    fn send(&mut self, request: Request) {
        #[cfg(test)]
        self.sent.push(request);
        #[cfg(not(test))]
        self.run(request);
    }

    /// Menyiapkan lagu sesi terakhir, supaya tombol putar langsung berbunyi.
    /// Dikerjakan setelah berandanya datang, jadi tidak berebut jaringan.
    fn prepare_last_song(&self) {
        let snapshot = self.player.snapshot();
        if let Some(song) = snapshot.song
            && snapshot.status == Status::Idle
            && cfg!(not(test))
        {
            self.player.prepare(song);
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    fn run(&mut self, request: Request) {
        let (engine, files) = (Arc::clone(&self.engine), Arc::clone(&self.files));
        let sender = self.for_arrivals.clone();
        let ctx = self.ctx.clone();
        let work = request.clone();
        let spawned = thread::Builder::new().name("bftx-musik-muat".to_owned()).spawn(move || {
            let spare = work.clone();
            // Permintaan yang panik dijawab gagal, supaya halamannya tidak
            // memuat terus.
            let arrival = guard::catch(|| work.run(&engine, &files))
                .unwrap_or_else(|| spare.failed("ada galat di aplikasi, dicatat di galat.txt"));
            let _ = sender.send(arrival);
            ctx.request_repaint();
        });
        if let Err(err) = spawned {
            self.accept(request.failed(&err.to_string()));
        }
    }

    /// Menyimpan jawaban dari utas pemuat. Jawaban untuk pencarian yang sudah
    /// disusul, atau halaman yang sudah dibuang, dilewati.
    fn accept(&mut self, arrival: Arrival) {
        match arrival {
            Arrival::Home { home, shelves } => {
                if home == self.home_id {
                    self.home = shelves;
                    self.prepare_last_song();
                }
            }
            Arrival::Songs { search, songs } => {
                if let Some(results) = self.search.as_mut().filter(|results| results.id == search) {
                    results.songs = songs;
                }
            }
            Arrival::Links { search, kind, links } => {
                if let Some(results) = self.search.as_mut().filter(|results| results.id == search) {
                    match kind {
                        SearchKind::Albums => results.albums = links,
                        SearchKind::Artists => results.artists = links,
                        SearchKind::Playlists => results.playlists = links,
                    }
                }
            }
            Arrival::Lyrics { video_id, lyrics } => {
                if let Some(slot) = self.lyrics.get_mut(&video_id) {
                    *slot = lyrics;
                }
            }
            Arrival::Related { video_id, shelves } => {
                if let Some(slot) = self.related.get_mut(&video_id) {
                    *slot = shelves;
                }
            }
            Arrival::SignIn(outcome) => self.signed_in(outcome),
            Arrival::Recognize { generation, session, outcome } => {
                if generation == self.account_generation {
                    self.recognized(session, outcome);
                }
            }
            Arrival::Account { generation, outcome } => {
                if generation == self.account_generation {
                    self.account_answered(outcome);
                }
            }
            Arrival::Suggest { text, found } => {
                if self.suggest_sent.as_ref() == Some(&text) {
                    self.suggestions = Some((text, found));
                }
            }
            Arrival::Radio { radio, song, songs } => {
                if self.radio_waiting != Some(radio) {
                    return;
                }
                self.radio_waiting = None;
                match songs {
                    Ok(similar) => {
                        self.notice = None;
                        self.player.play(radio_queue(song, similar), 0);
                    }
                    Err(_) => self.notify("Radio lagu ini tidak bisa dimuat. Coba lagi sebentar lagi."),
                }
            }
            Arrival::Explore(explore) => self.explore = Some(explore),
            Arrival::Mood { params, shelves } => {
                if let Some(slot) = self.moods.get_mut(&params) {
                    *slot = shelves;
                }
            }
            Arrival::Recording { video_id, found } => {
                if let Ok(Some(Song { thumbnail: Some(cover), .. })) = found {
                    if self.offline.of(&video_id) != Kept::No {
                        self.send(Request::KeepCover(cover.clone()));
                    }
                    self.library.found_cover(video_id, cover);
                    self.save_library();
                }
            }
            Arrival::Translate { video_id, to, found } => {
                if let Some(slot) = self.translations.get_mut(&(video_id, to)) {
                    *slot = found;
                }
            }
            Arrival::Latin { video_id, found } => {
                if let Some(slot) = self.latin.get_mut(&video_id) {
                    *slot = found;
                }
            }
            Arrival::Kept { number, video_id, outcome } => self.offline_kept(number, &video_id, outcome),
            Arrival::KeptCover => {}
            Arrival::Update(outcome) => match outcome {
                Ok(found) => {
                    self.update = if update::is_newer(&found, update::RUNNING) {
                        UpdateState::Newer(found.clone())
                    } else {
                        UpdateState::Latest
                    };
                    self.settings.update_checked = Some(unix_now());
                    self.settings.update_found = Some(found);
                    self.save_settings();
                }
                Err(_) if matches!(self.update, UpdateState::Newer(_)) => {}
                Err(_) => self.update = UpdateState::Failed,
            },
            Arrival::Page { target, page } => {
                let Some(slot) = self.pages.get_mut(&target) else { return };
                *slot = page;
                let Load::Ready(page) = &*slot else {
                    if self.play_when_loaded.as_ref() == Some(&target) {
                        self.play_when_loaded = None;
                    }
                    return;
                };
                let (link, songs) = (link_to(page), page.songs.clone());
                if self.play_when_loaded.as_ref() == Some(&target) {
                    self.play_when_loaded = None;
                    if !songs.is_empty() {
                        self.player.play(songs, 0);
                    }
                }
                if self.route == Route::Page(target) {
                    self.remember(link);
                }
            }
        }
    }
}

impl window::Program for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &window::Frame) {
        if crash::graphics_lost() {
            self.save_all();
            crash::end_without_graphics();
        }
        if self.drawn {
            crash::opened();
        }
        self.attach_media(frame.handle());
        if let Some(Mini::Top(top)) = &mut self.mini {
            top.aside = frame.aside();
        }
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.frame(ui);
        self.drawn = true;
    }

    fn background(&self) -> egui::Color32 {
        theme::bg()
    }

    fn panel(&self) -> Option<window::Panel> {
        let Some(Mini::Top(top)) = self.mini else { return None };
        let (middle, _) = self.top_place(top);
        let panel = &self.view.island;
        let gone = self.hidden || (top.aside && panel.is_gone());
        Some(window::Panel {
            corner: middle - egui::vec2(island::CANVAS.x / 2.0 * self.ctx.pixels_per_point(), 0.0),
            size: island::CANVAS,
            area: (!gone).then(|| panel.area()),
        })
    }

    fn without_panel(&mut self, _why: String) {
        (self.no_panel, self.mini) = (true, None);
        self.toggle_card();
    }

    fn rest(&mut self) {
        self.images.rest();
        self.view.rest();
    }

    fn closing(&mut self) {
        self.save_all();
        crash::closing();
    }
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::model::Named;

    use super::*;
    use crate::window::Program as _;

    /// Aplikasi dengan data di folder kosong, dan permintaannya hanya dicatat.
    #[cfg(windows)]
    struct Desk {
        app: App,
        store: Store,
    }

    #[cfg(windows)]
    impl Desk {
        fn new(name: &str) -> Desk {
            let folder = std::env::temp_dir().join(format!("bftx-musik-uji-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Desk::reopened(Store::at(folder))
        }

        /// Aplikasi yang dibuka lagi dengan data yang sama.
        fn reopened(store: Store) -> Desk {
            Desk { app: App::with_store(&egui::Context::default(), store.clone()), store }
        }

        /// Permintaan sejak terakhir ditanya, menurut namanya.
        fn sent(&mut self) -> Vec<&'static str> {
            let name = |request: Request| match request {
                Request::Home { .. } => "beranda",
                Request::Account { .. } => "akun",
                Request::SignIn => "jendela masuk",
                Request::Recognize { .. } => "periksa",
                Request::Recording(_) => "sampul",
                Request::Keep { .. } => "simpan",
                Request::KeepCover(_) => "simpan sampul",
                Request::Related { .. } => "terkait",
                _ => "lain",
            };
            self.app.sent.drain(..).map(name).collect()
        }

        /// Lagu offline yang mulai diambil sejak terakhir ditanya, dan nomor
        /// penyimpanannya.
        fn keeps(&mut self) -> Vec<(u64, String)> {
            self.app.turns.hurry(Instant::now());
            self.tick();
            let kept = |request: Request| match request {
                Request::Keep { number, song, .. } => Some((number, song.video_id)),
                _ => None,
            };
            self.app.sent.drain(..).filter_map(kept).collect()
        }

        /// Jawaban untuk pertanyaan terakhir tentang sesi yang belum dipakai.
        fn recognize(&mut self, session: &Session, outcome: Result<&str, Error>) {
            let generation = self.app.account_generation;
            let outcome = outcome.map(|name| (session.clone(), named(name)));
            self.app.accept(Arrival::Recognize { generation, session: session.clone(), outcome });
        }

        /// Jawaban untuk pertanyaan terakhir tentang akun yang dipakai.
        fn answer(&mut self, outcome: Result<&str, Error>) {
            let generation = self.app.account_generation;
            let outcome = outcome.map(|name| (named(name), Load::Ready(AccountLibrary::default())));
            self.app.accept(Arrival::Account { generation, outcome });
        }

        /// Masuk lewat jendela Google dengan `session`, sampai namanya tampil.
        fn sign_in(&mut self, session: &Session, name: &str) {
            self.app.apply(Action::SignIn);
            self.app.accept(Arrival::SignIn(login::SignIn::Signed(session.clone())));
            self.recognize(session, Ok(name));
            self.answer(Ok(name));
        }

        /// Nama akun yang dipakai.
        fn name(&self) -> Option<&str> {
            match &self.app.account {
                AccountState::SignedIn { account, .. } => Some(&account.name),
                _ => None,
            }
        }

        /// Sesi yang tersimpan: kukinya, dan apakah terakhir ditolak.
        fn saved(&self) -> Option<(String, bool)> {
            let saved = self.store.load_account()?;
            Some((Session::new(saved.cookies).unwrap().cookie_header(), saved.rejected))
        }

        /// Membuat sesinya tidak bisa disimpan: nama berkas sementaranya
        /// dipakai sebuah folder.
        fn block(&self, blocked: bool) {
            let taken = self.store.folder().unwrap().join("akun.bin.tmp");
            if blocked { std::fs::create_dir_all(taken) } else { std::fs::remove_dir(taken) }.unwrap();
        }

        fn tick(&mut self) {
            let ctx = self.app.ctx.clone();
            self.app.tick(&ctx);
        }

        fn menu_open(&self) -> bool {
            egui::Popup::is_id_open(&self.app.ctx, profile::menu_id())
        }
    }

    #[cfg(windows)]
    impl Drop for Desk {
        fn drop(&mut self) {
            if let Some(folder) = self.store.folder() {
                let _ = std::fs::remove_dir_all(folder);
            }
        }
    }

    fn named(name: &str) -> Account {
        Account { name: name.to_owned(), handle: None, photo: None }
    }

    fn session(key: &str) -> Session {
        Session::new(vec![("SAPISID".to_owned(), key.to_owned())]).unwrap()
    }

    #[cfg(windows)]
    #[test]
    fn a_moved_song_is_still_there_next_time() {
        let songs = ["satu", "dua", "tiga", "empat"].map(|title| Song {
            video_id: title.to_owned(),
            title: title.to_owned(),
            artists: Vec::new(),
            album: None,
            duration_secs: Some(180),
            thumbnail: None,
            explicit: false,
        });
        let first = Desk::new("geser-antrean");
        let last = LastSession::of(&songs, 1, Duration::from_secs(30)).expect("antreannya tidak kosong");
        first.store.save_session(&last).unwrap();

        // Lagu yang sedang dijeda dan panjang antreannya tetap, hanya urutan
        // sesudahnya yang berganti.
        let mut desk = Desk::reopened(first.store.clone());
        desk.tick();
        let titles = |songs: &[Song]| songs.iter().map(|song| song.title.clone()).collect::<Vec<_>>();
        let started = Instant::now();
        while desk.app.player.snapshot().queue.is_empty() {
            assert!(started.elapsed() < Duration::from_secs(5), "antreannya tidak kembali");
            std::thread::sleep(Duration::from_millis(5));
        }
        desk.tick();
        desk.app.apply(Action::MoveInQueue { from: 3, to: 2 });
        while titles(&desk.app.player.snapshot().queue)[2] != "empat" {
            assert!(started.elapsed() < Duration::from_secs(10), "lagunya tidak pindah");
            std::thread::sleep(Duration::from_millis(5));
        }
        desk.tick();
        let saved = desk.store.load_session().expect("sesinya tersimpan");
        assert_eq!(titles(&saved.queue), ["satu", "dua", "empat", "tiga"]);
        assert_eq!((saved.index, saved.position), (1, 30.0));
    }

    /// Aplikasi dengan panel atas yang sedang terbuka.
    #[cfg(windows)]
    fn on_top_panel(name: &str) -> Desk {
        let mut desk = Desk::new(name);
        assert_eq!(desk.app.panel(), None);
        desk.app.apply(Action::Set(Setting::MiniLook(MiniLook::Top)));
        desk.app.apply(Action::ToggleMini);
        assert!(desk.app.is_mini());
        desk
    }

    #[cfg(windows)]
    #[test]
    fn the_top_panel_hangs_from_the_middle_of_the_screen() {
        let mut desk = on_top_panel("panel");
        let screen = top_screen(egui::Pos2::ZERO);
        let panel = desk.app.panel().expect("panelnya terbuka");
        assert_eq!(panel.size, island::CANVAS);
        assert_eq!(panel.corner, egui::pos2(screen.center().x - island::CANVAS.x / 2.0, screen.top()));
        let area = panel.area.expect("panelnya tampil");
        assert!((area.center().x - island::CANVAS.x / 2.0).abs() < 0.1, "{area:?}");

        // Digeser 300 piksel ke kiri, dan ke dekat tengah lagi.
        let at = |x: f32| Some(egui::pos2(screen.center().x + x, screen.top() + 8.0));
        desk.app.apply(Action::SlideMini(Slide::Move));
        assert_eq!(desk.app.settings.mini_top, 0.5, "belum dipegang");
        desk.app.slide_mini(Slide::Start, at(40.0));
        desk.app.slide_mini(Slide::Move, at(-260.0));
        assert!((desk.app.panel().unwrap().corner.x - (panel.corner.x - 300.0)).abs() < 0.1);
        desk.app.slide_mini(Slide::Move, at(50.0));
        assert_eq!(desk.app.settings.mini_top, 0.5, "menempel di tengah");
        // Di ujung layar, panel kecilnya sampai ke tepinya.
        desk.app.slide_mini(Slide::Move, at(-5000.0));
        desk.app.slide_mini(Slide::End, at(-5000.0));
        let Some(Mini::Top(top)) = desk.app.mini else { panic!("panelnya tertutup") };
        let (middle, lean) = desk.app.top_place(top);
        assert!((middle.x + lean - screen.left() - island::SMALL / 2.0).abs() < 0.1);
        assert!(desk.app.settings_changed.is_some(), "letaknya disimpan");
    }

    #[cfg(windows)]
    #[test]
    fn the_top_panel_leaves_the_screen_and_comes_back() {
        let mut desk = on_top_panel("panel-menyingkir");
        // Baru hilang sesudah seluruhnya naik keluar dari layar.
        let aside = |desk: &mut Desk, aside: bool| {
            let Some(Mini::Top(top)) = &mut desk.app.mini else { panic!("panelnya tertutup") };
            top.aside = aside;
        };
        let draw = |desk: &mut Desk, frames: usize| {
            let ctx = desk.app.ctx.clone();
            for _ in 0..frames {
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| desk.app.frame(ui));
                output.textures_delta.clear();
            }
        };
        draw(&mut desk, 120);
        aside(&mut desk, true);
        assert!(desk.app.panel().unwrap().area.is_some());
        draw(&mut desk, 120);
        assert_eq!(desk.app.panel().unwrap().area, None);
        aside(&mut desk, false);
        assert!(desk.app.panel().unwrap().area.is_some(), "digambar dulu, lalu turun lagi");

        // Tombol tutup menyembunyikannya, dan ikon baki membuka jendela besar.
        desk.app.hidden = true;
        assert_eq!(desk.app.panel().unwrap().area, None);
        let ctx = desk.app.ctx.clone();
        desk.app.show_window(&ctx);
        assert_eq!((desk.app.panel(), desk.app.is_mini(), desk.app.hidden), (None, false, false));
        desk.app.apply(Action::ToggleMini);
        desk.app.apply(Action::ToggleMini);
        assert_eq!((desk.app.panel(), desk.app.is_mini()), (None, false));
    }

    #[cfg(windows)]
    #[test]
    fn the_card_is_used_where_the_top_panel_cannot_open() {
        let mut desk = on_top_panel("tanpa-panel");
        desk.app.without_panel("tidak didukung".to_owned());
        assert_eq!((desk.app.panel(), desk.app.is_mini()), (None, true));
        desk.app.apply(Action::ToggleMini);
        assert!(!desk.app.is_mini());
        desk.app.apply(Action::ToggleMini);
        assert_eq!((desk.app.panel(), desk.app.is_mini()), (None, true), "tidak dicoba lagi");
        assert_eq!(desk.app.settings.mini_look, MiniLook::Top, "pilihannya tetap");
    }

    #[cfg(windows)]
    #[test]
    fn signing_in_keeps_the_session_from_the_start() {
        let mut desk = Desk::new("masuk");
        assert_eq!(desk.sent(), ["beranda"]);
        desk.app.apply(Action::SignIn);
        desk.app.apply(Action::SignIn);
        assert_eq!(desk.sent(), ["jendela masuk"], "satu jendela saja");
        assert_eq!(desk.app.account, AccountState::SigningIn);

        desk.app.accept(Arrival::SignIn(login::SignIn::Signed(session("satu"))));
        assert_eq!((desk.sent(), &desk.app.account), (vec!["periksa"], &AccountState::Checking));
        assert_eq!(desk.saved(), Some(("SAPISID=satu".to_owned(), false)), "tersimpan sebelum diperiksa");
        assert!(!desk.app.engine.signed_in(), "belum dipakai sebelum dikenali");

        desk.recognize(&session("satu"), Ok("Nama Rekaan"));
        assert_eq!((desk.name(), desk.app.notice()), (Some("Nama Rekaan"), Some("Masuk sebagai Nama Rekaan.")));
        assert!(desk.app.engine.signed_in());
        assert_eq!(desk.sent(), ["beranda", "akun"]);

        let mut desk = Desk::reopened(desk.store.clone());
        assert_eq!((desk.sent(), desk.name()), (vec!["beranda", "akun"], Some("Nama Rekaan")));
        desk.app.apply(Action::SignOut);
        assert_eq!((&desk.app.account, desk.saved()), (&AccountState::SignedOut, None));
        assert!(!desk.app.engine.signed_in());
    }

    #[cfg(windows)]
    #[test]
    fn a_lost_connection_does_not_undo_the_sign_in() {
        let mut desk = Desk::new("putus");
        desk.app.apply(Action::SignIn);
        desk.app.accept(Arrival::SignIn(login::SignIn::Signed(session("satu"))));
        desk.recognize(&session("satu"), Err(Error::Network("putus".to_owned())));
        assert_eq!(desk.name(), Some(UNNAMED));
        desk.sent();
        desk.answer(Err(Error::Network("putus".to_owned())));
        let AccountState::SignedIn { library, .. } = &desk.app.account else { panic!("seharusnya tetap masuk") };
        assert!(library.failure().is_some_and(|(offline, _)| offline));
        assert!(desk.app.checkups.due(Instant::now()).is_some(), "ditanyakan lagi nanti");

        desk.app.ask_account();
        desk.answer(Ok("Nama Rekaan"));
        assert_eq!(desk.name(), Some("Nama Rekaan"));
        assert_eq!(desk.store.load_account().unwrap().account, named("Nama Rekaan"));
        // Pustaka yang sudah tampil tetap tampil.
        desk.answer(Err(Error::Network("putus".to_owned())));
        let AccountState::SignedIn { library, .. } = &desk.app.account else { panic!("seharusnya tetap masuk") };
        assert!(library.ready().is_some());
    }

    #[cfg(windows)]
    #[test]
    fn failures_to_sign_in_are_shown() {
        let mut desk = Desk::new("gagal");
        desk.app.apply(Action::SignIn);
        desk.app.accept(Arrival::SignIn(login::SignIn::Failed(login::STOPPED.to_owned())));
        assert_eq!(desk.app.account, AccountState::Failed(login::STOPPED.to_owned()));
        assert!(desk.menu_open(), "sebabnya langsung terbaca");

        desk.app.apply(Action::SignIn);
        desk.app.accept(Arrival::SignIn(login::SignIn::Signed(session("satu"))));
        desk.recognize(&session("satu"), Err(Error::SignedOut));
        assert!(matches!(&desk.app.account, AccountState::Failed(detail) if detail.contains("tidak mengenali")));
        assert_eq!(desk.saved(), None);

        desk.app.apply(Action::SignIn);
        desk.app.accept(Arrival::SignIn(login::SignIn::Cancelled));
        assert_eq!(desk.app.account, AccountState::SignedOut);
    }

    #[cfg(windows)]
    #[test]
    fn a_rejected_session_comes_back_when_it_is_known_again() {
        let mut desk = Desk::new("ditolak");
        desk.sign_in(&session("satu"), "Nama Rekaan");
        desk.sent();
        desk.answer(Err(Error::SignedOut));
        assert_eq!(desk.app.account, AccountState::Expired);
        assert_eq!(desk.saved(), Some(("SAPISID=satu".to_owned(), true)), "tidak dihapus");
        assert!(!desk.app.engine.signed_in());
        assert_eq!(desk.sent(), ["beranda"]);

        // Dibuka lagi: langsung ditanyakan, lalu sesekali.
        let mut desk = Desk::reopened(desk.store.clone());
        assert_eq!((desk.sent(), &desk.app.account), (vec!["beranda", "periksa"], &AccountState::Expired));
        desk.recognize(&session("satu"), Err(Error::SignedOut));
        assert_eq!(desk.app.account, AccountState::Expired);
        assert!(desk.app.checkups.due(Instant::now()).is_some());
        desk.app.ask_account();
        desk.recognize(&session("satu"), Ok("Nama Rekaan"));
        assert_eq!((desk.name(), desk.app.notice()), (Some("Nama Rekaan"), None));
        assert_eq!(desk.saved(), Some(("SAPISID=satu".to_owned(), false)));
    }

    #[cfg(windows)]
    #[test]
    fn a_closed_sign_in_window_changes_nothing() {
        let mut desk = Desk::new("batal");
        desk.sign_in(&session("satu"), "Nama Rekaan");
        desk.answer(Err(Error::SignedOut));
        desk.app.ask_account();
        let late = desk.app.account_generation;
        desk.app.apply(Action::SignIn);
        // Jawaban tentang sesi lama yang datang selagi jendelanya terbuka.
        let outcome = Ok((session("satu"), named("Nama Rekaan")));
        desk.app.accept(Arrival::Recognize { generation: late, session: session("satu"), outcome });
        assert_eq!(desk.app.account, AccountState::SigningIn);
        desk.app.accept(Arrival::SignIn(login::SignIn::Cancelled));
        assert_eq!(desk.app.account, AccountState::Expired);
        assert!(desk.app.checkups.due(Instant::now()).is_some(), "sesi lama tetap ditanyakan lagi");

        // Masuk lagi menggantikan sesi yang ditolak.
        desk.sign_in(&session("dua"), "Nama Lain");
        assert_eq!((desk.name(), desk.saved()), (Some("Nama Lain"), Some(("SAPISID=dua".to_owned(), false))));
    }

    #[cfg(windows)]
    #[test]
    fn renewed_cookies_are_saved() {
        let mut desk = Desk::new("kuki");
        desk.sign_in(&session("satu"), "Nama Rekaan");
        let renewed = |value: &str| {
            Session::new(vec![("SAPISID".to_owned(), "satu".to_owned()), ("SIDCC".to_owned(), value.to_owned())])
        };
        desk.app.renewed_session = renewed("a");
        desk.tick();
        assert_eq!(desk.saved(), Some(("SAPISID=satu; SIDCC=a".to_owned(), false)));
        desk.app.renewed_session = renewed("b");
        desk.tick();
        assert_eq!(desk.saved(), Some(("SAPISID=satu; SIDCC=a".to_owned(), false)), "paling sering tiap menit");
        desk.app.save_all();
        assert_eq!(desk.saved(), Some(("SAPISID=satu; SIDCC=b".to_owned(), false)), "dan saat aplikasi ditutup");

        // Yang gagal disimpan dicoba lagi.
        desk.block(true);
        desk.app.renewed_session = renewed("c");
        desk.app.save_all();
        assert_eq!(desk.saved(), Some(("SAPISID=satu; SIDCC=b".to_owned(), false)));
        desk.block(false);
        desk.app.renewed_saved = None;
        desk.tick();
        assert_eq!(desk.saved(), Some(("SAPISID=satu; SIDCC=c".to_owned(), false)));

        desk.app.renewed_session = renewed("d");
        desk.app.apply(Action::SignOut);
        desk.app.save_all();
        assert_eq!(desk.saved(), None, "sesi yang sudah keluar tidak tersimpan lagi");

        // Kuki akun lama tidak terbawa ke akun baru.
        desk.sign_in(&session("satu"), "Nama Rekaan");
        desk.block(true);
        desk.app.renewed_session = renewed("e");
        desk.answer(Err(Error::SignedOut));
        desk.block(false);
        desk.sign_in(&session("dua"), "Nama Lain");
        desk.app.save_all();
        assert_eq!(desk.saved(), Some(("SAPISID=dua".to_owned(), false)));
    }

    #[cfg(windows)]
    #[test]
    fn an_account_that_cannot_be_stored_is_still_used() {
        let mut desk = Desk::new("terkunci");
        desk.block(true);
        desk.sign_in(&session("satu"), "Nama Rekaan");
        assert_eq!((desk.name(), desk.saved()), (Some("Nama Rekaan"), None));
        assert!(desk.app.engine.signed_in());
        assert!(desk.app.notice().is_some_and(|text| text.contains("tidak bisa disimpan")));
        let shown = desk.app.notice.as_ref().unwrap().1 - Instant::now();
        assert!(shown > NOTICE_SHOWN, "teks yang panjang tampil lebih lama: {shown:?}");
    }

    #[test]
    fn window_title_follows_the_song() {
        let mut player = Snapshot::default();
        assert_eq!(window_title(&player), "BFTX Musik");

        let mut song = Song {
            video_id: "aaaaaaaaaa1".to_owned(),
            title: "Jalan Pulang".to_owned(),
            artists: vec![Named { name: "Senja Kala".to_owned(), browse_id: None }],
            album: None,
            duration_secs: Some(243),
            thumbnail: None,
            explicit: false,
        };
        player.song = Some(song.clone());
        assert_eq!(window_title(&player), "Jalan Pulang \u{00B7} Senja Kala");

        song.artists.clear();
        player.song = Some(song);
        assert_eq!(window_title(&player), "Jalan Pulang");
    }

    fn named_song(id: &str) -> Song {
        Song {
            video_id: id.to_owned(),
            title: format!("Lagu {id}"),
            artists: Vec::new(),
            album: None,
            duration_secs: None,
            thumbnail: None,
            explicit: false,
        }
    }

    #[cfg(windows)]
    #[test]
    fn related_songs_are_asked_once() {
        let mut desk = Desk::new("terkait");
        desk.sent();
        let song = named_song("aaaaaaaaaa1");
        for _ in 0..2 {
            desk.app.apply(Action::NeedRelated(song.clone()));
        }
        assert_eq!(desk.sent(), ["terkait"]);
        let cards = vec![bftx_musik_core::model::Card::Song(named_song("aaaaaaaaaa2"))];
        let shelves = Load::Ready(vec![Shelf { title: "Kamu mungkin juga suka".to_owned(), cards }]);
        desk.app.accept(Arrival::Related { video_id: song.video_id.clone(), shelves });
        assert!(desk.app.related[&song.video_id].ready().is_some());
        desk.app.apply(Action::NeedRelated(song.clone()));
        assert!(desk.sent().is_empty());

        // Isinya bergantung pada akun, jadi diminta lagi sesudah akunnya berganti.
        desk.app.account_changed();
        desk.sent();
        desk.app.apply(Action::NeedRelated(song));
        assert_eq!(desk.sent(), ["terkait"]);
    }

    #[cfg(windows)]
    #[test]
    fn a_music_video_gets_its_album_cover() {
        const STILL: &str = "https://i.ytimg.com/vi/bbbbbbbbbb1/hqdefault.jpg";
        const COVER: &str = "https://lh3.googleusercontent.com/sampul=w120-h120-l90-rj";
        let mut desk = Desk::new("sampul");
        desk.sent();
        let shown = |id: &str, picture: &str| {
            let song = Song { thumbnail: Some(picture.to_owned()), ..named_song(id) };
            Snapshot { song: Some(song), ..Snapshot::default() }
        };
        let (video, album) = (shown("bbbbbbbbbb1", STILL), shown("aaaaaaaaaa1", COVER));

        desk.app.find_cover(&album);
        assert!(desk.sent().is_empty(), "sampulnya sudah dari albumnya");
        for _ in 0..3 {
            desk.app.find_cover(&video);
        }
        assert_eq!(desk.sent(), ["sampul"], "dicari sekali saja");
        assert_eq!(cover_of(&desk.app.library, &video), Some(STILL), "selama dicari, gambar videonya");

        // Gagal dicari: dicoba lagi waktu lagunya diputar lain kali.
        let video_id = "bbbbbbbbbb1".to_owned();
        let failed = Err(Error::Network("putus".to_owned()));
        desk.app.accept(Arrival::Recording { video_id: video_id.clone(), found: failed });
        desk.app.find_cover(&video);
        assert!(desk.sent().is_empty());
        desk.app.find_cover(&album);
        desk.app.find_cover(&video);
        assert_eq!(desk.sent(), ["sampul"]);

        desk.app.accept(Arrival::Recording { video_id, found: Ok(album.song.clone()) });
        assert_eq!(cover_of(&desk.app.library, &video), Some(COVER));
        // Tetap diingat setelah aplikasinya dibuka lagi.
        let mut later = Desk::reopened(desk.store.clone());
        later.sent();
        later.app.find_cover(&video);
        assert!(later.sent().is_empty());
        assert_eq!(cover_of(&later.app.library, &video), Some(COVER));
        assert_eq!(cover_of(&later.app.library, &Snapshot::default()), None);
    }

    #[cfg(windows)]
    #[test]
    fn the_version_is_noted_so_its_news_is_told_once() {
        let mut desk = Desk::new("yang-baru");
        assert!(desk.app.view.news.is_none(), "baru dipasang");
        assert_eq!(desk.app.settings.seen_version.as_deref(), Some(update::RUNNING));
        desk.app.save_all();
        let again = Desk::reopened(desk.store.clone());
        assert!(again.app.view.news.is_none() && again.app.settings_changed.is_none());

        // Pengaturan dari versi yang belum mencatatnya, seperti sesudah
        // diperbarui.
        desk.store.save_settings(&Settings { volume: 0.3, ..Settings::default() }).unwrap();
        let mut updated = Desk::reopened(desk.store.clone());
        let told = !news::untold(None, true, update::RUNNING).is_empty();
        assert_eq!(updated.app.view.news.is_some(), told);
        updated.app.save_all();
        assert_eq!(desk.store.load_settings().volume, 0.3);
        assert!(Desk::reopened(desk.store.clone()).app.view.news.is_none(), "sekali saja");

        // Versi yang lebih baru pernah dibuka dengan folder data ini.
        let newer = Settings { seen_version: Some("999.0.0".to_owned()), ..Settings::default() };
        desk.store.save_settings(&newer).unwrap();
        let older = Desk::reopened(desk.store.clone());
        assert!(older.app.view.news.is_none());
        assert_eq!(older.app.settings.seen_version.as_deref(), Some("999.0.0"));
    }

    #[cfg(windows)]
    #[test]
    fn offline_songs_are_saved_one_at_a_time() {
        use bftx_musik_core::offline::{Audio, Contents};
        let mut desk = Desk::new("offline");
        let songs = ["aaaaaaaaaa1", "aaaaaaaaaa2", "aaaaaaaaaa3"].map(named_song);
        for song in songs.iter().chain([&songs[1]]) {
            desk.app.apply(Action::KeepOffline(song.clone()));
        }
        assert_eq!(desk.keeps(), [(1, "aaaaaaaaaa1".to_owned())]);
        assert_eq!(desk.keeps(), [], "yang lain menunggu");
        let ended = |desk: &mut Desk, number: u64, id: usize, outcome: Result<(), Trouble>| {
            let video_id = songs[id].video_id.clone();
            desk.app.accept(Arrival::Kept { number, video_id, outcome });
        };
        let contents = Contents { length: 1, loudness: None, segments: Vec::new() };
        desk.app.files.put("aaaaaaaaaa1", &Audio { contents, data: vec![7; 9] }).unwrap();
        ended(&mut desk, 1, 0, Ok(()));
        let states = |desk: &Desk| songs.each_ref().map(|song| desk.app.offline.of(&song.video_id));
        assert_eq!(states(&desk), [Kept::Yes, Kept::Waiting, Kept::Waiting]);

        // Sambungannya putus: lagu yang sama dicoba lagi. Lalu dibatalkan, dan
        // hasilnya yang terlambat datang dilewati.
        assert_eq!(desk.keeps(), [(2, "aaaaaaaaaa2".to_owned())]);
        ended(&mut desk, 2, 1, Err(Trouble::Offline));
        assert_eq!(desk.keeps(), [(3, "aaaaaaaaaa2".to_owned())]);
        assert_eq!(states(&desk)[1], Kept::Saving(0.0));
        desk.app.apply(Action::DropOffline("aaaaaaaaaa2".to_owned()));
        ended(&mut desk, 3, 1, Ok(()));
        assert_eq!(states(&desk), [Kept::Yes, Kept::No, Kept::Waiting]);
        assert_eq!(desk.app.notice(), None);

        // Yang belum tersimpan dilanjutkan saat aplikasinya dibuka lagi.
        let mut desk = Desk::reopened(desk.store.clone());
        assert_eq!(states(&desk), [Kept::Yes, Kept::No, Kept::Waiting]);
        desk.tick();
        assert!(!desk.sent().contains(&"simpan"), "berandanya dulu");
        assert_eq!(desk.keeps(), [(1, "aaaaaaaaaa3".to_owned())]);
        ended(&mut desk, 1, 2, Err(Trouble::Never));
        assert_eq!(states(&desk), [Kept::Yes, Kept::No, Kept::No]);
        assert_eq!(desk.app.notice(), Some("Lagu aaaaaaaaaa3 tidak bisa disimpan offline."));

        // Sampul album yang baru ketemu ikut disimpan.
        let found =
            Song { thumbnail: Some("https://lh3.googleusercontent.com/a=w60-h60".to_owned()), ..songs[0].clone() };
        for (id, expected) in [(0, vec!["simpan sampul"]), (1, vec![])] {
            let video_id = songs[id].video_id.clone();
            desk.app.accept(Arrival::Recording { video_id, found: Ok(Some(found.clone())) });
            assert_eq!(desk.sent(), expected);
        }
        desk.app.apply(Action::DropOffline("aaaaaaaaaa1".to_owned()));
        assert_eq!(Desk::reopened(desk.store.clone()).app.offline, Offline::default());
    }

    #[cfg(windows)]
    #[test]
    fn offline_songs_stop_at_the_limit_and_when_nothing_can_be_written() {
        let mut desk = Desk::new("offline-penuh");
        for number in 0..LIMIT + 1 {
            desk.app.apply(Action::KeepOffline(named_song(&number.to_string())));
        }
        assert_eq!(desk.app.offline.songs.len(), LIMIT);
        assert_eq!(desk.app.notice(), Some("Sudah 150 lagu offline. Hapus salah satu dulu."));
        // Lagu yang sudah ada di sana tidak dianggap kelebihan.
        desk.app.notice = None;
        desk.app.apply(Action::KeepOffline(named_song("7")));
        assert_eq!(desk.app.notice(), None);

        let (number, video_id) = desk.keeps().remove(0);
        desk.app.accept(Arrival::Kept { number, video_id, outcome: Err(Trouble::Disk) });
        assert_eq!(desk.app.offline, Offline::default());
        assert_eq!(desk.app.notice(), Some("Lagu tidak bisa disimpan ke folder data."));
    }

    #[test]
    fn radio_starts_with_its_song_once() {
        let similar = ["aaaaaaaaaa1", "aaaaaaaaaa2", "aaaaaaaaaa1", "aaaaaaaaaa3"].map(named_song).to_vec();
        let queue = radio_queue(named_song("aaaaaaaaaa1"), similar);
        let ids: Vec<_> = queue.iter().map(|song| song.video_id.as_str()).collect();
        assert_eq!(ids, ["aaaaaaaaaa1", "aaaaaaaaaa2", "aaaaaaaaaa3"]);
    }

    #[test]
    fn new_versions_are_looked_for_once_a_day() {
        let day = 24 * 60 * 60;
        assert_eq!(until_update_check(None, 5_000_000), Duration::ZERO);
        assert_eq!(until_update_check(Some(5_000_000), 5_000_000 + 3600), Duration::from_secs(day - 3600));
        assert_eq!(until_update_check(Some(5_000_000), 5_000_000 + 2 * day), Duration::ZERO);
        // Jam komputer pernah salah, lalu dibetulkan.
        assert_eq!(until_update_check(Some(9_000_000), 5_000_000), Duration::ZERO);
    }

    #[test]
    fn refused_translations_explain_themselves() {
        let refused: Load<()> = translated(Err(Error::Status { code: 429, what: "terjemahan" }));
        assert!(refused.failure().is_some_and(|(offline, detail)| !offline && detail.contains("beberapa menit")));
        let offline: Load<()> = translated(Err(Error::Network("putus".to_owned())));
        assert!(offline.failure().is_some_and(|(offline, _)| offline));
        assert_eq!(translated(Ok(7)), Load::Ready(7));
    }

    #[test]
    fn sleep_minutes_read_as_minutes_or_hours() {
        assert_eq!(minutes_text(15), "15 menit");
        assert_eq!(minutes_text(45), "45 menit");
        assert_eq!(minutes_text(60), "1 jam");
        assert_eq!(minutes_text(120), "2 jam");
    }
}
