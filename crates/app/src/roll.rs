//! Gulungan lirik: baris-baris yang meluncur mengikuti lagunya, di layar lirik
//! ([`crate::stage`]) dan di halaman Sedang diputar ([`crate::playing`]).
//!
//! Baris yang dinyanyikan tajam dan paling besar, dan hurufnya menyala satu per
//! satu mengikuti nyanyiannya ([`crate::sing`]). Baris lain redup,
//! sedikit lebih kecil, dan makin kabur makin jauh darinya. Sedikit sebelum
//! giliran baris berikutnya, fokusnya berpindah: baris itu menajam dan menyala,
//! yang lama mengabur, dan semuanya meluncur ke tempat baru bersusulan dari
//! atas ke bawah.
//!
//! Roda tetikus menggulung liriknya, dan mengeklik sebuah baris memutar lagu
//! dari sana. Selama digulung, semua barisnya tajam supaya mudah dibaca.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use bftx_musik_core::lyrics::{Line, Lyrics};
use bftx_musik_core::model::Song;
use egui::{ColorImage, CursorIcon, Galley, Id, Painter, Rangef, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};

use crate::playing::{Clock, Extras};
use crate::sing::{self, Singing, UNSUNG};
use crate::soft::{self, Placing, Soft, Strength};
use crate::view::Action;
use crate::{gerak, theme};

/// Letak baris yang dinyanyikan di bidang lirik, dihitung dari atas.
pub(crate) const ANCHOR: f32 = 0.42;
/// Jarak sorotan baris yang ditunjuk dari tulisannya, di kiri dan kanannya.
pub(crate) const INSET: f32 = 12.0;

/// Baris mulai meluncur dan menyala sedikit sebelum dinyanyikan, supaya sudah
/// terbaca saat gilirannya.
const SCROLL_LEAD: Duration = Duration::from_millis(320);
const LIGHT_LEAD: Duration = Duration::from_millis(200);
/// Jeda tanpa vokal sepanjang ini ditandai tiga titik.
const REST: Duration = Duration::from_secs(4);
/// Detik sesudah roda tetikus terakhir diputar sebelum liriknya mengikuti
/// lagu lagi.
const FREE: f64 = 3.5;
/// Baris di bawah tetikus menyala selama tetikusnya baru digerakkan, dalam
/// detik. Tetikus yang ditinggal di atas lirik tidak menyalakan baris yang
/// lewat di bawahnya.
const HOVERING: f32 = 2.0;
/// Berapa lama baris yang diklik dianggap dinyanyikan sambil menunggu pemutar
/// sampai di sana.
const SEEKING: f64 = 1.2;
/// Lama lirik yang baru datang memudar masuk, dan dari sejauh mana barisnya
/// naik ke tempatnya. Baris yang lebih jauh mulai lebih jauh.
const FRESH: f64 = 0.3;
const ENTRANCE: f32 = 22.0;
const SPREAD: f32 = 9.0;

/// Kekuatan pegas untuk letak barisnya, untuk terang dan kaburnya, dan untuk
/// besarnya.
const PULL: f32 = 9.5;
const REFOCUS: f32 = 13.0;
const GROW: f32 = 11.0;
/// Selisih waktu berangkat antara satu baris dan baris di bawahnya, dalam
/// detik, untuk sekian baris pertama.
const STAGGER: f64 = 0.04;
const STAGGERED: usize = 8;

/// Terang dan kabur baris lain menurut jaraknya dari yang dinyanyikan, mulai
/// dari satu baris. Yang lebih jauh memakai angka terakhir.
const DIM: [f32; 4] = [0.38, 0.34, 0.30, 0.26];
const HAZE: [f32; 4] = [0.8, 1.4, 2.0, 2.5];
/// Seberapa jauh baris lain dikecilkan.
const SMALLER: f32 = 0.08;
/// Terang baris selama liriknya digulung sendiri, dan baris yang ditunjuk.
const BROWSED: f32 = 0.62;
const POINTED: f32 = 0.9;
/// Terang lirik tanpa waktu, yang tidak punya baris yang sedang dinyanyikan.
const EVEN: f32 = 0.9;
/// Baris sejauh ini dari yang terlihat masih menyimpan gambar kaburnya.
const KEPT: usize = 1;

/// Yang ditampilkan gulungan lirik pada satu bingkai.
pub(crate) struct Lane<'a> {
    pub song: &'a Song,
    pub lyrics: &'a Lyrics,
    pub extras: &'a Extras<'a>,
    pub clock: Clock,
    /// Bidang liriknya. Barisnya memudar di tepi atas dan bawahnya.
    pub area: Rect,
    pub playing: bool,
    /// Tetikus boleh memilih baris dan menggulung liriknya.
    pub pointing: bool,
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

    /// Batas atas dan bawah tempat barisnya masih terlihat.
    fn reach(&self) -> Rangef {
        self.area.y_range()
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
        let font = theme::lyrics(self.extras.points);
        let mut job = self.extras.job(index, self.line(index), font, theme::strong());
        job.wrap.max_width = self.area.width();
        painter.layout_job(job)
    }
}

/// Nilai yang ditarik ke tujuannya seperti pegas yang teredam pas: mulai
/// pelan, lalu berhenti tanpa melewati tujuannya.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Spring {
    pub at: f32,
    speed: f32,
}

impl Spring {
    pub fn still(at: f32) -> Spring {
        Spring { at, speed: 0.0 }
    }

    /// Maju `dt` detik menuju `goal`. Jarak `near` sudah dianggap sampai.
    /// Benar selama masih bergerak.
    pub fn pull(&mut self, goal: f32, strength: f32, dt: f32, near: f32) -> bool {
        let away = self.at - goal;
        if away.abs() < near && self.speed.abs() < near * 20.0 {
            *self = Spring::still(goal);
            return false;
        }
        let push = self.speed + strength * away;
        let left = (-strength * dt).exp();
        self.at = goal + (away + push * dt) * left;
        self.speed = (self.speed - strength * push * dt) * left;
        true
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

/// Rupa satu baris: terangnya dari 0 sampai 1, kaburnya dari 0 sampai
/// [`soft::MOST`], dan besarnya dari 0 (paling kecil) sampai 1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    light: f32,
    blur: f32,
    size: f32,
}

/// Rupa baris yang dinyanyikan.
const SUNG: Look = Look { light: 1.0, blur: 0.0, size: 1.0 };

#[derive(Debug, Clone, PartialEq)]
struct Row {
    part: Part,
    /// Mulainya di lagu. Nol untuk lirik tanpa waktu.
    at: Duration,
    /// Kapan selesai dinyanyikan, kalau diketahui.
    until: Option<Duration>,
    /// Ada baris kosong di atasnya, jadi jaraknya dilebarkan.
    apart: bool,
    /// Banyaknya baris lirik sebelum baris ini.
    order: usize,
    height: f32,
    /// Tepi atasnya dihitung dari awal lirik.
    top: f32,
    /// Tepi atasnya di layar, dihitung dari garis jangkar.
    y: Spring,
    /// Tempat yang sedang dituju, dan kapan ia mulai menuju tempat barunya.
    goal: f32,
    due: Option<f64>,
    light: Spring,
    blur: Spring,
    size: Spring,
    /// Terangnya sesaat sebelum mulai dinyanyikan.
    waited: f32,
}

impl Row {
    fn new(part: Part, at: Duration, apart: bool) -> Row {
        let still = Spring::default();
        Row {
            part,
            at,
            until: None,
            apart,
            order: 0,
            height: 0.0,
            top: 0.0,
            y: still,
            goal: 0.0,
            due: None,
            light: still,
            blur: still,
            size: still,
            waited: 0.0,
        }
    }

    fn bottom(&self) -> f32 {
        self.top + self.height
    }

    fn is_words(&self) -> bool {
        matches!(self.part, Part::Words(_))
    }

    /// Menuju tempat `goal` mulai `delay` detik lagi. Maju `dt` detik, dan
    /// benar selama belum diam di sana.
    fn glide(&mut self, goal: f32, delay: f64, now: f64, dt: f32) -> bool {
        if goal == self.goal {
            self.due = None;
        } else if now >= *self.due.get_or_insert(now + delay) {
            (self.goal, self.due) = (goal, None);
        }
        let moving = self.y.pull(self.goal, PULL, dt, 0.2);
        moving || self.due.is_some()
    }

    /// Berubah menuju rupa `look`. Benar selama belum sama.
    fn turn(&mut self, look: Look, dt: f32) -> bool {
        let light = self.light.pull(look.light, REFOCUS, dt, 0.008);
        let blur = self.blur.pull(look.blur, REFOCUS, dt, 0.02);
        let size = self.size.pull(look.size, GROW, dt, 0.004);
        light || blur || size
    }

    fn jump(&mut self, goal: f32) {
        (self.y, self.goal, self.due) = (Spring::still(goal), goal, None);
    }

    fn become_at_once(&mut self, look: Look) {
        (self.light, self.blur, self.size) =
            (Spring::still(look.light), Spring::still(look.blur), Spring::still(look.size));
    }

    /// Rupa hurufnya selama dinyanyikan. Yang belum dinyanyikan berubah
    /// perlahan dari terangnya semula, tanpa ikut bertambah terang bersama
    /// barisnya.
    fn singing(&self) -> sing::Look {
        let unsung = egui::lerp(self.waited..=UNSUNG, self.size.at.clamp(0.0, 1.0));
        sing::Look { unsung: (unsung / self.light.at.max(0.01)).min(1.0), glow: self.size.at.clamp(0.0, 1.0) }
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
        rows.push(Row { until: line.until, ..Row::new(Part::Words(index), line.at, apart) });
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

/// Mencatat urutan tiap baris lirik, untuk menghitung jaraknya.
fn numbered(mut rows: Vec<Row>) -> Vec<Row> {
    let mut order = 0;
    for row in &mut rows {
        row.order = order;
        order += usize::from(row.is_words());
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

/// Baris-baris yang sedang dinyanyikan pada `position`: baris ke-`index`, yang
/// terakhir mulai, bersama baris-baris sebelumnya yang belum selesai.
fn sounding(rows: &[Row], index: usize, position: Duration) -> Range<usize> {
    let mut lit = together(rows, index);
    while lit.start > 0 && rows[lit.start - 1].until.is_some_and(|until| until > position) {
        lit.start -= 1;
    }
    lit
}

/// Berapa baris lirik jauhnya baris ke-`index` dari baris-baris `lit` yang
/// sedang dinyanyikan. Baris di sebelahnya berjarak satu. Sebelum ada yang
/// dinyanyikan, `lit` kosong dan dihitung dari awal lagu.
fn away(rows: &[Row], index: usize, lit: &Range<usize>) -> usize {
    let order = |at: usize| rows.get(at).map_or(rows.len(), |row| row.order);
    if index >= lit.end { order(index) - order(lit.end) + 1 } else { order(lit.start) - order(index) }
}

/// Kepekatan isi di ketinggian `y`: penuh di tengah bidang, dan hilang
/// perlahan di tepi atas dan bawahnya.
fn edge_light(y: f32, reach: Rangef, fade: f32) -> f32 {
    let inside = ((y - reach.min).min(reach.max - y) / fade).clamp(0.0, 1.0);
    inside * inside * (3.0 - 2.0 * inside)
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

/// Yang terjadi pada susunan barisnya di bingkai ini.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arranged {
    Same,
    /// Barisnya disusun ulang, misalnya karena bidangnya berubah.
    Again,
    /// Lirik yang baru datang.
    Fresh,
}

/// Baris-baris lirik yang meluncur mengikuti lagu.
#[derive(Default)]
pub(crate) struct Roll {
    shape: Option<Shape>,
    rows: Vec<Row>,
    /// Gambar kabur tiap baris, dibuat begitu barisnya terlihat.
    softs: Vec<Option<Soft>>,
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
    pub fn show(&mut self, ui: &mut Ui, actions: &mut Vec<Action>, lane: &Lane<'_>) {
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

        let lit = sung.map_or(0..0, |index| sounding(&self.rows, index, position));
        let looks: Vec<Look> = (0..self.rows.len())
            .map(|index| match self.rows[index].part {
                Part::Rest(_) if resting != Some(index) || sung != Some(index) => Look { light: 0.0, ..SUNG },
                Part::End => Look { light: 0.0, ..SUNG },
                Part::Words(_) if !timed => Look { light: EVEN, ..SUNG },
                Part::Words(_) if !lit.contains(&index) => self.waiting(index, &lit),
                Part::Rest(_) | Part::Words(_) => SUNG,
            })
            .collect();
        self.step(ui, lane, arranged, &looks, focus, aimed.unwrap_or(0), now);

        let singing = self.paint(ui, actions, lane, position, &lit);
        if lane.playing && singing {
            gerak::keep_fading(ui.ctx());
        } else if lane.playing {
            // Titik-titik jeda terisi sedikit demi sedikit.
            let step = resting.map(|_| Duration::from_millis(100));
            if let Some(wait) = [next, step].into_iter().flatten().min() {
                ui.ctx().request_repaint_after(wait.max(Duration::from_millis(40)));
            }
        }
    }

    /// Rupa baris yang tidak sedang dinyanyikan.
    fn waiting(&self, index: usize, lit: &Range<usize>) -> Look {
        if self.pointed == Some(index) {
            return Look { light: POINTED, blur: 0.0, size: 0.0 };
        }
        if self.scroll.is_some() {
            return Look { light: BROWSED, blur: 0.0, size: 0.0 };
        }
        let away = away(&self.rows, index, lit).clamp(1, DIM.len()) - 1;
        Look { light: DIM[away], blur: HAZE[away], size: 0.0 }
    }

    /// Menggerakkan semua barisnya satu bingkai. `lead` baris yang dituju.
    #[expect(clippy::too_many_arguments, reason = "keadaan satu bingkai, dipakai sekali")]
    fn step(
        &mut self,
        ui: &Ui,
        lane: &Lane<'_>,
        arranged: Arranged,
        looks: &[Look],
        focus: f32,
        lead: usize,
        now: f64,
    ) {
        // Tempat yang dituju tepat di piksel layar, supaya hurufnya tajam.
        let (anchor, scale) = (lane.anchor(), ui.pixels_per_point());
        let snap = |y: f32| ((anchor + y) * scale).round() / scale - anchor;
        let still = arranged == Arranged::Again || !gerak::enabled();
        // Selama digulung sendiri, barisnya mengikuti roda tanpa tertinggal.
        let direct = still || self.scroll.is_some();
        let dt = self.stepped.map_or(0.0, |before| (now - before).max(0.0) as f32);
        let mut moving = false;
        for (index, (row, look)) in self.rows.iter_mut().zip(looks).enumerate() {
            let goal = snap(row.top - focus);
            if arranged == Arranged::Fresh && !still {
                let from = ENTRANCE + SPREAD * index.saturating_sub(lead).min(STAGGERED) as f32;
                (row.y, row.goal) = (Spring::still(goal + from), goal);
                row.become_at_once(Look { light: 0.0, blur: soft::MOST, size: 0.0 });
            }
            if direct {
                row.jump(goal);
            } else {
                let behind = if self.wave { index.saturating_sub(lead).min(STAGGERED) } else { 0 };
                moving |= row.glide(goal, STAGGER * behind as f64, now, dt);
            }
            if still {
                row.become_at_once(*look);
            } else {
                moving |= row.turn(*look, dt);
            }
            if look.size < 1.0 {
                row.waited = row.light.at;
            }
        }
        self.stepped = moving.then_some(now);
        if moving {
            ui.ctx().request_repaint();
        }
    }

    /// Menyusun ulang barisnya kalau lirik, ukuran, atau isi tambahannya
    /// berganti.
    fn rearrange(&mut self, ui: &Ui, lane: &Lane<'_>, now: f64) -> Arranged {
        let shape = Shape::of(ui, lane);
        if self.shape.as_ref() == Some(&shape) {
            return Arranged::Same;
        }
        let before = self.shape.as_ref();
        let same_song = before.is_some_and(|before| before.song == shape.song && before.words == shape.words);
        if !before.is_some_and(|before| same_song && before.below == shape.below) {
            self.fresh = now;
        }
        if !same_song {
            (self.scroll, self.chosen, self.aimed, self.stepped) = (None, None, None, None);
        }
        self.rows = numbered(match lane.lyrics {
            Lyrics::Synced(lines) => timed_rows(lines),
            Lyrics::Plain(lines) => plain_rows(lines),
            Lyrics::Instrumental => Vec::new(),
        });
        self.softs = self.rows.iter().map(|_| None).collect();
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
        if same_song { Arranged::Again } else { Arranged::Fresh }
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
                let nearest = self.rows.iter().min_by(|a, b| a.y.at.abs().total_cmp(&b.y.at.abs()));
                self.scroll = nearest.map(|row| (row.top - row.y.at, now));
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
        let first = self.rows.iter().position(Row::is_words).unwrap_or(0);
        let last = self.rows.iter().rposition(Row::is_words).unwrap_or(first);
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
    /// dari sana. `lit` baris yang sedang dinyanyikan. Benar selama masih ada
    /// hurufnya yang belum menyala.
    fn paint(
        &mut self,
        ui: &mut Ui,
        actions: &mut Vec<Action>,
        lane: &Lane<'_>,
        position: Duration,
        lit: &Range<usize>,
    ) -> bool {
        let anchor = lane.anchor();
        let left = lane.area.left();
        let points = lane.extras.points;
        let ink = theme::strong();
        // Tulisan gelap di tema terang tidak bercahaya.
        let shines = ink.r() > 128;
        let fresh = gerak::progress(ui.ctx(), self.fresh, FRESH);
        let reach = lane.reach();
        let edge = |y: f32| edge_light(y, reach, lane.fade());
        let hovering = HOVERING - ui.input(|input| input.pointer.time_since_last_movement());
        let pointing = lane.pointing && hovering > 0.0;
        // Gambar huruf egui, disalin sekali kalau ada baris yang baru terlihat.
        let mut atlas: Option<ColorImage> = None;
        let mut seen: Option<Range<usize>> = None;
        let (mut pointed, mut chosen, mut unfinished) = (None, None, false);
        for (index, (row, soft)) in self.rows.iter().zip(&mut self.softs).enumerate() {
            let (top, opacity) = (anchor + row.y.at, row.light.at * fresh);
            let (middle, bottom) = (top + row.height / 2.0, top + row.height);
            if opacity < 0.01 || bottom <= reach.min || top >= reach.max {
                continue;
            }
            match row.part {
                Part::Words(line) => {
                    seen = Some(seen.map_or(index, |seen| seen.start)..index + 1);
                    let galley = lane.galley(ui.painter(), line);
                    let rect = Rect::from_min_size(pos2(left, top), galley.size());
                    let mut touch = rect.expand2(vec2(INSET, self.gap * 0.4));
                    touch = touch.with_min_y(touch.top().max(reach.min));
                    touch = touch.with_max_y(touch.bottom().min(reach.max));
                    let id = Id::unique(("baris-lirik", index));
                    if let Lyrics::Synced(lines) = lane.lyrics {
                        let response = ui.interact(touch, id, Sense::CLICK);
                        let sung = lit.contains(&index);
                        response.widget_info(|| WidgetInfo::selected(Role::Button, true, sung, galley.text()));
                        if pointing && response.hovered() {
                            pointed = Some(index);
                            ui.ctx().request_repaint_after(Duration::from_secs_f32(hovering));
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

                    // Yang baru selesai dinyanyikan memudar dengan semua
                    // hurufnya menyala.
                    let singing = match lane.lyrics {
                        Lyrics::Synced(lines) if row.size.at > 0.0 => {
                            Singing::new(&lines[line], &galley, points, position, row.singing())
                        }
                        _ => None,
                    };
                    unfinished |= lit.contains(&index) && singing.as_ref().is_some_and(|singing| !singing.is_done());
                    if soft.is_none() && (row.blur.at > 0.0 || singing.is_some()) {
                        let atlas = atlas.get_or_insert_with(|| {
                            // Egui sesekali mengosongkan gambarnya, jadi huruf
                            // baris lain yang terlihat dibuat dulu.
                            for other in &self.rows {
                                let top = anchor + other.y.at;
                                if let Part::Words(line) = other.part
                                    && top < reach.max
                                    && top + other.height > reach.min
                                {
                                    lane.galley(ui.painter(), line);
                                }
                            }
                            ui.ctx().fonts(|fonts| fonts.image())
                        });
                        *soft = Soft::new(ui.ctx(), atlas, &galley, points);
                    }
                    let scale = 1.0 - SMALLER * (1.0 - row.size.at);
                    let place = Placing { origin: rect.min, pivot: rect.left_center(), scale };
                    let whole = edge(top).min(edge(bottom)) >= 1.0;
                    let edge: Option<&dyn Fn(f32) -> f32> = if whole { None } else { Some(&edge) };
                    let strength = Strength { ink, opacity, edge, singing: singing.as_ref() };
                    if let Some(soft) = soft.as_ref().filter(|_| shines) {
                        soft.glow(ui.painter(), &galley, place, &strength);
                    }
                    soft::paint(ui.painter(), &galley, soft.as_ref(), row.blur.at, place, &strength);
                }
                Part::Rest(until) => {
                    let length = until.saturating_sub(row.at).as_secs_f32().max(0.1);
                    let passed = position.saturating_sub(row.at).as_secs_f32() / length;
                    let radius = points * 0.15 * row.size.at;
                    for dot in 0..3 {
                        let filled = (passed * 3.0 - dot as f32).clamp(0.0, 1.0);
                        let center = pos2(left + points * (0.15 + dot as f32 * 0.62), middle);
                        let ink = ink.gamma_multiply(opacity * edge(middle) * (0.28 + 0.72 * filled));
                        ui.painter().circle_filled(center, radius, ink);
                    }
                    let rect = Rect::from_min_size(pos2(left, top), vec2(points * 1.6, row.height));
                    let response = ui.interact(rect, Id::unique(("jeda-lirik", index)), Sense::hover());
                    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Jeda tanpa vokal"));
                }
                Part::End => {}
            }
        }
        // Gambar baris yang sudah jauh dibuang.
        if let Some(seen) = seen {
            let near = seen.start.saturating_sub(KEPT)..seen.end + KEPT;
            for (index, soft) in self.softs.iter_mut().enumerate() {
                if !near.contains(&index) {
                    *soft = None;
                }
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
        unfinished
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(seconds: f32, text: &str) -> Line {
        Line::new(Duration::from_secs_f32(seconds), text)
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
        let rows = numbered(timed_rows(&lines));
        let at = |seconds: f32| current(&rows, Duration::from_secs_f32(seconds));
        assert_eq!(at(0.5), None);
        assert_eq!(at(1.0), Some(0));
        assert_eq!(at(4.9), Some(2));
        assert_eq!(together(&rows, 2), 1..3);
        assert_eq!(together(&rows, 0), 0..1);
        assert_eq!(together(&rows, 3), 3..4);
        assert_eq!([0, 3].map(|index| away(&rows, index, &(1..3))), [1, 1], "di kedua sisinya");
    }

    #[test]
    fn unsung_letters_do_not_flash_when_their_line_starts() {
        // Dari baris yang menunggu, dan dari baris yang sedang ditunjuk.
        for waiting in [Look { light: DIM[0], blur: HAZE[0], size: 0.0 }, Look { light: POINTED, blur: 0.0, size: 0.0 }]
        {
            let mut row = Row::new(Part::Words(0), Duration::ZERO, false);
            row.become_at_once(waiting);
            row.waited = waiting.light;
            let mut before = waiting.light;
            let highest = waiting.light.max(UNSUNG) + 0.005;
            for _ in 0..60 {
                row.turn(SUNG, 1.0 / 60.0);
                let unsung = row.light.at * row.singing().unsung;
                assert!(unsung <= highest, "{unsung} melebihi {highest}");
                assert!((unsung - before).abs() < 0.09, "berubah perlahan: {before} ke {unsung}");
                before = unsung;
            }
            assert!((before - UNSUNG).abs() < 0.01 && row.singing().glow == 1.0, "{before}");
        }
    }

    #[test]
    fn a_line_stays_lit_until_it_is_finished() {
        let sung = |from: f32, until: f32| Line { until: Some(Duration::from_secs_f32(until)), ..line(from, "baris") };
        // Baris kedua mulai sebelum baris pertama selesai.
        let rows = numbered(timed_rows(&[sung(1.0, 4.0), sung(3.0, 5.0), sung(6.0, 8.0)]));
        let lit = |index: usize, position: f32| sounding(&rows, index, Duration::from_secs_f32(position));
        assert_eq!(lit(1, 3.5), 0..2);
        assert_eq!(lit(1, 4.2), 1..2);
        assert_eq!(lit(2, 5.9), 2..3);
        assert_eq!(lit(0, 0.9), 0..1);
    }

    #[test]
    fn distance_counts_only_the_lines() {
        // Titik-titik jeda di antaranya tidak dihitung sebagai baris.
        let lines = [line(6.0, "satu"), line(8.0, ""), line(20.0, "dua"), line(22.0, "tiga"), line(24.0, "")];
        let rows = numbered(timed_rows(&lines));
        assert_eq!(rows.len(), 6);
        let from = |lit: Range<usize>| [1, 3, 4].map(|index| away(&rows, index, &lit));
        assert_eq!(from(0..0), [1, 2, 3], "belum ada yang dinyanyikan");
        assert_eq!(from(0..1), [1, 2, 3], "jeda sebelum baris pertama");
        assert_eq!(from(2..3), [1, 1, 2], "jeda di tengah lagu");
        assert_eq!(from(4..5)[..2], [2, 1]);
        assert_eq!(from(5..6), [3, 2, 1], "sesudah baris terakhir");
    }

    #[test]
    fn springs_arrive_without_passing_their_goal() {
        // Hasilnya sama di layar 60 Hz, di layar 144 Hz, dan dalam satu
        // langkah panjang.
        let after = |steps: u32| {
            let mut spring = Spring::still(100.0);
            let mut before = spring.at;
            for _ in 0..steps {
                spring.pull(0.0, PULL, 0.5 / steps as f32, 0.2);
                assert!(spring.at >= 0.0 && spring.at <= before, "tidak melewati tujuannya atau berbalik");
                before = spring.at;
            }
            spring.at
        };
        let (slow, fast, once) = (after(30), after(72), after(1));
        assert!((slow - fast).abs() < 0.5 && (slow - once).abs() < 0.5, "{slow} {fast} {once}");
        assert!(slow < 6.0, "setengah detik hampir sampai: {slow}");

        let mut spring = Spring::still(100.0);
        assert!(spring.pull(0.0, PULL, 0.0, 0.2));
        assert_eq!(spring.at, 100.0, "belum bergerak di bingkai pertama");
        for _ in 0..120 {
            spring.pull(0.0, PULL, 1.0 / 60.0, 0.2);
        }
        assert_eq!(spring, Spring::default(), "akhirnya benar-benar diam");
    }

    #[test]
    fn lower_rows_leave_later() {
        let mut rows =
            [Row::new(Part::Words(0), Duration::ZERO, false), Row::new(Part::Words(1), Duration::ZERO, false)];
        let frame = 1.0 / 60.0;
        for step in 0..60 {
            let now = f64::from(step) * frame;
            for (index, row) in rows.iter_mut().enumerate() {
                row.glide(-50.0, STAGGER * 3.0 * index as f64, now, if step == 0 { 0.0 } else { frame as f32 });
            }
            assert!(rows[0].y.at <= rows[1].y.at, "yang bawah tidak pernah mendahului");
            if step == 4 {
                assert!(rows[0].y.at < 0.0 && rows[1].y.at == 0.0, "yang bawah belum berangkat");
            }
        }
        assert!(rows.iter().all(|row| row.y.at < -45.0), "keduanya sampai");
        // Tujuan yang batal tidak ditunggu lagi.
        let mut row = Row::new(Part::Words(0), Duration::ZERO, false);
        assert!(row.glide(-50.0, 1.0, 0.0, 0.0));
        assert!(!row.glide(0.0, 1.0, 0.1, 0.1) && row.due.is_none());
    }

    #[test]
    fn rows_fade_at_the_edges() {
        let reach = Rangef::new(100.0, 500.0);
        assert_eq!(edge_light(300.0, reach, 50.0), 1.0);
        assert_eq!(edge_light(100.0, reach, 50.0), 0.0);
        assert_eq!(edge_light(560.0, reach, 50.0), 0.0);
        assert!((edge_light(125.0, reach, 50.0) - 0.5).abs() < 1e-6);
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
        let mut roll = Roll { chosen: Some((wanted, 10.0)), ..Roll::default() };
        assert_eq!(roll.position(clock(12), 10.5 + SEEKING), Duration::from_secs(12));
        assert!(roll.chosen.is_none());
    }
}
