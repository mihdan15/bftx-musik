//! Potongan tampilan yang dipakai lebih dari satu halaman: baris lagu, kartu
//! bersampul, deretan kartu, dan keterangan di tengah halaman.

use bftx_musik_core::model::{Card, Link, Song, Target};
use bftx_musik_core::player::Snapshot;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Color32, CursorIcon, FontId, Label, Layout, Rect, Response, RichText, Role, ScrollArea, Sense, Spinner, Ui,
    UiBuilder, Vec2, WidgetInfo, pos2, scroll_area::ScrollBarVisibility, vec2,
};

use crate::images::Images;
use crate::theme;
use crate::view::{Action, Route, clock};
use crate::widgets::{self, ButtonLook, CoverShape, Icon, PillLook};

/// Yang dibawa tiap potongan tampilan selagi menggambar.
pub struct Cx<'a> {
    pub images: &'a mut Images,
    pub player: &'a Snapshot,
    pub actions: &'a mut Vec<Action>,
}

/// Jarak dari tepi latar baris atau kartu ke isinya. Judul bagian dan kepala
/// halaman dimasukkan sejauh ini juga, supaya sejajar dengan sampul.
pub const INSET: f32 = 10.0;

const OFFLINE: &str = "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi.";

/// Ruang gambar di dalam `rect` yang menyusun isinya dari atas ke bawah.
pub fn column(ui: &mut Ui, rect: Rect, align: Align) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(align)))
}

/// Teks satu baris yang dipotong kalau tidak muat. Tidak bisa diblok, supaya
/// klik padanya sampai ke kendali di bawahnya.
pub fn plain_label(text: RichText) -> Label {
    Label::new(text).truncate().selectable(false)
}

/// Teks yang boleh turun baris sampai `rows` baris, lalu dipotong.
pub fn clamped_label(text: &str, font: FontId, color: Color32, rows: usize) -> Label {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, f32::INFINITY);
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('\u{2026}');
    Label::new(job).wrap().selectable(false)
}

/// Satu baris teks di dalam `rect`, rata kiri atau kanan, di tengah tingginya.
pub fn text_in(ui: &mut Ui, rect: Rect, side: Align, text: RichText) -> Response {
    let layout =
        if side == Align::Max { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
    ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)).add(plain_label(text))
}

/// Satu atau dua baris keterangan di tengah halaman.
pub fn notice(ui: &mut Ui, text: &str, detail: Option<&str>, busy: bool) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.34).max(24.0));
        if busy {
            ui.add(Spinner::new().size(22.0).color(theme::BLUE_LIGHT));
            ui.add_space(6.0);
        }
        ui.label(RichText::new(text).color(theme::MUTED));
        if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
            ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::FAINT));
        }
    });
}

/// Keterangan bahwa isi halaman gagal dimuat, dengan tombol untuk mencoba
/// lagi. Kalau gagalnya karena tidak bisa terhubung, itu yang dikatakan.
pub fn failure(ui: &mut Ui, cx: &mut Cx<'_>, text: &str, offline: bool, detail: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.30).max(24.0));
        ui.label(RichText::new(if offline { OFFLINE } else { text }).color(theme::MUTED));
        if !detail.is_empty() {
            ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::FAINT));
        }
        ui.add_space(10.0);
        if widgets::pill_button(ui, None, "Coba lagi", "Coba lagi", PillLook::Quiet).clicked() {
            cx.actions.push(Action::Retry);
        }
    });
}

/// Judul sebuah bagian di dalam halaman.
pub fn section_title(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        ui.add(plain_label(RichText::new(text).font(theme::bold(19.0)).color(theme::TEXT)));
    });
    ui.add_space(2.0);
}

/// Satu baris keterangan di bawah judul bagian: sedang dimuat, atau gagal.
pub fn section_note(ui: &mut Ui, text: &str, busy: bool) {
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        if busy {
            ui.add(Spinner::new().size(16.0).color(theme::BLUE_LIGHT));
        }
        ui.label(RichText::new(text).font(theme::regular(13.5)).color(theme::MUTED));
    });
}

/// Apa yang tampil di depan judul pada baris lagu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lead {
    /// Nomor urut, untuk album: semua lagunya bersampul sama.
    Number,
    /// Sampul lagu.
    Cover,
}

const ROW_HEIGHT: f32 = 56.0;
const ROW_COVER: f32 = 44.0;

/// Daftar lagu. `shown` lagu pertama digambar. Mengeklik sebuah baris memutar
/// lagu itu dengan seluruh `songs` sebagai antrean.
///
/// `current` menunjuk baris lagu yang sedang diputar. Kalau kosong, baris
/// yang lagunya sama dengan lagu di pemutar yang ditandai.
pub fn song_list(ui: &mut Ui, cx: &mut Cx<'_>, songs: &[Song], shown: usize, lead: Lead, current: Option<usize>) {
    let playing = cx.player.song.as_ref().map(|song| song.video_id.as_str());
    let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 0.0);
    for (index, song) in songs.iter().enumerate().take(shown) {
        let is_current = match current {
            Some(current) => current == index,
            None => playing == Some(song.video_id.as_str()),
        };
        if song_row(ui, cx.images, index, song, lead, is_current).clicked() {
            cx.actions.push(Action::Play { songs: songs.to_vec(), index });
        }
    }
    ui.spacing_mut().item_spacing.y = spacing;
}

/// Satu baris lagu. Seluruh barisnya bisa diklik.
fn song_row(ui: &mut Ui, images: &mut Images, index: usize, song: &Song, lead: Lead, current: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let artists = song.artist_line();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {artists}", song.title)));
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().rect_filled(rect, 10, theme::RAISED);
    }

    let inner = rect.shrink2(vec2(INSET, 0.0));
    let lead_width = if lead == Lead::Number { 34.0 } else { ROW_COVER + 14.0 };
    let (lead_rect, rest) = inner.split_left_right_at_x(inner.left() + lead_width);
    let (rest, length) = rest.split_left_right_at_x(rest.right() - 58.0);
    // Di halaman album semua lagunya dari album itu, jadi namanya tidak
    // diulang di tiap baris.
    let named = song.album.as_ref().filter(|_| lead == Lead::Cover);
    // Di jendela yang lebar, nama album mendapat kolom sendiri.
    let album = named.filter(|_| rest.width() >= 470.0);
    let (texts, album_rect) = match album {
        Some(_) => rest.split_left_right_at_x(rest.left() + rest.width() * 0.56),
        None => (rest, Rect::NOTHING),
    };

    let mark = if current { theme::BLUE_LIGHT } else { theme::WHITE };
    match lead {
        Lead::Number if current || lit => {
            let area = Rect::from_center_size(pos2(lead_rect.left() + 9.0, lead_rect.center().y), Vec2::splat(18.0));
            widgets::paint_icon(ui.painter(), area, Icon::Play, mark);
        }
        Lead::Number => {
            let text = RichText::new((index + 1).to_string()).font(theme::mono(13.0)).color(theme::FAINT);
            text_in(ui, lead_rect, Align::Min, text);
        }
        Lead::Cover => {
            let area =
                Rect::from_min_size(pos2(lead_rect.left(), rect.center().y - ROW_COVER / 2.0), Vec2::splat(ROW_COVER));
            widgets::cover(ui, images, area, song.thumbnail.as_deref(), CoverShape::Square);
            if current || lit {
                // Sampul diredupkan dan diberi tanda putar.
                let painter = ui.painter();
                painter.rect_filled(area, widgets::cover_radius(ROW_COVER), Color32::from_black_alpha(140));
                widgets::paint_icon(
                    painter,
                    Rect::from_center_size(area.center(), Vec2::splat(20.0)),
                    Icon::Play,
                    mark,
                );
            }
        }
    }

    let details = match (named, album) {
        (Some(named), None) if !artists.is_empty() => format!("{artists} \u{00B7} {}", named.name),
        (Some(named), None) => named.name.clone(),
        _ => artists,
    };
    let title_color = if current { theme::BLUE_LIGHT } else { theme::TEXT };
    let mut lines = column(ui, Rect::from_center_size(texts.center(), vec2(texts.width() - 12.0, 40.0)), Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(plain_label(RichText::new(&song.title).font(theme::semibold(14.5)).color(title_color)));
    lines.add(plain_label(RichText::new(details).font(theme::regular(13.0)).color(theme::MUTED)));

    if let Some(album) = album {
        let text = RichText::new(&album.name).font(theme::regular(13.0)).color(theme::MUTED);
        text_in(ui, album_rect.shrink2(vec2(8.0, 0.0)), Align::Min, text);
    }
    if let Some(seconds) = song.duration_secs {
        let text = RichText::new(clock(u64::from(seconds))).font(theme::mono(12.5)).color(theme::MUTED);
        text_in(ui, length, Align::Max, text);
    }

    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Kartu yang digambar, tanpa menyalin isinya.
#[derive(Clone, Copy)]
pub enum CardRef<'a> {
    Song(&'a Song),
    Link(&'a Link),
}

impl<'a> From<&'a Card> for CardRef<'a> {
    fn from(card: &'a Card) -> CardRef<'a> {
        match card {
            Card::Song(song) => CardRef::Song(song),
            Card::Link(link) => CardRef::Link(link),
        }
    }
}

const CARD_SIDE: f32 = 160.0;
const CARD_WIDTH: f32 = CARD_SIDE + 2.0 * INSET;
const CARD_HEIGHT: f32 = INSET + CARD_SIDE + 10.0 + 19.0 + 2.0 + 17.0 + INSET;
const CARD_GAP: f32 = 4.0;

/// Satu kartu: sampul persegi atau foto bundar, judul, dan keterangan.
fn card(ui: &mut Ui, images: &mut Images, card: CardRef<'_>) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(CARD_WIDTH, CARD_HEIGHT), Sense::click());
    let (title, subtitle, thumbnail, shape) = match card {
        CardRef::Song(song) => (song.title.as_str(), song.artist_line(), song.thumbnail.as_deref(), CoverShape::Square),
        CardRef::Link(link) => {
            let shape = if matches!(link.target, Target::Artist(_)) { CoverShape::Round } else { CoverShape::Square };
            (link.title.as_str(), link.subtitle.clone(), link.thumbnail.as_deref(), shape)
        }
    };
    response.widget_info(|| {
        let name = if subtitle.is_empty() { title.to_owned() } else { format!("{title}, {subtitle}") };
        WidgetInfo::labeled(Role::Button, true, name)
    });
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().rect_filled(rect, 14, theme::RAISED);
    }
    let cover = Rect::from_min_size(rect.min + Vec2::splat(INSET), Vec2::splat(CARD_SIDE));
    widgets::cover(ui, images, cover, thumbnail, shape);
    if lit && matches!(card, CardRef::Song(_)) {
        // Kartu lagu langsung memutar, jadi tanda putarnya ditampilkan.
        let center = cover.right_bottom() - Vec2::splat(28.0);
        let painter = ui.painter();
        painter.circle_filled(center, 19.0, theme::CORAL);
        widgets::paint_icon(painter, Rect::from_center_size(center, Vec2::splat(20.0)), Icon::Play, theme::WHITE);
    }

    let texts = Rect::from_min_max(pos2(cover.left(), cover.bottom() + 10.0), pos2(cover.right(), rect.bottom()));
    let align = if shape == CoverShape::Round { Align::Center } else { Align::Min };
    let mut lines = column(ui, texts, align);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines.add(plain_label(RichText::new(title).font(theme::semibold(14.0)).color(theme::TEXT)));
    if !subtitle.is_empty() {
        lines.add(plain_label(RichText::new(subtitle).font(theme::regular(12.5)).color(theme::MUTED)));
    }

    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu rak: judul, lalu deretan kartu yang bisa digeser ke samping. Tombol
/// gesernya muncul kalau kartunya tidak muat.
///
/// Kartu lagu memutar lagunya, dengan semua lagu di rak itu sebagai antrean.
/// Kartu lain membuka halamannya.
pub fn shelf<'a>(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: (&str, usize),
    title: &str,
    cards: impl Iterator<Item = CardRef<'a>> + Clone,
) {
    // Posisi geser dan batasnya dari bingkai lalu, untuk tombol geser.
    let metrics = ui.make_persistent_id(("rak", salt));
    let [offset, max]: [f32; 2] = ui.data(|data| data.get_temp(metrics)).unwrap_or([0.0, 0.0]);

    const HEADER: f32 = 34.0;
    const ARROW: f32 = 30.0;
    let (_, header) = ui.allocate_space(vec2(ui.available_width(), HEADER));
    let mut title_rect = header.shrink2(vec2(INSET, 0.0));
    let mut turn = 0.0;
    if max > 0.5 {
        let right =
            Rect::from_center_size(pos2(header.right() - INSET - ARROW / 2.0, header.center().y), Vec2::splat(ARROW));
        let left = right.translate(vec2(-(ARROW + 8.0), 0.0));
        title_rect.max.x = left.left() - 12.0;
        let (left_id, right_id) = (metrics.with("kiri"), metrics.with("kanan"));
        let label = format!("Geser {title} ke kiri");
        if widgets::icon_button(ui, left, left_id, Icon::Left, &label, ButtonLook::Raised, offset > 0.5).clicked() {
            turn = -1.0;
        }
        let label = format!("Geser {title} ke kanan");
        if widgets::icon_button(ui, right, right_id, Icon::Right, &label, ButtonLook::Raised, offset < max - 0.5)
            .clicked()
        {
            turn = 1.0;
        }
    }
    text_in(ui, title_rect, Align::Min, RichText::new(title).font(theme::bold(19.0)).color(theme::TEXT));

    let output = ScrollArea::horizontal()
        .id_salt(("rak-geser", salt))
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = CARD_GAP;
                if turn != 0.0 {
                    // Geser sejauh kartu yang muat, dibulatkan ke kartu utuh.
                    let stride = CARD_WIDTH + CARD_GAP;
                    let fits = (ui.clip_rect().width() / stride).floor().max(1.0);
                    ui.scroll_with_delta(vec2(-turn * fits * stride, 0.0));
                }
                for (index, shown) in cards.clone().enumerate() {
                    if !card(ui, cx.images, shown).clicked() {
                        continue;
                    }
                    match shown {
                        CardRef::Link(link) => cx.actions.push(Action::Go(Route::Page(link.target.clone()))),
                        CardRef::Song(_) => {
                            let song_of = |card: CardRef<'a>| match card {
                                CardRef::Song(song) => Some(song),
                                CardRef::Link(_) => None,
                            };
                            let before = cards.clone().take(index).filter_map(song_of).count();
                            let songs = cards.clone().filter_map(song_of).cloned().collect();
                            cx.actions.push(Action::Play { songs, index: before });
                        }
                    }
                }
            });
        });
    let max = (output.content_size.x - output.inner_rect.width()).max(0.0);
    ui.data_mut(|data| data.insert_temp(metrics, [output.state.clamped_offset().x, max]));
}
