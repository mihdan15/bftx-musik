//! Baris lirik yang menyala mengikuti nyanyiannya, huruf demi huruf.
//!
//! Waktu tiap katanya dari [`Line::words`]. Di dalam satu kata, nyalanya
//! berjalan rata dari huruf pertama sampai kata berikutnya. Huruf yang sedang
//! dilewati bercahaya, dan yang belum dinyanyikan redup.

use std::time::Duration;

use bftx_musik_core::lyrics::Line;
use egui::Galley;

/// Lebar peralihan dari huruf yang redup ke yang menyala, dan jangkauan cahaya
/// di ujungnya, dihitung dari ukuran hurufnya.
const RAMP: f32 = 0.85;
const HALO: f32 = 1.3;
/// Terang huruf yang belum dinyanyikan, dibanding yang menyala.
pub const UNSUNG: f32 = 0.42;
/// Cahaya di sekitar huruf yang sudah menyala, dan tambahannya di ujungnya.
const AFTER: f32 = 0.24;
const AT_FRONT: f32 = 0.75;
/// Satu kata menyala paling lama selama ini, supaya nyalanya tidak merayap
/// kalau sesudahnya ada jeda.
const LONGEST_WORD: f32 = 2.2;
/// Lama huruf-huruf terakhir selesai menyala sesudah barisnya selesai.
const TAIL: f32 = 0.25;

/// Sejauh mana sebuah baris sudah dinyanyikan pada satu saat.
#[derive(Debug, Clone, PartialEq)]
pub struct Singing {
    /// Baris-baris tampilannya: tepi kiri tulisannya, dan panjang tulisan di
    /// baris-baris sebelumnya.
    rows: Vec<(f32, f32)>,
    /// Sejauh mana nyalanya, dihitung sepanjang tulisannya.
    front: f32,
    total: f32,
    points: f32,
    look: Look,
}

/// Rupa baris yang sedang dinyanyikan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Terang huruf yang belum dinyanyikan, dari 0 sampai 1.
    pub unsung: f32,
    /// Kekuatan cahayanya, dari 0 sampai 1.
    pub glow: f32,
}

impl Look {
    pub const FULL: Look = Look { unsung: UNSUNG, glow: 1.0 };
}

impl Singing {
    /// Baris `line` pada posisi lagu `at`. `galley` tulisannya, yang hurufnya
    /// berukuran `points` dan boleh diikuti baris lain di bawahnya, misalnya
    /// terjemahannya. Kosong kalau waktu katanya tidak ada.
    pub fn new(line: &Line, galley: &Galley, points: f32, at: Duration, look: Look) -> Option<Singing> {
        let count = line.text.chars().count();
        // Tempat tiap huruf sepanjang tulisannya.
        let mut places = Vec::with_capacity(count);
        let mut rows = Vec::new();
        let mut before = 0.0;
        for placed in &galley.rows {
            if places.len() >= count {
                break;
            }
            let glyphs = &placed.row.glyphs[..placed.row.glyphs.len().min(count - places.len())];
            let first = glyphs.first().map_or(0.0, |glyph| glyph.pos.x);
            rows.push((placed.pos.x + first, before));
            places.extend(glyphs.iter().map(|glyph| before + glyph.pos.x - first));
            before += glyphs.iter().map(|glyph| glyph.max_x() - first).fold(0.0, f32::max);
        }
        let total = before;
        let steps: Vec<(f32, f32)> = line
            .words
            .iter()
            .filter_map(|word| places.get(word.from).map(|place| (word.at.as_secs_f32(), *place)))
            .collect();
        let (first, last) = (steps.first()?, steps.last()?);
        let until = line.until.map_or(last.0, |until| until.as_secs_f32()).max(last.0);
        let at = at.as_secs_f32();
        let ramp = points * RAMP;
        let front = if at < first.0 {
            0.0
        } else if at >= until {
            total + ramp * ((at - until) / TAIL).min(1.0)
        } else {
            let index = steps.iter().rposition(|(start, _)| *start <= at).unwrap_or(0);
            let (start, from) = steps[index];
            let (end, to) = steps.get(index + 1).copied().unwrap_or((until, total));
            let length = (end - start).clamp(0.001, LONGEST_WORD);
            from + (to - from) * ((at - start) / length).min(1.0)
        };
        Some(Singing { rows, front, total, points, look })
    }

    /// Banyaknya baris tampilan yang ikut menyala. Baris di bawahnya, misalnya
    /// terjemahannya, tidak.
    pub fn rows(&self) -> usize {
        self.rows.len()
    }

    /// Semua hurufnya sudah menyala.
    pub fn is_done(&self) -> bool {
        self.front >= self.total + self.points * RAMP - 0.01
    }

    fn place(&self, row: usize, x: f32) -> Option<f32> {
        self.rows.get(row).map(|(left, before)| before + x - left)
    }

    /// Terang titik `x` di baris tampilan ke-`row`, dari yang belum dinyanyikan
    /// sampai 1.
    pub fn light(&self, row: usize, x: f32) -> f32 {
        let Some(place) = self.place(row, x) else { return 1.0 };
        self.mixed((self.front - place) / (self.points * RAMP))
    }

    /// Terang bagian yang sudah dinyanyikan sebanyak `sung`, dari 0 sampai 1.
    fn mixed(&self, sung: f32) -> f32 {
        egui::lerp(self.look.unsung..=1.0, sung.clamp(0.0, 1.0))
    }

    /// Cahaya di sekitar titik `x` di baris tampilan ke-`row`, dari 0 sampai 1.
    pub fn halo(&self, row: usize, x: f32) -> f32 {
        let Some(place) = self.place(row, x) else { return 0.0 };
        let middle = self.front - self.points * RAMP * 0.5;
        let away = (place - middle) / (self.points * HALO);
        let sung = (0.5 - away * 0.5).clamp(0.0, 1.0);
        // Cahaya di ujungnya padam begitu barisnya selesai.
        let left = ((self.total + self.points * RAMP - self.front) / (self.points * RAMP)).clamp(0.0, 1.0);
        self.look.glow * (AFTER * sung + AT_FRONT * left * (-away * away * 2.0).exp())
    }

    /// Terang rata-rata seluruh barisnya, untuk gambar kaburnya.
    pub fn average(&self) -> f32 {
        self.mixed(self.front / self.total.max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::lyrics::Word;
    use egui::{Color32, Context, FontId};

    use super::*;

    const POINTS: f32 = 20.0;

    /// Baris "Lampu kota" yang katanya mulai pada detik 10 dan 11, selesai
    /// pada detik 12, dengan terjemahan di bawahnya.
    fn line() -> Line {
        let word = |at: u64, from: usize| Word { at: Duration::from_secs(at), from };
        Line {
            words: vec![word(10, 0), word(11, 6)],
            until: Some(Duration::from_secs(12)),
            ..Line::new(Duration::from_secs(10), "Lampu kota")
        }
    }

    /// Menjalankan `check` dengan tulisan `text` yang dilipat selebar `width`.
    fn laid_out(text: &str, width: f32, check: impl Fn(&Galley)) {
        let ctx = Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = FontId::proportional(POINTS);
            check(&ui.painter().layout(text.to_owned(), font, Color32::WHITE, width));
        });
        output.textures_delta.clear();
    }

    fn at(galley: &Galley, seconds: f32) -> Singing {
        Singing::new(&line(), galley, POINTS, Duration::from_secs_f32(seconds), Look::FULL).expect("ada waktu katanya")
    }

    #[test]
    fn letters_light_up_in_turn() {
        laid_out("Lampu kota\nCity lights", f32::INFINITY, |galley| {
            let glyphs = &galley.rows[0].row.glyphs;
            let (first, second, end) = (glyphs[0].pos.x, glyphs[6].pos.x, glyphs[9].max_x());
            let before = at(galley, 9.9);
            assert_eq!(before.rows(), 1, "terjemahannya tidak ikut menyala");
            assert_eq!(before.light(0, first + 1.0), UNSUNG, "belum mulai");
            // Saat kata kedua mulai, nyalanya tepat di huruf pertamanya.
            let half = at(galley, 11.0);
            assert_eq!(half.light(0, first), 1.0);
            assert!((half.light(0, second) - UNSUNG).abs() < 0.02 && half.light(0, end) == UNSUNG);
            let later = at(galley, 11.5);
            assert!(later.light(0, second) > 0.6 && later.light(0, end) < 0.5);
            assert!(!later.is_done());
            let done = at(galley, 12.3);
            assert!(done.is_done() && done.light(0, end) == 1.0);
            assert_eq!(half.light(1, first), 1.0, "terjemahannya tetap");
        });
    }

    #[test]
    fn the_light_goes_on_in_the_next_row() {
        // Dilipat di antara dua katanya.
        laid_out("Lampu kota", 90.0, |galley| {
            assert_eq!(galley.rows.len(), 2);
            let half = at(galley, 11.0);
            assert_eq!(half.rows(), 2);
            let left = galley.rows[0].pos.x;
            assert_eq!(half.light(0, left + 5.0), 1.0);
            assert!((half.light(1, left) - UNSUNG).abs() < 0.12, "{}", half.light(1, left));
            assert_eq!(at(galley, 12.3).light(1, left + 30.0), 1.0);
        });
    }

    #[test]
    fn the_glow_follows_the_front() {
        laid_out("Lampu kota", f32::INFINITY, |galley| {
            let glyphs = &galley.rows[0].row.glyphs;
            let half = at(galley, 11.0);
            let (first, front, end) = (glyphs[0].pos.x, glyphs[6].pos.x - 8.0, glyphs[9].max_x());
            assert!(half.halo(0, front) > half.halo(0, first) + 0.2, "paling terang di ujungnya");
            assert!(half.halo(0, first) > 0.15 && half.halo(0, end) < 0.05);
            let done = at(galley, 12.3);
            assert!((done.halo(0, front) - AFTER).abs() < 0.05, "tinggal cahaya lembutnya");
        });
    }

    #[test]
    fn lines_without_word_times_do_not_light_up() {
        laid_out("Lampu kota", f32::INFINITY, |galley| {
            let plain = Line::new(Duration::from_secs(10), "Lampu kota");
            assert_eq!(Singing::new(&plain, galley, POINTS, Duration::from_secs(11), Look::FULL), None);
            // Selama barisnya baru mendapat fokus, hurufnya masih sama terang.
            let calm = Singing { look: Look { unsung: 1.0, glow: 0.0 }, ..at(galley, 11.0) };
            assert_eq!((calm.light(0, 500.0), calm.halo(0, 0.0), calm.average()), (1.0, 0.0, 1.0));
        });
    }

    #[test]
    fn a_word_before_a_pause_does_not_crawl() {
        laid_out("Lampu kota", f32::INFINITY, |galley| {
            let mut slow = line();
            slow.words[1].at = Duration::from_secs(20);
            slow.until = Some(Duration::from_secs(21));
            let singing = Singing::new(&slow, galley, POINTS, Duration::from_secs(13), Look::FULL).unwrap();
            let end = galley.rows[0].row.glyphs[4].max_x();
            assert!(singing.light(0, end - POINTS * RAMP) > 0.99, "kata pertamanya sudah menyala semua");
        });
    }
}
