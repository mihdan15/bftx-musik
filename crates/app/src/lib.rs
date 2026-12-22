//! Jendela aplikasi BFTX Musik.
//!
//! [`view`] menggambar jendela dari keadaan yang diberikan. [`App`]
//! menyambungkannya ke mesin: beranda, hasil cari, dan halaman dimuat di utas
//! sendiri, sampul dimuat oleh [`images`], dan lagu diputar oleh pengendali
//! pemutar di mesin.
//!
//! Pekerjaan yang tidak menggambar, seperti mencatat riwayat putar, kontrol
//! media Windows, dan ikon baki, dijalankan di [`eframe::App::logic`]. Bagian
//! itu tetap jalan selama jendelanya disembunyikan ke baki.

mod gerak;
pub mod identity;
pub mod images;
pub mod login;
pub mod media;
mod pages;
mod paint;
mod parts;
pub mod store;
pub mod theme;
pub mod tray;
pub mod vault;
pub mod view;
mod widgets;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::account::Session;
use bftx_musik_core::lyrics::Found;
use bftx_musik_core::model::{Account, AccountLibrary, Link, Page, SearchKind, Shelf, Song, Target};
use bftx_musik_core::player::{Player, Snapshot, Status};
use bftx_musik_core::{Engine, Error};
use eframe::egui;
use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;

use crate::images::{Fetcher, Images};
use crate::media::{Command, MediaControls};
use crate::store::{Library, SavedAccount, Session as LastSession, Settings, Store};
use crate::tray::{Tray, TrayCommand};
use crate::view::{
    AccountState, Action, Content, Load, Route, SearchResults, SleepChoice, SleepShown, ViewState, WindowAction,
};

/// Nama aplikasi, dipakai untuk judul jendela.
pub const NAME: &str = "BFTX Musik";

/// Ukuran jendela saat pertama kali dibuka, dan yang paling kecil.
const WINDOW: [f32; 2] = [1180.0, 760.0];
const SMALLEST: [f32; 2] = [900.0, 600.0];

/// Pengaturan jendela aplikasi. Ukurannya mengikuti jendela terakhir.
pub fn options() -> eframe::NativeOptions {
    options_for(&Store::locate())
}

/// Pengaturan jendela dengan ukuran jendela terakhir yang diingat `store`.
pub fn options_for(store: &Store) -> eframe::NativeOptions {
    let settings = store.load_settings();
    let size = settings.window.map_or(WINDOW, |[width, height]| [width.max(SMALLEST[0]), height.max(SMALLEST[1])]);
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(NAME)
            .with_inner_size(size)
            .with_maximized(settings.maximized)
            .with_min_inner_size(SMALLEST)
            // Bilah judul Windows diganti bilah atas aplikasi sendiri.
            .with_decorations(false)
            .with_icon(Arc::new(theme::icon())),
        ..Default::default()
    };
    options.wgpu_options.wgpu_setup = graphics();
    options
}

/// Pengaturan kartu grafis.
///
/// Bawaan eframe cocok untuk gim: semua penggambar dinyalakan, kartu grafis
/// tercepat yang dipilih, dan blok memori besar dipesan di muka. Di laptop
/// pengembang, jendela ini memakai 334 MB dengan bawaan itu dan sekitar 200 MB
/// dengan pengaturan di bawah.
///
/// Tiap penggambar yang dinyalakan memuat pengandar kartu grafisnya sendiri,
/// walaupun akhirnya tidak dipakai menggambar. Jadi di Windows hanya DX12 yang
/// dinyalakan. Windows 10 ke atas selalu punya DX12, dengan penggambar
/// perangkat lunak kalau kartu grafisnya tidak mendukung. Variabel lingkungan
/// `WGPU_BACKEND` (misalnya `vulkan` atau `gl`) dan `WGPU_POWER_PREF`
/// (`high` untuk kartu grafis tercepat) mengganti pilihan ini.
fn graphics() -> WgpuSetup {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    if cfg!(windows) && wgpu::Backends::from_env().is_none() {
        setup.instance_descriptor.backends = wgpu::Backends::DX12;
    }
    setup.power_preference = wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
    let usual = Arc::clone(&setup.device_descriptor);
    setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..usual(adapter)
    });
    WgpuSetup::CreateNew(setup)
}

/// Membuka jendela dan menjalankan aplikasi sampai jendelanya ditutup.
///
/// Sebelum jendelanya dibuat, aplikasi ini memakai pengenal `BFTX.Musik` dan
/// memastikan pintasannya ada di menu Start, kalau pintasan itu dipakai. Dari
/// situ Windows membaca namanya untuk kontrol media.
pub fn run() -> eframe::Result {
    login::clean_leftovers();
    let store = Store::locate();
    if store.wants_start_menu(&store.load_settings()) {
        identity::prepare();
    }
    let options = options_for(&store);
    eframe::run_native(
        NAME,
        options,
        Box::new(move |creation| Ok(Box::new(App::with_store(&creation.egui_ctx, store)))),
    )
}

/// Halaman yang disimpan, supaya kembali ke sana tidak memuat ulang.
const PAGES_KEPT: usize = 24;
/// Panjang riwayat untuk tombol kembali.
const HISTORY_KEPT: usize = 60;
/// Lirik yang diingat, untuk lagu-lagu terakhir.
const LYRICS_KEPT: usize = 40;
/// Pengaturan yang berubah disimpan setelah tidak berubah selama ini.
const SETTINGS_SETTLE: Duration = Duration::from_secs(2);
/// Saran pencarian diminta setelah pengetikan berhenti selama ini.
const SUGGEST_WAIT: Duration = Duration::from_millis(180);
/// Lama keterangan singkat di atas bilah pemutar tampil.
const NOTICE_SHOWN: Duration = Duration::from_millis(2600);
/// Selama lagu berjalan, posisinya di sesi terakhir diperbarui sesering ini.
const SESSION_EVERY: Duration = Duration::from_secs(20);

/// Yang diminta ke mesin. Dijalankan di utas tersendiri.
#[derive(Clone)]
enum Request {
    Home,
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
}

/// Hasil jendela masuk Google, setelah sesinya diperiksa ke YouTube.
enum SignedIn {
    Done(Session, Account),
    Cancelled,
    Failed(String),
}

/// Jawaban sebuah [`Request`].
enum Arrival {
    Home(Load<Vec<Shelf>>),
    Songs { search: u64, songs: Load<Vec<Song>> },
    Links { search: u64, kind: SearchKind, links: Load<Vec<Link>> },
    Page { target: Target, page: Load<Page> },
    Lyrics { video_id: String, lyrics: Load<Option<Found>> },
    Account { generation: u64, outcome: Result<(Account, Load<AccountLibrary>), Error> },
    SignIn(SignedIn),
    Suggest { text: String, found: Vec<String> },
    Radio { radio: u64, song: Song, songs: Result<Vec<Song>, Error> },
}

impl Request {
    /// Menjalankan permintaan. Boleh menunggu jaringan.
    fn run(self, engine: &Engine) -> Arrival {
        match self {
            Request::Home => Arrival::Home(loaded(engine.home())),
            Request::Songs { search, query } => Arrival::Songs { search, songs: loaded(engine.search_songs(&query)) },
            Request::Links { search, kind, query } => {
                Arrival::Links { search, kind, links: loaded(engine.search_links(&query, kind)) }
            }
            Request::Page(target) => {
                let page = loaded(engine.open(&target));
                Arrival::Page { target, page }
            }
            Request::Lyrics { song, length } => {
                let lyrics = loaded(engine.lyrics(&song, length));
                Arrival::Lyrics { video_id: song.video_id, lyrics }
            }
            Request::Account { generation } => {
                let outcome = engine.account().map(|account| (account, loaded(engine.youtube_library())));
                Arrival::Account { generation, outcome }
            }
            Request::SignIn => Arrival::SignIn(sign_in(engine)),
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
        }
    }

    /// Jawaban untuk permintaan yang tidak sempat dijalankan.
    fn failed(self, detail: &str) -> Arrival {
        match self {
            Request::Home => Arrival::Home(failed(detail)),
            Request::Songs { search, .. } => Arrival::Songs { search, songs: failed(detail) },
            Request::Links { search, kind, .. } => Arrival::Links { search, kind, links: failed(detail) },
            Request::Page(target) => Arrival::Page { target, page: failed(detail) },
            Request::Lyrics { song, .. } => Arrival::Lyrics { video_id: song.video_id, lyrics: failed(detail) },
            Request::Account { generation } => {
                Arrival::Account { generation, outcome: Err(Error::Network(detail.to_owned())) }
            }
            Request::SignIn => Arrival::SignIn(SignedIn::Failed(detail.to_owned())),
            Request::Suggest { text } => Arrival::Suggest { text, found: Vec::new() },
            Request::Radio { radio, song } => {
                Arrival::Radio { radio, song, songs: Err(Error::Network(detail.to_owned())) }
            }
        }
    }
}

/// Membuka jendela masuk Google, lalu memastikan YouTube Music mengenali
/// sesi yang didapat. Sesinya langsung dipakai mesin kalau dikenali.
fn sign_in(engine: &Engine) -> SignedIn {
    let session = match login::sign_in() {
        login::SignIn::Signed(session) => session,
        login::SignIn::Cancelled => return SignedIn::Cancelled,
        login::SignIn::Failed(detail) => return SignedIn::Failed(detail),
    };
    engine.set_session(Some(session.clone()));
    match engine.account() {
        Ok(account) => SignedIn::Done(session, account),
        Err(err) => {
            engine.set_session(None);
            SignedIn::Failed(format!("Google menerima masuknya, tetapi YouTube Music tidak mengenali sesinya ({err})."))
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

/// Menit timer tidur sebagai teks: `30 menit` atau `1 jam`.
fn minutes_text(minutes: u32) -> String {
    if minutes.is_multiple_of(60) { format!("{} jam", minutes / 60) } else { format!("{minutes} menit") }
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
    /// Lagu terakhir yang dicatat di riwayat putar.
    last_played: Option<String>,
    /// Lirik per ID lagu.
    lyrics: HashMap<String, Load<Option<Found>>>,
    /// Akun Google dan pustaka YouTube Music-nya.
    account: AccountState,
    /// Bertambah tiap kali sesi akun berganti, supaya jawaban untuk sesi
    /// lama dilewati.
    account_generation: u64,
    /// Kontrol media Windows. Kosong sebelum jendelanya ada, dan kalau
    /// Windows menolak.
    media: Option<MediaControls>,
    /// Sudah dicoba mendaftar ke kontrol media Windows.
    media_tried: bool,
    /// Ikon di baki sistem. Ada selama "tutup ke baki" menyala.
    tray: Option<Tray>,
    /// Keterangan dan keadaan putar yang terakhir dikirim ke ikon baki.
    tray_shown: Option<(String, bool)>,
    /// Pengguna memilih Keluar dari ikon baki: penutupan berikutnya tidak
    /// ditahan.
    quitting: bool,
    /// Jendela sedang disembunyikan ke baki.
    hidden: bool,
    /// Halaman yang lagunya diputar begitu halamannya selesai dimuat.
    play_when_loaded: Option<Target>,
    home: Load<Vec<Shelf>>,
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
    /// Sesi terakhir yang disimpan: lagu, urutannya, panjang antrean, dan
    /// sedang berjalan atau tidak, lalu kapan disimpan.
    session_saved: Option<((String, usize, usize, bool), Instant)>,
    arrivals: Receiver<Arrival>,
    for_arrivals: Sender<Arrival>,
    ctx: egui::Context,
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
        let repaint = ctx.clone();
        let player = Player::for_engine(Arc::clone(&engine), move || repaint.request_repaint());
        let for_images = Arc::clone(&engine);
        let fetch: Fetcher = Arc::new(move |url: &str| for_images.fetch_image(url).map_err(|err| err.to_string()));
        let (for_arrivals, arrivals) = mpsc::channel();
        let settings = store.load_settings();
        let library = store.load_library();
        player.set_volume(settings.volume);
        player.set_shuffle(settings.shuffle);
        player.set_repeat(settings.repeat);
        player.set_autoplay(settings.autoplay);
        player.set_normalize(settings.normalize);
        // Antrean dan posisi terakhir kembali, tanpa langsung diputar.
        if let Some(last) = store.load_session() {
            player.restore(last.queue, last.index, Duration::from_secs_f64(last.position.max(0.0)));
        }
        // Sesi akun dipasang sebelum beranda diminta, supaya beranda yang
        // dimuat adalah beranda akun itu.
        let account = match store.load_account().and_then(|saved| Some((Session::new(saved.cookies)?, saved.account))) {
            Some((session, account)) => {
                engine.set_session(Some(session));
                AccountState::SignedIn { account, library: Load::Loading }
            }
            None => AccountState::SignedOut,
        };
        let mut app = App {
            engine,
            player,
            images: Images::new(ctx, fetch),
            view: ViewState::default(),
            route: Route::Home,
            history: Vec::new(),
            forward: Vec::new(),
            store,
            settings,
            settings_changed: None,
            library,
            last_played: None,
            lyrics: HashMap::new(),
            account,
            account_generation: 0,
            media: None,
            media_tried: false,
            tray: None,
            tray_shown: None,
            quitting: false,
            hidden: false,
            play_when_loaded: None,
            home: Load::Loading,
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
        };
        app.send(Request::Home);
        if app.account.is_signed_in() {
            app.send(Request::Account { generation: 0 });
        }
        app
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
        if self.engine.take_session_rejected() && self.account.is_signed_in() {
            self.session_ended();
        }

        let snapshot = self.player.snapshot();
        let title = window_title(&snapshot);
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        self.record_play(&snapshot);
        if !self.hidden {
            self.follow_window(ctx);
        }
        let commands = self.media.as_ref().map(MediaControls::commands).unwrap_or_default();
        for command in commands {
            self.media_command(command, &snapshot);
        }
        if let Some(media) = &mut self.media {
            media.update(&snapshot);
        }
        self.tray_tick(ctx, &snapshot);
        self.close_to_tray(ctx);
        if let Some(changed) = self.settings_changed {
            let waited = changed.elapsed();
            if waited >= SETTINGS_SETTLE {
                self.save_settings();
            } else {
                ctx.request_repaint_after(SETTINGS_SETTLE - waited);
            }
        }
        self.sleep_tick(ctx, &snapshot);
        self.keep_session(&snapshot, false);
        let now = Instant::now();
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
        let Some(song) = &snapshot.song else { return };
        if snapshot.queue.is_empty() {
            return;
        }
        let mark = (song.video_id.clone(), snapshot.index, snapshot.queue.len(), snapshot.status == Status::Playing);
        let due = match &self.session_saved {
            None => true,
            Some((saved, at)) => *saved != mark || (mark.3 && at.elapsed() >= SESSION_EVERY),
        };
        if !(now || due) {
            return;
        }
        if let Some(session) = LastSession::of(&snapshot.queue, snapshot.index, snapshot.position) {
            // Kalau gagal, sesinya hanya tidak dilanjutkan lain kali.
            let _ = self.store.save_session(&session);
        }
        self.session_saved = Some((mark, Instant::now()));
    }

    /// Menampilkan keterangan singkat di atas bilah pemutar.
    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now() + NOTICE_SHOWN));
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
            queue: &snapshot.queue,
            recent: &self.library.recent,
            settings: &self.settings,
            start_menu: self.store.wants_start_menu(&self.settings),
            data_folder: self.store.folder(),
            account: &self.account,
            library: &self.library,
            lyrics: snapshot.song.as_ref().and_then(|song| self.lyrics.get(&song.video_id)),
            player: &snapshot,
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
            Action::ToggleSave(link) => {
                self.library.toggle_save(&link);
                self.save_library();
            }
            Action::ClearHistory => {
                self.library.clear_history();
                self.save_library();
            }
            Action::SignIn => {
                if self.account != AccountState::SigningIn {
                    self.account = AccountState::SigningIn;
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
            Action::Retry => match self.route.clone() {
                Route::Home => {
                    self.home = Load::Loading;
                    self.send(Request::Home);
                }
                Route::Search => {
                    if let Some(query) = self.search.as_ref().map(|search| search.query.clone()) {
                        self.start_search(query);
                    }
                }
                Route::Page(target) => self.load_page(target),
                // Lirik yang gagal dimuat diminta lagi oleh halamannya.
                Route::Playing => {
                    if let Some(song) = self.player.snapshot().song {
                        self.lyrics.remove(&song.video_id);
                    }
                }
                Route::Library => {
                    if let AccountState::SignedIn { library, .. } = &mut self.account {
                        *library = Load::Loading;
                        let generation = self.account_generation;
                        self.send(Request::Account { generation });
                    }
                }
                Route::Settings => {}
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

    /// Sesi akun ditolak YouTube: sesinya dilepas dan dihapus dari
    /// simpanan, dan pengguna diminta masuk lagi.
    fn session_ended(&mut self) {
        self.engine.set_session(None);
        self.store.clear_account();
        self.account = AccountState::Expired;
        self.account_changed();
    }

    /// Sesi akun berganti: beranda dan halaman yang tersimpan dimuat ulang,
    /// karena isinya bergantung pada akun. Jawaban untuk sesi lama dilewati.
    fn account_changed(&mut self) {
        self.account_generation += 1;
        self.home = Load::Loading;
        self.send(Request::Home);
        self.pages.clear();
        if let Route::Page(target) = self.route.clone() {
            self.load_page(target);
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
        let Route::Page(target) = &self.route else { return };
        let target = target.clone();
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
            self.tray = Tray::create(&theme::icon_sized(32), &self.title, move || wake.request_repaint()).ok();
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
        let requested = ctx.input(|input| input.viewport().close_requested());
        if !requested || self.quitting || !self.settings.close_to_tray {
            return;
        }
        let Some(tray) = &mut self.tray else { return };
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

    fn show_window(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.hidden = false;
    }

    /// Mendaftarkan jendela ke kontrol media Windows, sekali saja.
    fn attach_media(&mut self, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if self.media_tried {
            return;
        }
        self.media_tried = true;
        let handle = frame.window_handle().ok().map(|handle| handle.as_raw());
        let Some(RawWindowHandle::Win32(handle)) = handle else { return };
        let repaint = self.ctx.clone();
        self.media = MediaControls::attach(handle.hwnd.get(), move || repaint.request_repaint()).ok();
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

    /// Mencatat ukuran jendela dan dibesarkan atau tidaknya, untuk dibuka
    /// dengan ukuran yang sama lain kali.
    fn follow_window(&mut self, ctx: &egui::Context) {
        let (inner, maximized) = ctx.input(|input| (input.viewport().inner_rect, input.viewport().maximized));
        let Some(maximized) = maximized else { return };
        let mut changed = maximized != self.settings.maximized;
        self.settings.maximized = maximized;
        if let Some(inner) = inner.filter(|_| !maximized) {
            let size = [inner.width().round(), inner.height().round()];
            changed |= self.settings.window != Some(size);
            self.settings.window = Some(size);
        }
        if changed {
            self.settings_changed = Some(Instant::now());
        }
    }

    fn save_settings(&mut self) {
        self.settings_changed = None;
        // Kalau gagal, pengaturan hanya tidak diingat. Aplikasi tetap jalan.
        let _ = self.store.save_settings(&self.settings);
    }

    fn save_library(&self) {
        let _ = self.store.save_library(&self.library);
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
        let engine = Arc::clone(&self.engine);
        let sender = self.for_arrivals.clone();
        let ctx = self.ctx.clone();
        let work = request.clone();
        let spawned = thread::Builder::new().name("bftx-musik-muat".to_owned()).spawn(move || {
            let _ = sender.send(work.run(&engine));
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
            Arrival::Home(home) => self.home = home,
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
            Arrival::SignIn(outcome) => match outcome {
                SignedIn::Done(session, account) => {
                    let saved = SavedAccount { cookies: session.cookies().to_vec(), account: account.clone() };
                    // Kalau gagal disimpan, akunnya tetap dipakai sampai
                    // aplikasi ditutup.
                    let _ = self.store.save_account(&saved);
                    self.account = AccountState::SignedIn { account, library: Load::Loading };
                    self.account_changed();
                    let generation = self.account_generation;
                    self.send(Request::Account { generation });
                }
                SignedIn::Cancelled => {
                    if self.account == AccountState::SigningIn {
                        self.account = AccountState::SignedOut;
                    }
                }
                SignedIn::Failed(detail) => self.account = AccountState::Failed(detail),
            },
            Arrival::Account { generation, outcome } => {
                if generation != self.account_generation || !self.account.is_signed_in() {
                    return;
                }
                match outcome {
                    Ok((account, library)) => {
                        // Nama atau foto yang berganti di YouTube ikut diingat.
                        if let Some(mut saved) = self.store.load_account()
                            && saved.account != account
                        {
                            saved.account = account.clone();
                            let _ = self.store.save_account(&saved);
                        }
                        self.account = AccountState::SignedIn { account, library };
                    }
                    Err(Error::SignedOut) => self.session_ended(),
                    Err(err) => {
                        if let AccountState::SignedIn { library, .. } = &mut self.account {
                            *library = loaded(Err(err));
                        }
                    }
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

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.attach_media(frame);
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn on_exit(&mut self) {
        if self.settings_changed.is_some() {
            self.save_settings();
        }
        let snapshot = self.player.snapshot();
        self.keep_session(&snapshot, true);
    }
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::model::Named;

    use super::*;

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

    #[test]
    fn radio_starts_with_its_song_once() {
        let similar = ["aaaaaaaaaa1", "aaaaaaaaaa2", "aaaaaaaaaa1", "aaaaaaaaaa3"].map(named_song).to_vec();
        let queue = radio_queue(named_song("aaaaaaaaaa1"), similar);
        let ids: Vec<_> = queue.iter().map(|song| song.video_id.as_str()).collect();
        assert_eq!(ids, ["aaaaaaaaaa1", "aaaaaaaaaa2", "aaaaaaaaaa3"]);
    }

    #[test]
    fn sleep_minutes_read_as_minutes_or_hours() {
        assert_eq!(minutes_text(15), "15 menit");
        assert_eq!(minutes_text(45), "45 menit");
        assert_eq!(minutes_text(60), "1 jam");
        assert_eq!(minutes_text(120), "2 jam");
    }
}
