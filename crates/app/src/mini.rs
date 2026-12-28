//! Mini player berbentuk kartu: jendela yang mengecil menjadi kotak pemutar,
//! dengan sampul, tombol, posisi lagu, dan baris lirik yang sedang dinyanyikan.
//! Bentuk lainnya ada di [`crate::island`], dan memakai bagian-bagian dari
//! sini.
//!
//! Bidang kosongnya menggeser jendela, dan klik dua kali padanya kembali ke
//! jendela besar.

use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Line, Lyrics};
use bftx_musik_core::model::Song;
use bftx_musik_core::player::Status;
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align, Color32, Id, Label, PointerButton, Rect, RichText, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};

use crate::images::Images;
use crate::paint::{self, Side};
use crate::sing::Singing;
use crate::soft::{self, Placing, Soft, Strength};
use crate::store::Settings;
use crate::view::{self, Action, Content, Load, ViewState, WindowAction, clock};
use crate::widgets::{self, ButtonLook, CoverShape, Icon};
use crate::{gerak, parts, playing, theme};

const WIDTH: f32 = 392.0;
const COVER: f32 = 88.0;
/// Jarak isinya dari keempat tepi jendela, dan jarak sampul dari isi di
/// kanannya.
const PAD: f32 = 16.0;
/// Tinggi baris lirik dan baris posisi lagu.
const LYRIC: f32 = 30.0;
const TRACK: f32 = 40.0;
/// Jarak antara dua gambar selama huruf liriknya menyala satu per satu. Untuk
/// huruf sekecil ini kira-kira 30 kali sedetik sudah halus, dan mini player
/// biasanya terbuka berjam-jam.
const LIT_EVERY: Duration = Duration::from_millis(40);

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
        disc(ui, cover);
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
pub(crate) fn disc(ui: &Ui, rect: Rect) {
    ui.painter().rect_filled(rect, widgets::cover_radius(rect.width()), theme::surface());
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
    let quiet = theme::strong().gamma_multiply(0.5);
    let mut sung = None;
    let (text, ink) = match content.lyrics {
        None => {
            actions.push(Action::NeedLyrics { song: song.clone(), length: content.player.duration });
            ("Mencari lirik", quiet)
        }
        Some(Load::Loading) => ("Mencari lirik", quiet),
        Some(Load::Ready(Some(Found { lyrics: Lyrics::Synced(lines), .. }))) => {
            // Sebelum baris pertama dan di jeda tanpa vokal, barisnya kosong.
            let (current, position) = playing::sung(ui, state, content.player, song, lines);
            sung = current.map(|index| (&lines[index], position));
            (sung.map_or("", |(line, _)| line.text.as_str()), theme::strong())
        }
        Some(Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, .. }))) => ("Lagu ini tanpa lirik", quiet),
        Some(Load::Ready(Some(_))) => ("Lirik lagu ini tidak punya waktu", quiet),
        Some(Load::Ready(None)) => ("Belum ada lirik untuk lagu ini", quiet),
        Some(Load::Failed { .. }) => ("Lirik tidak bisa dimuat", quiet),
    };
    if state.ticker.show(ui, row, text, ink, sung) && content.player.status == Status::Playing {
        ui.ctx().request_repaint_after(LIT_EVERY);
    }
}

/// Baris lirik di tengah mini player. Baris yang diganti naik sambil mengabur
/// sampai hilang, lalu penggantinya naik dari bawah sambil menajam. Hurufnya
/// menyala satu per satu mengikuti nyanyiannya.
#[derive(Default)]
pub(crate) struct Ticker {
    said: Option<Said>,
    before: Option<Said>,
    /// Kapan barisnya terakhir berganti.
    since: f64,
}

struct Said {
    text: String,
    ink: Color32,
    soft: Option<Soft>,
}

impl Ticker {
    /// Lama satu baris berganti, dan sejauh mana barisnya naik.
    const TIME: f64 = 0.45;
    const RISE: f32 = 12.0;
    /// Bagian dari waktunya sampai baris lamanya hilang, dan kapan baris
    /// barunya mulai muncul.
    const GONE: f32 = 0.5;
    const COMES: f32 = 0.3;

    /// Menggambar `text` di `row`. `sung` barisnya dan posisi lagu, kalau
    /// tulisannya memang baris lirik. Benar selama ada hurufnya yang belum
    /// menyala.
    fn show(&mut self, ui: &mut Ui, row: Rect, text: &str, ink: Color32, sung: Option<(&Line, Duration)>) -> bool {
        if self.said.as_ref().is_none_or(|said| said.text != text) {
            let next = Said { text: text.to_owned(), ink, soft: None };
            self.before = self.said.replace(next);
            self.since = gerak::now(ui);
        }
        let response = ui.interact(row, Id::unique(("mini", "lirik")), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));

        let past = gerak::linear(ui.ctx(), self.since, Ticker::TIME);
        let left = past / Ticker::GONE;
        if left >= 1.0 {
            self.before = None;
        }
        if let Some(before) = &mut self.before {
            before.paint(ui, row, -left * left * Ticker::RISE, left, 1.0 - left, None);
        }
        let came = gerak::ease_out((past - Ticker::COMES) / (1.0 - Ticker::COMES));
        self.said.as_mut().is_some_and(|said| said.paint(ui, row, (1.0 - came) * Ticker::RISE, 1.0 - came, came, sung))
    }
}

impl Said {
    /// Menggambar barisnya `shift` di bawah tempatnya, dengan `blur` dari 0
    /// sampai 1. Baris yang panjang dikecilkan sampai muat, lalu dipotong.
    /// Benar selama ada hurufnya yang belum menyala.
    fn paint(
        &mut self,
        ui: &Ui,
        row: Rect,
        shift: f32,
        blur: f32,
        opacity: f32,
        sung: Option<(&Line, Duration)>,
    ) -> bool {
        const POINTS: f32 = 14.5;
        const SMALLEST: f32 = 0.78;
        let painter = ui.painter();
        let mut job = LayoutJob::simple_singleline(self.text.clone(), theme::semibold(POINTS), self.ink);
        job.wrap = TextWrapping::truncate_at_width(row.width() / SMALLEST);
        let galley = painter.layout_job(job);
        let singing = sung.and_then(|(line, at)| Singing::new(line, &galley, POINTS, at, crate::sing::Look::FULL));
        if self.soft.is_none() && (blur > 0.0 || singing.is_some()) {
            let atlas = ui.ctx().fonts(|fonts| fonts.image());
            self.soft = Soft::new(ui.ctx(), &atlas, &galley, POINTS);
        }
        let scale = (row.width() / galley.size().x.max(1.0)).min(1.0);
        let middle = row.center() + vec2(0.0, shift);
        let place = Placing { origin: middle - galley.size() / 2.0, pivot: middle, scale };
        let strength = Strength { ink: self.ink, opacity, edge: None, singing: singing.as_ref() };
        // Tulisan gelap di tema terang tidak bercahaya.
        if let Some(soft) = self.soft.as_ref().filter(|_| self.ink.r() > 128) {
            soft.glow(painter, &galley, place, &strength);
        }
        soft::paint(painter, &galley, self.soft.as_ref(), blur * soft::MOST, place, &strength);
        singing.is_some_and(|singing| !singing.is_done())
    }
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
