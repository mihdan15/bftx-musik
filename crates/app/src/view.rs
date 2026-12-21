//! Isi jendela. Menggambar dari keadaan yang diberikan dan mengembalikan apa
//! yang diminta pengguna. Tidak menyentuh jaringan, perangkat suara, atau
//! jendela, jadi bisa digambar dan diuji tanpa ketiganya.
//!
//! Jendelanya tanpa bilah judul Windows. Susunannya: bilah atas dengan nama
//! aplikasi, tombol kembali dan maju, kolom cari, dan tombol jendela; sisi kiri
//! untuk berpindah halaman; lembar isi di tengah; dan bilah pemutar di bawah.

use std::path::Path;
use std::time::Duration;

use bftx_musik_core::lyrics::Found;
use bftx_musik_core::model::{Account, AccountLibrary, Link, Page, Shelf, Song, Target};
use bftx_musik_core::player::{Snapshot, Status, TroubleKind};
use bftx_musik_core::queue::Repeat;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Frame, Id, Key, Label, Layout, Margin, Modifiers, PointerButton, Rect,
    ResizeDirection, Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo,
    pos2, vec2,
};

use crate::images::Images;
use crate::paint;
use crate::parts::{self, Cx};
use crate::store::{Library, Settings};
use crate::widgets::{self, Bar, ButtonLook, CoverShape, Icon};
use crate::{pages, theme};

/// Halaman yang bisa dibuka.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Search,
    /// Lagu yang disukai, halaman yang disimpan, dan riwayat putar.
    Library,
    /// Lagu yang sedang diputar, liriknya, dan antreannya.
    Playing,
    /// Pengaturan pemutaran, jendela, dan data, dan keterangan aplikasi.
    Settings,
    /// Halaman album, playlist, atau penyanyi.
    Page(Target),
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
    /// Sudah masuk. `library` isi pustaka YouTube Music akun itu.
    SignedIn { account: Account, library: Load<AccountLibrary> },
    /// YouTube tidak mengenali sesi yang tersimpan lagi.
    Expired,
    /// Masuk gagal. Isinya keterangan untuk pengguna.
    Failed(String),
}

impl AccountState {
    pub fn is_signed_in(&self) -> bool {
        matches!(self, AccountState::SignedIn { .. })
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
    /// Antrean pemutar dalam urutan putar.
    pub queue: &'a [Song],
    /// Halaman album, playlist, dan penyanyi yang baru dibuka, yang terbaru
    /// lebih dulu.
    pub recent: &'a [Link],
    /// Lagu disukai, halaman tersimpan, dan riwayat putar.
    pub library: &'a Library,
    /// Lirik lagu yang sedang diputar, kalau sudah diminta.
    pub lyrics: Option<&'a Load<Option<Found>>>,
    pub settings: &'a Settings,
    /// Pintasan menu Start sedang dipakai.
    pub start_menu: bool,
    /// Folder tempat pengaturan dan koleksi disimpan, kalau ada.
    pub data_folder: Option<&'a Path>,
    /// Akun Google dan pustaka YouTube Music-nya.
    pub account: &'a AccountState,
    pub player: &'a Snapshot,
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
    /// Putar lagu-lagu halaman album, playlist, atau penyanyi dari lagu
    /// pertamanya. Halamannya dimuat dulu kalau belum ada.
    PlayTarget(Target),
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
    /// Buka folder data di Explorer.
    OpenDataFolder,
    /// Sukai lagu yang belum disukai, atau sebaliknya.
    ToggleLike(Song),
    /// Simpan halaman ke Koleksi, atau keluarkan dari sana.
    ToggleSave(Link),
    /// Kosongkan riwayat putar.
    ClearHistory,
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
    /// Muat ulang isi halaman yang sedang dibuka.
    Retry,
    Window(WindowAction),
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
    /// Kartu yang sedang tampil di spanduk beranda.
    pub(crate) banner: pages::Banner,
    /// Yang tampil di samping sampul di halaman Sedang diputar.
    pub(crate) beside: pages::Beside,
    /// Lagu disukai dan riwayat putar di halaman Koleksi tampil seluruhnya.
    pub(crate) all_liked: bool,
    pub(crate) all_history: bool,
    /// Riwayat YouTube Music di halaman Koleksi tampil seluruhnya.
    pub(crate) all_youtube_history: bool,
    /// Baris lirik yang terakhir digulung ke tengah: ID lagu dan urutannya.
    pub(crate) lyrics_line: Option<(String, usize)>,
    /// Geseran lirik bertimer untuk satu lagu, dalam sepersepuluh detik:
    /// positif berarti baris tampil lebih cepat. Hilang saat lagunya berganti.
    pub(crate) lyrics_shift: Option<(String, i32)>,
}

impl Default for ViewState {
    fn default() -> ViewState {
        ViewState {
            query: String::new(),
            focus_search: true,
            seek_sent: None,
            volume_sent: None,
            all_songs_for: None,
            banner: pages::Banner::default(),
            beside: pages::Beside::default(),
            all_liked: false,
            all_history: false,
            all_youtube_history: false,
            lyrics_line: None,
            lyrics_shift: None,
        }
    }
}

/// Berapa lama posisi pilihan pengguna ditampilkan sambil menunggu pemutar.
const SEEK_GRACE: f64 = 0.4;
/// Langkah tombol panah di batang posisi.
const SEEK_STEP: Duration = Duration::from_secs(5);

const SEARCH_HINT: &str = "Cari lagu, album, atau penyanyi";

const TOP_HEIGHT: f32 = 56.0;
const SIDE_WIDTH: f32 = 232.0;
const BAR_HEIGHT: f32 = 88.0;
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
    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
    shortcuts(ui, state, content, &mut actions);

    // Bilah pemutar dipasang lebih dulu supaya membentang selebar jendela.
    if content.player.song.is_some() {
        egui::Panel::bottom("pemutar")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(BAR_HEIGHT)
            .frame(Frame::new().fill(theme::BG))
            .show(ui, |ui| player_bar(ui, state, images, content, &mut actions));
    }

    egui::Panel::top("atas")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(TOP_HEIGHT)
        .frame(Frame::new().fill(theme::BG))
        .show(ui, |ui| top_bar(ui, state, content, maximized, &mut actions));

    egui::Panel::left("sisi")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(SIDE_WIDTH)
        .frame(Frame::new().fill(theme::BG).inner_margin(Margin { left: 12, right: 14, top: 4, bottom: 12 }))
        .show(ui, |ui| sidebar(ui, state, images, content, &mut actions));

    let margin = Margin { left: 0, right: SHEET_MARGIN, top: 0, bottom: SHEET_MARGIN };
    egui::CentralPanel::default().frame(Frame::new().fill(theme::BG).inner_margin(margin)).show(ui, |ui| {
        let sheet = ui.max_rect();
        let painter = ui.painter();
        painter.rect_filled(sheet, SHEET_RADIUS, theme::PANEL);

        let mut page = ui.new_child(UiBuilder::new().max_rect(sheet).layout(Layout::top_down(Align::Min)));
        page.set_clip_rect(sheet);
        let mut cx = Cx { images, player: content.player, library: content.library, actions: &mut actions };
        pages::show(&mut page, state, &mut cx, content);
    });

    if !maximized {
        resize_edges(ui, window, &mut actions);
    }
    actions
}

/// Tombol papan ketik dan tetikus yang berlaku di seluruh jendela.
fn shortcuts(ui: &Ui, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    let (back, forward, find) = ui.input_mut(|input| {
        let back =
            input.pointer.button_pressed(PointerButton::Extra1) | input.consume_key(Modifiers::ALT, Key::ArrowLeft);
        let forward =
            input.pointer.button_pressed(PointerButton::Extra2) | input.consume_key(Modifiers::ALT, Key::ArrowRight);
        (back, forward, input.consume_key(Modifiers::COMMAND, Key::F))
    });
    if back && content.can_go_back {
        actions.push(Action::Back);
    }
    if forward && content.can_go_forward {
        actions.push(Action::Forward);
    }
    if find {
        state.focus_search = true;
    }

    // Spasi menjeda dan melanjutkan, selama tidak ada kendali yang sedang
    // memakai papan ketik (misalnya kolom cari).
    let player = content.player;
    let free = ui.memory(|memory| memory.focused().is_none());
    if free
        && player.song.is_some()
        && player.status != Status::Loading
        && ui.input(|input| input.key_pressed(Key::Space))
    {
        actions.push(Action::TogglePause);
    }
}

/// Bilah atas: nama aplikasi, kembali dan maju, kolom cari, dan tombol
/// jendela. Bidang kosongnya menggeser jendela, dan klik dua kali padanya
/// membesarkan atau memulihkan jendela.
fn top_bar(ui: &mut Ui, state: &mut ViewState, content: &Content<'_>, maximized: bool, actions: &mut Vec<Action>) {
    let rect = ui.max_rect();
    let grip = ui.interact(rect, Id::unique("pegangan-jendela"), Sense::click_and_drag());
    if grip.double_clicked() {
        actions.push(Action::Window(WindowAction::ToggleMaximize));
    } else if grip.drag_started_by(PointerButton::Primary) {
        actions.push(Action::Window(WindowAction::Drag));
    }

    // Nama aplikasi, di atas sisi kiri.
    let logo = Rect::from_min_size(pos2(rect.left() + 22.0, rect.center().y - 15.0), Vec2::splat(30.0));
    paint::glow(ui.painter(), logo, 8, theme::PINK.gamma_multiply(0.45), 18);
    paint::logo(ui.painter(), logo);
    let mut name = LayoutJob::default();
    name.append("BFTX", 0.0, TextFormat::simple(theme::bold(19.0), theme::TEXT));
    name.append(" Musik", 0.0, TextFormat::simple(theme::bold(19.0), theme::ACCENT));
    let name_area =
        Rect::from_min_max(pos2(logo.right() + 11.0, rect.top()), pos2(rect.left() + SIDE_WIDTH, rect.bottom()));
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

    // Tombol jendela di pojok kanan atas.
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
        if widgets::icon_button(ui, area, id(salt), icon, label, look, true).clicked() {
            actions.push(Action::Window(action));
        }
    }

    let width = (right - 24.0 - left).clamp(160.0, 480.0);
    let field = Rect::from_min_size(pos2(left, rect.center().y - 20.0), vec2(width, 40.0));
    search_field(ui, field, state, actions);
}

/// Kolom cari: lonjong, dengan ikon kaca pembesar di kirinya.
fn search_field(ui: &mut Ui, rect: Rect, state: &mut ViewState, actions: &mut Vec<Action>) {
    let id = Id::unique("kolom-cari");
    let focused = ui.memory(|memory| memory.has_focus(id));
    let mut area = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    let fill = if focused { theme::SURFACE_HIGH } else { theme::SURFACE };
    let frame =
        Frame::new().fill(fill).corner_radius(20).inner_margin(Margin { left: 44, right: 16, top: 10, bottom: 10 });
    let field = area.add(
        TextEdit::singleline(&mut state.query)
            .id(id)
            .hint_text(RichText::new(SEARCH_HINT).color(theme::FAINT))
            .desired_width(rect.width() - 60.0)
            .frame(frame),
    );
    let painter = ui.painter();
    if focused {
        paint::glow(painter, field.rect, 20, theme::PINK.gamma_multiply(0.35), 16);
        painter.rect_stroke(field.rect, 20, Stroke::new(1.5, theme::ACCENT.gamma_multiply(0.8)), StrokeKind::Inside);
    }
    let glass = Rect::from_center_size(pos2(field.rect.left() + 24.0, field.rect.center().y), Vec2::splat(16.0));
    widgets::paint_icon(painter, glass, Icon::Search, if focused { theme::TEXT } else { theme::MUTED });

    if state.focus_search {
        field.request_focus();
        state.focus_search = false;
    }
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    let query = state.query.trim();
    if entered && !query.is_empty() {
        actions.push(Action::Search(query.to_owned()));
    }
}

/// Sisi kiri: tempat tujuan, halaman yang baru dibuka, dan sampul lagu yang
/// sedang diputar.
fn sidebar(ui: &mut Ui, state: &mut ViewState, images: &mut Images, content: &Content<'_>, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let places = [
        (Icon::Home, "Beranda", Route::Home),
        (Icon::Search, "Cari", Route::Search),
        (Icon::Library, "Koleksi", Route::Library),
        (Icon::Disc, "Sedang diputar", Route::Playing),
        (Icon::Settings, "Pengaturan", Route::Settings),
    ];
    for (icon, label, route) in places {
        if widgets::nav_item(ui, icon, label, *content.route == route).clicked() {
            // Halaman cari dibuka dengan kolom carinya siap diketik.
            state.focus_search |= route == Route::Search;
            actions.push(Action::Go(route));
        }
    }

    // Sampul lagu yang sedang diputar menempati dasar sisi kiri, kalau masih
    // ada tempat. Di halaman Sedang diputar sampulnya sudah besar.
    let free = ui.available_rect_before_wrap();
    let side = free.width();
    let song = content.player.song.as_ref().filter(|_| *content.route != Route::Playing);
    let cover = song.filter(|_| free.height() >= side + 120.0);
    let cover_room = if cover.is_some() { side + 18.0 } else { 0.0 };

    if !content.recent.is_empty() {
        ui.add_space(22.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.add(parts::plain_label(RichText::new("Baru dibuka").font(theme::semibold(12.5)).color(theme::FAINT)));
        });
        ui.add_space(4.0);
        let room = ui.available_height() - cover_room;
        let rows = ((room / (RECENT_ROW + 4.0)).floor().max(0.0) as usize).min(6);
        for link in content.recent.iter().take(rows) {
            let target = Route::Page(link.target.clone());
            if recent_row(ui, images, link, *content.route == target).clicked() {
                actions.push(Action::Go(target));
            }
        }
    }

    if let Some(song) = cover {
        let rect = Rect::from_min_size(pos2(free.left(), free.bottom() - side), Vec2::splat(side));
        let response = ui.interact(rect, Id::unique("sampul-sisi"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Sampul lagu yang sedang diputar"));
        let url = song.thumbnail.as_deref();
        let color = url.and_then(|url| images.color(url)).unwrap_or(theme::PINK);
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
    if active || lit {
        ui.painter().rect_filled(rect, 12, Color32::from_white_alpha(if active { 18 } else { 12 }));
    }
    let picture = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - PICTURE / 2.0), Vec2::splat(PICTURE));
    widgets::cover(ui, images, picture, link.thumbnail.as_deref(), shape);
    let texts = Rect::from_min_max(pos2(picture.right() + 12.0, rect.top()), pos2(rect.right() - 6.0, rect.bottom()));
    let mut lines = parts::column(ui, Rect::from_center_size(texts.center(), vec2(texts.width(), 36.0)), Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    let color = if active { theme::WHITE } else { theme::TEXT };
    lines.add(parts::plain_label(RichText::new(&link.title).font(theme::semibold(13.5)).color(color)));
    lines.add(parts::plain_label(RichText::new(kind).font(theme::regular(12.0)).color(theme::MUTED)));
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
/// tengah, volume di kanan.
fn player_bar(
    ui: &mut Ui,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    actions: &mut Vec<Action>,
) {
    let player = content.player;
    let Some(song) = &player.song else { return };
    let outer = ui.max_rect();
    let url = song.thumbnail.as_deref();
    let color = url.and_then(|url| images.color(url)).unwrap_or(theme::PINK);

    let inner = outer.shrink2(vec2(20.0, 0.0));
    let left_width = (inner.width() * 0.3).clamp(220.0, 360.0);
    let right_width = (inner.width() * 0.24).clamp(160.0, 280.0);
    let left = Rect::from_min_max(inner.min, pos2(inner.left() + left_width, inner.bottom()));
    let right = Rect::from_min_max(pos2(inner.right() - right_width, inner.top()), inner.max);
    let middle = Rect::from_min_max(pos2(left.right() + 20.0, inner.top()), pos2(right.left() - 20.0, inner.bottom()));

    // Kiri: sampul dan keterangan lagu. Mengekliknya membuka Sedang diputar.
    const COVER: f32 = 58.0;
    let cover = Rect::from_min_size(pos2(left.left(), left.center().y - COVER / 2.0), Vec2::splat(COVER));
    let open = ui.interact(left, Id::unique("buka-sedang-diputar"), Sense::click());
    open.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Buka Sedang diputar"));
    if open.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        actions.push(Action::Go(Route::Playing));
    }
    let radius = widgets::radius_of(cover, CoverShape::Square);
    paint::glow(ui.painter(), cover, radius, color.gamma_multiply(0.5), 22);
    widgets::cover(ui, images, cover, url, CoverShape::Square);

    // Baris kedua berisi penyanyi, atau keadaan pemutar kalau ada yang perlu
    // diketahui pengguna.
    let (second, second_color, detail) = match (&player.trouble, player.status) {
        (Some(trouble), _) => {
            let headline = match trouble.kind {
                TroubleKind::Load => "Lagu ini tidak bisa diputar.",
                TroubleKind::Cut => "Lagu berhenti sebelum selesai.",
                TroubleKind::Device => "Perangkat suara tidak bisa dibuka.",
            };
            (headline.to_owned(), theme::WARN, Some(trouble.detail.as_str()))
        }
        (None, Status::Loading) => ("Memuat lagu".to_owned(), theme::MUTED, None),
        (None, _) => (song.artist_line(), theme::MUTED, None),
    };
    let heart = Rect::from_center_size(pos2(left.right() - 16.0, left.center().y), Vec2::splat(32.0));
    let texts = Rect::from_min_max(pos2(cover.right() + 14.0, left.top()), pos2(heart.left() - 6.0, left.bottom()));
    let liked = content.library.is_liked(&song.video_id);
    let label = if liked { "Batal menyukai lagu yang sedang diputar" } else { "Sukai lagu yang sedang diputar" };
    if widgets::heart_button(ui, heart, Id::unique("suka-pemutar"), liked, false, label).clicked() {
        actions.push(Action::ToggleLike(song.clone()));
    }
    let mut lines = parts::column(ui, Rect::from_center_size(texts.center(), vec2(texts.width(), 46.0)), Align::Min);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines.add(parts::plain_label(RichText::new(&song.title).font(theme::semibold(15.0)).color(theme::WHITE)));
    // Kalimat galat harus terbaca utuh, jadi boleh turun ke baris kedua.
    let rows = if detail.is_some() { 2 } else { 1 };
    let second = lines.add(parts::clamped_label(&second, theme::regular(13.0), second_color, rows));
    if let Some(detail) = detail {
        second.on_hover_text(detail);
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
    let (icon, label) = match player.repeat {
        Repeat::Off => (Icon::Repeat, "Ulang antrean"),
        Repeat::All => (Icon::Repeat, "Ulang lagu ini saja"),
        Repeat::One => (Icon::RepeatOne, "Matikan ulang"),
    };
    let look = ButtonLook::Switch(player.repeat != Repeat::Off);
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

    let now = ui.input(|input| input.time);
    let reported = match length {
        Some(length) => (player.position.as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0),
        None => 0.0,
    };
    // Posisi yang baru dipilih ditampilkan sampai pemutar menyusul.
    let pending = state.seek_sent.filter(|(value, sent)| now - sent < SEEK_GRACE && (value - reported).abs() > 0.01);
    state.seek_sent = pending;
    let step = length.map_or(0.0, |length| SEEK_STEP.as_secs_f32() / length.as_secs_f32());
    let bar = Bar {
        id: id("posisi"),
        label: "Posisi lagu",
        value: pending.map_or(reported, |(value, _)| value),
        buffered: Some(player.downloaded),
        step,
        enabled: active && length.is_some(),
    }
    .show(ui, seek);
    if let (Some(value), Some(length)) = (bar.chosen, length) {
        state.seek_sent = Some((value, now));
        actions.push(Action::Seek(length.mul_f32(value)));
    }

    let shown = bar.held.or(state.seek_sent.map(|(value, _)| value));
    let position = match (shown, length) {
        (Some(value), Some(length)) => length.mul_f32(value),
        _ => player.position,
    };
    let time = |text: String| RichText::new(text).font(theme::mono(12.0)).color(theme::MUTED);
    parts::text_in(ui, elapsed, Align::Max, time(clock(position.as_secs())));
    if let Some(length) = length {
        parts::text_in(ui, total, Align::Min, time(clock(length.as_secs_f64().round() as u64)));
    }

    // Kanan: volume. Berubah selagi digeser, bukan hanya saat dilepas.
    const VOLUME: f32 = 110.0;
    let volume_width = VOLUME.min(right.width() - 34.0);
    let volume = Rect::from_min_max(
        pos2(right.right() - volume_width, right.center().y - 14.0),
        pos2(right.right(), right.center().y + 14.0),
    );
    let speaker = Rect::from_center_size(pos2(volume.left() - 16.0, right.center().y), Vec2::splat(22.0));
    widgets::paint_speaker(ui.painter(), speaker, player.volume, theme::MUTED);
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
