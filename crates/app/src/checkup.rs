//! Kapan sesi akun Google ditanyakan ke YouTube.
//!
//! Satu halaman yang dijawab seolah-olah belum masuk belum berarti sesinya
//! berakhir, jadi akunnya ditanyakan dulu. Sesi yang ternyata tidak dikenali
//! tetap disimpan dan ditanyakan lagi sesekali, karena penolakannya bisa
//! sementara.

use std::time::{Duration, Instant};

/// Akun yang tidak dikenali, atau yang belum bisa ditanyakan, ditanyakan lagi
/// setelah selang-selang ini, lalu tiap selang yang terakhir.
const AGAIN: [Duration; 4] = [
    Duration::from_secs(30),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
    Duration::from_secs(6 * 60 * 60),
];
/// Halaman yang meragukan dimuat ulang paling sering sekali dalam selang ini.
const DOUBT_EVERY: Duration = Duration::from_secs(5 * 60);

/// Pemeriksaan untuk satu sesi akun.
#[derive(Debug, Default)]
pub struct Checkups {
    /// Pertanyaannya sedang dikirim.
    asking: bool,
    /// Ada halaman yang dijawab seolah-olah belum masuk.
    doubted: bool,
    /// Kapan halaman-halaman seperti itu terakhir dimuat ulang.
    reloaded: Option<Instant>,
    /// Kapan akunnya ditanyakan lagi.
    again: Option<Instant>,
    /// Pertanyaan yang gagal sejak terakhir berhasil.
    failures: usize,
}

impl Checkups {
    /// Sebuah halaman dijawab seolah-olah belum masuk. Benar kalau akunnya
    /// perlu ditanyakan sekarang.
    pub fn doubt(&mut self, now: Instant) -> bool {
        if self.reloaded.is_some_and(|at| now.saturating_duration_since(at) < DOUBT_EVERY) {
            return false;
        }
        self.doubted = true;
        !self.asking
    }

    /// Pertanyaannya dikirim.
    pub fn asked(&mut self) {
        self.asking = true;
        self.again = None;
    }

    /// YouTube mengenali akunnya. Benar kalau halaman-halaman yang tadi
    /// dijawab seolah-olah belum masuk perlu dimuat ulang.
    pub fn recognized(&mut self, now: Instant) -> bool {
        (self.asking, self.again, self.failures) = (false, None, 0);
        let doubted = std::mem::take(&mut self.doubted);
        if doubted {
            self.reloaded = Some(now);
        }
        doubted
    }

    /// Akunnya tidak dikenali, atau YouTube tidak bisa dihubungi. Ditanyakan
    /// lagi nanti.
    pub fn failed(&mut self, now: Instant) {
        self.asking = false;
        self.again = Some(now + AGAIN[self.failures.min(AGAIN.len() - 1)]);
        self.failures += 1;
    }

    /// Lama sampai akunnya perlu ditanyakan lagi, kalau perlu.
    pub fn due(&self, now: Instant) -> Option<Duration> {
        self.again.map(|at| at.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    #[test]
    fn a_doubt_is_settled_by_asking_once() {
        let start = Instant::now();
        let mut checkups = Checkups::default();
        assert!(checkups.doubt(start));
        checkups.asked();
        assert!(!checkups.doubt(start), "pertanyaannya sedang dikirim");
        assert!(checkups.recognized(start), "halamannya dimuat ulang sekali");
        assert!(!checkups.doubt(start + MINUTE), "halaman yang tetap begitu tidak dimuat ulang terus");
        assert!(checkups.doubt(start + 6 * MINUTE));
        checkups.asked();
        checkups.recognized(start + 6 * MINUTE);
        checkups.asked();
        assert!(!checkups.recognized(start + 7 * MINUTE), "tidak ada yang meragukan");
    }

    #[test]
    fn failures_are_asked_again_ever_less_often() {
        let start = Instant::now();
        let mut checkups = Checkups::default();
        assert_eq!(checkups.due(start), None);
        for wait in [AGAIN[0], AGAIN[1], AGAIN[2], AGAIN[3], AGAIN[3]] {
            checkups.failed(start);
            assert_eq!(checkups.due(start), Some(wait));
            assert_eq!(checkups.due(start + wait + MINUTE), Some(Duration::ZERO));
            checkups.asked();
            assert_eq!(checkups.due(start + wait + MINUTE), None);
        }
        checkups.recognized(start);
        checkups.failed(start);
        assert_eq!(checkups.due(start), Some(AGAIN[0]), "hitungannya mulai lagi");
    }
}
