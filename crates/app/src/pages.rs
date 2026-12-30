//! Isi tiap halaman: beranda dengan spanduknya, hasil cari, Koleksi, dan
//! halaman album, playlist, dan penyanyi. Halaman Sedang diputar ada di
//! [`crate::playing`], dan Jelajahi di [`crate::explore`].

use std::cell::Cell;
use std::time::Duration;

use bftx_musik_core::model::{AccountLibrary, Link, Page, Shelf, Song, Target};
use egui::{
    Align, Color32, CornerRadius, CursorIcon, Frame, Id, Label, Layout, Margin, Rect, RichText, Role, ScrollArea,
    Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::offline::LIMIT;
use crate::paint::{self, Side};
use crate::parts::{self, CardRef, Cx, Fit, INSET, Lead, Look};
use crate::view::{AccountState, Action, Content, Load, Route, SearchResults, ViewState};
use crate::widgets::{self, ButtonLook, CoverShape, Icon, PillLook};
use crate::{explore, gerak, own, playing, theme};

const EMPTY_SEARCH: &str = "Ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu tekan Enter.";
const EMPTY_LIBRARY: &str = "Koleksi masih kosong. Tekan tanda hati di baris lagu, Simpan di halaman album atau penyanyi, atau buat playlist sendiri.";
const EMPTY_LIBRARY_ACCOUNT: &str =
    "Playlist dan riwayat YouTube Music Anda bisa tampil di sini setelah masuk dengan akun Google di Pengaturan.";
pub const SIGNING_IN: &str = "Selesaikan masuk di jendela Google. Jendela itu tertutup sendiri setelah selesai.";
pub const CHECKING: &str = "Memeriksa akunnya di YouTube Music.";
pub const SESSION_EXPIRED: &str =
    "YouTube tidak mengenali sesi Google yang tersimpan lagi. Masuk lagi untuk membuka pustaka YouTube Music.";
/// Lagu disukai dan riwayat yang tampil sebelum diminta tampil semua.
const LIBRARY_SONGS: usize = 8;
/// Lagu offline yang tampil sebelum diminta tampil semua. Bagiannya paling
/// atas, jadi tidak boleh mendorong playlist terlalu jauh ke bawah.
const OFFLINE_SONGS: usize = 5;

/// Jarak isi halaman dari tepi kiri dan kanan lembar isi.
const PAD: f32 = 22.0;
/// Jarak antar rak.
pub const SHELF_GAP: f32 = 26.0;
/// Jumlah lagu yang tampil di hasil cari sebelum diminta tampil semua.
const SONGS_SHOWN: usize = 5;
/// Jumlah lagu di samping hasil teratas.
const SONGS_BESIDE: usize = 4;
/// Kartu di spanduk beranda paling banyak sebanyak ini.
const BANNER_ITEMS: usize = 5;
/// Tiap kartu di spanduk tampil selama ini sebelum berganti, dalam detik.
const BANNER_TURN: f64 = 8.0;
/// Lama pergantian kartu di spanduk, dalam detik.
const BANNER_FADE: f64 = 0.45;

/// Keadaan spanduk beranda yang bertahan antar bingkai.
#[derive(Default)]
pub struct Banner {
    /// Kartu yang sedang tampil.
    index: usize,
    /// Kartu sebelumnya, selama masih memudar keluar.
    previous: Option<usize>,
    /// Waktu kartu yang sekarang mulai tampil. Kosong sebelum spanduk
    /// pertama kali digambar.
    since: Option<f64>,
}

impl Banner {
    fn show(&mut self, index: usize, now: f64) {
        if index != self.index {
            self.previous = Some(self.index);
            self.index = index;
        }
        self.since = Some(now);
    }
}

/// Menggambar halaman yang sedang dibuka.
pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    match content.route {
        Route::Home => home(ui, state, cx, content.home),
        Route::Search => search(ui, state, cx, content.search),
        Route::Explore => explore::show(ui, state, cx, content.explore),
        Route::Mood(mood) => explore::mood(ui, cx, mood, content.mood),
        Route::Library => library(ui, state, cx, content.account),
        Route::Playing => playing::show(ui, state, cx, content),
        Route::Page(target) => page(ui, cx, target, content.page),
        Route::Own(id) => own::show(ui, state, cx, *id),
    }
}

/// Isi halaman yang bisa digulung. Tiap halaman punya posisi gulungnya
/// sendiri, jadi kembali ke halaman sebelumnya kembali ke tempat yang sama.
pub fn scrolled(ui: &mut Ui, salt: (&str, &str), add_contents: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(ui, |ui| {
        Frame::new().inner_margin(Margin { left: PAD as i8, right: PAD as i8, top: 18, bottom: 32 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
    });
}

fn home(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, home: &Load<Vec<Shelf>>) {
    match home {
        Load::Loading => parts::notice(ui, "Memuat beranda", None, true),
        Load::Failed { offline, detail } => parts::failure(ui, cx, "Beranda tidak bisa dimuat.", *offline, detail),
        Load::Ready(shelves) if shelves.is_empty() => {
            parts::failure(ui, cx, "YouTube tidak mengirim isi beranda.", false, "");
        }
        Load::Ready(shelves) => scrolled(ui, ("beranda", ""), |ui| {
            let features = featured(shelves);
            if !features.is_empty() {
                banner(ui, &mut state.banner, cx, &features);
                ui.add_space(SHELF_GAP);
            }
            shelves_below(ui, cx, "beranda", shelves, false);
        }),
    }
}

/// Deretan rak, masing-masing dengan jarak di atasnya kecuali yang pertama
/// kalau `gap_first` salah.
pub fn shelves_below(ui: &mut Ui, cx: &mut Cx<'_>, salt: &str, shelves: &[Shelf], gap_first: bool) {
    for (index, shelf) in shelves.iter().enumerate() {
        if index > 0 || gap_first {
            ui.add_space(SHELF_GAP);
        }
        parts::shelf(ui, cx, (salt, index), &shelf.title, shelf.cards.iter().map(CardRef::from), Fit::Page);
    }
}

/// Satu kartu di spanduk beranda, dan rak asalnya.
struct Feature<'a> {
    card: CardRef<'a>,
    shelf: &'a Shelf,
}

/// Kartu yang ditampilkan bergantian di spanduk: kartu pertama dari tiap rak,
/// kecuali rak video yang gambarnya tidak persegi.
fn featured(shelves: &[Shelf]) -> Vec<Feature<'_>> {
    shelves
        .iter()
        .filter(|shelf| parts::look_of(shelf.cards.iter().map(CardRef::from), Fit::Page) != Look::Videos)
        .filter_map(|shelf| shelf.cards.first().map(|card| Feature { card: CardRef::from(card), shelf }))
        .take(BANNER_ITEMS)
        .collect()
}

/// Yang dilakukan tombol Putar sebuah kartu.
fn play_action(card: CardRef<'_>, shelf: &Shelf) -> Action {
    match card {
        CardRef::Link(link) => Action::PlayTarget(link.target.clone()),
        CardRef::Song(song) => {
            let songs: Vec<Song> = shelf
                .cards
                .iter()
                .filter_map(|card| match card {
                    bftx_musik_core::model::Card::Song(song) => Some(song.clone()),
                    bftx_musik_core::model::Card::Link(_) => None,
                })
                .collect();
            let index = songs.iter().position(|shelf_song| shelf_song.video_id == song.video_id).unwrap_or(0);
            Action::Play { songs, index }
        }
        CardRef::Own(playlist) => Action::Play { songs: playlist.songs.clone(), index: 0 },
    }
}

/// Halaman yang dibuka tombol kedua sebuah kartu, dan tulisan tombolnya.
fn open_target(card: CardRef<'_>) -> Option<(Target, &'static str)> {
    match card {
        CardRef::Link(link) => {
            let text = match link.target {
                Target::Album(_) => "Lihat album",
                Target::Playlist(_) => "Lihat playlist",
                Target::Artist(_) => "Lihat penyanyi",
            };
            Some((link.target.clone(), text))
        }
        CardRef::Song(song) => {
            let album = song.album.as_ref()?.browse_id.as_deref()?;
            Some((Target::from_browse_id(album)?, "Lihat album"))
        }
        CardRef::Own(_) => None,
    }
}

const BANNER_RADIUS: u8 = 24;

/// Spanduk besar di atas beranda. Kartunya berganti sendiri tiap beberapa
/// detik, kecuali sedang ditunjuk, dan bisa dipilih lewat titik di pojoknya.
fn banner(ui: &mut Ui, banner: &mut Banner, cx: &mut Cx<'_>, features: &[Feature<'_>]) {
    let width = ui.available_width();
    let height = (width * 0.32).clamp(236.0, 300.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Semua isinya digambar di atas sampul kabur.
    let _inks = theme::over_picture();
    let now = ui.input(|input| input.time);
    if banner.index >= features.len() {
        *banner = Banner::default();
    }
    let since = *banner.since.get_or_insert(now);

    // Berganti sendiri, kecuali sedang ditunjuk.
    let hovered = ui.rect_contains_pointer(rect);
    let elapsed = now - since;
    if features.len() > 1 {
        if hovered {
            // Setelah tidak ditunjuk lagi, kartunya masih tampil paling
            // tidak tiga detik.
            if elapsed > BANNER_TURN - 3.0 {
                banner.since = Some(now - (BANNER_TURN - 3.0));
            }
        } else if elapsed >= BANNER_TURN {
            banner.show((banner.index + 1) % features.len(), now);
        } else {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(BANNER_TURN - elapsed));
        }
    }

    let shown = ((now - banner.since.unwrap_or(now)) / BANNER_FADE).clamp(0.0, 1.0) as f32;
    if shown >= 1.0 {
        banner.previous = None;
    } else {
        gerak::keep_fading(ui.ctx());
    }
    let cover_side = height - 68.0;
    let with_cover = width >= 620.0;
    if let Some(previous) = banner.previous.and_then(|index| features.get(index)) {
        banner_art(ui, cx, rect, previous.card, with_cover.then_some(cover_side), 1.0 - shown);
    }
    let feature = &features[banner.index];
    banner_art(ui, cx, rect, feature.card, with_cover.then_some(cover_side), shown.max(0.35));

    // Tulisan dan tombol kartu yang sedang tampil.
    let right = if with_cover { rect.right() - 44.0 - cover_side - 36.0 } else { rect.right() - 40.0 };
    let texts = Rect::from_min_max(pos2(rect.left() + 40.0, rect.top() + 28.0), pos2(right, rect.bottom() - 34.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.set_opacity(shown.max(0.35));
    lines.spacing_mut().item_spacing = vec2(12.0, 4.0);
    let card = feature.card;
    lines.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let title = card.title();
        if widgets::pill_button(ui, Some(Icon::Play), "Putar", &format!("Putar {title}"), PillLook::Primary).clicked() {
            cx.actions.push(play_action(card, feature.shelf));
        }
        if let Some((target, text)) = open_target(card)
            && widgets::pill_button(ui, None, text, &format!("Lihat {title}"), PillLook::Outline).clicked()
        {
            cx.actions.push(Action::Go(Route::Page(target)));
        }
    });
    lines.add_space(16.0);
    let subtitle = card.subtitle();
    if !subtitle.is_empty() {
        lines.add(parts::plain_label(
            RichText::new(subtitle).font(theme::regular(15.0)).color(theme::strong().gamma_multiply(0.8)),
        ));
    }
    lines.add(parts::clamped_label(card.title(), theme::bold(40.0), theme::strong(), 2));
    lines.add_space(4.0);
    lines.add(parts::plain_label(
        RichText::new(&feature.shelf.title).font(theme::semibold(13.5)).color(theme::strong().gamma_multiply(0.7)),
    ));

    // Titik untuk memilih kartu.
    if features.len() > 1 {
        const DOT: f32 = 7.0;
        const ACTIVE: f32 = 24.0;
        const GAP: f32 = 7.0;
        let total = ACTIVE + (features.len() as f32 - 1.0) * (DOT + GAP);
        let mut left = rect.right() - 40.0 - total;
        let y = rect.bottom() - 18.0;
        for (index, feature) in features.iter().enumerate() {
            let active = index == banner.index;
            let size = vec2(if active { ACTIVE } else { DOT }, DOT);
            let dot = Rect::from_min_size(pos2(left, y - DOT / 2.0), size);
            left += size.x + GAP;
            let id = Id::unique(("spanduk-titik", index));
            let response = ui.interact(dot.expand2(vec2(3.0, 7.0)), id, Sense::click());
            let name = format!("Tampilkan {}", feature.card.title());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            if active {
                paint::accent(ui.painter(), dot, DOT / 2.0, 1.0);
            } else {
                let alpha = if response.hovered() { 200 } else { 110 };
                paint::disc(ui.painter(), dot, theme::veil(alpha));
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                banner.show(index, now);
            }
        }
    }
}

/// Gambar satu kartu di spanduk: sampul kabur sebagai latar, digelapkan di
/// kiri supaya tulisannya terbaca, dan sampul utuhnya di kanan.
fn banner_art(ui: &mut Ui, cx: &mut Cx<'_>, rect: Rect, card: CardRef<'_>, cover_side: Option<f32>, opacity: f32) {
    if opacity <= 0.01 {
        return;
    }
    let mut layer = ui.new_child(UiBuilder::new().max_rect(rect));
    // Cahaya di belakang sampul berhenti di tepi spanduk.
    layer.shrink_clip_rect(rect);
    layer.set_opacity(opacity);
    let url = card.thumbnail();
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::accent());
    let painter = layer.painter();
    painter.rect_filled(rect, BANNER_RADIUS, theme::mix(theme::panel(), color, 0.45));
    match url.and_then(|url| cx.images.blurred(url)) {
        Some(blurred) => {
            let tint = Color32::WHITE.gamma_multiply(0.85 * blurred.opacity);
            paint::texture(painter, rect, BANNER_RADIUS, blurred.id, paint::WHOLE, tint);
        }
        None if url.is_none() => paint::accent(painter, rect, BANNER_RADIUS, 0.55),
        None => {}
    }
    paint::fade(painter, rect, BANNER_RADIUS, theme::bg().gamma_multiply(0.8), Side::Left);
    let lower = Rect::from_min_max(pos2(rect.left(), rect.center().y), rect.max);
    let corners = CornerRadius { nw: 0, ne: 0, sw: BANNER_RADIUS, se: BANNER_RADIUS };
    paint::fade(painter, lower, corners, theme::bg().gamma_multiply(0.5), Side::Bottom);

    if let Some(side) = cover_side {
        let cover =
            Rect::from_min_size(pos2(rect.right() - 44.0 - side, rect.center().y - side / 2.0), Vec2::splat(side));
        let shape = card.shape();
        let radius = widgets::radius_of(cover, shape);
        // Cahaya warna sampul di belakangnya, lalu bayangan tipis di bawahnya.
        paint::glow(layer.painter(), cover, radius, color.gamma_multiply(0.6), 80);
        paint::glow(layer.painter(), cover, radius, Color32::from_black_alpha(110), 22);
        widgets::cover(&layer, cx.images, cover, url, shape);
    }
}

fn search(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, search: Option<&SearchResults>) {
    let Some(search) = search else {
        return parts::notice(ui, EMPTY_SEARCH, None, false);
    };
    let SearchResults { id, query, songs, albums, artists, playlists } = search;
    let links = [("Album", albums), ("Penyanyi", artists), ("Playlist", playlists)];

    let loading = songs.is_loading() as usize + links.iter().filter(|(_, load)| load.is_loading()).count();
    let found = songs.ready().is_some_and(|songs| !songs.is_empty())
        || links.iter().any(|(_, load)| load.ready().is_some_and(|links| !links.is_empty()));
    if !found {
        // Belum ada yang bisa ditampilkan: masih mencari, gagal, atau kosong.
        let failed =
            [songs.failure(), albums.failure(), artists.failure(), playlists.failure()].into_iter().flatten().next();
        return match (loading > 0, failed) {
            (true, _) => parts::notice(ui, &format!("Mencari \"{query}\""), None, true),
            (false, Some((offline, detail))) => parts::failure(ui, cx, "Pencarian gagal.", offline, detail),
            (false, None) => parts::notice(ui, &format!("Tidak ada hasil untuk \"{query}\"."), None, false),
        };
    }

    let salt = id.to_string();
    scrolled(ui, ("cari", &salt), |ui| {
        // Jarak di atas tiap bagian, kecuali bagian pertama.
        let first = Cell::new(true);
        let gap = |ui: &mut Ui| {
            if !first.replace(false) {
                ui.add_space(SHELF_GAP);
            }
        };
        let section = |ui: &mut Ui, title: &str| {
            gap(ui);
            parts::section_title(ui, title);
        };

        let top = top_result(query, albums, artists);
        let beside = top.is_some() && ui.available_width() >= 760.0;
        match (top, beside) {
            (Some(top), true) => {
                gap(ui);
                let width = ui.available_width();
                let left = (width * 0.4).min(440.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(left);
                        parts::section_title(ui, "Hasil teratas");
                        top_card(ui, cx, top);
                    });
                    ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(ui.available_width());
                        search_songs(ui, state, cx, *id, songs, SONGS_BESIDE);
                    });
                });
            }
            (Some(top), false) => {
                section(ui, "Hasil teratas");
                top_card(ui, cx, top);
                gap(ui);
                search_songs(ui, state, cx, *id, songs, SONGS_SHOWN);
            }
            (None, _) => {
                gap(ui);
                search_songs(ui, state, cx, *id, songs, SONGS_SHOWN);
            }
        }

        for (index, (title, load)) in links.into_iter().enumerate() {
            match load {
                Load::Ready(links) if links.is_empty() => {}
                Load::Ready(links) => {
                    gap(ui);
                    parts::shelf(ui, cx, ("cari", index), title, links.iter().map(CardRef::Link), Fit::Page);
                }
                Load::Loading => {
                    section(ui, title);
                    parts::section_note(ui, &format!("Mencari {}", title.to_lowercase()), true);
                }
                Load::Failed { .. } => {
                    section(ui, title);
                    parts::section_note(ui, &format!("{title} tidak bisa dimuat."), false);
                }
            }
        }
    });
}

/// Bagian lagu di hasil cari: `shown` lagu pertama, lalu sisanya kalau
/// diminta.
fn search_songs(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, id: u64, songs: &Load<Vec<Song>>, shown: usize) {
    match songs {
        Load::Ready(songs) if songs.is_empty() => {}
        Load::Ready(songs) => {
            parts::section_title(ui, "Lagu");
            let all = state.all_songs_for == Some(id) || songs.len() <= shown + 1;
            let count = if all { songs.len() } else { shown };
            parts::song_list(ui, cx, songs, count, Lead::Cover, None);
            if !all {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(INSET);
                    let label = "Tampilkan semua lagu";
                    if widgets::pill_button(ui, None, label, label, PillLook::Quiet).clicked() {
                        state.all_songs_for = Some(id);
                    }
                });
            }
        }
        Load::Loading => {
            parts::section_title(ui, "Lagu");
            parts::section_note(ui, "Mencari lagu", true);
        }
        Load::Failed { .. } => {
            parts::section_title(ui, "Lagu");
            parts::section_note(ui, "Lagu tidak bisa dimuat.", false);
        }
    }
}

/// Hasil teratas: penyanyi yang namanya cocok dengan kata kunci, atau album
/// yang judulnya cocok. YouTube tidak memberi hasil teratas lewat pencarian
/// yang disaring, jadi kecocokan nama yang menentukan.
fn top_result<'a>(query: &str, albums: &'a Load<Vec<Link>>, artists: &'a Load<Vec<Link>>) -> Option<&'a Link> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let matches = |link: &&Link| {
        let title = link.title.trim().to_lowercase();
        !title.is_empty() && (title == query || query.starts_with(&title) || title.starts_with(&query))
    };
    let first = |load: &'a Load<Vec<Link>>| load.ready().and_then(|links| links.first());
    first(artists).filter(matches).or_else(|| first(albums).filter(matches))
}

/// Jenis halaman, untuk ditampilkan di atas judulnya.
fn kind_of(link_target: &Target, subtitle: &str) -> String {
    match link_target {
        Target::Artist(_) => "Penyanyi".to_owned(),
        Target::Playlist(_) => "Playlist".to_owned(),
        // Album, Single, atau EP, kata pertama keterangan dari YouTube.
        Target::Album(_) => {
            subtitle.split(" \u{2022} ").next().filter(|kind| !kind.is_empty()).unwrap_or("Album").to_owned()
        }
    }
}

/// Kartu besar hasil teratas. Mengekliknya membuka halamannya, tombol putarnya
/// memutar halaman itu.
fn top_card(ui: &mut Ui, cx: &mut Cx<'_>, link: &Link) {
    const HEIGHT: f32 = 232.0;
    const PICTURE: f32 = 104.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Hasil teratas, {}", link.title)));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let hovered = response.contains_pointer() || response.has_focus();
    let lit = ui.ctx().animate_bool_with_time(response.id.with("terang"), hovered, 0.15);
    let url = link.thumbnail.as_deref();
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::accent());
    let painter = ui.painter();
    painter.rect_filled(rect, 20, theme::mix(theme::surface(), color, 0.24 + 0.08 * lit));

    let shape = CardRef::Link(link).shape();
    let picture = Rect::from_min_size(rect.min + vec2(24.0, 24.0), Vec2::splat(PICTURE));
    paint::glow(ui.painter(), picture, widgets::radius_of(picture, shape), Color32::from_black_alpha(140), 24);
    widgets::cover(ui, cx.images, picture, url, shape);

    let texts = Rect::from_min_max(pos2(rect.left() + 24.0, picture.bottom() + 14.0), rect.max - vec2(24.0, 18.0));
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 8.0;
    lines.add(parts::clamped_label(&link.title, theme::bold(30.0), theme::strong(), 1));
    let kind = kind_of(&link.target, &link.subtitle);
    let chip = lines.painter().layout_no_wrap(kind, theme::semibold(12.5), theme::strong());
    let (chip_rect, _) = lines.allocate_exact_size(chip.size() + vec2(20.0, 10.0), Sense::hover());
    let shade = Color32::from_black_alpha(if theme::current().dark { 90 } else { 20 });
    lines.painter().rect_filled(chip_rect, chip_rect.height() / 2.0, shade);
    lines.painter().galley(chip_rect.min + vec2(10.0, 5.0), chip, theme::strong());

    let corner = Rect::from_min_size(pos2(rect.right() - 84.0, rect.bottom() - 84.0), Vec2::splat(84.0));
    if play_button_corner(ui, corner, response.id.with("putar"), lit, &format!("Putar {}", link.title)) {
        cx.actions.push(Action::PlayTarget(link.target.clone()));
    } else if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        cx.actions.push(Action::Go(Route::Page(link.target.clone())));
    }
}

/// Tombol putar bulat besar yang muncul di pojok `area` saat kartunya
/// ditunjuk. Mengembalikan benar kalau diklik.
fn play_button_corner(ui: &mut Ui, area: Rect, id: Id, shown: f32, label: &str) -> bool {
    if shown <= 0.5 {
        return false;
    }
    let rect = Rect::from_center_size(area.center() + vec2(0.0, (1.0 - shown) * 10.0), Vec2::splat(52.0));
    let mut layer = ui.new_child(UiBuilder::new().max_rect(area));
    layer.set_opacity(shown);
    widgets::icon_button(&mut layer, rect, id, Icon::Play, label, widgets::ButtonLook::Primary, true).clicked()
}

fn page(ui: &mut Ui, cx: &mut Cx<'_>, target: &Target, page: Option<&Load<Page>>) {
    let page = match page {
        Some(Load::Ready(page)) => page,
        Some(Load::Failed { offline, detail }) => {
            return parts::failure(ui, cx, "Halaman ini tidak bisa dimuat.", *offline, detail);
        }
        Some(Load::Loading) | None => {
            let text = match target {
                Target::Album(_) => "Memuat album",
                Target::Playlist(_) => "Memuat playlist",
                Target::Artist(_) => "Memuat halaman penyanyi",
            };
            return parts::notice(ui, text, None, true);
        }
    };

    scrolled(ui, ("halaman", target.browse_id()), |ui| {
        match page.target {
            Target::Artist(_) => artist_header(ui, cx, page),
            Target::Album(_) | Target::Playlist(_) => page_header(ui, cx, page),
        }
        ui.add_space(SHELF_GAP);

        let artist = matches!(page.target, Target::Artist(_));
        if !page.songs.is_empty() {
            if artist {
                parts::section_title(ui, "Lagu teratas");
            }
            let lead = if matches!(page.target, Target::Album(_)) { Lead::Number } else { Lead::Cover };
            parts::song_list(ui, cx, &page.songs, page.songs.len(), lead, None);
        } else if page.shelves.is_empty() {
            parts::section_note(ui, "Halaman ini tidak punya lagu yang bisa diputar.", false);
        }
        shelves_below(ui, cx, target.browse_id(), &page.shelves, !page.songs.is_empty());
    });
}

/// Tombol di kepala halaman: Putar, kalau halamannya punya lagu, Simpan, dan
/// memasukkan semua lagu album atau playlist ke playlist sendiri.
fn header_buttons(ui: &mut Ui, cx: &mut Cx<'_>, page: &Page) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if !page.songs.is_empty() {
            let name = format!("Putar {}", page.title);
            if widgets::pill_button(ui, Some(Icon::Play), "Putar", &name, PillLook::Primary).clicked() {
                cx.actions.push(Action::Play { songs: page.songs.clone(), index: 0 });
            }
        }
        let saved = cx.library.is_saved(&page.target);
        let (icon, label, name) = if saved {
            (Icon::Check, "Tersimpan", format!("Keluarkan {} dari Koleksi", page.title))
        } else {
            (Icon::Plus, "Simpan", format!("Simpan {} ke Koleksi", page.title))
        };
        if widgets::pill_button(ui, Some(icon), label, &name, PillLook::Outline).clicked() {
            cx.actions.push(Action::ToggleSave(crate::link_to(page)));
        }
        if !page.songs.is_empty() && !matches!(page.target, Target::Artist(_)) {
            let (area, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
            let id = Id::unique("semua-ke-playlist");
            let look = ButtonLook::Soft;
            if widgets::icon_button(ui, area, id, Icon::AddTo, "Tambah semua lagu ke playlist", look, true).clicked() {
                cx.actions.push(Action::AskPlaylist(own::Ask::Choose(page.songs.clone())));
            }
        }
    });
}

/// Tulisan di kepala halaman album atau playlist.
pub struct Heading<'a> {
    /// Jenis halamannya, di atas judul.
    pub kind: &'a str,
    pub title: &'a str,
    /// Keterangan di bawah judul. Boleh kosong.
    pub details: &'a str,
    /// Gambar yang warnanya menjadi latar.
    pub url: Option<&'a str>,
}

/// Kepala halaman album dan playlist dari YouTube.
fn page_header(ui: &mut Ui, cx: &mut Cx<'_>, page: &Page) {
    // Jenisnya sudah ditampilkan di atas judul, jadi tidak diulang di
    // keterangannya.
    let kind = kind_of(&page.target, &page.subtitle);
    let details = page.subtitle.strip_prefix(&format!("{kind} \u{2022} ")).unwrap_or(&page.subtitle);
    let url = page.thumbnail.as_deref();
    let text = Heading { kind: &kind, title: &page.title, details, url };
    heading(
        ui,
        cx,
        &text,
        |ui, cx, rect| widgets::cover(ui, cx.images, rect, url, CoverShape::Square),
        |ui, cx| header_buttons(ui, cx, page),
    );
}

/// Kepala halaman berisi lagu: gambar besar di atas latar warna gambarnya,
/// judul, keterangan, dan tombol. `cover` menggambar gambarnya, `buttons`
/// tombolnya.
pub fn heading(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    text: &Heading<'_>,
    cover: impl FnOnce(&mut Ui, &mut Cx<'_>, Rect),
    buttons: impl FnOnce(&mut Ui, &mut Cx<'_>),
) {
    const COVER: f32 = 220.0;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, COVER + 56.0), Sense::hover());
    let _inks = theme::over_picture();
    backdrop(ui, cx, rect, text.url, 24);

    let picture = Rect::from_min_size(rect.min + vec2(28.0, 28.0), Vec2::splat(COVER));
    let radius = widgets::radius_of(picture, CoverShape::Square);
    paint::glow(ui.painter(), picture, radius, Color32::from_black_alpha(160), 36);
    cover(ui, cx, picture);

    // Teksnya disusun dari bawah, supaya tombol putar sejajar dengan dasar
    // sampul berapa pun panjang judulnya.
    let right = rect.right() - 28.0;
    let texts = Rect::from_min_max(pos2(picture.right() + 28.0, picture.top()), pos2(right, picture.bottom()));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 6.0;
    buttons(&mut lines, cx);
    lines.add_space(10.0);
    if !text.details.is_empty() {
        lines.add(parts::clamped_label(text.details, theme::regular(14.5), theme::strong().gamma_multiply(0.8), 2));
    }
    lines.add(parts::clamped_label(text.title, theme::bold(44.0), theme::strong(), 2));
    lines.add(parts::plain_label(
        RichText::new(text.kind).font(theme::semibold(13.5)).color(theme::strong().gamma_multiply(0.75)),
    ));
}

/// Kepala halaman penyanyi: fotonya selebar halaman, dengan nama besar di
/// atasnya.
fn artist_header(ui: &mut Ui, cx: &mut Cx<'_>, page: &Page) {
    let width = ui.available_width();
    let height = (width * 0.36).clamp(250.0, 330.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let _inks = theme::over_picture();
    let url = page.thumbnail.as_deref();
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::accent());
    ui.painter().rect_filled(rect, 24, theme::mix(theme::panel(), color, 0.4));
    match url {
        Some(_) => widgets::wide_cover(ui, cx.images, rect, url, 24.0),
        None => paint::accent(ui.painter(), rect, 24, 0.5),
    }
    let painter = ui.painter();
    let lower = Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.25), rect.max);
    let corners = CornerRadius { nw: 0, ne: 0, sw: 24, se: 24 };
    paint::fade(painter, lower, corners, theme::bg().gamma_multiply(0.92), Side::Bottom);
    paint::fade(painter, rect, 24, theme::bg().gamma_multiply(0.55), Side::Left);

    let texts = Rect::from_min_max(rect.min + vec2(36.0, 24.0), rect.max - vec2(36.0, 30.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 6.0;
    header_buttons(&mut lines, cx, page);
    lines.add_space(12.0);
    if !page.subtitle.is_empty() {
        lines.add(parts::plain_label(
            RichText::new(&page.subtitle).font(theme::regular(15.0)).color(theme::strong().gamma_multiply(0.82)),
        ));
    }
    lines.add(parts::clamped_label(&page.title, theme::bold(56.0), theme::strong(), 1));
}

/// Latar berwarna dari sampul kabur di `rect`, memudar ke warna lembar di
/// bawahnya.
fn backdrop(ui: &mut Ui, cx: &mut Cx<'_>, rect: Rect, url: Option<&str>, radius: u8) {
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::accent());
    let painter = ui.painter();
    painter.rect_filled(rect, radius, theme::mix(theme::panel(), color, 0.42));
    match url.and_then(|url| cx.images.blurred(url)) {
        Some(blurred) => {
            let tint = Color32::WHITE.gamma_multiply(0.7 * blurred.opacity);
            paint::texture(painter, rect, radius, blurred.id, paint::WHOLE, tint);
        }
        None if url.is_none() => paint::accent(painter, rect, radius, 0.4),
        None => {}
    }
    paint::fade(painter, rect, radius, theme::bg().gamma_multiply(0.5), Side::Bottom);
    paint::fade(painter, rect, radius, theme::bg().gamma_multiply(0.35), Side::Left);
}

/// Koleksi: lagu offline, playlist buatan sendiri, pustaka YouTube Music kalau
/// sudah masuk dengan akun Google, lalu lagu yang disukai, album, playlist, dan
/// penyanyi yang disimpan, dan lagu yang baru diputar. Bagian selain pustaka
/// YouTube Music tersimpan di komputer ini.
fn library(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, account: &AccountState) {
    let library = cx.library;
    let own = &cx.playlists.list;
    let kept = &cx.offline.songs;
    if library.is_empty() && own.is_empty() && kept.is_empty() && *account == AccountState::SignedOut {
        parts::notice(ui, EMPTY_LIBRARY, Some(EMPTY_LIBRARY_ACCOUNT), false);
        ui.vertical_centered(|ui| {
            ui.add_space(14.0);
            new_playlist_button(ui, cx, PillLook::Quiet);
        });
        return;
    }
    scrolled(ui, ("koleksi", ""), |ui| {
        library_header(ui, cx);
        let first = Cell::new(true);
        let gap = |ui: &mut Ui| {
            ui.add_space(if first.replace(false) { 22.0 } else { SHELF_GAP });
        };

        if !kept.is_empty() {
            gap(ui);
            offline_songs(ui, state, cx, kept);
        }

        if !own.is_empty() {
            gap(ui);
            parts::shelf(ui, cx, ("koleksi", 2), "Playlist saya", own.iter().map(CardRef::Own), Fit::Page);
        }

        if let AccountState::SignedIn { library: found, .. } = account {
            youtube_library(ui, state, cx, found, &gap);
        }

        if !library.liked.is_empty() {
            gap(ui);
            parts::section_title(ui, "Lagu disukai");
            let shown = if state.all_liked { library.liked.len() } else { LIBRARY_SONGS };
            parts::song_list(ui, cx, &library.liked, shown, Lead::Cover, None);
            if library.liked.len() > LIBRARY_SONGS && !state.all_liked {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(INSET);
                    let label = "Tampilkan semua lagu disukai";
                    if widgets::pill_button(ui, None, label, label, PillLook::Quiet).clicked() {
                        state.all_liked = true;
                    }
                });
            }
        }

        let pages: Vec<&Link> = library.saved.iter().filter(|link| !matches!(link.target, Target::Artist(_))).collect();
        if !pages.is_empty() {
            gap(ui);
            parts::shelf(
                ui,
                cx,
                ("koleksi", 0),
                "Album dan playlist",
                pages.iter().map(|link| CardRef::Link(link)),
                Fit::Page,
            );
        }
        let artists: Vec<&Link> =
            library.saved.iter().filter(|link| matches!(link.target, Target::Artist(_))).collect();
        if !artists.is_empty() {
            gap(ui);
            parts::shelf(ui, cx, ("koleksi", 1), "Penyanyi", artists.iter().map(|link| CardRef::Link(link)), Fit::Page);
        }

        if !library.history.is_empty() {
            gap(ui);
            parts::section_title(ui, "Baru diputar");
            let shown = if state.all_history { library.history.len() } else { LIBRARY_SONGS };
            parts::song_list(ui, cx, &library.history, shown, Lead::Cover, None);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(INSET);
                ui.spacing_mut().item_spacing.x = 10.0;
                if library.history.len() > LIBRARY_SONGS && !state.all_history {
                    let label = "Tampilkan semua riwayat";
                    if widgets::pill_button(ui, None, label, label, PillLook::Quiet).clicked() {
                        state.all_history = true;
                    }
                }
                if widgets::pill_button(ui, None, "Hapus riwayat", "Hapus riwayat putar", PillLook::Quiet).clicked() {
                    cx.actions.push(Action::ClearHistory);
                }
            });
        }

        if !account.is_signed_in() {
            gap(ui);
            parts::section_title(ui, "YouTube Music");
            account_prompt(ui, cx, account);
        }
    });
}

/// Lagu yang tersimpan offline dan yang sedang disimpan, dengan jumlahnya di
/// samping judulnya.
fn offline_songs(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, songs: &[Song]) {
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        ui.add(parts::plain_label(RichText::new("Offline").font(theme::bold(22.0)).color(theme::text())));
        let count = format!("{} dari {LIMIT}", songs.len());
        ui.add(parts::plain_label(RichText::new(count).font(theme::regular(13.5)).color(theme::muted())));
    });
    ui.add_space(4.0);
    let shown = if state.all_offline { songs.len() } else { OFFLINE_SONGS };
    parts::song_list(ui, cx, songs, shown, Lead::Cover, None);
    if songs.len() > shown {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(INSET);
            let label = "Tampilkan semua lagu offline";
            if widgets::pill_button(ui, None, label, label, PillLook::Quiet).clicked() {
                state.all_offline = true;
            }
        });
    }
}

/// Pustaka YouTube Music akun yang dipakai: playlist, album, penyanyi yang
/// diikuti, dan riwayat putar.
fn youtube_library(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    found: &Load<AccountLibrary>,
    gap: &dyn Fn(&mut Ui),
) {
    let found = match found {
        Load::Loading => {
            gap(ui);
            parts::section_title(ui, "YouTube Music");
            return parts::section_note(ui, "Memuat pustaka YouTube Music", true);
        }
        Load::Failed { offline, .. } => {
            gap(ui);
            parts::section_title(ui, "YouTube Music");
            let text = if *offline {
                "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi."
            } else {
                "Pustaka YouTube Music tidak bisa dimuat."
            };
            parts::section_note(ui, text, false);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(INSET);
                let label = "Coba lagi";
                if widgets::pill_button(ui, None, label, "Muat ulang pustaka YouTube Music", PillLook::Quiet).clicked()
                {
                    cx.actions.push(Action::Retry);
                }
            });
            return;
        }
        Load::Ready(found) if found.is_empty() => {
            gap(ui);
            parts::section_title(ui, "YouTube Music");
            return parts::section_note(ui, "Pustaka YouTube Music akun ini masih kosong.", false);
        }
        Load::Ready(found) => found,
    };

    let shelves = [
        (0, "Playlist YouTube Music", &found.playlists),
        (1, "Album YouTube Music", &found.albums),
        (2, "Penyanyi yang diikuti", &found.artists),
    ];
    for (index, title, links) in shelves {
        if !links.is_empty() {
            gap(ui);
            parts::shelf(ui, cx, ("koleksi-youtube", index), title, links.iter().map(CardRef::Link), Fit::Page);
        }
    }
    if !found.history.is_empty() {
        gap(ui);
        parts::section_title(ui, "Riwayat YouTube Music");
        let shown = if state.all_youtube_history { found.history.len() } else { LIBRARY_SONGS };
        parts::song_list(ui, cx, &found.history, shown, Lead::Cover, None);
        if found.history.len() > LIBRARY_SONGS && !state.all_youtube_history {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(INSET);
                let label = "Tampilkan semua riwayat YouTube Music";
                if widgets::pill_button(ui, None, label, label, PillLook::Quiet).clicked() {
                    state.all_youtube_history = true;
                }
            });
        }
    }
}

/// Ajakan masuk dengan akun Google di halaman Koleksi, menurut keadaan
/// akunnya.
fn account_prompt(ui: &mut Ui, cx: &mut Cx<'_>, account: &AccountState) {
    let (text, button) = match account {
        AccountState::SigningIn => return parts::section_note(ui, SIGNING_IN, true),
        AccountState::Checking => return parts::section_note(ui, CHECKING, true),
        AccountState::Expired => (SESSION_EXPIRED.to_owned(), "Masuk lagi"),
        AccountState::Failed(detail) => (format!("Masuk belum berhasil. {detail}"), "Coba masuk lagi"),
        _ => (
            "Masuk dengan akun Google untuk membawa playlist, album, dan riwayat YouTube Music Anda ke sini."
                .to_owned(),
            "Masuk dengan Google",
        ),
    };
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        ui.add(Label::new(RichText::new(text).font(theme::regular(13.5)).color(theme::muted())).wrap());
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        if widgets::pill_button(ui, None, button, button, PillLook::Primary).clicked() {
            cx.actions.push(Action::SignIn);
        }
    });
}

/// Tombol untuk membuat playlist sendiri yang masih kosong.
fn new_playlist_button(ui: &mut Ui, cx: &mut Cx<'_>, look: PillLook) {
    if widgets::pill_button(ui, Some(Icon::Plus), own::NEW, own::NEW, look).clicked() {
        cx.actions.push(Action::AskPlaylist(own::Ask::Create(Vec::new())));
    }
}

/// Kepala halaman Koleksi: bidang aksen redup, jumlah isinya, dan tombol untuk
/// memutar semua lagu yang disukai dan membuat playlist.
fn library_header(ui: &mut Ui, cx: &mut Cx<'_>) {
    let library = cx.library;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 210.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 24, theme::surface());
    paint::accent(painter, rect, 24, 0.3);

    let artists = library.saved.iter().filter(|link| matches!(link.target, Target::Artist(_))).count();
    let counts = [
        (cx.playlists.list.len(), "playlist sendiri"),
        (library.liked.len(), "lagu disukai"),
        (cx.offline.songs.len(), "lagu offline"),
        (library.saved.len() - artists, "album dan playlist"),
        (artists, "penyanyi"),
    ];
    let summary: Vec<String> =
        counts.iter().filter(|(count, _)| *count > 0).map(|(count, noun)| format!("{count} {noun}")).collect();

    let texts = Rect::from_min_max(rect.min + vec2(36.0, 24.0), rect.max - vec2(36.0, 28.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 6.0;
    lines.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if !library.liked.is_empty() {
            let label = "Putar lagu disukai";
            if widgets::pill_button(ui, Some(Icon::Play), label, label, PillLook::Primary).clicked() {
                cx.actions.push(Action::Play { songs: library.liked.clone(), index: 0 });
            }
        }
        new_playlist_button(ui, cx, PillLook::Outline);
    });
    lines.add_space(10.0);
    if !summary.is_empty() {
        lines.add(parts::plain_label(
            RichText::new(summary.join(", ")).font(theme::regular(15.0)).color(theme::strong().gamma_multiply(0.82)),
        ));
    }
    lines.add(parts::plain_label(RichText::new("Koleksi").font(theme::bold(48.0)).color(theme::strong())));
}
