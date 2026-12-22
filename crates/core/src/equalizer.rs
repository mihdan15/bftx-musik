//! Equalizer sepuluh pita.
//!
//! Tiap pita menaikkan atau menurunkan suara di sekitar satu frekuensi.
//! Penguatannya diubah sedikit demi sedikit, jadi menggeser pita selagi lagu
//! berjalan tidak menimbulkan bunyi klik. Kalau semua pita di nol, sampel
//! lewat tanpa diubah.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Jumlah pita.
pub const BAND_COUNT: usize = 10;
/// Frekuensi tengah tiap pita, dalam Hz. Jaraknya satu oktaf.
pub const BANDS: [f32; BAND_COUNT] = [31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0];
/// Penguatan terbesar tiap pita, ke atas dan ke bawah, dalam dB.
pub const MAX_GAIN: f32 = 12.0;

/// Penguatan tiap pita dalam dB, urut seperti [`BANDS`].
pub type Gains = [f32; BAND_COUNT];
/// Semua pita di nol: suara tidak diubah.
pub const FLAT: Gains = [0.0; BAND_COUNT];

/// Setelan siap pakai dan namanya.
pub const PRESETS: [(&str, Gains); 10] = [
    ("Datar", FLAT),
    ("Bas tebal", [6.0, 5.5, 4.5, 2.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Bas tipis", [-6.0, -5.0, -3.5, -1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Vokal jelas", [-3.0, -2.5, -1.5, 0.0, 1.5, 3.0, 3.5, 2.5, 1.0, 0.0]),
    ("Nada tinggi", [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 1.5, 3.0, 4.5, 5.0]),
    ("Akustik", [2.0, 2.0, 1.5, 0.5, 1.0, 1.0, 2.0, 2.5, 2.0, 1.5]),
    ("Pop", [-1.0, 0.0, 1.0, 2.0, 2.5, 2.0, 1.0, 0.5, 1.0, 1.5]),
    ("Rock", [4.0, 3.0, 2.0, 0.5, -1.0, -0.5, 1.0, 2.5, 3.5, 3.5]),
    ("Elektronik", [5.0, 4.5, 2.0, 0.0, -1.5, 0.5, 0.0, 1.5, 3.5, 4.0]),
    ("Volume kecil", [5.0, 4.0, 2.5, 0.5, 0.0, 0.0, 0.5, 1.5, 3.0, 4.0]),
];

/// Lebar pita satu oktaf.
const Q: f32 = std::f32::consts::SQRT_2;
/// Penguatan berubah paling banyak sekian dB per langkah. Dari nol ke
/// penguatan terbesar butuh sekitar 35 milidetik.
const STEP_DB: f32 = 0.03;
/// Banyaknya sampel per kanal di antara dua langkah.
const STEP_FRAMES: u32 = 4;
/// Pita yang frekuensinya terlalu dekat dengan batas laju sampel dilewati.
const HIGHEST: f32 = 0.45;

/// Penguatan yang sah: angka biasa di antara -12 dan 12 dB.
pub fn clamped(gains: Gains) -> Gains {
    gains.map(|gain| if gain.is_finite() { gain.clamp(-MAX_GAIN, MAX_GAIN) } else { 0.0 })
}

/// Penguatan terbesar yang terjadi di seluruh rentang suara, sebagai pengali
/// amplitudo. Paling kecil 1. Dipakai untuk menjaga suara tidak pecah.
pub fn peak(gains: &Gains) -> f32 {
    const RATE: f32 = 48_000.0;
    let filters: Vec<Filter> = BANDS.iter().zip(gains).map(|(hz, gain)| Filter::new(*hz, *gain, RATE)).collect();
    // Delapan titik per oktaf, dari 20 Hz sampai 20 kHz.
    (0..80)
        .map(|index| 20.0 * 2f32.powf(index as f32 / 8.0))
        .map(|hz| filters.iter().map(|filter| filter.response(hz, RATE)).product::<f32>())
        .fold(1.0, f32::max)
}

/// Penguatan yang diatur dari utas lain. Salinannya menunjuk ke setelan yang
/// sama.
#[derive(Clone, Default)]
pub struct Control(Arc<Setting>);

#[derive(Default)]
struct Setting {
    /// Naik tiap kali penguatannya diganti, supaya utas suara hanya mengunci
    /// saat memang ada yang baru.
    version: AtomicU32,
    gains: Mutex<Gains>,
}

impl Control {
    pub fn set(&self, gains: Gains) {
        *self.lock() = clamped(gains);
        self.0.version.fetch_add(1, Ordering::Release);
    }

    pub fn gains(&self) -> Gains {
        *self.lock()
    }

    fn lock(&self) -> MutexGuard<'_, Gains> {
        self.0.gains.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Satu pita: saringan variabel keadaan (state variable filter) berbentuk
/// lonceng. Ingatannya tidak bergantung pada penguatan, jadi penguatannya
/// boleh berubah selagi suara lewat tanpa menimbulkan bunyi klik.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Filter {
    /// Frekuensi tengah setelah pemetaan bilinear.
    g: f32,
    /// Akar pangkat dua dari penguatan pita.
    amplitude: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    /// Bagian suara di sekitar frekuensi tengah yang ditambahkan ke aslinya.
    mix: f32,
}

impl Filter {
    /// Pita di sekitar `hz` untuk audio berlaju `rate`, dengan penguatan
    /// `gain` dB.
    fn new(hz: f32, gain: f32, rate: f32) -> Filter {
        let g = if hz > rate * HIGHEST { 0.0 } else { (PI * hz / rate).tan() };
        let mut filter = Filter { g, amplitude: 1.0, a1: 0.0, a2: 0.0, a3: 0.0, mix: 0.0 };
        filter.set_gain(gain);
        filter
    }

    fn set_gain(&mut self, gain: f32) {
        // Pita yang dilewati tidak boleh mengubah suara.
        let gain = if self.g == 0.0 { 0.0 } else { gain };
        self.amplitude = 10f32.powf(gain / 40.0);
        let k = 1.0 / (Q * self.amplitude);
        self.a1 = 1.0 / (1.0 + self.g * (self.g + k));
        self.a2 = self.g * self.a1;
        self.a3 = self.g * self.a2;
        self.mix = k * (self.amplitude * self.amplitude - 1.0);
    }

    fn process(&self, memory: &mut [f32; 2], input: f32) -> f32 {
        let rest = input - memory[1];
        let band = self.a1 * memory[0] + self.a2 * rest;
        let low = memory[1] + self.a2 * memory[0] + self.a3 * rest;
        memory[0] = 2.0 * band - memory[0];
        memory[1] = 2.0 * low - memory[1];
        input + self.mix * band
    }

    /// Pengali amplitudo saringan ini pada frekuensi `hz`.
    fn response(&self, hz: f32, rate: f32) -> f32 {
        let w = (PI * hz / rate).tan() / self.g;
        let edge = 1.0 - w * w;
        edge.hypot(w * self.amplitude / Q) / edge.hypot(w / (self.amplitude * Q))
    }
}

/// Equalizer untuk satu aliran audio.
pub struct Equalizer {
    control: Control,
    seen: u32,
    channels: usize,
    /// Penguatan yang dituju, dan yang sedang berlaku.
    wanted: Gains,
    current: Gains,
    filters: [Filter; BAND_COUNT],
    /// Ingatan tiap saringan untuk tiap kanal: `memory[kanal][pita]`.
    memory: Vec<[[f32; 2]; BAND_COUNT]>,
    /// Kanal sampel berikutnya.
    channel: usize,
    frame: u32,
    active: bool,
}

impl Equalizer {
    /// Equalizer untuk audio berlaju `rate` dengan `channels` kanal yang
    /// berselang-seling. Penguatan awalnya langsung berlaku.
    pub fn new(control: Control, rate: u32, channels: u16) -> Equalizer {
        let seen = control.0.version.load(Ordering::Acquire);
        let gains = control.gains();
        Equalizer {
            control,
            seen,
            channels: usize::from(channels.max(1)),
            wanted: gains,
            current: gains,
            filters: std::array::from_fn(|band| Filter::new(BANDS[band], gains[band], rate as f32)),
            memory: vec![[[0.0; 2]; BAND_COUNT]; usize::from(channels.max(1))],
            channel: 0,
            frame: 0,
            active: gains != FLAT,
        }
    }

    /// Mengolah satu sampel. Sampel diberikan berurutan, kanal demi kanal.
    pub fn process(&mut self, sample: f32) -> f32 {
        let channel = self.channel;
        self.channel += 1;
        if self.channel == self.channels {
            self.channel = 0;
            self.frame += 1;
            if self.frame == STEP_FRAMES {
                self.frame = 0;
                self.step();
            }
        }
        if !self.active {
            return sample;
        }
        let bands = self.filters.iter().zip(&mut self.memory[channel]);
        bands.fold(sample, |value, (filter, memory)| filter.process(memory, value))
    }

    /// Melupakan suara sebelumnya, setelah melompat ke bagian lain lagu.
    pub fn reset(&mut self) {
        self.memory.fill([[0.0; 2]; BAND_COUNT]);
    }

    /// Mendekatkan penguatan ke yang dituju, satu langkah kecil.
    fn step(&mut self) {
        let version = self.control.0.version.load(Ordering::Acquire);
        if version != self.seen {
            self.seen = version;
            self.wanted = self.control.gains();
        }
        if self.current == self.wanted {
            // Saringan baru dilewati setelah semua pitanya benar-benar nol.
            if self.active && self.current == FLAT {
                self.active = false;
                self.reset();
            }
            return;
        }
        self.active = true;
        for (band, filter) in self.filters.iter_mut().enumerate() {
            let missing = self.wanted[band] - self.current[band];
            if missing != 0.0 {
                self.current[band] += missing.clamp(-STEP_DB, STEP_DB);
                filter.set_gain(self.current[band]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    const RATE: u32 = 48_000;

    fn tone(hz: f32, seconds: f32) -> impl Iterator<Item = f32> {
        (0..(RATE as f32 * seconds) as u32).map(move |index| 0.25 * (TAU * hz * index as f32 / RATE as f32).sin())
    }

    /// Kekuatan nada `hz` setelah lewat equalizer, dibanding aslinya, dalam dB.
    fn measured(gains: Gains, hz: f32) -> f32 {
        let control = Control::default();
        control.set(gains);
        let mut equalizer = Equalizer::new(control, RATE, 1);
        let power = |samples: &[f32]| samples.iter().map(|sample| sample * sample).sum::<f32>();
        let input: Vec<f32> = tone(hz, 1.0).collect();
        let output: Vec<f32> = input.iter().map(|sample| equalizer.process(*sample)).collect();
        // Seperempat detik pertama dilewati, saringannya masih menyesuaikan.
        let skip = RATE as usize / 4;
        10.0 * (power(&output[skip..]) / power(&input[skip..])).log10()
    }

    fn only(band: usize, gain: f32) -> Gains {
        let mut gains = FLAT;
        gains[band] = gain;
        gains
    }

    #[test]
    fn flat_changes_nothing() {
        let mut equalizer = Equalizer::new(Control::default(), RATE, 2);
        for sample in tone(440.0, 0.05) {
            assert_eq!(equalizer.process(sample), sample);
        }
        assert_eq!(peak(&FLAT), 1.0);
    }

    #[test]
    fn a_band_lifts_its_own_frequency() {
        for (band, hz) in BANDS.iter().enumerate().skip(1).take(8) {
            let lifted = measured(only(band, 6.0), *hz);
            assert!((lifted - 6.0).abs() < 0.2, "{hz} Hz naik {lifted} dB");
        }
        let far = measured(only(1, 12.0), 4000.0);
        assert!(far.abs() < 0.2, "4 kHz ikut berubah {far} dB");
        let lowered = measured(only(5, -9.0), 1000.0);
        assert!((lowered + 9.0).abs() < 0.2, "1 kHz turun {lowered} dB");
    }

    #[test]
    fn peak_follows_the_loudest_band() {
        let decibels = |gains: &Gains| 20.0 * peak(gains).log10();
        assert!((decibels(&only(5, 6.0)) - 6.0).abs() < 0.3);
        assert_eq!(peak(&only(5, -6.0)), 1.0);
        // Pita yang berdekatan saling menambah.
        let stacked = decibels(&[6.0; BAND_COUNT]);
        assert!(stacked > 7.0, "semua pita +6 dB: {stacked} dB");
    }

    #[test]
    fn changes_while_playing_do_not_click() {
        let control = Control::default();
        let mut equalizer = Equalizer::new(control.clone(), RATE, 1);
        let mut last = 0.0f32;
        let mut widest = 0.0f32;
        for (index, sample) in tone(100.0, 1.0).enumerate() {
            if index == RATE as usize / 2 {
                control.set([12.0; BAND_COUNT]);
            }
            let out = equalizer.process(sample);
            widest = widest.max((out - last).abs());
            last = out;
        }
        // Nada 100 Hz yang diperbesar sekitar 6 kali berubah paling banyak
        // sekitar 0,02 per sampel. Bunyi klik terlihat sebagai lompatan besar.
        assert!(widest > 0.015 && widest < 0.04, "lompatan terbesar {widest}");
        assert!(last.is_finite());
    }

    #[test]
    fn turning_it_off_returns_to_the_original() {
        let control = Control::default();
        control.set(only(3, 9.0));
        let mut equalizer = Equalizer::new(control.clone(), RATE, 2);
        for sample in tone(250.0, 0.2) {
            equalizer.process(sample);
        }
        control.set(FLAT);
        for sample in tone(250.0, 0.2) {
            equalizer.process(sample);
        }
        assert_eq!(equalizer.process(0.123), 0.123);
    }

    #[test]
    fn channels_do_not_leak_into_each_other() {
        let control = Control::default();
        control.set(only(5, 12.0));
        let mut equalizer = Equalizer::new(control, RATE, 2);
        for sample in tone(1000.0, 0.1) {
            equalizer.process(sample);
            assert_eq!(equalizer.process(0.0), 0.0, "kanal kanan harus tetap senyap");
        }
    }

    #[test]
    fn odd_gains_are_made_safe() {
        let control = Control::default();
        control.set([f32::NAN, 99.0, -99.0, f32::INFINITY, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(control.gains(), [0.0, 12.0, -12.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        // Laju sampel rendah: pita atas dilewati, hasilnya tetap wajar.
        control.set([12.0; BAND_COUNT]);
        let mut equalizer = Equalizer::new(control, 8_000, 1);
        assert!(tone(500.0, 0.2).all(|sample| equalizer.process(sample).abs() < 10.0));
    }

    #[test]
    fn presets_are_within_range() {
        assert_eq!(PRESETS[0].1, FLAT);
        for (name, gains) in PRESETS {
            assert_eq!(clamped(gains), gains, "{name}");
        }
    }
}
