//! Mini player berbentuk kartu: jendela yang mengecil menjadi kotak pemutar,
//! dengan sampul, tombol, posisi lagu, dan baris lirik yang sedang dinyanyikan.
//! Bentuk lainnya ada di [`crate::island`], dan memakai bagian-bagian dari
//! sini.
//!
//! Bidang kosongnya menggeser jendela, dan klik dua kali padanya kembali ke
//! jendela besar.

use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Lyrics};
use bftx_musik_core::model::Song;
use bftx_musik_core::player::Status;
use egui::{Align, Color32, Id, Label, PointerButton, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use crate::images::Images;
use crate::paint::{self, Side};
use crate::store::Settings;
use crate::view::{self, Action, Content, Load, ViewState, WindowAction, clock};
use crate::widgets::{self, ButtonLook, CoverShape, Icon};
use crate::{parts, playing, theme};

const WIDTH: f32 = 392.0;
const COVER: f32 = 88.0;
/// Jarak isinya dari keempat tepi jendela, dan jarak sampul dari isi di
/// kanannya.
const PAD: f32 = 16.0;
/// Tinggi baris lirik dan baris posisi lagu.
const LYRIC: f32 = 30.0;
const TRACK: f32 = 40.0;

/// Ukuran jendela mini player. Lebih tinggi kalau baris liriknya tampil.
pub fn size(settings: &Settings) -> Vec2 {
    let lyric = if settings.mini_lyrics { LYRIC } else { 0.0 };
    vec2(WIDTH, PAD + COVER + lyric + TRACK)
}

/// Menggambar seluruh jendela sebagai mini player.
pub fn draw(ui: &mut Ui, state: &mut ViewState, images: &mut Images, content: &Content<'_>, actions: &mut Vec<Action>) {
    let window = ui.max_rect();
    let song = content.player.song.as_ref();
    let url = content.cover;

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

    let cover = Rect::from_min_size(window.min + vec2(PAD, PAD), Vec2::splat(COVER));
    let side = Rect::from_min_max(pos2(cover.right() + PAD, cover.top()), pos2(window.right() - PAD, cover.bottom()));
    corner(ui, side, actions);
    let Some(song) = song else {
        disc(ui, cover, widgets::cover_radius(COVER));
        nothing(ui, side);
        return;
    };
    widgets::cover(ui, images, cover, url, CoverShape::Square);
    names(ui, content, song, side);
    buttons(ui, content, song, side, actions);
    let mut top = cover.bottom();
    if content.settings.mini_lyrics {
        let row = Rect::from_min_max(pos2(cover.left(), top + 6.0), pos2(side.right(), top + LYRIC));
        lyric(ui, state, content, song, row, actions);
        top += LYRIC;
    }
    let row = Rect::from_min_size(pos2(cover.left(), top + 4.0), vec2(side.right() - cover.left(), 26.0));
    track(ui, state, content, row, actions);
}

/// Kembali ke jendela besar dan tutup, di pojok kanan atas `side`. Tanda
/// silangnya sejajar dengan tepi kanannya.
pub(crate) fn corner(ui: &mut Ui, side: Rect, actions: &mut Vec<Action>) {
    let button = |right: f32| Rect::from_center_size(pos2(side.right() - right, side.top() + 9.0), Vec2::splat(28.0));
    let id = |salt: &str| Id::unique(("mini", salt));
    let look = ButtonLook::Ghost;
    let name = "Kembali ke jendela besar";
    if widgets::icon_button(ui, button(37.0), id("besar"), Icon::Expand, name, look, true).clicked() {
        actions.push(Action::ToggleMini);
    }
    if widgets::icon_button(ui, button(6.0), id("tutup"), Icon::Close, "Tutup", look, true).clicked() {
        actions.push(Action::Window(WindowAction::Close));
    }
}

/// Bagian atas `side` di kiri tombol-tombol [`corner`].
fn beside_corner(side: Rect) -> Rect {
    side.with_max_x(side.right() - 56.0)
}

/// Keterangan di tempat judul, selama belum ada lagu.
pub(crate) fn nothing(ui: &mut Ui, side: Rect) {
    let text = "Belum ada lagu yang diputar. Kembali ke jendela besar untuk memilih lagu.";
    let mut lines = parts::column(ui, beside_corner(side), Align::Min);
    lines.add(Label::new(RichText::new(text).font(theme::regular(13.5)).color(theme::muted())).wrap());
}

/// Judul lagu dan penyanyinya, di atas `side`.
pub(crate) fn names(ui: &mut Ui, content: &Content<'_>, song: &Song, side: Rect) {
    let mut lines = parts::column(ui, beside_corner(side).with_max_y(side.top() + 40.0), Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(parts::plain_label(RichText::new(&song.title).font(theme::semibold(15.0)).color(theme::strong())));
    let (second, ink) = second_line(content, song);
    lines.add(parts::plain_label(RichText::new(second).font(theme::regular(13.0)).color(ink)));
}

/// Yang tertulis di bawah judul: penyanyinya, atau apa yang sedang terjadi
/// pada lagunya.
pub(crate) fn second_line(content: &Content<'_>, song: &Song) -> (String, Color32) {
    match (&content.player.trouble, content.player.status) {
        (Some(_), _) => ("Lagu ini tidak bisa diputar.".to_owned(), theme::warn()),
        (None, Status::Loading) => ("Memuat lagu".to_owned(), theme::muted()),
        (None, _) => (song.artist_line(), theme::strong().gamma_multiply(0.74)),
    }
}

/// Gambar piringan di tempat sampul, selama belum ada lagu.
pub(crate) fn disc(ui: &Ui, rect: Rect, radius: f32) {
    ui.painter().rect_filled(rect, radius, theme::surface());
    let icon = Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.34));
    widgets::paint_icon(ui.painter(), icon, Icon::Disc, theme::muted());
}

/// Hati, sebelumnya, putar, berikutnya, dan ulang, berjarak sama di sepanjang
/// dasar `side`. Ikon pertamanya sejajar dengan judul lagu, dan yang terakhir
/// dengan tepi kanannya.
pub(crate) fn buttons(ui: &mut Ui, content: &Content<'_>, song: &Song, side: Rect, actions: &mut Vec<Action>) {
    const MAIN: f32 = 38.0;
    const SMALL: f32 = 32.0;
    /// Setengah lebar gambar hati dan panah ulang di dalam tombolnya.
    const HALF: f32 = 8.5;
    let player = content.player;
    let id = |salt: &str| Id::unique(("mini", salt));
    let look = ButtonLook::Ghost;
    let step = (side.width() - 2.0 * HALF) / 4.0;
    let at = |place: f32, size: f32| {
        let center = pos2(side.left() + HALF + place * step, side.bottom() - MAIN / 2.0);
        Rect::from_center_size(center, Vec2::splat(size))
    };
    let active = matches!(player.status, Status::Playing | Status::Paused);

    let liked = content.library.is_liked(&song.video_id);
    let name = if liked { "Batal menyukai lagu yang sedang diputar" } else { "Sukai lagu yang sedang diputar" };
    if widgets::heart_button(ui, at(0.0, SMALL), id("suka"), liked, name).clicked() {
        actions.push(Action::ToggleLike(song.clone()));
    }
    let (name, enabled) = ("Lagu sebelumnya", player.has_previous() || active);
    if widgets::icon_button(ui, at(1.0, SMALL), id("sebelumnya"), Icon::Previous, name, look, enabled).clicked() {
        actions.push(Action::Previous);
    }
    let (icon, name, enabled) = match player.status {
        Status::Loading => (Icon::Loading, "Memuat lagu", false),
        Status::Playing => (Icon::Pause, "Jeda", true),
        Status::Paused | Status::Idle => (Icon::Play, "Putar", true),
    };
    if widgets::icon_button(ui, at(2.0, MAIN), id("putar"), icon, name, ButtonLook::Primary, enabled).clicked() {
        actions.push(Action::TogglePause);
    }
    let (name, enabled) = ("Lagu berikutnya", player.has_next());
    if widgets::icon_button(ui, at(3.0, SMALL), id("berikutnya"), Icon::Next, name, look, enabled).clicked() {
        actions.push(Action::Next);
    }
    let (icon, name, look) = view::repeat_button(player.repeat);
    if widgets::icon_button(ui, at(4.0, SMALL), id("ulang"), icon, name, look, true).clicked() {
        actions.push(Action::CycleRepeat);
    }
}

/// Baris lirik yang sedang dinyanyikan. Mengekliknya tidak berbuat apa-apa,
/// jadi jendelanya tetap bisa digeser dari sini.
pub(crate) fn lyric(
    ui: &mut Ui,
    state: &mut ViewState,
    content: &Content<'_>,
    song: &Song,
    row: Rect,
    actions: &mut Vec<Action>,
) {
    let text = match content.lyrics {
        None => {
            actions.push(Action::NeedLyrics { song: song.clone(), length: content.player.duration });
            "Mencari lirik"
        }
        Some(Load::Loading) => "Mencari lirik",
        Some(Load::Ready(Some(Found { lyrics: Lyrics::Synced(lines), .. }))) => {
            // Sebelum baris pertama dan di jeda tanpa vokal, barisnya kosong.
            let (current, position) = playing::sung(ui, state, content.player, song, lines);
            let Some(line) = current.map(|index| &lines[index]) else {
                return state.ticker.tell(ui, row, "", theme::strong());
            };
            let again = state.ticker.sing(ui, row, line, position);
            if let Some(again) = again.filter(|_| content.player.status == Status::Playing) {
                ui.ctx().request_repaint_after(again);
            }
            return;
        }
        Some(Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, .. }))) => "Lagu ini tanpa lirik",
        Some(Load::Ready(Some(_))) => "Lirik lagu ini tidak punya waktu",
        Some(Load::Ready(None)) => "Belum ada lirik untuk lagu ini",
        Some(Load::Failed { .. }) => "Lirik tidak bisa dimuat",
    };
    state.ticker.tell(ui, row, text, theme::strong().gamma_multiply(0.5));
}

/// Posisi lagu, dengan waktu berjalan dan panjangnya.
pub(crate) fn track(ui: &mut Ui, state: &mut ViewState, content: &Content<'_>, row: Rect, actions: &mut Vec<Action>) {
    let player = content.player;
    let length = player.duration.filter(|length| !length.is_zero());
    let hours = length.is_some_and(|length| length.as_secs() >= 3600);
    let width = if hours { 60.0 } else { 38.0 };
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
