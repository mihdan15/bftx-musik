//! Dekode audio dengan symphonia, dalam bentuk yang bisa langsung diputar
//! rodio.
//!
//! Dekoder bawaan rodio 0.23 tidak dipakai. Ia masih memakai symphonia 0.5,
//! yang memindai semua kotak tingkat atas berkas MP4 sebelum mulai memutar.
//! Untuk berkas yang diambil dari jaringan, itu berarti seluruh lagu harus
//! terunduh dulu. symphonia 0.6 mulai memutar begitu kepala berkas terbaca.

use std::num::NonZero;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};
use serde::Serialize;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

use crate::error::{Error, Result};
use crate::guard;

const STEREO: ChannelCount = NonZero::new(2).unwrap();
const RATE_44K: SampleRate = NonZero::new(44_100).unwrap();
/// Paket rusak berturut-turut sebanyak ini (sekitar 4,6 detik audio) berarti
/// alirannya memang tidak bisa didekode, bukan sekadar cacat sesaat.
const MAX_BAD_PACKETS: u32 = 200;
/// Galat untuk dekoder yang panik. Yang gagal hanya lagu itu: utas suara yang
/// memanggilnya tetap jalan untuk lagu berikutnya.
const BROKEN: &str = "dekodernya berhenti mendadak";

/// Tempat galat dekode dicatat. Salinannya bisa dipegang utas lain, supaya
/// galat tetap terbaca setelah sumber audio diserahkan ke pemutar.
#[derive(Clone, Default)]
pub struct FailureSlot(Arc<Mutex<Option<String>>>);

impl FailureSlot {
    /// Galat yang menghentikan dekode sebelum akhir lagu, kalau ada.
    pub fn get(&self) -> Option<String> {
        self.lock().clone()
    }

    fn set(&self, message: String) {
        *self.lock() = Some(message);
    }

    fn take(&self) -> Option<String> {
        self.lock().take()
    }

    fn lock(&self) -> MutexGuard<'_, Option<String>> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Satu lagu yang sedang didekode. Menghasilkan sampel `f32` berselang-seling
/// antar kanal.
pub struct AudioSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    total: Option<Duration>,
    channels: ChannelCount,
    sample_rate: SampleRate,
    /// Sampel hasil dekode paket terakhir.
    samples: Vec<f32>,
    /// Indeks sampel berikutnya di `samples`.
    cursor: usize,
    ended: bool,
    /// Galat yang menghentikan dekode sebelum akhir lagu.
    failure: FailureSlot,
}

impl AudioSource {
    /// Membuka sumber audio berwadah MP4 dan mendekode paket pertamanya.
    pub fn open(source: Box<dyn MediaSource>) -> Result<AudioSource> {
        AudioSource::open_as(source, "m4a")
    }

    /// Membuka sumber audio yang wadahnya ditebak dari ekstensi `extension`,
    /// misalnya `aac` untuk aliran ADTS dari HLS.
    pub fn open_as(source: Box<dyn MediaSource>, extension: &str) -> Result<AudioSource> {
        let stream = MediaSourceStream::new(source, Default::default());
        let mut hint = Hint::new();
        hint.with_extension(extension);
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
            .map_err(decode_error)?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| Error::Decode("berkas tidak punya trek audio".to_owned()))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|params| params.audio())
            .ok_or_else(|| Error::Decode("kodek trek audio tidak dikenal".to_owned()))?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(decode_error)?;

        let track_id = track.id;
        let time_base = track.time_base;
        let total = match (track.time_base, track.duration) {
            (Some(base), Some(ticks)) => {
                base.calc_duration(ticks).map(|time| Duration::from_secs_f64(time.as_secs_f64().max(0.0)))
            }
            _ => None,
        };
        let sample_rate = params.sample_rate.and_then(NonZero::new).unwrap_or(RATE_44K);
        let channels = params
            .channels
            .as_ref()
            .and_then(|channels| u16::try_from(channels.count()).ok())
            .and_then(NonZero::new)
            .unwrap_or(STEREO);

        let mut source = AudioSource {
            format,
            decoder,
            track_id,
            time_base,
            total,
            channels,
            sample_rate,
            samples: Vec::new(),
            cursor: 0,
            ended: false,
            failure: FailureSlot::default(),
        };

        // Paket pertama didekode sekarang supaya jumlah kanal dan laju sampel
        // yang dilaporkan berasal dari audio yang sebenarnya.
        if !source.refill() {
            let reason = source.failure.take().unwrap_or_else(|| "tidak ada audio di dalamnya".to_owned());
            return Err(Error::Decode(reason));
        }
        Ok(source)
    }

    /// Panjang lagu menurut kepala berkas.
    pub fn duration(&self) -> Option<Duration> {
        self.total
    }

    /// Memakai `total` sebagai panjang lagu kalau wadahnya tidak menyebut
    /// panjang, seperti aliran ADTS.
    pub fn with_duration(mut self, total: Duration) -> AudioSource {
        if self.total.is_none() && !total.is_zero() {
            self.total = Some(total);
        }
        self
    }

    /// Galat yang menghentikan dekode sebelum akhir lagu, kalau ada.
    pub fn failure(&self) -> Option<String> {
        self.failure.get()
    }

    /// Pegangan ke catatan galat. Ambil sebelum sumber diserahkan ke pemutar.
    pub fn failure_slot(&self) -> FailureSlot {
        self.failure.clone()
    }

    /// Mendekode sampai habis dan menghitung hasilnya. Tidak ada suara yang
    /// keluar; ini untuk memeriksa jalur audio tanpa perangkat suara.
    pub fn measure(mut self) -> DecodeReport {
        let channels = self.channels.get();
        let sample_rate = self.sample_rate.get();
        let stated_seconds = self.total.map(|total| total.as_secs_f64());

        let mut count: u64 = 0;
        let mut peak: f32 = 0.0;
        let mut squares: f64 = 0.0;
        for sample in &mut self {
            count += 1;
            peak = peak.max(sample.abs());
            squares += f64::from(sample) * f64::from(sample);
        }

        let frames = count / u64::from(channels);
        DecodeReport {
            channels,
            sample_rate,
            frames,
            seconds: frames as f64 / f64::from(sample_rate),
            stated_seconds,
            peak,
            rms: if count == 0 { 0.0 } else { (squares / count as f64).sqrt() as f32 },
            failure: self.failure.get(),
        }
    }

    /// Melompat tepat ke `position`, yang belum melewati akhir lagu.
    fn seek_to(&mut self, position: Duration) -> std::result::Result<(), SeekError> {
        let time =
            Time::try_from_secs_f64(position.as_secs_f64()).ok_or_else(|| seek_error("posisi di luar jangkauan"))?;

        // Lompatan bisa diminta di tengah satu bingkai. Kanal yang sedang
        // giliran dicatat supaya urutan kanal tidak tertukar sesudahnya.
        let channels = usize::from(self.channels.get());
        let pending_channel = self.cursor % channels;

        let landed = self
            .format
            .seek(SeekMode::Accurate, SeekTo::Time { time, track_id: Some(self.track_id) })
            .map_err(|err| seek_error(&err.to_string()))?;
        self.decoder.reset();
        self.samples.clear();
        self.cursor = 0;
        self.ended = false;
        self.failure.take();

        // Demuxer mendarat di awal paket sebelum posisi yang diminta. Sampel
        // di antaranya dibuang supaya pemutaran mulai tepat di posisi itu.
        let behind = landed.required_ts.get().saturating_sub(landed.actual_ts.get()).max(0);
        let skip_seconds = self
            .time_base
            .and_then(|base| base.calc_time(Timestamp::new(behind)))
            .map(|time| time.as_secs_f64())
            .unwrap_or(0.0);
        let skip_frames = (skip_seconds * f64::from(self.sample_rate.get())).round() as usize;
        for _ in 0..skip_frames * channels + pending_channel {
            if self.next().is_none() {
                break;
            }
        }
        Ok(())
    }

    /// Mendekode paket berikutnya ke `samples`. `false` berarti lagu habis
    /// atau dekode gagal; kalau gagal, `failure` terisi.
    fn refill(&mut self) -> bool {
        self.samples.clear();
        self.cursor = 0;
        let mut bad_packets = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return false,
                Err(err) => {
                    self.failure.set(err.to_string());
                    return false;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    if decoded.frames() == 0 {
                        continue;
                    }
                    let spec = decoded.spec();
                    if let Some(rate) = NonZero::new(spec.rate()) {
                        self.sample_rate = rate;
                    }
                    let count = u16::try_from(spec.channels().count()).ok().and_then(NonZero::new);
                    if let Some(count) = count {
                        self.channels = count;
                    }
                    decoded.copy_to_vec_interleaved(&mut self.samples);
                    return true;
                }
                // Paket rusak dilewati; lagu lanjut dari paket berikutnya.
                Err(SymphoniaError::DecodeError(_)) | Err(SymphoniaError::IoError(_)) => {
                    bad_packets += 1;
                    if bad_packets >= MAX_BAD_PACKETS {
                        self.failure.set("terlalu banyak paket audio rusak berturut-turut".to_owned());
                        return false;
                    }
                }
                Err(err) => {
                    self.failure.set(err.to_string());
                    return false;
                }
            }
        }
    }
}

impl Iterator for AudioSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.cursor >= self.samples.len() {
            let refilled = !self.ended
                && guard::catch(|| self.refill()).unwrap_or_else(|| {
                    self.failure.set(BROKEN.to_owned());
                    false
                });
            if !refilled {
                self.ended = true;
                return None;
            }
        }
        let sample = self.samples[self.cursor];
        self.cursor += 1;
        Some(sample)
    }
}

impl Source for AudioSource {
    /// Jumlah kanal dan laju sampel tidak berubah di tengah lagu, jadi satu
    /// rentang berlaku sampai lagu habis.
    fn current_span_len(&self) -> Option<usize> {
        if self.ended { Some(0) } else { None }
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total
    }

    fn try_seek(&mut self, position: Duration) -> std::result::Result<(), SeekError> {
        // Lompat ke akhir lagu atau lebih jauh berarti lagunya selesai. Demuxer
        // tidak ditanya: lompatan yang gagal di sana membuatnya tidak bisa
        // dipakai lagi.
        if self.total.is_some_and(|total| position >= total) {
            self.samples.clear();
            self.cursor = 0;
            self.ended = true;
            return Ok(());
        }
        guard::catch(|| self.seek_to(position)).unwrap_or_else(|| Err(seek_error(BROKEN)))
    }
}

/// Hasil mendekode seluruh lagu tanpa memutarnya.
#[derive(Debug, Clone, Serialize)]
pub struct DecodeReport {
    pub channels: u16,
    pub sample_rate: u32,
    /// Jumlah bingkai. Satu bingkai berisi satu sampel untuk tiap kanal.
    pub frames: u64,
    /// Panjang audio yang benar-benar terdekode.
    pub seconds: f64,
    /// Panjang menurut kepala berkas.
    pub stated_seconds: Option<f64>,
    /// Sampel paling keras, 1.0 berarti penuh.
    pub peak: f32,
    /// Kekerasan rata-rata (akar rata-rata kuadrat).
    pub rms: f32,
    /// Galat yang menghentikan dekode sebelum akhir lagu.
    pub failure: Option<String>,
}

impl DecodeReport {
    /// Benar kalau dekode selesai tanpa galat, ada suaranya, dan panjangnya
    /// cocok dengan kepala berkas (selisih di bawah satu detik).
    pub fn passed(&self) -> bool {
        let length_ok = self.stated_seconds.is_none_or(|stated| (stated - self.seconds).abs() < 1.0);
        self.failure.is_none() && self.frames > 0 && self.peak > 0.001 && length_ok
    }
}

fn decode_error(err: SymphoniaError) -> Error {
    Error::Decode(err.to_string())
}

fn seek_error(message: &str) -> SeekError {
    SeekError::Other(Arc::new(std::io::Error::other(message.to_owned())))
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read, Seek, SeekFrom};
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;

    /// Berkas audio yang pembacanya panik begitu `broken` menyala.
    struct Breaks {
        data: Cursor<Vec<u8>>,
        broken: Arc<AtomicBool>,
    }

    impl Breaks {
        /// Lagu AAC senyap, stereo 44,1 kHz, sekitar 9 menit.
        fn silence() -> (AudioSource, Arc<AtomicBool>) {
            let frame =
                [0xFF, 0xF1, 0x50, 0x80, 0x02, 0x1F, 0xFC, 0x21, 0x00, 0x49, 0x90, 0x02, 0x19, 0x00, 0x23, 0x80];
            let broken = Arc::new(AtomicBool::new(false));
            let file = Breaks { data: Cursor::new(frame.repeat(24_000)), broken: Arc::clone(&broken) };
            (AudioSource::open_as(Box::new(file), "aac").unwrap(), broken)
        }

        fn check(&self) {
            assert!(!self.broken.load(Ordering::Relaxed), "pembacanya dibuat panik");
        }
    }

    impl Read for Breaks {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.check();
            self.data.read(buffer)
        }
    }

    impl Seek for Breaks {
        fn seek(&mut self, target: SeekFrom) -> std::io::Result<u64> {
            self.check();
            self.data.seek(target)
        }
    }

    impl MediaSource for Breaks {
        fn is_seekable(&self) -> bool {
            true
        }

        fn byte_len(&self) -> Option<u64> {
            Some(self.data.get_ref().len() as u64)
        }
    }

    #[test]
    fn a_panicking_decoder_only_ends_its_song() {
        let (mut source, broken) = Breaks::silence();
        assert_eq!(source.by_ref().take(4096).count(), 4096, "lagunya bisa didekode");
        broken.store(true, Ordering::Relaxed);
        let rest = source.by_ref().count();
        assert!(rest < 24_000 * 2048 - 4096, "berhenti sebelum akhir lagu");
        assert_eq!(source.failure().as_deref(), Some(BROKEN));
        assert_eq!(source.next(), None);

        let (mut source, broken) = Breaks::silence();
        broken.store(true, Ordering::Relaxed);
        assert!(source.try_seek(Duration::from_secs(300)).is_err());
    }

    fn report() -> DecodeReport {
        DecodeReport {
            channels: 2,
            sample_rate: 44_100,
            frames: 44_100 * 197,
            seconds: 197.0,
            stated_seconds: Some(196.56),
            peak: 0.9,
            rms: 0.2,
            failure: None,
        }
    }

    #[test]
    fn good_report_passes() {
        assert!(report().passed());
        assert!(DecodeReport { stated_seconds: None, ..report() }.passed());
    }

    #[test]
    fn bad_reports_fail() {
        assert!(!DecodeReport { failure: Some("putus".to_owned()), ..report() }.passed());
        assert!(!DecodeReport { frames: 0, ..report() }.passed());
        assert!(!DecodeReport { peak: 0.0, ..report() }.passed(), "senyap total berarti dekode salah");
        assert!(!DecodeReport { seconds: 60.0, ..report() }.passed(), "lagu terpotong");
    }

    #[test]
    fn garbage_is_not_audio() {
        let garbage = std::io::Cursor::new(vec![0x42u8; 4096]);
        assert!(matches!(AudioSource::open(Box::new(garbage)), Err(Error::Decode(_))));
    }
}
