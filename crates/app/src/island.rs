//! Mini player berbentuk panel yang menempel di tepi atas layar.
//!
//! Selama lagunya diputar panelnya kecil, dengan sampul dan judul, atau dengan
//! baris lirik yang sedang dinyanyikan. Waktu lagunya berganti, panelnya
//! melebar sebentar untuk menyebutkan lagu barunya. Waktu ditunjuk, semua
//! tombolnya keluar. Kalau lagunya sudah agak lama berhenti, yang tersisa
//! tinggal garis tipis.
//!
//! Panelnya bisa digeser ke kiri dan ke kanan, dan klik dua kali padanya
//! kembali ke jendela besar. Jendelanya sendiri selalu seluas [`CANVAS`]: yang
//! berubah hanya gambarnya, dan bagian yang tidak digambari tembus pandang
//! (lihat [`crate::window::Panel`]).

use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Line, Lyrics};
use bftx_musik_core::model::Song;
use bftx_musik_core::player::Status;
use egui::emath::GuiRounding as _;
use egui::{
    Align, Color32, CornerRadius, Id, PointerButton, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
    pos2, vec2,
};

use crate::images::Images;
use crate::playing::Clock;
use crate::roll::Spring;
use crate::ticker::Ticker;
use crate::view::{Action, Content, Load, Slide, ViewState};
use crate::widgets::{self, CoverShape};
use crate::{gerak, mini, paint, parts, theme};

/// Luas jendelanya, dalam titik.
pub const CANVAS: Vec2 = vec2(420.0, 152.0);
/// Lebar panel yang paling lebar. Jendelanya ditaruh supaya panel selebar ini
/// tetap seluruhnya di layar.
pub const WIDEST: f32 = 400.0;
/// Lebar panel yang kecil, yang boleh sampai ke ujung layar.
pub const SMALL: f32 = 190.0;

/// Penunjuk yang lewat sebentar tidak membuka panelnya.
const OPENS_AFTER: f64 = 0.18;
/// Panelnya tetap terbuka selama ini sesudah penunjuknya pergi, dan lebih lama
/// kalau dibuka dengan jari.
const CLOSES_AFTER: f64 = 0.35;
const CLOSES_AFTER_TOUCH: f64 = 4.0;
/// Lama lagu baru disebutkan.
const NEWS: f64 = 3.0;
/// Lama lagunya berhenti sampai panelnya tinggal garis.
const QUIET: f64 = 8.0;
/// Lama isinya berganti.
const FADE: f64 = 0.26;
/// Tombol yang baru muncul belum bisa ditekan selama ini. Klik kedua dari klik
/// dua kali jatuh di tempat yang tadinya masih kosong.
const NOT_YET: f64 = 0.36;
/// Kekuatan pegas yang mengubah ukurannya.
const PULL: f32 = 21.0;
/// Sudut sampulnya, di keadaan mana pun. Sudut panelnya sebesar ini ditambah
/// jarak sampul dari tepinya, jadi kedua lengkungannya selalu sejajar, juga
/// selama panelnya membesar dan mengecil.
const COVER_ROUND: f32 = 8.0;

/// Keadaan panelnya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// Garis tipis selama tidak ada lagu yang diputar.
    Line,
    /// Sampul dan judul.
    Small,
    /// Baris lirik yang sedang dinyanyikan.
    Lyric,
    /// Lagu yang baru mulai.
    News,
    /// Semua tombol, selama ditunjuk.
    Open,
}

impl Look {
    /// Lebar dan tingginya, dan sisi sampulnya. Sampulnya berjarak sama dari
    /// tepi atas, kiri, dan bawah.
    fn size(self) -> [f32; 3] {
        match self {
            Look::Line => [112.0, 5.0, 0.0],
            Look::Small => [SMALL, 34.0, 22.0],
            Look::Lyric => [WIDEST, 42.0, 26.0],
            Look::News => [290.0, 60.0, 40.0],
            Look::Open => [380.0, 138.0, 110.0],
        }
    }
}

/// Yang menentukan keadaan panelnya pada satu bingkai.
#[derive(Default)]
struct Seen<'a> {
    /// Waktu egui, dalam detik.
    now: f64,
    /// Penunjuk ada di atas panelnya, atau sedang ditekan di sana.
    pointed: bool,
    pressed: bool,
    /// Yang menekan jari, bukan tetikus.
    touched: bool,
    song: Option<&'a str>,
    playing: bool,
    /// Ada baris lirik untuk ditampilkan.
    singing: bool,
}

/// Penentu keadaan panelnya menurut waktu.
#[derive(Default)]
struct Timing {
    /// Kapan penunjuknya datang, dan kapan perginya.
    came: Option<f64>,
    left: Option<f64>,
    by_touch: bool,
    open: bool,
    /// Lagu yang terakhir disebutkan, dan sampai kapan disebutkan.
    song: Option<String>,
    news_until: f64,
    /// Sejak kapan tidak ada lagu yang diputar.
    quiet: Option<f64>,
}

impl Timing {
    /// Keadaannya sekarang, dan kapan paling lambat ditentukan lagi.
    fn decide(&mut self, seen: &Seen<'_>) -> (Look, f64) {
        let now = seen.now;
        let mut again = f64::INFINITY;
        let mut reached = |at: f64| {
            if now < at {
                again = again.min(at);
            }
            now >= at
        };
        if seen.pointed || seen.pressed {
            (self.left, self.by_touch) = (None, seen.touched);
            let came = *self.came.get_or_insert(now);
            self.open = self.open || seen.pressed || reached(came + OPENS_AFTER);
        } else {
            self.came = None;
            if self.open {
                let left = *self.left.get_or_insert(now);
                self.open = !reached(left + if self.by_touch { CLOSES_AFTER_TOUCH } else { CLOSES_AFTER });
            }
        }
        if self.song.as_deref() != seen.song {
            self.song = seen.song.map(str::to_owned);
            self.news_until = if seen.song.is_some() { now + NEWS } else { now };
        }
        if self.open {
            // Yang terbaca di panel yang terbuka tidak disebutkan lagi.
            self.news_until = self.news_until.min(now);
        }
        let told = reached(self.news_until);
        let quiet = if seen.playing {
            self.quiet = None;
            false
        } else {
            reached(*self.quiet.get_or_insert(now) + QUIET)
        };
        let look = match () {
            () if self.open => Look::Open,
            () if !told => Look::News,
            () if quiet => Look::Line,
            () if seen.singing => Look::Lyric,
            () => Look::Small,
        };
        (look, again)
    }
}

/// Warna panelnya, yang berpindah perlahan waktu sampulnya berganti.
#[derive(Clone, Copy)]
struct Tint {
    from: Color32,
    to: Color32,
    since: f64,
}

/// Panel yang bertahan antar bingkai.
pub(crate) struct Island {
    timing: Timing,
    look: Look,
    /// Keadaan sebelumnya, selama isinya masih memudar, dan kapan bergantinya.
    before: Option<Look>,
    since: f64,
    /// Lebar, tinggi, dan sisi sampulnya. Kosong sebelum pertama kali digambar.
    size: Option<[Spring; 3]>,
    /// Sejauh mana panelnya keluar dari tepi atas layar, dari 0 sampai 1.
    lift: Spring,
    tint: Option<Tint>,
    /// Panelnya di jendelanya pada bingkai terakhir.
    shape: Rect,
    /// Bagian jendelanya yang menerima klik.
    area: Rect,
}

impl Default for Island {
    fn default() -> Island {
        // Muncul dari balik tepi atas layar.
        let area = Rect::from_center_size(pos2(CANVAS.x / 2.0, 17.0), vec2(SMALL, 34.0));
        Island {
            timing: Timing::default(),
            look: Look::Small,
            before: None,
            since: f64::NEG_INFINITY,
            size: None,
            lift: Spring::still(1.0),
            tint: None,
            shape: area,
            area,
        }
    }
}

impl Island {
    /// Bagian jendelanya yang menerima klik.
    pub fn area(&self) -> Rect {
        self.area
    }

    /// Seluruhnya sudah di luar layar.
    pub fn is_gone(&self) -> bool {
        self.lift.at >= 1.0
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        state: &mut ViewState,
        images: &mut Images,
        content: &Content<'_>,
        spot: Spot,
        actions: &mut Vec<Action>,
    ) {
        let window = ui.max_rect();
        let player = content.player;
        let song = player.song.as_ref();
        let over_picture = content.settings.blurred_backdrop;
        let _inks = over_picture.then(theme::over_cover);
        let _hints = widgets::without_hints();

        let now = gerak::now(ui);
        self.follow(ui, now, state, content);
        let moving = self.spring(ui, spot.aside);
        if moving {
            images.hold();
            ui.ctx().request_repaint();
        }

        // Panelnya sekarang, dan tempatnya kalau sudah berhenti bergerak.
        let scale = ui.pixels_per_point();
        let set = |[width, height]: [f32; 2]| {
            let room = (WIDEST - width).max(0.0) / 2.0;
            let left = window.center().x + spot.lean.clamp(-room, room) - width / 2.0;
            Rect::from_min_size(pos2(left, window.top()), vec2(width, height)).round_to_pixels(scale)
        };
        let [width, height, side] = self.size.unwrap_or_default().map(|spring| spring.at);
        let raised = vec2(0.0, -self.lift.at * (height + 2.0));
        let shape = set([width, height]).translate(raised);
        let rest = |look: Look| {
            let [width, height, _] = look.size();
            set([width, height]).translate(raised)
        };

        let accent = theme::accent();
        let url = content.cover;
        let wanted = match url.filter(|_| song.is_some()) {
            _ if !over_picture => Some(theme::panel()),
            None => Some(theme::bg()),
            // Selama sampulnya belum dimuat, warnanya masih dari lagu
            // sebelumnya.
            Some(url) => images.color(url).map(|color| theme::mix(theme::bg(), color, 0.26)),
        };
        let fill = self.fill(ui, now, wanted);
        // Garis tipisnya berwarna aksen, supaya mudah ditemukan lagi.
        let grown = ((height - 5.0) / 20.0).clamp(0.0, 1.0);
        let pad = (height - side) / 2.0;
        let round = (COVER_ROUND + pad).min(height / 2.0).round() as u8;
        let corners = CornerRadius { sw: round, se: round, ..CornerRadius::ZERO };
        // Tepi atasnya di luar jendela, jadi garis tepinya tidak terlihat.
        let body = shape.with_min_y(shape.top() - 3.0);
        ui.painter().rect_filled(body, corners, theme::mix(accent.gamma_multiply(0.85), fill, grown));
        let line = Stroke::new(1.0, theme::veil((28.0 * grown) as u8));
        ui.painter().rect_stroke(body, corners, line, StrokeKind::Inside);

        self.shape = shape;
        let mut area = shape.union(rest(self.look));
        if moving {
            // Baru mengecil sesudah gerakannya selesai.
            area = area.union(self.area);
        }
        self.area = area.intersect(window);

        let grip = ui.interact(self.area, Id::unique("pegangan-mini"), Sense::click_and_drag());
        if grip.double_clicked() {
            actions.push(Action::ToggleMini);
        } else if grip.drag_started_by(PointerButton::Primary) {
            actions.push(Action::SlideMini(Slide::Start));
        } else if grip.dragged_by(PointerButton::Primary) {
            actions.push(Action::SlideMini(Slide::Move));
        } else if grip.drag_stopped_by(PointerButton::Primary) {
            actions.push(Action::SlideMini(Slide::End));
        }

        if content.settings.mini_lyrics
            && content.lyrics.is_none()
            && let Some(song) = song
        {
            actions.push(Action::NeedLyrics { song: song.clone(), length: player.duration });
        }

        let clip = shape.intersect(ui.clip_rect());
        let child = |ui: &mut Ui, opacity: f32| {
            let mut child = ui.new_child(UiBuilder::new().max_rect(shape));
            child.set_clip_rect(clip);
            child.multiply_opacity(opacity);
            child
        };
        let cover = Rect::from_min_size(shape.min + Vec2::splat(pad), Vec2::splat(side));
        if side > 1.0 {
            let ui = child(ui, ((side - 6.0) / 14.0).clamp(0.0, 1.0));
            let round = COVER_ROUND.min(side / 2.0);
            match song {
                Some(_) => widgets::rounded_cover(&ui, images, cover, url, CoverShape::Square, round),
                None => mini::disc(&ui, cover, round),
            }
        }
        if let Some(url) = url.filter(|_| !moving) {
            // Disiapkan sekarang, supaya sampulnya langsung tajam waktu
            // panelnya dibuka.
            let _ = images.shown(url, Look::Open.size()[2]);
        }

        // Isi yang lama hilang dulu, lalu yang baru muncul.
        let past = gerak::linear(ui.ctx(), self.since, FADE);
        if past >= 1.0 {
            self.before = None;
        }
        if ![self.before, Some(self.look)].contains(&Some(Look::Lyric)) {
            // Baris terakhirnya tidak muncul lagi waktu liriknya kembali.
            state.ticker = Ticker::default();
        }
        let not_yet = self.since + NOT_YET - now;
        if not_yet > 0.0 {
            // Tombolnya baru bisa ditekan sesudah digambar sekali lagi.
            ui.ctx().request_repaint_after(Duration::from_secs_f64(not_yet));
        }
        let shown = [(self.before, 1.0 - past / 0.4), (Some(self.look), gerak::ease_out((past - 0.3) / 0.7))];
        for (look, opacity) in shown {
            if let Some(look) = look.filter(|_| opacity > 0.0) {
                let frame = Frame { rest: rest(look), left: cover.right(), right: shape.right() };
                let mut ui = child(ui, opacity);
                if not_yet > 0.0 {
                    // Tanpa meredupkannya.
                    ui.visuals_mut().disabled_alpha = 1.0;
                    ui.disable();
                }
                contents(&mut ui, state, content, look, frame, actions);
            }
        }
    }

    /// Menentukan keadaannya pada bingkai ini.
    fn follow(&mut self, ui: &Ui, now: f64, state: &ViewState, content: &Content<'_>) {
        let player = content.player;
        let shape = self.shape;
        let (pointed, pressed, touched) = ui.input(|input| {
            let pointer = &input.pointer;
            let holds = |at: egui::Pos2| shape.expand(1.0).contains(at);
            let pressed = pointer.any_down() && pointer.press_origin().is_some();
            (pointer.hover_pos().is_some_and(holds), pressed, input.any_touches())
        });
        let seen = Seen {
            now,
            pointed,
            pressed,
            touched,
            song: player.song.as_ref().map(|song| song.video_id.as_str()),
            playing: matches!(player.status, Status::Playing | Status::Loading),
            singing: content.settings.mini_lyrics
                && lines(content)
                    .zip(player.song.as_ref())
                    .is_some_and(|(lines, song)| singing(lines, Clock::read(state, player, song).position)),
        };
        let (look, again) = self.timing.decide(&seen);
        if again.is_finite() {
            ui.ctx().request_repaint_after(Duration::from_secs_f64((again - now).max(0.0)));
        }
        if self.size.is_none() {
            self.look = look;
        } else if look != self.look {
            self.before = Some(std::mem::replace(&mut self.look, look));
            self.since = now;
        }
    }

    /// Menggerakkan ukurannya menuju keadaannya sekarang. Benar selama masih
    /// bergerak.
    fn spring(&mut self, ui: &Ui, aside: bool) -> bool {
        let goals = self.look.size();
        let hidden = if aside { 1.0 } else { 0.0 };
        if !gerak::enabled() {
            (self.size, self.lift) = (Some(goals.map(Spring::still)), Spring::still(hidden));
            return false;
        }
        let dt = ui.input(|input| input.stable_dt).min(0.04);
        let size = self.size.get_or_insert_with(|| goals.map(Spring::still));
        let mut moving = self.lift.pull(hidden, PULL, dt, 0.01);
        for (spring, goal) in size.iter_mut().zip(goals) {
            moving |= spring.pull(goal, PULL, dt, 0.25);
        }
        moving
    }

    /// Warna panelnya, yang berpindah perlahan ke `wanted`. Kosong kalau warna
    /// berikutnya belum diketahui.
    fn fill(&mut self, ui: &Ui, now: f64, wanted: Option<Color32>) -> Color32 {
        let first = wanted.unwrap_or_else(theme::bg);
        let tint = self.tint.get_or_insert(Tint { from: first, to: first, since: f64::NEG_INFINITY });
        let at = |tint: &Tint| theme::mix(tint.from, tint.to, gerak::progress(ui.ctx(), tint.since, gerak::THEME));
        if let Some(wanted) = wanted.filter(|wanted| tint.to != *wanted) {
            *tint = Tint { from: at(tint), to: wanted, since: now };
        }
        at(tint)
    }
}

/// Tempat panelnya menurut aplikasinya.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spot {
    /// Jarak tempat panelnya dari tengah jendelanya, dalam titik. Tidak nol
    /// hanya di dekat ujung layar.
    pub lean: f32,
    /// Panelnya perlu menyingkir ke balik tepi atas layar.
    pub aside: bool,
}

/// Menggambar panelnya di jendela seluas [`CANVAS`].
pub(crate) fn draw(
    ui: &mut Ui,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    spot: Spot,
    actions: &mut Vec<Action>,
) {
    let mut island = std::mem::take(&mut state.island);
    island.draw(ui, state, images, content, spot, actions);
    state.island = island;
}

/// Tempat isi satu keadaan. Isinya disusun untuk panel yang sudah berhenti
/// bergerak, di `rest`. Selama panelnya masih bergerak, yang menempel di sampul
/// dan di ujung kanan ikut bergeser bersamanya.
#[derive(Clone, Copy)]
struct Frame {
    rest: Rect,
    /// Tepi kanan sampul dan tepi kanan panelnya sekarang.
    left: f32,
    right: f32,
}

/// Isi panelnya selain sampulnya, untuk keadaan `look`.
fn contents(
    ui: &mut Ui,
    state: &mut ViewState,
    content: &Content<'_>,
    look: Look,
    frame: Frame,
    actions: &mut Vec<Action>,
) {
    let rest = frame.rest;
    let [_, height, cover] = look.size();
    // Isinya mulai di kanan sampul.
    let pad = (height - cover) / 2.0;
    let left = rest.left() + pad + cover;
    let along = vec2(frame.left - left, 0.0);
    let song = content.player.song.as_ref();
    match (look, song) {
        (Look::Line, _) => {}
        (Look::Small, None) => {
            let text = RichText::new("Belum ada lagu").font(theme::semibold(12.5)).color(theme::muted());
            parts::text_in(ui, rest.with_min_x(left + 8.0).translate(along), Align::Min, text);
        }
        (Look::Small, Some(song)) => {
            let end = beat(ui, content, frame, 11.0);
            let row = Rect::from_x_y_ranges(left + 8.0..=end - 8.0, rest.y_range());
            let text = RichText::new(&song.title).font(theme::semibold(12.5)).color(theme::strong());
            parts::text_in(ui, row.translate(along), Align::Min, text);
        }
        (Look::News, Some(song)) => {
            let end = beat(ui, content, frame, 15.0);
            let area = Rect::from_x_y_ranges(left + 12.0..=end - 10.0, rest.y_range());
            news(ui, content, song, area.translate(along));
        }
        (Look::Lyric, Some(song)) => {
            let end = beat(ui, content, frame, 13.0);
            // Barisnya tepat di tengah panelnya.
            let room = (end - rest.center().x - 10.0).min(rest.center().x - left - 10.0);
            let row = Rect::from_center_size(rest.center(), vec2(2.0 * room, 30.0));
            mini::lyric(ui, state, content, song, row, actions);
        }
        (Look::Open, song) => {
            let side = Rect::from_min_max(pos2(left + pad, rest.top() + pad), rest.max - Vec2::splat(pad));
            mini::corner(ui, side, actions);
            let Some(song) = song else { return mini::nothing(ui, side) };
            mini::names(ui, content, song, side.translate(along));
            mini::buttons(ui, content, song, side.with_max_y(side.bottom() - 28.0), actions);
            mini::track(ui, state, content, side.with_min_y(side.bottom() - 22.0), actions);
        }
        (Look::News | Look::Lyric, None) => {}
    }
}

/// Judul dan penyanyi lagu yang baru mulai, di tengah tinggi `area`.
fn news(ui: &mut Ui, content: &Content<'_>, song: &Song, area: Rect) {
    const LINES: [f32; 2] = [19.0, 17.0];
    let top = area.center().y - (LINES[0] + LINES[1]) / 2.0;
    let title = Rect::from_x_y_ranges(area.x_range(), top..=top + LINES[0]);
    let below = Rect::from_x_y_ranges(area.x_range(), title.bottom()..=title.bottom() + LINES[1]);
    let text = RichText::new(&song.title).font(theme::semibold(14.5)).color(theme::strong());
    parts::text_in(ui, title, Align::Min, text);
    let (second, ink) = mini::second_line(content, song);
    parts::text_in(ui, below, Align::Min, RichText::new(second).font(theme::regular(12.5)).color(ink));
}

/// Batang yang naik turun selama lagunya diputar, setinggi `height` di ujung
/// kanan panelnya. Selama lagunya dimuat, lingkaran yang berputar. Yang
/// dikembalikan tepi kirinya di panel yang sudah berhenti bergerak.
fn beat(ui: &Ui, content: &Content<'_>, frame: Frame, height: f32) -> f32 {
    let (rest, size) = (frame.rest, vec2(height * 1.25, height));
    let inset = rest.height() * 0.24 + size.x;
    let area = Rect::from_min_size(pos2(frame.right - inset, rest.center().y - height / 2.0), size);
    match content.player.status {
        Status::Loading => widgets::spin(ui, area.center(), height / 2.0, theme::accent()),
        status => {
            let playing = status == Status::Playing;
            let ink = if playing { theme::accent() } else { theme::strong().gamma_multiply(0.4) };
            paint::equalizer(ui.painter(), area, ink, gerak::now(ui), playing);
            if playing {
                parts::keep_moving(ui);
            }
        }
    }
    rest.right() - inset
}

/// Lirik lagunya, kalau sudah ada dan punya waktu.
fn lines<'a>(content: &Content<'a>) -> Option<&'a [Line]> {
    match content.lyrics {
        Some(Load::Ready(Some(Found { lyrics: Lyrics::Synced(lines), .. }))) => Some(lines),
        _ => None,
    }
}

/// Pada posisi `at` ada baris yang dinyanyikan, baru selesai, atau segera
/// mulai. Jeda pendek ikut dihitung, supaya panelnya tidak bolak-balik melebar.
fn singing(lines: &[Line], at: Duration) -> bool {
    const LINGERS: Duration = Duration::from_millis(1500);
    const EARLY: Duration = Duration::from_millis(1200);
    const SHORT: Duration = Duration::from_secs(6);
    /// Lama baris terakhir yang akhirnya tidak disebut.
    const LAST: Duration = Duration::from_secs(5);
    let told = |line: &&Line| !line.text.trim().is_empty();
    let started = lines.partition_point(|line| line.at <= at);
    let ended = lines[..started].iter().rposition(|line| told(&line)).map(|index| {
        let line = &lines[index];
        line.until.unwrap_or_else(|| lines.get(index + 1).map_or(line.at + LAST, |next| next.at))
    });
    let next = lines[started..].iter().find(told).map(|line| line.at);
    ended.is_some_and(|ended| at <= ended + LINGERS)
        || next.is_some_and(|next| at + EARLY >= next)
        || ended.zip(next).is_some_and(|(ended, next)| next.saturating_sub(ended) <= SHORT)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keadaan panel dengan lagu `song` yang sedang diputar, `now` detik
    /// sesudah aplikasinya dibuka.
    fn playing(now: f64, song: &str) -> Seen<'_> {
        Seen { now, song: Some(song), playing: true, ..Seen::default() }
    }

    #[test]
    fn a_new_song_is_told_for_a_moment() {
        let mut timing = Timing::default();
        assert_eq!(timing.decide(&playing(10.0, "satu")), (Look::News, 10.0 + NEWS));
        assert_eq!(timing.decide(&playing(12.9, "satu")).0, Look::News);
        assert_eq!(timing.decide(&playing(13.0, "satu")), (Look::Small, f64::INFINITY));
        assert_eq!(timing.decide(&Seen { singing: true, ..playing(14.0, "satu") }).0, Look::Lyric);
        assert_eq!(timing.decide(&Seen { singing: true, ..playing(15.0, "dua") }).0, Look::News);
    }

    #[test]
    fn pointing_opens_it_and_leaving_closes_it() {
        let mut timing = Timing::default();
        timing.decide(&playing(0.0, "satu"));
        let pointed = |now| Seen { pointed: true, ..playing(now, "satu") };
        // Yang hanya lewat tidak membukanya.
        assert_eq!(timing.decide(&pointed(10.0)), (Look::Small, 10.0 + OPENS_AFTER));
        assert_eq!(timing.decide(&playing(10.1, "satu")).0, Look::Small);
        timing.decide(&pointed(11.0));
        assert_eq!(timing.decide(&pointed(11.0 + OPENS_AFTER)).0, Look::Open);
        // Penunjuk yang keluar sebentar tidak menutupnya.
        assert_eq!(timing.decide(&playing(12.0, "satu")), (Look::Open, 12.0 + CLOSES_AFTER));
        assert_eq!(timing.decide(&pointed(12.2)).0, Look::Open);
        timing.decide(&playing(13.0, "satu"));
        assert_eq!(timing.decide(&playing(13.4, "satu")).0, Look::Small);
        // Menekannya langsung membuka, dan selama ditahan tetap terbuka.
        let pressed = |now| Seen { pressed: true, ..playing(now, "satu") };
        assert_eq!(timing.decide(&pressed(14.0)).0, Look::Open);
        assert_eq!(timing.decide(&pressed(20.0)).0, Look::Open);
    }

    #[test]
    fn a_finger_leaves_it_open_longer() {
        let mut timing = Timing::default();
        timing.decide(&playing(0.0, "satu"));
        let touched = Seen { pointed: true, pressed: true, touched: true, ..playing(10.0, "satu") };
        assert_eq!(timing.decide(&touched).0, Look::Open);
        assert_eq!(timing.decide(&playing(10.1, "satu")), (Look::Open, 10.1 + CLOSES_AFTER_TOUCH));
        assert_eq!(timing.decide(&playing(14.2, "satu")).0, Look::Small);
    }

    #[test]
    fn a_song_changed_from_the_open_panel_is_not_told_again() {
        let mut timing = Timing::default();
        timing.decide(&playing(0.0, "satu"));
        let pressed = |now, song| Seen { pressed: true, ..playing(now, song) };
        timing.decide(&pressed(10.0, "satu"));
        assert_eq!(timing.decide(&pressed(10.1, "dua")).0, Look::Open);
        timing.decide(&playing(10.2, "dua"));
        assert_eq!(timing.decide(&playing(10.6, "dua")).0, Look::Small);
        // Begitu juga yang dibuka selagi disebutkan.
        assert_eq!(timing.decide(&playing(20.0, "tiga")).0, Look::News);
        timing.decide(&pressed(20.5, "tiga"));
        timing.decide(&playing(20.6, "tiga"));
        assert_eq!(timing.decide(&playing(21.0, "tiga")).0, Look::Small);
    }

    #[test]
    fn a_stopped_song_leaves_a_thin_line() {
        let mut timing = Timing::default();
        timing.decide(&playing(0.0, "satu"));
        let paused = |now| Seen { playing: false, ..playing(now, "satu") };
        assert_eq!(timing.decide(&paused(20.0)), (Look::Small, 20.0 + QUIET));
        assert_eq!(timing.decide(&paused(27.9)).0, Look::Small);
        assert_eq!(timing.decide(&paused(28.0)), (Look::Line, f64::INFINITY));
        assert_eq!(timing.decide(&Seen { pressed: true, ..paused(30.0) }).0, Look::Open);
        timing.decide(&paused(31.0));
        assert_eq!(timing.decide(&paused(32.0)).0, Look::Line);
        assert_eq!(timing.decide(&playing(40.0, "satu")).0, Look::Small);
        // Tanpa lagu sama sekali pun begitu.
        let mut timing = Timing::default();
        assert_eq!(timing.decide(&Seen::default()).0, Look::Small);
        assert_eq!(timing.decide(&Seen { now: 8.0, ..Seen::default() }).0, Look::Line);
    }

    #[test]
    fn short_pauses_keep_the_lyric_line() {
        let line = |at: u64, until: u64, text: &str| Line {
            until: Some(Duration::from_secs(until)),
            ..Line::new(Duration::from_secs(at), text)
        };
        let lines = [
            line(20, 24, "Baris pertama"),
            line(29, 33, "Baris kedua"),
            Line::new(Duration::from_secs(34), ""),
            line(60, 64, "Baris ketiga"),
        ];
        let at = |seconds: f64| singing(&lines, Duration::from_secs_f64(seconds));
        assert!(!at(0.0) && !at(18.0), "pembukaan tanpa vokal");
        assert!(at(19.0) && at(22.0), "sesaat sebelum dan selama baris pertama");
        assert!(at(26.5), "jeda lima detik");
        assert!(at(34.0));
        assert!(!at(40.0), "jeda panjang");
        assert!(at(59.0) && at(65.0));
        assert!(!at(70.0), "sesudah baris terakhir");
        assert!(!singing(&[], Duration::ZERO));
        assert!(singing(&[Line::new(Duration::ZERO, "Satu-satunya")], Duration::from_secs(4)));
    }

    #[test]
    fn every_look_fits_its_window() {
        for look in [Look::Line, Look::Small, Look::Lyric, Look::News, Look::Open] {
            let [width, height, cover] = look.size();
            assert!(width <= WIDEST && WIDEST <= CANVAS.x && height <= CANVAS.y && cover < height, "{look:?}");
        }
    }
}
