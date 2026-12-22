//! Mini player: jendela yang mengecil menjadi kotak pemutar, dengan sampul,
//! tombol, posisi lagu, dan baris lirik yang sedang dinyanyikan.
//!
//! Bidang kosongnya menggeser jendela, dan klik dua kali padanya kembali ke
//! jendela besar.

use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Lyrics};
use bftx_musik_core::model::Song;
use bftx_musik_core::player::Status;
use eframe::egui::{
    Align, Color32, Id, Label, PointerButton, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use crate::images::Images;
use crate::paint::{self, Side};
use crate::store::Settings;
use crate::view::{Action, Content, Load, ViewState, WindowAction, clock};
use crate::widgets::{self, ButtonLook, CoverShape, Icon};
use crate::{gerak, parts, playing, theme};

const WIDTH: f32 = 392.0;
const COVER: f32 = 92.0;
const PAD: f32 = 14.0;
/// Tinggi baris lirik dan baris posisi lagu.
const LYRIC: f32 = 30.0;
const TRACK: f32 = 30.0;

/// Ukuran jendela mini player. Lebih tinggi kalau baris liriknya tampil.
pub fn size(settings: &Settings) -> Vec2 {
    let lyric = if settings.mini_lyrics { LYRIC } else { 0.0 };
    vec2(WIDTH, PAD + COVER + lyric + TRACK + 8.0)
}

/// Menggambar seluruh jendela sebagai mini player.
pub fn draw(ui: &mut Ui, state: &mut ViewState, images: &mut Images, content: &Content<'_>, actions: &mut Vec<Action>) {
    let window = ui.max_rect();
    let player = content.player;
    let song = player.song.as_ref();
    let url = song.and_then(|song| song.thumbnail.as_deref());

    // Latar: sampul kabur, atau warna tema.
    let blurred = content.settings.blurred_backdrop && song.is_some();
    let _inks = blurred.then(theme::over_picture);
    let painter = ui.painter();
    if blurred {
        let color = url.and_then(|url| images.color(url)).unwrap_or(theme::accent());
        painter.rect_filled(window, 0, theme::mix(theme::panel(), color, 0.4));
        if let Some(blurred) = url.and_then(|url| images.blurred(url)) {
            let tint = Color32::WHITE.gamma_multiply(0.6 * blurred.opacity);
            paint::texture(painter, window, 0, blurred.id, paint::WHOLE, tint);
        }
        painter.rect_filled(window, 0, Color32::from_black_alpha(96));
        paint::fade(painter, window, 0, theme::bg().gamma_multiply(0.6), Side::Bottom);
    } else {
        painter.rect_filled(window, 0, theme::panel());
    }
    painter.rect_stroke(window, 0, Stroke::new(1.0, theme::veil(26)), StrokeKind::Inside);

    let grip = ui.interact(window, Id::unique("pegangan-mini"), Sense::click_and_drag());
    if grip.double_clicked() {
        actions.push(Action::ToggleMini);
    } else if grip.drag_started_by(PointerButton::Primary) {
        actions.push(Action::Window(WindowAction::Drag));
    }

    // Kembali ke jendela besar dan tutup, di pojok kanan atas.
    let button = |right: f32| Rect::from_min_size(pos2(window.right() - right, window.top() + 7.0), Vec2::splat(28.0));
    let id = |salt: &str| Id::unique(("mini", salt));
    let look = ButtonLook::Ghost;
    if widgets::icon_button(ui, button(68.0), id("besar"), Icon::Expand, "Kembali ke jendela besar", look, true)
        .clicked()
    {
        actions.push(Action::ToggleMini);
    }
    if widgets::icon_button(ui, button(37.0), id("tutup"), Icon::Close, "Tutup", look, true).clicked() {
        actions.push(Action::Window(WindowAction::Close));
    }

    let cover = Rect::from_min_size(window.min + vec2(PAD, PAD), Vec2::splat(COVER));
    let texts =
        Rect::from_min_max(pos2(cover.right() + 14.0, cover.top()), pos2(window.right() - 72.0, cover.top() + 44.0));
    let Some(song) = song else {
        painter_disc(ui, cover);
        let text = "Belum ada lagu yang diputar. Kembali ke jendela besar untuk memilih lagu.";
        let mut lines = parts::column(ui, texts.with_max_y(cover.bottom()), Align::Min);
        lines.add(Label::new(RichText::new(text).font(theme::regular(13.5)).color(theme::muted())).wrap());
        return;
    };
    widgets::cover(ui, images, cover, url, CoverShape::Square);

    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(parts::plain_label(RichText::new(&song.title).font(theme::semibold(15.0)).color(theme::strong())));
    let (second, ink) = match (&player.trouble, player.status) {
        (Some(_), _) => ("Lagu ini tidak bisa diputar.".to_owned(), theme::warn()),
        (None, Status::Loading) => ("Memuat lagu".to_owned(), theme::muted()),
        (None, _) => (song.artist_line(), theme::strong().gamma_multiply(0.74)),
    };
    lines.add(parts::plain_label(RichText::new(second).font(theme::regular(13.0)).color(ink)));

    buttons(ui, content, song, cover, actions);
    let mut top = cover.bottom();
    if content.settings.mini_lyrics {
        let row = Rect::from_min_max(pos2(cover.left(), top + 6.0), pos2(window.right() - PAD, top + LYRIC));
        lyric(ui, state, content, song, row, actions);
        top += LYRIC;
    }
    let row = Rect::from_min_max(pos2(cover.left(), top + 4.0), pos2(window.right() - PAD, top + TRACK));
    track(ui, state, content, row, actions);
}

/// Gambar piringan di tempat sampul, selama belum ada lagu.
fn painter_disc(ui: &Ui, rect: Rect) {
    ui.painter().rect_filled(rect, widgets::cover_radius(rect.width()), theme::surface());
    let icon = Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.34));
    widgets::paint_icon(ui.painter(), icon, Icon::Disc, theme::muted());
}

/// Sebelumnya, putar, berikutnya, dan tanda hati, sejajar dengan dasar
/// sampul.
fn buttons(ui: &mut Ui, content: &Content<'_>, song: &Song, cover: Rect, actions: &mut Vec<Action>) {
    const MAIN: f32 = 38.0;
    const SIDE: f32 = 32.0;
    let player = content.player;
    let id = |salt: &str| Id::unique(("mini", salt));
    let y = cover.bottom() - MAIN / 2.0;
    let left = cover.right() + 14.0;
    let at = |x: f32, size: f32| Rect::from_center_size(pos2(x, y), Vec2::splat(size));
    let active = matches!(player.status, Status::Playing | Status::Paused);

    let previous = at(left + SIDE / 2.0 - 4.0, SIDE);
    let look = ButtonLook::Ghost;
    let can_go_back = player.has_previous() || active;
    let name = "Lagu sebelumnya";
    if widgets::icon_button(ui, previous, id("sebelumnya"), Icon::Previous, name, look, can_go_back).clicked() {
        actions.push(Action::Previous);
    }
    let (icon, name, enabled) = match player.status {
        Status::Loading => (Icon::Loading, "Memuat lagu", false),
        Status::Playing => (Icon::Pause, "Jeda", true),
        Status::Paused | Status::Idle => (Icon::Play, "Putar", true),
    };
    let main = at(previous.right() + 10.0 + MAIN / 2.0, MAIN);
    if widgets::icon_button(ui, main, id("putar"), icon, name, ButtonLook::Primary, enabled).clicked() {
        actions.push(Action::TogglePause);
    }
    let next = at(main.right() + 10.0 + SIDE / 2.0, SIDE);
    let name = "Lagu berikutnya";
    if widgets::icon_button(ui, next, id("berikutnya"), Icon::Next, name, look, player.has_next()).clicked() {
        actions.push(Action::Next);
    }
    let liked = content.library.is_liked(&song.video_id);
    let name = if liked { "Batal menyukai lagu yang sedang diputar" } else { "Sukai lagu yang sedang diputar" };
    let heart = at(next.right() + 14.0 + SIDE / 2.0, SIDE);
    if widgets::heart_button(ui, heart, id("suka"), liked, name).clicked() {
        actions.push(Action::ToggleLike(song.clone()));
    }
}

/// Baris lirik yang sedang dinyanyikan. Mengekliknya tidak berbuat apa-apa,
/// jadi jendelanya tetap bisa digeser dari sini.
fn lyric(ui: &mut Ui, state: &mut ViewState, content: &Content<'_>, song: &Song, row: Rect, actions: &mut Vec<Action>) {
    let quiet = theme::strong().gamma_multiply(0.5);
    let (text, ink) = match content.lyrics {
        None => {
            actions.push(Action::NeedLyrics { song: song.clone(), length: content.player.duration });
            ("Mencari lirik", quiet)
        }
        Some(Load::Loading) => ("Mencari lirik", quiet),
        Some(Load::Ready(Some(Found { lyrics: Lyrics::Synced(lines), .. }))) => {
            let timing = playing::timing(ui, state, content.player, song, lines);
            // Sebelum baris pertama dan di jeda tanpa vokal, barisnya kosong.
            (timing.current.map_or("", |index| lines[index].text.as_str()), theme::strong())
        }
        Some(Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, .. }))) => ("Lagu ini tanpa lirik", quiet),
        Some(Load::Ready(Some(_))) => ("Lirik lagu ini tidak punya waktu", quiet),
        Some(Load::Ready(None)) => ("Belum ada lirik untuk lagu ini", quiet),
        Some(Load::Failed { .. }) => ("Lirik tidak bisa dimuat", quiet),
    };
    // Baris yang berganti memudar masuk.
    let now = gerak::now(ui);
    if state.mini_lyric.as_ref().is_none_or(|(shown, _)| shown != text) {
        state.mini_lyric = Some((text.to_owned(), now));
    }
    let since = state.mini_lyric.as_ref().map_or(now, |(_, since)| *since);
    let shown = gerak::progress(ui.ctx(), since, gerak::PAGE);
    let mut area = ui.new_child(eframe::egui::UiBuilder::new().max_rect(row));
    area.set_opacity(shown);
    let label = RichText::new(text).font(theme::semibold(14.0)).color(ink);
    parts::text_in(&mut area, row, Align::Min, label);
}

/// Posisi lagu, dengan waktu berjalan dan panjangnya.
fn track(ui: &mut Ui, state: &mut ViewState, content: &Content<'_>, row: Rect, actions: &mut Vec<Action>) {
    let player = content.player;
    let length = player.duration.filter(|length| !length.is_zero());
    let hours = length.is_some_and(|length| length.as_secs() >= 3600);
    let width = if hours { 54.0 } else { 38.0 };
    let bar = Rect::from_min_max(pos2(row.left() + width, row.top()), pos2(row.right() - width, row.bottom()));
    let sought = state.seek_bar(ui, player, bar, Id::unique(("mini", "posisi")));
    if let Some(position) = sought.chosen {
        actions.push(Action::Seek(position));
    }
    let time = |position: Duration| {
        let text = clock(position.as_secs_f64().round() as u64);
        RichText::new(text).font(theme::mono(11.5)).color(theme::strong().gamma_multiply(0.7))
    };
    parts::text_in(ui, row.with_max_x(bar.left() - 8.0), Align::Min, time(sought.shown));
    if let Some(length) = length {
        parts::text_in(ui, row.with_min_x(bar.right() + 8.0), Align::Max, time(length));
    }
}
