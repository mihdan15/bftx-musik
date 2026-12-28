//! Baris lirik yang tampil sendirian di mini player.
//!
//! Baris yang diganti naik sambil mengabur sampai hilang, lalu penggantinya
//! naik dari bawah sambil menajam. Hurufnya menyala satu per satu mengikuti
//! nyanyiannya (lihat [`crate::sing`]).
//!
//! Baris yang tidak muat dibagi di antara kata menjadi beberapa bagian.
//! Bagian berikutnya tampil begitu bagian sebelumnya hampir selesai
//! dinyanyikan. Datangnya dari kanan, supaya terlihat sebagai sambungannya.

use std::ops::Range;
use std::time::Duration;

use bftx_musik_core::lyrics::{Line, Word};
use egui::text::{LayoutJob, TextWrapping};
use egui::{Color32, Id, Rect, Role, Sense, Ui, Vec2, WidgetInfo, vec2};

use crate::sing::{Look, Singing};
use crate::soft::{self, Placing, Soft, Strength};
use crate::{gerak, theme};

/// Ukuran hurufnya.
const POINTS: f32 = 14.5;
/// Baris yang sedikit terlalu panjang dikecilkan sampai sebesar ini. Yang lebih
/// panjang dibagi.
const SHRINKS: f32 = 0.92;
/// Kata tunggal yang tetap tidak muat dikecilkan sampai sebesar ini, lalu
/// dipotong.
const SMALLEST: f32 = 0.78;
/// Bagian terbanyak dari satu baris.
const MOST: usize = 6;
/// Bagian berikutnya sudah tampil selama ini sebelum gilirannya, asal kata
/// terakhir bagian sebelumnya sudah separuh jalan.
const EARLY: Duration = Duration::from_millis(300);
/// Jarak antara dua gambar selama hurufnya menyala satu per satu. Untuk huruf
/// sekecil ini kira-kira 30 kali sedetik sudah halus, dan mini player biasanya
/// terbuka berjam-jam.
const LIT_EVERY: Duration = Duration::from_millis(40);
/// Lama satu tulisan berganti, dan sejauh mana ia naik atau bergeser.
const TIME: f64 = 0.45;
const RISE: f32 = 12.0;
const SLIDE: f32 = 22.0;
/// Bagian dari waktunya sampai tulisan lamanya hilang, dan kapan tulisan
/// barunya mulai muncul.
const GONE: f32 = 0.5;
const COMES: f32 = 0.3;

#[derive(Default)]
pub(crate) struct Ticker {
    said: Option<Said>,
    before: Option<Said>,
    /// Kapan tulisannya terakhir berganti.
    since: f64,
    /// Yang terakhir berganti dua bagian dari baris yang sama.
    onward: bool,
    split: Option<Split>,
}

struct Said {
    text: String,
    ink: Color32,
    /// Untuk baris lirik: kapan barisnya dimulai, dan bagian ke berapa.
    part: Option<(Duration, usize)>,
    scale: f32,
    soft: Option<Soft>,
}

/// Baris yang sudah dibagi menjadi bagian-bagian yang muat di tempatnya.
struct Split {
    line: Line,
    room: f32,
    /// Semua bagiannya sama besar.
    scale: f32,
    /// Tiap bagian, dan kapan ia menggantikan bagian sebelumnya.
    parts: Vec<(Duration, Line)>,
}

impl Ticker {
    /// Menampilkan keterangan `text` di `row`.
    pub fn tell(&mut self, ui: &mut Ui, row: Rect, text: &str, ink: Color32) {
        self.show(ui, row, Said { text: text.to_owned(), ink, part: None, scale: 1.0, soft: None }, None);
    }

    /// Menampilkan baris `line` pada posisi lagu `at`, atau bagiannya yang
    /// sedang dinyanyikan. Mengembalikan berapa lama lagi harus digambar ulang
    /// kalau lagunya sedang berjalan. Kosong kalau tidak perlu.
    pub fn sing(&mut self, ui: &mut Ui, row: Rect, line: &Line, at: Duration) -> Option<Duration> {
        let room = row.width();
        if self.split.as_ref().is_none_or(|split| split.line != *line || split.room != room) {
            self.split = Some(Split::new(ui, line, room));
        }
        let split = self.split.take()?;
        let index = split.parts.iter().rposition(|(turn, _)| *turn <= at).unwrap_or(0);
        let (_, part) = &split.parts[index];
        let ink = theme::strong();
        let said = Said { text: part.text.clone(), ink, part: Some((line.at, index)), scale: split.scale, soft: None };
        let lights = self.show(ui, row, said, Some((part, at)));
        let next = split.parts.get(index + 1).map(|(turn, _)| turn.saturating_sub(at).max(LIT_EVERY));
        self.split = Some(split);
        if lights { Some(LIT_EVERY) } else { next }
    }

    /// Menggambar `next` di `row`. Benar selama ada hurufnya yang belum
    /// menyala.
    fn show(&mut self, ui: &mut Ui, row: Rect, next: Said, sung: Option<(&Line, Duration)>) -> bool {
        let response = ui.interact(row, Id::unique(("mini", "lirik")), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &next.text));
        if self.said.as_ref().is_none_or(|said| !said.is_same(&next)) {
            self.onward = self.said.as_ref().is_some_and(|said| said.leads_to(&next));
            self.before = self.said.replace(next);
            self.since = gerak::now(ui);
        }
        // Baris baru datang dari bawah, sambungannya dari kanan.
        let path = if self.onward { vec2(SLIDE, 0.0) } else { vec2(0.0, RISE) };
        let past = gerak::linear(ui.ctx(), self.since, TIME);
        let left = past / GONE;
        if left >= 1.0 {
            self.before = None;
        }
        if let Some(before) = &mut self.before {
            before.paint(ui, row, -left * left * path, left, 1.0 - left, None);
        }
        let came = gerak::ease_out((past - COMES) / (1.0 - COMES));
        self.said.as_mut().is_some_and(|said| said.paint(ui, row, (1.0 - came) * path, 1.0 - came, came, sung))
    }
}

impl Said {
    fn is_same(&self, next: &Said) -> bool {
        // Baris yang berulang dengan kata yang sama tidak berganti.
        let index = |said: &Said| said.part.map(|(_, index)| index);
        self.text == next.text && index(self) == index(next)
    }

    /// `next` sambungan dari bagian ini.
    fn leads_to(&self, next: &Said) -> bool {
        self.part.zip(next.part).is_some_and(|(this, next)| this.0 == next.0 && this.1 < next.1)
    }

    /// Menggambar tulisannya `shift` dari tempatnya, dengan `blur` dari 0
    /// sampai 1. Benar selama ada hurufnya yang belum menyala.
    fn paint(
        &mut self,
        ui: &Ui,
        row: Rect,
        shift: Vec2,
        blur: f32,
        opacity: f32,
        sung: Option<(&Line, Duration)>,
    ) -> bool {
        let painter = ui.painter();
        let mut job = LayoutJob::simple_singleline(self.text.clone(), theme::semibold(POINTS), self.ink);
        job.wrap = TextWrapping::truncate_at_width(row.width() / SMALLEST);
        let galley = painter.layout_job(job);
        let singing = sung.and_then(|(line, at)| Singing::new(line, &galley, POINTS, at, Look::FULL));
        if self.soft.is_none() && (blur > 0.0 || singing.is_some()) {
            let atlas = ui.ctx().fonts(|fonts| fonts.image());
            self.soft = Soft::new(ui.ctx(), &atlas, &galley, POINTS);
        }
        let scale = (row.width() / galley.size().x.max(1.0)).min(self.scale);
        let middle = row.center() + shift;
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

impl Split {
    fn new(ui: &Ui, line: &Line, room: f32) -> Split {
        let job = LayoutJob::simple_singleline(line.text.clone(), theme::semibold(POINTS), Color32::PLACEHOLDER);
        let galley = ui.painter().layout_job(job);
        let glyphs = galley.rows.iter().flat_map(|placed| &placed.row.glyphs);
        let edges: Vec<(f32, f32)> = glyphs.map(|glyph| (glyph.pos.x, glyph.max_x())).collect();
        let parts = divide(line, &edges, room / SHRINKS);
        let widest = parts.iter().map(|part| width_of(&edges, part)).fold(1.0, f32::max);
        Split { line: line.clone(), room, scale: (room / widest).min(1.0), parts: take_turns(line, &parts) }
    }
}

/// Lebar huruf-huruf `part`. `edges` tepi kiri dan kanan tiap huruf.
fn width_of(edges: &[(f32, f32)], part: &Range<usize>) -> f32 {
    let of = |index: usize| edges.get(index).copied();
    part.end.checked_sub(1).and_then(of).zip(of(part.start)).map_or(0.0, |(last, first)| last.1 - first.0)
}

/// Aksara yang tidak memakai spasi, jadi boleh dipisah di mana saja.
fn is_unspaced(letter: char) -> bool {
    matches!(letter, '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}')
}

/// Membagi `line` menjadi bagian-bagian yang lebarnya paling banyak `most`,
/// dalam nomor huruf. Batasnya di antara kata, sebisanya sesudah tanda baca, dan
/// lebarnya dibuat hampir sama supaya tidak ada satu kata pendek yang tampil
/// sendirian.
fn divide(line: &Line, edges: &[(f32, f32)], most: f32) -> Vec<Range<usize>> {
    /// Keuntungan memisah sesudah tanda baca, dibanding lebar yang tidak sama.
    const PAUSE: f32 = 0.3;
    let letters: Vec<char> = line.text.chars().collect();
    let whole = 0..letters.len();
    if edges.len() < letters.len() || width_of(edges, &whole) <= most {
        return vec![whole];
    }
    // Tempat sebuah bagian boleh dimulai, dan ujung barisnya.
    let can_start = |at: usize| {
        let before = letters[at - 1];
        before.is_whitespace() || is_unspaced(before) || is_unspaced(letters[at])
    };
    let words = line.words.iter().map(|word| word.from).filter(|at| (1..letters.len()).contains(at));
    let mut stops: Vec<usize> = std::iter::once(0).chain(words.filter(|at| can_start(*at))).collect();
    stops.push(letters.len());
    stops.dedup();
    let part = |from: usize, to: usize| {
        let blank = letters[stops[from]..stops[to]].iter().rev().take_while(|letter| letter.is_whitespace()).count();
        stops[from]..stops[to] - blank
    };
    let last = stops.len() - 1;
    let target = |count: usize| width_of(edges, &whole) / count as f32;
    for count in 2..=MOST.min(last) {
        // `best[n]` bagian-bagian terbaik sampai tempat ke-`n`: nilainya, dan
        // tempat mulai bagian terakhirnya.
        let mut best = vec![vec![None::<(f32, usize)>; last + 1]; count + 1];
        best[0][0] = Some((0.0, 0));
        for used in 1..=count {
            for to in used..=last {
                for from in used - 1..to {
                    let Some((before, _)) = best[used - 1][from] else { continue };
                    let part = part(from, to);
                    let width = width_of(edges, &part);
                    // Satu kata yang tidak muat tidak bisa dibagi lagi.
                    if width > most && to - from > 1 {
                        continue;
                    }
                    let rests =
                        to < last && part.end > 0 && ",.;:!?\u{2026}\u{3001}\u{3002}".contains(letters[part.end - 1]);
                    let cost = before + (width / target(count)).powi(2) - if rests { PAUSE } else { 0.0 };
                    if best[used][to].is_none_or(|(known, _)| cost < known) {
                        best[used][to] = Some((cost, from));
                    }
                }
            }
        }
        if best[count][last].is_none() {
            continue;
        }
        let (mut parts, mut to) = (Vec::new(), last);
        for used in (1..=count).rev() {
            let Some((_, from)) = best[used][to] else { break };
            parts.push(part(from, to));
            to = from;
        }
        parts.reverse();
        return parts;
    }
    vec![whole]
}

/// Tiap bagian `parts` sebagai baris sendiri dengan kata dan waktunya, dan kapan
/// ia menggantikan bagian sebelumnya.
fn take_turns(line: &Line, parts: &[Range<usize>]) -> Vec<(Duration, Line)> {
    let words_of = |part: &Range<usize>| -> Vec<Word> {
        line.words.iter().filter(|word| part.contains(&word.from)).copied().collect()
    };
    let words: Vec<Vec<Word>> = parts.iter().map(words_of).collect();
    // Kapan sebuah bagian mulai dinyanyikan.
    let starts = |index: usize| words.get(index).and_then(|words| words.first()).map(|word| word.at);
    let turn = |index: usize| {
        let Some(at) = starts(index).filter(|_| index > 0) else { return Duration::ZERO };
        let ending = words[index - 1].last().map_or(at, |word| word.at.min(at));
        at.saturating_sub(EARLY).max(ending + (at - ending) / 2)
    };
    let of = |(index, part): (usize, &Range<usize>)| {
        let own = words[index].iter().map(|word| Word { from: word.from - part.start, ..*word }).collect();
        let part = Line {
            at: starts(index).filter(|_| index > 0).unwrap_or(line.at),
            text: line.text.chars().skip(part.start).take(part.len()).collect(),
            words: own,
            until: starts(index + 1).or(line.until),
            exact: line.exact,
        };
        (turn(index), part)
    };
    parts.iter().enumerate().map(of).collect()
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::lyrics::paced;

    use super::*;

    /// Baris yang mulai pada detik 10 dan diikuti baris lain pada detik `next`.
    fn line(text: &str, next: u64) -> Line {
        let lines = vec![Line::new(Duration::from_secs(10), text), Line::new(Duration::from_secs(next), "Lalu")];
        paced(lines).swap_remove(0)
    }

    /// Bagian-bagian `text` kalau tiap huruf selebar 10 dan yang muat `most`
    /// huruf.
    fn parts(text: &str, most: usize) -> Vec<String> {
        let line = line(text, 18);
        let count = text.chars().count();
        let edges: Vec<(f32, f32)> =
            (0..count).map(|index| (index as f32 * 10.0, index as f32 * 10.0 + 10.0)).collect();
        let parts = divide(&line, &edges, most as f32 * 10.0);
        take_turns(&line, &parts).into_iter().map(|(_, part)| part.text).collect()
    }

    #[test]
    fn short_lines_stay_whole() {
        assert_eq!(parts("Lampu kota menyala", 18), ["Lampu kota menyala"]);
        assert_eq!(parts("", 10), [""]);
    }

    #[test]
    fn long_lines_are_divided_evenly_between_words() {
        let text = "Lampu kota menyala sepanjang malam di ujung jalan itu";
        assert_eq!(parts(text, 40), ["Lampu kota menyala sepanjang", "malam di ujung jalan itu"]);
        let three = parts(text, 22);
        assert_eq!(three.join(" "), text, "tidak ada yang hilang");
        assert!(three.len() == 3 && three.iter().all(|part| part.chars().count() <= 22), "{three:?}");
        // Satu kata pendek tidak tampil sendirian.
        assert_eq!(parts("Kita pulang sebelum hujan ya", 26), ["Kita pulang", "sebelum hujan ya"]);
    }

    #[test]
    fn a_comma_is_a_good_place_to_divide() {
        assert_eq!(
            parts("Kalau nanti hujan, kita tunggu saja di beranda", 32),
            ["Kalau nanti hujan,", "kita tunggu saja di beranda"]
        );
    }

    #[test]
    fn scripts_without_spaces_are_divided_between_letters() {
        let text = "\u{591c}\u{306e}\u{8857}\u{306b}\u{96e8}\u{304c}\u{964d}\u{308b}\u{9759}\u{304b}\u{306a}\u{6b4c}";
        let divided = parts(text, 7);
        assert_eq!(divided.concat(), text);
        assert!(divided.iter().all(|part| (5..=7).contains(&part.chars().count())), "{divided:?}");
    }

    #[test]
    fn a_word_that_never_fits_stands_alone() {
        assert_eq!(parts("Na-na-na-na-na-na-na-na", 10), ["Na-na-na-na-na-na-na-na"]);
        assert_eq!(parts("Oh na-na-na-na-na-na-na-na ya", 10), ["Oh", "na-na-na-na-na-na-na-na", "ya"]);
    }

    #[test]
    fn each_part_appears_shortly_before_its_first_word() {
        let line = line("Lampu kota menyala satu per satu di ujung jalan itu", 18);
        let count = line.text.chars().count();
        let edges: Vec<(f32, f32)> = (0..count).map(|index| (index as f32, index as f32 + 1.0)).collect();
        let turns = take_turns(&line, &divide(&line, &edges, 40.0));
        let [(first, one), (second, two)] = &turns[..] else { panic!("{turns:?}") };
        assert_eq!((*first, one.at), (Duration::ZERO, line.at));
        let ends = one.words.last().unwrap().at;
        assert!(*second > ends && *second < two.at, "{ends:?} {second:?} {:?}", two.at);
        assert!(two.at - *second <= EARLY);
        // Hurufnya menyala sampai bagian berikutnya mulai, dan bagian terakhir
        // sampai barisnya selesai.
        assert_eq!((one.until, two.until), (Some(two.at), line.until));
        assert_eq!(two.words[0].from, 0);
        assert_eq!(one.words.len() + two.words.len(), line.words.len());
    }
}
