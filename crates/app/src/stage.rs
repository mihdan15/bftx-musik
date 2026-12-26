//! Layar lirik: seluruh jendela berisi sampul besar dan lirik yang mengikuti
//! lagu, di atas latar dari warna sampulnya. Jendelanya bisa memenuhi layar.
//!
//! Baris yang sedang dinyanyikan terang dan yang lain redup. Barisnya
//! meluncur ke tempat baru sedikit sebelum gilirannya. Roda tetikus menggulung
//! liriknya, dan mengeklik sebuah baris memutar lagu dari sana. Selama
//! layarnya penuh dan tetikusnya diam, yang tersisa hanya sampul dan liriknya.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Line, Lyrics};
use bftx_musik_core::model::Song;
use bftx_musik_core::player::Status;
use egui::epaint::TextShape;
use egui::{
    Align, Color32, CursorIcon, Event, Galley, Id, Layout, Painter, PointerButton, Popup, Rangef, Rect, RichText, Role,
    Sense, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::parts::{self, Cx};
use crate::playing::{self, Clock, Extras};
use crate::view::{self, Action, BAR_HEIGHT, Content, Load, TOP_HEIGHT, ViewState, WindowAction};
use crate::widgets::{self, ButtonLook, CoverShape, Icon};
use crate::{gerak, paint, theme};

/// Lama layarnya memudar masuk, dan sejauh mana isinya naik selama itu.
const OPENING: f64 = 0.28;
const RISE: f32 = 26.0;
/// Lama latar berpindah ke warna sampul lagu berikutnya.
const BACKDROP: f64 = 0.6;
/// Lama sampul dan judul lagu berikutnya memudar masuk, dan lama liriknya.
const ARRIVAL: f64 = 0.35;
const FRESH: f64 = 0.25;
/// Lama sampul berpindah antara samping lirik dan tengah layar.
const GLIDE: f32 = 0.35;

/// Detik tanpa tetikus dan papan ketik sebelum kendalinya menghilang di layar
/// penuh, lalu lama menghilang dan muncul laginya.
const IDLE: f64 = 3.0;
const HIDING: f32 = 0.5;
const SHOWING: f32 = 0.16;

/// Tinggi baris keterangan di atas bilah pemutar.
const FOOTER: f32 = 44.0;
/// Letak baris yang dinyanyikan di bidang lirik, dihitung dari atas.
const ANCHOR: f32 = 0.42;

/// Baris mulai meluncur dan menyala sedikit sebelum dinyanyikan, supaya sudah
/// terbaca saat gilirannya.
const SCROLL_LEAD: Duration = Duration::from_millis(300);
const LIGHT_LEAD: Duration = Duration::from_millis(120);
/// Jeda tanpa vokal sepanjang ini ditandai tiga titik.
const REST: Duration = Duration::from_secs(4);
/// Detik sesudah roda tetikus terakhir diputar sebelum liriknya mengikuti
/// lagu lagi.
const FREE: f64 = 3.5;
/// Berapa lama baris yang diklik dianggap dinyanyikan sambil menunggu pemutar
/// sampai di sana.
const SEEKING: f64 = 1.2;

/// Kekuatan tarikan baris ke tempatnya, dan kecepatan terangnya berubah.
const PULL: f32 = 10.0;
const LIGHTING: f32 = 9.0;
/// Terang baris yang tidak dinyanyikan: biasa, selama liriknya digulung
/// sendiri, dan saat ditunjuk.
const DIM: f32 = 0.36;
const BROWSED: f32 = 0.62;
const POINTED: f32 = 0.88;
/// Terang lirik tanpa waktu, yang tidak punya baris yang sedang dinyanyikan.
const EVEN: f32 = 0.9;
/// Terang bagian latar yang paling terang, supaya tulisan di atasnya terbaca.
const BRIGHTEST: f32 = 0.30;

const OTHER_VERSION: &str = "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas.";

/// Keadaan layar lirik selama terbuka.
pub(crate) struct Stage {
    /// Kapan dibuka.
    since: f64,
    /// Jendelanya diminta memenuhi layar.
    full: bool,
    /// Dibuka langsung sebagai layar penuh, jadi meninggalkan layar penuh
    /// sekaligus menutupnya.
    passing: bool,
    /// Terakhir kali tetikus atau papan ketik dipakai.
    touched: f64,
    /// Lagu yang tampil dan kapan ia mulai tampil.
    song: Option<(String, f64)>,
    backdrop: Backdrop,
    roll: Roll,
}

/// Yang diminta dari layar liriknya sendiri pada satu bingkai.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wish {
    Stay,
    Close,
    /// Penuhi layar, atau tinggalkan layar penuh.
    Fill,
}

/// Benar kalau layar lirik sedang memenuhi layar.
pub(crate) fn is_full(state: &ViewState) -> bool {
    state.stage.as_ref().is_some_and(|stage| stage.full)
}

/// Membuka atau menutup layar lirik.
pub(crate) fn toggle(state: &mut ViewState, ui: &Ui, actions: &mut Vec<Action>) {
    if state.stage.is_some() {
        close(state, actions);
    } else {
        state.stage = Some(Stage::opened(gerak::now(ui), false));
    }
    ui.ctx().request_repaint();
}

/// Memenuhi layar dengan layar lirik, atau meninggalkan layar penuh. Layar
/// liriknya dibuka dulu kalau belum terbuka.
pub(crate) fn toggle_full(state: &mut ViewState, ui: &Ui, actions: &mut Vec<Action>) {
    if is_full(state) {
        leave(state, actions);
    } else {
        let now = gerak::now(ui);
        match &mut state.stage {
            Some(stage) => {
                stage.full = true;
                stage.touched = now;
            }
            None => state.stage = Some(Stage::opened(now, true)),
        }
        actions.push(Action::Window(WindowAction::Fullscreen(true)));
    }
    ui.ctx().request_repaint();
}

/// Mundur satu langkah: dari layar penuh ke jendela biasa, atau menutup layar
/// liriknya.
pub(crate) fn leave(state: &mut ViewState, actions: &mut Vec<Action>) {
    match &mut state.stage {
        Some(stage) if stage.full && !stage.passing => {
            stage.full = false;
            actions.push(Action::Window(WindowAction::Fullscreen(false)));
        }
        _ => close(state, actions),
    }
}

/// Menutup layar lirik kalau terbuka. Halaman di belakangnya memudar masuk.
pub(crate) fn close(state: &mut ViewState, actions: &mut Vec<Action>) {
    let Some(stage) = state.stage.take() else { return };
    if stage.full {
        actions.push(Action::Window(WindowAction::Fullscreen(false)));
    }
    state.page_shown = None;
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
    let wish = stage.show(ui, state, images, content, song, actions);
    state.stage = Some(stage);
    match wish {
        Wish::Stay => {}
        Wish::Close => close(state, actions),
        Wish::Fill => toggle_full(state, ui, actions),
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
        let points = (size * (area.height() / 480.0).clamp(1.1, 2.0)).round();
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
    fn opened(now: f64, full: bool) -> Stage {
        Stage {
            since: now,
            full,
            passing: full,
            touched: now,
            song: None,
            backdrop: Backdrop::default(),
            roll: Roll::default(),
        }
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        state: &mut ViewState,
        images: &mut Images,
        content: &Content<'_>,
        song: &Song,
        actions: &mut Vec<Action>,
    ) -> Wish {
        let window = ui.max_rect();
        let places = Places::of(window, content.settings.lyrics_size.points());
        let mut wish = Wish::Stay;

        let blurred = content.settings.blurred_backdrop;
        let _inks = blurred.then(theme::over_cover);
        if blurred {
            self.backdrop.show(ui, images, window, content.cover);
        } else {
            ui.painter().rect_filled(window, 0, theme::panel());
        }
        // Di bawah semua kendali: klik dua kali di bidang kosongnya.
        if ui.interact(window, Id::unique("bidang-lirik"), Sense::CLICK).double_clicked() {
            wish = Wish::Fill;
        }

        let busy = state.settings.is_some() || state.playlist.is_some() || Popup::is_any_open(ui.ctx());
        let playing = content.player.status == Status::Playing;
        let (controls, hidden) = self.controls(ui, &places, busy, playing);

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
        let mut cx = Cx { images, player, library, playlists: content.playlists, actions };
        let mut extras = None;
        if let Some(found) = words {
            let timed = matches!(found.lyrics, Lyrics::Synced(_));
            let points = if timed { places.points } else { (places.points * 0.72).round() };
            let below = Extras { points, ..Extras::of(&mut cx, song, found, content) };
            // Selama kendalinya menghilang, liriknya boleh sampai ke tepi.
            let area = places.lane.translate(rise);
            let edge = |shown: f32, all: f32| shown + (all - shown) * (1.0 - controls);
            let lane = Lane {
                song,
                lyrics: &found.lyrics,
                extras: &below,
                clock: Clock::read(state, player, song),
                area,
                reach: Rangef::new(edge(area.top(), window.top() + 16.0), edge(area.bottom(), window.bottom() - 16.0)),
                playing,
                pointing: !hidden && !busy,
            };
            self.roll.show(&mut inside, cx.actions, &lane);
            extras = Some((found, below));
        } else if missing.is_none() {
            if content.lyrics.is_none() {
                cx.actions.push(Action::NeedLyrics { song: song.clone(), length: player.duration });
            }
            searching(&mut inside, places.lane.translate(rise));
        }

        if controls > 0.0 {
            inside.multiply_opacity(controls);
            match self.header(&mut inside, &mut cx, content, places.header) {
                Wish::Stay => {}
                asked => wish = asked,
            }
            match (&extras, missing) {
                (Some((found, extras)), _) => footer(&mut inside, state, &mut cx, song, found, extras, places.footer),
                (None, Some(lyrics)) => {
                    let start = places.cover.left() + aside.x;
                    absent(&mut inside, cx.actions, lyrics, places.footer, start);
                }
                (None, None) => {}
            }
            let mut bar = inside.new_child(UiBuilder::new().max_rect(places.bar));
            if view::player_bar(&mut bar, state, cx.images, content, true, cx.actions) {
                wish = Wish::Close;
            }
        }
        if hidden {
            ui.ctx().set_cursor_icon(CursorIcon::None);
        }
        wish
    }

    /// Seberapa tampak kendalinya, dari 0 sampai 1, dan benar-tidaknya sedang
    /// disembunyikan. Kendalinya hanya disembunyikan di layar penuh, selama
    /// lagunya berjalan dan tidak ada yang sedang dipakai. `busy` benar
    /// selama ada menu atau dialog yang terbuka.
    fn controls(&mut self, ui: &Ui, places: &Places, busy: bool, playing: bool) -> (f32, bool) {
        let now = gerak::now(ui);
        let (used, pointer) = ui.input(|input| {
            let pressed =
                |event: &Event| matches!(event, Event::Key { .. } | Event::PointerButton { .. } | Event::Touch { .. });
            let moved = input.pointer.delta() != Vec2::ZERO || input.smooth_scroll_delta() != Vec2::ZERO;
            let used = moved || input.pointer.any_down() || input.events.iter().any(pressed);
            (used, input.pointer.hover_pos())
        });
        if used {
            self.touched = now;
        }
        let near = pointer.is_some_and(|at| at.y < places.header.bottom() || at.y > places.footer.top());
        let focused = ui.memory(|memory| memory.focused().is_some());
        let left = self.touched + IDLE - now;
        let may_hide = self.full && playing && !busy && !near && !focused;
        let hidden = may_hide && left <= 0.0;
        if may_hide && !hidden {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
        }
        let id = Id::unique(("kendali-lirik", self.since.to_bits()));
        let shown = ui.ctx().animate_bool_with_time(id, !hidden, if hidden { HIDING } else { SHOWING });
        (shown, hidden)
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

    /// Baris atas: tombol tutup di kiri; sakelar terjemahan, layar penuh, dan
    /// tombol jendela di kanan. Bidang kosongnya menggeser jendela.
    fn header(&self, ui: &mut Ui, cx: &mut Cx<'_>, content: &Content<'_>, rect: Rect) -> Wish {
        let mut wish = Wish::Stay;
        let mut right = rect.right() - 18.0;
        if !self.full {
            let grip = ui.interact(rect, Id::unique("pegangan-lirik"), Sense::CLICK | Sense::DRAG);
            if grip.double_clicked() {
                cx.actions.push(Action::Window(WindowAction::ToggleMaximize));
            } else if grip.drag_started_by(PointerButton::Primary) {
                cx.actions.push(Action::Window(WindowAction::Drag));
            }
            let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
            right = view::window_buttons(ui, rect, maximized, cx.actions) - 10.0;
        }
        let button = |left: f32| Rect::from_min_size(pos2(left, rect.center().y - 18.0), Vec2::splat(36.0));
        let id = |salt: &str| Id::unique(("layar-lirik", salt));
        let look = ButtonLook::Soft;
        let shut = button(rect.left() + 18.0);
        if widgets::icon_button(ui, shut, id("tutup"), Icon::Down, "Tutup layar lirik", look, true).clicked() {
            wish = Wish::Close;
        }
        let (icon, label) =
            if self.full { (Icon::Unfill, "Keluar dari layar penuh") } else { (Icon::Fill, "Layar penuh") };
        let fill = button(right - 36.0);
        if widgets::icon_button(ui, fill, id("penuh"), icon, label, look, true).clicked() {
            wish = Wish::Fill;
        }
        let row = rect.with_min_x(shut.right()).with_max_x(fill.left() - 12.0);
        playing::lyrics_switches(ui, cx, content, row, row.left(), row.bottom());
        wish
    }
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

/// Baris di atas bilah pemutar: sumber lirik, atau yang perlu diketahui
/// tentang liriknya, dan penggeser waktunya di kanan.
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
    let source = playing::source_text(&found.source, extras);
    let (text, retry) = match &extras.note {
        Some((note, retry)) => (note.clone(), *retry),
        None if other_version => (OTHER_VERSION.to_owned(), false),
        None if matches!(found.lyrics, Lyrics::Plain(_)) => (format!("{} {source}", playing::UNTIMED), false),
        None => (source, false),
    };
    if remark(ui, row, row.left(), &text, retry.then_some("Coba terjemahkan lagi")) {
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
            self.since = gerak::now(ui);
        }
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

/// Yang ditampilkan gulungan lirik pada satu bingkai.
struct Lane<'a> {
    song: &'a Song,
    lyrics: &'a Lyrics,
    extras: &'a Extras<'a>,
    clock: Clock,
    /// Bidang liriknya, dan batas atas dan bawah tempat barisnya masih
    /// terlihat.
    area: Rect,
    reach: Rangef,
    playing: bool,
    /// Tetikus boleh memilih baris dan menggulung liriknya.
    pointing: bool,
}

impl Lane<'_> {
    /// Tinggi garis jangkar: tempat baris yang dinyanyikan.
    fn anchor(&self) -> f32 {
        self.area.top() + self.area.height() * ANCHOR
    }

    /// Jarak dari tepi bidang tempat barisnya mulai memudar.
    fn fade(&self) -> f32 {
        (self.area.height() * 0.16).min(84.0)
    }

    fn line(&self, index: usize) -> &str {
        match self.lyrics {
            Lyrics::Synced(lines) => &lines[index].text,
            Lyrics::Plain(lines) => &lines[index],
            Lyrics::Instrumental => "",
        }
    }

    /// Tulisan baris ke-`index` dengan bacaan Latin dan terjemahannya,
    /// dilipat selebar bidangnya.
    fn galley(&self, painter: &Painter, index: usize) -> Arc<Galley> {
        let font = theme::bold(self.extras.points);
        let mut job = self.extras.job(index, self.line(index), font, theme::strong());
        job.wrap.max_width = self.area.width();
        painter.layout_job(job)
    }
}

/// Isi satu baris gulungan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Baris lirik ke-n.
    Words(usize),
    /// Jeda tanpa vokal sampai waktu ini.
    Rest(Duration),
    /// Sesudah baris terakhir selesai dinyanyikan.
    End,
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    part: Part,
    /// Mulainya di lagu. Nol untuk lirik tanpa waktu.
    at: Duration,
    /// Ada baris kosong di atasnya, jadi jaraknya dilebarkan.
    apart: bool,
    height: f32,
    /// Tepi atasnya dihitung dari awal lirik.
    top: f32,
    /// Tepi atasnya di layar, dihitung dari garis jangkar, dan lajunya.
    y: f32,
    speed: f32,
    /// Terangnya, dari 0 sampai 1.
    light: f32,
}

impl Row {
    fn new(part: Part, at: Duration, apart: bool) -> Row {
        Row { part, at, apart, height: 0.0, top: 0.0, y: 0.0, speed: 0.0, light: 0.0 }
    }

    fn bottom(&self) -> f32 {
        self.top + self.height
    }

    /// Maju `dt` detik menuju `goal` seperti pegas yang teredam pas: mulai
    /// pelan, lalu berhenti tanpa melewati tujuannya.
    fn follow(&mut self, goal: f32, pull: f32, dt: f32) {
        let away = self.y - goal;
        if away.abs() < 0.2 && self.speed.abs() < 4.0 {
            (self.y, self.speed) = (goal, 0.0);
            return;
        }
        let push = self.speed + pull * away;
        let left = (-pull * dt).exp();
        self.y = goal + (away + push * dt) * left;
        self.speed = (self.speed - pull * push * dt) * left;
    }
}

/// Baris gulungan untuk lirik bertimer. Baris kosong yang lama menjadi tiga
/// titik, dan yang sebentar hanya melebarkan jarak.
fn timed_rows(lines: &[Line]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(lines.len() + 1);
    // Awal bagian tanpa vokal yang sedang dilewati: awal lagu, atau baris
    // kosong.
    let mut silent = Some(Duration::ZERO);
    for (index, line) in lines.iter().enumerate() {
        if line.text.trim().is_empty() {
            silent = silent.or(Some(line.at));
            continue;
        }
        let apart = silent.is_some() && !rows.is_empty();
        if let Some(from) = silent.take()
            && line.at.saturating_sub(from) >= REST
        {
            rows.push(Row::new(Part::Rest(line.at), from, false));
        }
        rows.push(Row::new(Part::Words(index), line.at, apart));
    }
    if let Some(from) = silent
        && !rows.is_empty()
    {
        rows.push(Row::new(Part::End, from, false));
    }
    rows
}

/// Baris gulungan untuk lirik tanpa waktu.
fn plain_rows(lines: &[String]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::with_capacity(lines.len());
    let mut apart = false;
    for (index, line) in lines.iter().enumerate() {
        if line.trim().is_empty() {
            apart = !rows.is_empty();
        } else {
            rows.push(Row::new(Part::Words(index), Duration::ZERO, apart));
            apart = false;
        }
    }
    rows
}

/// Baris yang sedang berjalan pada `position`.
fn current(rows: &[Row], position: Duration) -> Option<usize> {
    rows.iter().rposition(|row| row.at <= position)
}

/// Baris-baris yang mulai bersamaan dengan baris ke-`index`, sampai baris itu
/// sendiri. Lirik dua penyanyi kadang memberi waktu yang sama.
fn together(rows: &[Row], index: usize) -> Range<usize> {
    let at = rows[index].at;
    let start = rows[..index].iter().rposition(|row| row.at != at).map_or(0, |before| before + 1);
    start..index + 1
}

/// Kepekatan isi di ketinggian `y`: penuh di tengah bidang, dan hilang
/// perlahan di tepi atas dan bawahnya.
fn edge_light(y: f32, reach: Rangef, fade: f32) -> f32 {
    let inside = ((y - reach.min).min(reach.max - y) / fade).clamp(0.0, 1.0);
    inside * inside * (3.0 - 2.0 * inside)
}

/// Tulisan `galley` yang digambar mulai dari `top`, dengan kepekatan menurut
/// ketinggiannya. Baris yang lewat di tepi bidang memudar dari ujungnya.
fn faded(galley: &Galley, top: f32, light: impl Fn(f32) -> f32) -> Galley {
    let mut galley = galley.clone();
    for placed in &mut galley.rows {
        let start = top + placed.pos.y;
        for vertex in &mut Arc::make_mut(&mut placed.row).visuals.mesh.vertices {
            vertex.color = vertex.color.gamma_multiply(light(start + vertex.pos.y));
        }
    }
    galley
}

/// Susunan baris yang sedang dipakai. Selama tidak berganti, tinggi barisnya
/// tidak perlu dihitung lagi.
#[derive(Debug, Clone, PartialEq)]
struct Shape {
    song: String,
    /// Lirik, terjemahan, dan bacaan Latinnya, menurut letaknya di memori.
    /// Isinya tidak pernah diubah di tempat.
    words: (usize, usize),
    below: [Option<(usize, usize)>; 2],
    width: f32,
    points: f32,
    scale: f32,
}

impl Shape {
    fn of(ui: &Ui, lane: &Lane<'_>) -> Shape {
        fn place<T>(list: &[T]) -> (usize, usize) {
            (list.as_ptr().addr(), list.len())
        }
        let words = match lane.lyrics {
            Lyrics::Synced(lines) => place(lines),
            Lyrics::Plain(lines) => place(lines),
            Lyrics::Instrumental => (0, 0),
        };
        let translation = lane.extras.translation.map(|found| place(&found.lines));
        Shape {
            song: lane.song.video_id.clone(),
            words,
            below: [translation, lane.extras.latin.map(place)],
            width: lane.area.width(),
            points: lane.extras.points,
            scale: ui.pixels_per_point(),
        }
    }
}

/// Baris-baris lirik yang meluncur mengikuti lagu.
#[derive(Default)]
struct Roll {
    shape: Option<Shape>,
    rows: Vec<Row>,
    /// Jarak antar baris, dan tambahannya di tempat baris kosong.
    gap: f32,
    pause: f32,
    /// Kapan liriknya mulai tampil.
    fresh: f64,
    /// Baris yang sedang dituju.
    aimed: Option<usize>,
    /// Baris di bawahnya menyusul satu per satu.
    wave: bool,
    /// Isi yang berada di garis jangkar selama liriknya digulung sendiri, dan
    /// kapan roda tetikus terakhir diputar.
    scroll: Option<(f32, f64)>,
    /// Waktu baris yang baru diklik, dan kapan diklik.
    chosen: Option<(Duration, f64)>,
    /// Baris di bawah tetikus pada bingkai lalu.
    pointed: Option<usize>,
    /// Waktu langkah terakhir, selama ada yang bergerak.
    stepped: Option<f64>,
}

impl Roll {
    fn show(&mut self, ui: &mut Ui, actions: &mut Vec<Action>, lane: &Lane<'_>) {
        let now = gerak::now(ui);
        let arranged = self.rearrange(ui, lane, now);
        if self.rows.is_empty() {
            return;
        }
        let timed = matches!(lane.lyrics, Lyrics::Synced(_));
        let position = self.position(lane.clock, now);
        let at = |lead: Duration| if timed { current(&self.rows, position + lead) } else { None };
        let (sung, aimed) = (at(LIGHT_LEAD), at(SCROLL_LEAD));
        // Titik-titik jeda punya tempat selama jedanya berlangsung.
        let resting = aimed.filter(|&index| matches!(self.rows[index].part, Part::Rest(_)));
        let next = timed.then(|| self.next_change(position)).flatten();

        self.browse(ui, lane, timed, now);
        self.arrange(resting.filter(|_| self.scroll.is_none()));
        let focus = self.focus(lane, aimed, timed);
        if aimed != self.aimed {
            let steps = aimed.unwrap_or(0).checked_sub(self.aimed.unwrap_or(0));
            self.wave = steps.is_some_and(|steps| steps <= 2);
            self.aimed = aimed;
        }
        let lit = sung.map_or(0..0, |index| together(&self.rows, index));
        let light = |index: usize, part: Part| match part {
            Part::End => 0.0,
            Part::Rest(_) => f32::from(resting == Some(index) && sung == Some(index)),
            Part::Words(_) if !timed => EVEN,
            Part::Words(_) if lit.contains(&index) => 1.0,
            Part::Words(_) if self.pointed == Some(index) => POINTED,
            Part::Words(_) if self.scroll.is_some() => BROWSED,
            Part::Words(_) => DIM,
        };

        // Yang baru disusun langsung di tempatnya. Selama digulung sendiri,
        // barisnya mengikuti roda tanpa tertinggal.
        let still = arranged || !gerak::enabled();
        let direct = still || self.scroll.is_some();
        let dt = self.stepped.map_or(0.0, |before| (now - before).max(0.0) as f32);
        let brighter = 1.0 - (-LIGHTING * dt).exp();
        let lead = aimed.unwrap_or(0);
        let lights: Vec<f32> = self.rows.iter().enumerate().map(|(index, row)| light(index, row.part)).collect();
        let mut moving = false;
        for (index, (row, light)) in self.rows.iter_mut().zip(lights).enumerate() {
            let goal = row.top - focus;
            if direct {
                (row.y, row.speed) = (goal, 0.0);
            } else {
                let behind = if self.wave { index.saturating_sub(lead).min(8) as f32 } else { 0.0 };
                row.follow(goal, PULL / (1.0 + 0.08 * behind), dt);
            }
            row.light += (light - row.light) * brighter;
            if still || (light - row.light).abs() < 0.01 {
                row.light = light;
            }
            moving |= row.y != goal || row.light != light;
        }
        self.stepped = moving.then_some(now);
        if moving {
            ui.ctx().request_repaint();
        }

        self.paint(ui, actions, lane, position, &lit);
        if lane.playing {
            // Titik-titik jeda terisi sedikit demi sedikit.
            let step = resting.map(|_| Duration::from_millis(100));
            if let Some(wait) = [next, step].into_iter().flatten().min() {
                ui.ctx().request_repaint_after(wait.max(Duration::from_millis(40)));
            }
        }
    }

    /// Menyusun ulang barisnya kalau lirik, ukuran, atau isi tambahannya
    /// berganti. Mengembalikan benar kalau barisnya baru disusun.
    fn rearrange(&mut self, ui: &Ui, lane: &Lane<'_>, now: f64) -> bool {
        let shape = Shape::of(ui, lane);
        if self.shape.as_ref() == Some(&shape) {
            return false;
        }
        let before = self.shape.as_ref();
        let same_song = before.is_some_and(|before| before.song == shape.song && before.words == shape.words);
        if !before.is_some_and(|before| same_song && before.below == shape.below) {
            self.fresh = now;
        }
        if !same_song {
            (self.scroll, self.chosen, self.aimed) = (None, None, None);
        }
        self.rows = match lane.lyrics {
            Lyrics::Synced(lines) => timed_rows(lines),
            Lyrics::Plain(lines) => plain_rows(lines),
            Lyrics::Instrumental => Vec::new(),
        };
        let points = lane.extras.points;
        for row in &mut self.rows {
            row.height = match row.part {
                Part::Words(line) => lane.galley(ui.painter(), line).size().y,
                Part::Rest(_) => points,
                Part::End => 0.0,
            };
        }
        // Baris dengan terjemahan lebih tinggi, jadi jaraknya dilebarkan
        // supaya tetap terbaca sebagai satu baris.
        let taller = shape.below.iter().any(Option::is_some);
        self.gap = (points * if taller { 0.85 } else { 0.6 }).round();
        self.pause = (points * 0.7).round();
        self.shape = Some(shape);
        true
    }

    /// Posisi lagu menurut liriknya. Baris yang baru diklik dipakai sampai
    /// pemutarnya menyusul, supaya liriknya tidak meluncur balik sesaat.
    fn position(&mut self, clock: Clock, now: f64) -> Duration {
        if let Some((at, since)) = self.chosen {
            if now - since < SEEKING && clock.position.abs_diff(at) > Duration::from_millis(700) {
                return at;
            }
            self.chosen = None;
        }
        clock.position
    }

    /// Berapa lama lagi ada baris yang harus meluncur atau menyala.
    fn next_change(&self, position: Duration) -> Option<Duration> {
        let after = |lead: Duration| {
            let from = position + lead;
            self.rows.iter().find(|row| row.at > from).map(|row| row.at - from)
        };
        [after(SCROLL_LEAD), after(LIGHT_LEAD)].into_iter().flatten().min()
    }

    /// Roda tetikus menggulung liriknya. Sesudah didiamkan sebentar, liriknya
    /// mengikuti lagu lagi, kecuali lagunya sedang dijeda.
    fn browse(&mut self, ui: &Ui, lane: &Lane<'_>, timed: bool, now: f64) {
        let wheel = if lane.pointing { ui.input(|input| input.smooth_scroll_delta().y) } else { 0.0 };
        if wheel != 0.0 {
            if self.scroll.is_none() {
                // Mulai dari isi yang sedang berada di garis jangkar.
                self.arrange(None);
                let nearest = self.rows.iter().min_by(|a, b| a.y.abs().total_cmp(&b.y.abs()));
                self.scroll = nearest.map(|row| (row.top - row.y, now));
            }
            if let Some((focus, touched)) = &mut self.scroll {
                *focus -= wheel;
                *touched = now;
            }
        }
        if timed
            && lane.playing
            && let Some((_, touched)) = self.scroll
        {
            let left = touched + FREE - now;
            if left > 0.0 {
                ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
            } else {
                self.scroll = None;
                self.wave = false;
            }
        }
    }

    /// Menyusun letak barisnya dari atas ke bawah. Dari titik-titik jeda,
    /// hanya yang ke-`open` yang punya tempat.
    fn arrange(&mut self, open: Option<usize>) {
        let mut end = None;
        for (index, row) in self.rows.iter_mut().enumerate() {
            let space = self.gap + if row.apart { self.pause } else { 0.0 };
            row.top = end.map_or(0.0, |end| end + space);
            let closed = match row.part {
                Part::Words(_) => false,
                Part::Rest(_) => open != Some(index),
                Part::End => true,
            };
            if !closed {
                end = Some(row.bottom());
            }
        }
    }

    /// Tengah baris ke-`index`, bersama baris lain yang mulai bersamaan.
    fn middle(&self, index: usize) -> f32 {
        let rows = &self.rows[together(&self.rows, index)];
        rows.first().zip(rows.last()).map_or(0.0, |(first, last)| (first.top + last.bottom()) / 2.0)
    }

    /// Isi yang harus berada di garis jangkar.
    fn focus(&mut self, lane: &Lane<'_>, aimed: Option<usize>, timed: bool) -> f32 {
        let is_words = |row: &Row| matches!(row.part, Part::Words(_));
        let first = self.rows.iter().position(is_words).unwrap_or(0);
        let last = self.rows.iter().rposition(is_words).unwrap_or(first);
        let (low, high) = if timed {
            (self.middle(first), self.middle(last))
        } else {
            // Dari baris pertama di atas bidangnya sampai baris terakhir di
            // bawahnya. Lirik yang pendek ditaruh di tengah.
            let (height, edge) = (lane.area.height(), lane.fade() * 0.7);
            let end = self.rows[last].bottom();
            let (low, high) = (height * ANCHOR - edge, end + edge - height * (1.0 - ANCHOR));
            let middle = end / 2.0 + height * (ANCHOR - 0.5);
            if low <= high { (low, high) } else { (middle, middle) }
        };
        match &mut self.scroll {
            Some((focus, _)) => {
                *focus = focus.clamp(low, high);
                *focus
            }
            None if timed => self.middle(aimed.unwrap_or(first)),
            None => low,
        }
    }

    /// Menggambar baris yang terlihat. Mengeklik baris bertimer memutar lagu
    /// dari sana. `lit` baris yang sedang dinyanyikan.
    fn paint(
        &mut self,
        ui: &mut Ui,
        actions: &mut Vec<Action>,
        lane: &Lane<'_>,
        position: Duration,
        lit: &Range<usize>,
    ) {
        let anchor = lane.anchor();
        let left = lane.area.left();
        let points = lane.extras.points;
        let fresh = gerak::progress(ui.ctx(), self.fresh, FRESH);
        let edge = |y: f32| edge_light(y, lane.reach, lane.fade());
        let (mut pointed, mut chosen) = (None, None);
        for (index, row) in self.rows.iter().enumerate() {
            let (top, opacity) = (anchor + row.y, row.light * fresh);
            let (middle, bottom) = (top + row.height / 2.0, top + row.height);
            if opacity < 0.01 || bottom <= lane.reach.min || top >= lane.reach.max {
                continue;
            }
            match row.part {
                Part::Words(line) => {
                    let galley = lane.galley(ui.painter(), line);
                    let rect = Rect::from_min_size(pos2(left, top), galley.size());
                    let mut touch = rect.expand2(vec2(14.0, self.gap * 0.4));
                    touch = touch.with_min_y(touch.top().max(lane.reach.min));
                    touch = touch.with_max_y(touch.bottom().min(lane.reach.max));
                    let id = Id::unique(("baris-lirik", index));
                    if let Lyrics::Synced(lines) = lane.lyrics {
                        let response = ui.interact(touch, id, Sense::CLICK);
                        let sung = lit.contains(&index);
                        response.widget_info(|| WidgetInfo::selected(Role::Button, true, sung, galley.text()));
                        if lane.pointing && response.hovered() {
                            pointed = Some(index);
                            let fill = theme::veil(18).gamma_multiply(opacity * edge(middle));
                            ui.painter().rect_filled(touch, 12, fill);
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if response.clicked() {
                            chosen = Some(lines[line].at);
                        }
                    } else {
                        let response = ui.interact(rect, id, Sense::hover());
                        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, galley.text()));
                    }
                    let whole = edge(top).min(edge(bottom)) >= 1.0;
                    let galley = if whole { galley } else { Arc::new(faded(&galley, top, edge)) };
                    let text = TextShape::new(rect.min, galley, theme::strong()).with_opacity_factor(opacity);
                    ui.painter().add(text);
                }
                Part::Rest(until) => {
                    let length = until.saturating_sub(row.at).as_secs_f32().max(0.1);
                    let passed = position.saturating_sub(row.at).as_secs_f32() / length;
                    let radius = points * 0.15;
                    for dot in 0..3 {
                        let filled = (passed * 3.0 - dot as f32).clamp(0.0, 1.0);
                        let center = pos2(left + radius + dot as f32 * points * 0.62, middle);
                        let ink = theme::strong().gamma_multiply(opacity * edge(middle) * (0.28 + 0.72 * filled));
                        ui.painter().circle_filled(center, radius, ink);
                    }
                    let rect = Rect::from_min_size(pos2(left, top), vec2(points * 1.6, row.height));
                    let response = ui.interact(rect, Id::unique(("jeda-lirik", index)), Sense::hover());
                    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Jeda tanpa vokal"));
                }
                Part::End => {}
            }
        }
        if pointed != self.pointed {
            self.pointed = pointed;
            ui.ctx().request_repaint();
        }
        if let Some(at) = chosen {
            self.chosen = Some((at, gerak::now(ui)));
            self.scroll = None;
            self.wave = false;
            actions.push(Action::Seek(lane.clock.song_time(at)));
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(seconds: f32, text: &str) -> Line {
        Line { at: Duration::from_secs_f32(seconds), text: text.to_owned() }
    }

    fn parts(rows: &[Row]) -> Vec<Part> {
        rows.iter().map(|row| row.part).collect()
    }

    #[test]
    fn long_silence_becomes_a_rest_and_short_silence_only_space() {
        let lines =
            [line(9.0, "satu"), line(12.0, ""), line(13.5, "dua"), line(20.0, ""), line(31.0, "tiga"), line(35.0, "")];
        let rows = timed_rows(&lines);
        let rest = |until: f32| Part::Rest(Duration::from_secs_f32(until));
        assert_eq!(
            parts(&rows),
            [rest(9.0), Part::Words(0), Part::Words(2), rest(31.0), Part::Words(4), Part::End],
            "sebelum baris pertama dan di jeda sebelas detik ada titik-titiknya"
        );
        let apart: Vec<bool> = rows.iter().map(|row| row.apart).collect();
        assert_eq!(apart, [false, false, true, false, true, false]);
        assert_eq!(rows[3].at, Duration::from_secs(20), "jedanya mulai di baris kosongnya");

        // Lagu yang langsung mulai, dan lirik yang tidak punya kata-kata.
        assert_eq!(parts(&timed_rows(&[line(1.0, "satu")])), [Part::Words(0)]);
        assert!(timed_rows(&[line(1.0, ""), line(8.0, " ")]).is_empty());
        let plain = ["", "satu", "", "", "dua", ""].map(str::to_owned);
        let rows = plain_rows(&plain);
        assert_eq!(parts(&rows), [Part::Words(1), Part::Words(4)]);
        assert!(!rows[0].apart && rows[1].apart);
    }

    #[test]
    fn lines_that_start_together_are_sung_together() {
        let lines = [line(1.0, "a"), line(3.0, "b"), line(3.0, "c"), line(5.0, "d")];
        let rows = timed_rows(&lines);
        let at = |seconds: f32| current(&rows, Duration::from_secs_f32(seconds));
        assert_eq!(at(0.5), None);
        assert_eq!(at(1.0), Some(0));
        assert_eq!(at(4.9), Some(2));
        assert_eq!(together(&rows, 2), 1..3);
        assert_eq!(together(&rows, 0), 0..1);
        assert_eq!(together(&rows, 3), 3..4);
    }

    #[test]
    fn rows_glide_to_their_place_without_passing_it() {
        // Hasilnya sama di layar 60 Hz, di layar 144 Hz, dan dalam satu
        // langkah panjang.
        let after = |steps: u32| {
            let mut row = Row::new(Part::Words(0), Duration::ZERO, false);
            row.y = 100.0;
            let mut before = row.y;
            for _ in 0..steps {
                row.follow(0.0, PULL, 0.5 / steps as f32);
                assert!(row.y >= 0.0 && row.y <= before, "tidak melewati tujuannya atau berbalik");
                before = row.y;
            }
            row.y
        };
        let (slow, fast, once) = (after(30), after(72), after(1));
        assert!((slow - fast).abs() < 0.5 && (slow - once).abs() < 0.5, "{slow} {fast} {once}");
        assert!(slow < 6.0, "setengah detik hampir sampai: {slow}");

        let mut row = Row::new(Part::Words(0), Duration::ZERO, false);
        row.y = 100.0;
        row.follow(0.0, PULL, 0.0);
        assert_eq!(row.y, 100.0, "belum bergerak di bingkai pertama");
        for _ in 0..120 {
            row.follow(0.0, PULL, 1.0 / 60.0);
        }
        assert_eq!((row.y, row.speed), (0.0, 0.0), "akhirnya benar-benar diam");
    }

    #[test]
    fn rows_only_make_room_for_the_open_rest() {
        let mut roll = Roll { gap: 10.0, pause: 5.0, ..Roll::default() };
        roll.rows = timed_rows(&[line(6.0, "satu"), line(8.0, ""), line(20.0, "dua"), line(22.0, "")]);
        for row in &mut roll.rows {
            row.height = if row.part == Part::End { 0.0 } else { 30.0 };
        }
        let tops = |roll: &Roll| roll.rows.iter().map(|row| row.top).collect::<Vec<f32>>();
        roll.arrange(None);
        assert_eq!(tops(&roll), [0.0, 0.0, 40.0, 45.0, 85.0]);
        roll.arrange(Some(0));
        assert_eq!(tops(&roll), [0.0, 40.0, 80.0, 85.0, 125.0]);
        roll.arrange(Some(2));
        assert_eq!(tops(&roll), [0.0, 0.0, 40.0, 85.0, 125.0]);
    }

    #[test]
    fn a_clicked_line_counts_until_the_player_gets_there() {
        let clock = |seconds: u64| Clock { shift: 0, position: Duration::from_secs(seconds) };
        let wanted = Duration::from_secs(40);
        let mut roll = Roll { chosen: Some((wanted, 10.0)), ..Roll::default() };
        assert_eq!(roll.position(clock(12), 10.1), wanted);
        assert_eq!(roll.position(clock(40), 10.3), Duration::from_secs(40));
        assert!(roll.chosen.is_none(), "pemutarnya sudah sampai");
        // Pemutar yang tidak pernah sampai tidak ditunggu terus.
        roll.chosen = Some((wanted, 10.0));
        assert_eq!(roll.position(clock(12), 12.0), Duration::from_secs(12));
        assert!(roll.chosen.is_none());
    }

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

    #[test]
    fn rows_fade_at_the_edges() {
        let reach = Rangef::new(100.0, 500.0);
        assert_eq!(edge_light(300.0, reach, 50.0), 1.0);
        assert_eq!(edge_light(100.0, reach, 50.0), 0.0);
        assert_eq!(edge_light(560.0, reach, 50.0), 0.0);
        assert!((edge_light(125.0, reach, 50.0) - 0.5).abs() < 1e-6);
    }
}
