//! Layar lirik: seluruh jendela berisi sampul besar dan lirik yang mengikuti
//! lagu, di atas latar dari warna sampulnya. Gerak barisnya ada di
//! [`crate::roll`].

use bftx_musik_core::lyrics::{Found, Lyrics};
use bftx_musik_core::model::Song;
use bftx_musik_core::player::Status;
use egui::{
    Align, Color32, Id, Layout, Painter, PointerButton, Popup, Rect, RichText, Role, Sense, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::parts::{self, Cx};
use crate::playing::{self, Clock, Extras, Switches};
use crate::roll::{ANCHOR, Lane, Roll};
use crate::view::{self, Action, BAR_HEIGHT, Content, Load, TOP_HEIGHT, ViewState, WindowAction};
use crate::widgets::{self, ButtonLook, CoverShape, Icon};
use crate::{gerak, paint, theme};

/// Lama layarnya memudar masuk, dan sejauh mana isinya naik selama itu.
const OPENING: f64 = 0.28;
const RISE: f32 = 26.0;
/// Lama latar berpindah ke warna sampul lagu berikutnya.
const BACKDROP: f64 = 0.6;
/// Lama sampul dan judul lagu berikutnya memudar masuk.
const ARRIVAL: f64 = 0.35;
/// Lama sampul berpindah antara samping lirik dan tengah layar.
const GLIDE: f32 = 0.35;

/// Tinggi baris keterangan di atas bilah pemutar.
const FOOTER: f32 = 44.0;
/// Terang bagian latar yang paling terang, supaya tulisan di atasnya terbaca.
const BRIGHTEST: f32 = 0.30;

const OTHER_VERSION: &str = "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas.";

/// Keadaan layar lirik selama terbuka.
pub(crate) struct Stage {
    /// Kapan dibuka.
    since: f64,
    /// Lagu yang tampil dan kapan ia mulai tampil.
    song: Option<(String, f64)>,
    backdrop: Backdrop,
    roll: Roll,
}

/// Membesarkan liriknya sampai mengisi jendela, atau mengecilkannya lagi.
pub(crate) fn toggle(state: &mut ViewState, ui: &Ui) {
    if state.stage.is_some() {
        close(state);
    } else {
        state.stage = Some(Stage::opened(gerak::now(ui)));
    }
    ui.ctx().request_repaint();
}

/// Menutup layar lirik kalau terbuka. Halaman di belakangnya memudar masuk.
pub(crate) fn close(state: &mut ViewState) {
    if state.stage.take().is_some() {
        state.page_shown = None;
    }
}

/// Menggambar layar lirik di seluruh jendela.
pub(crate) fn draw(
    ui: &mut Ui,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    actions: &mut Vec<Action>,
) {
    let (Some(mut stage), Some(song)) = (state.stage.take(), &content.player.song) else { return };
    let shrink = stage.show(ui, state, images, content, song, actions);
    state.stage = Some(stage);
    if shrink {
        close(state);
        ui.ctx().request_repaint();
    }
}

/// Letak bagian-bagian layar lirik di jendela.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Places {
    header: Rect,
    footer: Rect,
    bar: Rect,
    /// Sampul di samping lirik, dan ruang judul lagu di bawahnya.
    cover: Rect,
    texts: Rect,
    /// Ukuran huruf judul lagu dan baris lirik.
    title: f32,
    points: f32,
    lane: Rect,
}

impl Places {
    /// `size` ukuran lirik pilihan pengguna. Sampul dan liriknya ikut
    /// membesar bersama jendelanya.
    fn of(window: Rect, size: f32) -> Places {
        let header = window.with_max_y(window.top() + TOP_HEIGHT);
        let bar = window.with_min_y(window.bottom() - BAR_HEIGHT);
        let inner = window.shrink2(vec2((window.width() * 0.05).clamp(32.0, 96.0), 0.0));
        let footer = inner.with_min_y(bar.top() - FOOTER).with_max_y(bar.top());
        let area = inner.with_min_y(header.bottom() + 6.0).with_max_y(footer.top() - 6.0);

        // Judul dua baris dan nama penyanyi harus muat di bawah sampul.
        let title = (area.height() * 0.045).clamp(20.0, 32.0).round();
        let below = 54.0 + 2.6 * title;
        let gap = (window.width() * 0.055).clamp(36.0, 110.0);
        let side = (window.width() * 0.36).min(area.height() - below).clamp(120.0, 1100.0);
        let points = (size * (area.height() / 420.0).clamp(1.1, 2.0)).round();
        let width = (area.width() - side - gap).min(points * 26.0).max(160.0);

        let middle = area.center();
        let corner = pos2(middle.x - (side + gap + width) / 2.0, middle.y - (side + below) / 2.0);
        let cover = Rect::from_min_size(corner, Vec2::splat(side));
        let texts = Rect::from_x_y_ranges(cover.x_range(), cover.bottom() + 22.0..=cover.bottom() + below);
        let lane = Rect::from_min_size(pos2(cover.right() + gap, area.top()), vec2(width, area.height()));
        Places { header, footer, bar, cover, texts, title, points, lane }
    }
}

impl Stage {
    fn opened(now: f64) -> Stage {
        Stage { since: now, song: None, backdrop: Backdrop::default(), roll: Roll::default() }
    }

    /// Melepas gambar barisnya, selama jendelanya tidak tampil.
    pub fn rest(&mut self) {
        self.roll = Roll::default();
    }

    /// Menggambar satu bingkai. Benar kalau diminta dikecilkan lagi.
    fn show(
        &mut self,
        ui: &mut Ui,
        state: &mut ViewState,
        images: &mut Images,
        content: &Content<'_>,
        song: &Song,
        actions: &mut Vec<Action>,
    ) -> bool {
        let window = ui.max_rect();
        let places = Places::of(window, content.settings.lyrics_size.points());
        let blurred = content.settings.blurred_backdrop;
        let _inks = blurred.then(theme::over_cover);
        if blurred {
            self.backdrop.show(ui, images, window, content.cover);
        } else {
            ui.painter().rect_filled(window, 0, theme::panel());
        }

        let opened = gerak::progress(ui.ctx(), self.since, OPENING);
        let rise = vec2(0.0, (1.0 - opened) * RISE);
        let mut inside = ui.new_child(UiBuilder::new().max_rect(window));
        inside.set_opacity(opened);

        // Kalau lagunya tidak punya lirik, sampulnya pindah ke tengah.
        let words = playing::words(content);
        let missing = content.lyrics.filter(|lyrics| words.is_none() && !lyrics.is_loading());
        let id = Id::unique(("sampul-lirik", self.since.to_bits()));
        let alone = ui.ctx().animate_bool_with_time(id, missing.is_some(), GLIDE);
        let aside = vec2(gerak::ease_out(alone) * (window.center().x - places.cover.center().x), 0.0);
        self.song_block(&mut inside, images, content, song, (&places, rise + aside), actions);

        let player = content.player;
        let library = content.library;
        let mut cx = Cx { images, player, library, playlists: content.playlists, offline: content.offline, actions };
        let mut extras = None;
        if let Some(found) = words {
            let timed = matches!(found.lyrics, Lyrics::Synced(_));
            let points = if timed { places.points } else { (places.points * 0.72).round() };
            let below = Extras { points, ..Extras::of(&mut cx, song, found, content) };
            let busy = state.settings.is_some() || state.playlist.is_some() || Popup::is_any_open(ui.ctx());
            // Barisnya naik ke tempatnya sendiri, jadi bidangnya diam.
            let lane = Lane {
                song,
                lyrics: &found.lyrics,
                extras: &below,
                clock: Clock::read(state, player, song),
                area: places.lane,
                playing: player.status == Status::Playing,
                pointing: !busy,
            };
            self.roll.show(&mut inside, cx.actions, &lane);
            extras = Some((found, below));
        } else if missing.is_none() {
            if content.lyrics.is_none() {
                cx.actions.push(Action::NeedLyrics { song: song.clone(), length: player.duration });
            }
            searching(&mut inside, places.lane.translate(rise));
        }

        let shrink = header(&mut inside, &mut cx, content, places.header);
        match (&extras, missing) {
            (Some((found, extras)), _) => footer(&mut inside, state, &mut cx, song, found, extras, places.footer),
            (None, Some(lyrics)) => {
                let start = places.cover.left() + aside.x;
                absent(&mut inside, cx.actions, lyrics, places.footer, start);
            }
            (None, None) => {}
        }
        let mut bar = inside.new_child(UiBuilder::new().max_rect(places.bar));
        view::player_bar(&mut bar, state, cx.images, content, true, cx.actions);
        shrink
    }

    /// Sampul, judul, dan penyanyi. Lagu yang berganti memudar masuk. `at`
    /// letak bagian-bagiannya dan geserannya.
    fn song_block(
        &mut self,
        ui: &mut Ui,
        images: &mut Images,
        content: &Content<'_>,
        song: &Song,
        at: (&Places, Vec2),
        actions: &mut Vec<Action>,
    ) {
        if self.song.as_ref().is_none_or(|(id, _)| *id != song.video_id) {
            let since = if self.song.is_none() { f64::NEG_INFINITY } else { gerak::now(ui) };
            self.song = Some((song.video_id.clone(), since));
        }
        let arrived = self.song.as_ref().map_or(1.0, |(_, since)| gerak::progress(ui.ctx(), *since, ARRIVAL));
        let (places, moved) = at;
        let (cover, texts) = (places.cover.translate(moved), places.texts.translate(moved));
        let color = content.cover.and_then(|url| images.color(url)).unwrap_or(theme::accent());
        let mut block = ui.new_child(UiBuilder::new().max_rect(cover));
        block.multiply_opacity(arrived);
        let radius = widgets::radius_of(cover, CoverShape::Square);
        paint::glow(block.painter(), cover, radius, color.gamma_multiply(0.5), 70);
        widgets::cover(&block, images, cover, content.cover, CoverShape::Square);

        let mut lines = parts::column(&mut block, texts, Align::Min);
        lines.spacing_mut().item_spacing.y = 6.0;
        lines.add(parts::clamped_label(&song.title, theme::bold(places.title), theme::strong(), 2));
        let font = theme::semibold((places.title * 0.58).clamp(15.0, 18.0));
        parts::artist_links(&mut lines, actions, song, font, theme::strong().gamma_multiply(0.8));
    }
}

/// Baris atas: sakelar terjemahan, tombol untuk mengecilkan liriknya, dan
/// tombol jendela, semuanya di kanan. Bidang kosongnya menggeser jendela.
/// Benar kalau liriknya diminta dikecilkan.
fn header(ui: &mut Ui, cx: &mut Cx<'_>, content: &Content<'_>, rect: Rect) -> bool {
    let grip = ui.interact(rect, Id::unique("pegangan-lirik"), Sense::CLICK | Sense::DRAG);
    if grip.double_clicked() {
        cx.actions.push(Action::Window(WindowAction::ToggleMaximize));
    } else if grip.drag_started_by(PointerButton::Primary) {
        cx.actions.push(Action::Window(WindowAction::Drag));
    }
    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
    let right = view::window_buttons(ui, rect, maximized, cx.actions) - 10.0;
    let shrink = Rect::from_min_size(pos2(right - 36.0, rect.center().y - 18.0), Vec2::splat(36.0));
    let row = rect.with_max_x(shrink.left() - 12.0);
    Switches::of(content).show(ui, cx, row, Align::Max);
    let id = Id::unique(("layar-lirik", "kecilkan"));
    widgets::icon_button(ui, shrink, id, Icon::Unfill, "Kecilkan lirik", ButtonLook::Soft, true).clicked()
}

/// Tanda liriknya masih dicari, di tempat baris pertamanya nanti.
fn searching(ui: &mut Ui, lane: Rect) {
    let middle = pos2(lane.center().x, lane.top() + lane.height() * ANCHOR);
    let row = Rect::from_center_size(middle, vec2(lane.width(), 40.0));
    let mut line = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
    line.spacing_mut().item_spacing.x = 14.0;
    widgets::spinner(&mut line, 24.0);
    let text = RichText::new(playing::SEARCHING).font(theme::semibold(18.0));
    line.add(parts::plain_label(text.color(theme::strong().gamma_multiply(0.6))));
}

/// Baris di atas bilah pemutar: penggeser waktu lirik di kanan, dan di kiri yang
/// perlu diketahui tentang liriknya, misalnya terjemahannya gagal dimuat.
fn footer(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    song: &Song,
    found: &Found,
    extras: &Extras<'_>,
    rect: Rect,
) {
    let mut row = rect;
    let mut other_version = false;
    if let Lyrics::Synced(lines) = &found.lyrics {
        let shift = Clock::read(state, cx.player, song).shift;
        row.max.x = playing::small_shifter(ui, state, song, shift, rect) - 16.0;
        other_version = playing::made_for_longer(cx.player, lines);
    }
    let (text, retry) = match &extras.note {
        Some((note, retry)) => (note.as_str(), *retry),
        None if other_version => (OTHER_VERSION, false),
        None if matches!(found.lyrics, Lyrics::Plain(_)) => (playing::UNTIMED, false),
        None => return,
    };
    if remark(ui, row, row.left(), text, retry.then_some("Coba terjemahkan lagi")) {
        cx.actions.push(Action::RetryTranslation);
    }
}

/// Keterangan di bawah sampul yang sendirian: kenapa liriknya tidak ada.
/// `start` tepi kiri sampulnya.
fn absent(ui: &mut Ui, actions: &mut Vec<Action>, lyrics: &Load<Option<Found>>, rect: Rect, start: f32) {
    let (text, retry) = match lyrics {
        Load::Failed { offline, .. } => (playing::failure_text(*offline), Some("Coba lagi")),
        Load::Ready(Some(_)) => (playing::INSTRUMENTAL, None),
        Load::Ready(None) | Load::Loading => (playing::NO_LYRICS, None),
    };
    if remark(ui, rect, start, text, retry) {
        actions.push(Action::RetryLyrics);
    }
}

/// Satu baris keterangan di `rect`, dengan tautan untuk mencoba lagi kalau
/// `retry` berisi namanya. Mulainya di `start`, atau lebih ke kiri kalau
/// tidak muat. Mengembalikan benar kalau tautannya diklik.
fn remark(ui: &mut Ui, rect: Rect, start: f32, text: &str, retry: Option<&str>) -> bool {
    const AGAIN: &str = "Coba lagi";
    const GAP: f32 = 10.0;
    let (font, link_font) = (theme::regular(13.5), theme::semibold(13.5));
    let ink = theme::strong().gamma_multiply(0.6);
    let width = |text: &str, font: &egui::FontId| {
        ui.painter().layout_no_wrap(text.to_owned(), font.clone(), ink).size().x.ceil() + 1.0
    };
    let link = retry.map_or(0.0, |_| GAP + width(AGAIN, &link_font));
    let words = width(text, &font).min(rect.width() - link);
    let left = start.min(rect.right() - words - link).max(rect.left());
    let area = Rect::from_x_y_ranges(left..=left + words, rect.y_range());
    parts::text_in(ui, area, Align::Min, RichText::new(text).font(font).color(ink));
    let Some(name) = retry else { return false };
    let area = Rect::from_x_y_ranges(area.right() + GAP..=area.right() + link, rect.y_range());
    let mut line = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::left_to_right(Align::Center)));
    let link = parts::link_label(&mut line, AGAIN, link_font, theme::strong());
    link.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    link.clicked()
}

/// Sampul kabur di latar, yang berpindah perlahan ke sampul lagu berikutnya.
#[derive(Default)]
struct Backdrop {
    /// Gambar di latar dan yang digantikannya. Kosong berarti warna tema saja.
    picture: Option<Picture>,
    before: Option<Picture>,
    since: f64,
    /// Sudah pernah digambar sejak layarnya dibuka.
    waited: bool,
}

/// Satu gambar latar. Warnanya sudah diredupkan.
struct Picture {
    url: String,
    base: Color32,
    /// Pengali warna gambarnya, dari 0 sampai 1.
    level: f32,
}

impl Backdrop {
    fn show(&mut self, ui: &Ui, images: &mut Images, window: Rect, url: Option<&str>) {
        // Gambar lama bertahan sampai penggantinya selesai dimuat.
        let ready = url.is_none_or(|url| images.blurred(url).is_some());
        if ready && self.picture.as_ref().map(|picture| picture.url.as_str()) != url {
            let next = url.map(|url| Picture::of(images, url));
            self.before = std::mem::replace(&mut self.picture, next);
            // Yang sudah siap saat layarnya dibuka langsung tampil.
            self.since = if self.waited { gerak::now(ui) } else { f64::NEG_INFINITY };
        }
        self.waited = true;
        let done = gerak::linear(ui.ctx(), self.since, BACKDROP);
        if done >= 1.0 {
            self.before = None;
        }
        let painter = ui.painter();
        painter.rect_filled(window, 0, theme::panel());
        if let Some(before) = &self.before {
            before.paint(painter, images, window, if self.picture.is_some() { 1.0 } else { 1.0 - done });
        }
        if let Some(picture) = &self.picture {
            picture.paint(painter, images, window, done);
        }
    }
}

impl Picture {
    fn of(images: &Images, url: &str) -> Picture {
        let level = dimmed(images.light(url).unwrap_or(1.0));
        let color = images.color(url).unwrap_or(theme::accent());
        let [red, green, blue, _] = theme::mix(theme::panel(), color, 0.4).gamma_multiply(level).to_array();
        Picture { url: url.to_owned(), base: Color32::from_rgb(red, green, blue), level }
    }

    fn paint(&self, painter: &Painter, images: &mut Images, window: Rect, opacity: f32) {
        painter.rect_filled(window, 0, self.base.gamma_multiply(opacity));
        if let Some(blurred) = images.blurred(&self.url) {
            let shown = 0.6 * blurred.opacity * opacity;
            let channel = |value: f32| (value * 255.0).round() as u8;
            let light = channel(shown * self.level);
            let tint = Color32::from_rgba_premultiplied(light, light, light, channel(shown));
            paint::texture(painter, window, 0, blurred.id, paint::WHOLE, tint);
        }
    }
}

/// Pengali warna latar supaya tulisan terang di atasnya terbaca: sampul yang
/// terang diredupkan lebih banyak. `light` dari [`Images::light`].
fn dimmed(light: f32) -> f32 {
    // Gambarnya digambar 60 persen di atas warna dasar yang agak gelap.
    let below = 0.12 + 0.6 * light;
    (BRIGHTEST / below.max(BRIGHTEST)).min(0.72)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bright_covers_are_dimmed_more() {
        assert_eq!(dimmed(0.0), 0.72);
        assert!(dimmed(1.0) < dimmed(0.6) && dimmed(0.6) < dimmed(0.3));
        for step in 0..=10 {
            let light = step as f32 / 10.0;
            assert!((0.12 + 0.6 * light) * dimmed(light) <= BRIGHTEST + 1e-6, "terang {light}");
        }
    }

    #[test]
    fn everything_fits_from_the_smallest_window_to_a_big_screen() {
        let sizes = [(900.0, 600.0), (1180.0, 760.0), (1536.0, 864.0), (1920.0, 1080.0), (3440.0, 1440.0)];
        for (width, height) in sizes {
            for size in [19.0, 24.0, 30.0] {
                let window = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height));
                let places = Places::of(window, size);
                let name = format!("{width}x{height}, huruf {size}: {places:?}");
                assert!(places.cover.top() >= places.header.bottom(), "{name}");
                assert!(places.texts.bottom() <= places.footer.top(), "{name}");
                assert!(places.cover.left() >= 32.0 && places.lane.right() <= width - 32.0 + 0.5, "{name}");
                assert!(places.cover.right() + 36.0 <= places.lane.left() + 0.5, "{name}");
                assert!(places.lane.width() >= 14.0 * places.points, "barisnya cukup lebar, {name}");
                assert!((places.cover.width() - places.cover.height()).abs() < 0.01, "{name}");
            }
        }
    }
}
