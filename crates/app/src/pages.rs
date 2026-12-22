//! Isi tiap halaman: beranda dengan spanduknya, hasil cari, Koleksi, halaman
//! album, playlist, dan penyanyi, serta halaman lagu yang sedang diputar.

use std::cell::Cell;
use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Line, Lyrics, Source};
use bftx_musik_core::model::{AccountLibrary, Link, Page, Shelf, Song, Target};
use bftx_musik_core::player::Status;
use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Id, Label, Layout, Margin, Rect, Response, RichText, Role,
    ScrollArea, Sense, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::paint::{self, Side};
use crate::parts::{self, CardRef, Cx, INSET, Lead, Look};
use crate::theme;
use crate::view::{AccountState, Action, Content, Load, Route, SearchResults, ViewState};
use crate::widgets::{self, CoverShape, Icon, PillLook};

const EMPTY_SEARCH: &str = "Ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu tekan Enter.";
const NOTHING_PLAYING: &str = "Belum ada lagu yang diputar. Pilih lagu dari Beranda atau dari hasil pencarian.";
const EMPTY_LIBRARY: &str =
    "Koleksi masih kosong. Tekan tanda hati di baris lagu, atau Simpan di halaman album, playlist, dan penyanyi.";
const EMPTY_LIBRARY_ACCOUNT: &str =
    "Playlist dan riwayat YouTube Music Anda bisa tampil di sini setelah masuk dengan akun Google di Pengaturan.";
/// Penjelasan sebelum masuk dengan akun Google.
const SIGN_IN_ABOUT: &str = "Masuk dengan akun Google untuk membuka playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music Anda di Koleksi. Halaman masuknya halaman Google sendiri di jendela terpisah, jadi BFTX Musik tidak melihat kata sandi Anda.";
const SIGN_IN_RISK: &str = "Yang disimpan hanya kuki sesi untuk youtube.com, terenkripsi untuk akun Windows ini. YouTube tidak mengizinkan aplikasi tidak resmi memakai akun, jadi Google bisa saja membatasi akun yang dipakai di sini.";
const SIGNING_IN: &str = "Selesaikan masuk di jendela Google. Jendela itu tertutup sendiri setelah selesai.";
const SESSION_EXPIRED: &str =
    "YouTube tidak mengenali sesi Google yang tersimpan lagi. Masuk lagi untuk membuka pustaka YouTube Music.";
/// Lagu disukai dan riwayat yang tampil sebelum diminta tampil semua.
const LIBRARY_SONGS: usize = 8;

/// Jarak isi halaman dari tepi kiri dan kanan lembar isi.
const PAD: f32 = 22.0;
/// Jarak antar rak.
const SHELF_GAP: f32 = 26.0;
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

/// Yang tampil di samping sampul besar di halaman Sedang diputar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Beside {
    #[default]
    Lyrics,
    Queue,
}

/// Menggambar halaman yang sedang dibuka.
pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    match content.route {
        Route::Home => home(ui, state, cx, content.home),
        Route::Search => search(ui, state, cx, content.search),
        Route::Library => library(ui, state, cx, content.account),
        Route::Playing => playing(ui, state, cx, content),
        Route::Settings => settings(ui, cx, content),
        Route::Page(target) => page(ui, cx, target, content.page),
    }
}

/// Isi halaman yang bisa digulung. Tiap halaman punya posisi gulungnya
/// sendiri, jadi kembali ke halaman sebelumnya kembali ke tempat yang sama.
fn scrolled(ui: &mut Ui, salt: (&str, &str), add_contents: impl FnOnce(&mut Ui)) {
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
fn shelves_below(ui: &mut Ui, cx: &mut Cx<'_>, salt: &str, shelves: &[Shelf], gap_first: bool) {
    for (index, shelf) in shelves.iter().enumerate() {
        if index > 0 || gap_first {
            ui.add_space(SHELF_GAP);
        }
        parts::shelf(ui, cx, (salt, index), &shelf.title, shelf.cards.iter().map(CardRef::from));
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
        .filter(|shelf| parts::look_of(shelf.cards.iter().map(CardRef::from)) != Look::Videos)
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
        ui.ctx().request_repaint();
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
            RichText::new(subtitle).font(theme::regular(15.0)).color(theme::WHITE.gamma_multiply(0.8)),
        ));
    }
    lines.add(parts::clamped_label(card.title(), theme::bold(40.0), theme::WHITE, 2));
    lines.add_space(4.0);
    lines.add(parts::plain_label(
        RichText::new(&feature.shelf.title).font(theme::semibold(13.5)).color(theme::WHITE.gamma_multiply(0.7)),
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
                ui.painter().rect_filled(dot, DOT / 2.0, Color32::from_white_alpha(alpha));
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
    layer.set_opacity(opacity);
    let url = card.thumbnail();
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    let painter = layer.painter();
    painter.rect_filled(rect, BANNER_RADIUS, theme::mix(theme::PANEL, color, 0.45));
    match url.and_then(|url| cx.images.blurred(url)) {
        Some(blurred) => {
            let tint = Color32::WHITE.gamma_multiply(0.85 * blurred.opacity);
            paint::texture(painter, rect, BANNER_RADIUS, blurred.id, paint::WHOLE, tint);
        }
        None if url.is_none() => paint::accent(painter, rect, BANNER_RADIUS, 0.55),
        None => {}
    }
    paint::fade(painter, rect, BANNER_RADIUS, theme::BG.gamma_multiply(0.8), Side::Left);
    let lower = Rect::from_min_max(pos2(rect.left(), rect.center().y), rect.max);
    let corners = CornerRadius { nw: 0, ne: 0, sw: BANNER_RADIUS, se: BANNER_RADIUS };
    paint::fade(painter, lower, corners, theme::BG.gamma_multiply(0.5), Side::Bottom);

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
                    parts::shelf(ui, cx, ("cari", index), title, links.iter().map(CardRef::Link));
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
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    let painter = ui.painter();
    painter.rect_filled(rect, 20, theme::mix(theme::SURFACE, color, 0.16 + 0.08 * lit));
    paint::fade(painter, rect, 20, color.gamma_multiply(0.22), Side::Top);

    let shape = CardRef::Link(link).shape();
    let picture = Rect::from_min_size(rect.min + vec2(24.0, 24.0), Vec2::splat(PICTURE));
    paint::glow(ui.painter(), picture, widgets::radius_of(picture, shape), Color32::from_black_alpha(140), 24);
    widgets::cover(ui, cx.images, picture, url, shape);

    let texts = Rect::from_min_max(pos2(rect.left() + 24.0, picture.bottom() + 14.0), rect.max - vec2(24.0, 18.0));
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 8.0;
    lines.add(parts::clamped_label(&link.title, theme::bold(30.0), theme::WHITE, 1));
    let kind = kind_of(&link.target, &link.subtitle);
    let chip = lines.painter().layout_no_wrap(kind, theme::semibold(12.5), theme::WHITE);
    let (chip_rect, _) = lines.allocate_exact_size(chip.size() + vec2(20.0, 10.0), Sense::hover());
    lines.painter().rect_filled(chip_rect, chip_rect.height() / 2.0, Color32::from_black_alpha(90));
    lines.painter().galley(chip_rect.min + vec2(10.0, 5.0), chip, theme::WHITE);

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

/// Tombol di kepala halaman: Putar, kalau halamannya punya lagu, dan Simpan.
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
    });
}

/// Kepala halaman album dan playlist: sampul besar di atas latar warna
/// sampulnya, judul, keterangan, dan tombol putar.
fn page_header(ui: &mut Ui, cx: &mut Cx<'_>, page: &Page) {
    const COVER: f32 = 220.0;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, COVER + 56.0), Sense::hover());
    let url = page.thumbnail.as_deref();
    backdrop(ui, cx, rect, url, 24);

    let cover = Rect::from_min_size(rect.min + vec2(28.0, 28.0), Vec2::splat(COVER));
    paint::glow(ui.painter(), cover, widgets::radius_of(cover, CoverShape::Square), Color32::from_black_alpha(160), 36);
    widgets::cover(ui, cx.images, cover, url, CoverShape::Square);

    // Teksnya disusun dari bawah, supaya tombol putar sejajar dengan dasar
    // sampul berapa pun panjang judulnya.
    let texts = Rect::from_min_max(pos2(cover.right() + 28.0, cover.top()), pos2(rect.right() - 28.0, cover.bottom()));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 6.0;
    header_buttons(&mut lines, cx, page);
    lines.add_space(10.0);
    // Jenisnya sudah ditampilkan di atas judul, jadi tidak diulang di sini.
    let kind = kind_of(&page.target, &page.subtitle);
    let details = page.subtitle.strip_prefix(&format!("{kind} \u{2022} ")).unwrap_or(&page.subtitle);
    if !details.is_empty() {
        lines.add(parts::clamped_label(details, theme::regular(14.5), theme::WHITE.gamma_multiply(0.8), 2));
    }
    lines.add(parts::clamped_label(&page.title, theme::bold(44.0), theme::WHITE, 2));
    lines.add(parts::plain_label(
        RichText::new(kind).font(theme::semibold(13.5)).color(theme::WHITE.gamma_multiply(0.75)),
    ));
}

/// Kepala halaman penyanyi: fotonya selebar halaman, dengan nama besar di
/// atasnya.
fn artist_header(ui: &mut Ui, cx: &mut Cx<'_>, page: &Page) {
    let width = ui.available_width();
    let height = (width * 0.36).clamp(250.0, 330.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let url = page.thumbnail.as_deref();
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    ui.painter().rect_filled(rect, 24, theme::mix(theme::PANEL, color, 0.4));
    match url {
        Some(_) => widgets::wide_cover(ui, cx.images, rect, url, 24.0),
        None => paint::accent(ui.painter(), rect, 24, 0.5),
    }
    let painter = ui.painter();
    let lower = Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.25), rect.max);
    let corners = CornerRadius { nw: 0, ne: 0, sw: 24, se: 24 };
    paint::fade(painter, lower, corners, theme::BG.gamma_multiply(0.92), Side::Bottom);
    paint::fade(painter, rect, 24, theme::BG.gamma_multiply(0.55), Side::Left);

    let texts = Rect::from_min_max(rect.min + vec2(36.0, 24.0), rect.max - vec2(36.0, 30.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 6.0;
    header_buttons(&mut lines, cx, page);
    lines.add_space(12.0);
    if !page.subtitle.is_empty() {
        lines.add(parts::plain_label(
            RichText::new(&page.subtitle).font(theme::regular(15.0)).color(theme::WHITE.gamma_multiply(0.82)),
        ));
    }
    lines.add(parts::clamped_label(&page.title, theme::bold(56.0), theme::WHITE, 1));
}

/// Latar berwarna dari sampul kabur di `rect`, memudar ke warna lembar di
/// bawahnya.
fn backdrop(ui: &mut Ui, cx: &mut Cx<'_>, rect: Rect, url: Option<&str>, radius: u8) {
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, theme::mix(theme::PANEL, color, 0.42));
    match url.and_then(|url| cx.images.blurred(url)) {
        Some(blurred) => {
            let tint = Color32::WHITE.gamma_multiply(0.7 * blurred.opacity);
            paint::texture(painter, rect, radius, blurred.id, paint::WHOLE, tint);
        }
        None if url.is_none() => paint::accent(painter, rect, radius, 0.4),
        None => {}
    }
    paint::fade(painter, rect, radius, theme::BG.gamma_multiply(0.5), Side::Bottom);
    paint::fade(painter, rect, radius, theme::BG.gamma_multiply(0.35), Side::Left);
}

/// Koleksi: pustaka YouTube Music kalau sudah masuk dengan akun Google, lalu
/// lagu yang disukai, album, playlist, dan penyanyi yang disimpan, dan lagu
/// yang baru diputar. Bagian selain pustaka YouTube Music tersimpan di
/// komputer ini.
fn library(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, account: &AccountState) {
    let library = cx.library;
    if library.is_empty() && *account == AccountState::SignedOut {
        return parts::notice(ui, EMPTY_LIBRARY, Some(EMPTY_LIBRARY_ACCOUNT), false);
    }
    scrolled(ui, ("koleksi", ""), |ui| {
        library_header(ui, cx);
        let first = Cell::new(true);
        let gap = |ui: &mut Ui| {
            ui.add_space(if first.replace(false) { 22.0 } else { SHELF_GAP });
        };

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
            parts::shelf(ui, cx, ("koleksi", 0), "Album dan playlist", pages.iter().map(|link| CardRef::Link(link)));
        }
        let artists: Vec<&Link> =
            library.saved.iter().filter(|link| matches!(link.target, Target::Artist(_))).collect();
        if !artists.is_empty() {
            gap(ui);
            parts::shelf(ui, cx, ("koleksi", 1), "Penyanyi", artists.iter().map(|link| CardRef::Link(link)));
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
            parts::shelf(ui, cx, ("koleksi-youtube", index), title, links.iter().map(CardRef::Link));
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
        ui.add(Label::new(RichText::new(text).font(theme::regular(13.5)).color(theme::MUTED)).wrap());
    });
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        if widgets::pill_button(ui, None, button, button, PillLook::Primary).clicked() {
            cx.actions.push(Action::SignIn);
        }
    });
}

/// Kepala halaman Koleksi: bidang pink redup, jumlah isinya, dan tombol untuk
/// memutar semua lagu yang disukai.
fn library_header(ui: &mut Ui, cx: &mut Cx<'_>) {
    let library = cx.library;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 210.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 24, theme::SURFACE);
    paint::accent(painter, rect, 24, 0.3);

    let artists = library.saved.iter().filter(|link| matches!(link.target, Target::Artist(_))).count();
    let counts = [
        (library.liked.len(), "lagu disukai"),
        (library.saved.len() - artists, "album dan playlist"),
        (artists, "penyanyi"),
    ];
    let summary: Vec<String> =
        counts.iter().filter(|(count, _)| *count > 0).map(|(count, noun)| format!("{count} {noun}")).collect();

    let texts = Rect::from_min_max(rect.min + vec2(36.0, 24.0), rect.max - vec2(36.0, 28.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 6.0;
    if !library.liked.is_empty() {
        let label = "Putar lagu disukai";
        if widgets::pill_button(&mut lines, Some(Icon::Play), label, label, PillLook::Primary).clicked() {
            cx.actions.push(Action::Play { songs: library.liked.clone(), index: 0 });
        }
        lines.add_space(10.0);
    }
    if !summary.is_empty() {
        lines.add(parts::plain_label(
            RichText::new(summary.join(", ")).font(theme::regular(15.0)).color(theme::WHITE.gamma_multiply(0.82)),
        ));
    }
    lines.add(parts::plain_label(RichText::new("Koleksi").font(theme::bold(48.0)).color(theme::WHITE)));
}

/// Lagu yang sedang diputar: sampul besar di atas latar warna sampulnya, dan
/// di sampingnya liriknya atau antreannya.
fn playing(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    let Some(song) = cx.playing().cloned() else {
        return parts::notice(ui, NOTHING_PLAYING, None, false);
    };
    let queue = content.queue;
    let area = ui.max_rect();
    let url = song.thumbnail.as_deref();
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);

    // Latar: sampul kabur memenuhi lembar isi.
    let painter = ui.painter();
    painter.rect_filled(area, 18, theme::mix(theme::PANEL, color, 0.4));
    if let Some(blurred) = url.and_then(|url| cx.images.blurred(url)) {
        let tint = Color32::WHITE.gamma_multiply(0.6 * blurred.opacity);
        paint::texture(painter, area, 18, blurred.id, paint::WHOLE, tint);
    }
    painter.rect_filled(area, 18, Color32::from_black_alpha(70));
    paint::fade(painter, area, 18, theme::BG.gamma_multiply(0.7), Side::Bottom);

    // Baris yang ditandai: urutan dari pemutar, selama lagunya memang cocok
    // dengan antrean yang kita pegang.
    let current =
        Some(cx.player.index).filter(|&index| queue.get(index).is_some_and(|queued| queued.video_id == song.video_id));

    let inner = area.shrink2(vec2(36.0, 30.0));
    let wide = inner.width() >= 680.0;
    let side = if wide {
        (inner.height() - 150.0).min(inner.width() * 0.42).clamp(170.0, 420.0)
    } else {
        (inner.width() * 0.32).clamp(120.0, 180.0)
    };
    let cover = Rect::from_min_size(inner.min + vec2(0.0, 4.0), Vec2::splat(side));
    paint::glow(ui.painter(), cover, widgets::radius_of(cover, CoverShape::Square), color.gamma_multiply(0.55), 60);
    widgets::cover(ui, cx.images, cover, url, CoverShape::Square);

    let texts = if wide {
        Rect::from_min_max(pos2(cover.left(), cover.bottom() + 22.0), pos2(cover.right(), inner.bottom()))
    } else {
        Rect::from_min_max(pos2(cover.right() + 24.0, cover.top()), pos2(inner.right(), cover.bottom()))
    };
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 6.0;
    lines.add(parts::clamped_label(&song.title, theme::bold(28.0), theme::WHITE, 2));
    // Nama penyanyi dan album membuka halamannya.
    parts::artist_links(&mut lines, cx.actions, &song, theme::semibold(16.0), theme::WHITE.gamma_multiply(0.82));
    if let Some(album) = &song.album {
        let (font, color) = (theme::regular(14.0), theme::WHITE.gamma_multiply(0.6));
        match &album.browse_id {
            Some(id) => {
                let link = parts::link_label(&mut lines, &album.name, font, color);
                link.widget_info(|| WidgetInfo::labeled(Role::Link, true, format!("Buka album {}", album.name)));
                if link.clicked() {
                    cx.actions.push(Action::Go(Route::Page(Target::Album(id.clone()))));
                }
            }
            None => {
                lines.add(parts::clamped_label(&album.name, font, color, 1));
            }
        }
    }

    // Lirik atau antrean di panel tembus pandang.
    let panel = if wide {
        Rect::from_min_max(pos2(cover.right() + 36.0, inner.top()), inner.max)
    } else {
        Rect::from_min_max(pos2(inner.left(), cover.bottom() + 24.0), inner.max)
    };
    if panel.width() < 200.0 || panel.height() < 120.0 {
        return;
    }
    ui.painter().rect_filled(panel, 20, Color32::from_black_alpha(80));
    let inside = panel.shrink2(vec2(14.0, 12.0));
    let tabs_rect = Rect::from_min_size(inside.min, vec2(inside.width(), 38.0));
    let mut tabs = ui.new_child(UiBuilder::new().max_rect(tabs_rect).layout(Layout::left_to_right(Align::Center)));
    tabs.spacing_mut().item_spacing.x = 8.0;
    for (beside, label) in [(Beside::Lyrics, "Lirik"), (Beside::Queue, "Antrean")] {
        if tab(&mut tabs, label, state.beside == beside).clicked() && state.beside != beside {
            state.beside = beside;
            state.beside_since = ui.input(|input| input.time);
        }
    }
    // Isi tab yang baru dipilih memudar masuk sambil naik sedikit.
    let shown = crate::gerak::progress(ui.ctx(), state.beside_since, crate::gerak::PAGE);
    let body = Rect::from_min_max(pos2(inside.left(), tabs_rect.bottom() + 10.0), inside.max);
    let lifted = body.translate(vec2(0.0, (1.0 - shown) * 10.0));
    let mut body_ui = ui.new_child(UiBuilder::new().max_rect(lifted).layout(Layout::top_down(Align::Min)));
    body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
    body_ui.set_opacity(shown);
    match state.beside {
        Beside::Lyrics => lyrics_view(&mut body_ui, state, cx, &song, content.lyrics),
        Beside::Queue => {
            ScrollArea::vertical().id_salt("antrean").auto_shrink([false, false]).show(&mut body_ui, |ui| {
                ui.set_width(ui.available_width());
                // Lagu sesudah lagu yang diputar bisa dihapus sekaligus.
                let upcoming = current.map_or(0, |current| queue.len().saturating_sub(current + 1));
                if upcoming > 0 {
                    ui.horizontal(|ui| {
                        ui.add_space(parts::INSET);
                        let text = format!("{upcoming} lagu lagi");
                        ui.add(parts::plain_label(RichText::new(text).font(theme::regular(13.0)).color(theme::MUTED)));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let clear = widgets::pill_button(
                                ui,
                                None,
                                "Hapus lagu berikutnya",
                                "Hapus lagu berikutnya dari antrean",
                                PillLook::Quiet,
                            );
                            if clear.clicked() {
                                cx.actions.push(Action::ClearUpcoming);
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                // Klik sebuah lagu pindah ke lagu itu tanpa mengganti antrean.
                let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 2.0);
                for (index, queued) in queue.iter().enumerate() {
                    let is_current = current == Some(index);
                    if parts::song_row(ui, cx, index, queued, Lead::Cover, is_current, Some(index)).clicked() {
                        cx.actions.push(Action::JumpTo(index));
                    }
                }
                ui.spacing_mut().item_spacing.y = spacing;
            });
        }
    }
}

/// Alamat kode sumber dan rilis aplikasi.
const REPOSITORY: &str = "https://github.com/mihdan15/bftx-musik";

/// Halaman Pengaturan: pemutaran, jendela, tempat data, dan keterangan
/// aplikasi.
fn settings(ui: &mut Ui, cx: &mut Cx<'_>, content: &Content<'_>) {
    let settings = content.settings;
    scrolled(ui, ("pengaturan", ""), |ui| {
        ui.add(parts::plain_label(RichText::new("Pengaturan").font(theme::bold(34.0)).color(theme::WHITE)));
        ui.add_space(14.0);

        parts::section_title(ui, "Akun Google");
        ui.add_space(4.0);
        account_settings(ui, cx, content.account);
        ui.add_space(26.0);

        parts::section_title(ui, "Pemutaran");
        ui.add_space(4.0);
        let autoplay = widgets::switch_row(
            ui,
            "Putar lagu serupa setelah antrean habis",
            "Lagu serupa diambil dari radio YouTube Music untuk lagu terakhir di antrean. Tidak berlaku selama antrean diulang.",
            settings.autoplay,
        );
        if autoplay.clicked() {
            cx.actions.push(Action::SetAutoplay(!settings.autoplay));
        }
        ui.add_space(8.0);
        let normalize = widgets::switch_row(
            ui,
            "Samakan kekerasan suara",
            "Lagu yang lebih nyaring dari acuan YouTube dipelankan, jadi pindah lagu tidak tiba-tiba lebih keras.",
            settings.normalize,
        );
        if normalize.clicked() {
            cx.actions.push(Action::SetNormalize(!settings.normalize));
        }

        ui.add_space(26.0);
        parts::section_title(ui, "Jendela");
        ui.add_space(4.0);
        let tray = widgets::switch_row(
            ui,
            "Tutup ke baki sistem",
            "Tombol tutup menyembunyikan jendela dan musik tetap berjalan. Ikonnya ada di baki dekat jam: klik untuk membuka jendela, klik kanan untuk keluar.",
            settings.close_to_tray,
        );
        if tray.clicked() {
            cx.actions.push(Action::SetCloseToTray(!settings.close_to_tray));
        }
        ui.add_space(8.0);
        let start = widgets::switch_row(
            ui,
            "Pintasan di menu Start",
            "Dari pintasan ini Windows mengenali nama BFTX Musik, jadi kontrol media tidak menulis Unknown app. Berlaku setelah aplikasi dibuka lagi.",
            content.start_menu,
        );
        if start.clicked() {
            cx.actions.push(Action::SetStartMenu(!content.start_menu));
        }

        ui.add_space(26.0);
        parts::section_title(ui, "Data");
        ui.add_space(4.0);
        let place = match content.data_folder {
            Some(folder) => format!("Koleksi dan pengaturan tersimpan di {}.", folder.display()),
            None => "Koleksi dan pengaturan tidak disimpan di komputer ini.".to_owned(),
        };
        ui.add(Label::new(RichText::new(place).font(theme::regular(14.0)).color(theme::MUTED)).wrap());
        if content.data_folder.is_some() {
            ui.add_space(10.0);
            let open = widgets::pill_button(ui, None, "Buka folder", "Buka folder data", PillLook::Outline);
            if open.clicked() {
                cx.actions.push(Action::OpenDataFolder);
            }
        }

        ui.add_space(26.0);
        parts::section_title(ui, "Tentang");
        ui.add_space(4.0);
        let about = format!(
            "BFTX Musik {}. Pemutar YouTube Music untuk desktop, bisa dipakai dengan atau tanpa akun Google. Lirik dari LRCLIB dan YouTube Music. Kode sumbernya terbuka dengan lisensi GNU GPL versi 3 atau yang lebih baru.",
            env!("CARGO_PKG_VERSION")
        );
        ui.add(Label::new(RichText::new(about).font(theme::regular(14.0)).color(theme::MUTED)).wrap());
        ui.add_space(10.0);
        let github =
            widgets::pill_button(ui, None, "Buka GitHub", "Buka halaman BFTX Musik di GitHub", PillLook::Outline);
        if github.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REPOSITORY));
        }
    });
}

/// Bagian akun Google di Pengaturan: siapa yang sedang masuk dan tombol
/// Keluar, atau penjelasan dan tombol masuk.
fn account_settings(ui: &mut Ui, cx: &mut Cx<'_>, account: &AccountState) {
    let note = |ui: &mut Ui, text: &str| {
        ui.add(Label::new(RichText::new(text).font(theme::regular(14.0)).color(theme::MUTED)).wrap());
    };
    match account {
        AccountState::SignedIn { account, .. } => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (photo, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                widgets::cover(ui, cx.images, photo, account.photo.as_deref(), CoverShape::Round);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    let name = format!("Masuk sebagai {}", account.name);
                    ui.add(parts::plain_label(RichText::new(name).font(theme::semibold(16.0)).color(theme::TEXT)));
                    if let Some(handle) = &account.handle {
                        ui.add(parts::plain_label(
                            RichText::new(handle).font(theme::regular(13.5)).color(theme::MUTED),
                        ));
                    }
                });
            });
            ui.add_space(10.0);
            note(
                ui,
                "Playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music akun ini tampil di Koleksi. Keluar menghapus sesinya dari komputer ini.",
            );
            ui.add_space(10.0);
            if widgets::pill_button(ui, None, "Keluar", "Keluar dari akun Google", PillLook::Outline).clicked() {
                cx.actions.push(Action::SignOut);
            }
        }
        AccountState::SigningIn => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(theme::ACCENT));
                note(ui, SIGNING_IN);
            });
        }
        other => {
            match other {
                AccountState::Expired => {
                    note(ui, SESSION_EXPIRED);
                    ui.add_space(8.0);
                }
                AccountState::Failed(detail) => {
                    note(ui, &format!("Masuk belum berhasil. {detail}"));
                    ui.add_space(8.0);
                }
                _ => {}
            }
            note(ui, SIGN_IN_ABOUT);
            ui.add_space(6.0);
            note(ui, SIGN_IN_RISK);
            ui.add_space(10.0);
            let label = "Masuk dengan Google";
            if widgets::pill_button(ui, None, label, label, PillLook::Primary).clicked() {
                cx.actions.push(Action::SignIn);
            }
        }
    }
}

/// Satu pilihan di atas panel samping halaman Sedang diputar.
fn tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    const HEIGHT: f32 = 34.0;
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(14.0), theme::WHITE);
    let width = galley.size().x + 32.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    let fill = match (active, lit) {
        (true, _) => Color32::from_white_alpha(40),
        (false, true) => Color32::from_white_alpha(18),
        (false, false) => Color32::TRANSPARENT,
    };
    painter.rect_filled(rect, HEIGHT / 2.0, fill);
    if response.has_focus() {
        painter.rect_stroke(rect, HEIGHT / 2.0, eframe::egui::Stroke::new(1.5, theme::WHITE), StrokeKind::Inside);
    }
    let color = if active || lit { theme::WHITE } else { theme::WHITE.gamma_multiply(0.6) };
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Lirik lagu yang sedang diputar. Liriknya diminta saat pertama kali
/// ditampilkan.
fn lyrics_view(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, song: &Song, lyrics: Option<&Load<Option<Found>>>) {
    let Some(lyrics) = lyrics else {
        cx.actions.push(Action::NeedLyrics { song: song.clone(), length: cx.player.duration });
        return parts::notice(ui, "Mencari lirik", None, true);
    };
    match lyrics {
        Load::Loading => parts::notice(ui, "Mencari lirik", None, true),
        Load::Failed { offline, detail } => {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.3).max(16.0));
                let text = if *offline {
                    "Tidak bisa terhubung ke LRCLIB. Periksa sambungan internet, lalu coba lagi."
                } else {
                    "Lirik tidak bisa dimuat."
                };
                ui.add(Label::new(RichText::new(text).font(theme::regular(15.0)).color(theme::MUTED)).wrap());
                ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::FAINT));
                ui.add_space(12.0);
                if widgets::pill_button(ui, None, "Coba lagi", "Coba lagi", PillLook::Quiet).clicked() {
                    cx.actions.push(Action::Retry);
                }
            });
        }
        Load::Ready(None) => parts::notice(ui, "LRCLIB dan YouTube Music belum punya lirik lagu ini.", None, false),
        Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, .. })) => {
            parts::notice(ui, "Lagu ini instrumental, tanpa lirik.", None, false)
        }
        Load::Ready(Some(Found { lyrics: Lyrics::Plain(lines), source })) => {
            ScrollArea::vertical().id_salt(("lirik", song.video_id.as_str())).auto_shrink([false, false]).show(
                ui,
                |ui| {
                    ui.set_width(ui.available_width());
                    let note = "Lirik ini tanpa waktu, jadi tidak mengikuti lagu.";
                    ui.label(RichText::new(note).font(theme::regular(13.0)).color(theme::WHITE.gamma_multiply(0.55)));
                    ui.add_space(10.0);
                    for line in lines {
                        if line.is_empty() {
                            ui.add_space(12.0);
                            continue;
                        }
                        let text =
                            RichText::new(line).font(theme::semibold(20.0)).color(theme::WHITE.gamma_multiply(0.85));
                        ui.add(Label::new(text).wrap().selectable(false));
                    }
                    lyrics_source(ui, source);
                },
            );
        }
        Load::Ready(Some(Found { lyrics: Lyrics::Synced(lines), source })) => {
            synced_lyrics(ui, state, cx, song, lines, source);
        }
    }
}

/// Langkah tombol geser lirik, dalam sepersepuluh detik.
const SHIFT_STEP: i32 = 5;

/// Lirik tersinkron: baris yang sedang dinyanyikan terang, dan daftarnya
/// bergulir mengikutinya. Mengeklik sebuah baris melompat ke sana. Kalau
/// liriknya tidak pas dengan lagu, tombol di bawahnya menggeser semua baris
/// setengah detik lebih cepat atau lebih lambat.
fn synced_lyrics(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, song: &Song, lines: &[Line], source: &Source) {
    let shift = match &state.lyrics_shift {
        Some((id, tenths)) if *id == song.video_id => *tenths,
        _ => 0,
    };
    let moved = Duration::from_millis(u64::from(shift.unsigned_abs()) * 100);
    // Baris tampil lebih cepat: anggap lagunya sudah lebih jauh.
    let position = if shift >= 0 { cx.player.position + moved } else { cx.player.position.saturating_sub(moved) };
    let current = lines.iter().rposition(|line| line.at <= position);
    if cx.player.status == Status::Playing
        && let Some(next) = lines.get(current.map_or(0, |index| index + 1))
    {
        let wait = next.at.saturating_sub(position).max(Duration::from_millis(40));
        ui.ctx().request_repaint_after(wait);
    }

    // Baris terakhir sesudah lagu selesai: waktunya dibuat untuk versi lagu
    // yang lebih panjang.
    let other_version =
        cx.player.duration.zip(lines.last()).is_some_and(|(length, last)| last.at > length + Duration::from_secs(2));

    ScrollArea::vertical().id_salt(("lirik", song.video_id.as_str())).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.add_space(8.0);
        if other_version {
            let note = "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah lirik.";
            let text = RichText::new(note).font(theme::regular(13.0)).color(theme::WHITE.gamma_multiply(0.6));
            ui.add(Label::new(text).wrap());
        }
        for (index, line) in lines.iter().enumerate() {
            if line.text.is_empty() {
                ui.add_space(14.0);
                continue;
            }
            let color = match current {
                Some(now) if now == index => theme::WHITE,
                Some(now) if index < now => theme::WHITE.gamma_multiply(0.5),
                _ => theme::WHITE.gamma_multiply(0.32),
            };
            let text = RichText::new(&line.text).font(theme::bold(24.0)).color(color);
            let response = ui.add(Label::new(text).wrap().selectable(false).sense(Sense::click()));
            if response.hovered() && Some(index) != current {
                ui.painter().rect_stroke(
                    response.rect.expand(4.0),
                    8,
                    eframe::egui::Stroke::new(1.0, Color32::from_white_alpha(40)),
                    StrokeKind::Outside,
                );
            }
            if Some(index) == current {
                let seen = state.lyrics_line.as_ref().is_some_and(|(id, at)| *id == song.video_id && *at == index);
                if !seen {
                    response.scroll_to_me(Some(Align::Center));
                    state.lyrics_line = Some((song.video_id.clone(), index));
                }
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                // Lompat ke saat baris itu tampil, dengan geserannya.
                let target = if shift >= 0 { line.at.saturating_sub(moved) } else { line.at + moved };
                cx.actions.push(Action::Seek(target));
            }
        }
        lyrics_source(ui, source);
        lyrics_shifter(ui, state, song, shift);
    });
}

/// Tombol untuk menggeser waktu lirik, dan geseran yang sedang dipakai.
fn lyrics_shifter(ui: &mut Ui, state: &mut ViewState, song: &Song, shift: i32) {
    let seconds = |tenths: i32| format!("{},{}", tenths.abs() / 10, tenths.abs() % 10);
    let note = match shift {
        0 => "Kalau lirik tidak pas dengan lagu, geser waktunya:".to_owned(),
        shift if shift > 0 => format!("Lirik digeser {} detik lebih cepat.", seconds(shift)),
        shift => format!("Lirik digeser {} detik lebih lambat.", seconds(shift)),
    };
    ui.label(RichText::new(note).font(theme::regular(12.5)).color(theme::WHITE.gamma_multiply(0.45)));
    ui.add_space(6.0);
    let mut changed = None;
    ui.horizontal(|ui| {
        let earlier = "Tampilkan lirik setengah detik lebih cepat";
        if widgets::pill_button(ui, None, "Lebih cepat", earlier, PillLook::Quiet).clicked() {
            changed = Some(shift + SHIFT_STEP);
        }
        let later = "Tampilkan lirik setengah detik lebih lambat";
        if widgets::pill_button(ui, None, "Lebih lambat", later, PillLook::Quiet).clicked() {
            changed = Some(shift - SHIFT_STEP);
        }
        if shift != 0
            && widgets::pill_button(ui, None, "Kembalikan", "Kembalikan waktu lirik", PillLook::Quiet).clicked()
        {
            changed = Some(0);
        }
    });
    if let Some(tenths) = changed {
        state.lyrics_shift = Some((song.video_id.clone(), tenths.clamp(-100, 100)));
        state.lyrics_line = None;
    }
    ui.add_space(12.0);
}

/// Sumber lirik, di bawah lirik.
fn lyrics_source(ui: &mut Ui, source: &Source) {
    let text = match source {
        Source::Lrclib => "Lirik dari LRCLIB".to_owned(),
        Source::YouTube { credit: Some(credit) } => format!("Lirik dari YouTube Music. {credit}"),
        Source::YouTube { credit: None } => "Lirik dari YouTube Music".to_owned(),
    };
    ui.add_space(24.0);
    ui.label(RichText::new(text).font(theme::regular(12.5)).color(theme::WHITE.gamma_multiply(0.45)));
    ui.add_space(12.0);
}
