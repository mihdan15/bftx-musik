//! Isi jendela. Menggambar dari keadaan yang diberikan dan mengembalikan apa
//! yang diminta pengguna. Tidak menyentuh jaringan, perangkat suara, atau
//! jendela, jadi bisa digambar dan diuji tanpa ketiganya.
//!
//! Jendelanya tanpa bilah judul Windows. Susunannya: bilah atas dengan nama
//! aplikasi, tombol kembali dan maju, kolom cari, dan tombol jendela; sisi kiri
//! untuk berpindah halaman; lembar isi di tengah; dan bilah pemutar di bawah.
//! Pengaturan dibuka sebagai dialog di atasnya ([`crate::settings`]). Seluruh
//! jendelanya bisa diisi liriknya ([`crate::stage`]), atau mengecil menjadi
//! mini player: kartu ([`crate::mini`]) atau panel di tepi atas layar
//! ([`crate::island`]).

use std::path::Path;
use std::time::Duration;

use bftx_musik_core::equalizer::Gains;
use bftx_musik_core::lyrics::Found;
use bftx_musik_core::model::{Account, AccountLibrary, Explore, HomeMusic, Link, Mood, Page, Shelf, Song, Target};
use bftx_musik_core::news::News;
use bftx_musik_core::palette::{self, Rgb};
use bftx_musik_core::player::{Snapshot, Status, TroubleKind};
use bftx_musik_core::queue::Repeat;
use bftx_musik_core::translate::Translation;
use bftx_musik_core::update;
use egui::text::{LayoutJob, TextFormat};
use egui::{
    self, Align, Color32, CursorIcon, Event, Frame, Id, InputState, Key, Label, Layout, Margin, Modifiers, OpenUrl,
    PointerButton, Popup, Rect, RectAlign, ResizeDirection, Response, RichText, Role, Sense, Stroke, StrokeKind,
    TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::island::Island;
use crate::offline::{Kept, Offline};
use crate::paint;
use crate::parts::{self, Cx, Place};
use crate::playlists::{PlaylistId, Playlists};
use crate::roll::Roll;
use crate::settings::{self, Dialog, Section};
use crate::stage::Stage;
use crate::store::{Library, LyricsSize, MiniLook, Settings};
use crate::ticker::Ticker;
use crate::widgets::{self, Bar, ButtonLook, CoverShape, Icon};
use crate::{gerak, island, mini, news, own, pages, playing, profile, reorder, stage, theme};

/// Halaman yang bisa dibuka.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Search,
    /// Suasana dan jenis musik, rilis baru, dan tangga lagu.
    Explore,
    /// Playlist dan lagu untuk satu suasana atau jenis musik.
    Mood(Mood),
    /// Lagu yang disukai, halaman yang disimpan, dan riwayat putar.
    Library,
    /// Lagu yang sedang diputar, liriknya, dan antreannya.
    Playing,
    /// Halaman album, playlist, atau penyanyi.
    Page(Target),
    /// Playlist buatan sendiri.
    Own(PlaylistId),
}

/// Keadaan sesuatu yang diambil dari jaringan.
#[derive(Debug, Clone, PartialEq)]
pub enum Load<T> {
    Loading,
    Ready(T),
    /// `offline` benar kalau gagalnya karena tidak bisa terhubung.
    Failed {
        offline: bool,
        detail: String,
    },
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Load::Loading)
    }

    /// Kalau gagal: benar-tidaknya karena tidak bisa terhubung, dan pesan
    /// dari mesin.
    pub fn failure(&self) -> Option<(bool, &str)> {
        match self {
            Load::Failed { offline, detail } => Some((*offline, detail)),
            _ => None,
        }
    }
}

/// Keadaan akun Google di aplikasi.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum AccountState {
    #[default]
    SignedOut,
    /// Jendela masuk Google sedang terbuka.
    SigningIn,
    /// Sudah masuk di jendela itu. Akunnya sedang ditanyakan ke YouTube Music.
    Checking,
    /// Sudah masuk. `library` isi pustaka YouTube Music akun itu.
    SignedIn { account: Account, library: Load<AccountLibrary> },
    /// YouTube tidak mengenali sesi yang tersimpan. Sesinya masih disimpan,
    /// dan ditanyakan lagi sesekali.
    Expired,
    /// Masuk gagal. Isinya keterangan untuk pengguna.
    Failed(String),
}

impl AccountState {
    pub fn is_signed_in(&self) -> bool {
        matches!(self, AccountState::SignedIn { .. })
    }

    /// Jendela masuk Google bisa dibuka sekarang.
    pub fn can_sign_in(&self) -> bool {
        matches!(self, AccountState::SignedOut | AccountState::Expired | AccountState::Failed(_))
    }

    /// Ada sesi akun di komputer ini yang bisa dihapus dengan Keluar.
    pub fn can_sign_out(&self) -> bool {
        matches!(self, AccountState::SignedIn { .. } | AccountState::Expired)
    }
}

/// Hasil satu pencarian. Keempat bagiannya dimuat sendiri-sendiri.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchResults {
    /// Nomor urut pencarian. Berganti tiap pencarian baru.
    pub id: u64,
    pub query: String,
    pub songs: Load<Vec<Song>>,
    pub albums: Load<Vec<Link>>,
    pub artists: Load<Vec<Link>>,
    pub playlists: Load<Vec<Link>>,
}

impl SearchResults {
    /// Pencarian yang baru dikirim: semua bagiannya masih dimuat.
    pub fn started(id: u64, query: String) -> SearchResults {
        SearchResults {
            id,
            query,
            songs: Load::Loading,
            albums: Load::Loading,
            artists: Load::Loading,
            playlists: Load::Loading,
        }
    }
}

/// Pemeriksaan versi baru aplikasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum UpdateState {
    /// Belum diperiksa sejak aplikasi dibuka.
    #[default]
    Unknown,
    Checking,
    /// Versi yang berjalan sudah yang terbaru.
    Latest,
    /// Versi ini bisa diunduh.
    Newer(String),
    Failed,
}

/// Satu pengaturan yang diganti.
#[derive(Debug, Clone, PartialEq)]
pub enum Setting {
    /// Pengenal tema dari [`palette::THEMES`].
    Theme(&'static str),
    /// Pengenal warna dari [`palette::ACCENTS`]. Kosong untuk aksen bawaan
    /// temanya.
    Accent(Option<&'static str>),
    BlurredBackdrop(bool),
    /// Menu samping terbuka, atau tinggal ikonnya.
    SideOpen(bool),
    SideCover(bool),
    HomeMusic(HomeMusic),
    Equalizer(bool),
    /// Penguatan tiap pita. Mengubahnya juga menyalakan equalizer.
    Gains(Gains),
    Translate(bool),
    /// Kode bahasa dari [`bftx_musik_core::translate::LANGUAGES`].
    TranslateTo(&'static str),
    Latin(bool),
    LyricsSize(LyricsSize),
    MiniLook(MiniLook),
    MiniOnTop(bool),
    MiniLyrics(bool),
    CheckUpdates(bool),
}

/// Pilihan timer tidur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepChoice {
    Off,
    /// Berhenti setelah sekian menit.
    Minutes(u32),
    /// Berhenti setelah lagu yang sedang diputar selesai.
    EndOfSong,
}

/// Timer tidur yang sedang berjalan, untuk ditampilkan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepShown {
    /// Sisa waktunya.
    Remaining(Duration),
    EndOfSong,
}

/// Semua yang dibaca tampilan pada satu bingkai.
pub struct Content<'a> {
    pub route: &'a Route,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub home: &'a Load<Vec<Shelf>>,
    /// Pencarian terakhir. Kosong sebelum ada pencarian.
    pub search: Option<&'a SearchResults>,
    /// Isi halaman yang sedang dibuka, kalau `route` sebuah halaman.
    pub page: Option<&'a Load<Page>>,
    /// Isi halaman Jelajahi, kalau pernah dibuka.
    pub explore: Option<&'a Load<Explore>>,
    /// Isi halaman suasana yang sedang dibuka.
    pub mood: Option<&'a Load<Vec<Shelf>>>,
    /// Antrean pemutar dalam urutan putar.
    pub queue: &'a [Song],
    /// Halaman album, playlist, dan penyanyi yang baru dibuka, yang terbaru
    /// lebih dulu.
    pub recent: &'a [Link],
    /// Lagu disukai, halaman tersimpan, dan riwayat putar.
    pub library: &'a Library,
    /// Playlist buatan sendiri.
    pub playlists: &'a Playlists,
    /// Lagu yang disimpan untuk didengar tanpa internet.
    pub offline: &'a Offline,
    /// Lirik lagu yang sedang diputar, kalau sudah diminta.
    pub lyrics: Option<&'a Load<Option<Found>>>,
    /// Terjemahan lirik itu ke bahasa pilihan, kalau sudah diminta.
    pub translation: Option<&'a Load<Translation>>,
    /// Bacaan Latin lirik itu, kalau sudah diminta.
    pub latin: Option<&'a Load<Vec<Option<String>>>>,
    /// Yang terkait dengan lagu yang sedang diputar, kalau sudah diminta.
    pub related: Option<&'a Load<Vec<Shelf>>>,
    pub settings: &'a Settings,
    /// Pintasan menu Start sedang dipakai.
    pub start_menu: bool,
    /// Folder tempat pengaturan dan koleksi disimpan, kalau ada.
    pub data_folder: Option<&'a Path>,
    /// Saran pencarian YouTube Music: teks yang dimintai saran dan sarannya.
    pub suggestions: Option<&'a (String, Vec<String>)>,
    /// Timer tidur yang sedang berjalan.
    pub sleep: Option<SleepShown>,
    /// Keterangan singkat di atas bilah pemutar, misalnya setelah lagu masuk
    /// antrean.
    pub notice: Option<&'a str>,
    /// Akun Google dan pustaka YouTube Music-nya.
    pub account: &'a AccountState,
    pub update: &'a UpdateState,
    /// Mini player yang menggantikan jendela besarnya.
    pub mini: Option<Mini>,
    pub player: &'a Snapshot,
    /// Gambar lagu yang sedang diputar: sampul albumnya, atau gambar lagunya
    /// sendiri kalau albumnya tidak ketemu.
    pub cover: Option<&'a str>,
}

/// Yang diminta pengguna pada satu bingkai.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Go(Route),
    Back,
    Forward,
    Search(String),
    /// Ganti antrean dengan `songs` dan putar lagu ke-`index`, dihitung dari 0.
    Play {
        songs: Vec<Song>,
        index: usize,
    },
    /// Mulai memuat lagu ini tanpa memutarnya: tombol tetikus baru ditekan di
    /// atasnya.
    Prepare(Song),
    /// Putar lagu-lagu halaman album, playlist, atau penyanyi dari lagu
    /// pertamanya. Halamannya dimuat dulu kalau belum ada.
    PlayTarget(Target),
    /// Nyalakan acak, lalu putar `songs` dari lagu mana saja.
    PlayShuffled(Vec<Song>),
    /// Putar lagu ke-`index` di antrean sekarang, tanpa mengganti antreannya.
    JumpTo(usize),
    TogglePause,
    Next,
    Previous,
    Seek(Duration),
    SetVolume(f32),
    /// Acak antrean, atau kembalikan urutan aslinya.
    ToggleShuffle,
    /// Ganti cara mengulang: mati, semua, satu lagu.
    CycleRepeat,
    SetAutoplay(bool),
    SetNormalize(bool),
    SetCloseToTray(bool),
    /// Pasang atau hapus pintasan BFTX Musik di menu Start.
    SetStartMenu(bool),
    /// Ganti pengaturan lain.
    Set(Setting),
    /// Kecilkan jendela menjadi mini player, atau besarkan lagi.
    ToggleMini,
    /// Panel atas digeser di sepanjang tepi atas layar.
    SlideMini(Slide),
    /// Cari versi baru aplikasi sekarang.
    CheckUpdate,
    /// Tampilkan yang baru di versi ini. Diambil [`draw`], seperti
    /// [`Action::AskPlaylist`].
    ShowNews,
    /// Buka folder data di Explorer.
    OpenDataFolder,
    /// Sukai lagu yang belum disukai, atau sebaliknya.
    ToggleLike(Song),
    /// Simpan lagu ini untuk didengar tanpa internet.
    KeepOffline(Song),
    /// Hapus lagu ini dari lagu offline, atau batal menyimpannya.
    DropOffline(String),
    /// Simpan halaman ke Koleksi, atau keluarkan dari sana.
    ToggleSave(Link),
    /// Kosongkan riwayat putar.
    ClearHistory,
    /// Buka dialog playlist. Diambil [`draw`], jadi tidak pernah sampai ke
    /// aplikasinya.
    AskPlaylist(own::Ask),
    /// Buat playlist berisi `songs`.
    CreatePlaylist {
        name: String,
        songs: Vec<Song>,
    },
    RenamePlaylist {
        id: PlaylistId,
        name: String,
    },
    DeletePlaylist(PlaylistId),
    AddToPlaylist {
        id: PlaylistId,
        songs: Vec<Song>,
    },
    /// Keluarkan lagu ke-`index` dari playlist, kalau lagunya masih `video_id`.
    RemoveFromPlaylist {
        id: PlaylistId,
        index: usize,
        video_id: String,
    },
    /// Pindahkan lagu ke-`from` supaya menjadi lagu ke-`to`.
    MoveInPlaylist {
        id: PlaylistId,
        from: usize,
        to: usize,
    },
    /// Putar lagu ini sesudah lagu yang sedang diputar.
    PlayNext(Song),
    /// Tambahkan lagu ini di belakang antrean.
    Enqueue(Song),
    /// Pindahkan lagu ke-`from` di antrean supaya menjadi lagu ke-`to`.
    MoveInQueue {
        from: usize,
        to: usize,
    },
    /// Hapus lagu ke-`n` dalam urutan putar dari antrean.
    RemoveFromQueue(usize),
    /// Hapus semua lagu sesudah lagu yang sedang diputar.
    ClearUpcoming,
    /// Putar radio lagu ini: lagu itu, lalu lagu-lagu serupa.
    StartRadio(Song),
    /// Minta saran pencarian untuk teks yang sedang diketik.
    Suggest(String),
    /// Kosongkan riwayat pencarian.
    ClearSearches,
    /// Pasang atau matikan timer tidur.
    Sleep(SleepChoice),
    /// Tampilkan keterangan singkat di atas bilah pemutar.
    Notify(String),
    /// Buka jendela masuk Google.
    SignIn,
    /// Keluar dari akun Google: sesinya dihapus dari komputer ini.
    SignOut,
    /// Minta lirik lagu yang sedang diputar. `length` panjang lagu dari
    /// pemutar, kalau sudah diketahui.
    NeedLyrics {
        song: Song,
        length: Option<Duration>,
    },
    /// Minta terjemahan lirik lagu ini.
    NeedTranslation(Song),
    /// Minta bacaan Latin lirik lagu ini.
    NeedLatin(Song),
    /// Minta lagi lirik lagu ini, yang tadi gagal dimuat.
    RetryLyrics,
    /// Minta lagi terjemahan dan bacaan Latin yang gagal dimuat.
    RetryTranslation,
    /// Minta yang terkait dengan lagu ini.
    NeedRelated(Song),
    /// Minta lagi yang terkait dengan lagu ini, yang tadi gagal dimuat.
    RetryRelated,
    /// Muat ulang isi halaman yang sedang dibuka.
    Retry,
    Window(WindowAction),
}

/// Mini player yang sedang dipakai.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mini {
    /// Jendelanya sendiri, yang mengecil menjadi kartu.
    Card,
    /// Panel di tepi atas layar, di jendela seluas [`island::CANVAS`].
    Top {
        /// Jarak tempat panelnya dari tengah jendelanya, dalam titik.
        lean: f32,
        /// Panelnya perlu menyingkir ke balik tepi atas layar.
        aside: bool,
    },
}

/// Panel atas yang sedang digeser. Letaknya mengikuti penunjuk di layar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slide {
    Start,
    Move,
    End,
}

/// Yang diminta dari jendela. Bilah judul Windows tidak dipakai, jadi
/// tombol, geser, dan ubah ukuran jendela dikerjakan aplikasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    /// Mulai menggeser jendela dengan tetikus.
    Drag,
    /// Mulai mengubah ukuran jendela dari tepi atau sudutnya.
    Resize(ResizeDirection),
}

/// Keadaan tampilan yang bertahan antar bingkai.
pub struct ViewState {
    /// Isi kolom pencarian.
    pub query: String,
    /// Kolom pencarian minta fokus pada bingkai berikutnya.
    focus_search: bool,
    /// Posisi yang baru dipilih di batang posisi dan saat memilihnya. Dipakai
    /// sampai pemutar melaporkan posisi itu, supaya batang tidak melompat
    /// balik sesaat.
    seek_sent: Option<(f32, f64)>,
    /// Volume terakhir yang dikirim selagi batang volume digeser.
    volume_sent: Option<f32>,
    /// Pencarian yang daftar lagunya sudah diminta tampil seluruhnya.
    pub(crate) all_songs_for: Option<u64>,
    /// Dialog Pengaturan, kalau sedang terbuka, dan bagian yang terakhir
    /// dilihat di sana.
    pub(crate) settings: Option<Dialog>,
    pub(crate) settings_section: Section,
    /// Dialog playlist, kalau sedang terbuka.
    pub(crate) playlist: Option<own::Dialog>,
    /// Dialog Yang baru, kalau sedang terbuka.
    pub(crate) news: Option<news::Dialog>,
    /// Lagu di playlist sendiri atau di antrean yang sedang digeser ke urutan
    /// lain.
    pub(crate) moving: Option<reorder::Moving>,
    /// Warna sampul terakhir, untuk tema yang mengikuti sampul. Dipakai terus
    /// sampai warna sampul lagu berikutnya diketahui.
    cover_color: Option<Rgb>,
    /// Kartu yang sedang tampil di spanduk beranda.
    pub(crate) banner: pages::Banner,
    /// Yang tampil di samping sampul di halaman Sedang diputar.
    pub(crate) beside: playing::Beside,
    /// Semua suasana di halaman Jelajahi tampil.
    pub(crate) all_moods: bool,
    /// Lagu offline, lagu disukai, dan riwayat putar di halaman Koleksi tampil
    /// seluruhnya.
    pub(crate) all_offline: bool,
    pub(crate) all_liked: bool,
    pub(crate) all_history: bool,
    /// Riwayat YouTube Music di halaman Koleksi tampil seluruhnya.
    pub(crate) all_youtube_history: bool,
    /// Gulungan lirik di halaman Sedang diputar.
    pub(crate) roll: Roll,
    /// Geseran lirik bertimer untuk satu lagu, dalam sepersepuluh detik:
    /// positif berarti baris tampil lebih cepat. Hilang saat lagunya berganti.
    pub(crate) lyrics_shift: Option<(String, i32)>,
    /// Fokus kolom cari yang berikutnya datang dari jendela yang baru dibuka,
    /// jadi daftar saran belum perlu dibuka.
    quiet_focus: bool,
    /// Daftar saran di bawah kolom cari sedang dibuka. Dibuka saat kolomnya
    /// diklik, diketik, atau dipanggil dengan Ctrl+F.
    suggest_open: bool,
    /// Saran di bawah kolom cari yang dipilih dengan tombol panah.
    suggest_pick: Option<usize>,
    /// Letak daftar saran pada bingkai sebelumnya. Klik yang dilepas di
    /// atasnya tetap sampai ke daftar walaupun kolom cari sudah kehilangan
    /// fokus.
    suggest_rect: Option<Rect>,
    /// Halaman yang terakhir digambar dan kapan ia mulai tampil, supaya
    /// halaman baru memudar masuk.
    pub(crate) page_shown: Option<(Route, f64)>,
    /// Keterangan singkat yang sedang tampil: teksnya, kapan ia muncul, dan
    /// kapan ia mulai hilang.
    notice_shown: Option<(String, f64, Option<f64>)>,
    /// Lagu di bilah pemutar dan kapan ia mulai tampil, supaya lagu yang
    /// berganti memudar masuk.
    bar_song: Option<(String, f64)>,
    /// Baris lirik di mini player.
    pub(crate) ticker: Ticker,
    /// Panel atas, selama dipakai.
    pub(crate) island: Island,
    /// Layar lirik, kalau sedang terbuka.
    pub(crate) stage: Option<Stage>,
    /// Kapan isi di samping sampul halaman Sedang diputar terakhir berganti,
    /// dan apakah tab yang baru ada di kanan tab sebelumnya.
    pub(crate) beside_since: f64,
    pub(crate) beside_from_right: bool,
    /// Kapan daftar saran terakhir dibuka.
    suggest_since: f64,
    /// Letak sorotan tombol halaman di sisi kiri, supaya sorotan yang hilang
    /// memudar di tempat terakhirnya.
    side_mark: Option<Rect>,
}

impl Default for ViewState {
    fn default() -> ViewState {
        ViewState {
            query: String::new(),
            focus_search: true,
            seek_sent: None,
            volume_sent: None,
            all_songs_for: None,
            settings: None,
            settings_section: Section::default(),
            playlist: None,
            news: None,
            moving: None,
            cover_color: None,
            banner: pages::Banner::default(),
            beside: playing::Beside::default(),
            all_moods: false,
            all_offline: false,
            all_liked: false,
            all_history: false,
            all_youtube_history: false,
            roll: Roll::default(),
            lyrics_shift: None,
            quiet_focus: true,
            suggest_open: false,
            suggest_pick: None,
            suggest_rect: None,
            page_shown: None,
            notice_shown: None,
            bar_song: None,
            ticker: Ticker::default(),
            island: Island::default(),
            stage: None,
            beside_since: f64::NEG_INFINITY,
            beside_from_right: false,
            suggest_since: f64::NEG_INFINITY,
            side_mark: None,
        }
    }
}

/// Posisi lagu yang ditampilkan batang posisi, dan yang baru dipilih di sana.
pub(crate) struct Sought {
    pub shown: Duration,
    pub chosen: Option<Duration>,
}

impl ViewState {
    /// Menampilkan yang baru sejak versi yang terakhir dibuka, kalau ada.
    pub fn tell(&mut self, told: Vec<News>) {
        self.news = news::Dialog::new(told);
    }

    /// Melepas yang hanya dibutuhkan untuk menggambar, selama jendelanya tidak
    /// tampil.
    pub(crate) fn rest(&mut self) {
        self.roll = Roll::default();
        if let Some(stage) = &mut self.stage {
            stage.rest();
        }
    }

    fn open_settings(&mut self) {
        self.open_settings_at(self.settings_section);
    }

    /// Membuka Pengaturan di bagian `section`.
    pub(crate) fn open_settings_at(&mut self, section: Section) {
        self.settings = Some(Dialog::new(section));
    }

    /// Batang posisi lagu di `rect`. Posisi yang baru dipilih ditampilkan
    /// sampai pemutar menyusul, supaya batangnya tidak melompat balik sesaat.
    pub(crate) fn seek_bar(&mut self, ui: &mut Ui, player: &Snapshot, rect: Rect, id: Id) -> Sought {
        let length = player.duration.filter(|length| !length.is_zero());
        let now = ui.input(|input| input.time);
        let reported = match length {
            Some(length) => (player.position.as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0),
            None => 0.0,
        };
        let waiting = |(value, sent): &(f32, f64)| now - sent < SEEK_GRACE && (value - reported).abs() > 0.01;
        self.seek_sent = self.seek_sent.filter(waiting);
        let bar = Bar {
            id,
            label: "Posisi lagu",
            value: self.seek_sent.map_or(reported, |(value, _)| value),
            buffered: Some(player.downloaded),
            step: length.map_or(0.0, |length| SEEK_STEP.as_secs_f32() / length.as_secs_f32()),
            enabled: matches!(player.status, Status::Playing | Status::Paused) && length.is_some(),
        }
        .show(ui, rect);
        let mut chosen = None;
        if let (Some(value), Some(length)) = (bar.chosen, length) {
            self.seek_sent = Some((value, now));
            chosen = Some(length.mul_f32(value));
        }
        let shown = match (bar.held.or(self.seek_sent.map(|(value, _)| value)), length) {
            (Some(value), Some(length)) => length.mul_f32(value),
            _ => player.position,
        };
        Sought { shown, chosen }
    }
}

/// Berapa lama posisi pilihan pengguna ditampilkan sambil menunggu pemutar.
const SEEK_GRACE: f64 = 0.4;
/// Langkah tombol panah di batang posisi.
const SEEK_STEP: Duration = Duration::from_secs(5);

const SEARCH_HINT: &str = "Cari lagu, album, atau penyanyi";

pub(crate) const TOP_HEIGHT: f32 = 56.0;
/// Lebar menu samping, dan lebarnya selama ditutup. Ikon-ikonnya tetap di
/// tempat yang sama.
const SIDE_WIDTH: f32 = 232.0;
const SIDE_CLOSED: f32 = 77.0;
const SIDE_MARGIN: Margin = Margin { left: 12, right: 14, top: 4, bottom: 12 };
/// Jarak tengah ikon di menu samping dari tepi kiri jendela.
const SIDE_ICONS: f32 = 37.5;
/// Lama menu sampingnya melebar atau menyempit.
const SIDE_TIME: f32 = 0.22;
pub(crate) const BAR_HEIGHT: f32 = 88.0;
/// Jarak lembar isi dari tepi kanan jendela dan dari bilah pemutar.
const SHEET_MARGIN: i8 = 8;
const SHEET_RADIUS: u8 = 18;
/// Tebal tepi jendela yang bisa ditarik untuk mengubah ukuran.
const EDGE: f32 = 5.0;
/// Ukuran tiap tombol jendela di pojok kanan atas.
const WINDOW_BUTTON: Vec2 = vec2(46.0, 40.0);

/// Menggambar seluruh jendela.
pub fn draw(ui: &mut Ui, state: &mut ViewState, images: &mut Images, content: &Content<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    let window = ui.max_rect();
    follow_theme(ui, state, images, content);
    shortcuts(ui, state, content, &mut actions);
    match content.mini {
        Some(Mini::Top { lean, aside }) => {
            state.stage = None;
            island::draw(ui, state, images, content, island::Spot { lean, aside }, &mut actions);
            return actions;
        }
        Some(Mini::Card) => {
            state.stage = None;
            mini::draw(ui, state, images, content, &mut actions);
            return actions;
        }
        // Lain kali panelnya muncul dari balik tepi atas layar lagi.
        None => state.island = Island::default(),
    }
    if content.player.song.is_none() {
        stage::close(state);
    }
    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
    if state.stage.is_some() {
        state.roll = Roll::default();
        stage::draw(ui, state, images, content, &mut actions);
    } else {
        ordinary(ui, state, images, content, maximized, &mut actions);
    }

    if !maximized {
        resize_edges(ui, window, &mut actions);
    }
    settings::show(ui.ctx(), window, state, images, content, &mut actions);
    if let Some(Action::AskPlaylist(ask)) =
        actions.extract_if(.., |action| matches!(action, Action::AskPlaylist(_))).last()
    {
        state.playlist = Some(own::Dialog::new(ask, content.playlists));
    }
    own::show_dialog(ui.ctx(), state, images, content.playlists, &mut actions);
    if actions.extract_if(.., |action| *action == Action::ShowNews).count() > 0 {
        state.tell(news::latest().into_iter().collect());
    }
    news::show(ui.ctx(), state, &actions);
    // Halaman yang dibuka dari layar lirik tampil di jendela biasa.
    if actions.iter().any(|action| matches!(action, Action::Go(_))) {
        stage::close(state);
    }
    notice_pill(ui, state, window, content.notice, content.player.song.is_some());
    actions
}

/// Isi jendela biasa: bilah pemutar, bilah atas, sisi kiri, dan halaman yang
/// sedang dibuka.
fn ordinary(
    ui: &mut Ui,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    maximized: bool,
    actions: &mut Vec<Action>,
) {
    if *content.route != Route::Playing {
        state.roll = Roll::default();
    }
    // Bilah pemutar dipasang lebih dulu supaya membentang selebar jendela.
    if content.player.song.is_some() {
        egui::Panel::bottom("pemutar")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(BAR_HEIGHT)
            .frame(Frame::new().fill(theme::bg()))
            .show(ui, |ui| player_bar(ui, state, images, content, false, actions));
    }

    egui::Panel::top("atas")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(TOP_HEIGHT)
        .frame(Frame::new().fill(theme::bg()))
        .show(ui, |ui| top_bar(ui, state, images, content, maximized, actions));

    let time = if gerak::enabled() { SIDE_TIME } else { 0.0 };
    let id = Id::unique("menu-samping-terbuka");
    let open = ui.ctx().animate_bool_with_time(id, content.settings.side_open, time);
    if open > 0.0 && open < 1.0 {
        images.hold();
    }
    let open = open * open * (3.0 - 2.0 * open);
    egui::Panel::left("sisi")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(egui::lerp(SIDE_CLOSED..=SIDE_WIDTH, open))
        .frame(Frame::new().fill(theme::bg()).inner_margin(SIDE_MARGIN))
        .show(ui, |ui| sidebar(ui, state, images, content, open, actions));

    let margin = Margin { left: 0, right: SHEET_MARGIN, top: 0, bottom: SHEET_MARGIN };
    egui::CentralPanel::default().frame(Frame::new().fill(theme::bg()).inner_margin(margin)).show(ui, |ui| {
        let sheet = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(sheet, SHEET_RADIUS, theme::panel());

        // Halaman baru memudar masuk sambil naik sedikit.
        let now = gerak::now(ui);
        if state.page_shown.as_ref().is_none_or(|(route, _)| route != content.route) {
            state.page_shown = Some((content.route.clone(), now));
        }
        let since = state.page_shown.as_ref().map_or(now, |(_, since)| *since);
        let shown = gerak::progress(ui.ctx(), since, gerak::PAGE);
        let lifted = sheet.translate(vec2(0.0, (1.0 - shown) * 14.0));
        let builder = UiBuilder::new().max_rect(lifted).layout(Layout::top_down(Align::Min));
        let mut page = ui.new_child(builder.ui_stack_info(theme::on_fill(theme::panel())));
        page.set_clip_rect(sheet);
        page.set_opacity(shown);
        let mut cx = Cx {
            images,
            player: content.player,
            library: content.library,
            playlists: content.playlists,
            offline: content.offline,
            actions,
        };
        pages::show(&mut page, state, &mut cx, content);
    });
}

/// Memakai warna tema pilihan. Tema yang mengikuti sampul memakai warna
/// sampul lagu yang diputar.
fn follow_theme(ui: &Ui, state: &mut ViewState, images: &Images, content: &Content<'_>) {
    if let Some(color) = content.cover.and_then(|url| images.color(url)) {
        state.cover_color = Some([color.r(), color.g(), color.b()]);
    }
    let settings = content.settings;
    let target = palette::resolve(&settings.theme, settings.accent.as_deref(), state.cover_color);
    theme::follow(ui.ctx(), target);
}

/// Tombol papan ketik dan tetikus yang berlaku di seluruh jendela.
fn shortcuts(ui: &Ui, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::M)) {
        actions.push(Action::ToggleMini);
    }
    // Halaman di belakang dialog tidak ikut berpindah.
    let behind = state.settings.is_some() || state.playlist.is_some() || state.news.is_some();
    if content.mini.is_none() && !behind {
        // Esc yang menutup menu tidak ikut menutup layar liriknya.
        let menu = Popup::is_any_open(ui.ctx());
        let (lyrics, leave) = ui.input_mut(|input| {
            let lyrics = pressed_once(input, Modifiers::COMMAND, Key::L);
            let leave = state.stage.is_some() && !menu && pressed_once(input, Modifiers::NONE, Key::Escape);
            (lyrics, leave)
        });
        if lyrics && content.player.song.is_some() {
            stage::toggle(state, ui);
        } else if leave {
            stage::close(state);
        }
        if state.stage.is_none() && ui.input_mut(|input| pressed_once(input, Modifiers::COMMAND, Key::B)) {
            actions.push(Action::Set(Setting::SideOpen(!content.settings.side_open)));
        }
        let (back, forward, find, settings) = ui.input_mut(|input| {
            let back =
                input.pointer.button_pressed(PointerButton::Extra1) | input.consume_key(Modifiers::ALT, Key::ArrowLeft);
            let forward = input.pointer.button_pressed(PointerButton::Extra2)
                | input.consume_key(Modifiers::ALT, Key::ArrowRight);
            let find = input.consume_key(Modifiers::COMMAND, Key::F);
            (back, forward, find, input.consume_key(Modifiers::COMMAND, Key::Comma))
        });
        if back && state.stage.is_some() {
            stage::close(state);
        } else if back && content.can_go_back {
            actions.push(Action::Back);
        }
        if forward && content.can_go_forward && state.stage.is_none() {
            actions.push(Action::Forward);
        }
        if find {
            stage::close(state);
            state.focus_search = true;
        }
        if settings {
            state.open_settings();
        }
    }

    // Spasi menjeda dan melanjutkan, dan Ctrl dengan panah berpindah lagu,
    // selama tidak ada kendali yang sedang memakai papan ketik (misalnya
    // kolom cari).
    let player = content.player;
    if player.song.is_none() || ui.memory(|memory| memory.focused().is_some()) {
        return;
    }
    let (pause, next, previous) = ui.input_mut(|input| {
        let next = input.consume_key(Modifiers::COMMAND, Key::ArrowRight);
        (input.key_pressed(Key::Space), next, input.consume_key(Modifiers::COMMAND, Key::ArrowLeft))
    });
    if pause && player.status != Status::Loading {
        actions.push(Action::TogglePause);
    }
    if next && player.has_next() {
        actions.push(Action::Next);
    }
    if previous {
        actions.push(Action::Previous);
    }
}

/// Benar kalau tombolnya baru ditekan pada bingkai ini. Selama tombolnya
/// ditahan, tekanan ulangannya dilewati.
fn pressed_once(input: &mut InputState, modifiers: Modifiers, wanted: Key) -> bool {
    let fresh = input
        .events
        .iter()
        .any(|event| matches!(event, Event::Key { key, pressed: true, repeat: false, .. } if *key == wanted));
    input.consume_key(modifiers, wanted) && fresh
}

/// Bilah atas: nama aplikasi, kembali dan maju, kolom cari, akun Google, dan
/// tombol jendela. Bidang kosongnya menggeser jendela, dan klik dua kali
/// padanya membesarkan atau memulihkan jendela.
fn top_bar(
    ui: &mut Ui,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    maximized: bool,
    actions: &mut Vec<Action>,
) {
    let rect = ui.max_rect();
    let grip = ui.interact(rect, Id::unique("pegangan-jendela"), Sense::click_and_drag());
    if grip.double_clicked() {
        actions.push(Action::Window(WindowAction::ToggleMaximize));
    } else if grip.drag_started_by(PointerButton::Primary) {
        actions.push(Action::Window(WindowAction::Drag));
    }

    // Tombol menu samping, sejajar dengan ikon-ikon di bawahnya, lalu nama
    // aplikasi.
    let menu = Rect::from_center_size(pos2(rect.left() + SIDE_ICONS, rect.center().y), Vec2::splat(36.0));
    let open = content.settings.side_open;
    let label = if open { "Tutup menu samping" } else { "Buka menu samping" };
    let id = Id::unique(("bilah-atas", "menu"));
    if widgets::icon_button(ui, menu, id, Icon::Menu, label, ButtonLook::Ghost, true).clicked() {
        actions.push(Action::Set(Setting::SideOpen(!open)));
    }
    let logo = Rect::from_min_size(pos2(menu.right() + 7.0, rect.center().y - 14.0), Vec2::splat(28.0));
    paint::logo(ui.painter(), logo);
    let mut name = LayoutJob::default();
    name.append("BFTX", 0.0, TextFormat::simple(theme::bold(19.0), theme::text()));
    name.append(" Musik", 0.0, TextFormat::simple(theme::bold(19.0), theme::accent_text()));
    let name_area =
        Rect::from_min_max(pos2(logo.right() + 10.0, rect.top()), pos2(rect.left() + SIDE_WIDTH, rect.bottom()));
    ui.new_child(UiBuilder::new().max_rect(name_area).layout(Layout::left_to_right(Align::Center)))
        .add(Label::new(name).selectable(false));

    // Kembali dan maju, sejajar dengan tepi kiri lembar isi.
    let button = |left: f32| Rect::from_min_size(pos2(left, rect.center().y - 18.0), Vec2::splat(36.0));
    let mut left = rect.left() + SIDE_WIDTH + 6.0;
    let id = |salt: &str| Id::unique(("bilah-atas", salt));
    if widgets::icon_button(
        ui,
        button(left),
        id("kembali"),
        Icon::Left,
        "Kembali",
        ButtonLook::Soft,
        content.can_go_back,
    )
    .clicked()
    {
        actions.push(Action::Back);
    }
    left += 44.0;
    if widgets::icon_button(ui, button(left), id("maju"), Icon::Right, "Maju", ButtonLook::Soft, content.can_go_forward)
        .clicked()
    {
        actions.push(Action::Forward);
    }
    left += 36.0 + 16.0;

    let right = window_buttons(ui, rect, maximized, actions);
    let edge = pos2(right - 12.0, rect.center().y);
    let account = profile::button(ui, edge, state, images, content.account, actions);
    let width = (account.left() - 16.0 - left).clamp(160.0, 480.0);
    let field = Rect::from_min_size(pos2(left, rect.center().y - 20.0), vec2(width, 40.0));
    search_field(ui, field, state, content, actions);
}

/// Tombol kecilkan, besarkan, dan tutup di pojok kanan atas `rect`.
/// Mengembalikan tepi kirinya.
pub(crate) fn window_buttons(ui: &mut Ui, rect: Rect, maximized: bool, actions: &mut Vec<Action>) -> f32 {
    let (resize_icon, resize_label) =
        if maximized { (Icon::Restore, "Pulihkan") } else { (Icon::Maximize, "Besarkan") };
    let controls = [
        (Icon::Close, "Tutup", "tutup", WindowAction::Close, ButtonLook::Close),
        (resize_icon, resize_label, "besarkan", WindowAction::ToggleMaximize, ButtonLook::Window),
        (Icon::Minimize, "Kecilkan", "kecilkan", WindowAction::Minimize, ButtonLook::Window),
    ];
    let mut right = rect.right();
    for (icon, label, salt, action, look) in controls {
        let area =
            Rect::from_min_max(pos2(right - WINDOW_BUTTON.x, rect.top()), pos2(right, rect.top() + WINDOW_BUTTON.y));
        right -= WINDOW_BUTTON.x;
        if widgets::icon_button(ui, area, Id::unique(("bilah-atas", salt)), icon, label, look, true).clicked() {
            actions.push(Action::Window(action));
        }
    }
    right
}

/// Saran di bawah kolom cari: riwayat pencarian saat kolomnya kosong, atau
/// riwayat yang cocok lalu saran YouTube Music untuk teks yang diketik.
/// Isinya pasangan teks dan benar-tidaknya dari riwayat.
fn suggestion_list(typed: &str, content: &Content<'_>) -> Vec<(String, bool)> {
    const SHOWN: usize = 8;
    let mut list: Vec<(String, bool)> = Vec::new();
    let add = |text: &str, past: bool, list: &mut Vec<(String, bool)>| {
        if list.len() < SHOWN && !list.iter().any(|(kept, _)| kept.eq_ignore_ascii_case(text)) {
            list.push((text.to_owned(), past));
        }
    };
    let searches = &content.library.searches;
    if typed.is_empty() {
        for past in searches {
            add(past, true, &mut list);
        }
        return list;
    }
    let lower = typed.to_lowercase();
    for past in searches.iter().filter(|past| past.to_lowercase().contains(&lower)).take(3) {
        add(past, true, &mut list);
    }
    if let Some((asked, found)) = content.suggestions
        && asked.trim().eq_ignore_ascii_case(typed)
    {
        for suggestion in found {
            add(suggestion, false, &mut list);
        }
    }
    list
}

/// Kolom cari: lonjong, dengan ikon kaca pembesar di kirinya. Selama kolom
/// dipakai, di bawahnya tampil riwayat pencarian dan saran YouTube Music.
/// Panah atas dan bawah memilih saran, Enter mencarinya.
fn search_field(ui: &mut Ui, rect: Rect, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    let id = Id::unique("kolom-cari");
    let focused = ui.memory(|memory| memory.has_focus(id));
    let typed = state.query.trim().to_owned();
    let options = suggestion_list(&typed, content);
    if focused && !options.is_empty() {
        let (down, up) = ui.input_mut(|input| {
            (input.consume_key(Modifiers::NONE, Key::ArrowDown), input.consume_key(Modifiers::NONE, Key::ArrowUp))
        });
        if (down || up) && !state.suggest_open {
            state.suggest_open = true;
        } else if down {
            state.suggest_pick = Some(state.suggest_pick.map_or(0, |pick| (pick + 1).min(options.len() - 1)));
        }
        if up {
            state.suggest_pick = state.suggest_pick.and_then(|pick| pick.checked_sub(1));
        }
    }
    // Cahaya di belakang kolom yang sedang dipakai.
    if focused && let Some(before) = ui.ctx().read_response(id) {
        paint::glow(ui.painter(), before.rect, 20, theme::accent().gamma_multiply(0.35), 16);
    }
    let mut area = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    let fill = if focused { theme::surface_high() } else { theme::surface() };
    let frame =
        Frame::new().fill(fill).corner_radius(20).inner_margin(Margin { left: 44, right: 16, top: 10, bottom: 10 });
    let field = area.add(
        TextEdit::singleline(&mut state.query)
            .id(id)
            .hint_text(RichText::new(SEARCH_HINT).color(theme::faint()))
            .desired_width(rect.width() - 60.0)
            .frame(frame),
    );
    let painter = ui.painter();
    if focused {
        painter.rect_stroke(
            field.rect,
            20,
            Stroke::new(1.5, theme::accent_text().gamma_multiply(0.8)),
            StrokeKind::Inside,
        );
    }
    let glass = Rect::from_center_size(pos2(field.rect.left() + 24.0, field.rect.center().y), Vec2::splat(16.0));
    widgets::paint_icon(painter, glass, Icon::Search, if focused { theme::text() } else { theme::muted() });

    // Selama dialog Yang baru terbuka, ketikannya tidak masuk ke kolom ini.
    if state.focus_search && state.news.is_none() {
        field.request_focus();
        state.focus_search = false;
        state.suggest_open = !std::mem::take(&mut state.quiet_focus);
    }
    if field.clicked() {
        state.suggest_open = true;
    }
    if field.changed() {
        state.suggest_open = true;
        state.suggest_pick = None;
        let text = state.query.trim();
        if !text.is_empty() {
            actions.push(Action::Suggest(text.to_owned()));
        }
    }
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if entered {
        let picked = state.suggest_pick.and_then(|pick| options.get(pick)).map(|(text, _)| text.clone());
        let query = picked.unwrap_or_else(|| state.query.trim().to_owned());
        if !query.is_empty() {
            state.query = query.clone();
            actions.push(Action::Search(query));
        }
        state.suggest_open = false;
        state.suggest_pick = None;
        state.suggest_rect = None;
        return;
    }

    // Daftar saran tetap tampil selama penunjuk ada di atasnya, supaya klik
    // yang dilepas di sana tidak hilang bersama fokus kolom cari.
    let over = state
        .suggest_rect
        .is_some_and(|area| ui.input(|input| input.pointer.hover_pos().is_some_and(|at| area.contains(at))));
    let still = ui.memory(|memory| memory.has_focus(id));
    if !(still || over) {
        state.suggest_open = false;
    }
    if options.is_empty() || !state.suggest_open {
        state.suggest_rect = None;
        state.suggest_pick = None;
        return;
    }
    let mut chosen = None;
    let mut forget = false;
    // Daftar saran memudar masuk sambil turun sedikit.
    if state.suggest_rect.is_none() {
        state.suggest_since = gerak::now(ui);
    }
    let appear = gerak::progress(ui.ctx(), state.suggest_since, f64::from(gerak::SHIFT));
    let shown = egui::Area::new(Id::unique("saran-cari"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos2(field.rect.left(), field.rect.bottom() + 6.0 - (1.0 - appear) * 6.0))
        .show(ui.ctx(), |ui| {
            ui.set_opacity(appear);
            Frame::new()
                .fill(theme::surface())
                .stroke(Stroke::new(1.0, theme::line()))
                .corner_radius(16)
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(field.rect.width() - 12.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for (index, (text, past)) in options.iter().enumerate() {
                        let (row, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
                        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Cari {text}")));
                        let lit = response.hovered() || state.suggest_pick == Some(index);
                        if lit {
                            ui.painter().rect_filled(row, 10, theme::veil(16));
                        }
                        let mark = Rect::from_center_size(pos2(row.left() + 20.0, row.center().y), Vec2::splat(15.0));
                        let icon = if *past { Icon::Clock } else { Icon::Search };
                        widgets::paint_icon(ui.painter(), mark, icon, theme::muted());
                        let label = Rect::from_min_max(
                            pos2(row.left() + 40.0, row.top()),
                            pos2(row.right() - 10.0, row.bottom()),
                        );
                        parts::text_in(
                            ui,
                            label,
                            Align::Min,
                            RichText::new(text).font(theme::regular(14.0)).color(theme::text()),
                        );
                        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            chosen = Some(text.clone());
                        }
                    }
                    if typed.is_empty() {
                        ui.add_space(4.0);
                        let clear = ui.add(
                            Label::new(
                                RichText::new("Hapus riwayat cari")
                                    .font(theme::semibold(12.5))
                                    .color(theme::accent_text()),
                            )
                            .sense(Sense::click())
                            .selectable(false),
                        );
                        if clear.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            forget = true;
                        }
                    }
                });
        });
    state.suggest_rect = Some(shown.response.rect);
    if forget {
        actions.push(Action::ClearSearches);
    }
    if let Some(query) = chosen {
        state.query = query.clone();
        state.suggest_open = false;
        state.suggest_pick = None;
        state.suggest_rect = None;
        ui.memory_mut(|memory| memory.surrender_focus(id));
        actions.push(Action::Search(query));
    }
}

/// Sisi kiri: tempat tujuan, halaman yang baru dibuka, dan sampul lagu yang
/// sedang diputar.
fn sidebar(
    ui: &mut Ui,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    open: f32,
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing.y = 2.0;
    // Tulisannya sudah hilang sebelum menunya selesai menyempit.
    let named = ((open - 0.4) / 0.6).clamp(0.0, 1.0);
    let places = [
        (Icon::Home, "Beranda", Route::Home),
        (Icon::Search, "Cari", Route::Search),
        (Icon::Compass, "Jelajahi", Route::Explore),
        (Icon::Library, "Koleksi", Route::Library),
        (Icon::Disc, "Sedang diputar", Route::Playing),
    ];
    // Sorotan halaman yang terbuka digambar di belakang tombolnya, lalu
    // bergeser ke tombol halaman lain saat halaman berganti.
    let highlight = ui.painter().add(egui::Shape::Noop);
    let mut active = None;
    for (icon, label, route) in places {
        let here = match content.route {
            Route::Mood(_) => route == Route::Explore,
            Route::Own(_) => route == Route::Library,
            open => *open == route,
        };
        let response = widgets::nav_item(ui, icon, label, here, named);
        if here {
            active = Some(response.rect);
        }
        if response.clicked() {
            // Halaman cari dibuka dengan kolom carinya siap diketik.
            state.focus_search |= route == Route::Search;
            actions.push(Action::Go(route));
        }
    }
    if widgets::nav_item(ui, Icon::Settings, "Pengaturan", false, named).clicked() {
        state.open_settings();
    }
    if let UpdateState::Newer(version) = content.update {
        update_row(ui, version, named);
    }
    let ctx = ui.ctx().clone();
    let shown = ctx.animate_bool_with_time(Id::unique("sorotan-sisi-tampil"), active.is_some(), gerak::SHIFT);
    if let Some(rect) = active {
        let top = ctx.animate_value_with_time(Id::unique("sorotan-sisi"), rect.top(), gerak::SHIFT);
        state.side_mark = Some(rect.translate(vec2(0.0, top - rect.top())));
    }
    // Di halaman yang tidak punya tombol di sini, sorotannya memudar di
    // tempat terakhirnya.
    if let Some(rect) = state.side_mark.filter(|_| shown > 0.0) {
        nav_highlight(ui, highlight, rect, shown);
    }

    // Selama ditutup, yang ada hanya ikonnya. Selagi menunya melebar, isi di
    // bawah ini sudah selebar nantinya, jadi tidak ikut bergeser.
    if named <= 0.0 {
        return;
    }
    let side = SIDE_WIDTH - f32::from(SIDE_MARGIN.left + SIDE_MARGIN.right);
    let free = ui.available_rect_before_wrap();
    let free = free.with_max_x(free.left() + side);
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(free).layout(Layout::top_down(Align::Min)));
    ui.multiply_opacity(named);
    ui.spacing_mut().item_spacing.y = 4.0;

    // Sampul lagu yang sedang diputar menempati dasarnya, kalau masih ada
    // tempat. Di halaman Sedang diputar sampulnya sudah besar.
    let wanted = content.settings.side_cover && *content.route != Route::Playing;
    let song = content.player.song.as_ref().filter(|_| wanted);
    let above = if content.recent.is_empty() { 18.0 } else { 120.0 };
    let cover = song.filter(|_| free.height() >= side + above);
    let cover_room = if cover.is_some() { side + 18.0 } else { 0.0 };

    // Halaman yang baru dibuka, sebanyak yang muat di atas sampulnya.
    const HEADING: f32 = 18.0;
    let room = free.height() - cover_room - (18.0 + HEADING + 3.0 * 4.0);
    let rows = ((room / (RECENT_ROW + 4.0)).floor().max(0.0) as usize).min(6);
    if !content.recent.is_empty() && rows > 0 {
        ui.add_space(18.0);
        let (heading, _) = ui.allocate_exact_size(vec2(side, HEADING), Sense::hover());
        let text = RichText::new("Baru dibuka").font(theme::semibold(12.5)).color(theme::faint());
        parts::text_in(ui, heading.with_min_x(heading.left() + 16.0), Align::Min, text);
        ui.add_space(4.0);
        for link in content.recent.iter().take(rows) {
            let target = Route::Page(link.target.clone());
            if recent_row(ui, images, link, *content.route == target).clicked() {
                actions.push(Action::Go(target));
            }
        }
    }

    if cover.is_some() {
        let rect = Rect::from_min_size(pos2(free.left(), free.bottom() - side), Vec2::splat(side));
        let response = ui.interact(rect, Id::unique("sampul-sisi"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Sampul lagu yang sedang diputar"));
        let url = content.cover;
        let color = url.and_then(|url| images.color(url)).unwrap_or(theme::accent());
        let radius = widgets::radius_of(rect, CoverShape::Square);
        paint::glow(ui.painter(), rect, radius, color.gamma_multiply(0.5), 40);
        widgets::cover(ui, images, rect, url, CoverShape::Square);
        if response.hovered() {
            ui.painter().rect_filled(rect, radius, Color32::from_white_alpha(14));
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            actions.push(Action::Go(Route::Playing));
        }
    }
}

/// Pemberitahuan versi baru di bawah daftar halaman. Mengekliknya membuka
/// halaman unduhan. `named` seperti di [`widgets::nav_item`].
fn update_row(ui: &mut Ui, version: &str, named: f32) {
    ui.add_space(6.0);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
    let text = format!("Versi {version} tersedia");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &text));
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    painter.rect_filled(rect, 12, theme::accent().gamma_multiply(if lit { 0.3 } else { 0.18 }));
    if response.has_focus() {
        painter.rect_stroke(rect, 12, Stroke::new(1.5, theme::accent_text()), StrokeKind::Inside);
    }
    let icon = Rect::from_center_size(pos2(rect.left() + 25.5, rect.center().y), Vec2::splat(16.0));
    widgets::paint_icon(painter, icon, Icon::Download, theme::accent_text());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let response = if named >= 1.0 {
        let label = Rect::from_min_max(pos2(rect.left() + 49.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom()));
        parts::text_in(ui, label, Align::Min, RichText::new(&text).font(theme::semibold(13.5)).color(theme::text()));
        response.on_hover_text("Buka halaman unduhan")
    } else {
        widgets::named_beside(response, &text)
    };
    if response.clicked() {
        ui.ctx().open_url(OpenUrl::new_tab(update::WEBSITE));
    }
}

/// Sorotan tombol halaman di sisi kiri: bidang aksen samar dengan garis aksen
/// di tepi kirinya. `opacity` 0 sampai 1.
fn nav_highlight(ui: &Ui, slot: egui::layers::ShapeIdx, rect: Rect, opacity: f32) {
    let mark = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 20.0));
    let shapes = vec![
        egui::Shape::rect_filled(rect, 12, theme::accent().gamma_multiply(0.2 * opacity)),
        egui::Shape::rect_filled(mark, 1.5, theme::accent().gamma_multiply(opacity)),
    ];
    ui.painter().set(slot, egui::Shape::Vec(shapes));
}

const RECENT_ROW: f32 = 50.0;

/// Satu halaman yang baru dibuka di sisi kiri: gambar kecil, judul, dan
/// jenisnya.
fn recent_row(ui: &mut Ui, images: &mut Images, link: &Link, active: bool) -> Response {
    const PICTURE: f32 = 38.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), RECENT_ROW), Sense::click());
    let (kind, shape) = match link.target {
        Target::Album(_) => ("Album", CoverShape::Square),
        Target::Playlist(_) => ("Playlist", CoverShape::Square),
        Target::Artist(_) => ("Penyanyi", CoverShape::Round),
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {kind}", link.title)));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let lit = response.hovered() || response.has_focus();
    let lit = ui.ctx().animate_bool_with_time(response.id.with("sorot"), lit, gerak::SHIFT);
    let fill = if active { 18.0 } else { 12.0 * lit };
    if fill > 0.0 {
        ui.painter().rect_filled(rect, 12, theme::veil(fill as u8));
    }
    let picture = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - PICTURE / 2.0), Vec2::splat(PICTURE));
    widgets::cover(ui, images, picture, link.thumbnail.as_deref(), shape);
    let texts = Rect::from_min_max(pos2(picture.right() + 12.0, rect.top()), pos2(rect.right() - 6.0, rect.bottom()));
    let mut lines = parts::column(ui, Rect::from_center_size(texts.center(), vec2(texts.width(), 36.0)), Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    let color = if active { theme::strong() } else { theme::text() };
    lines.add(parts::plain_label(RichText::new(&link.title).font(theme::semibold(13.5)).color(color)));
    lines.add(parts::plain_label(RichText::new(kind).font(theme::regular(12.0)).color(theme::muted())));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Tepi dan sudut jendela yang bisa ditarik untuk mengubah ukurannya.
fn resize_edges(ui: &mut Ui, window: Rect, actions: &mut Vec<Action>) {
    use ResizeDirection::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};
    let (left, right, top, bottom) = (window.left(), window.right(), window.top(), window.bottom());
    let corner = EDGE * 2.0;
    let zone = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let zones = [
        (NorthWest, zone(left, top, left + corner, top + corner), CursorIcon::ResizeNwSe),
        (NorthEast, zone(right - corner, top, right, top + corner), CursorIcon::ResizeNeSw),
        (SouthWest, zone(left, bottom - corner, left + corner, bottom), CursorIcon::ResizeNeSw),
        (SouthEast, zone(right - corner, bottom - corner, right, bottom), CursorIcon::ResizeNwSe),
        (North, zone(left + corner, top, right - corner, top + EDGE - 1.0), CursorIcon::ResizeVertical),
        (South, zone(left + corner, bottom - EDGE, right - corner, bottom), CursorIcon::ResizeVertical),
        (West, zone(left, top + corner, left + EDGE, bottom - corner), CursorIcon::ResizeHorizontal),
        (East, zone(right - EDGE, top + corner, right, bottom - corner), CursorIcon::ResizeHorizontal),
    ];
    let pressed = ui.input(|input| input.pointer.primary_pressed());
    for (number, (direction, rect, cursor)) in zones.into_iter().enumerate() {
        let response = ui.interact(rect, Id::unique(("tepi-jendela", number)), Sense::drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if pressed && response.is_pointer_button_down_on() {
            actions.push(Action::Window(WindowAction::Resize(direction)));
        }
    }
}

/// Bilah pemutar di bawah jendela: lagu di kiri, tombol dan posisi lagu di
/// tengah, volume di kanan. Di layar lirik (`on_stage`), lagunya sudah tampil
/// besar, jadi kirinya hanya berisi tombol-tombolnya dan keadaan pemutar.
pub(crate) fn player_bar(
    ui: &mut Ui,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    on_stage: bool,
    actions: &mut Vec<Action>,
) {
    let player = content.player;
    let Some(song) = &player.song else { return };
    let outer = ui.max_rect();
    // Lagu yang berganti memudar masuk di kiri bilah.
    let now = gerak::now(ui);
    if state.bar_song.as_ref().is_none_or(|(id, _)| *id != song.video_id) {
        let first = state.bar_song.is_none();
        state.bar_song = Some((song.video_id.clone(), if first { f64::NEG_INFINITY } else { now }));
    }
    let arrived = state.bar_song.as_ref().map_or(1.0, |(_, since)| gerak::progress(ui.ctx(), *since, gerak::PAGE));
    let url = content.cover;
    let color = url.and_then(|url| images.color(url)).unwrap_or(theme::accent());

    let inner = outer.shrink2(vec2(20.0, 0.0));
    let left_width = (inner.width() * 0.3).clamp(220.0, 360.0) + 34.0;
    let right_width = (inner.width() * 0.24).clamp(160.0, 280.0);
    let left = Rect::from_min_max(inner.min, pos2(inner.left() + left_width, inner.bottom()));
    let right = Rect::from_min_max(pos2(inner.right() - right_width, inner.top()), inner.max);
    let middle = Rect::from_min_max(pos2(left.right() + 20.0, inner.top()), pos2(right.left() - 20.0, inner.bottom()));

    // Kiri: sampul dan keterangan lagu. Mengekliknya membuka Sedang diputar,
    // dan dari halaman itu kembali ke Beranda.
    const COVER: f32 = 58.0;
    let cover = Rect::from_min_size(pos2(left.left(), left.center().y - COVER / 2.0), Vec2::splat(COVER));
    let (page, name) = match content.route {
        Route::Playing => (Route::Home, "Kembali ke Beranda"),
        _ => (Route::Playing, "Buka Sedang diputar"),
    };
    let open = (!on_stage).then(|| {
        let open = ui.interact(left, Id::unique("buka-sedang-diputar"), Sense::click());
        open.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        open.on_hover_cursor(CursorIcon::PointingHand)
    });
    if open.as_ref().is_some_and(Response::clicked) {
        actions.push(Action::Go(page));
    }
    if !on_stage {
        // Latar halaman Sedang diputar dan layar lirik disiapkan dari sekarang,
        // supaya langsung ada saat dibuka.
        if content.settings.blurred_backdrop {
            let _ = url.and_then(|url| images.blurred(url));
        }
        let radius = widgets::radius_of(cover, CoverShape::Square);
        let mut fading = ui.new_child(UiBuilder::new().max_rect(left));
        fading.multiply_opacity(arrived);
        paint::glow(fading.painter(), cover, radius, color.gamma_multiply(0.5), 22);
        widgets::cover(&fading, images, cover, url, CoverShape::Square);
    }

    // Baris kedua berisi penyanyi, atau keadaan pemutar kalau ada yang perlu
    // diketahui pengguna.
    let (second, second_color, detail) = match (&player.trouble, player.status) {
        (Some(trouble), _) => {
            let headline = match trouble.kind {
                TroubleKind::Load => "Lagu ini tidak bisa diputar.",
                TroubleKind::Cut => "Lagu berhenti sebelum selesai.",
                TroubleKind::Device => "Perangkat suara tidak bisa dibuka.",
            };
            (Some(headline), theme::warn(), Some(trouble.detail.as_str()))
        }
        (None, Status::Loading) => (Some("Memuat lagu"), theme::muted(), None),
        (None, _) => (None, theme::muted(), None),
    };
    let small = |x: f32| Rect::from_center_size(pos2(x, left.center().y), Vec2::splat(32.0));
    let (heart, keep, more, texts) = if on_stage {
        let [heart, keep, more] = [16.0, 50.0, 84.0].map(|x| small(left.left() + x));
        (heart, keep, more, left.with_min_x(more.right() + 12.0))
    } else {
        let [heart, keep, more] = [16.0, 50.0, 84.0].map(|x| small(left.right() - x));
        (heart, keep, more, left.with_min_x(cover.right() + 14.0).with_max_x(more.left() - 4.0))
    };
    let liked = content.library.is_liked(&song.video_id);
    let label = if liked { "Batal menyukai lagu yang sedang diputar" } else { "Sukai lagu yang sedang diputar" };
    if widgets::heart_button(ui, heart, Id::unique("suka-pemutar"), liked, label).clicked() {
        actions.push(Action::ToggleLike(song.clone()));
    }
    let kept = content.offline.of(&song.video_id);
    keep_button(ui, keep, song, kept, actions);
    // Menu lagu yang sedang diputar: dari tombol tiga titik atau klik kanan.
    let button = widgets::icon_button(
        ui,
        more,
        Id::unique("menu-pemutar"),
        Icon::More,
        "Menu lagu yang sedang diputar",
        ButtonLook::Ghost,
        true,
    );
    {
        // Menunya melayang, jadi memakai warna tema walaupun bilahnya berada
        // di atas gambar.
        let _inks = theme::floating();
        let mut menu = |popup: Popup<'_>| {
            popup.frame(parts::menu_frame()).show(|ui| parts::song_menu(ui, actions, song, Place::List, kept));
        };
        menu(Popup::menu(&button).align(RectAlign::TOP_START));
        if let Some(open) = &open {
            menu(Popup::context_menu(open));
        }
    }
    let status = |lines: &mut Ui, text: &str| {
        // Kalimat galat harus terbaca utuh, jadi boleh turun ke baris kedua.
        let rows = if detail.is_some() { 2 } else { 1 };
        let label = lines.add(parts::clamped_label(text, theme::regular(13.0), second_color, rows));
        if let Some(detail) = detail {
            label.on_hover_text(detail);
        }
    };
    if on_stage {
        if let Some(second) = second {
            let layout = Layout::left_to_right(Align::Center);
            status(&mut ui.new_child(UiBuilder::new().max_rect(texts).layout(layout)), second);
        }
    } else {
        let lines_rect =
            Rect::from_center_size(texts.center() + vec2((1.0 - arrived) * 10.0, 0.0), vec2(texts.width(), 46.0));
        let mut lines = parts::column(ui, lines_rect, Align::Min);
        lines.multiply_opacity(arrived);
        lines.spacing_mut().item_spacing.y = 2.0;
        lines.add(parts::plain_label(RichText::new(&song.title).font(theme::semibold(15.0)).color(theme::strong())));
        match second {
            Some(second) => status(&mut lines, second),
            None => parts::artist_links(&mut lines, actions, song, theme::regular(13.0), theme::muted()),
        }
    }

    // Tengah: tiga tombol di atas, posisi lagu di bawahnya.
    const SIDE: f32 = 36.0;
    const MAIN: f32 = 46.0;
    let buttons_y = middle.top() + 30.0;
    let centered = |x: f32, size: f32| Rect::from_center_size(pos2(x, buttons_y), Vec2::splat(size));
    let mid = middle.center().x;
    let active = matches!(player.status, Status::Playing | Status::Paused);
    let can_go_back = player.has_previous() || active;
    let id = |salt: &str| Id::unique(("pemutar", salt));
    let previous = centered(mid - MAIN / 2.0 - 16.0 - SIDE / 2.0, SIDE);
    if widgets::icon_button(
        ui,
        previous,
        id("sebelumnya"),
        Icon::Previous,
        "Lagu sebelumnya",
        ButtonLook::Ghost,
        can_go_back,
    )
    .clicked()
    {
        actions.push(Action::Previous);
    }
    let (icon, label, enabled) = match player.status {
        Status::Loading => (Icon::Loading, "Memuat lagu", false),
        Status::Playing => (Icon::Pause, "Jeda", true),
        Status::Paused | Status::Idle => (Icon::Play, "Putar", true),
    };
    if widgets::icon_button(ui, centered(mid, MAIN), id("putar"), icon, label, ButtonLook::Primary, enabled).clicked() {
        actions.push(Action::TogglePause);
    }
    let next = centered(mid + MAIN / 2.0 + 16.0 + SIDE / 2.0, SIDE);
    if widgets::icon_button(
        ui,
        next,
        id("berikutnya"),
        Icon::Next,
        "Lagu berikutnya",
        ButtonLook::Ghost,
        player.has_next(),
    )
    .clicked()
    {
        actions.push(Action::Next);
    }

    // Acak di kiri tombol sebelumnya, ulang di kanan tombol berikutnya.
    let shuffle = centered(previous.center().x - SIDE - 10.0, SIDE);
    let label = if player.shuffle { "Matikan acak" } else { "Acak antrean" };
    let look = ButtonLook::Switch(player.shuffle);
    if widgets::icon_button(ui, shuffle, id("acak"), Icon::Shuffle, label, look, true).clicked() {
        actions.push(Action::ToggleShuffle);
    }
    let repeat = centered(next.center().x + SIDE + 10.0, SIDE);
    let (icon, label, look) = repeat_button(player.repeat);
    if widgets::icon_button(ui, repeat, id("ulang"), icon, label, look, true).clicked() {
        actions.push(Action::CycleRepeat);
    }

    // Posisi lagu.
    let length = player.duration.filter(|length| !length.is_zero());
    // Lagu sejam atau lebih butuh tempat untuk angka jamnya.
    let hours = length.is_some_and(|length| length.as_secs() >= 3600) || player.position.as_secs() >= 3600;
    let time_width = if hours { 60.0 } else { 42.0 };
    let row_width = middle.width().min(620.0);
    let row = Rect::from_center_size(pos2(mid, middle.bottom() - 24.0), vec2(row_width, 24.0));
    let elapsed = Rect::from_min_size(row.min, vec2(time_width, row.height()));
    let total = Rect::from_min_max(pos2(row.right() - time_width, row.top()), row.max);
    let seek = Rect::from_min_max(pos2(elapsed.right() + 10.0, row.top()), pos2(total.left() - 10.0, row.bottom()));

    let sought = state.seek_bar(ui, player, seek, id("posisi"));
    if let Some(position) = sought.chosen {
        actions.push(Action::Seek(position));
    }
    let time = |text: String| RichText::new(text).font(theme::mono(12.0)).color(theme::muted());
    parts::text_in(ui, elapsed, Align::Max, time(clock(sought.shown.as_secs())));
    if let Some(length) = length {
        parts::text_in(ui, total, Align::Min, time(clock(length.as_secs_f64().round() as u64)));
    }

    // Kanan: timer tidur, mini player, dan volume. Volumenya berubah selagi
    // digeser, bukan hanya saat dilepas.
    const VOLUME: f32 = 110.0;
    let volume_width = VOLUME.min(right.width() - 102.0);
    let volume = Rect::from_min_max(
        pos2(right.right() - volume_width, right.center().y - 14.0),
        pos2(right.right(), right.center().y + 14.0),
    );
    let speaker = Rect::from_center_size(pos2(volume.left() - 16.0, right.center().y), Vec2::splat(22.0));
    widgets::paint_speaker(ui.painter(), speaker, player.volume, theme::muted());
    let mini = small(speaker.left() - 24.0);
    let look = ButtonLook::Switch(false);
    if widgets::icon_button(ui, mini, id("mini"), Icon::Mini, "Mini player", look, true).clicked() {
        actions.push(Action::ToggleMini);
    }
    sleep_button(ui, mini.translate(vec2(-34.0, 0.0)), right, content.sleep, actions);
    let bar =
        Bar { id: id("volume"), label: "Volume", value: player.volume, buffered: None, step: 0.05, enabled: true }
            .show(ui, volume);
    match bar.chosen.or(bar.held) {
        Some(value) => {
            if state.volume_sent.is_none_or(|sent| (sent - value).abs() > 0.004) {
                state.volume_sent = Some(value);
                actions.push(Action::SetVolume(value));
            }
        }
        None => state.volume_sent = None,
    }
}

/// Tombol untuk menyimpan `song` offline. Selama disimpan, tombolnya
/// membatalkannya. Lagu yang sudah tersimpan dihapus lewat menunya, supaya
/// tidak hilang karena salah klik.
fn keep_button(ui: &mut Ui, rect: Rect, song: &Song, kept: Kept, actions: &mut Vec<Action>) {
    let button = widgets::keep_button(ui, rect, Id::unique("offline-pemutar"), kept);
    match kept {
        Kept::No if button.clicked() => actions.push(Action::KeepOffline(song.clone())),
        Kept::Waiting | Kept::Saving(_) if button.clicked() => {
            actions.push(Action::DropOffline(song.video_id.clone()));
        }
        Kept::Yes => {
            let _inks = theme::floating();
            Popup::menu(&button).align(RectAlign::TOP_START).frame(parts::menu_frame()).show(|ui| {
                ui.set_width(parts::MENU_WIDTH);
                parts::keep_item(ui, actions, song, kept);
            });
        }
        _ => {}
    }
}

/// Ikon, nama, dan rupa tombol ulang selama antreannya diulang menurut
/// `repeat`.
pub(crate) fn repeat_button(repeat: Repeat) -> (Icon, &'static str, ButtonLook) {
    let (icon, label) = match repeat {
        Repeat::Off => (Icon::Repeat, "Ulang antrean"),
        Repeat::All => (Icon::Repeat, "Ulang lagu ini saja"),
        Repeat::One => (Icon::RepeatOne, "Matikan ulang"),
    };
    (icon, label, ButtonLook::Switch(repeat != Repeat::Off))
}

/// Tombol timer tidur di `moon`, dengan sisa waktunya di kirinya kalau
/// timernya berjalan dan tempatnya cukup.
fn sleep_button(ui: &mut Ui, moon: Rect, right: Rect, sleep: Option<SleepShown>, actions: &mut Vec<Action>) {
    let (label, left) = match sleep {
        None => ("Timer tidur".to_owned(), None),
        Some(SleepShown::Remaining(left)) => {
            (format!("Timer tidur: musik berhenti dalam {}", clock(left.as_secs())), Some(clock(left.as_secs())))
        }
        Some(SleepShown::EndOfSong) => ("Timer tidur: musik berhenti di akhir lagu ini".to_owned(), None),
    };
    let look = ButtonLook::Switch(sleep.is_some());
    let button = widgets::icon_button(ui, moon, Id::unique("timer-tidur"), Icon::Moon, &label, look, true);
    if let Some(left) = left {
        let text = Rect::from_min_max(pos2(right.left(), moon.top()), pos2(moon.left() - 2.0, moon.bottom()));
        if text.width() >= 44.0 {
            parts::text_in(
                ui,
                text,
                Align::Max,
                RichText::new(left).font(theme::mono(12.0)).color(theme::accent_text()),
            );
        }
    }
    let _inks = theme::floating();
    Popup::menu(&button).frame(parts::menu_frame()).align(RectAlign::TOP_END).show(|ui| {
        ui.set_width(240.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        let note = match sleep {
            None => "Hentikan musik setelah".to_owned(),
            Some(SleepShown::Remaining(left)) => format!("Musik berhenti dalam {}", clock(left.as_secs())),
            Some(SleepShown::EndOfSong) => "Musik berhenti di akhir lagu ini".to_owned(),
        };
        parts::menu_note(ui, &note);
        for (minutes, text) in [(15, "15 menit"), (30, "30 menit"), (45, "45 menit"), (60, "1 jam")] {
            if parts::menu_item(ui, Icon::Clock, text).clicked() {
                actions.push(Action::Sleep(SleepChoice::Minutes(minutes)));
            }
        }
        if parts::menu_item(ui, Icon::Note, "Akhir lagu ini").clicked() {
            actions.push(Action::Sleep(SleepChoice::EndOfSong));
        }
        if sleep.is_some() {
            parts::menu_line(ui);
            if parts::menu_item(ui, Icon::Close, "Matikan timer").clicked() {
                actions.push(Action::Sleep(SleepChoice::Off));
            }
        }
    });
}

/// Keterangan singkat di atas bilah pemutar, misalnya setelah lagu masuk
/// antrean. Ia naik sambil memudar masuk, dan memudar keluar setelah
/// aplikasi menghapusnya.
fn notice_pill(ui: &Ui, state: &mut ViewState, window: Rect, notice: Option<&str>, above_bar: bool) {
    let now = gerak::now(ui);
    match (notice, &mut state.notice_shown) {
        (Some(text), Some((shown, since, gone))) if shown.as_str() == text => {
            // Keterangan yang sama muncul lagi selagi memudar keluar.
            if gone.take().is_some() {
                *since = now;
            }
        }
        (Some(text), _) => state.notice_shown = Some((text.to_owned(), now, None)),
        (None, Some((_, _, gone @ None))) => *gone = Some(now),
        (None, _) => {}
    }
    let Some((text, since, gone)) = state.notice_shown.clone() else { return };
    let entering = gerak::progress(ui.ctx(), since, gerak::NOTICE);
    let leaving = gone.map_or(1.0, |gone| 1.0 - gerak::progress(ui.ctx(), gone, gerak::NOTICE));
    if leaving <= 0.0 {
        state.notice_shown = None;
        return;
    }
    let bottom = window.bottom() - if above_bar { BAR_HEIGHT + 18.0 } else { 28.0 } + (1.0 - entering) * 12.0;
    egui::Area::new(Id::unique("keterangan"))
        .order(egui::Order::Foreground)
        .interactable(false)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(pos2(window.center().x, bottom))
        .show(ui.ctx(), |ui| {
            ui.set_opacity(entering * leaving);
            Frame::new()
                .fill(theme::surface_high())
                .stroke(Stroke::new(1.0, theme::line()))
                .corner_radius(20)
                .inner_margin(Margin::symmetric(18, 10))
                .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: theme::shadow(110) })
                .show(ui, |ui| {
                    // Dilipat menurut lebar jendela, karena lebar bidangnya
                    // masih mengikuti teks sebelumnya.
                    let width = (window.width() - 96.0).min(640.0);
                    let text = ui.painter().layout(text, theme::semibold(13.5), theme::strong(), width);
                    ui.add(Label::new(text));
                });
        });
}

/// Detik menjadi `m:dd` atau `j:mm:dd`.
pub fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_text() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(59), "0:59");
        assert_eq!(clock(197), "3:17");
        assert_eq!(clock(3723), "1:02:03");
    }
}
