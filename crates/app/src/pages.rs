//! Isi tiap halaman: beranda dengan spanduknya, hasil cari, halaman album,
//! playlist, dan penyanyi, serta halaman lagu yang sedang diputar.

use std::cell::Cell;
use std::time::Duration;

use bftx_musik_core::model::{Link, Page, Shelf, Song, Target};
use eframe::egui::{
    Align, Color32, CornerRadius, CursorIcon, Frame, Id, Layout, Margin, Rect, RichText, Role, ScrollArea, Sense, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::paint::{self, Side};
use crate::parts::{self, CardRef, Cx, INSET, Lead, Look};
use crate::theme;
use crate::view::{Action, Content, Load, Route, SearchResults, ViewState};
use crate::widgets::{self, CoverShape, Icon, PillLook};

const EMPTY_SEARCH: &str = "Ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu tekan Enter.";
const NOTHING_PLAYING: &str = "Belum ada lagu yang diputar. Pilih lagu dari Beranda atau dari hasil pencarian.";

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

/// Menggambar halaman yang sedang dibuka.
pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    match content.route {
        Route::Home => home(ui, state, cx, content.home),
        Route::Search => search(ui, state, cx, content.search),
        Route::Playing => playing(ui, cx, content.queue),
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
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::VIOLET);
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
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::VIOLET);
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

/// Tombol Putar di kepala halaman, kalau halamannya punya lagu.
fn header_play(ui: &mut Ui, cx: &mut Cx<'_>, page: &Page) {
    if page.songs.is_empty() {
        return;
    }
    let name = format!("Putar {}", page.title);
    if widgets::pill_button(ui, Some(Icon::Play), "Putar", &name, PillLook::Primary).clicked() {
        cx.actions.push(Action::Play { songs: page.songs.clone(), index: 0 });
    }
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
    header_play(&mut lines, cx, page);
    if !page.songs.is_empty() {
        lines.add_space(10.0);
    }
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
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::VIOLET);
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
    header_play(&mut lines, cx, page);
    if !page.songs.is_empty() {
        lines.add_space(12.0);
    }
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
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::VIOLET);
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

/// Lagu yang sedang diputar: sampul besar di atas latar warna sampulnya, dan
/// antrean di sampingnya.
fn playing(ui: &mut Ui, cx: &mut Cx<'_>, queue: &[Song]) {
    let Some(song) = cx.playing().cloned() else {
        return parts::notice(ui, NOTHING_PLAYING, None, false);
    };
    let area = ui.max_rect();
    let url = song.thumbnail.as_deref();
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::VIOLET);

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
    lines.add(parts::clamped_label(&song.artist_line(), theme::semibold(16.0), theme::WHITE.gamma_multiply(0.82), 1));
    if let Some(album) = &song.album {
        lines.add(parts::clamped_label(&album.name, theme::regular(14.0), theme::WHITE.gamma_multiply(0.6), 1));
    }

    // Antrean di panel tembus pandang.
    let list_area = if wide {
        Rect::from_min_max(pos2(cover.right() + 36.0, inner.top()), inner.max)
    } else {
        Rect::from_min_max(pos2(inner.left(), cover.bottom() + 24.0), inner.max)
    };
    if queue.is_empty() || list_area.width() < 200.0 || list_area.height() < 120.0 {
        return;
    }
    ui.painter().rect_filled(list_area, 20, Color32::from_black_alpha(80));
    let mut list = ui
        .new_child(UiBuilder::new().max_rect(list_area.shrink2(vec2(8.0, 12.0))).layout(Layout::top_down(Align::Min)));
    ScrollArea::vertical().id_salt("antrean").auto_shrink([false, false]).show(&mut list, |ui| {
        ui.set_width(ui.available_width());
        ui.add_space(4.0);
        parts::section_title(ui, "Antrean");
        parts::song_list(ui, cx, queue, queue.len(), Lead::Cover, current);
    });
}
