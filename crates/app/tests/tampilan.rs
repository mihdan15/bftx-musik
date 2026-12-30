//! Uji tampilan tanpa membuka jendela. Keadaannya dibuat di sini, jadi tidak
//! ada jaringan dan tidak ada suara. Sampulnya dibuat oleh pengambil gambar
//! palsu.
//!
//! Uji `potret` menggambar tiap keadaan ke berkas PNG untuk dilihat mata. Ia
//! butuh folder tujuan, jadi tidak ikut `cargo test` biasa:
//!
//! ```text
//! BFTX_MUSIK_POTRET=/folder/tujuan cargo test -p bftx-musik-app --test tampilan -- --ignored
//! ```
//!
//! Dengan `BFTX_MUSIK_POTRET_SKALA=2` gambarnya dua kali lebih rapat, seperti
//! di layar beresolusi tinggi. `BFTX_MUSIK_POTRET_HANYA=22,29` menggambar
//! adegan yang namanya berawalan itu saja. Uji `film` menggambar potongan
//! berurutan dari yang bergerak, misalnya baris lirik yang berganti.

mod alat;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use bftx_musik_app::images::{Fetcher, Images};
use bftx_musik_app::island::CANVAS;
use bftx_musik_app::offline::{LIMIT, Offline};
use bftx_musik_app::playlists::{PlaylistId, Playlists};
use bftx_musik_app::store::{Library, LyricsSize, MiniLook, Settings};
use bftx_musik_app::view::{
    self, AccountState, Action, Content, Load, Mini, Route, SearchResults, Setting, SleepChoice, SleepShown, Slide,
    UpdateState, ViewState, WindowAction,
};
use bftx_musik_app::{logo, theme};
use bftx_musik_core::equalizer::{FLAT, PRESETS};
use bftx_musik_core::lyrics::{Found, Line, Lyrics, Source, Word, paced};
use bftx_musik_core::model::{Account, AccountLibrary, Card, Explore, Link, Mood, Named, Page, Shelf, Song, Target};
use bftx_musik_core::news::{self, Change, Mark, News, Platform};
use bftx_musik_core::palette::{self, THEMES};
use bftx_musik_core::player::{Snapshot, Status, Trouble, TroubleKind};
use bftx_musik_core::queue::Repeat;
use bftx_musik_core::translate::Translation;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, ResizeDirection, Role, Vec2, pos2, vec2};
use egui_kittest::HarnessBuilder;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use alat::Held;

const WINDOW: Vec2 = vec2(1180.0, 760.0);
const SMALLEST: Vec2 = vec2(900.0, 600.0);
/// Jendela yang cukup tinggi supaya semua isi halaman terlihat. Klik di uji
/// ini klik tetikus sungguhan, jadi yang diklik harus ada di layar.
const TALL: Vec2 = vec2(1180.0, 1600.0);
/// Jendela untuk gambar di situs (`web/`). Lebih kecil dari biasanya, jadi
/// tulisannya masih terbaca saat gambarnya dikecilkan.
const SITE: Vec2 = vec2(1040.0, 680.0);
/// Jendela mini player dengan baris lirik.
const MINI: Vec2 = vec2(392.0, 174.0);
/// Panel atas di tengah layar.
const TOP: Option<Mini> = Some(Mini::Top { lean: 0.0, aside: false });
/// Bagian layar di sekitar panel atas, untuk gambarnya.
const AROUND_TOP: Vec2 = vec2(560.0, 184.0);

const OFFLINE: &str = "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi.";

/// Keadaan yang digambar, sebelum pemuat gambarnya ada.
struct Setup {
    route: Route,
    can_go_back: bool,
    can_go_forward: bool,
    recent: Vec<Link>,
    home: Load<Vec<Shelf>>,
    search: Option<SearchResults>,
    page: Option<Load<Page>>,
    explore: Option<Load<Explore>>,
    mood: Option<Load<Vec<Shelf>>>,
    queue: Vec<Song>,
    library: Library,
    playlists: Playlists,
    offline: Offline,
    lyrics: Option<Load<Option<Found>>>,
    translation: Option<Load<Translation>>,
    latin: Option<Load<Vec<Option<String>>>>,
    related: Option<Load<Vec<Shelf>>>,
    settings: Settings,
    start_menu: bool,
    data_folder: Option<PathBuf>,
    account: AccountState,
    update: UpdateState,
    mini: Option<Mini>,
    /// Digambar di atas peramban karangan yang terang atau gelap, seperti panel
    /// atas di layar.
    over_browser: Option<Browser>,
    player: Snapshot,
    suggestions: Option<(String, Vec<String>)>,
    sleep: Option<SleepShown>,
    notice: Option<String>,
    fetch: Fetcher,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            route: Route::Home,
            can_go_back: false,
            can_go_forward: false,
            recent: Vec::new(),
            home: Load::Ready(Vec::new()),
            search: None,
            page: None,
            explore: None,
            mood: None,
            queue: Vec::new(),
            library: Library::default(),
            playlists: Playlists::default(),
            offline: Offline::default(),
            // Lirik yang sudah dicari dan tidak ada, supaya halaman Sedang
            // diputar tidak terus memintanya.
            lyrics: Some(Load::Ready(None)),
            translation: None,
            latin: None,
            related: None,
            settings: Settings::default(),
            start_menu: true,
            data_folder: None,
            account: AccountState::SignedOut,
            update: UpdateState::Unknown,
            mini: None,
            over_browser: None,
            player: Snapshot::default(),
            suggestions: None,
            sleep: None,
            notice: None,
            fetch: Arc::new(|_: &str| Err("uji ini tidak memuat gambar".to_owned())),
        }
    }
}

struct Scene {
    state: ViewState,
    images: Images,
    setup: Setup,
    /// Semua yang diminta pengguna sejak adegan dibuat.
    actions: Vec<Action>,
}

/// Jendela uji yang sedang menampilkan adegannya.
type Harness = egui_kittest::Harness<'static, Held<Scene>>;

impl Scene {
    fn ui(&mut self, ui: &mut egui::Ui) {
        self.images.begin_frame();
        let setup = &self.setup;
        if let Some(look) = setup.over_browser {
            browser(ui, look);
        }
        let content = Content {
            route: &setup.route,
            can_go_back: setup.can_go_back,
            can_go_forward: setup.can_go_forward,
            home: &setup.home,
            search: setup.search.as_ref(),
            page: setup.page.as_ref(),
            explore: setup.explore.as_ref(),
            mood: setup.mood.as_ref(),
            queue: &setup.queue,
            recent: &setup.recent,
            library: &setup.library,
            playlists: &setup.playlists,
            offline: &setup.offline,
            lyrics: setup.lyrics.as_ref(),
            translation: setup.translation.as_ref(),
            latin: setup.latin.as_ref(),
            related: setup.related.as_ref(),
            settings: &setup.settings,
            start_menu: setup.start_menu,
            data_folder: setup.data_folder.as_deref(),
            account: &setup.account,
            update: &setup.update,
            mini: setup.mini,
            player: &setup.player,
            cover: setup.player.song.as_ref().and_then(|song| song.thumbnail.as_deref()),
            suggestions: setup.suggestions.as_ref(),
            sleep: setup.sleep,
            notice: setup.notice.as_deref(),
        };
        let actions = view::draw(ui, &mut self.state, &mut self.images, &content);
        self.actions.extend(actions);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Browser {
    Light,
    Dark,
}

/// Jendela peramban karangan yang dibesarkan, sebagai yang ada di belakang
/// panel atas: deretan tab, bilah alamat, dan halamannya.
fn browser(ui: &egui::Ui, look: Browser) {
    let (painter, window) = (ui.painter(), ui.max_rect());
    let gray = |light: u8| egui::Color32::from_gray(if look == Browser::Dark { 30 + (255 - light) / 2 } else { light });
    let part = |left: f32, top: f32, wide: f32, tall: f32| Rect::from_min_size(pos2(left, top), vec2(wide, tall));
    painter.rect_filled(window, 0, gray(255));
    painter.rect_filled(part(0.0, 0.0, window.width(), 41.0), 0, gray(222));
    for (tab, name) in ["Kotak masuk", "Laporan bulanan", "Jadwal rapat"].into_iter().enumerate() {
        let area = part(8.0 + 178.0 * tab as f32, 7.0, 170.0, 34.0);
        let fill = if tab == 0 { gray(255) } else { gray(222) };
        painter.rect_filled(area, egui::CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 }, fill);
        painter.circle_filled(area.left_center() + vec2(18.0, 0.0), 6.0, gray(150));
        painter.text(
            area.left_center() + vec2(32.0, 0.0),
            egui::Align2::LEFT_CENTER,
            name,
            theme::regular(12.0),
            gray(60),
        );
    }
    painter.rect_filled(part(70.0, 48.0, window.width() - 150.0, 28.0), 14, gray(238));
    painter.text(pos2(90.0, 62.0), egui::Align2::LEFT_CENTER, "contoh.id/kotak-masuk", theme::regular(12.5), gray(90));
    for row in 0..6 {
        let top = 100.0 + 26.0 * row as f32;
        painter.rect_filled(part(40.0, top, 90.0 + 13.0 * ((row * 7) % 5) as f32, 9.0), 4, gray(205));
        painter.rect_filled(part(210.0, top, 250.0 - 21.0 * ((row * 3) % 4) as f32, 9.0), 4, gray(226));
    }
}

fn builder(size: Vec2) -> HarnessBuilder<Held<Scene>> {
    // Geseran rak, pudar sampul, dan pergantian spanduk butuh beberapa bingkai
    // sampai tenang.
    Harness::builder().with_size(size).with_max_steps(16)
}

fn build(builder: HarnessBuilder<Held<Scene>>, setup: Setup) -> Harness {
    let create = |ctx: &egui::Context| {
        theme::install(ctx);
        let images = Images::new(ctx, Arc::clone(&setup.fetch));
        Scene { state: ViewState::default(), images, setup, actions: Vec::new() }
    };
    alat::build(builder, create, Scene::ui)
}

fn harness_sized(setup: Setup, size: Vec2) -> Harness {
    build(builder(size), setup)
}

fn harness(setup: Setup) -> Harness {
    harness_sized(setup, WINDOW)
}

/// Mengambil semua permintaan yang terkumpul dan mengosongkannya. Lagu yang
/// mulai dimuat begitu tetikusnya ditekan dilewati, karena itu terjadi di tiap
/// klik pada lagu. Ujinya sendiri di [`songs_load_as_soon_as_they_are_pressed`].
fn taken(harness: &mut Harness) -> Vec<Action> {
    let mut actions = std::mem::take(&mut harness.state_mut().actions);
    actions.retain(|action| !matches!(action, Action::Prepare(_)));
    actions
}

/// Mengeklik tombol bernama `label`. Dicari bersama perannya, karena tombol
/// yang sedang ditunjuk juga menampilkan namanya sebagai keterangan.
fn press(harness: &mut Harness, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.run();
}

/// Pilihan atau sakelar bernama `label` sedang menyala.
fn is_on(harness: &Harness, role: Role, label: &str) -> bool {
    harness.get_by_role_and_label(role, label).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

/// Mengeklik sakelar bernama `label`.
fn flip(harness: &mut Harness, label: &str) {
    harness.get_by_role_and_label(Role::Switch, label).click();
    harness.run();
}

/// Membuka dialog Pengaturan di bagian `section`.
fn open_settings(harness: &mut Harness, section: &str) {
    if harness.query_by_role_and_label(Role::Dialog, "Pengaturan").is_none() {
        press(harness, "Pengaturan");
    }
    harness.get_by_role_and_label(Role::Tab, section).click();
    harness.run();
}

/// Menunjuk kendali bernama `label` sampai tampilannya tenang.
fn hover(harness: &mut Harness, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).hover();
    harness.run();
}

fn named(name: &str) -> Named {
    Named { name: name.to_owned(), browse_id: None }
}

fn song(id: &str, title: &str, artist: &str, album: Option<&str>, seconds: u32) -> Song {
    Song {
        video_id: id.to_owned(),
        title: title.to_owned(),
        artists: vec![named(artist)],
        album: album.map(named),
        duration_secs: Some(seconds),
        thumbnail: None,
        explicit: false,
    }
}

/// Judul dan nama karangan, supaya uji tidak bergantung pada lagu sungguhan.
fn songs() -> Vec<Song> {
    vec![
        song("aaaaaaaaaa1", "Pagi di Teras", "Senja Kala", Some("Rumah Kayu"), 201),
        song("aaaaaaaaaa2", "Jalan Pulang", "Senja Kala", Some("Rumah Kayu"), 243),
        song(
            "aaaaaaaaaa3",
            "Catatan Panjang Tentang Hujan yang Turun Sepanjang Sore di Kota Kecil Tepi Laut Itu",
            "Orkes Lampu Jalan, Biduan Stasiun, Paduan Suara Kampung Seberang",
            Some("Rekaman Langsung dari Gedung Kesenian, Malam Kedua"),
            4521,
        ),
        song("aaaaaaaaaa4", "Sebentar", "Rana", None, 61),
        song("aaaaaaaaaa5", "Lampu Kota", "Rana", Some("Malam Panjang"), 188),
        song("aaaaaaaaaa6", "Titik Temu", "Dua Arah", Some("Persimpangan"), 214),
        song("aaaaaaaaaa7", "Laut Tenang", "Dua Arah", Some("Persimpangan"), 305),
        song("aaaaaaaaaa8", "Surat Kecil", "Mira Santika", Some("Surat-Surat"), 176),
        song("aaaaaaaaaa9", "Menunggu Kereta", "Mira Santika", Some("Surat-Surat"), 229),
        song("aaaaaaaaa10", "Halaman Belakang", "Kebun Bunyi", Some("Musim Kemarau"), 251),
        song("aaaaaaaaa11", "Hari Ketujuh", "Kebun Bunyi", Some("Musim Kemarau"), 199),
    ]
}

fn album(id: &str, title: &str, artist: &str, year: u32) -> Link {
    Link {
        target: Target::Album(format!("MPREb_{id}")),
        title: title.to_owned(),
        subtitle: format!("Album \u{2022} {artist} \u{2022} {year}"),
        thumbnail: None,
    }
}

fn artist(id: &str, name: &str, listeners: &str) -> Link {
    Link {
        target: Target::Artist(format!("UC{id}")),
        title: name.to_owned(),
        subtitle: format!("{listeners} pendengar bulanan"),
        thumbnail: None,
    }
}

fn playlist(id: &str, title: &str, count: u32) -> Link {
    Link {
        target: Target::Playlist(format!("VLPL{id}")),
        title: title.to_owned(),
        subtitle: format!("Playlist \u{2022} {count} lagu"),
        thumbnail: None,
    }
}

fn albums() -> Vec<Link> {
    vec![
        album("a1", "Rumah Kayu", "Senja Kala", 2021),
        album("a2", "Malam Panjang", "Rana", 2023),
        album("a3", "Persimpangan", "Dua Arah", 2019),
        album("a4", "Surat-Surat", "Mira Santika", 2022),
        album("a5", "Musim Kemarau", "Kebun Bunyi", 2020),
        album("a6", "Rekaman Langsung dari Gedung Kesenian, Malam Kedua", "Orkes Lampu Jalan", 2018),
        album("a7", "Jendela Timur", "Senja Kala", 2024),
        album("a8", "Dermaga", "Dua Arah", 2022),
        album("a9", "Pasar Pagi", "Kebun Bunyi", 2017),
        album("a10", "Atap Seng", "Rana", 2021),
    ]
}

fn artists() -> Vec<Link> {
    vec![
        artist("p1", "Senja Kala", "1,2 jt"),
        artist("p2", "Rana", "860 rb"),
        artist("p3", "Dua Arah", "412 rb"),
        artist("p4", "Mira Santika", "2,4 jt"),
        artist("p5", "Kebun Bunyi", "97 rb"),
        artist("p6", "Orkes Lampu Jalan", "31 rb"),
    ]
}

fn playlists() -> Vec<Link> {
    vec![
        playlist("l1", "Sore di Teras", 40),
        playlist("l2", "Teman Kerja", 62),
        playlist("l3", "Jalan Jauh", 55),
        playlist("l4", "Hujan Bulan Desember", 28),
    ]
}

fn shelves() -> Vec<Shelf> {
    let links = |links: Vec<Link>| links.into_iter().map(Card::Link).collect();
    vec![
        Shelf { title: "Pilihan cepat".to_owned(), cards: songs().into_iter().map(Card::Song).collect() },
        Shelf { title: "Album baru".to_owned(), cards: links(albums()) },
        Shelf { title: "Penyanyi".to_owned(), cards: links(artists()) },
        Shelf { title: "Playlist pilihan".to_owned(), cards: links(playlists()) },
    ]
}

/// Isi tab Terkait, dengan susunan yang sama seperti dari YouTube Music:
/// lagunya tanpa durasi.
fn related() -> Vec<Shelf> {
    let all = songs();
    let bare = |place: &usize| Card::Song(Song { duration_secs: None, ..all[*place].clone() });
    let picked = |places: &[usize]| places.iter().map(bare).collect();
    let links = |links: Vec<Link>| links.into_iter().map(Card::Link).collect();
    let shelf = |title: &str, cards| Shelf { title: title.to_owned(), cards };
    vec![
        shelf("Kamu mungkin juga suka", picked(&[5, 6, 1, 0, 8, 7, 9, 10])),
        shelf("Penampilan lainnya", picked(&[3, 2])),
        shelf("Artis serupa", links(artists())),
        shelf("Rana", links(vec![albums()[1].clone(), albums()[9].clone()])),
        shelf("Playlist yang direkomendasikan", links(playlists())),
    ]
}

fn album_page() -> Page {
    let mut tracks: Vec<Song> = songs().into_iter().take(8).collect();
    for track in &mut tracks {
        track.album = Some(named("Rumah Kayu"));
    }
    Page {
        target: Target::Album("MPREb_a1".to_owned()),
        title: "Rumah Kayu".to_owned(),
        subtitle: "Album \u{2022} Senja Kala \u{2022} 2021 \u{2022} 8 lagu, 31 menit".to_owned(),
        thumbnail: None,
        songs: tracks,
        shelves: Vec::new(),
    }
}

fn artist_page() -> Page {
    Page {
        target: Target::Artist("UCp1".to_owned()),
        title: "Senja Kala".to_owned(),
        subtitle: "1,2 jt pendengar bulanan".to_owned(),
        thumbnail: None,
        songs: songs().into_iter().take(5).collect(),
        shelves: vec![
            Shelf { title: "Album".to_owned(), cards: albums().into_iter().take(4).map(Card::Link).collect() },
            Shelf { title: "Singel".to_owned(), cards: albums().into_iter().skip(6).map(Card::Link).collect() },
        ],
    }
}

fn found(id: u64) -> SearchResults {
    SearchResults {
        id,
        query: "senja".to_owned(),
        songs: Load::Ready(songs()),
        albums: Load::Ready(albums()),
        artists: Load::Ready(artists()),
        playlists: Load::Ready(playlists()),
    }
}

fn on_search(search: SearchResults) -> Setup {
    Setup { route: Route::Search, search: Some(search), ..Setup::default() }
}

fn on_page(page: Load<Page>, target: Target) -> Setup {
    Setup { route: Route::Page(target), page: Some(page), can_go_back: true, ..Setup::default() }
}

/// Pemutar yang sedang menjalankan lagu ke-`index` dari [`songs`].
fn playing(index: usize) -> Snapshot {
    let queue = songs();
    Snapshot {
        status: Status::Playing,
        song: Some(queue[index].clone()),
        index,
        queue_len: queue.len(),
        position: Duration::from_secs(42),
        duration: Some(Duration::from_millis(196_560)),
        downloaded: 0.8,
        volume: 0.7,
        trouble: None,
        queue: Arc::new(queue),
        ..Snapshot::default()
    }
}

fn with_player(player: Snapshot) -> Setup {
    Setup { home: Load::Ready(shelves()), queue: songs(), player, ..Setup::default() }
}

fn play(songs: &[Song], index: usize) -> Action {
    Action::Play { songs: songs.to_vec(), index }
}

fn open(link: &Link) -> Action {
    Action::Go(Route::Page(link.target.clone()))
}

fn play_page(link: &Link) -> Action {
    Action::PlayTarget(link.target.clone())
}

#[test]
fn home_shows_banner_and_shelves() {
    let mut harness = harness_sized(Setup { home: Load::Ready(shelves()), ..Setup::default() }, TALL);
    harness.run();
    harness.get_by_label("BFTX Musik");
    for title in ["Pilihan cepat", "Album baru", "Penyanyi", "Playlist pilihan"] {
        assert!(harness.query_all_by_label(title).count() >= 1, "rak {title}");
    }
    assert!(harness.query_by_label("Putar").is_none(), "bilah pemutar belum ada sebelum ada lagu");
    assert!(harness.get_by_role(Role::TextInput).is_focused(), "kolom cari langsung siap diketik");

    // Kartu album, penyanyi, dan playlist membuka halamannya.
    press(&mut harness, "Malam Panjang, Album \u{2022} Rana \u{2022} 2023");
    press(&mut harness, "Mira Santika, 2,4 jt pendengar bulanan");
    press(&mut harness, "Teman Kerja, Playlist \u{2022} 62 lagu");
    assert_eq!(taken(&mut harness), [open(&albums()[1]), open(&artists()[3]), open(&playlists()[1])]);

    // Baris lagu memutar lagunya, dengan semua lagu di rak itu sebagai antrean.
    press(&mut harness, "Sebentar, Rana");
    assert_eq!(taken(&mut harness), [play(&songs(), 3)]);

    // Spanduk mulai dari kartu pertama rak pertama: sebuah lagu.
    press(&mut harness, "Putar Pagi di Teras");
    assert_eq!(taken(&mut harness), [play(&songs(), 0)]);
    // Titiknya memilih kartu lain: album pertama rak kedua.
    press(&mut harness, "Tampilkan Rumah Kayu");
    press(&mut harness, "Putar Rumah Kayu");
    press(&mut harness, "Lihat Rumah Kayu");
    assert_eq!(taken(&mut harness), [play_page(&albums()[0]), open(&albums()[0])]);
}

#[test]
fn banner_turns_by_itself_unless_pointed_at() {
    let mut harness = harness(Setup { home: Load::Ready(shelves()), ..Setup::default() });
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Putar Pagi di Teras");
    // Tiap langkah alat uji memajukan waktu seperempat detik.
    harness.remove_cursor();
    harness.run_steps(40);
    assert!(harness.query_by_role_and_label(Role::Button, "Putar Pagi di Teras").is_none(), "kartu berganti");
    harness.get_by_role_and_label(Role::Button, "Putar Rumah Kayu");

    // Selama ditunjuk, spanduk tidak berganti.
    harness.hover_at(pos2(600.0, 200.0));
    harness.run_steps(60);
    harness.get_by_role_and_label(Role::Button, "Putar Rumah Kayu");
}

#[test]
fn cards_play_from_their_button() {
    let mut harness = harness_sized(Setup { home: Load::Ready(shelves()), ..Setup::default() }, TALL);
    harness.run();
    // Tombol putar muncul saat kartunya ditunjuk.
    assert!(harness.query_by_role_and_label(Role::Button, "Putar Malam Panjang").is_none());
    hover(&mut harness, "Malam Panjang, Album \u{2022} Rana \u{2022} 2023");
    press(&mut harness, "Putar Malam Panjang");
    hover(&mut harness, "Teman Kerja, Playlist \u{2022} 62 lagu");
    press(&mut harness, "Putar Teman Kerja");
    hover(&mut harness, "Mira Santika, 2,4 jt pendengar bulanan");
    press(&mut harness, "Putar Mira Santika");
    assert_eq!(taken(&mut harness), [play_page(&albums()[1]), play_page(&playlists()[1]), play_page(&artists()[3])]);
}

#[test]
fn songs_load_as_soon_as_they_are_pressed() {
    let all = songs();
    let mut harness = harness_sized(on_search(found(4)), TALL);
    harness.run();
    let pressed = |harness: &mut Harness, label: &str| {
        let pos = harness.get_by_role_and_label(Role::Button, label).rect().left_center() + vec2(80.0, 0.0);
        harness.hover_at(pos);
        harness.run();
        assert!(harness.state().actions.is_empty(), "baru ditunjuk");
        harness.drag_at(pos);
        harness.step();
        let actions = std::mem::take(&mut harness.state_mut().actions);
        harness.drop_at(pos);
        harness.run();
        (actions, std::mem::take(&mut harness.state_mut().actions))
    };
    // Lagunya mulai dimuat saat tombolnya turun, dan diputar saat dilepas.
    let (down, up) = pressed(&mut harness, "Sebentar, Rana");
    assert_eq!(down, [Action::Prepare(all[3].clone())]);
    assert!(matches!(&up[..], [Action::Play { index: 3, .. }]), "{up:?}");
    // Halaman yang ditekan tidak memuat lagu apa pun.
    let (down, up) = pressed(&mut harness, "Malam Panjang, Album \u{2022} Rana \u{2022} 2023");
    assert_eq!(down, []);
    assert_eq!(up, [open(&albums()[1])]);
}

#[test]
fn song_cards_queue_only_the_songs_of_their_shelf() {
    let all = songs();
    let cards = vec![
        Card::Song(all[0].clone()),
        Card::Link(albums()[0].clone()),
        Card::Song(all[1].clone()),
        Card::Song(all[3].clone()),
    ];
    let home = Load::Ready(vec![Shelf { title: "Campuran".to_owned(), cards }]);
    let mut harness = harness_sized(Setup { home, ..Setup::default() }, TALL);
    harness.run();
    press(&mut harness, "Sebentar, Rana");
    let queue = [all[0].clone(), all[1].clone(), all[3].clone()];
    assert_eq!(taken(&mut harness), [play(&queue, 2)]);
}

#[test]
fn home_states_are_explained() {
    let mut loading = harness(Setup { home: Load::Loading, ..Setup::default() });
    loading.step();
    loading.get_by_label("Memuat beranda");

    let offline = Load::Failed { offline: true, detail: "jaringan gagal: tidak ada sambungan".to_owned() };
    let mut offline = harness(Setup { home: offline, ..Setup::default() });
    offline.run();
    offline.get_by_label(OFFLINE);
    offline.get_by_label("jaringan gagal: tidak ada sambungan");
    press(&mut offline, "Coba lagi");
    assert_eq!(taken(&mut offline), [Action::Retry]);

    let broken = Load::Failed { offline: false, detail: "server menjawab 500 untuk beranda".to_owned() };
    let mut broken = harness(Setup { home: broken, ..Setup::default() });
    broken.run();
    broken.get_by_label("Beranda tidak bisa dimuat.");
    broken.get_by_label("server menjawab 500 untuk beranda");

    let mut empty = harness(Setup::default());
    empty.run();
    empty.get_by_label("YouTube tidak mengirim isi beranda.");
    press(&mut empty, "Coba lagi");
    assert_eq!(taken(&mut empty), [Action::Retry]);
}

#[test]
fn sidebar_and_history_buttons_navigate() {
    let mut harness = harness(Setup { home: Load::Ready(shelves()), ..Setup::default() });
    harness.run();
    // Tanpa riwayat, kembali dan maju tidak melakukan apa-apa.
    press(&mut harness, "Kembali");
    press(&mut harness, "Maju");
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    harness.run();
    assert_eq!(taken(&mut harness), []);

    press(&mut harness, "Sedang diputar");
    press(&mut harness, "Koleksi");
    press(&mut harness, "Beranda");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Playing), Action::Go(Route::Library), Action::Go(Route::Home)]);

    // Membuka Cari menyiapkan kolom carinya untuk diketik.
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.get_by_role(Role::TextInput).is_focused());
    press(&mut harness, "Cari");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Search)]);
    assert!(harness.get_by_role(Role::TextInput).is_focused());

    harness.state_mut().setup.can_go_back = true;
    harness.state_mut().setup.can_go_forward = true;
    harness.run();
    press(&mut harness, "Kembali");
    press(&mut harness, "Maju");
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    harness.run();
    // Tombol kembali dan maju di sisi tetikus.
    for button in [PointerButton::Extra1, PointerButton::Extra2] {
        let pos = pos2(700.0, 500.0);
        harness.event(Event::PointerButton { pos, button, pressed: true, modifiers: Modifiers::NONE });
        harness.event(Event::PointerButton { pos, button, pressed: false, modifiers: Modifiers::NONE });
        harness.run();
    }
    use Action::{Back, Forward};
    assert_eq!(taken(&mut harness), [Back, Forward, Back, Forward, Back, Forward]);
}

#[test]
fn recent_pages_are_listed_in_the_sidebar() {
    let mut harness = harness(Setup::default());
    harness.run();
    assert!(harness.query_by_label("Baru dibuka").is_none(), "belum ada yang dibuka");

    let recent = vec![albums()[0].clone(), artists()[3].clone(), playlists()[2].clone()];
    let setup = Setup { recent, home: Load::Ready(shelves()), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    harness.get_by_label("Baru dibuka");
    press(&mut harness, "Rumah Kayu, Album");
    press(&mut harness, "Mira Santika, Penyanyi");
    press(&mut harness, "Jalan Jauh, Playlist");
    assert_eq!(taken(&mut harness), [open(&albums()[0]), open(&artists()[3]), open(&playlists()[2])]);
}

fn closed_menu() -> Settings {
    Settings { side_open: false, ..Settings::default() }
}

#[test]
fn side_menu_closes_to_its_icons() {
    let recent = vec![albums()[0].clone()];
    let mut harness = harness_sized(Setup { recent, ..with_player(playing(1)) }, TALL);
    harness.run();
    let icons = ["Beranda", "Cari", "Jelajahi", "Koleksi", "Sedang diputar", "Pengaturan"];
    let place = |harness: &Harness, label: &str| harness.get_by_role_and_label(Role::Button, label).rect();
    let search = |harness: &Harness| harness.get_by_role(Role::TextInput).rect();
    let (field, wide) = (search(&harness), place(&harness, "Koleksi"));
    press(&mut harness, "Tutup menu samping");
    assert_eq!(taken(&mut harness), [Action::Set(Setting::SideOpen(false))]);

    // Yang tersisa hanya ikonnya, di tempat yang sama.
    harness.state_mut().setup.settings.side_open = false;
    harness.run();
    let narrow = place(&harness, "Koleksi");
    assert!(narrow.width() < 60.0 && wide.width() > 200.0, "{narrow:?} {wide:?}");
    assert_eq!((narrow.left(), narrow.center().y), (wide.left(), wide.center().y));
    assert!(harness.query_by_label("Baru dibuka").is_none());
    assert!(harness.query_by_label("Sampul lagu yang sedang diputar").is_none());
    assert_eq!(search(&harness), field, "bilah atasnya tidak bergeser");
    // Tiap ikon tetap membuka halamannya, dan namanya muncul saat ditunjuk.
    press(&mut harness, "Koleksi");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Library)]);
    for icon in icons {
        assert!(harness.query_by_label(icon).is_some(), "{icon}");
    }
    harness.get_by_role_and_label(Role::Button, "Jelajahi").hover();
    harness.run_steps(8);
    let named = harness.get_all_by_label("Jelajahi").map(|node| node.rect()).collect::<Vec<_>>();
    assert!(named.iter().any(|rect| rect.left() >= narrow.right()), "namanya di kanan ikonnya: {named:?}");

    // Ctrl+B membukanya lagi.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::B);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Set(Setting::SideOpen(true))]);
    harness.state_mut().setup.settings.side_open = true;
    harness.run();
    assert_eq!(place(&harness, "Koleksi"), wide);
    harness.get_by_label("Baru dibuka");
    harness.get_by_role_and_label(Role::Button, "Tutup menu samping");
}

#[test]
fn update_is_offered_in_the_closed_side_menu() {
    let update = UpdateState::Newer("9.9.9".to_owned());
    let mut harness = harness(Setup { settings: closed_menu(), update, ..Setup::default() });
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Versi 9.9.9 tersedia").click();
    harness.step();
    let commands = &harness.output().platform_output.commands;
    assert!(commands.iter().any(|command| matches!(command, egui::OutputCommand::OpenUrl(_))), "{commands:?}");
}

#[test]
fn window_is_moved_resized_and_closed_by_the_app() {
    // Alat uji menjalankan satu bingkai per kejadian. Langkah waktunya dibuat
    // pendek, supaya dua klik masih terhitung klik dua kali.
    let setup = Setup { home: Load::Ready(shelves()), ..Setup::default() };
    let mut harness = build(builder(WINDOW).with_step_dt(0.05), setup);
    harness.run();
    press(&mut harness, "Kecilkan");
    press(&mut harness, "Besarkan");
    press(&mut harness, "Tutup");
    use WindowAction::{Close, Minimize, ToggleMaximize};
    assert_eq!(taken(&mut harness), [Action::Window(Minimize), Action::Window(ToggleMaximize), Action::Window(Close)]);

    // Menyeret bidang kosong bilah atas menggeser jendela.
    let empty = pos2(870.0, 28.0);
    harness.hover_at(empty);
    harness.drag_at(empty);
    harness.step();
    harness.hover_at(empty + vec2(40.0, 30.0));
    harness.step();
    harness.drop_at(empty + vec2(40.0, 30.0));
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Window(WindowAction::Drag)]);

    // Klik dua kali di tempat yang sama membesarkan jendela.
    for pressed in [true, false, true, false] {
        let button = PointerButton::Primary;
        harness.event(Event::PointerButton { pos: empty, button, pressed, modifiers: Modifiers::NONE });
    }
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Window(ToggleMaximize)]);

    // Tepi dan sudut jendela mengubah ukurannya.
    for (pos, direction) in [
        (pos2(2.0, 380.0), ResizeDirection::West),
        (pos2(WINDOW.x - 2.0, WINDOW.y - 2.0), ResizeDirection::SouthEast),
        (pos2(600.0, WINDOW.y - 2.0), ResizeDirection::South),
    ] {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.run();
        assert_eq!(taken(&mut harness), [Action::Window(WindowAction::Resize(direction))], "{direction:?}");
    }
}

#[test]
fn enter_asks_for_a_search() {
    let mut harness = harness(Setup { home: Load::Ready(shelves()), ..Setup::default() });
    harness.run();

    // Kolom kosong atau berisi spasi tidak mencari apa-apa.
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text("   ");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(taken(&mut harness), []);

    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text("senja kala ");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    // Teks yang diketik juga dimintai saran.
    let query = "senja kala".to_owned();
    assert_eq!(taken(&mut harness), [Action::Suggest(query.clone()), Action::Search(query)]);
}

#[test]
fn search_field_offers_past_searches_and_suggestions() {
    let mut library = Library::default();
    library.searched("rana");
    library.searched("senja kala");
    let mut harness = harness(Setup { library, home: Load::Ready(shelves()), ..Setup::default() });
    harness.run();
    // Jendela yang baru dibuka memberi fokus ke kolom cari tanpa membuka
    // daftarnya.
    assert!(harness.get_by_role(Role::TextInput).is_focused());
    assert!(harness.query_by_label("Cari rana").is_none());

    // Kolom yang kosong menawarkan pencarian terakhir, yang terbaru lebih dulu.
    harness.get_by_role(Role::TextInput).click();
    harness.run();
    let offered: Vec<_> = harness
        .get_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .filter(|label| label.starts_with("Cari "))
        .collect();
    assert_eq!(offered, ["Cari senja kala", "Cari rana"]);
    press(&mut harness, "Cari rana");
    assert_eq!(taken(&mut harness), [Action::Search("rana".to_owned())]);
    assert_eq!(harness.state().state.query, "rana");
    assert!(harness.query_by_label("Cari senja kala").is_none(), "daftarnya tertutup");

    // Mengetik meminta saran untuk teks itu.
    harness.state_mut().state.query.clear();
    harness.get_by_role(Role::TextInput).click();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text("se");
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Suggest("se".to_owned())]);
    // Pencarian terakhir yang cocok lebih dulu, lalu saran YouTube Music.
    harness.state_mut().setup.suggestions =
        Some(("se".to_owned(), vec!["senja".to_owned(), "senja kala".to_owned(), "sempurna".to_owned()]));
    harness.run();
    let offered: Vec<_> = harness
        .get_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .filter(|label| label.starts_with("Cari "))
        .collect();
    assert_eq!(offered, ["Cari senja kala", "Cari senja", "Cari sempurna"]);
    // Panah bawah memilih saran, Enter mencarinya.
    for key in [Key::ArrowDown, Key::ArrowDown, Key::Enter] {
        harness.key_press(key);
        harness.run();
    }
    assert_eq!(taken(&mut harness), [Action::Search("senja".to_owned())]);

    // Saran untuk teks lain tidak ditampilkan.
    harness.state_mut().state.query = "ra".to_owned();
    harness.get_by_role(Role::TextInput).click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Cari rana");
    assert!(harness.query_by_label("Cari sempurna").is_none());

    // Riwayatnya bisa dihapus dari kolom yang kosong.
    harness.state_mut().state.query.clear();
    harness.run();
    harness.get_by_label("Hapus riwayat cari").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::ClearSearches]);
}

#[test]
fn search_states_are_explained() {
    let mut none = harness(Setup { route: Route::Search, ..Setup::default() });
    none.run();
    none.get_by_label("Ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu tekan Enter.");

    let mut searching = harness(on_search(SearchResults::started(1, "senja".to_owned())));
    searching.step();
    searching.get_by_label("Mencari \"senja\"");

    let nothing = SearchResults {
        id: 2,
        query: "qqqq".to_owned(),
        songs: Load::Ready(Vec::new()),
        albums: Load::Ready(Vec::new()),
        artists: Load::Ready(Vec::new()),
        playlists: Load::Ready(Vec::new()),
    };
    let mut nothing = harness(on_search(nothing));
    nothing.run();
    nothing.get_by_label("Tidak ada hasil untuk \"qqqq\".");

    let failed = |offline: bool, detail: &str| SearchResults {
        id: 3,
        query: "senja".to_owned(),
        songs: Load::Failed { offline, detail: detail.to_owned() },
        albums: Load::Failed { offline, detail: detail.to_owned() },
        artists: Load::Failed { offline, detail: detail.to_owned() },
        playlists: Load::Failed { offline, detail: detail.to_owned() },
    };
    let mut offline = harness(on_search(failed(true, "jaringan gagal: tidak ada sambungan")));
    offline.run();
    offline.get_by_label(OFFLINE);
    offline.get_by_label("jaringan gagal: tidak ada sambungan");
    press(&mut offline, "Coba lagi");
    assert_eq!(taken(&mut offline), [Action::Retry]);

    let mut broken = harness(on_search(failed(false, "server menjawab 500 untuk pencarian")));
    broken.run();
    broken.get_by_label("Pencarian gagal.");
    broken.get_by_label("server menjawab 500 untuk pencarian");
}

#[test]
fn search_parts_arrive_on_their_own() {
    // Lagu sudah datang, album masih dicari, penyanyi gagal, playlist kosong.
    let partial = SearchResults {
        id: 4,
        query: "senja".to_owned(),
        songs: Load::Ready(songs().into_iter().take(3).collect()),
        albums: Load::Loading,
        artists: Load::Failed { offline: false, detail: "server menjawab 500".to_owned() },
        playlists: Load::Ready(Vec::new()),
    };
    let mut harness = harness(on_search(partial));
    harness.step();
    harness.step();
    harness.get_by_label("Lagu");
    harness.get_by_label("Pagi di Teras, Senja Kala");
    harness.get_by_label("Album");
    harness.get_by_label("Mencari album");
    harness.get_by_label("Penyanyi");
    harness.get_by_label("Penyanyi tidak bisa dimuat.");
    assert!(harness.query_by_label("Playlist").is_none(), "bagian yang kosong tidak ditampilkan");
    assert!(harness.query_by_label("Tampilkan semua lagu").is_none(), "tiga lagu langsung tampil semua");
    assert!(harness.query_by_label("Hasil teratas").is_none(), "penyanyinya belum ada");

    // Album menyusul.
    if let Some(search) = &mut harness.state_mut().setup.search {
        search.albums = Load::Ready(albums());
    }
    harness.run();
    assert!(harness.query_by_label("Mencari album").is_none());
    harness.get_by_label("Malam Panjang, Album \u{2022} Rana \u{2022} 2023");
}

#[test]
fn search_results_play_and_open() {
    let mut harness = harness_sized(on_search(found(5)), TALL);
    harness.run();
    for title in ["Hasil teratas", "Lagu", "Album", "Penyanyi", "Playlist"] {
        harness.get_by_label(title);
    }

    // Penyanyi yang namanya cocok dengan kata kunci menjadi hasil teratas.
    press(&mut harness, "Hasil teratas, Senja Kala");
    hover(&mut harness, "Hasil teratas, Senja Kala");
    press(&mut harness, "Putar Senja Kala");
    assert_eq!(taken(&mut harness), [open(&artists()[0]), play_page(&artists()[0])]);

    // Di samping hasil teratas, empat lagu pertama dulu, sisanya setelah diminta.
    harness.get_by_label("Sebentar, Rana");
    assert!(harness.query_by_label("Lampu Kota, Rana").is_none());
    press(&mut harness, "Tampilkan semua lagu");
    harness.get_by_label("Hari Ketujuh, Kebun Bunyi");
    assert!(harness.query_by_label("Tampilkan semua lagu").is_none());

    // Mengeklik baris memutar lagu itu dengan semua hasil sebagai antrean.
    press(&mut harness, "Jalan Pulang, Senja Kala");
    // Klik tepat pada teks judul dan teks panjang lagu juga sampai ke barisnya.
    harness.get_by_label("Sebentar").click();
    harness.run();
    harness.get_by_label("1:01").click();
    harness.run();
    // Lewat papan ketik.
    harness.get_by_label("Pagi di Teras, Senja Kala").focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    let all = songs();
    assert_eq!(taken(&mut harness), [play(&all, 1), play(&all, 3), play(&all, 3), play(&all, 0)]);

    // Kolom lagu di samping hasil teratas sempit, jadi nama album ikut di
    // baris kedua. Yang satu lagi judul kartu albumnya.
    harness.get_by_label("Rana \u{00B7} Malam Panjang");
    assert_eq!(harness.get_all_by_label("Malam Panjang").count(), 1);
    harness.get_by_label("1:15:21");

    press(&mut harness, "Persimpangan, Album \u{2022} Dua Arah \u{2022} 2019");
    press(&mut harness, "Rana, 860 rb pendengar bulanan");
    press(&mut harness, "Jalan Jauh, Playlist \u{2022} 55 lagu");
    assert_eq!(taken(&mut harness), [open(&albums()[2]), open(&artists()[1]), open(&playlists()[2])]);

    // Pencarian baru kembali ke empat lagu pertama.
    harness.state_mut().setup.search = Some(found(6));
    harness.run();
    assert!(harness.query_by_label("Lampu Kota, Rana").is_none());
}

#[test]
fn search_without_a_matching_name_has_no_top_result() {
    let search = SearchResults { query: "hujan".to_owned(), ..found(7) };
    let mut harness = harness_sized(on_search(search), TALL);
    harness.run();
    assert!(harness.query_by_label("Hasil teratas").is_none());
    // Tanpa hasil teratas, daftar lagunya selebar halaman dan lima lagu dulu.
    harness.get_by_label("Lampu Kota, Rana");
    assert!(harness.query_by_label("Titik Temu, Dua Arah").is_none());
    // Halaman lebar: nama album punya kolom sendiri.
    assert!(harness.query_by_label("Rana \u{00B7} Malam Panjang").is_none());
    assert_eq!(harness.get_all_by_label("Malam Panjang").count(), 2);
}

#[test]
fn album_page_lists_numbered_tracks() {
    let page = album_page();
    let mut harness = harness_sized(on_page(Load::Ready(page.clone()), page.target.clone()), TALL);
    harness.run();
    harness.get_by_label("Rumah Kayu");
    // Jenisnya di atas judul, sisanya di bawah judul.
    harness.get_by_label("Album");
    harness.get_by_label("Senja Kala \u{2022} 2021 \u{2022} 8 lagu, 31 menit");
    for number in ["1", "2", "8"] {
        harness.get_by_label(number);
    }
    // Nama albumnya sudah ada di kepala halaman, jadi tidak diulang di baris.
    assert_eq!(harness.query_all_by_label("Senja Kala \u{00B7} Rumah Kayu").count(), 0);

    press(&mut harness, "Putar Rumah Kayu");
    press(&mut harness, "Jalan Pulang, Senja Kala");
    press(&mut harness, "Simpan Rumah Kayu ke Koleksi");
    assert_eq!(taken(&mut harness), [play(&page.songs, 0), play(&page.songs, 1), Action::ToggleSave(link_of(&page))]);

    // Halaman yang sudah tersimpan bisa dikeluarkan lagi.
    harness.state_mut().setup.library.toggle_save(&link_of(&page));
    harness.run();
    assert!(harness.query_by_label("Simpan Rumah Kayu ke Koleksi").is_none());
    press(&mut harness, "Keluarkan Rumah Kayu dari Koleksi");
    assert_eq!(taken(&mut harness), [Action::ToggleSave(link_of(&page))]);

    // Lagu yang sedang diputar ditandai, jadi nomornya tidak ditampilkan.
    harness.state_mut().setup.player = playing(1);
    harness.run();
    assert!(harness.query_by_label("2").is_none());
    harness.get_by_label("1");
}

#[test]
fn artist_page_has_top_songs_and_shelves() {
    let page = artist_page();
    let mut harness = harness_sized(on_page(Load::Ready(page.clone()), page.target.clone()), TALL);
    harness.run();
    // Namanya tampil sebagai judul halaman dan sebagai penyanyi di baris lagunya.
    assert!(harness.get_all_by_label("Senja Kala").count() >= 2);
    harness.get_by_label("1,2 jt pendengar bulanan");
    for title in ["Lagu teratas", "Album", "Singel"] {
        harness.get_by_label(title);
    }
    press(&mut harness, "Putar Senja Kala");
    press(&mut harness, "Sebentar, Rana");
    press(&mut harness, "Jendela Timur, Album \u{2022} Senja Kala \u{2022} 2024");
    assert_eq!(taken(&mut harness), [play(&page.songs, 0), play(&page.songs, 3), open(&albums()[6])]);
}

#[test]
fn page_states_are_explained() {
    let cases = [
        (Target::Album("MPREb_a1".to_owned()), "Memuat album"),
        (Target::Playlist("VLPLl1".to_owned()), "Memuat playlist"),
        (Target::Artist("UCp1".to_owned()), "Memuat halaman penyanyi"),
    ];
    for (target, text) in cases {
        let mut loading = harness(on_page(Load::Loading, target));
        loading.step();
        loading.get_by_label(text);
    }

    let target = Target::Album("MPREb_a1".to_owned());
    let broken = Load::Failed { offline: false, detail: "jawaban server tidak terbaca".to_owned() };
    let mut broken = harness(on_page(broken, target.clone()));
    broken.run();
    broken.get_by_label("Halaman ini tidak bisa dimuat.");
    broken.get_by_label("jawaban server tidak terbaca");
    press(&mut broken, "Coba lagi");
    assert_eq!(taken(&mut broken), [Action::Retry]);

    let mut empty = album_page();
    empty.songs.clear();
    let mut empty = harness(on_page(Load::Ready(empty), target));
    empty.run();
    empty.get_by_label("Halaman ini tidak punya lagu yang bisa diputar.");
    assert!(empty.query_by_label("Putar Rumah Kayu").is_none());
}

#[test]
fn playing_page_shows_the_song_and_the_queue() {
    let mut empty = harness(Setup { route: Route::Playing, ..Setup::default() });
    empty.run();
    empty.get_by_label("Belum ada lagu yang diputar. Pilih lagu dari Beranda atau dari hasil pencarian.");

    let setup = Setup { route: Route::Playing, queue: songs(), player: playing(4), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    // Lirik tampil lebih dulu, antrean di tab sebelahnya.
    harness.get_by_label("LRCLIB dan YouTube Music belum punya lirik lagu ini.");
    press(&mut harness, "Antrean");
    // Di samping sampul besar daftarnya sempit, jadi nama album turun ke
    // baris kedua, di belakang nama penyanyi.
    harness.get_by_label("Rana \u{00B7} Malam Panjang");
    // Judul lagu yang sedang diputar tampil di daftar, di bawah sampul besar,
    // dan di bilah pemutar. Sampul di sisi kiri tidak ditampilkan di sini.
    assert_eq!(harness.get_all_by_label("Lampu Kota").count(), 3);
    assert!(harness.query_by_label("Sampul lagu yang sedang diputar").is_none());
    // Klik lagu di antrean pindah ke lagu itu tanpa mengganti antreannya.
    press(&mut harness, "Hari Ketujuh, Kebun Bunyi");
    assert_eq!(taken(&mut harness), [Action::JumpTo(10)]);
}

#[test]
fn shuffle_and_repeat_buttons_follow_the_player() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    press(&mut harness, "Acak antrean");
    press(&mut harness, "Ulang antrean");
    assert_eq!(taken(&mut harness), [Action::ToggleShuffle, Action::CycleRepeat]);

    // Nama tombol menyebut apa yang terjadi kalau ditekan.
    for (shuffle, repeat, shuffle_label, repeat_label) in [
        (true, Repeat::All, "Matikan acak", "Ulang lagu ini saja"),
        (false, Repeat::One, "Acak antrean", "Matikan ulang"),
    ] {
        let player = Snapshot { shuffle, repeat, ..playing(1) };
        let mut shown = harness_sized(with_player(player), WINDOW);
        shown.run();
        shown.get_by_role_and_label(Role::Button, shuffle_label);
        shown.get_by_role_and_label(Role::Button, repeat_label);
    }
}

#[test]
fn settings_switches_send_their_choices() {
    let settings = Settings { autoplay: true, normalize: false, close_to_tray: true, ..Settings::default() };
    let folder = PathBuf::from("C:\\Data\\BFTX Musik");
    let mut library = Library::default();
    library.played(&songs()[0]);
    library.searched("rana");
    let setup = Setup { settings, data_folder: Some(folder.clone()), library, ..Setup::default() };
    let mut harness = harness(setup);
    harness.run();
    for (section, switches) in [
        ("Pemutaran", ["Putar lagu serupa setelah antrean habis", "Samakan kekerasan suara"]),
        ("Jendela", ["Tutup ke baki sistem", "Pintasan di menu Start"]),
        ("Tampilan", ["Latar dari sampul lagu", "Sampul di sisi kiri"]),
        ("Mini player", ["Tetap di atas jendela lain", "Baris lirik di mini player"]),
    ] {
        open_settings(&mut harness, section);
        for switch in switches {
            flip(&mut harness, switch);
        }
    }
    assert_eq!(
        taken(&mut harness),
        [
            Action::SetAutoplay(false),
            Action::SetNormalize(true),
            Action::SetCloseToTray(false),
            Action::SetStartMenu(false),
            Action::Set(Setting::BlurredBackdrop(false)),
            Action::Set(Setting::SideCover(false)),
            Action::Set(Setting::MiniOnTop(false)),
            Action::Set(Setting::MiniLyrics(false)),
        ]
    );

    open_settings(&mut harness, "Data");
    for text in [
        format!("Koleksi dan pengaturan tersimpan di {}.", folder.display()),
        "1 lagu terakhir, tampil di Koleksi.".to_owned(),
        "1 kata kunci terakhir, tampil di bawah kolom cari.".to_owned(),
    ] {
        harness.get_by_label_contains(&text);
    }
    press(&mut harness, "Buka folder data");
    press(&mut harness, "Hapus riwayat putar");
    press(&mut harness, "Hapus riwayat pencarian");
    assert_eq!(taken(&mut harness), [Action::OpenDataFolder, Action::ClearHistory, Action::ClearSearches]);

    // Tanpa folder data tidak ada yang bisa dibuka.
    let mut harness = harness_sized(Setup::default(), WINDOW);
    harness.run();
    open_settings(&mut harness, "Data");
    harness.get_by_label("Koleksi dan pengaturan tidak disimpan di komputer ini.");
    assert!(harness.query_by_label("Buka folder data").is_none());
    // Riwayat yang kosong tidak punya tombol hapus.
    harness.get_by_label_contains("Belum ada lagu di riwayat putar.");
    harness.get_by_label_contains("Belum ada kata kunci yang diingat.");
    assert!(harness.query_by_label("Hapus riwayat putar").is_none());
}

/// Dialog Pengaturan sedang terbuka.
fn settings_open(harness: &Harness) -> bool {
    harness.query_by_role_and_label(Role::Dialog, "Pengaturan").is_some()
}

#[test]
fn settings_open_over_the_page_and_close_again() {
    let setup = Setup { route: Route::Library, can_go_back: true, ..Setup::default() };
    let mut harness = harness(setup);
    harness.run();
    assert!(!settings_open(&harness));

    // Tombol di sisi kiri membukanya tanpa berpindah halaman, dan Esc
    // menutupnya. Bagian yang terakhir dilihat diingat.
    open_settings(&mut harness, "Pintasan");
    harness.get_by_label("Putar atau jeda: Spasi");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!settings_open(&harness));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run();
    assert!(settings_open(&harness), "Ctrl+Koma membuka Pengaturan");
    harness.get_by_label("Putar atau jeda: Spasi");

    // Halaman di belakangnya tidak ikut berpindah.
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    harness.run();
    press(&mut harness, "Tutup pengaturan");
    assert!(!settings_open(&harness));

    // Klik di luar dialog juga menutupnya, tanpa menekan yang ada di sana.
    press(&mut harness, "Pengaturan");
    let outside = harness.get_by_role_and_label(Role::Button, "Beranda").rect().center();
    harness.hover_at(outside);
    harness.drag_at(outside);
    harness.drop_at(outside);
    harness.run();
    assert!(!settings_open(&harness));
    assert!(taken(&mut harness).is_empty());
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Back], "sesudah tertutup, pintasannya berlaku lagi");
}

#[test]
fn settings_are_found_by_searching() {
    let mut harness = harness(Setup::default());
    harness.run();
    open_settings(&mut harness, "Tentang");
    // Garis miring membuka kolom cari dan tidak ikut terketik.
    harness.event(Event::Text("/".to_owned()));
    harness.run();
    harness.event(Event::Text("romaji".to_owned()));
    harness.run();
    assert!(harness.query_by_role_and_label(Role::Tab, "Tema").is_none(), "daftar bagiannya diganti hasil pencarian");
    press(&mut harness, "Bacaan Latin, Lirik");
    harness.get_by_role_and_label(Role::Switch, "Bacaan Latin");

    // Esc mengosongkan kolom cari dulu, lalu menutup dialognya.
    harness.key_press(Key::Escape);
    harness.run();
    assert!(settings_open(&harness));
    harness.get_by_role_and_label(Role::Tab, "Lirik");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!settings_open(&harness));

    // Enter membuka hasil pertama.
    press(&mut harness, "Pengaturan");
    harness.event(Event::Text("/".to_owned()));
    harness.run();
    harness.event(Event::Text("aksen".to_owned()));
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    harness.get_by_role_and_label(Role::RadioButton, "Aksen Bawaan tema");
    harness.key_press(Key::Escape);
    harness.run();

    harness.event(Event::Text("/".to_owned()));
    harness.run();
    harness.event(Event::Text("kulkas".to_owned()));
    harness.run();
    harness.get_by_label("Tidak ada pengaturan yang cocok dengan \"kulkas\".");
}

#[test]
fn themes_and_accents_are_picked_from_cards() {
    let settings = Settings { theme: "laut".to_owned(), accent: Some("hijau".to_owned()), ..Settings::default() };
    let mut harness = harness(Setup { settings, player: playing(1), ..Setup::default() });
    harness.run();
    open_settings(&mut harness, "Tema");
    for theme in THEMES {
        let on = is_on(&harness, Role::RadioButton, &format!("Tema {}", theme.name));
        assert_eq!(on, theme.id == "laut", "{}", theme.name);
    }
    assert!(is_on(&harness, Role::RadioButton, "Aksen Hijau"));
    assert!(!is_on(&harness, Role::RadioButton, "Aksen Bawaan tema"));
    assert_eq!(theme::current(), palette::resolve("laut", Some("hijau"), None));
    // Kartunya bisa di luar layar, jadi daftarnya digulung dulu.
    let pick = |harness: &mut Harness, label: &str| {
        harness.get_by_role_and_label(Role::RadioButton, label).scroll_to_me();
        harness.run();
        harness.get_by_role_and_label(Role::RadioButton, label).click();
        harness.run();
    };
    pick(&mut harness, "Tema Hutan");
    assert_eq!(taken(&mut harness), [Action::Set(Setting::Theme("hutan"))]);

    // Warnanya langsung dipakai begitu pengaturannya berganti.
    harness.state_mut().setup.settings.theme = "terang".to_owned();
    harness.run();
    assert_eq!(theme::current(), palette::resolve("terang", Some("hijau"), None));
    assert!(is_on(&harness, Role::RadioButton, "Tema Terang"));

    for (label, id) in [("Aksen Biru", Some("biru")), ("Aksen Bawaan tema", None)] {
        pick(&mut harness, label);
        assert_eq!(taken(&mut harness), [Action::Set(Setting::Accent(id))]);
    }
}

#[test]
fn equalizer_has_presets_and_ten_bands() {
    let mut harness = harness(Setup::default());
    harness.run();
    open_settings(&mut harness, "Equalizer");
    assert!(!is_on(&harness, Role::Switch, "Equalizer"));
    flip(&mut harness, "Equalizer");
    let (name, gains) = PRESETS[1];
    flip(&mut harness, name);
    assert_eq!(taken(&mut harness), [Action::Set(Setting::Equalizer(true)), Action::Set(Setting::Gains(gains))]);

    harness.state_mut().setup.settings.equalizer = true;
    harness.state_mut().setup.settings.gains = gains;
    harness.run();
    assert!(is_on(&harness, Role::Switch, name), "setelan yang sedang dipakai menyala");
    // Sepuluh pita. Tombol panah menggeser pita yang dipilih.
    let bands = ["31 Hz", "62 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz"];
    for band in bands {
        harness.get_by_role_and_label(Role::Slider, band);
    }
    harness.get_by_role_and_label(Role::Slider, "1 kHz").focus();
    harness.run();
    harness.key_press(Key::ArrowUp);
    harness.run();
    let actions = taken(&mut harness);
    let [Action::Set(Setting::Gains(moved))] = actions.as_slice() else { panic!("satu geseran: {actions:?}") };
    for (band, (now, before)) in moved.iter().zip(gains).enumerate() {
        if band == 5 {
            assert!(*now > before, "1 kHz naik dari {before} ke {now}");
        } else {
            assert_eq!(*now, before, "pita {band} tetap");
        }
    }

    // Klik dua kali mengembalikan satu pita ke nol, klik di atas menaikkannya.
    harness.state_mut().setup.settings.gains = [6.0; 10];
    harness.run();
    let fader = harness.get_by_role_and_label(Role::Slider, "31 Hz").rect();
    harness.hover_at(fader.center_top() + vec2(0.0, 8.0));
    harness.drag_at(fader.center_top() + vec2(0.0, 8.0));
    harness.run();
    harness.drop_at(fader.center_top() + vec2(0.0, 8.0));
    harness.run();
    let actions = taken(&mut harness);
    let Some(Action::Set(Setting::Gains(moved))) = actions.first() else { panic!("pitanya bergeser: {actions:?}") };
    assert!(moved[0] > 9.0, "klik di atas menaikkan penguatan: {}", moved[0]);
    assert_eq!(moved[1..], [6.0; 9]);
    assert_ne!(*moved, FLAT);
}

#[test]
fn translation_language_and_lyrics_size_are_chosen_in_settings() {
    let mut harness = harness(Setup::default());
    harness.run();
    open_settings(&mut harness, "Lirik");
    flip(&mut harness, "Terjemahkan lirik");
    flip(&mut harness, "Bacaan Latin");
    press(&mut harness, "Bahasa terjemahan: Indonesia");
    choose(&mut harness, "Inggris");
    assert_eq!(
        taken(&mut harness),
        [
            Action::Set(Setting::Translate(true)),
            Action::Set(Setting::Latin(true)),
            Action::Set(Setting::TranslateTo("en")),
        ]
    );
    assert!(settings_open(&harness), "memilih di menu tidak menutup dialognya");
    assert!(is_on(&harness, Role::RadioButton, "Ukuran tulisan lirik: Sedang"));
    harness.get_by_role_and_label(Role::RadioButton, "Ukuran tulisan lirik: Besar").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Set(Setting::LyricsSize(LyricsSize::Large))]);
}

#[test]
fn new_versions_are_announced() {
    let mut harness = harness(Setup::default());
    harness.run();
    open_settings(&mut harness, "Tentang");
    press(&mut harness, "Cek versi baru");
    flip(&mut harness, "Beri tahu kalau ada versi baru");
    assert_eq!(taken(&mut harness), [Action::CheckUpdate, Action::Set(Setting::CheckUpdates(false))]);
    harness.get_by_role_and_label(Role::Button, "Buka halaman BFTX Musik di GitHub");
    harness.get_by_role_and_label(Role::Button, "Buka situs BFTX Musik");

    for (update, text) in [
        (UpdateState::Checking, "Mencari versi baru di GitHub."),
        (UpdateState::Latest, "Ini versi terbaru."),
        (UpdateState::Failed, "Versi baru tidak bisa dicek. Periksa sambungan internet."),
        (UpdateState::Newer("9.9.9".to_owned()), "Versi 9.9.9 sudah bisa diunduh."),
    ] {
        harness.state_mut().setup.update = update;
        harness.run();
        harness.get_by_label_contains(text);
    }
    harness.get_by_role_and_label(Role::Button, "Buka halaman unduhan");
    harness.key_press(Key::Escape);
    harness.run();
    // Pemberitahuannya ada di sisi kiri, dan membuka halaman unduhan.
    harness.get_by_role_and_label(Role::Button, "Versi 9.9.9 tersedia").click();
    harness.step();
    let opened =
        harness.output().platform_output.commands.iter().any(
            |command| matches!(command, egui::OutputCommand::OpenUrl(open) if open.url == "https://musik.bftx.site"),
        );
    assert!(opened, "halaman unduhan dibuka: {:?}", harness.output().platform_output.commands);
}

#[test]
fn player_buttons_send_their_commands() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    press(&mut harness, "Jeda");
    press(&mut harness, "Lagu berikutnya");
    press(&mut harness, "Lagu sebelumnya");
    press(&mut harness, "Buka Sedang diputar");
    press(&mut harness, "Sampul lagu yang sedang diputar");
    let opened = Action::Go(Route::Playing);
    assert_eq!(taken(&mut harness), [Action::TogglePause, Action::Next, Action::Previous, opened.clone(), opened]);
    // Waktu berjalan dan panjang lagu.
    harness.get_by_label("0:42");
    harness.get_by_label("3:17");

    // Dijeda atau diam: tombolnya menjadi Putar.
    for status in [Status::Paused, Status::Idle] {
        harness.state_mut().setup.player.status = status;
        harness.run();
        press(&mut harness, "Putar");
        assert_eq!(taken(&mut harness), [Action::TogglePause]);
    }

    // Lagu terakhir tidak punya lagu berikutnya.
    harness.state_mut().setup.player = playing(songs().len() - 1);
    harness.run();
    press(&mut harness, "Lagu berikutnya");
    assert_eq!(taken(&mut harness), []);

    // Lagu pertama yang sedang berjalan tetap bisa diulang dari awal.
    harness.state_mut().setup.player = playing(0);
    harness.run();
    press(&mut harness, "Lagu sebelumnya");
    assert_eq!(taken(&mut harness), [Action::Previous]);
}

#[test]
fn space_pauses_unless_a_field_is_in_use() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    // Kolom cari sedang dipakai: spasi masuk ke kolom itu.
    harness.key_press(Key::Space);
    harness.run();
    assert_eq!(taken(&mut harness), []);

    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press(Key::Space);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::TogglePause]);

    // Lagu yang masih dimuat belum bisa dijeda.
    harness.state_mut().setup.player.status = Status::Loading;
    harness.step();
    harness.key_press(Key::Space);
    harness.step();
    harness.step();
    assert_eq!(taken(&mut harness), []);
}

#[test]
fn loading_song_cannot_be_paused_or_sought() {
    let mut player = playing(0);
    player.status = Status::Loading;
    player.position = Duration::ZERO;
    player.duration = Some(Duration::from_secs(197));
    player.downloaded = 0.0;
    let mut harness = harness(with_player(player));
    harness.step();
    harness.get_by_role_and_label(Role::Button, "Memuat lagu").click();
    harness.step();
    harness.get_by_label("Posisi lagu").click();
    harness.step();
    harness.step();
    assert_eq!(taken(&mut harness), []);
}

#[test]
fn position_bar_seeks() {
    let mut harness = harness(with_player(playing(0)));
    harness.run();
    let total = Duration::from_millis(196_560);

    // Klik di tengah batang melompat ke tengah lagu.
    harness.get_by_label("Posisi lagu").click();
    harness.step();
    let actions = taken(&mut harness);
    let [Action::Seek(target)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!(target.abs_diff(total / 2) < Duration::from_secs(1), "lompat ke {target:?}");
    // Waktu yang ditampilkan langsung mengikuti, sebelum pemutar melapor.
    harness.get_by_label("1:38");

    // Panah kanan dan kiri melangkah lima detik dari posisi yang dilaporkan.
    harness.state_mut().setup.player.position = Duration::from_secs(100);
    harness.run();
    harness.get_by_label("Posisi lagu").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    let actions = taken(&mut harness);
    let [Action::Seek(target)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!(target.abs_diff(Duration::from_secs(105)) < Duration::from_millis(50), "lompat ke {target:?}");

    harness.state_mut().setup.player.position = Duration::from_secs(2);
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Seek(Duration::ZERO)]);
    assert!(harness.get_by_label("Posisi lagu").is_focused(), "panah tidak memindahkan fokus");
}

#[test]
fn volume_bar_sets_volume() {
    let mut harness = harness(with_player(playing(0)));
    harness.run();
    harness.get_by_label("Volume").click();
    harness.run();
    let actions = taken(&mut harness);
    let [Action::SetVolume(volume)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!((volume - 0.5).abs() < 0.02, "volume {volume}");

    harness.get_by_label("Volume").focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    let actions = taken(&mut harness);
    let [Action::SetVolume(volume)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!((volume - 0.65).abs() < 0.001, "volume {volume}");
}

#[test]
fn trouble_replaces_the_artist_line() {
    let cases = [
        (TroubleKind::Load, "Lagu ini tidak bisa diputar."),
        (TroubleKind::Cut, "Lagu berhenti sebelum selesai."),
        (TroubleKind::Device, "Perangkat suara tidak bisa dibuka."),
    ];
    for (kind, headline) in cases {
        let mut player = playing(3);
        player.status = Status::Idle;
        player.trouble = Some(Trouble { kind, detail: "server menjawab 403 untuk berkas audio".to_owned() });
        let mut harness = harness(Setup { home: Load::Ready(Vec::new()), player, ..Setup::default() });
        harness.run();
        harness.get_by_label(headline);
        harness.get_by_label("Sebentar");
        harness.get_by_role_and_label(Role::Button, "Putar");
    }
}

#[test]
fn shelf_arrows_slide_the_cards() {
    let home = Load::Ready(vec![Shelf {
        title: "Album baru".to_owned(),
        cards: albums().into_iter().map(Card::Link).collect(),
    }]);
    let mut harness = harness_sized(Setup { home, ..Setup::default() }, SMALLEST);
    harness.run();
    let first = "Rumah Kayu, Album \u{2022} Senja Kala \u{2022} 2021";
    let left_of = |harness: &Harness| harness.get_by_label(first).rect().left();
    let start = left_of(&harness);

    // Di awal deretan, tombol kiri tidak menggeser apa-apa.
    press(&mut harness, "Geser Album baru ke kiri");
    assert_eq!(left_of(&harness), start);

    press(&mut harness, "Geser Album baru ke kanan");
    let moved = start - left_of(&harness);
    assert!(moved > 300.0, "deretan bergeser {moved} titik");
    // Geserannya sebanyak kartu utuh.
    let stride =
        harness.get_by_label("Malam Panjang, Album \u{2022} Rana \u{2022} 2023").rect().left() - left_of(&harness);
    assert!((moved / stride - (moved / stride).round()).abs() < 0.01, "geser {moved}, lebar kartu {stride}");

    press(&mut harness, "Geser Album baru ke kiri");
    assert_eq!(left_of(&harness), start);

    // Rak yang isinya muat semua tidak punya tombol geser.
    let few = Load::Ready(vec![Shelf {
        title: "Playlist pilihan".to_owned(),
        cards: playlists().into_iter().take(2).map(Card::Link).collect(),
    }]);
    let mut few = harness_sized(Setup { home: few, ..Setup::default() }, SMALLEST);
    few.run();
    assert!(few.query_by_label("Geser Playlist pilihan ke kanan").is_none());
}

#[test]
fn smallest_window_keeps_every_control() {
    let mut harness = harness_sized(with_player(playing(2)), SMALLEST);
    harness.run();
    let window = Rect::from_min_size(Pos2::ZERO, SMALLEST);
    let buttons = [
        "Kembali",
        "Maju",
        "Masuk ke akun Google",
        "Kecilkan",
        "Besarkan",
        "Tutup",
        "Beranda",
        "Cari",
        "Koleksi",
        "Sedang diputar",
        "Sukai lagu yang sedang diputar",
        "Lagu sebelumnya",
        "Jeda",
        "Lagu berikutnya",
        "Buka Sedang diputar",
    ];
    let mut rects: Vec<(&str, Rect)> =
        buttons.iter().map(|label| (*label, harness.get_by_role_and_label(Role::Button, label).rect())).collect();
    for label in ["Posisi lagu", "Volume", "0:42", "3:17"] {
        rects.push((label, harness.get_by_label(label).rect()));
    }
    rects.push(("kolom cari", harness.get_by_role(Role::TextInput).rect()));
    for (label, rect) in rects {
        assert!(window.contains_rect(rect), "{label} keluar dari jendela: {rect:?}");
        assert!(rect.width() >= 20.0, "{label} terlalu sempit: {rect:?}");
    }
}

/// Kartu kecil untuk halaman `page`, seperti yang disimpan ke Koleksi.
fn link_of(page: &Page) -> Link {
    Link {
        target: page.target.clone(),
        title: page.title.clone(),
        subtitle: page.subtitle.clone(),
        thumbnail: page.thumbnail.clone(),
    }
}

#[test]
fn songs_are_liked_from_rows_and_the_player_bar() {
    let all = songs();
    let mut library = Library::default();
    library.toggle_like(&all[3]);
    let setup = Setup { library, player: playing(1), queue: all.clone(), ..on_search(found(9)) };
    let mut harness = harness_sized(setup, TALL);
    harness.run();

    // Lagu yang disukai selalu bertanda hati penuh.
    press(&mut harness, "Batal menyukai Sebentar");
    // Lagu lain bertanda hati saat barisnya ditunjuk.
    assert!(harness.query_by_label("Sukai Jalan Pulang").is_none());
    hover(&mut harness, "Jalan Pulang, Senja Kala");
    press(&mut harness, "Sukai Jalan Pulang");
    // Lagu yang sedang diputar, dari bilah pemutar.
    press(&mut harness, "Sukai lagu yang sedang diputar");
    let like = |song: &Song| Action::ToggleLike(song.clone());
    assert_eq!(taken(&mut harness), [like(&all[3]), like(&all[1]), like(&all[1])]);

    harness.state_mut().setup.library.toggle_like(&all[1]);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Batal menyukai lagu yang sedang diputar");
}

/// Memilih pilihan bernama `label` di menu yang sedang terbuka.
fn choose(harness: &mut Harness, label: &str) {
    harness.get_by_role_and_label(Role::MenuItem, label).click();
    harness.run();
}

/// Lagu yang penyanyi dan albumnya punya halaman.
fn linked_song() -> Song {
    Song {
        artists: vec![
            Named { name: "Senja Kala".to_owned(), browse_id: Some("UCsenjakala".to_owned()) },
            Named { name: "Rana".to_owned(), browse_id: Some("UCrana".to_owned()) },
        ],
        album: Some(Named { name: "Rumah Kayu".to_owned(), browse_id: Some("MPREb_rumahkayu".to_owned()) }),
        ..songs()[1].clone()
    }
}

#[test]
fn song_menu_queues_plays_radio_and_opens_pages() {
    let mut all = songs();
    all[1] = linked_song();
    let song = all[1].clone();
    let search = SearchResults { songs: Load::Ready(all), ..found(3) };
    let mut harness = harness_sized(Setup { player: playing(0), queue: songs(), ..on_search(search) }, TALL);
    harness.run();
    let open_menu = |harness: &mut Harness| {
        hover(harness, "Jalan Pulang, Senja Kala, Rana");
        press(harness, "Menu Jalan Pulang");
    };

    // Tombol menu muncul saat barisnya ditunjuk.
    assert!(harness.query_by_label("Menu Jalan Pulang").is_none());
    open_menu(&mut harness);
    // Lagu di hasil cari bukan bagian antrean, jadi tidak bisa dihapus dari sana.
    assert!(harness.query_by_label("Hapus dari antrean").is_none());
    choose(&mut harness, "Putar berikutnya");
    assert!(harness.query_by_label("Tambah ke antrean").is_none(), "memilih menutup menunya");
    for item in
        ["Tambah ke antrean", "Putar radio lagu ini", "Buka album", "Buka Senja Kala", "Buka Rana", "Salin tautan"]
    {
        open_menu(&mut harness);
        choose(&mut harness, item);
    }
    let page = |target: Target| Action::Go(Route::Page(target));
    assert_eq!(
        taken(&mut harness),
        [
            Action::PlayNext(song.clone()),
            Action::Enqueue(song.clone()),
            Action::StartRadio(song.clone()),
            page(Target::Album("MPREb_rumahkayu".to_owned())),
            page(Target::Artist("UCsenjakala".to_owned())),
            page(Target::Artist("UCrana".to_owned())),
            Action::Notify("Tautan lagu disalin.".to_owned()),
        ]
    );

    // Lagu tanpa halaman penyanyi dan album tidak menawarkan halaman itu. Klik
    // kanan pada baris membuka menu yang sama.
    harness.get_by_role_and_label(Role::Button, "Sebentar, Rana").click_secondary();
    harness.run();
    assert!(harness.query_by_label("Buka album").is_none());
    assert!(harness.query_by_label("Buka Rana").is_none());
    choose(&mut harness, "Putar berikutnya");
    assert_eq!(taken(&mut harness), [Action::PlayNext(songs()[3].clone())]);
}

#[test]
fn queue_songs_are_removed_one_by_one_or_all_at_once() {
    let setup = Setup { route: Route::Playing, queue: songs(), player: playing(4), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    press(&mut harness, "Antrean");
    harness.get_by_label("6 lagu lagi");

    hover(&mut harness, "Hari Ketujuh, Kebun Bunyi");
    press(&mut harness, "Menu Hari Ketujuh");
    choose(&mut harness, "Hapus dari antrean");
    // Lagu yang sedang diputar tidak bisa dihapus dari antrean.
    hover(&mut harness, "Lampu Kota, Rana");
    press(&mut harness, "Menu Lampu Kota");
    harness.get_by_role_and_label(Role::MenuItem, "Putar radio lagu ini");
    assert!(harness.query_by_label("Hapus dari antrean").is_none());
    harness.key_press(Key::Escape);
    harness.run();
    press(&mut harness, "Hapus lagu berikutnya dari antrean");
    assert_eq!(taken(&mut harness), [Action::RemoveFromQueue(10), Action::ClearUpcoming]);

    // Lagu terakhir: tidak ada lagu berikutnya yang bisa dihapus.
    harness.state_mut().setup.player = playing(10);
    harness.run();
    assert!(harness.query_by_label("Hapus lagu berikutnya dari antrean").is_none());
}

#[test]
fn player_bar_opens_the_song_menu_and_artist_pages() {
    let song = linked_song();
    let mut harness = harness(with_player(Snapshot { song: Some(song.clone()), ..playing(1) }));
    harness.run();
    press(&mut harness, "Menu lagu yang sedang diputar");
    choose(&mut harness, "Putar radio lagu ini");
    // Nama penyanyi dan album membuka halamannya.
    harness.get_by_role_and_label(Role::Link, "Buka Rana").click();
    harness.run();
    assert_eq!(
        taken(&mut harness),
        [Action::StartRadio(song.clone()), Action::Go(Route::Page(Target::Artist("UCrana".to_owned())))]
    );
    harness.state_mut().setup.route = Route::Playing;
    harness.run();
    harness.get_by_role_and_label(Role::Link, "Buka album Rumah Kayu").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Go(Route::Page(Target::Album("MPREb_rumahkayu".to_owned())))]);

    // Klik kanan pada sampul di bilah pemutar membuka menu lagu juga.
    let open = harness.get_by_role_and_label(Role::Button, "Kembali ke Beranda").rect();
    let cover = pos2(open.left() + 20.0, open.center().y);
    harness.hover_at(cover);
    harness.run();
    for pressed in [true, false] {
        harness.event(Event::PointerButton {
            pos: cover,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    harness.run();
    choose(&mut harness, "Tambah ke antrean");
    assert_eq!(taken(&mut harness), [Action::Enqueue(song)]);
}

#[test]
fn sleep_timer_is_set_from_the_player_bar() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    press(&mut harness, "Timer tidur");
    harness.get_by_label("Hentikan musik setelah");
    assert!(harness.query_by_label("Matikan timer").is_none());
    choose(&mut harness, "30 menit");
    press(&mut harness, "Timer tidur");
    choose(&mut harness, "Akhir lagu ini");
    assert_eq!(taken(&mut harness), [Action::Sleep(SleepChoice::Minutes(30)), Action::Sleep(SleepChoice::EndOfSong)]);

    // Sisa waktunya tampil di samping tombolnya.
    harness.state_mut().setup.sleep = Some(SleepShown::Remaining(Duration::from_secs(754)));
    harness.run();
    harness.get_by_label("12:34");
    press(&mut harness, "Timer tidur: musik berhenti dalam 12:34");
    harness.get_by_label("Musik berhenti dalam 12:34");
    choose(&mut harness, "Matikan timer");
    harness.state_mut().setup.sleep = Some(SleepShown::EndOfSong);
    harness.run();
    press(&mut harness, "Timer tidur: musik berhenti di akhir lagu ini");
    choose(&mut harness, "1 jam");
    assert_eq!(taken(&mut harness), [Action::Sleep(SleepChoice::Off), Action::Sleep(SleepChoice::Minutes(60))]);
}

#[test]
fn notice_shows_above_the_player_bar() {
    let notice = "Tautan lagu disalin.".to_owned();
    let mut harness = harness(Setup { notice: Some(notice.clone()), ..with_player(playing(1)) });
    harness.run();
    let shown = harness.get_by_label(&notice).rect();
    assert!((shown.center().x - WINDOW.x / 2.0).abs() < 2.0, "di tengah jendela: {shown:?}");
    let bar = harness.get_by_role_and_label(Role::Button, "Buka Sedang diputar").rect();
    assert!(shown.bottom() < bar.top(), "di atas bilah pemutar: {shown:?} {bar:?}");
}

#[test]
fn long_notices_fold_inside_the_window() {
    let size = vec2(900.0, 600.0);
    let long = "Masuk sebagai Nama Rekaan, tetapi akunnya tidak bisa disimpan di komputer ini. \
                Anda perlu masuk lagi setelah aplikasi ditutup.";
    let mut harness =
        harness_sized(Setup { notice: Some("Masuk sebagai Nama Rekaan.".to_owned()), ..Setup::default() }, size);
    harness.run();
    let short = harness.get_by_label("Masuk sebagai Nama Rekaan.").rect();
    harness.state_mut().setup.notice = Some(long.to_owned());
    harness.run();
    let shown = harness.get_by_label(long).rect();
    assert!(shown.width() > short.width() * 2.0, "lebarnya tidak mengikuti teks sebelumnya: {shown:?}");
    assert!(shown.left() > 0.0 && shown.right() < size.x, "di dalam jendela: {shown:?}");
    assert!((1.5..2.5).contains(&(shown.height() / short.height())), "dua baris: {shown:?} {short:?}");
}

#[test]
fn notice_fades_out_after_it_is_gone() {
    let notice = "Tautan lagu disalin.".to_owned();
    let mut harness = harness(Setup { notice: Some(notice.clone()), ..with_player(playing(1)) });
    harness.run();
    harness.state_mut().setup.notice = None;
    harness.step();
    assert!(harness.query_by_label(&notice).is_some(), "keterangan masih memudar keluar");
    harness.run();
    assert!(harness.query_by_label(&notice).is_none(), "keterangan sudah hilang");
}

/// Lagu offline karangan. Dua yang teratas belum tersimpan, dan yang diminta
/// lebih dulu sudah diambil sebanyak `part`.
fn offline_songs(part: f32) -> Offline {
    let mut offline = Offline { progress: Some(part), ..Offline::default() };
    songs()[..8].iter().rev().for_each(|song| offline.ask(song.clone()));
    let saved: Vec<String> = offline.songs[2..].iter().map(|song| song.video_id.clone()).collect();
    saved.iter().for_each(|video_id| offline.kept(video_id));
    offline
}

#[test]
fn the_playing_song_is_kept_offline_from_the_player_bar() {
    let song = songs()[1].clone();
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    press(&mut harness, "Simpan offline");
    let mut offline = Offline::default();
    offline.ask(song.clone());
    harness.state_mut().setup.offline = offline.clone();
    harness.run();
    press(&mut harness, "Batal simpan offline");
    harness.state_mut().setup.offline.progress = Some(0.4);
    harness.run_steps(4);
    harness.get_by_role_and_label(Role::Button, "Batal simpan offline").click();
    harness.run_steps(4);
    let dropped = Action::DropOffline(song.video_id.clone());
    assert_eq!(taken(&mut harness), [Action::KeepOffline(song.clone()), dropped.clone(), dropped.clone()]);

    // Yang sudah tersimpan tidak langsung hilang karena tombolnya diklik.
    offline.kept(&song.video_id);
    harness.state_mut().setup.offline = offline;
    harness.run();
    press(&mut harness, "Tersimpan offline");
    assert_eq!(taken(&mut harness), []);
    choose(&mut harness, "Hapus dari offline");
    assert_eq!(taken(&mut harness), [dropped]);
}

#[test]
fn songs_are_kept_offline_from_their_menu() {
    let mut harness = harness(on_search(found(4)));
    harness.run();
    let pick = |harness: &mut Harness, title: &str, choice: &str| {
        hover(harness, title);
        press(harness, &format!("Menu {}", title.split(',').next().unwrap()));
        harness.get_by_role_and_label(Role::MenuItem, choice).click();
        harness.run_steps(4);
    };
    pick(&mut harness, "Jalan Pulang, Senja Kala", "Simpan offline");
    let (first, second) = (songs()[1].clone(), songs()[3].clone());
    let mut offline = Offline::default();
    offline.ask(first.clone());
    offline.ask(second.clone());
    offline.kept(&first.video_id);
    harness.state_mut().setup.offline = offline;
    harness.run();
    harness.get_by_role_and_label(Role::Image, "Tersimpan offline");
    harness.get_by_role_and_label(Role::Image, "Sedang disimpan offline");
    pick(&mut harness, "Sebentar, Rana", "Batal simpan offline");
    pick(&mut harness, "Jalan Pulang, Senja Kala", "Hapus dari offline");
    let dropped = |song: &Song| Action::DropOffline(song.video_id.clone());
    assert_eq!(taken(&mut harness), [Action::KeepOffline(first.clone()), dropped(&second), dropped(&first)]);
}

#[test]
fn offline_songs_are_listed_in_the_library() {
    let offline = offline_songs(0.4);
    let setup = Setup { route: Route::Library, offline: offline.clone(), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_steps(16);
    harness.get_by_label("Offline");
    harness.get_by_label(&format!("8 dari {LIMIT}"));
    harness.get_by_label("8 lagu offline");
    assert!(harness.query_by_label("Titik Temu, Dua Arah").is_none(), "baru lima yang tampil");
    let show = |harness: &mut Harness, label: &str| {
        harness.get_by_role_and_label(Role::Button, label).click();
        harness.run_steps(6);
    };
    show(&mut harness, "Tampilkan semua lagu offline");
    show(&mut harness, "Titik Temu, Dua Arah");
    assert!(harness.query_by_label("Tampilkan semua lagu offline").is_none());
    assert_eq!(taken(&mut harness), [play(&offline.songs, 5)], "sisanya menyusul dari daftar yang sama");
}

#[test]
fn offline_songs_are_offered_without_a_connection() {
    let failed = |offline| Load::Failed { offline, detail: "jaringan gagal".to_owned() };
    let saved = offline_songs(0.4);
    let mut harness = harness(Setup { home: failed(true), offline: saved.clone(), ..Setup::default() });
    harness.run_steps(6);
    harness.get_by_role_and_label(Role::Button, "Lagu offline").click();
    harness.run_steps(6);
    assert_eq!(taken(&mut harness), [Action::Go(Route::Library)]);

    // Bukan karena sambungannya, atau belum ada yang tersimpan.
    harness.state_mut().setup.home = failed(false);
    harness.run_steps(6);
    assert!(harness.query_by_label("Lagu offline").is_none());
    harness.state_mut().setup.home = failed(true);
    harness.state_mut().setup.offline.songs.truncate(2);
    harness.run_steps(6);
    assert!(harness.query_by_label("Lagu offline").is_none());
}

/// Yang baru di versi 0.8.0, dan di versi karangan sebelumnya.
fn told(old: bool) -> Vec<News> {
    const OLD: &[Change] =
        &[Change { mark: Mark::Queue, title: "Perubahan lama", text: "Keterangan karangan untuk versi sebelumnya." }];
    let mut told = news::since(None, "0.8.0", Platform::Windows);
    if old {
        told.push(News { version: "0.7.5", changes: OLD });
    }
    told
}

#[test]
fn an_updated_app_tells_what_is_new() {
    let title = "Yang baru di versi 0.8.0";
    let mut harness = harness(with_player(playing(1)));
    let open = |harness: &mut Harness| {
        harness.state_mut().state.tell(told(true));
        harness.run();
        harness.get_by_role_and_label(Role::Dialog, title);
    };
    let is_open = |harness: &Harness| harness.query_by_role_and_label(Role::Dialog, title).is_some();
    open(&mut harness);
    for text in ["Simpan offline", "Panel atas", "Lirik di mini player", "Versi 0.7.5", "Perubahan lama"] {
        assert!(harness.query_all_by_label(text).next().is_some(), "{text}");
    }
    // Tombol papan ketik jendelanya tidak berlaku di belakangnya.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::B);
    harness.run();
    assert_eq!(taken(&mut harness), []);
    press(&mut harness, "Tutup dialog");
    assert!(!is_open(&harness));

    open(&mut harness);
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!is_open(&harness), "Esc menutupnya");
    open(&mut harness);
    // Tombol jendela di pojok kanan atas juga bernama Tutup.
    let close = harness
        .query_all_by_role_and_label(Role::Button, "Tutup")
        .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    close.expect("ada tombolnya").click();
    harness.run();
    assert!(!is_open(&harness));
    assert_eq!(taken(&mut harness), []);

    // Tidak ada yang diceritakan, tidak ada dialognya.
    harness.state_mut().state.tell(Vec::new());
    harness.run();
    assert!(!is_open(&harness));
}

#[test]
fn library_page_lists_likes_saves_and_history() {
    let mut empty = harness(Setup { route: Route::Library, ..Setup::default() });
    empty.run();
    empty.get_by_label_contains("Koleksi masih kosong. Tekan tanda hati di baris lagu");
    empty.get_by_label(
        "Playlist dan riwayat YouTube Music Anda bisa tampil di sini setelah masuk dengan akun Google di Pengaturan.",
    );
    press(&mut empty, "Playlist baru");
    empty.get_by_role_and_label(Role::Dialog, "Playlist baru");

    let all = songs();
    let mut library = Library::default();
    for song in all[..3].iter().rev() {
        library.toggle_like(song);
    }
    for link in [playlists()[1].clone(), artists()[3].clone(), albums()[0].clone()] {
        library.toggle_save(&link);
    }
    for song in all[4..6].iter().rev() {
        library.played(song);
    }
    let setup = Setup { route: Route::Library, library: library.clone(), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    for title in ["Lagu disukai", "Album dan playlist", "Penyanyi", "Baru diputar"] {
        harness.get_by_label(title);
    }
    harness.get_by_label("3 lagu disukai, 2 album dan playlist, 1 penyanyi");

    press(&mut harness, "Putar lagu disukai");
    press(&mut harness, "Jalan Pulang, Senja Kala");
    press(&mut harness, "Titik Temu, Dua Arah");
    press(&mut harness, "Rumah Kayu, Album \u{2022} Senja Kala \u{2022} 2021");
    press(&mut harness, "Mira Santika, 2,4 jt pendengar bulanan");
    press(&mut harness, "Hapus riwayat putar");
    assert_eq!(
        taken(&mut harness),
        [
            play(&library.liked, 0),
            play(&library.liked, 1),
            play(&library.history, 1),
            open(&albums()[0]),
            open(&artists()[3]),
            Action::ClearHistory,
        ]
    );
}

/// Playlist buatan sendiri karangan: satu berisi lima lagu, satu kosong.
fn own_playlists() -> Playlists {
    let mut own = Playlists::default();
    own.create("Belum diisi", &[]);
    own.create("Teman lari", &songs()[3..8]);
    own
}

fn on_own(playlists: Playlists, id: PlaylistId) -> Setup {
    Setup { route: Route::Own(id), playlists, can_go_back: true, ..Setup::default() }
}

fn dialog_open(harness: &Harness, title: &str) -> bool {
    harness.query_by_role_and_label(Role::Dialog, title).is_some()
}

/// Mengetik `text` di kendali yang sedang dipakai.
fn write(harness: &mut Harness, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.run();
}

#[test]
fn own_playlists_open_and_play_from_the_library() {
    let own = own_playlists();
    let (full, empty) = (own.list[0].clone(), own.list[1].clone());
    let setup = Setup { route: Route::Library, playlists: own, ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    harness.get_by_label("Playlist saya");
    harness.get_by_label("2 playlist sendiri");
    press(&mut harness, "Belum diisi, Belum ada lagu");
    // Playlist kosong tidak punya tombol putar.
    assert!(harness.query_by_label("Putar Belum diisi").is_none());
    hover(&mut harness, "Teman lari, 5 lagu, 15 menit");
    press(&mut harness, "Putar Teman lari");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Own(empty.id)), play(&full.songs, 0)]);

    // Klik kanan pada kartunya: ganti nama dan hapus.
    harness.get_by_role_and_label(Role::Button, "Teman lari, 5 lagu, 15 menit").click_secondary();
    harness.run();
    choose(&mut harness, "Hapus playlist");
    assert!(dialog_open(&harness, "Hapus playlist"));
    press(&mut harness, "Batal");
    assert!(!dialog_open(&harness, "Hapus playlist"));
    assert_eq!(taken(&mut harness), []);

    // Playlist baru dari kepala halamannya, tanpa lagu.
    press(&mut harness, "Playlist baru");
    write(&mut harness, "Akhir pekan");
    press(&mut harness, "Buat");
    assert_eq!(taken(&mut harness), [Action::CreatePlaylist { name: "Akhir pekan".to_owned(), songs: Vec::new() }]);
}

#[test]
fn songs_go_into_own_playlists_from_their_menu() {
    let own = own_playlists();
    let empty = own.list[1].id;
    let all = songs();
    let setup = Setup { playlists: own, can_go_back: true, ..on_search(found(4)) };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    let ask = |harness: &mut Harness, row: &str, title: &str| {
        hover(harness, row);
        press(harness, &format!("Menu {title}"));
        choose(harness, "Tambah ke playlist");
        assert!(dialog_open(harness, "Tambah ke playlist"));
    };

    // Lagu yang sudah ada di sebuah playlist tidak bisa dimasukkan lagi.
    ask(&mut harness, "Sebentar, Rana", "Sebentar");
    press(&mut harness, "Teman lari, Sudah ada di sini");
    assert!(dialog_open(&harness, "Tambah ke playlist"));
    // Halaman di belakangnya tidak ikut berpindah.
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    harness.run();
    assert_eq!(taken(&mut harness), []);
    press(&mut harness, "Belum diisi, Belum ada lagu");
    assert!(!dialog_open(&harness, "Tambah ke playlist"));
    assert_eq!(taken(&mut harness), [Action::AddToPlaylist { id: empty, songs: vec![all[3].clone()] }]);

    // Playlist baru dari dialog yang sama. Enter tanpa nama tidak menutupnya.
    ask(&mut harness, "Jalan Pulang, Senja Kala", "Jalan Pulang");
    press(&mut harness, "Playlist baru");
    assert!(dialog_open(&harness, "Playlist baru"));
    harness.get_by_label("Jalan Pulang langsung masuk ke playlist ini.");
    harness.key_press(Key::Enter);
    harness.run();
    assert!(dialog_open(&harness, "Playlist baru"));
    write(&mut harness, "  Pagi  hari ");
    harness.key_press(Key::Enter);
    harness.run();
    assert!(!dialog_open(&harness, "Playlist baru"));
    let songs = vec![all[1].clone()];
    assert_eq!(taken(&mut harness), [Action::CreatePlaylist { name: "Pagi hari".to_owned(), songs }]);

    // Esc dan tombol tutup membatalkan.
    ask(&mut harness, "Sebentar, Rana", "Sebentar");
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!dialog_open(&harness, "Tambah ke playlist"));
    ask(&mut harness, "Sebentar, Rana", "Sebentar");
    press(&mut harness, "Tutup dialog");
    assert!(!dialog_open(&harness, "Tambah ke playlist"));
    assert_eq!(taken(&mut harness), []);

    // Sebelum ada playlist, dialognya langsung menanyakan nama.
    harness.state_mut().setup.playlists = Playlists::default();
    hover(&mut harness, "Sebentar, Rana");
    press(&mut harness, "Menu Sebentar");
    choose(&mut harness, "Tambah ke playlist");
    assert!(dialog_open(&harness, "Playlist baru"));
}

#[test]
fn album_songs_go_into_a_playlist_together() {
    let page = album_page();
    let own = own_playlists();
    let id = own.list[0].id;
    let setup = Setup { playlists: own, ..on_page(Load::Ready(page.clone()), page.target.clone()) };
    let mut harness = harness(setup);
    harness.run();
    press(&mut harness, "Tambah semua lagu ke playlist");
    harness.get_by_label("8 lagu");
    press(&mut harness, "Teman lari, 5 lagu, 15 menit");
    assert_eq!(taken(&mut harness), [Action::AddToPlaylist { id, songs: page.songs }]);

    // Halaman penyanyi hanya memuat lagu teratasnya, jadi tidak menawarkannya.
    let page = artist_page();
    harness.state_mut().setup.route = Route::Page(page.target.clone());
    harness.state_mut().setup.page = Some(Load::Ready(page));
    harness.run();
    assert!(harness.query_by_label("Tambah semua lagu ke playlist").is_none());
}

#[test]
fn own_playlist_page_plays_shuffles_and_removes() {
    let own = own_playlists();
    let (full, empty) = (own.list[0].clone(), own.list[1].id);
    let mut harness = harness_sized(on_own(own, full.id), TALL);
    harness.run();
    harness.get_by_label("Teman lari");
    harness.get_by_label("5 lagu, 15 menit");
    press(&mut harness, "Putar Teman lari");
    press(&mut harness, "Acak Teman lari");
    press(&mut harness, "Titik Temu, Dua Arah");
    hover(&mut harness, "Surat Kecil, Mira Santika");
    press(&mut harness, "Menu Surat Kecil");
    choose(&mut harness, "Hapus dari playlist");
    assert_eq!(
        taken(&mut harness),
        [
            play(&full.songs, 0),
            Action::PlayShuffled(full.songs.clone()),
            play(&full.songs, 2),
            Action::RemoveFromPlaylist { id: full.id, index: 4, video_id: full.songs[4].video_id.clone() },
        ]
    );

    // Playlist kosong menjelaskan cara mengisinya.
    harness.state_mut().setup.route = Route::Own(empty);
    harness.run();
    harness.get_by_label("Belum ada lagu");
    harness.get_by_label_contains("pilih \"Tambah ke playlist\"");
    assert!(harness.query_by_label("Putar Belum diisi").is_none());
    press(&mut harness, "Cari lagu");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Search)]);

    // Playlist yang sudah tidak ada.
    harness.state_mut().setup.route = Route::Own(1);
    harness.run();
    harness.get_by_label("Playlist ini sudah dihapus.");
}

#[test]
fn own_playlist_is_renamed_and_deleted() {
    let own = own_playlists();
    let id = own.list[0].id;
    let mut harness = harness(on_own(own, id));
    harness.run();
    let menu = |harness: &mut Harness, item: &str| {
        press(harness, "Ganti nama atau hapus playlist");
        choose(harness, item);
    };
    menu(&mut harness, "Ganti nama");
    assert!(dialog_open(&harness, "Ganti nama playlist"));
    // Nama lama terpilih semua, jadi yang diketik menggantinya.
    write(&mut harness, "Lari sore");
    press(&mut harness, "Simpan");
    assert_eq!(taken(&mut harness), [Action::RenamePlaylist { id, name: "Lari sore".to_owned() }]);

    menu(&mut harness, "Hapus playlist");
    harness.get_by_label("Hapus Teman lari? Susunan lagunya ikut hilang dan tidak bisa dikembalikan.");
    press(&mut harness, "Hapus");
    assert!(!dialog_open(&harness, "Hapus playlist"));
    assert_eq!(taken(&mut harness), [Action::DeletePlaylist(id)]);
}

/// Tombol kiri tetikus ditekan atau dilepas di `pos`.
fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// Menekan tetikus di `from` dan membawanya ke `to` tanpa melepasnya.
fn grab(harness: &mut Harness, from: Pos2, to: Pos2) {
    harness.event(Event::PointerMoved(from));
    harness.step();
    harness.event(button(from, true));
    harness.step();
    harness.event(Event::PointerMoved(from.lerp(to, 0.5)));
    harness.step();
    harness.event(Event::PointerMoved(to));
    harness.run_steps(3);
}

/// Baris lagu `label` di layar.
fn row(harness: &Harness, label: &str) -> Rect {
    harness.get_by_role_and_label(Role::Button, label).rect()
}

#[test]
fn playlist_songs_are_dragged_into_another_order() {
    let own = own_playlists();
    let id = own.list[0].id;
    let mut harness = harness_sized(on_own(own, id), TALL);
    harness.run();
    let first = row(&harness, "Sebentar, Rana");
    let third = row(&harness, "Titik Temu, Dua Arah");

    // Lagu pertama dilepas di bawah lagu ketiga.
    let below_third = third.center_bottom();
    grab(&mut harness, first.center(), below_third);
    assert_eq!(taken(&mut harness), [], "belum dilepas");
    harness.event(button(below_third, false));
    harness.run_steps(3);
    assert_eq!(taken(&mut harness), [Action::MoveInPlaylist { id, from: 0, to: 2 }]);

    // Lagu ketiga dilepas di atas lagu pertama.
    grab(&mut harness, third.center(), first.center_top());
    harness.event(button(first.center_top(), false));
    harness.run_steps(3);
    assert_eq!(taken(&mut harness), [Action::MoveInPlaylist { id, from: 2, to: 0 }]);

    // Dibatalkan dengan Esc, atau dilepas di tempat semula.
    grab(&mut harness, first.center(), below_third);
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    harness.event(button(below_third, false));
    harness.run_steps(3);
    let beside = first.center() + vec2(60.0, 8.0);
    grab(&mut harness, first.center(), beside);
    harness.event(button(beside, false));
    harness.run_steps(3);
    assert_eq!(taken(&mut harness), []);
}

#[test]
fn the_song_in_the_bar_opens_its_page_and_leads_back_home() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    press(&mut harness, "Buka Sedang diputar");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Playing)]);
    harness.state_mut().setup.route = Route::Playing;
    harness.run();
    assert!(harness.query_by_label("Buka Sedang diputar").is_none(), "halamannya sudah terbuka");
    press(&mut harness, "Kembali ke Beranda");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Home)]);
    // Tombol di atasnya tetap tombolnya sendiri.
    press(&mut harness, "Sukai lagu yang sedang diputar");
    assert_eq!(taken(&mut harness), [Action::ToggleLike(songs()[1].clone())]);
}

#[test]
fn related_songs_sit_beside_the_queue() {
    let setup = Setup { route: Route::Playing, queue: songs(), player: playing(4), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    assert!(!taken(&mut harness).contains(&Action::NeedRelated(songs()[4].clone())), "tabnya belum dibuka");
    press(&mut harness, "Terkait");
    assert!(taken(&mut harness).contains(&Action::NeedRelated(songs()[4].clone())));
    harness.state_mut().setup.related = Some(Load::Loading);
    harness.run_steps(3);
    harness.get_by_label("Mencari lagu terkait");
    assert_eq!(taken(&mut harness), [], "tidak diminta dua kali");

    // Memilih lagunya memutar rak itu mulai dari sana.
    harness.state_mut().setup.related = Some(Load::Ready(related()));
    harness.run();
    harness.get_by_label("Kamu mungkin juga suka");
    press(&mut harness, "Laut Tenang, Dua Arah");
    let list: Vec<Song> = related()[0].songs().expect("hanya lagu").into_iter().cloned().collect();
    assert_eq!(taken(&mut harness), [play(&list, 1)]);
    // Menunya memasukkan lagunya ke antrean tanpa menggantinya.
    hover(&mut harness, "Titik Temu, Dua Arah");
    press(&mut harness, "Menu Titik Temu");
    harness.get_by_role_and_label(Role::MenuItem, "Tambah ke antrean").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Enqueue(list[0].clone())]);
    // Penyanyi dan albumnya membuka halamannya.
    press(&mut harness, "Senja Kala, 1,2 jt pendengar bulanan");
    assert_eq!(taken(&mut harness), [open(&artists()[0])]);

    // Yang gagal bisa diminta lagi, dan yang tidak ada dikatakan.
    harness.state_mut().setup.related = Some(Load::Failed { offline: false, detail: "server menjawab 500".to_owned() });
    harness.run();
    harness.get_by_label("Lagu terkait tidak bisa dimuat.");
    press(&mut harness, "Coba lagi");
    assert_eq!(taken(&mut harness), [Action::RetryRelated]);
    harness.state_mut().setup.related = Some(Load::Failed { offline: true, detail: String::new() });
    harness.run();
    harness.get_by_label(OFFLINE);
    harness.state_mut().setup.related = Some(Load::Ready(Vec::new()));
    harness.run();
    harness.get_by_label("YouTube Music belum punya lagu terkait untuk lagu ini.");
    press(&mut harness, "Antrean");
    harness.get_by_label("6 lagu lagi");
}

#[test]
fn queue_songs_are_dragged_into_another_order() {
    let setup = Setup { route: Route::Playing, queue: songs(), player: playing(4), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    press(&mut harness, "Antrean");
    let release = |harness: &mut Harness, at: Pos2| {
        harness.event(button(at, false));
        harness.run_steps(3);
    };

    // Lagu sesudah yang diputar dinaikkan ke tepat di bawah lagu yang diputar.
    let playing_row = row(&harness, "Lampu Kota, Rana");
    let from = row(&harness, "Laut Tenang, Dua Arah");
    grab(&mut harness, from.center(), playing_row.center_bottom());
    assert_eq!(taken(&mut harness), [], "belum dilepas");
    release(&mut harness, playing_row.center_bottom());
    assert_eq!(taken(&mut harness), [Action::MoveInQueue { from: 6, to: 5 }]);

    // Lagu yang sedang diputar juga bisa digeser, dan bisa sampai paling atas.
    let top = row(&harness, "Pagi di Teras, Senja Kala");
    grab(&mut harness, playing_row.center(), top.center_top());
    release(&mut harness, top.center_top());
    assert_eq!(taken(&mut harness), [Action::MoveInQueue { from: 4, to: 0 }]);

    // Klik biasa tetap memutar lagunya, dan Esc membatalkan geserannya.
    harness.get_by_role_and_label(Role::Button, "Laut Tenang, Dua Arah").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::JumpTo(6)]);
    grab(&mut harness, from.center(), top.center_top());
    harness.key_press(Key::Escape);
    harness.run_steps(2);
    release(&mut harness, top.center_top());
    assert_eq!(taken(&mut harness), []);

    // Antrean yang berganti isinya selagi digeser: tidak ada yang dipindah.
    grab(&mut harness, from.center(), top.center_top());
    harness.state_mut().setup.queue = songs().split_off(2);
    harness.run_steps(2);
    release(&mut harness, top.center_top());
    assert_eq!(taken(&mut harness), []);
}

#[test]
fn long_lists_draw_only_the_rows_in_view() {
    let many: Vec<Song> = (0..400)
        .map(|number| song(&format!("panjang{number:04}"), &format!("Lagu ke-{number}"), "Kebun Bunyi", None, 200))
        .collect();
    let mut own = Playlists::default();
    let id = own.create("Panjang sekali", &many).expect("namanya ada isinya");
    let mut harness = harness(on_own(own, id));
    harness.run();
    let drawn = |harness: &Harness| harness.query_all_by_label_contains("Lagu ke-").count();
    assert!((3..60).contains(&drawn(&harness)), "{} label", drawn(&harness));

    // Digulung sampai habis: baris terakhir ada di tempatnya dan bisa diklik.
    harness.hover_at(pos2(700.0, 600.0));
    for _ in 0..3 {
        harness.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -20_000.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        });
        harness.run_steps(8);
    }
    assert!((3..60).contains(&drawn(&harness)), "{} label", drawn(&harness));
    let last = harness.get_by_role_and_label(Role::Button, "Lagu ke-399, Kebun Bunyi").rect();
    let before = harness.get_by_role_and_label(Role::Button, "Lagu ke-398, Kebun Bunyi").rect();
    assert!((last.top() - before.bottom() - 2.0).abs() < 0.5, "{before:?} lalu {last:?}");
    assert!((700.0..760.0).contains(&last.bottom()), "baris terakhir di dasar halaman: {last:?}");
    press(&mut harness, "Lagu ke-399, Kebun Bunyi");
    assert_eq!(taken(&mut harness), [play(&many, 399)]);
}

/// Akun karangan untuk uji.
fn made_up_account() -> Account {
    Account { name: "Nama Rekaan".to_owned(), handle: Some("@namarekaan".to_owned()), photo: None }
}

/// Pustaka YouTube Music karangan: playlist, album, penyanyi, dan riwayat.
fn youtube_library() -> AccountLibrary {
    let mut liked = playlist("LM", "Lagu yang disukai", 41);
    liked.subtitle = "Playlist otomatis".to_owned();
    AccountLibrary {
        playlists: vec![liked, playlists()[0].clone(), playlists()[2].clone()],
        albums: vec![albums()[2].clone(), albums()[3].clone()],
        artists: vec![artists()[1].clone()],
        history: songs(),
    }
}

fn signed_in(library: Load<AccountLibrary>) -> AccountState {
    AccountState::SignedIn { account: made_up_account(), library }
}

#[test]
fn settings_sign_in_and_out() {
    let mut harness = harness(Setup::default());
    harness.run();
    open_settings(&mut harness, "Akun Google");
    harness.get_by_label_contains("BFTX Musik tidak melihat kata sandi Anda");
    harness.get_by_label_contains("terenkripsi untuk akun Windows ini");
    press(&mut harness, "Masuk dengan Google");
    assert_eq!(taken(&mut harness), [Action::SignIn]);

    harness.state_mut().setup.account = signed_in(Load::Loading);
    harness.run();
    harness.get_by_label("Masuk sebagai Nama Rekaan");
    harness.get_by_label("@namarekaan");
    assert!(harness.query_by_label("Masuk dengan Google").is_none());
    press(&mut harness, "Keluar dari akun Google");
    assert_eq!(taken(&mut harness), [Action::SignOut]);

    // Selama jendela masuk terbuka dan akunnya diperiksa, tombolnya tidak ada.
    for (account, text) in [
        (AccountState::SigningIn, "Selesaikan masuk di jendela Google. Jendela itu tertutup sendiri setelah selesai."),
        (AccountState::Checking, "Memeriksa akunnya di YouTube Music."),
    ] {
        harness.state_mut().setup.account = account;
        // Lingkaran tunggu terus bergerak, jadi tampilannya tidak pernah tenang.
        harness.run_steps(4);
        harness.get_by_label(text);
        assert!(harness.query_by_label("Masuk dengan Google").is_none());
    }

    for (account, text) in [
        (
            AccountState::Expired,
            "YouTube tidak mengenali sesi Google yang tersimpan lagi. Masuk lagi untuk membuka pustaka YouTube Music.",
        ),
        (
            AccountState::Failed("WebView2 tidak bisa dibuka.".to_owned()),
            "Masuk belum berhasil. WebView2 tidak bisa dibuka.",
        ),
    ] {
        // Sesi yang ditolak masih tersimpan, jadi bisa dihapus dengan Keluar.
        let kept = account.can_sign_out();
        harness.state_mut().setup.account = account;
        harness.run();
        harness.get_by_label(text);
        press(&mut harness, "Masuk dengan Google");
        assert_eq!(taken(&mut harness), [Action::SignIn]);
        assert_eq!(harness.query_by_label("Keluar dari akun Google").is_some(), kept);
        if kept {
            press(&mut harness, "Keluar dari akun Google");
            assert_eq!(taken(&mut harness), [Action::SignOut]);
        }
    }
}

#[test]
fn profile_button_follows_the_account() {
    let mut harness = harness(Setup::default());
    harness.run();
    press(&mut harness, "Masuk ke akun Google");
    harness.get_by_label_contains("membawa playlist, album, dan riwayat YouTube Music Anda ke Koleksi");
    press(&mut harness, "Masuk dengan Google");
    assert_eq!(taken(&mut harness), [Action::SignIn]);

    for account in [AccountState::SigningIn, AccountState::Checking] {
        harness.state_mut().setup.account = account;
        harness.run_steps(4);
        harness.get_by_role_and_label(Role::Button, "Sedang masuk ke akun Google");
    }

    harness.state_mut().setup.account = signed_in(Load::Loading);
    harness.run();
    press(&mut harness, "Akun Nama Rekaan");
    harness.get_by_label("Nama Rekaan");
    harness.get_by_label("@namarekaan");
    choose(&mut harness, "Keluar");
    assert_eq!(taken(&mut harness), [Action::SignOut]);
    press(&mut harness, "Akun Nama Rekaan");
    choose(&mut harness, "Akun dan pengaturan");
    assert!(settings_open(&harness));
    harness.get_by_label("Masuk sebagai Nama Rekaan");
    harness.key_press(Key::Escape);
    harness.run();

    harness.state_mut().setup.account = AccountState::Expired;
    harness.run();
    press(&mut harness, "Masuk lagi ke akun Google");
    harness.get_by_label_contains("YouTube tidak mengenali sesi Google yang tersimpan lagi.");
    press(&mut harness, "Masuk lagi");
    assert_eq!(taken(&mut harness), [Action::SignIn]);
    press(&mut harness, "Masuk lagi ke akun Google");
    choose(&mut harness, "Keluar");
    assert_eq!(taken(&mut harness), [Action::SignOut]);

    harness.state_mut().setup.account = AccountState::Failed("WebView2 tidak bisa dibuka.".to_owned());
    harness.run();
    press(&mut harness, "Masuk ke akun Google");
    harness.get_by_label("Masuk belum berhasil. WebView2 tidak bisa dibuka.");
    press(&mut harness, "Coba masuk lagi");
    assert_eq!(taken(&mut harness), [Action::SignIn]);
}

#[test]
fn library_page_shows_the_youtube_music_library() {
    let library = youtube_library();
    let setup = Setup { route: Route::Library, account: signed_in(Load::Ready(library.clone())), ..Setup::default() };
    // Cukup tinggi untuk tiga rak dan seluruh riwayat.
    let mut harness = harness_sized(setup, vec2(1180.0, 2800.0));
    harness.run();
    for title in ["Playlist YouTube Music", "Album YouTube Music", "Penyanyi yang diikuti", "Riwayat YouTube Music"] {
        harness.get_by_label(title);
    }
    assert!(harness.query_by_label("Masuk dengan Google").is_none(), "sudah masuk");

    press(&mut harness, "Lagu yang disukai, Playlist otomatis");
    press(&mut harness, "Jalan Pulang, Senja Kala");
    press(&mut harness, "Tampilkan semua riwayat YouTube Music");
    press(&mut harness, "Hari Ketujuh, Kebun Bunyi");
    assert_eq!(
        taken(&mut harness),
        [open(&library.playlists[0]), play(&library.history, 1), play(&library.history, 10)]
    );

    // Dimuat, gagal, dan kosong.
    let setup = Setup { route: Route::Library, account: signed_in(Load::Loading), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_steps(4);
    harness.get_by_label("Memuat pustaka YouTube Music");

    let failed = Load::Failed { offline: false, detail: "server menjawab 500 untuk pustaka".to_owned() };
    let setup = Setup { route: Route::Library, account: signed_in(failed), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    harness.get_by_label("Pustaka YouTube Music tidak bisa dimuat.");
    press(&mut harness, "Muat ulang pustaka YouTube Music");
    assert_eq!(taken(&mut harness), [Action::Retry]);

    let empty = Load::Ready(AccountLibrary::default());
    let setup = Setup { route: Route::Library, account: signed_in(empty), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    harness.get_by_label("Pustaka YouTube Music akun ini masih kosong.");

    // Belum masuk, dengan koleksi di komputer ini: ajakan masuk di bawahnya.
    let mut local = Library::default();
    local.toggle_like(&songs()[0]);
    let setup = Setup { route: Route::Library, library: local, ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run();
    harness.get_by_label_contains("Masuk dengan akun Google untuk membawa playlist");
    press(&mut harness, "Masuk dengan Google");
    assert_eq!(taken(&mut harness), [Action::SignIn]);
}

/// Di sekitar liriknya tidak ada tulisan dari mana lirik atau terjemahannya.
/// Itu disebut di Pengaturan, bagian Tentang.
fn no_source_shown(harness: &Harness) -> bool {
    ["LRCLIB", "Google Terjemahan", "YouTube Music", "Sumber:"]
        .iter()
        .all(|source| harness.query_all_by_label_contains(source).next().is_none())
}

/// Lirik karangan untuk uji, bukan lirik lagu sungguhan.
fn made_up_lyrics() -> Found {
    let line = |seconds: u64, text: &str| Line::new(Duration::from_secs(seconds), text);
    let lyrics = Lyrics::Synced(vec![
        line(10, "Lampu kota menyala satu per satu"),
        line(20, "Aku menunggu di ujung jalan itu"),
        line(30, ""),
        line(40, "Angin sore membawa kabar baru"),
        line(50, "Langkah kita pelan menuju pulang"),
        line(60, "Esok pagi kita mulai lagi"),
    ]);
    Found { lyrics, source: Source::Lrclib }
}

#[test]
fn lyrics_follow_the_song() {
    let all = songs();
    let lyrics = Some(Load::Ready(Some(made_up_lyrics())));
    let setup = Setup { route: Route::Playing, queue: all.clone(), player: playing(4), lyrics, ..Setup::default() };
    let mut harness = harness(setup);
    harness.run();
    harness.get_by_label("Angin sore membawa kabar baru");
    assert!(no_source_shown(&harness));
    let other_version = "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah lirik.";
    assert!(harness.query_by_label(other_version).is_none(), "baris terakhir masih di dalam lagu");
    // Mengeklik sebuah baris melompat ke sana.
    harness.get_by_label("Langkah kita pelan menuju pulang").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Seek(Duration::from_secs(50))]);

    // Lirik yang terlambat digeser lebih cepat: pada detik 42 baris detik 50
    // belum aktif, setelah digeser 10 detik sudah. Mengeklik baris memakai
    // geseran yang sama.
    for _ in 0..20 {
        press(&mut harness, "Tampilkan lirik setengah detik lebih cepat");
    }
    harness.get_by_label("Langkah kita pelan menuju pulang").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Seek(Duration::from_secs(40))]);
    press(&mut harness, "Kembalikan waktu lirik");
    harness.get_by_label("Waktu lirik");
    press(&mut harness, "Tampilkan lirik setengah detik lebih lambat");
    harness.get_by_role_and_label(Role::Button, "Kembalikan waktu lirik");
    assert!(taken(&mut harness).is_empty(), "menggeser lirik tidak mengubah pemutar");

    // Tab Antrean dan kembali ke Lirik.
    press(&mut harness, "Antrean");
    harness.get_by_label("Titik Temu, Dua Arah");
    assert!(harness.query_by_label("Angin sore membawa kabar baru").is_none());
    press(&mut harness, "Lirik");
    harness.get_by_label("Angin sore membawa kabar baru");

    // Lirik yang belum ada diminta, dengan panjang lagu dari pemutar.
    harness.state_mut().setup.lyrics = None;
    harness.step();
    harness.get_by_label("Mencari lirik");
    let wanted = Action::NeedLyrics { song: all[4].clone(), length: Some(Duration::from_millis(196_560)) };
    assert!(taken(&mut harness).contains(&wanted));

    let cases = [
        (Load::Ready(None), "LRCLIB dan YouTube Music belum punya lirik lagu ini."),
        (
            Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, source: Source::Lrclib })),
            "Lagu ini instrumental, tanpa lirik.",
        ),
        (
            Load::Ready(Some(Found {
                lyrics: Lyrics::Plain(vec!["Baris tanpa waktu".to_owned()]),
                source: Source::YouTube { credit: Some("Sumber: Contoh".to_owned()) },
            })),
            "Lirik ini tanpa waktu, jadi tidak mengikuti lagu.",
        ),
        (
            Load::Failed { offline: true, detail: "jaringan gagal".to_owned() },
            "Tidak bisa terhubung ke LRCLIB. Periksa sambungan internet, lalu coba lagi.",
        ),
    ];
    for (lyrics, text) in cases {
        harness.state_mut().setup.lyrics = Some(lyrics);
        harness.run();
        harness.get_by_label(text);
    }
    press(&mut harness, "Coba lagi");
    assert_eq!(taken(&mut harness), [Action::RetryLyrics]);
}

/// Lirik karangan berhuruf Jepang dengan satu baris berhuruf Latin, dan
/// bacaan Latinnya.
fn made_up_japanese() -> (Found, Vec<Option<String>>) {
    let rows = [
        (10, "\u{3042}\u{3081}\u{306e}\u{3088}\u{308b}", Some("Ame no yoru")),
        (40, "\u{307e}\u{3061}\u{306e}\u{3042}\u{304b}\u{308a}", Some("Machi no akari")),
        (55, "One small light", None),
    ];
    let lines = rows.map(|(seconds, text, _)| Line::new(Duration::from_secs(seconds), text));
    let latin = rows.map(|(_, _, latin)| latin.map(str::to_owned)).to_vec();
    (Found { lyrics: Lyrics::Synced(lines.to_vec()), source: Source::Lrclib }, latin)
}

/// Terjemahan karangan untuk [`made_up_lyrics`].
fn made_up_translation() -> Translation {
    let lines = [
        Some("The city lights come on one by one"),
        Some("I wait at the end of that street"),
        None,
        Some("The evening wind brings news"),
        Some("We walk home slowly"),
        Some("Tomorrow morning we start again"),
    ];
    Translation { from: "id".to_owned(), lines: lines.map(|line| line.map(str::to_owned)).to_vec() }
}

/// Kebalikan [`made_up_lyrics`] dan [`made_up_translation`]: lirik karangan
/// berbahasa Inggris dengan terjemahan Indonesia, untuk gambar di situs.
fn made_up_english() -> (Found, Translation) {
    let Found { lyrics, source } = made_up_lyrics();
    let Lyrics::Synced(mut lines) = lyrics else { unreachable!("lirik karangannya bertimer") };
    let mut translation = made_up_translation();
    for (line, meaning) in lines.iter_mut().zip(&mut translation.lines) {
        if let Some(meaning) = meaning {
            std::mem::swap(&mut line.text, meaning);
        }
    }
    translation.from = "en".to_owned();
    (Found { lyrics: Lyrics::Synced(paced(lines)), source }, translation)
}

#[test]
fn lyrics_are_translated_below_each_line() {
    let song = songs()[4].clone();
    let lyrics = Some(Load::Ready(Some(made_up_lyrics())));
    let setup = Setup { route: Route::Playing, player: playing(4), lyrics, ..Setup::default() };
    let mut harness = harness(setup);
    harness.run();
    // Liriknya berhuruf Latin, jadi tidak ada tombol bacaan Latin.
    assert!(harness.query_by_label("Latin").is_none());
    flip(&mut harness, "Terjemahan");
    assert_eq!(taken(&mut harness), [Action::Set(Setting::Translate(true))]);

    // Begitu dinyalakan, terjemahannya diminta. Selama menunggu dan kalau
    // gagal, liriknya tetap tampil.
    let settings = Settings { translate: true, translate_to: "en".to_owned(), ..Settings::default() };
    harness.state_mut().setup.settings = settings;
    harness.step();
    assert!(taken(&mut harness).contains(&Action::NeedTranslation(song)));
    harness.state_mut().setup.translation = Some(Load::Loading);
    harness.run_steps(3);
    harness.get_by_label("Angin sore membawa kabar baru");
    let refused = "Google Terjemahan sedang menolak permintaan. Coba lagi beberapa menit lagi.";
    harness.state_mut().setup.translation = Some(Load::Failed { offline: false, detail: refused.to_owned() });
    harness.run();
    harness.get_by_label(refused);
    harness.get_by_label("Angin sore membawa kabar baru");
    taken(&mut harness);
    press(&mut harness, "Coba terjemahkan lagi");
    assert_eq!(taken(&mut harness), [Action::RetryTranslation]);
    harness.state_mut().setup.translation = Some(Load::Failed { offline: true, detail: "putus".to_owned() });
    harness.run();
    harness.get_by_label("Tidak bisa terhubung ke Google Terjemahan. Periksa sambungan internet, lalu coba lagi.");

    // Terjemahannya di bawah barisnya, dan barisnya tetap bisa diklik.
    harness.state_mut().setup.translation = Some(Load::Ready(made_up_translation()));
    harness.run();
    assert!(is_on(&harness, Role::Switch, "Terjemahan"));
    harness.get_by_label("Angin sore membawa kabar baru\nThe evening wind brings news");
    assert!(no_source_shown(&harness));
    harness.get_by_label("Langkah kita pelan menuju pulang\nWe walk home slowly").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Seek(Duration::from_secs(50))]);

    // Lirik yang sudah berbahasa tujuan tidak punya terjemahan.
    harness.state_mut().setup.settings.translate_to = "id".to_owned();
    let same = Translation { from: "id".to_owned(), lines: vec![None; 6] };
    harness.state_mut().setup.translation = Some(Load::Ready(same));
    harness.run();
    harness.get_by_label("Lirik ini sudah berbahasa Indonesia.");
    assert!(harness.query_by_label("Coba terjemahkan lagi").is_none());
    harness.get_by_label("Angin sore membawa kabar baru");
}

#[test]
fn foreign_scripts_get_a_latin_reading() {
    let song = songs()[4].clone();
    let (found, latin) = made_up_japanese();
    let lyrics = Some(Load::Ready(Some(found)));
    let setup = Setup { route: Route::Playing, player: playing(4), lyrics, ..Setup::default() };
    // Font bawaan aplikasi tidak punya huruf Jepang.
    let mut harness = build(builder(WINDOW).allow_missing_glyphs(), setup);
    harness.run();
    flip(&mut harness, "Latin");
    assert_eq!(taken(&mut harness), [Action::Set(Setting::Latin(true))]);
    harness.state_mut().setup.settings.latin = true;
    harness.step();
    assert!(taken(&mut harness).contains(&Action::NeedLatin(song)));
    harness.state_mut().setup.latin = Some(Load::Ready(latin));
    harness.run();
    harness.get_by_label("\u{307e}\u{3061}\u{306e}\u{3042}\u{304b}\u{308a}\nMachi no akari");
    harness.get_by_label("One small light");

    // Bersama terjemahannya: lirik, bacaan, lalu terjemahan.
    let lines = [Some("Malam hujan"), Some("Lampu kota"), Some("Satu cahaya kecil")];
    let translation = Translation { from: "ja".to_owned(), lines: lines.map(|line| line.map(str::to_owned)).to_vec() };
    harness.state_mut().setup.settings.translate = true;
    harness.state_mut().setup.translation = Some(Load::Ready(translation));
    harness.run();
    harness.get_by_label("\u{307e}\u{3061}\u{306e}\u{3042}\u{304b}\u{308a}\nMachi no akari\nLampu kota");
    harness.get_by_label("One small light\nSatu cahaya kecil");
    assert!(no_source_shown(&harness));
}

/// Pilihan tabnya di tengah panelnya, dan alat di bawah lirik tidak bertumpuk
/// dan tidak keluar dari panelnya, selebar apa pun jendelanya.
#[test]
fn lyric_tools_stay_below_the_lyrics() {
    let (found, latin) = made_up_japanese();
    let settings = Settings { latin: true, ..Settings::default() };
    for size in [SMALLEST, vec2(1000.0, 700.0), vec2(1060.0, 640.0), WINDOW, vec2(1900.0, 1000.0)] {
        let setup = Setup {
            route: Route::Playing,
            player: playing(4),
            lyrics: Some(Load::Ready(Some(found.clone()))),
            latin: Some(Load::Ready(latin.clone())),
            settings: settings.clone(),
            ..Setup::default()
        };
        let mut harness = build(builder(size).allow_missing_glyphs(), setup);
        harness.run();
        // Geserannya memperpanjang tulisan di tengah kedua panahnya.
        for shifted in [false, true] {
            if shifted {
                press(&mut harness, "Tampilkan lirik setengah detik lebih lambat");
            }
            let button = |label: &str| harness.get_by_role_and_label(Role::Button, label).rect();
            let switch = |label: &str| harness.get_by_role_and_label(Role::Switch, label).rect();
            let (first, second) = (switch("Latin"), switch("Terjemahan"));
            let switches = first.union(second);
            let shifter = button("Tampilkan lirik setengah detik lebih lambat")
                .union(button("Tampilkan lirik setengah detik lebih cepat"));
            let enlarge = button("Besarkan lirik");
            let tabs = button("Lirik").union(button("Terkait"));
            let inside = switches.left() - 12.0..=enlarge.right();
            assert!(first.right() < second.left(), "{size:?}: {first:?} {second:?}");
            assert!(!switches.intersects(shifter), "{size:?}: {switches:?} menimpa {shifter:?}");
            assert!(inside.contains(&switches.right()) && inside.contains(&shifter.left()), "{size:?}: {shifter:?}");
            assert!((shifter.right() - enlarge.right()).abs() < 3.0, "{size:?}: {shifter:?} {enlarge:?}");
            let middle = (inside.start() + inside.end()) / 2.0;
            assert!((tabs.center().x - middle).abs() < 1.0, "{size:?}: {tabs:?} tidak di tengah {inside:?}");
            assert!(tabs.right() < enlarge.left(), "{size:?}: {tabs:?} menimpa {enlarge:?}");
            let line = harness.get_by_label("\u{307e}\u{3061}\u{306e}\u{3042}\u{304b}\u{308a}\nMachi no akari").rect();
            assert!(line.top() > tabs.bottom() && line.center().y < switches.top(), "{size:?}: {line:?} {switches:?}");
        }
    }
}

/// Lirik karangan yang lebih panjang, untuk melihat layar lirik yang penuh.
fn longer_lyrics() -> Found {
    let rows = [
        (6, "Pagi datang lewat jendela dapur"),
        (12, "Kopi mengepul, radio menyala"),
        (18, "Kau titipkan payung di depan pintu"),
        (24, "Katamu nanti sore akan hujan"),
        (30, "Aku simpan semua pesan kecil itu"),
        (36, "Di saku jaket yang mulai pudar"),
        (42, "Jalan ini masih sama panjangnya"),
        (48, "Hanya langkahnya yang kini sendiri"),
        (54, "Lampu toko menyala satu per satu"),
        (60, ""),
        (72, "Kalau nanti kau lewat di sini"),
        (78, "Ketuk saja seperti biasanya"),
        (84, "Payungmu masih di tempat yang sama"),
        (90, "Menunggu hujan yang belum juga reda"),
    ];
    let line = |(seconds, text): (u64, &str)| Line::new(Duration::from_secs(seconds), text);
    Found { lyrics: Lyrics::Synced(paced(rows.map(line).to_vec())), source: Source::Lrclib }
}

/// Terjemahan karangan untuk [`longer_lyrics`].
fn longer_translation() -> Translation {
    let lines = [
        "Morning comes through the kitchen window",
        "Coffee steaming, the radio on",
        "You left your umbrella by the door",
        "You said it would rain this afternoon",
        "I keep every one of those small notes",
        "In the pocket of a fading jacket",
        "This road is still just as long",
        "Only the footsteps are alone now",
        "Shop lights come on one by one",
        "",
        "If you happen to pass by here",
        "Just knock the way you always did",
        "Your umbrella is still in its place",
        "Waiting for rain that has yet to end",
    ];
    let lines = lines.map(|line| (!line.is_empty()).then(|| line.to_owned())).to_vec();
    Translation { from: "id".to_owned(), lines }
}

/// [`longer_lyrics`] tanpa waktu.
fn untimed_lyrics() -> Found {
    let Found { lyrics, .. } = longer_lyrics();
    let Lyrics::Synced(lines) = lyrics else { unreachable!("lirik karangannya bertimer") };
    let lines = lines.into_iter().map(|line| line.text).collect();
    Found { lyrics: Lyrics::Plain(lines), source: Source::YouTube { credit: Some("Sumber: Contoh".to_owned()) } }
}

/// Lagu ke-4 dari [`songs`] dengan lirik karangannya, di beranda.
fn with_lyrics() -> Setup {
    Setup { lyrics: Some(Load::Ready(Some(made_up_lyrics()))), ..with_player(playing(4)) }
}

/// Jendela dengan layar lirik yang sudah terbuka.
fn on_lyrics_screen(setup: Setup, size: Vec2) -> Harness {
    let mut harness = build(builder(size).allow_missing_glyphs(), setup);
    harness.run();
    toggle_lyrics_screen(&mut harness);
    harness.remove_cursor();
    harness.run();
    assert!(lyrics_screen_open(&harness));
    harness
}

/// Membuka atau menutup layar lirik dengan Ctrl+L.
fn toggle_lyrics_screen(harness: &mut Harness) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::L);
    harness.run();
}

fn lyrics_screen_open(harness: &Harness) -> bool {
    harness.query_by_role_and_label(Role::Button, "Kecilkan lirik").is_some()
}

/// Halaman biasa sedang tampil, dengan sisi kirinya.
fn page_open(harness: &Harness) -> bool {
    harness.query_by_role_and_label(Role::Button, "Koleksi").is_some()
}

#[test]
fn lyrics_screen_opens_and_closes() {
    let mut harness = on_lyrics_screen(with_lyrics(), WINDOW);
    assert!(!page_open(&harness), "layar liriknya mengisi seluruh jendela");
    // Judul dan penyanyinya di bawah sampul, tidak diulang di bilah pemutar.
    harness.get_by_label("Lampu Kota");
    assert!(harness.query_by_label("Buka Sedang diputar").is_none());
    for label in ["Jeda", "Lagu berikutnya", "Sukai lagu yang sedang diputar", "Kecilkan", "Besarkan", "Tutup"] {
        harness.get_by_role_and_label(Role::Button, label);
    }

    // Mengecilkannya: tombol di atas, Esc, Ctrl+L, dan tombol kembali. Riwayat
    // halamannya tidak ikut mundur.
    harness.state_mut().setup.can_go_back = true;
    press(&mut harness, "Kecilkan lirik");
    assert!(page_open(&harness) && !lyrics_screen_open(&harness));
    let closing = [(Modifiers::NONE, Key::Escape), (Modifiers::COMMAND, Key::L), (Modifiers::ALT, Key::ArrowLeft)];
    for (modifiers, key) in closing {
        toggle_lyrics_screen(&mut harness);
        assert!(lyrics_screen_open(&harness));
        harness.key_press_modifiers(modifiers, key);
        harness.run();
        assert!(page_open(&harness), "{key:?} menutupnya");
    }
    assert_eq!(taken(&mut harness), []);

    // Ctrl+F kembali ke jendela biasa dengan kolom cari siap diketik.
    toggle_lyrics_screen(&mut harness);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run();
    assert!(page_open(&harness));
    assert!(harness.get_by_role(Role::TextInput).is_focused());

    // Dari halaman Sedang diputar, dan hilang bersama lagunya.
    harness.state_mut().setup.route = Route::Playing;
    harness.run();
    press(&mut harness, "Besarkan lirik");
    assert!(lyrics_screen_open(&harness));
    harness.state_mut().setup.player = Snapshot::default();
    harness.run();
    assert!(page_open(&harness));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::L);
    harness.run();
    assert!(page_open(&harness), "tanpa lagu tidak ada yang dibuka");
    assert_eq!(taken(&mut harness), []);
}

#[test]
fn the_window_is_enlarged_from_the_top_of_the_lyrics_screen() {
    // Dua klik di alat uji berjarak dua bingkai, jadi langkahnya dipendekkan.
    let mut harness = build(builder(WINDOW).with_step_dt(0.05), with_lyrics());
    harness.run_steps(8);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::L);
    harness.run_steps(12);
    let (pos, button, modifiers) = (pos2(300.0, 28.0), PointerButton::Primary, Modifiers::NONE);
    harness.hover_at(pos);
    for pressed in [true, false, true, false] {
        harness.event(Event::PointerButton { pos, button, pressed, modifiers });
    }
    harness.run_steps(6);
    assert_eq!(taken(&mut harness), [Action::Window(WindowAction::ToggleMaximize)]);
}

#[test]
fn a_held_key_enlarges_the_lyrics_once() {
    let mut harness = harness(with_lyrics());
    harness.run();
    for repeat in [false, true, true, true] {
        let (key, physical_key, modifiers) = (Key::L, None, Modifiers::COMMAND);
        harness.event(Event::Key { key, physical_key, pressed: true, repeat, modifiers });
    }
    harness.run();
    assert!(lyrics_screen_open(&harness));
}

#[test]
fn artist_pages_open_from_the_lyrics_screen() {
    let mut player = playing(1);
    player.song = Some(linked_song());
    let mut harness = on_lyrics_screen(Setup { player, ..with_lyrics() }, WINDOW);
    harness.get_by_role_and_label(Role::Link, "Buka Senja Kala").click();
    harness.run();
    let target = Target::Artist("UCsenjakala".to_owned());
    assert_eq!(taken(&mut harness), [Action::Go(Route::Page(target))]);
    assert!(page_open(&harness), "halamannya tampil di jendela biasa");
}

#[test]
fn lyrics_screen_lines_play_from_there() {
    let mut harness = on_lyrics_screen(with_lyrics(), WINDOW);
    let sung = |harness: &Harness, line: &str| is_on(harness, Role::Button, line);
    assert!(sung(&harness, "Angin sore membawa kabar baru"));
    assert!(!sung(&harness, "Langkah kita pelan menuju pulang"));
    assert!(harness.query_by_label("Jeda tanpa vokal").is_none());
    assert!(no_source_shown(&harness));

    // Yang diklik langsung menyala, sebelum pemutarnya sampai di sana. Kalau
    // pemutarnya tidak pernah sampai, liriknya kembali mengikuti lagu.
    harness.get_by_role_and_label(Role::Button, "Langkah kita pelan menuju pulang").click();
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [Action::Seek(Duration::from_secs(50))]);
    assert!(sung(&harness, "Langkah kita pelan menuju pulang"));
    harness.run_steps(8);
    assert!(sung(&harness, "Angin sore membawa kabar baru"));
    harness.state_mut().setup.player.position = Duration::from_secs(50);
    harness.run();
    assert!(sung(&harness, "Langkah kita pelan menuju pulang"));
    assert!(!sung(&harness, "Angin sore membawa kabar baru"));

    // Baris yang dinyanyikan berada di tempat yang sama, dan lirik lainnya
    // mengikuti.
    let place = |harness: &Harness, line: &str| harness.get_by_role_and_label(Role::Button, line).rect().center().y;
    let before = place(&harness, "Langkah kita pelan menuju pulang");
    harness.state_mut().setup.player.position = Duration::from_secs(61);
    harness.run();
    assert!((place(&harness, "Esok pagi kita mulai lagi") - before).abs() < 1.0);
    assert!(place(&harness, "Langkah kita pelan menuju pulang") < before - 30.0);

    // Selama jeda panjang ada tiga titik di antara barisnya.
    harness.state_mut().setup.player.position = Duration::from_secs(33);
    harness.run();
    harness.get_by_label("Jeda tanpa vokal");
    assert!(!sung(&harness, "Aku menunggu di ujung jalan itu"));

    // Geserannya sama dengan di halaman Sedang diputar.
    harness.state_mut().setup.player.position = Duration::from_secs(42);
    harness.run();
    for _ in 0..20 {
        press(&mut harness, "Tampilkan lirik setengah detik lebih cepat");
    }
    assert!(sung(&harness, "Langkah kita pelan menuju pulang"));
    press(&mut harness, "Langkah kita pelan menuju pulang");
    assert_eq!(taken(&mut harness), [Action::Seek(Duration::from_secs(40))]);
    press(&mut harness, "Kembalikan waktu lirik");
    harness.run_steps(8);
    assert!(sung(&harness, "Angin sore membawa kabar baru"));
}

#[test]
fn lyrics_screen_is_scrolled_with_the_wheel() {
    let mut harness = on_lyrics_screen(with_lyrics(), WINDOW);
    let place = |harness: &Harness| {
        harness.get_by_role_and_label(Role::Button, "Langkah kita pelan menuju pulang").rect().center().y
    };
    let before = place(&harness);
    harness.hover_at(pos2(WINDOW.x * 0.75, WINDOW.y * 0.5));
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -50.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(4);
    let scrolled = place(&harness);
    assert!((before - scrolled - 50.0).abs() < 2.0, "naik sejauh rodanya: {before} lalu {scrolled}");
    // Sesudah didiamkan beberapa detik, liriknya mengikuti lagu lagi.
    harness.run_steps(24);
    assert!((place(&harness) - before).abs() < 1.0);
    // Selama lagunya dijeda, liriknya tetap di tempat gulungannya.
    harness.state_mut().setup.player.status = Status::Paused;
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -50.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(28);
    assert!((before - place(&harness) - 50.0).abs() < 2.0);
    assert_eq!(taken(&mut harness), []);
}

/// Terang rata-rata tulisan `label`, dan seberapa tajam tepinya: beda terang
/// terbesar antara dua piksel yang bersebelahan.
#[cfg(windows)]
fn sharpness(harness: &mut Harness, label: &str) -> f32 {
    let rect = harness.get_by_label(label).rect();
    let image = harness.render().expect("bingkai bisa digambar");
    let light = |x: u32, y: u32| f32::from(image.get_pixel(x, y).0[1]);
    let (left, right) = (rect.left() as u32, rect.right() as u32);
    let (top, bottom) = (rect.top() as u32, rect.bottom() as u32);
    let steps = (top..bottom).flat_map(|y| (left..right - 1).map(move |x| (x, y)));
    steps.map(|(x, y)| (light(x + 1, y) - light(x, y)).abs()).fold(0.0, f32::max)
}

#[cfg(windows)]
#[test]
fn only_the_sung_line_is_sharp() {
    // Latarnya satu warna, supaya yang terukur hanya tulisannya.
    let settings = Settings { blurred_backdrop: false, ..Settings::default() };
    let position = Duration::from_secs(43);
    let setup = Setup {
        settings,
        lyrics: Some(Load::Ready(Some(longer_lyrics()))),
        player: Snapshot { position, ..playing(4) },
        ..Setup::default()
    };
    let mut harness = build(alat::painted(builder(WINDOW)), setup);
    harness.run();
    toggle_lyrics_screen(&mut harness);
    harness.remove_cursor();
    harness.run_steps(16);
    let (sung, next, later) =
        ("Jalan ini masih sama panjangnya", "Hanya langkahnya yang kini sendiri", "Kalau nanti kau lewat di sini");
    let sharp = [sung, next, later].map(|line| sharpness(&mut harness, line));
    assert!(sharp[0] > 120.0, "yang dinyanyikan tajam: {sharp:?}");
    assert!(sharp[1] < sharp[0] * 0.6 && sharp[2] < sharp[1], "makin jauh makin kabur: {sharp:?}");

    // Fokusnya berpindah saat baris berikutnya dinyanyikan.
    harness.state_mut().setup.player.position = Duration::from_secs(49);
    harness.run_steps(16);
    let moved = [sung, next].map(|line| sharpness(&mut harness, line));
    assert!(moved[1] > 120.0 && moved[0] < moved[1] * 0.6, "{moved:?}");

    // Selama digulung semuanya tajam, lalu kabur lagi.
    let middle = harness.get_by_label(next).rect().center();
    harness.hover_at(middle);
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -30.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    harness.run_steps(6);
    let browsed = sharpness(&mut harness, later);
    assert!(browsed > sharp[2] * 2.0, "tajam selama digulung: {browsed} {sharp:?}");
    harness.run_steps(24);
    let after = sharpness(&mut harness, later);
    assert!(after < browsed * 0.7, "kabur lagi sesudahnya: {after} {browsed}");
}

/// Banyaknya tinta tulisan gelap `label`: seberapa gelap pikselnya dibanding
/// latar di sebelah kanannya.
#[cfg(windows)]
fn ink(harness: &mut Harness, label: &str) -> f32 {
    let rect = harness.get_by_label(label).rect();
    let image = harness.render().expect("bingkai bisa digambar");
    let light = |x: u32, y: u32| f32::from(image.get_pixel(x, y).0[1]);
    let ground = light(rect.right() as u32 + 40, rect.center().y as u32);
    let rows = rect.top() as u32..rect.bottom() as u32;
    let pixels = rows.flat_map(|y| (rect.left() as u32..rect.right() as u32).map(move |x| (x, y)));
    pixels.map(|(x, y)| (ground - light(x, y)).max(0.0)).sum()
}

/// Egui mengosongkan gambar hurufnya di bingkai kedua, karena tulisan di tema
/// terang digambar dengan cara lain. Baris yang mulai terlihat di bingkai itu
/// tetap punya semua hurufnya.
#[cfg(windows)]
#[test]
fn blurred_lines_keep_all_their_letters() {
    let settings = Settings { blurred_backdrop: false, theme: "krem".to_owned(), ..Settings::default() };
    let lyrics = Some(Load::Ready(Some(made_up_lyrics())));
    let setup = Setup { route: Route::Playing, player: playing(4), lyrics, settings, ..Setup::default() };
    let mut harness = build(alat::painted(builder(WINDOW)), setup);
    let lines = ["Aku menunggu di ujung jalan itu", "Langkah kita pelan menuju pulang", "Esok pagi kita mulai lagi"];
    harness.run_steps(40);
    let first = lines.map(|line| ink(&mut harness, line));
    // Dibuka lagi sesudah lirik lain. Sekarang semua hurufnya sudah pernah
    // dibuat.
    for lyrics in [longer_lyrics(), made_up_lyrics()] {
        harness.state_mut().setup.lyrics = Some(Load::Ready(Some(lyrics)));
        harness.run_steps(40);
    }
    let again = lines.map(|line| ink(&mut harness, line));
    for (index, line) in lines.iter().enumerate() {
        let (first, again) = (first[index], again[index]);
        assert!(again > 1_000.0 && (first / again - 1.0).abs() < 0.02, "{line}: {first} {again}");
    }
}

#[cfg(windows)]
#[test]
fn letters_light_up_while_they_are_sung() {
    // Satu baris 6 detik yang katanya diketahui waktunya: separuh barisnya
    // dinyanyikan sampai detik ke-13.
    let words = [(10, 0), (11, 6), (13, 12), (14, 16)].map(|(at, from)| Word { at: Duration::from_secs(at), from });
    let line = Line {
        words: words.to_vec(),
        until: Some(Duration::from_secs(16)),
        exact: true,
        ..Line::new(Duration::from_secs(10), "Lampu kota di seberang")
    };
    let next = Line::new(Duration::from_secs(20), "Masih menyala sampai pagi");
    let found = Found { lyrics: Lyrics::Synced(paced(vec![line, next])), source: Source::Lrclib };
    let at = |seconds: f32| Snapshot { position: Duration::from_secs_f32(seconds), ..playing(4) };
    let settings = Settings { blurred_backdrop: false, ..Settings::default() };
    let setup =
        || Setup { settings: settings.clone(), lyrics: Some(Load::Ready(Some(found.clone()))), ..Setup::default() };
    // Terang tertinggi di kiri dan di kanan barisnya.
    let halves = |harness: &mut Harness, label: &str| {
        let rect = harness.get_by_label(label).rect();
        let image = harness.render().expect("bingkai bisa digambar");
        let brightest = |left: f32, right: f32| {
            let columns = (rect.left() + left * rect.width()) as u32..(rect.left() + right * rect.width()) as u32;
            let pixels = columns.flat_map(|x| (rect.top() as u32..rect.bottom() as u32).map(move |y| (x, y)));
            pixels.map(|(x, y)| image.get_pixel(x, y).0[1]).max().unwrap_or(0)
        };
        [brightest(0.02, 0.4), brightest(0.6, 0.98)]
    };
    let label = "Lampu kota di seberang";
    let player = Snapshot { status: Status::Paused, ..at(13.0) };
    let mut harness = build(alat::painted(builder(WINDOW)), Setup { player, ..setup() });
    harness.run();
    toggle_lyrics_screen(&mut harness);
    harness.remove_cursor();
    harness.run_steps(16);
    let [sung, unsung] = halves(&mut harness, label);
    assert!(sung > 240 && unsung < 170, "yang kiri sudah menyala, yang kanan belum: {sung} {unsung}");
    // Baris berikutnya yang ditunjuk terang seluruhnya, bukan baru mulai
    // dinyanyikan.
    let next = "Masih menyala sampai pagi";
    let middle = harness.get_by_label(next).rect().center();
    harness.hover_at(middle);
    harness.run_steps(5);
    let pointed = halves(&mut harness, next);
    assert!(pointed.iter().all(|light| *light > 210), "{pointed:?}");
    harness.remove_cursor();
    harness.state_mut().setup.player.position = Duration::from_secs(17);
    harness.run_steps(4);
    let [first, last] = halves(&mut harness, label);
    assert!(first > 240 && last > 240, "semuanya menyala setelah selesai: {first} {last}");

    // Begitu juga di mini player.
    let player = Snapshot { status: Status::Paused, ..at(13.0) };
    let mut harness = build(alat::painted(builder(MINI)), Setup { mini: Some(Mini::Card), player, ..setup() });
    harness.run_steps(6);
    let [sung, unsung] = halves(&mut harness, label);
    assert!(sung > 200 && unsung < 170, "{sung} {unsung}");
}

#[test]
fn lyrics_screen_shows_translations() {
    let song = songs()[4].clone();
    let mut harness = on_lyrics_screen(with_lyrics(), WINDOW);
    flip(&mut harness, "Terjemahan");
    assert_eq!(taken(&mut harness), [Action::Set(Setting::Translate(true))]);
    let settings = Settings { translate: true, translate_to: "en".to_owned(), ..Settings::default() };
    harness.state_mut().setup.settings = settings;
    harness.step();
    assert!(taken(&mut harness).contains(&Action::NeedTranslation(song)));
    let refused = "Google Terjemahan sedang menolak permintaan. Coba lagi beberapa menit lagi.";
    harness.state_mut().setup.translation = Some(Load::Failed { offline: false, detail: refused.to_owned() });
    harness.run();
    harness.get_by_label(refused);
    taken(&mut harness);
    press(&mut harness, "Coba terjemahkan lagi");
    assert_eq!(taken(&mut harness), [Action::RetryTranslation]);

    // Terjemahannya di bawah barisnya. Pembaca layar mendapat keduanya.
    harness.state_mut().setup.translation = Some(Load::Ready(made_up_translation()));
    harness.run();
    let both = "Angin sore membawa kabar baru\nThe evening wind brings news";
    assert!(is_on(&harness, Role::Button, both));
    assert!(no_source_shown(&harness));

    let (found, latin) = made_up_japanese();
    harness.state_mut().setup.lyrics = Some(Load::Ready(Some(found)));
    harness.state_mut().setup.translation = None;
    harness.state_mut().setup.latin = Some(Load::Ready(latin));
    harness.state_mut().setup.settings = Settings { latin: true, ..Settings::default() };
    harness.run();
    harness.get_by_role_and_label(Role::Button, "\u{307e}\u{3061}\u{306e}\u{3042}\u{304b}\u{308a}\nMachi no akari");
    assert!(is_on(&harness, Role::Switch, "Latin"));
}

#[test]
fn lyrics_screen_explains_missing_lyrics() {
    let all = songs();
    let mut harness = on_lyrics_screen(Setup { lyrics: None, ..with_player(playing(4)) }, WINDOW);
    harness.get_by_label("Mencari lirik");
    let wanted = Action::NeedLyrics { song: all[4].clone(), length: Some(Duration::from_millis(196_560)) };
    assert!(taken(&mut harness).contains(&wanted));

    // Tanpa lirik, sampulnya pindah ke tengah bersama judulnya.
    let title = |harness: &Harness| harness.get_by_label("Lampu Kota").rect().left();
    let aside = title(&harness);
    let plain = |lines: &[&str]| Found {
        lyrics: Lyrics::Plain(lines.iter().map(|line| (*line).to_owned()).collect()),
        source: Source::YouTube { credit: Some("Sumber: Contoh".to_owned()) },
    };
    let instrumental = Found { lyrics: Lyrics::Instrumental, source: Source::Lrclib };
    let offline = Load::Failed { offline: true, detail: "jaringan gagal".to_owned() };
    let cases = [
        (Load::Ready(None), "LRCLIB dan YouTube Music belum punya lirik lagu ini."),
        (Load::Ready(Some(instrumental)), "Lagu ini instrumental, tanpa lirik."),
        (offline, "Tidak bisa terhubung ke LRCLIB. Periksa sambungan internet, lalu coba lagi."),
    ];
    for (lyrics, text) in cases {
        harness.state_mut().setup.lyrics = Some(lyrics);
        harness.run();
        harness.get_by_label(text);
        assert!(title(&harness) > aside + 100.0, "sampulnya di tengah: {text}");
        assert!(harness.query_by_role_and_label(Role::Switch, "Terjemahan").is_none());
    }
    taken(&mut harness);
    press(&mut harness, "Coba lagi");
    assert_eq!(taken(&mut harness), [Action::RetryLyrics]);

    // Lirik tanpa waktu tampil apa adanya: tidak bisa diklik dan tidak bisa
    // digeser waktunya.
    harness.state_mut().setup.lyrics = Some(Load::Ready(Some(plain(&["Baris satu", "", "Baris dua"]))));
    harness.run();
    assert!((title(&harness) - aside).abs() < 1.0);
    harness.get_by_label("Lirik ini tanpa waktu, jadi tidak mengikuti lagu.");
    assert!(no_source_shown(&harness));
    harness.get_by_label("Baris satu");
    harness.get_by_label("Baris dua");
    assert!(harness.query_by_role_and_label(Role::Button, "Baris satu").is_none());
    assert!(harness.query_by_label("Tampilkan lirik setengah detik lebih cepat").is_none());
}

#[test]
fn lyrics_screen_fits_the_smallest_window() {
    let settings = Settings { lyrics_size: LyricsSize::Large, translate: true, latin: true, ..Settings::default() };
    let (found, latin) = made_up_japanese();
    let setup = Setup {
        settings,
        lyrics: Some(Load::Ready(Some(found))),
        latin: Some(Load::Ready(latin)),
        translation: Some(Load::Failed { offline: true, detail: "putus".to_owned() }),
        sleep: Some(SleepShown::Remaining(Duration::from_secs(754))),
        ..with_player(playing(2))
    };
    let harness = on_lyrics_screen(setup, SMALLEST);
    let window = Rect::from_min_size(Pos2::ZERO, SMALLEST);
    let buttons = [
        "Kecilkan lirik",
        "Kecilkan",
        "Besarkan",
        "Tutup",
        "Sukai lagu yang sedang diputar",
        "Menu lagu yang sedang diputar",
        "Lagu sebelumnya",
        "Jeda",
        "Lagu berikutnya",
        "Timer tidur: musik berhenti dalam 12:34",
        "Mini player",
        "Tampilkan lirik setengah detik lebih lambat",
        "Tampilkan lirik setengah detik lebih cepat",
        "Coba terjemahkan lagi",
    ];
    let mut rects: Vec<(&str, Rect)> =
        buttons.iter().map(|label| (*label, harness.get_by_role_and_label(Role::Button, label).rect())).collect();
    for label in ["Terjemahan", "Latin"] {
        rects.push((label, harness.get_by_role_and_label(Role::Switch, label).rect()));
    }
    rects.push(("volume", harness.get_by_label("Volume").rect()));
    for (index, (label, rect)) in rects.iter().enumerate() {
        assert!(window.contains_rect(*rect), "{label} keluar dari jendela: {rect:?}");
        for (other, area) in &rects[..index] {
            assert!(!rect.shrink(1.0).intersects(area.shrink(1.0)), "{label} menimpa {other}: {rect:?} {area:?}");
        }
    }
}

fn mood(title: &str, color: [u8; 3]) -> Mood {
    Mood { title: title.to_owned(), params: format!("p-{title}"), color }
}

/// Isi halaman Jelajahi karangan, dengan nama suasana yang umum.
fn made_up_explore() -> Explore {
    let names = [
        ("Bersemangat", [255, 140, 40]),
        ("Santai", [70, 160, 220]),
        ("Fokus", [120, 120, 235]),
        ("Olahraga", [235, 70, 90]),
        ("Pesta", [220, 80, 200]),
        ("Perjalanan", [240, 190, 60]),
        ("Romantis", [235, 90, 130]),
        ("Sedih", [90, 120, 180]),
        ("Tidur", [100, 90, 200]),
        ("Akustik", [170, 130, 80]),
        ("Dangdut", [240, 110, 60]),
        ("Hip hop", [200, 170, 60]),
        ("Indie dan alternatif", [90, 180, 130]),
        ("Jazz", [80, 150, 170]),
        ("Klasik", [170, 160, 140]),
        ("K-pop", [230, 100, 180]),
        ("Metal", [150, 60, 60]),
        ("Pop Indonesia", [240, 100, 100]),
        ("R&B dan soul", [140, 90, 190]),
        ("Rock", [200, 80, 50]),
    ];
    let shelves = vec![
        Shelf { title: "Album dan singel baru".to_owned(), cards: albums().into_iter().map(Card::Link).collect() },
        Shelf { title: "Tangga lagu".to_owned(), cards: playlists().into_iter().map(Card::Link).collect() },
    ];
    Explore { moods: names.map(|(title, color)| mood(title, color)).to_vec(), shelves }
}

#[test]
fn explore_lists_moods_new_releases_and_charts() {
    let explore = made_up_explore();
    let loading = Setup { route: Route::Explore, explore: Some(Load::Loading), ..Setup::default() };
    let mut harness = harness(loading);
    harness.run_steps(4);
    harness.get_by_label("Memuat Jelajahi");

    harness.state_mut().setup.explore = Some(Load::Ready(explore.clone()));
    harness.run();
    for title in ["Suasana dan jenis musik", "Album dan singel baru", "Tangga lagu"] {
        harness.get_by_label(title);
    }
    // Dua baris suasana dulu, sisanya setelah diminta.
    press(&mut harness, "Santai");
    assert!(harness.query_by_role_and_label(Role::Button, "Rock").is_none());
    press(&mut harness, "Tampilkan 20 pilihan");
    press(&mut harness, "Rock");
    assert_eq!(
        taken(&mut harness),
        [
            Action::Go(Route::Mood(explore.moods[1].clone())),
            Action::Go(Route::Mood(explore.moods.last().cloned().unwrap()))
        ]
    );

    // Halaman satu suasana.
    harness.state_mut().setup.route = Route::Mood(explore.moods[1].clone());
    harness.state_mut().setup.mood = Some(Load::Loading);
    harness.run_steps(4);
    harness.get_by_label("Memuat Santai");
    let shelf = Shelf { title: "Teman santai".to_owned(), cards: playlists().into_iter().map(Card::Link).collect() };
    harness.state_mut().setup.mood = Some(Load::Ready(vec![shelf]));
    harness.run();
    harness.get_by_label("Santai");
    press(&mut harness, "Teman Kerja, Playlist \u{2022} 62 lagu");
    assert_eq!(taken(&mut harness), [open(&playlists()[1])]);
    harness.state_mut().setup.mood = Some(Load::Ready(Vec::new()));
    harness.run();
    harness.get_by_label("YouTube belum punya playlist untuk pilihan ini.");
    harness.state_mut().setup.mood = Some(Load::Failed { offline: true, detail: "putus".to_owned() });
    harness.run();
    harness.get_by_label(OFFLINE);
    press(&mut harness, "Coba lagi");
    assert_eq!(taken(&mut harness), [Action::Retry]);

    // Suasana masih bagian dari Jelajahi, jadi tombolnya di sisi kiri
    // kembali ke sana.
    press(&mut harness, "Jelajahi");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Explore)]);
}

#[test]
fn mini_player_controls_the_song() {
    let song = songs()[4].clone();
    let lyrics = Some(Load::Ready(Some(made_up_lyrics())));
    let setup = Setup { mini: Some(Mini::Card), player: playing(4), lyrics, ..Setup::default() };
    let mut harness = harness_sized(setup, MINI);
    harness.run();
    harness.get_by_label("Lampu Kota");
    harness.get_by_label("Rana");
    harness.get_by_label("Angin sore membawa kabar baru");
    harness.get_by_label("0:42");
    harness.get_by_label("3:17");
    assert!(harness.query_by_label("Beranda").is_none(), "hanya pemutarnya yang tampil");
    press(&mut harness, "Jeda");
    press(&mut harness, "Lagu berikutnya");
    press(&mut harness, "Lagu sebelumnya");
    press(&mut harness, "Sukai lagu yang sedang diputar");
    press(&mut harness, "Kembali ke jendela besar");
    press(&mut harness, "Tutup");
    assert_eq!(
        taken(&mut harness),
        [
            Action::TogglePause,
            Action::Next,
            Action::Previous,
            Action::ToggleLike(song),
            Action::ToggleMini,
            Action::Window(WindowAction::Close)
        ]
    );
    // Batang posisi mencari, bidang kosongnya menggeser jendela.
    harness.get_by_role_and_label(Role::Slider, "Posisi lagu").click();
    harness.run();
    let actions = taken(&mut harness);
    assert!(matches!(actions.as_slice(), [Action::Seek(_)]), "{actions:?}");
    let empty = pos2(MINI.x - 24.0, 80.0);
    harness.hover_at(empty);
    harness.drag_at(empty);
    harness.step();
    harness.hover_at(empty + vec2(-30.0, 4.0));
    harness.step();
    harness.drop_at(empty + vec2(-30.0, 4.0));
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Window(WindowAction::Drag)]);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::ToggleMini]);

    // Lirik yang belum ada diminta. Tanpa baris lirik tidak ada yang diminta.
    harness.state_mut().setup.lyrics = None;
    harness.step();
    let wanted = |action: &Action| matches!(action, Action::NeedLyrics { .. });
    assert!(taken(&mut harness).iter().any(wanted));
    harness.state_mut().setup.settings.mini_lyrics = false;
    harness.set_size(vec2(MINI.x, MINI.y - 30.0));
    harness.run();
    assert!(!taken(&mut harness).iter().any(wanted));

    let mut empty = harness_sized(Setup { mini: Some(Mini::Card), ..Setup::default() }, MINI);
    empty.run();
    empty.get_by_label("Belum ada lagu yang diputar. Kembali ke jendela besar untuk memilih lagu.");
    press(&mut empty, "Kembali ke jendela besar");
    assert_eq!(taken(&mut empty), [Action::ToggleMini]);
}

#[test]
fn mini_player_buttons_are_evenly_spaced() {
    let mut harness = harness_sized(Setup { mini: Some(Mini::Card), ..with_lyrics() }, MINI);
    harness.run();
    let middle = |label: &str| harness.get_by_role_and_label(Role::Button, label).rect().center();
    let row =
        ["Sukai lagu yang sedang diputar", "Lagu sebelumnya", "Jeda", "Lagu berikutnya", "Ulang antrean"].map(middle);
    let steps: Vec<f32> = row.windows(2).map(|pair| pair[1].x - pair[0].x).collect();
    assert!(steps.iter().all(|step| (step - steps[0]).abs() < 0.6), "jaraknya sama: {steps:?}");
    assert!(row.iter().all(|button| (button.y - row[0].y).abs() < 0.6), "satu garis: {row:?}");
    // Jarak ikon pertama dari sampulnya sama dengan jarak ikon terakhir dari
    // tepi kanan, dan barisnya di tengah jendela.
    let title = harness.get_by_label("Lampu Kota").rect();
    assert!((row[0].x - title.left() - (MINI.x - 16.0 - row[4].x)).abs() < 1.0, "{title:?} {row:?}");
    let line = harness.get_by_label("Angin sore membawa kabar baru").rect();
    assert!((line.center().x - MINI.x / 2.0).abs() < 0.6);
    press(&mut harness, "Ulang antrean");
    assert_eq!(taken(&mut harness), [Action::CycleRepeat]);
}

/// Panel atas yang sudah selesai menyebutkan lagunya.
fn top_panel(setup: Setup) -> Harness {
    let mut harness = harness_sized(Setup { mini: TOP, ..setup }, CANVAS);
    harness.run_steps(24);
    harness
}

/// Menunjuk panel atas sampai tombol-tombolnya keluar.
fn open_top_panel(harness: &mut Harness) {
    harness.hover_at(pos2(CANVAS.x / 2.0, 10.0));
    harness.run_steps(16);
}

/// Mengeklik tombol di panel atas. Sesudah mengeklik, penunjuk ujinya hilang,
/// jadi panelnya dibuka lagi dulu.
fn press_in_panel(harness: &mut Harness, label: &str) {
    open_top_panel(harness);
    let at = harness.get_by_role_and_label(Role::Button, label).rect().center();
    click_in_panel(harness, at);
}

fn click_in_panel(harness: &mut Harness, at: Pos2) {
    harness.hover_at(at);
    harness.drag_at(at);
    harness.step();
    harness.drop_at(at);
    harness.step();
}

#[test]
fn top_panel_shows_its_buttons_when_pointed_at() {
    let song = songs()[4].clone();
    let mut harness = top_panel(with_player(playing(4)));
    harness.get_by_label("Lampu Kota");
    assert!(harness.query_by_label("Rana").is_none(), "judulnya saja");
    assert!(harness.query_by_role_and_label(Role::Button, "Jeda").is_none(), "tombolnya belum keluar");
    assert!(harness.query_by_label("Beranda").is_none(), "hanya panelnya yang tampil");

    open_top_panel(&mut harness);
    harness.get_by_label("Rana");
    harness.get_by_label("0:42");
    harness.get_by_label("3:17");
    for label in ["Jeda", "Lagu berikutnya", "Lagu sebelumnya", "Sukai lagu yang sedang diputar", "Ulang antrean"] {
        press_in_panel(&mut harness, label);
    }
    press_in_panel(&mut harness, "Kembali ke jendela besar");
    press_in_panel(&mut harness, "Tutup");
    assert_eq!(
        taken(&mut harness),
        [
            Action::TogglePause,
            Action::Next,
            Action::Previous,
            Action::ToggleLike(song),
            Action::CycleRepeat,
            Action::ToggleMini,
            Action::Window(WindowAction::Close)
        ]
    );
    // Nama tombolnya tidak melayang: jendelanya terlalu kecil untuk itu.
    open_top_panel(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Tutup").hover();
    harness.run_steps(8);
    assert_eq!(harness.get_all_by_label("Tutup").count(), 1);
    // Batang posisinya bisa diklik.
    let bar = harness.get_by_role_and_label(Role::Slider, "Posisi lagu").rect().center();
    click_in_panel(&mut harness, bar);
    let actions = taken(&mut harness);
    assert!(matches!(actions.as_slice(), [Action::Seek(_)]), "{actions:?}");

    // Penunjuknya pergi, dan panelnya mengecil lagi.
    harness.remove_cursor();
    harness.run_steps(16);
    assert!(harness.query_by_role_and_label(Role::Button, "Jeda").is_none());
    harness.get_by_label("Lampu Kota");
}

#[test]
fn top_panel_follows_the_pointer_along_the_edge() {
    let mut harness = top_panel(with_player(playing(4)));
    let from = pos2(CANVAS.x / 2.0, 12.0);
    harness.hover_at(from);
    harness.drag_at(from);
    harness.run_steps(2);
    for step in 1..=3 {
        harness.hover_at(from + vec2(12.0 * step as f32, 0.0));
        harness.step();
    }
    harness.drop_at(from + vec2(36.0, 0.0));
    harness.run_steps(2);
    let slides = taken(&mut harness);
    assert_eq!(slides.first(), Some(&Action::SlideMini(Slide::Start)));
    assert_eq!(slides.last(), Some(&Action::SlideMini(Slide::End)));
    assert!(slides[1..slides.len() - 1].iter().all(|slide| *slide == Action::SlideMini(Slide::Move)), "{slides:?}");
    assert!(slides.len() > 3, "{slides:?}");

    // Klik dua kali di bidang kosongnya kembali ke jendela besar.
    let mut harness = build(builder(CANVAS).with_step_dt(0.02), Setup { mini: TOP, ..with_player(playing(4)) });
    harness.run_steps(60);
    for _ in 0..2 {
        click_in_panel(&mut harness, pos2(CANVAS.x / 2.0 + 40.0, 6.0));
    }
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [Action::ToggleMini]);
}

#[test]
fn a_double_click_never_hits_a_button_that_just_appeared() {
    // Tombol tutup muncul tepat di ujung kanan panel lirik.
    let build = || {
        let setup = Setup { mini: TOP, ..with_lyrics() };
        let mut harness = build(builder(CANVAS).with_step_dt(0.02), setup);
        harness.run_steps(200);
        harness
    };
    let mut open = build();
    open_top_panel(&mut open);
    open.run_steps(30);
    let close = open.get_by_role_and_label(Role::Button, "Tutup").rect().center();

    let mut harness = build();
    harness.get_by_label("Angin sore membawa kabar baru");
    // Seperlima detik di antara kedua kliknya, seperti jari manusia.
    click_in_panel(&mut harness, close);
    harness.run_steps(8);
    click_in_panel(&mut harness, close);
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [Action::ToggleMini]);
}

#[test]
fn top_panel_tells_the_song_and_its_lyrics() {
    let mut harness = top_panel(with_lyrics());
    // Baris yang sedang dinyanyikan tepat di tengah panelnya.
    let line = harness.get_by_label("Angin sore membawa kabar baru").rect();
    assert!((line.center().x - CANVAS.x / 2.0).abs() < 0.6, "{line:?}");
    assert!(harness.query_by_label("Lampu Kota").is_none());
    // Lagu baru disebutkan dulu, dengan penyanyinya.
    harness.state_mut().setup.player = playing(0);
    harness.run_steps(6);
    harness.get_by_label("Pagi di Teras");
    harness.get_by_label("Senja Kala");
    harness.run_steps(24);
    harness.get_by_label("Angin sore membawa kabar baru");

    // Lirik yang belum ada diminta. Tanpa baris lirik tidak ada yang diminta.
    let wanted = |action: &Action| matches!(action, Action::NeedLyrics { .. });
    harness.state_mut().setup.lyrics = None;
    harness.step();
    assert!(taken(&mut harness).iter().any(wanted));
    harness.state_mut().setup.settings.mini_lyrics = false;
    harness.run_steps(16);
    taken(&mut harness);
    harness.run_steps(2);
    assert!(!taken(&mut harness).iter().any(wanted));
    harness.get_by_label("Pagi di Teras");
}

/// Lirik karangan yang barisnya tidak muat di mini player. Baris panjangnya
/// mulai pada detik 40, dan baris sesudahnya pada detik 50.
fn long_lyrics() -> Found {
    let rows = [
        (30, "Lampu kota menyala satu per satu"),
        (40, "Kalau nanti hujan turun lagi di kota ini, tunggu aku di beranda sambil menyeduh teh"),
        (50, "Esok pagi kita mulai lagi"),
    ];
    let line = |(seconds, text): (u64, &str)| Line::new(Duration::from_secs(seconds), text);
    Found { lyrics: Lyrics::Synced(paced(rows.map(line).to_vec())), source: Source::Lrclib }
}

#[test]
fn a_long_lyric_line_takes_turns() {
    // Di panel atas dan di kartu: kedua bagiannya tampil bergantian, utuh, dan
    // tepat di tengah.
    for (mini, size, room) in [(TOP, CANVAS, 312.0), (Some(Mini::Card), MINI, 360.0)] {
        let at = |seconds: f64| Snapshot { position: Duration::from_secs_f64(seconds), ..playing(4) };
        let lyrics = Some(Load::Ready(Some(long_lyrics())));
        let mut harness = harness_sized(Setup { mini, lyrics, player: at(40.1), ..Setup::default() }, size);
        harness.run_steps(24);
        let mut seen: Vec<String> = Vec::new();
        for step in 0..100 {
            harness.state_mut().setup.player = at(40.1 + f64::from(step) * 0.1);
            harness.step();
            let labels = harness.query_all_by_role(Role::Label).map(|node| (node.rect(), node.value()));
            let line = labels.filter(|(rect, _)| (rect.width() - room).abs() < 1.0).find_map(|(rect, text)| {
                assert!((rect.center().x - size.x / 2.0).abs() < 0.6, "{rect:?}");
                text
            });
            let Some(line) = line else { panic!("barisnya hilang pada langkah {step}") };
            if seen.last() != Some(&line) {
                seen.push(line);
            }
        }
        let whole = "Kalau nanti hujan turun lagi di kota ini, tunggu aku di beranda sambil menyeduh teh";
        let shown = &seen[..seen.len() - 1];
        assert!(shown.len() >= 2 && shown.join(" ") == whole, "{seen:?}");
        assert_eq!(seen.last().map(String::as_str), Some("Esok pagi kita mulai lagi"));
    }
}

#[test]
fn top_panel_without_a_song_leads_back_to_the_big_window() {
    let mut harness = harness_sized(Setup { mini: TOP, ..Setup::default() }, CANVAS);
    harness.run_steps(4);
    harness.get_by_label("Belum ada lagu");
    // Sesudah agak lama tinggal garis tipis tanpa tulisan.
    harness.run_steps(60);
    assert!(harness.query_by_label("Belum ada lagu").is_none());
    harness.hover_at(pos2(CANVAS.x / 2.0, 2.0));
    harness.run_steps(16);
    harness.get_by_label("Belum ada lagu yang diputar. Kembali ke jendela besar untuk memilih lagu.");
    press_in_panel(&mut harness, "Kembali ke jendela besar");
    assert_eq!(taken(&mut harness), [Action::ToggleMini]);
}

#[test]
fn mini_player_opens_from_the_bar_and_settings() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    press(&mut harness, "Mini player");
    open_settings(&mut harness, "Mini player");
    press(&mut harness, "Buka mini player");
    assert_eq!(taken(&mut harness), [Action::ToggleMini, Action::ToggleMini]);
    assert!(!settings_open(&harness), "dialognya tertutup bersama jendela besarnya");
}

#[test]
fn mini_player_shape_is_chosen_from_pictures() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    open_settings(&mut harness, "Mini player");
    assert!(is_on(&harness, Role::RadioButton, "Bentuk Kartu"));
    assert!(!is_on(&harness, Role::RadioButton, "Bentuk Panel atas"));
    let choose = |harness: &mut Harness, name: &str| {
        harness.get_by_role_and_label(Role::RadioButton, name).click();
        harness.run();
    };
    choose(&mut harness, "Bentuk Kartu");
    assert!(taken(&mut harness).is_empty(), "yang sudah terpilih tidak diganti");
    choose(&mut harness, "Bentuk Panel atas");
    assert_eq!(taken(&mut harness), [Action::Set(Setting::MiniLook(MiniLook::Top))]);
    harness.state_mut().setup.settings.mini_look = MiniLook::Top;
    harness.run();
    assert!(is_on(&harness, Role::RadioButton, "Bentuk Panel atas"));
    assert!(!is_on(&harness, Role::RadioButton, "Bentuk Kartu"));
}

#[test]
fn songs_change_with_control_and_arrows() {
    let mut harness = harness(with_player(playing(1)));
    harness.run();
    // Kolom cari yang sedang dipakai mengerjakan sendiri tombol panahnya.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowRight);
    harness.run();
    assert!(taken(&mut harness).is_empty());
    harness.key_press(Key::Escape);
    harness.run();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowRight);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::ArrowLeft);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Next, Action::Previous]);
}

#[test]
fn lyrics_for_a_longer_version_say_so() {
    // Lagu 3:17, baris terakhir lirik karangan ini di 4:10.
    let line = |seconds: u64, text: &str| Line::new(Duration::from_secs(seconds), text);
    let lyrics = Lyrics::Synced(vec![line(10, "Baris awal"), line(250, "Baris sesudah lagu selesai")]);
    let found = Found { lyrics, source: Source::Lrclib };
    let setup =
        Setup { route: Route::Playing, player: playing(4), lyrics: Some(Load::Ready(Some(found))), ..Setup::default() };
    let mut harness = harness(setup);
    harness.run();
    harness.get_by_label("Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah lirik.");
}

/// Alamat sampul karangan untuk kartu atau lagu bernama `name`.
fn cover_url(name: &str) -> String {
    format!("https://lh3.googleusercontent.com/{}=w120-h120-l90-rj", name.replace(' ', "-"))
}

fn with_covers(mut setup: Setup) -> Setup {
    let song_cover = |song: &mut Song| song.thumbnail = Some(cover_url(&song.video_id));
    let link_cover = |link: &mut Link| link.thumbnail = Some(cover_url(link.target.browse_id()));
    let shelf_covers = |shelves: &mut Vec<Shelf>| {
        for card in shelves.iter_mut().flat_map(|shelf| &mut shelf.cards) {
            match card {
                Card::Song(song) => song_cover(song),
                Card::Link(link) => link_cover(link),
            }
        }
    };
    if let Load::Ready(shelves) = &mut setup.home {
        shelf_covers(shelves);
    }
    if let Some(Load::Ready(explore)) = &mut setup.explore {
        shelf_covers(&mut explore.shelves);
    }
    if let Some(Load::Ready(shelves)) = &mut setup.mood {
        shelf_covers(shelves);
    }
    if let Some(Load::Ready(shelves)) = &mut setup.related {
        shelf_covers(shelves);
    }
    if let Some(search) = &mut setup.search {
        if let Load::Ready(songs) = &mut search.songs {
            songs.iter_mut().for_each(song_cover);
        }
        for links in [&mut search.albums, &mut search.artists, &mut search.playlists] {
            if let Load::Ready(links) = links {
                links.iter_mut().for_each(link_cover);
            }
        }
    }
    if let Some(Load::Ready(page)) = &mut setup.page {
        page.thumbnail = Some(cover_url(page.target.browse_id()));
        page.songs.iter_mut().for_each(song_cover);
        shelf_covers(&mut page.shelves);
    }
    setup.recent.iter_mut().for_each(link_cover);
    setup.library.liked.iter_mut().chain(&mut setup.library.history).for_each(song_cover);
    setup.library.saved.iter_mut().for_each(link_cover);
    setup.playlists.list.iter_mut().flat_map(|playlist| &mut playlist.songs).for_each(song_cover);
    setup.queue.iter_mut().for_each(song_cover);
    if let Some(song) = &mut setup.player.song {
        song_cover(song);
    }
    setup
}

/// Sampul buatan: warna datar dari palet yang dipilih nama gambarnya, dengan
/// bentuk sederhana bertepi halus. Ukurannya mengikuti yang diminta alamat
/// (`=w256-...`), jadi sampul besar tetap tajam.
fn painted(url: &str) -> Vec<u8> {
    let (name, size) = url.split_once('=').unwrap_or((url, ""));
    let side = size
        .strip_prefix('w')
        .and_then(|rest| rest.split('-').next())
        .and_then(|digits| digits.parse::<u32>().ok())
        .unwrap_or(96)
        .clamp(64, 1024);
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    let seed = hasher.finish();
    let (background, shapes) = artwork(seed);
    let mirrored = seed >> 63 == 1;
    let pixel = 1.0 / side as f32;
    let picture = image::RgbImage::from_fn(side, side, |x, y| {
        let across = (x as f32 + 0.5) * pixel;
        let point = [if mirrored { 1.0 - across } else { across }, (y as f32 + 0.5) * pixel];
        let mut rgb = background.map(f32::from);
        for (shape, color) in &shapes {
            // Bagian piksel yang tertutup bentuk, dari jarak ke tepinya.
            let cover = (0.5 - shape.distance(point) / pixel).clamp(0.0, 1.0);
            if cover > 0.0 {
                rgb = [0, 1, 2].map(|part| rgb[part] + (f32::from(color[part]) - rgb[part]) * cover);
            }
        }
        image::Rgb(rgb.map(|value| value.round() as u8))
    });
    let mut bytes = Vec::new();
    picture.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).expect("PNG bisa ditulis");
    bytes
}

/// Palet sampul buatan: latar, lalu tiga warna bentuk.
const PALETTES: [[u32; 4]; 12] = [
    [0x0E3B43, 0xF2A541, 0xE4572E, 0xF3EFE0],
    [0xF1E9DA, 0x2E294E, 0xD7263D, 0xF4A259],
    [0x1B1B3A, 0xF49CBB, 0x7A5980, 0xF7D6E0],
    [0x1F3A32, 0x8FC0A9, 0xE9D8A6, 0xC8553D],
    [0xEE6C4D, 0x293241, 0xE0FBFC, 0x98C1D9],
    [0xE9C46A, 0x264653, 0x2A9D8F, 0xF4F1DE],
    [0x3D1E3F, 0xF4845F, 0xF7B267, 0xF25C54],
    [0xA8DADC, 0x1D3557, 0xE63946, 0xF1FAEE],
    [0x606C38, 0xFEFAE0, 0xBC6C25, 0xDDA15E],
    [0x22223B, 0xC9ADA7, 0x9A8C98, 0xF2E9E4],
    [0xF5CAC3, 0x84A59D, 0xF28482, 0x2F3E46],
    [0x0B132B, 0x5BC0BE, 0x3A506B, 0xFFD166],
];

/// Bentuk di sampul buatan, dalam ukuran 0..1 dari sisi gambar.
enum Shape {
    Circle([f32; 2], f32),
    /// Pusat, jari-jari tengah, dan tebal cincin.
    Ring([f32; 2], f32, f32),
    Rect([f32; 2], [f32; 2]),
    /// Bidang di bawah gelombang `y = base + height * sin(2π(x * count + shift))`.
    Wave {
        base: f32,
        height: f32,
        count: f32,
        shift: f32,
    },
    /// Pita miring 45 derajat, dari jarak `.0` sampai `.1` diukur dari sudut kiri atas.
    Band(f32, f32),
    /// Bagian yang ada di kedua bentuk.
    Both(Box<Shape>, Box<Shape>),
}

impl Shape {
    /// Jarak dari `point` ke tepi bentuk; negatif di dalam bentuk.
    fn distance(&self, point: [f32; 2]) -> f32 {
        let [x, y] = point;
        match self {
            Shape::Circle([cx, cy], radius) => (x - cx).hypot(y - cy) - radius,
            Shape::Ring([cx, cy], radius, width) => ((x - cx).hypot(y - cy) - radius).abs() - width / 2.0,
            Shape::Rect([left, top], [right, bottom]) => {
                let out_x = (left - x).max(x - right);
                let out_y = (top - y).max(y - bottom);
                out_x.max(0.0).hypot(out_y.max(0.0)) + out_x.max(out_y).min(0.0)
            }
            Shape::Wave { base, height, count, shift } => {
                let turn = std::f32::consts::TAU * (x * count + shift);
                let slope = height * std::f32::consts::TAU * count * turn.cos();
                (base + height * turn.sin() - y) / (1.0 + slope * slope).sqrt()
            }
            Shape::Band(from, to) => {
                let along = (x + y) * std::f32::consts::FRAC_1_SQRT_2;
                (along - (from + to) / 2.0).abs() - (to - from) / 2.0
            }
            Shape::Both(first, second) => first.distance(point).max(second.distance(point)),
        }
    }
}

/// Latar dan bentuk sampul buatan untuk `seed`, digambar berurutan.
fn artwork(seed: u64) -> ([u8; 3], Vec<(Shape, [u8; 3])>) {
    let bits = |from: u32, count: u32| ((seed >> from) & ((1 << count) - 1)) as usize;
    let colors = PALETTES[bits(0, 8) % PALETTES.len()].map(|hex| {
        let [_, red, green, blue] = hex.to_be_bytes();
        [red, green, blue]
    });
    let [ground, first, second, third] = colors;
    // Geseran kecil supaya sampul dengan pola yang sama tidak kembar.
    let nudge = |from: u32| (bits(from, 4) as f32 / 15.0 - 0.5) * 0.12;
    let (dx, dy) = (nudge(12), nudge(16));
    let shapes = match bits(8, 4) % 8 {
        // Matahari di atas cakrawala.
        0 => vec![
            (Shape::Circle([0.5 + dx, 0.56 + dy], 0.25), first),
            (Shape::Rect([0.0, 0.68 + dy], [1.0, 1.0]), second),
            (Shape::Rect([0.0, 0.68 + dy], [1.0, 0.7 + dy]), third),
        ],
        // Cincin bersusun dari dekat sudut.
        1 => {
            let center = [0.28 + dx, 0.72 + dy];
            let mut shapes: Vec<_> = [(0.66, first), (0.5, second), (0.34, third)]
                .into_iter()
                .map(|(radius, color)| (Shape::Ring(center, radius, 0.1), color))
                .collect();
            shapes.push((Shape::Circle(center, 0.12), first));
            shapes
        }
        // Empat ubin, masing-masing dengan seperempat lingkaran.
        2 => (0..4u32)
            .flat_map(|tile| {
                let [left, top] = [(tile % 2) as f32 * 0.5, (tile / 2) as f32 * 0.5];
                let fill = bits(20 + tile * 2, 2);
                let mark = (fill + 1 + bits(28 + tile * 2, 1)) % 4;
                let corner = bits(36 + tile * 2, 2);
                let center = [left + 0.5 * (corner % 2) as f32, top + 0.5 * (corner / 2) as f32];
                let cell = || Shape::Rect([left, top], [left + 0.5, top + 0.5]);
                [
                    (cell(), colors[fill]),
                    (Shape::Both(Box::new(cell()), Box::new(Shape::Circle(center, 0.5))), colors[mark]),
                ]
            })
            .collect(),
        // Pita miring dan satu bulatan kecil.
        3 => vec![
            (Shape::Band(0.3 + dx, 0.52 + dx), first),
            (Shape::Band(0.66 + dx, 0.8 + dx), second),
            (Shape::Band(0.92 + dx, 0.99 + dx), third),
            (Shape::Circle([0.76, 0.24 + dy], 0.09), third),
        ],
        // Gerbang di atas lantai.
        4 => {
            let (left, right, top, bottom) = (0.27 + dx, 0.73 + dx, 0.48 + dy, 0.86);
            let middle = (left + right) / 2.0;
            let radius = (right - left) / 2.0;
            vec![
                (Shape::Rect([left, top], [right, bottom]), first),
                (Shape::Circle([middle, top], radius), first),
                (Shape::Circle([middle, top + 0.1], radius * 0.45), second),
                (Shape::Rect([0.0, bottom], [1.0, 1.0]), third),
            ]
        }
        // Setengah lingkaran dari bawah dan bulan kecil.
        5 => vec![
            (Shape::Circle([0.5 + dx, 1.02], 0.46), first),
            (Shape::Circle([0.5 + dx, 1.02], 0.3), second),
            (Shape::Circle([0.76, 0.26 + dy], 0.1), third),
        ],
        // Titik tiga kali tiga, satu kosong.
        6 => {
            let missing = bits(24, 4) % 9;
            (0..9usize)
                .filter(|dot| *dot != missing)
                .map(|dot| {
                    let center = [0.2 + 0.3 * (dot % 3) as f32, 0.2 + 0.3 * (dot / 3) as f32];
                    (Shape::Circle(center, 0.115), [first, second, third][(dot + bits(28, 2)) % 3])
                })
                .collect()
        }
        // Tiga gelombang.
        _ => {
            let shift = bits(24, 4) as f32 / 16.0;
            [(0.42, first), (0.6, second), (0.78, third)]
                .into_iter()
                .map(|(base, color)| (Shape::Wave { base: base + dy, height: 0.045, count: 1.25, shift }, color))
                .collect()
        }
    };
    (ground, shapes)
}

/// Menjalankan bingkai sampai tidak ada lagi sampul yang baru selesai dimuat.
fn settle(harness: &mut Harness) {
    let (mut last, mut calm) = (usize::MAX, 0);
    for _ in 0..600 {
        harness.step();
        let count = harness.state().images.usage().0;
        if count == last && harness.state().images.waiting() == 0 {
            calm += 1;
            if calm >= 20 {
                return;
            }
        } else {
            (last, calm) = (count, 0);
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Potongan gambar berurutan dari tampilan yang bergerak, delapan dalam satu
/// berkas, dari kiri ke kanan lalu ke bawah.
#[test]
#[ignore = "butuh folder tujuan di BFTX_MUSIK_POTRET"]
fn film() {
    const FRAME: f32 = 1.0 / 60.0;
    let folder = PathBuf::from(std::env::var("BFTX_MUSIK_POTRET").expect("isi BFTX_MUSIK_POTRET dengan folder tujuan"));
    std::fs::create_dir_all(&folder).expect("folder tujuan bisa dibuat");
    let only = std::env::var("BFTX_MUSIK_POTRET_HANYA").unwrap_or_default();
    let at = |seconds: f64| Snapshot { position: Duration::from_secs_f64(seconds), ..playing(4) };
    let fetch: Fetcher = Arc::new(|url: &str| Ok(painted(url)));
    let base = || Setup {
        home: Load::Ready(shelves()),
        recent: vec![albums()[0].clone(), artists()[3].clone()],
        lyrics: Some(Load::Ready(Some(longer_lyrics()))),
        fetch: Arc::clone(&fetch),
        player: at(47.6),
        ..Setup::default()
    };
    let area = |left: f32, top: f32, right: f32, bottom: f32| Rect::from_min_max(pos2(left, top), pos2(right, bottom));
    // Potongan yang diambil, dalam bingkai sejak mulai bergerak.
    let slow = [0, 6, 11, 16, 22, 30, 40, 56];
    let quick = [0, 2, 4, 6, 8, 10, 12, 15];
    let sung = [20, 50, 80, 110, 150, 200, 260, 320];
    let mini = [0, 6, 12, 18, 40, 90, 160, 240];
    // Panel atas baru membuka sesudah ditunjuk sebelas bingkai, dan menutup
    // sesudah ditinggal dua puluh satu bingkai.
    let (opening, closing) = ([10, 13, 15, 17, 20, 24, 29, 40], [20, 23, 25, 27, 30, 34, 39, 50]);
    let on_top = |lyrics: bool| Setup {
        mini: TOP,
        over_browser: Some(Browser::Light),
        lyrics: Some(Load::Ready(lyrics.then(longer_lyrics))),
        ..base()
    };
    let whole = area(0.0, 0.0, AROUND_TOP.x, AROUND_TOP.y);
    let scenes = [
        ("film-panel-buka", AROUND_TOP, whole, opening, on_top(false)),
        ("film-panel-tutup", AROUND_TOP, whole, closing, on_top(false)),
        (
            "film-panel-lirik-panjang",
            AROUND_TOP,
            area(60.0, 0.0, 500.0, 60.0),
            [176, 184, 190, 196, 202, 208, 216, 230],
            Setup { lyrics: Some(Load::Ready(Some(long_lyrics()))), player: at(41.2), ..on_top(true) },
        ),
        ("film-panel-lagu-baru", AROUND_TOP, whole, [0, 3, 5, 8, 12, 20, 186, 196], on_top(true)),
        ("film-layar-lirik", WINDOW, area(520.0, 56.0, 1180.0, 640.0), slow, base()),
        ("film-berjalan", WINDOW, area(520.0, 180.0, 1180.0, 420.0), sung, base()),
        ("film-tab-lirik", WINDOW, area(660.0, 60.0, 1180.0, 670.0), slow, Setup { route: Route::Playing, ..base() }),
        (
            "film-pindah-tab",
            WINDOW,
            area(660.0, 60.0, 1180.0, 400.0),
            quick,
            Setup { route: Route::Playing, queue: songs(), ..base() },
        ),
        ("film-mini", MINI, area(0.0, 0.0, 392.0, 174.0), mini, Setup { mini: Some(Mini::Card), ..base() }),
        ("film-masuk", WINDOW, area(0.0, 0.0, 1180.0, 760.0), quick, base()),
        ("film-menu-samping", WINDOW, area(0.0, 0.0, 700.0, 760.0), quick, base()),
    ];
    for (name, size, area, frames, setup) in scenes {
        if !only.is_empty() && !only.split(',').any(|start| name.starts_with(start)) {
            continue;
        }
        let builder = builder(size).with_pixels_per_point(1.25).with_step_dt(FRAME).allow_missing_glyphs();
        let mut harness = build(alat::painted(builder), with_covers(setup));
        settle(&mut harness);
        match name {
            "film-layar-lirik" | "film-berjalan" => harness.key_press_modifiers(Modifiers::COMMAND, Key::L),
            // Mini player dimulai dengan barisnya sudah lama tampil.
            _ => harness.run_steps(2),
        }
        settle(&mut harness);
        match name {
            "film-masuk" => harness.key_press_modifiers(Modifiers::COMMAND, Key::L),
            "film-menu-samping" => harness.state_mut().setup.settings.side_open = false,
            "film-pindah-tab" => harness.get_by_role_and_label(Role::Button, "Antrean").click(),
            "film-panel-buka" => harness.hover_at(pos2(size.x / 2.0, 12.0)),
            "film-panel-tutup" => {
                harness.hover_at(pos2(size.x / 2.0, 12.0));
                harness.run_steps(60);
                harness.remove_cursor();
            }
            "film-panel-lagu-baru" => {
                let mut next = songs()[6].clone();
                next.thumbnail = Some(cover_url(&next.video_id));
                harness.state_mut().setup.player.song = Some(next);
            }
            _ => {}
        }
        let crop = |image: &image::RgbaImage| {
            let [left, top] = [area.left(), area.top()].map(|side| (side * 1.25) as u32);
            let [wide, tall] = [area.width(), area.height()].map(|side| (side * 1.25) as u32);
            image::imageops::crop_imm(image, left, top, wide, tall).to_image()
        };
        let mut tiles = Vec::new();
        for frame in 0..=frames[frames.len() - 1] {
            harness.step();
            if frames.contains(&frame) {
                tiles.push(crop(&harness.render().expect("bingkai bisa digambar")));
            }
            harness.state_mut().setup.player.position += Duration::from_secs_f32(FRAME);
        }
        let (wide, tall) = tiles[0].dimensions();
        let columns = if name == "film-mini" || name.contains("panel") { 2 } else { 4 };
        let rows = tiles.len() as u32 / columns;
        let mut sheet = image::RgbaImage::new(columns * (wide + 8) - 8, rows * (tall + 8) - 8);
        for (index, tile) in tiles.iter().enumerate() {
            let (column, row) = (index as u32 % columns, index as u32 / columns);
            image::imageops::replace(&mut sheet, tile, i64::from(column * (wide + 8)), i64::from(row * (tall + 8)));
        }
        sheet.save(folder.join(format!("{name}.png"))).expect("PNG bisa disimpan");
    }
}

/// Merekam jendela uji: tiap bingkainya langsung dikirim ke ffmpeg.
struct Recorder {
    harness: Harness,
    ffmpeg: std::process::Child,
    pointer: Pos2,
}

impl Recorder {
    const RATE: u32 = 30;
    const SCALE: f32 = 1.25;

    /// Mulai merekam `harness` seluas `size` ke `target`. Penunjuknya datang
    /// dari `pointer`.
    fn start(harness: Harness, size: Vec2, target: &str, pointer: Pos2) -> Recorder {
        let [wide, tall] = [size.x, size.y].map(|side| (side * Recorder::SCALE).round() as u32);
        let shape = format!("{wide}x{tall}");
        let rate = Recorder::RATE.to_string();
        // Warnanya disamakan dengan gambar JPEG di situs.
        let filter = "crop=trunc(iw/2)*2:trunc(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv";
        let input =
            ["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &shape, "-r", &rate, "-i", "-"];
        let colors = ["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "iec61966-2-1"];
        let output =
            ["-c:v", "libx264", "-preset", "veryfast", "-crf", "10", "-pix_fmt", "yuv420p", "-movflags", "+faststart"];
        let ffmpeg = std::process::Command::new("ffmpeg")
            .args(input)
            .args(["-vf", filter])
            .args(output)
            .args(colors)
            .args(["-an", target])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg ada di PATH");
        Recorder { harness, ffmpeg, pointer }
    }

    fn frame(&mut self) {
        self.harness.step();
        let image = self.harness.render().expect("bingkai bisa digambar");
        let pipe = self.ffmpeg.stdin.as_mut().expect("ffmpeg masih menerima bingkai");
        std::io::Write::write_all(pipe, image.as_raw()).expect("ffmpeg masih menerima bingkai");
        self.harness.state_mut().setup.player.position += Duration::from_secs(1) / Recorder::RATE;
    }

    fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * Recorder::RATE as f32).round() as u32 {
            self.frame();
        }
    }

    /// Membawa penunjuknya ke tombol `label` dalam `seconds` detik.
    fn point_at(&mut self, role: Role, label: &str, seconds: f32) {
        let (from, to) = (self.pointer, self.harness.get_by_role_and_label(role, label).rect().center());
        let steps = (seconds * Recorder::RATE as f32).round() as u32;
        for step in 1..=steps {
            let along = step as f32 / steps as f32;
            let eased = along * along * (3.0 - 2.0 * along);
            self.pointer = from + (to - from) * eased;
            self.harness.hover_at(self.pointer);
            self.frame();
        }
    }

    fn click(&mut self) {
        self.harness.event(button(self.pointer, true));
        self.wait(0.1);
        self.harness.event(button(self.pointer, false));
        self.frame();
    }

    fn finish(mut self) {
        drop(self.ffmpeg.stdin.take());
        assert!(self.ffmpeg.wait().expect("ffmpeg selesai").success());
    }
}

/// Demo untuk situs dan README: memilih lagu di Beranda, membuka halamannya,
/// menyalakan terjemahan, lalu membesarkan liriknya. Bingkai pertamanya sama
/// dengan `beranda-1180.jpg`. Rekamannya masih besar; `web/gambar/demo.mp4`
/// dan `demo.webp` dikecilkan dari sana.
#[test]
#[ignore = "butuh ffmpeg dan letak berkasnya di BFTX_MUSIK_DEMO"]
fn demo() {
    let target = std::env::var("BFTX_MUSIK_DEMO").expect("isi BFTX_MUSIK_DEMO dengan letak berkas MP4");
    let rows = [
        (1.0, "Lampu kota menyala satu per satu", "The city lights come on one by one"),
        (4.4, "Aku menunggu di ujung jalan itu", "I wait at the end of that street"),
        (7.6, "Angin sore membawa kabar baru", "The evening wind brings news"),
        (10.6, "Langkah kita pelan menuju pulang", "We walk home slowly"),
        (13.8, "Esok pagi kita mulai lagi", "Tomorrow morning we start again"),
        (17.0, "Payung biru di dekat pintu", "A blue umbrella by the door"),
    ];
    let lines = rows.map(|(at, text, _)| Line::new(Duration::from_secs_f32(at), text)).to_vec();
    let lyrics = Found { lyrics: Lyrics::Synced(paced(lines)), source: Source::Lrclib };
    let meaning = rows.map(|(_, _, meaning)| Some(meaning.to_owned())).to_vec();
    let setup = with_covers(Setup {
        home: Load::Ready(shelves()),
        queue: songs(),
        recent: vec![albums()[0].clone()],
        player: playing(1),
        lyrics: Some(Load::Ready(Some(lyrics))),
        translation: Some(Load::Ready(Translation { from: "id".to_owned(), lines: meaning })),
        fetch: Arc::new(|url: &str| Ok(painted(url))),
        ..Setup::default()
    });
    let builder = builder(WINDOW)
        .with_pixels_per_point(Recorder::SCALE)
        .with_step_dt(1.0 / Recorder::RATE as f32)
        .allow_missing_glyphs();
    let mut harness = build(alat::painted(builder), setup);
    settle(&mut harness);
    press(&mut harness, "Tampilkan Senja Kala");
    settle(&mut harness);
    harness.remove_cursor();
    harness.run_steps(6);
    taken(&mut harness);

    let mut film = Recorder::start(harness, WINDOW, &target, pos2(WINDOW.x + 30.0, WINDOW.y * 0.8));
    film.wait(0.8);
    film.point_at(Role::Button, "Lampu Kota, Rana", 1.1);
    film.wait(0.2);
    film.click();
    // Lagunya mulai dari awal.
    let mut song = playing(4);
    song.position = Duration::ZERO;
    if let Some(song) = &mut song.song {
        song.thumbnail = Some(cover_url(&song.video_id));
    }
    film.harness.state_mut().setup.player = song;
    film.wait(0.4);
    film.point_at(Role::Button, "Buka Sedang diputar", 1.0);
    film.wait(0.15);
    film.click();
    film.harness.state_mut().setup.route = Route::Playing;
    film.wait(2.6);
    film.point_at(Role::Switch, "Terjemahan", 1.0);
    film.wait(0.1);
    film.click();
    film.harness.state_mut().setup.settings.translate = true;
    film.wait(2.4);
    film.point_at(Role::Button, "Besarkan lirik", 0.9);
    film.wait(0.1);
    film.click();
    film.wait(0.5);
    film.harness.remove_cursor();
    film.wait(5.2);
    film.finish();
}

#[test]
fn only_covers_on_screen_are_fetched() {
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let record = Arc::clone(&asked);
    let fetch: Fetcher = Arc::new(move |url: &str| {
        record.lock().unwrap().push(url.to_owned());
        Ok(painted(url))
    });
    let setup = with_covers(Setup { home: Load::Ready(shelves()), fetch, ..Setup::default() });
    let mut harness = harness_sized(setup, SMALLEST);
    // Spanduk yang ditunjuk tidak berganti, jadi gambarnya tidak bertambah.
    harness.hover_at(pos2(500.0, 200.0));
    settle(&mut harness);

    let asked = asked.lock().unwrap().clone();
    let all_cards: usize = shelves().iter().map(|shelf| shelf.cards.len()).sum();
    assert!(asked.len() >= 4, "sampul yang terlihat dimuat: {asked:?}");
    assert!(asked.len() < all_cards / 3, "{} dari {all_cards} sampul diminta: {asked:?}", asked.len());
    // Lagu pertama rak pertama terlihat, lagu terakhirnya tidak.
    assert!(asked.iter().any(|url| url.contains("aaaaaaaaaa1=")));
    assert!(!asked.iter().any(|url| url.contains("aaaaaaaaa11=")));
    // Yang diminta ukuran tampilnya, bukan ukuran di alamat aslinya.
    assert!(asked.iter().all(|url| url.ends_with("-l90-rj") && !url.ends_with("=w120-h120-l90-rj")), "{asked:?}");
    assert_eq!(harness.state().images.usage().0, asked.len());
}

/// Menggambar tiap keadaan ke PNG.
#[test]
#[ignore = "butuh folder tujuan di BFTX_MUSIK_POTRET"]
fn potret() {
    let folder = PathBuf::from(std::env::var("BFTX_MUSIK_POTRET").expect("isi BFTX_MUSIK_POTRET dengan folder tujuan"));
    std::fs::create_dir_all(&folder).expect("folder tujuan bisa dibuat");
    let icon = logo::icon(256);
    let picture =
        image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba).expect("ukuran ikon cocok dengan isinya");
    picture.save(folder.join("ikon.png")).expect("PNG bisa disimpan");
    let fetch: Fetcher = Arc::new(|url: &str| Ok(painted(url)));
    let base = || Setup { home: Load::Ready(shelves()), queue: songs(), fetch: Arc::clone(&fetch), ..Setup::default() };

    let mut loading = playing(4);
    loading.status = Status::Loading;
    loading.position = Duration::ZERO;
    loading.downloaded = 0.0;
    let mut cut = playing(3);
    cut.status = Status::Idle;
    cut.position = Duration::from_secs(40);
    cut.downloaded = 0.2;
    cut.trouble = Some(Trouble { kind: TroubleKind::Cut, detail: "server menjawab 403 untuk berkas audio".to_owned() });
    let mut paused_long = playing(2);
    paused_long.status = Status::Paused;
    paused_long.position = Duration::from_secs(3723);
    paused_long.duration = Some(Duration::from_secs(4521));
    paused_long.volume = 0.0;
    let mut english = playing(4);
    // Di tengah barisnya, supaya hurufnya terlihat baru menyala sebagian.
    english.position = Duration::from_millis(43_300);
    if let Some(song) = &mut english.song {
        song.title = "Evening Wind".to_owned();
    }
    let offline = Load::Failed { offline: true, detail: "jaringan gagal: tidak ada sambungan".to_owned() };
    let album = album_page();
    let artist = artist_page();
    let partial = SearchResults { albums: Load::Loading, artists: Load::Ready(Vec::new()), ..found(2) };
    let recent = vec![albums()[0].clone(), artists()[3].clone(), playlists()[2].clone(), albums()[4].clone()];
    let mut library = Library::default();
    for song in songs()[..6].iter().rev() {
        library.toggle_like(song);
    }
    for link in [albums()[1].clone(), playlists()[0].clone(), artists()[0].clone(), artists()[2].clone()] {
        library.toggle_save(&link);
    }
    for song in songs()[6..].iter().rev() {
        library.played(song);
    }

    let on_long_lyrics = |seconds: u64| Setup {
        player: Snapshot { position: Duration::from_secs(seconds), ..playing(4) },
        lyrics: Some(Load::Ready(Some(longer_lyrics()))),
        ..base()
    };
    let themed = |id: &str| Settings { theme: id.to_owned(), ..Settings::default() };
    let on_theme = |id: &str| Setup { settings: themed(id), player: playing(1), recent: recent.clone(), ..base() };

    let mut linked = songs();
    linked[1] = linked_song();
    let linked_search = SearchResults { songs: Load::Ready(linked), ..found(1) };
    let mut searched = Library::default();
    for query in ["rana", "lampu kota", "senja kala"] {
        searched.searched(query);
    }
    let suggested = ["senja", "senja kala", "senja di pelabuhan", "senja hari"].map(str::to_owned).to_vec();

    // Panel atas di atas peramban karangan.
    let on_top = |player: Snapshot, lyrics: bool| Setup {
        mini: TOP,
        over_browser: Some(Browser::Light),
        player,
        lyrics: Some(Load::Ready(lyrics.then(made_up_lyrics))),
        ..base()
    };
    let in_dark = |setup: Setup| Setup { over_browser: Some(Browser::Dark), ..setup };
    let plain =
        |setup: Setup, theme: &str| Setup { settings: Settings { blurred_backdrop: false, ..themed(theme) }, ..setup };
    let on_panel = |theme: &str| Setup {
        settings: Settings { mini_look: MiniLook::Top, ..themed(theme) },
        player: playing(1),
        ..base()
    };
    let english_at = |seconds: f64| Snapshot { position: Duration::from_secs_f64(seconds), ..playing(4) };
    let on_long_line =
        |seconds: f64| Setup { lyrics: Some(Load::Ready(Some(long_lyrics()))), ..on_top(english_at(seconds), true) };
    let paused = |index: usize| Snapshot { status: Status::Paused, ..playing(index) };

    // Lagu yang diputar di urutan ketiga daftarnya, dan sudah tersimpan.
    let on_offline = |theme: &str| Setup {
        settings: themed(theme),
        route: Route::Library,
        library: library.clone(),
        offline: offline_songs(0.35),
        player: playing(2),
        ..base()
    };
    let no_connection = || Load::Failed { offline: true, detail: "jaringan gagal: tidak ada sambungan".to_owned() };
    let on_related = |theme: &str| Setup {
        settings: themed(theme),
        route: Route::Playing,
        related: Some(Load::Ready(related())),
        offline: offline_songs(0.35),
        player: playing(4),
        ..base()
    };

    let mut own = own_playlists();
    own.create("Di jalan", &songs()[6..]);
    own.create("Pagi hari", &songs()[..3]);
    let filled = own.create("Lagu untuk menemani kerja sampai malam", &songs()).expect("namanya ada isinya");
    let on_filled = || Setup { player: playing(5), ..Setup { queue: songs(), ..on_own(own.clone(), filled) } };
    let owned = || Setup { playlists: own.clone(), player: playing(1), ..base() };
    let with_photo = || AccountState::SignedIn {
        account: Account { photo: Some(cover_url("akun")), ..made_up_account() },
        library: Load::Ready(youtube_library()),
    };

    let scenes: Vec<(&str, Vec2, Setup)> = vec![
        ("01-beranda", WINDOW, base()),
        ("02-beranda-memutar", WINDOW, Setup { player: playing(1), recent: recent.clone(), ..base() }),
        ("03-beranda-dimuat", WINDOW, Setup { home: Load::Loading, ..base() }),
        ("04-beranda-gagal", WINDOW, Setup { home: offline, player: playing(0), ..base() }),
        (
            "05-cari",
            WINDOW,
            Setup { route: Route::Search, search: Some(found(1)), can_go_back: true, player: playing(1), ..base() },
        ),
        (
            "06-cari-sebagian",
            WINDOW,
            Setup { route: Route::Search, search: Some(partial), player: loading.clone(), ..base() },
        ),
        (
            "07-album",
            WINDOW,
            Setup {
                route: Route::Page(album.target.clone()),
                page: Some(Load::Ready(album.clone())),
                can_go_back: true,
                player: playing(1),
                recent: recent.clone(),
                ..base()
            },
        ),
        (
            "08-penyanyi",
            WINDOW,
            Setup {
                route: Route::Page(artist.target.clone()),
                page: Some(Load::Ready(artist)),
                can_go_back: true,
                player: cut,
                ..base()
            },
        ),
        (
            "09-sedang-diputar",
            WINDOW,
            Setup {
                route: Route::Playing,
                player: playing(4),
                lyrics: Some(Load::Ready(Some(made_up_lyrics()))),
                ..base()
            },
        ),
        ("10-terkecil-beranda", SMALLEST, Setup { player: paused_long.clone(), ..base() }),
        (
            "11-terkecil-album",
            SMALLEST,
            Setup {
                route: Route::Page(album.target.clone()),
                page: Some(Load::Ready(album)),
                can_go_back: true,
                player: paused_long.clone(),
                ..base()
            },
        ),
        ("12-terkecil-sedang-diputar-antrean", SMALLEST, Setup { route: Route::Playing, player: playing(9), ..base() }),
        ("14-koleksi", WINDOW, Setup { route: Route::Library, library: library.clone(), player: playing(1), ..base() }),
        (
            "16-koleksi-youtube-music",
            WINDOW,
            Setup {
                route: Route::Library,
                library: library.clone(),
                account: signed_in(Load::Ready(youtube_library())),
                player: playing(1),
                ..base()
            },
        ),
        ("17-pengaturan-akun", WINDOW, Setup { player: playing(1), ..base() }),
        (
            "15-pengaturan-data",
            WINDOW,
            Setup {
                data_folder: Some(PathBuf::from("C:\\Users\\Pengguna\\AppData\\Roaming\\BFTX Musik")),
                player: Snapshot { shuffle: true, repeat: Repeat::All, ..playing(1) },
                library: library.clone(),
                ..base()
            },
        ),
        ("22-pengaturan-tema", WINDOW, Setup { player: playing(1), ..base() }),
        ("23-pengaturan-tema-terang", WINDOW, Setup { settings: themed("terang"), player: playing(1), ..base() }),
        (
            "24-pengaturan-equalizer",
            WINDOW,
            Setup {
                settings: Settings { equalizer: true, gains: PRESETS[2].1, ..Settings::default() },
                player: playing(1),
                ..base()
            },
        ),
        ("25-pengaturan-lirik", WINDOW, Setup { player: playing(1), ..base() }),
        ("26-pengaturan-pintasan", SMALLEST, Setup { player: playing(1), ..base() }),
        (
            "27-pengaturan-tentang",
            WINDOW,
            Setup { update: UpdateState::Newer("9.9.9".to_owned()), player: playing(1), ..base() },
        ),
        ("28-pengaturan-dicari", WINDOW, Setup { player: playing(1), ..base() }),
        (
            "29-jelajahi",
            WINDOW,
            Setup {
                route: Route::Explore,
                explore: Some(Load::Ready(made_up_explore())),
                player: playing(1),
                ..base()
            },
        ),
        (
            "30-suasana",
            WINDOW,
            Setup {
                route: Route::Mood(made_up_explore().moods[1].clone()),
                mood: Some(Load::Ready(made_up_explore().shelves)),
                can_go_back: true,
                player: playing(1),
                ..base()
            },
        ),
        (
            "31-lirik-terjemahan",
            WINDOW,
            Setup {
                route: Route::Playing,
                player: playing(4),
                lyrics: Some(Load::Ready(Some(made_up_lyrics()))),
                translation: Some(Load::Ready(made_up_translation())),
                settings: Settings { translate: true, translate_to: "en".to_owned(), ..Settings::default() },
                ..base()
            },
        ),
        (
            "32-lirik-latin",
            SMALLEST,
            Setup {
                route: Route::Playing,
                player: playing(4),
                lyrics: Some(Load::Ready(Some(made_up_japanese().0))),
                latin: Some(Load::Ready(made_up_japanese().1)),
                translation: Some(Load::Loading),
                settings: Settings { translate: true, latin: true, ..Settings::default() },
                ..base()
            },
        ),
        (
            "33-lirik-tanpa-latar",
            WINDOW,
            Setup {
                route: Route::Playing,
                player: playing(4),
                lyrics: Some(Load::Ready(Some(made_up_lyrics()))),
                settings: Settings { blurred_backdrop: false, ..themed("krem") },
                ..base()
            },
        ),
        (
            "34-mini",
            MINI,
            Setup {
                mini: Some(Mini::Card),
                player: playing(4),
                lyrics: Some(Load::Ready(Some(made_up_lyrics()))),
                ..base()
            },
        ),
        (
            "35-mini-terang",
            MINI,
            Setup {
                mini: Some(Mini::Card),
                player: playing(1),
                settings: Settings { blurred_backdrop: false, ..themed("terang") },
                ..base()
            },
        ),
        ("36-mini-kosong", MINI, Setup { mini: Some(Mini::Card), ..base() }),
        ("86-panel-kecil", AROUND_TOP, on_top(playing(4), false)),
        ("87-panel-lagu-baru", AROUND_TOP, on_top(playing(4), false)),
        ("88-panel-ditunjuk", AROUND_TOP, on_top(playing(4), false)),
        ("89-panel-lirik", AROUND_TOP, on_top(english_at(43.3), true)),
        ("90-panel-garis", AROUND_TOP, on_top(paused(4), false)),
        ("90-panel-lirik-panjang-awal", AROUND_TOP, on_long_line(42.0)),
        ("90-panel-lirik-panjang-akhir", AROUND_TOP, on_long_line(47.0)),
        ("90-mini-lirik-panjang", MINI, Setup { mini: Some(Mini::Card), over_browser: None, ..on_long_line(47.0) }),
        ("91-panel-panjang-lagu-baru", AROUND_TOP, on_top(playing(2), false)),
        ("92-panel-panjang-ditunjuk", AROUND_TOP, on_top(paused_long, false)),
        ("93-panel-kosong-kecil", AROUND_TOP, Setup { player: Snapshot::default(), ..on_top(playing(4), false) }),
        ("94-panel-kosong-ditunjuk", AROUND_TOP, Setup { player: Snapshot::default(), ..on_top(playing(4), false) }),
        ("95-panel-memuat-lagu-baru", AROUND_TOP, on_top(loading, false)),
        ("96-panel-terang-ditunjuk", AROUND_TOP, plain(on_top(playing(1), false), "terang")),
        ("97-panel-terang-kecil", AROUND_TOP, plain(on_top(playing(1), false), "terang")),
        ("98-panel-dijeda", AROUND_TOP, on_top(paused(1), false)),
        ("98-panel-gelap-kecil", AROUND_TOP, in_dark(on_top(playing(4), false))),
        ("98-panel-gelap-ditunjuk", AROUND_TOP, in_dark(on_top(playing(6), false))),
        ("98-panel-gelap-lirik", AROUND_TOP, in_dark(on_top(english_at(43.3), true))),
        (
            "98-panel-gelap-kosong",
            AROUND_TOP,
            in_dark(Setup { player: Snapshot::default(), ..on_top(playing(4), false) }),
        ),
        ("99-pengaturan-mini", WINDOW, Setup { player: playing(1), ..base() }),
        ("99-pengaturan-mini-terang", WINDOW, on_panel("terang")),
        ("99-pengaturan-mini-terkecil", SMALLEST, on_panel("laut")),
        ("100-offline-koleksi", WINDOW, Setup { playlists: own.clone(), ..on_offline("bftx") }),
        ("100-offline-koleksi-terang", WINDOW, on_offline("terang")),
        ("100-offline-koleksi-terkecil", SMALLEST, Setup { player: playing(1), ..on_offline("laut") }),
        ("101-offline-menu", WINDOW, on_offline("bftx")),
        ("101-offline-menu-lagu", WINDOW, on_offline("bftx")),
        ("102-offline-putus", WINDOW, Setup { route: Route::Home, home: no_connection(), ..on_offline("bftx") }),
        ("103-offline-belum", WINDOW, Setup { player: playing(9), ..on_offline("bftx") }),
        ("103-offline-menunggu", WINDOW, Setup { player: playing(0), ..on_offline("bftx") }),
        (
            "104-offline-layar-lirik",
            WINDOW,
            Setup { lyrics: Some(Load::Ready(Some(made_up_lyrics()))), player: playing(4), ..on_offline("bftx") },
        ),
        ("107-terkait", WINDOW, on_related("malam")),
        ("107-terkait-bawah", WINDOW, on_related("malam")),
        ("107-terkait-tunjuk", vec2(1500.0, 900.0), on_related("malam")),
        ("107-terkait-terkecil", SMALLEST, on_related("hitam")),
        ("107-terkait-terang", vec2(1000.0, 700.0), plain(on_related("terang"), "terang")),
        ("107-terkait-gagal", WINDOW, Setup { related: Some(no_connection()), ..on_related("malam") }),
        ("106-yang-baru", WINDOW, Setup { player: playing(1), ..base() }),
        ("106-yang-baru-terang", WINDOW, on_theme("terang")),
        ("106-yang-baru-terkecil", SMALLEST, Setup { player: playing(1), ..base() }),
        ("40-tema-terang-beranda", WINDOW, on_theme("terang")),
        ("41-tema-krem-beranda", WINDOW, on_theme("krem")),
        ("42-tema-hitam-beranda", WINDOW, on_theme("hitam")),
        ("43-tema-laut-beranda", WINDOW, on_theme("laut")),
        ("44-tema-sampul-beranda", WINDOW, on_theme("sampul")),
        ("45-tema-sakura-beranda", WINDOW, on_theme("sakura")),
        ("46-tema-hutan-beranda", WINDOW, on_theme("hutan")),
        ("47-tema-senja-beranda", WINDOW, on_theme("senja")),
        (
            "48-tema-terang-album",
            WINDOW,
            Setup {
                route: Route::Page(album_page().target),
                page: Some(Load::Ready(album_page())),
                can_go_back: true,
                ..on_theme("terang")
            },
        ),
        (
            "49-tema-terang-lirik",
            WINDOW,
            Setup { route: Route::Playing, lyrics: Some(Load::Ready(Some(made_up_lyrics()))), ..on_theme("terang") },
        ),
        (
            "50-tema-langit-jelajahi",
            WINDOW,
            Setup { route: Route::Explore, explore: Some(Load::Ready(made_up_explore())), ..on_theme("langit") },
        ),
        ("51-tema-terang-menu", WINDOW, Setup { route: Route::Search, search: Some(found(1)), ..on_theme("terang") }),
        ("13-beranda-seluruhnya", TALL, Setup { player: playing(1), recent: recent.clone(), ..base() }),
        (
            "18-menu-lagu-cari",
            WINDOW,
            Setup { route: Route::Search, search: Some(linked_search), player: playing(0), ..base() },
        ),
        (
            "19-saran-cari",
            WINDOW,
            Setup {
                library: searched,
                suggestions: Some(("senja".to_owned(), suggested)),
                player: playing(1),
                ..base()
            },
        ),
        (
            "20-timer-tidur",
            WINDOW,
            Setup { sleep: Some(SleepShown::Remaining(Duration::from_secs(754))), player: playing(1), ..base() },
        ),
        (
            "21-antrean-menu",
            WINDOW,
            Setup {
                route: Route::Playing,
                player: playing(4),
                notice: Some("Lagu ini diputar sesudah lagu yang sekarang.".to_owned()),
                ..base()
            },
        ),
        (
            "situs-lirik",
            // Sedikit lebih besar, supaya satu baris lirik muat di satu baris
            // dan tombol di bawahnya terlihat utuh.
            vec2(1140.0, 784.0),
            Setup {
                route: Route::Playing,
                player: english,
                lyrics: Some(Load::Ready(Some(made_up_english().0))),
                translation: Some(Load::Ready(made_up_english().1)),
                settings: Settings { translate: true, ..Settings::default() },
                ..base()
            },
        ),
        ("52-playlist-sendiri", WINDOW, Setup { fetch: Arc::clone(&fetch), account: with_photo(), ..on_filled() }),
        ("53-playlist-digeser", vec2(1180.0, 900.0), Setup { fetch: Arc::clone(&fetch), ..on_filled() }),
        ("54-tambah-ke-playlist", WINDOW, owned()),
        ("55-playlist-baru", WINDOW, owned()),
        ("56-hapus-playlist", WINDOW, Setup { fetch: Arc::clone(&fetch), ..on_filled() }),
        (
            "57-koleksi-playlist",
            WINDOW,
            Setup { route: Route::Library, library: library.clone(), account: with_photo(), ..owned() },
        ),
        ("58-menu-akun", WINDOW, Setup { account: with_photo(), ..owned() }),
        ("59-menu-masuk", WINDOW, owned()),
        (
            "60-terkecil-playlist-terang",
            SMALLEST,
            Setup {
                fetch: Arc::clone(&fetch),
                account: signed_in(Load::Loading),
                settings: themed("terang"),
                ..on_filled()
            },
        ),
        ("61-koleksi-kosong", WINDOW, Setup { route: Route::Library, player: playing(1), ..base() }),
        (
            "62-menu-playlist-terang",
            WINDOW,
            Setup { fetch: Arc::clone(&fetch), settings: themed("krem"), ..on_filled() },
        ),
        (
            "63-keterangan-panjang",
            vec2(900.0, 600.0),
            Setup {
                notice: Some(
                    "Masuk sebagai Nama Rekaan, tetapi akunnya tidak bisa disimpan di komputer ini. \
                     Anda perlu masuk lagi setelah aplikasi ditutup."
                        .to_owned(),
                ),
                player: playing(1),
                ..base()
            },
        ),
        (
            "64-menu-gagal-masuk",
            WINDOW,
            Setup { account: AccountState::Failed(bftx_musik_app::login::STOPPED.to_owned()), ..base() },
        ),
        ("65-layar-lirik", WINDOW, on_long_lyrics(43)),
        (
            "66-layar-lirik-terjemahan",
            vec2(1536.0, 864.0),
            Setup {
                translation: Some(Load::Ready(longer_translation())),
                settings: Settings { translate: true, translate_to: "en".to_owned(), ..Settings::default() },
                ..on_long_lyrics(43)
            },
        ),
        ("67-layar-lirik-lebar", vec2(1920.0, 1080.0), on_long_lyrics(49)),
        ("68-layar-lirik-jeda", WINDOW, on_long_lyrics(67)),
        ("69-layar-lirik-tanpa-lirik", WINDOW, Setup { lyrics: Some(Load::Ready(None)), ..on_long_lyrics(43) }),
        (
            "70-layar-lirik-terkecil",
            SMALLEST,
            Setup {
                translation: Some(Load::Ready(longer_translation())),
                settings: Settings {
                    translate: true,
                    translate_to: "en".to_owned(),
                    lyrics_size: LyricsSize::Large,
                    ..Settings::default()
                },
                player: Snapshot { position: Duration::from_secs(43), ..playing(2) },
                ..on_long_lyrics(43)
            },
        ),
        (
            "71-layar-lirik-tema-terang",
            WINDOW,
            Setup {
                settings: Settings { blurred_backdrop: false, ..themed("terang") },
                player: Snapshot { position: Duration::from_secs(43), ..playing(6) },
                ..on_long_lyrics(43)
            },
        ),
        (
            "72-layar-lirik-tanpa-waktu",
            WINDOW,
            Setup {
                lyrics: Some(Load::Ready(Some(untimed_lyrics()))),
                player: Snapshot { position: Duration::from_secs(43), ..playing(0) },
                ..on_long_lyrics(43)
            },
        ),
        ("73-layar-lirik-dicari", WINDOW, Setup { lyrics: Some(Load::Loading), ..on_long_lyrics(3) }),
        (
            "74-layar-lirik-lebar-terjemahan",
            vec2(1920.0, 1080.0),
            Setup {
                translation: Some(Load::Ready(longer_translation())),
                settings: Settings { translate: true, translate_to: "en".to_owned(), ..Settings::default() },
                player: Snapshot { position: Duration::from_secs(43), ..playing(9) },
                ..on_long_lyrics(43)
            },
        ),
        (
            "75-menu-samping-ditutup",
            WINDOW,
            Setup {
                settings: closed_menu(),
                recent: recent.clone(),
                update: UpdateState::Newer("9.9.9".to_owned()),
                player: playing(1),
                ..base()
            },
        ),
        ("76-menu-samping-dibuka", WINDOW, Setup { recent: recent.clone(), player: playing(1), ..base() }),
        ("77-menu-samping-terkecil", SMALLEST, Setup { settings: closed_menu(), player: playing(3), ..base() }),
        ("78-tema-spotify", WINDOW, on_theme("spotify")),
        ("79-tema-apple-music", WINDOW, on_theme("apple-music")),
        ("80-tema-apple-music-gelap", WINDOW, on_theme("apple-music-gelap")),
        ("81-tema-yt-music", WINDOW, on_theme("yt-music")),
        (
            "82-lirik-alat-dua-baris",
            vec2(1000.0, 700.0),
            Setup {
                route: Route::Playing,
                player: playing(4),
                lyrics: Some(Load::Ready(Some(made_up_japanese().0))),
                latin: Some(Load::Ready(made_up_japanese().1)),
                settings: Settings { latin: true, ..Settings::default() },
                ..base()
            },
        ),
        ("84-antrean-digeser", WINDOW, Setup { route: Route::Playing, player: playing(4), ..base() }),
        (
            "85-antrean-digeser-terang",
            vec2(1000.0, 700.0),
            Setup {
                route: Route::Playing,
                player: playing(4),
                settings: Settings { blurred_backdrop: false, ..themed("krem") },
                ..base()
            },
        ),
        (
            "83-lirik-tanpa-waktu",
            WINDOW,
            Setup {
                route: Route::Playing,
                player: playing(4),
                lyrics: Some(Load::Ready(Some(untimed_lyrics()))),
                ..base()
            },
        ),
        ("situs-tema", SITE, Setup { player: playing(1), ..base() }),
        ("situs-antrean", SITE, Setup { route: Route::Playing, player: playing(0), ..base() }),
        ("situs-koleksi", SITE, Setup { route: Route::Library, library, player: playing(5), ..owned() }),
    ];
    let scale = std::env::var("BFTX_MUSIK_POTRET_SKALA").ok().and_then(|text| text.parse().ok()).unwrap_or(1.0);
    // Beberapa adegan saja: awalan namanya, dipisah koma.
    let only = std::env::var("BFTX_MUSIK_POTRET_HANYA").unwrap_or_default();
    let wanted = |name: &str| only.is_empty() || only.split(',').any(|start| name.starts_with(start));
    for (name, size, setup) in scenes.into_iter().filter(|(name, ..)| wanted(name)) {
        let builder = builder(size).with_pixels_per_point(scale).allow_missing_glyphs();
        let mut harness = build(alat::painted(builder), with_covers(setup));
        harness.ctx.add_font_provider(Arc::new(egui_system_font_provider::SystemFontProvider::new()));
        // Baris yang tersusun sebelum huruf Windows dipasang disusun lagi.
        let lyrics = harness.state_mut().setup.lyrics.replace(Load::Ready(Some(longer_lyrics())));
        harness.step();
        harness.state_mut().setup.lyrics = lyrics;
        harness.state_mut().state.query = if name.contains("cari") { "senja".to_owned() } else { String::new() };
        // Spanduk yang ditunjuk tidak berganti selama sampulnya dimuat.
        harness.hover_at(pos2(size.x * 0.55, 200.0));
        settle(&mut harness);
        match name {
            "01-beranda" => hover(&mut harness, "Jalan Pulang, Senja Kala"),
            "02-beranda-memutar" => {
                press(&mut harness, "Tampilkan Senja Kala");
                // Selama ditunjuk, kartunya tidak berganti.
                harness.hover_at(pos2(size.x * 0.55, 200.0));
            }
            "05-cari" => hover(&mut harness, "Sebentar, Rana"),
            // Kartu yang ditunjuk: latarnya terang, sampulnya bercahaya, dan
            // tombol putarnya muncul.
            "13-beranda-seluruhnya" => hover(&mut harness, "Persimpangan, Album \u{2022} Dua Arah \u{2022} 2019"),
            "12-terkecil-sedang-diputar-antrean" => {
                press(&mut harness, "Antrean");
                harness.remove_cursor();
            }
            "18-menu-lagu-cari" => {
                hover(&mut harness, "Jalan Pulang, Senja Kala, Rana");
                press(&mut harness, "Menu Jalan Pulang");
                harness.get_by_role_and_label(Role::MenuItem, "Putar radio lagu ini").hover();
            }
            "19-saran-cari" => {
                harness.get_by_role(Role::TextInput).click();
                harness.run();
                harness.key_press(Key::ArrowDown);
                harness.run();
                harness.remove_cursor();
            }
            name if name.starts_with("107-") => {
                press(&mut harness, "Terkait");
                settle(&mut harness);
                harness.hover_at(pos2(size.x * 0.75, size.y * 0.6));
                if name.ends_with("bawah") {
                    harness.event(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, -640.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Wheel,
                        modifiers: Modifiers::NONE,
                    });
                    harness.run_steps(30);
                    hover(&mut harness, "Rana, 860 rb pendengar bulanan");
                } else if name.ends_with("tunjuk") {
                    hover(&mut harness, "Jalan Pulang, Senja Kala");
                } else {
                    harness.remove_cursor();
                }
            }
            "106-yang-baru" | "106-yang-baru-terang" | "106-yang-baru-terkecil" => {
                harness.state_mut().state.tell(told(name.ends_with("terkecil")));
                harness.remove_cursor();
            }
            "101-offline-menu" => {
                harness.get_by_role_and_label(Role::Button, "Tersimpan offline").click();
                harness.run_steps(6);
                harness.get_by_role_and_label(Role::MenuItem, "Hapus dari offline").hover();
            }
            "101-offline-menu-lagu" => {
                let name = "Lampu Kota, Rana";
                harness.get_by_role_and_label(Role::Button, name).hover();
                harness.run_steps(6);
                harness.get_by_role_and_label(Role::Button, "Menu Lampu Kota").click();
                harness.run_steps(6);
                harness.get_by_role_and_label(Role::MenuItem, "Hapus dari offline").hover();
            }
            "15-pengaturan-data" => open_settings(&mut harness, "Data"),
            "17-pengaturan-akun" => open_settings(&mut harness, "Akun Google"),
            "22-pengaturan-tema" => {
                open_settings(&mut harness, "Tema");
                harness.get_by_role_and_label(Role::RadioButton, "Tema Hutan").hover();
            }
            "23-pengaturan-tema-terang" => open_settings(&mut harness, "Tema"),
            "situs-tema" => {
                open_settings(&mut harness, "Tema");
                harness.remove_cursor();
            }
            "24-pengaturan-equalizer" => open_settings(&mut harness, "Equalizer"),
            "25-pengaturan-lirik" => {
                open_settings(&mut harness, "Lirik");
                press(&mut harness, "Bahasa terjemahan: Indonesia");
                harness.get_by_role_and_label(Role::MenuItem, "Inggris").hover();
            }
            "99-pengaturan-mini" | "99-pengaturan-mini-terang" | "99-pengaturan-mini-terkecil" => {
                open_settings(&mut harness, "Mini player");
                harness.remove_cursor();
            }
            "26-pengaturan-pintasan" => open_settings(&mut harness, "Pintasan"),
            "27-pengaturan-tentang" => open_settings(&mut harness, "Tentang"),
            "28-pengaturan-dicari" => {
                open_settings(&mut harness, "Mini player");
                harness.event(Event::Text("/".to_owned()));
                harness.run();
                harness.event(Event::Text("lirik".to_owned()));
                harness.run();
                hover(&mut harness, "Terjemahkan lirik, Lirik");
            }
            "29-jelajahi" => hover(&mut harness, "Fokus"),
            "52-playlist-sendiri" => hover(&mut harness, "Jalan Pulang, Senja Kala"),
            // Baris pertama diangkat dan dibawa ke antara baris ketiga dan keempat.
            "53-playlist-digeser" => {
                let from = harness.get_by_role_and_label(Role::Button, "Pagi di Teras, Senja Kala").rect().center();
                harness.hover_at(from);
                harness.drag_at(from);
                harness.step();
                harness.hover_at(from + vec2(0.0, 30.0));
                harness.step();
                harness.hover_at(from + vec2(-120.0, 62.0 * 2.4));
                harness.step();
            }
            "54-tambah-ke-playlist" => {
                hover(&mut harness, "Jalan Pulang, Senja Kala");
                press(&mut harness, "Menu Jalan Pulang");
                choose(&mut harness, "Tambah ke playlist");
                hover(&mut harness, "Pagi hari, Sudah ada di sini");
                hover(&mut harness, "Teman lari, 5 lagu, 15 menit");
            }
            "55-playlist-baru" => {
                hover(&mut harness, "Jalan Pulang, Senja Kala");
                press(&mut harness, "Menu Jalan Pulang");
                choose(&mut harness, "Tambah ke playlist");
                press(&mut harness, "Playlist baru");
                write(&mut harness, "Akhir pekan");
                harness.remove_cursor();
            }
            "56-hapus-playlist" => {
                press(&mut harness, "Ganti nama atau hapus playlist");
                choose(&mut harness, "Hapus playlist");
                harness.remove_cursor();
            }
            "57-koleksi-playlist" => hover(&mut harness, "Di jalan, 5 lagu, 19 menit"),
            "58-menu-akun" => press(&mut harness, "Akun Nama Rekaan"),
            "59-menu-masuk" | "64-menu-gagal-masuk" => press(&mut harness, "Masuk ke akun Google"),
            "62-menu-playlist-terang" => press(&mut harness, "Ganti nama atau hapus playlist"),
            "51-tema-terang-menu" => {
                hover(&mut harness, "Jalan Pulang, Senja Kala");
                press(&mut harness, "Menu Jalan Pulang");
                harness.get_by_role_and_label(Role::MenuItem, "Putar radio lagu ini").hover();
            }
            "20-timer-tidur" => press(&mut harness, "Timer tidur: musik berhenti dalam 12:34"),
            "21-antrean-menu" => {
                press(&mut harness, "Antrean");
                hover(&mut harness, "Titik Temu, Dua Arah");
                press(&mut harness, "Menu Titik Temu");
            }
            // Panel atas disebutkan dulu selama tiga detik, lalu mengecil.
            name if name.contains("panel-") => {
                harness.remove_cursor();
                let player = std::mem::replace(&mut harness.state_mut().setup.player, playing(6));
                harness.run_steps(24);
                harness.state_mut().setup.player = player;
                harness.run_steps(match name {
                    _ if name.contains("lagu-baru") => 10,
                    "90-panel-garis" => 60,
                    _ => 24,
                });
                if name.contains("ditunjuk") {
                    harness.hover_at(pos2(size.x / 2.0 - 20.0, 2.0));
                    harness.run_steps(16);
                }
            }
            // Diklik supaya kotak cari tidak menyala.
            "situs-lirik" | "situs-koleksi" => {
                press(&mut harness, if name == "situs-lirik" { "Lirik" } else { "Koleksi" });
                harness.remove_cursor();
            }
            "75-menu-samping-ditutup" | "77-menu-samping-terkecil" => {
                harness.get_by_role_and_label(Role::Button, "Jelajahi").hover();
                harness.run_steps(6);
            }
            name if name.contains("layar-lirik") => {
                toggle_lyrics_screen(&mut harness);
                harness.remove_cursor();
                harness.run_steps(16);
            }
            // Lagu di bawah yang diputar dibawa ke atasnya.
            "84-antrean-digeser" | "85-antrean-digeser-terang" => {
                press(&mut harness, "Antrean");
                let from = row(&harness, "Titik Temu, Dua Arah").center();
                let to = row(&harness, "Sebentar, Rana").center_top() + vec2(-40.0, 4.0);
                grab(&mut harness, from, to);
            }
            "82-lirik-alat-dua-baris" => {
                press(&mut harness, "Tampilkan lirik setengah detik lebih lambat");
                harness.remove_cursor();
            }
            "situs-antrean" => {
                press(&mut harness, "Antrean");
                hover(&mut harness, "Sebentar, Rana");
                press(&mut harness, "Menu Sebentar");
            }
            _ => harness.remove_cursor(),
        }
        // Sampul yang baru terlihat sesudah klik dimuat dulu. Panel atas akan
        // sudah berganti keadaan selama itu.
        if !name.contains("panel-") {
            settle(&mut harness);
        }
        if name == "02-beranda-memutar" {
            harness.remove_cursor();
            harness.run_steps(6);
        }
        let image = harness.render().expect("bingkai bisa digambar");
        image.save(folder.join(format!("{name}.png"))).expect("PNG bisa disimpan");
    }
}
