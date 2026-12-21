//! Jendela aplikasi BFTX Musik.
//!
//! [`view`] menggambar jendela dari keadaan yang diberikan. [`App`]
//! menyambungkannya ke mesin: beranda, hasil cari, dan halaman dimuat di utas
//! sendiri, sampul dimuat oleh [`images`], dan lagu diputar oleh pengendali
//! pemutar di mesin.

pub mod images;
pub mod media;
mod pages;
mod paint;
mod parts;
pub mod store;
pub mod theme;
pub mod view;
mod widgets;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::lyrics::Lyrics;
use bftx_musik_core::model::{Link, Page, SearchKind, Shelf, Song, Target};
use bftx_musik_core::player::{Player, Snapshot};
use bftx_musik_core::{Engine, Error};
use eframe::egui;
use eframe::egui_wgpu::{WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;

use crate::images::{Fetcher, Images};
use crate::media::{Command, MediaControls};
use crate::store::{Library, Settings, Store};
use crate::view::{Action, Content, Load, Route, SearchResults, ViewState, WindowAction};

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
pub fn run() -> eframe::Result {
    eframe::run_native(NAME, options(), Box::new(|creation| Ok(Box::new(App::new(&creation.egui_ctx)))))
}

/// Halaman yang disimpan, supaya kembali ke sana tidak memuat ulang.
const PAGES_KEPT: usize = 24;
/// Panjang riwayat untuk tombol kembali.
const HISTORY_KEPT: usize = 60;
/// Lirik yang diingat, untuk lagu-lagu terakhir.
const LYRICS_KEPT: usize = 40;
/// Pengaturan yang berubah disimpan setelah tidak berubah selama ini.
const SETTINGS_SETTLE: Duration = Duration::from_secs(2);

/// Yang diminta ke mesin. Dijalankan di utas tersendiri.
#[derive(Clone)]
enum Request {
    Home,
    Songs { search: u64, query: String },
    Links { search: u64, kind: SearchKind, query: String },
    Page(Target),
    Lyrics { song: Song, length: Option<Duration> },
}

/// Jawaban sebuah [`Request`].
enum Arrival {
    Home(Load<Vec<Shelf>>),
    Songs { search: u64, songs: Load<Vec<Song>> },
    Links { search: u64, kind: SearchKind, links: Load<Vec<Link>> },
    Page { target: Target, page: Load<Page> },
    Lyrics { video_id: String, lyrics: Load<Option<Lyrics>> },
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
    lyrics: HashMap<String, Load<Option<Lyrics>>>,
    /// Kontrol media Windows. Kosong sebelum jendelanya ada, dan kalau
    /// Windows menolak.
    media: Option<MediaControls>,
    /// Sudah dicoba mendaftar ke kontrol media Windows.
    media_tried: bool,
    /// Halaman yang lagunya diputar begitu halamannya selesai dimuat.
    play_when_loaded: Option<Target>,
    home: Load<Vec<Shelf>>,
    search: Option<SearchResults>,
    /// Nomor urut pencarian terakhir.
    search_id: u64,
    pages: HashMap<Target, Load<Page>>,
    /// Antrean yang terakhir dikirim ke pemutar.
    queue: Vec<Song>,
    /// Judul jendela yang terakhir dipasang.
    title: String,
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
            media: None,
            media_tried: false,
            play_when_loaded: None,
            home: Load::Loading,
            search: None,
            search_id: 0,
            pages: HashMap::new(),
            queue: Vec::new(),
            title: NAME.to_owned(),
            arrivals,
            for_arrivals,
            ctx: ctx.clone(),
        };
        app.send(Request::Home);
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

    /// Antrean yang terakhir dikirim ke pemutar.
    pub fn queue(&self) -> &[Song] {
        &self.queue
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

    /// Lirik lagu `video_id`, kalau pernah diminta.
    pub fn lyrics(&self, video_id: &str) -> Option<&Load<Option<Lyrics>>> {
        self.lyrics.get(video_id)
    }

    pub fn images(&self) -> &Images {
        &self.images
    }

    /// Jendelanya sudah terdaftar di kontrol media Windows.
    pub fn media_attached(&self) -> bool {
        self.media.is_some()
    }

    /// Menggambar satu bingkai dan menjalankan apa yang diminta pengguna.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        while let Ok(arrival) = self.arrivals.try_recv() {
            self.accept(arrival);
        }
        self.images.begin_frame();

        let snapshot = self.player.snapshot();
        let title = window_title(&snapshot);
        if title != self.title {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        self.record_play(&snapshot);
        self.follow_window(ui.ctx());
        let commands = self.media.as_ref().map(MediaControls::commands).unwrap_or_default();
        for command in commands {
            self.media_command(command, &snapshot);
        }
        if let Some(media) = &mut self.media {
            media.update(&snapshot);
        }
        if self.settings_changed.is_some_and(|changed| changed.elapsed() >= SETTINGS_SETTLE) {
            self.save_settings();
        }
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
            queue: &self.queue,
            recent: &self.library.recent,
            library: &self.library,
            lyrics: snapshot.song.as_ref().and_then(|song| self.lyrics.get(&song.video_id)),
            player: &snapshot,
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
                self.start_search(query);
                self.go(Route::Search);
            }
            Action::Play { songs, index } => {
                self.play_when_loaded = None;
                self.queue.clone_from(&songs);
                self.player.play(songs, index);
            }
            Action::PlayTarget(target) => match self.pages.get(&target) {
                Some(Load::Ready(page)) => {
                    let songs = page.songs.clone();
                    self.play_when_loaded = None;
                    if !songs.is_empty() {
                        self.queue.clone_from(&songs);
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
                Route::Library => {}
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
                        self.queue.clone_from(&songs);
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
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.attach_media(frame);
        self.frame(ui);
    }

    fn on_exit(&mut self) {
        if self.settings_changed.is_some() {
            self.save_settings();
        }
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
}
