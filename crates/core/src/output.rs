//! Keluaran suara lewat rodio.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};

use crate::decode::{AudioSource, FailureSlot};
use crate::equalizer::{Control, Equalizer, Gains};
use crate::error::{Error, Result};

/// Batas lompatan kalau panjang lagu tidak diketahui. rodio panik pada posisi
/// yang terlalu besar untuk dihitungnya.
const FARTHEST_SEEK: Duration = Duration::from_secs(100 * 3600);

/// Yang perlu diingat tentang lagu yang sedang berjalan.
#[derive(Default)]
struct Track {
    total: Option<Duration>,
    failure: FailureSlot,
}

/// Perangkat suara bawaan sistem. Memutar satu lagu pada satu waktu.
pub struct Output {
    // `player` ditaruh di atas supaya dilepas lebih dulu daripada perangkatnya.
    player: Arc<Player>,
    track: Track,
    volume: f32,
    equalizer: Control,
    device: MixerDeviceSink,
}

/// Lagu yang lewat equalizer dulu sebelum sampai ke perangkat suara.
struct Equalized {
    source: AudioSource,
    equalizer: Equalizer,
}

impl Equalized {
    fn new(source: AudioSource, control: Control) -> Equalized {
        let equalizer = Equalizer::new(control, source.sample_rate().get(), source.channels().get());
        Equalized { source, equalizer }
    }
}

impl Iterator for Equalized {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        self.source.next().map(|sample| self.equalizer.process(sample))
    }
}

impl Source for Equalized {
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.source.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.source.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }

    /// Setelah lompatan, sampel pertama tetap milik kanal yang sedang giliran
    /// (lihat `AudioSource::try_seek`), jadi urutan kanal equalizer juga tetap.
    fn try_seek(&mut self, position: Duration) -> std::result::Result<(), SeekError> {
        self.source.try_seek(position)?;
        self.equalizer.reset();
        Ok(())
    }
}

impl Output {
    /// Membuka perangkat suara bawaan sistem.
    pub fn open() -> Result<Output> {
        let mut device = DeviceSinkBuilder::open_default_sink().map_err(|err| Error::Output(err.to_string()))?;
        // Tanpa ini rodio menulis pesan ke stderr setiap perangkat dilepas.
        device.log_on_drop(false);
        // Pemutar awal tidak disambung ke perangkat. Ia hanya mengisi tempat
        // sampai lagu pertama diputar.
        let (idle, _) = Player::new();
        Ok(Output {
            player: Arc::new(idle),
            track: Track::default(),
            volume: 1.0,
            equalizer: Control::default(),
            device,
        })
    }

    /// Memutar `source` dari awal. Lagu yang sedang berjalan dihentikan, dan
    /// jeda dilepas.
    ///
    /// Tiap lagu mendapat pemutar rodio sendiri. Sumber audio kita melaporkan
    /// satu rentang sepanjang lagu, dan rodio hanya membaca ulang jumlah kanal
    /// dan laju sampel di batas rentang. Lagu kedua di pemutar yang sama akan
    /// diputar dengan bentuk lagu pertama.
    pub fn play(&mut self, source: AudioSource) {
        self.player.stop();

        let (player, queue) = Player::new();
        player.set_volume(self.volume);
        self.track = Track { total: source.duration(), failure: source.failure_slot() };
        // Lagu dimasukkan sebelum pemutarnya disambung ke perangkat. Dengan
        // urutan ini rodio membaca bentuk lagunya sejak sampel pertama.
        player.append(Equalized::new(source, self.equalizer.clone()));
        self.device.mixer().add(queue);
        self.player = Arc::new(player);
    }

    /// Mengatur volume, dari 0.0 (senyap) sampai 1.0 (penuh). Berlaku juga
    /// untuk lagu-lagu berikutnya.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.player.set_volume(self.volume);
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Mengatur penguatan tiap pita equalizer. Berlaku untuk lagu yang sedang
    /// berjalan dan lagu-lagu berikutnya.
    pub fn set_equalizer(&self, gains: Gains) {
        self.equalizer.set(gains);
    }

    pub fn pause(&self) {
        self.player.pause();
    }

    pub fn resume(&self) {
        self.player.play();
    }

    pub fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    /// Posisi putar lagu yang sedang berjalan.
    pub fn position(&self) -> Duration {
        self.player.get_pos()
    }

    /// Panjang lagu yang sedang berjalan menurut kepala berkasnya.
    pub fn duration(&self) -> Option<Duration> {
        self.track.total
    }

    /// Melompat ke `position` pada lagu yang sedang berjalan dan menunggu
    /// sampai selesai. Posisi di luar lagu dibatasi ke akhir lagu. Lompatan ke
    /// bagian yang belum terunduh menunggu unduhannya.
    pub fn seek(&self, position: Duration) -> Result<()> {
        let mut pending = self.begin_seek(position)?;
        loop {
            if let Some(result) = pending.poll(Duration::from_millis(20)) {
                return result;
            }
        }
    }

    /// Memulai lompatan tanpa menunggunya. Hasilnya diambil lewat
    /// [`PendingSeek::poll`].
    pub fn begin_seek(&self, position: Duration) -> Result<PendingSeek> {
        if self.player.empty() {
            return Err(Error::Output("tidak ada lagu yang sedang diputar".to_owned()));
        }
        let position = position.min(self.track.total.unwrap_or(FARTHEST_SEEK));

        // rodio menjalankan lompatan di utas suara dan menunggu jawabannya
        // tanpa batas waktu. Karena itu yang menunggu utas pembantu.
        let player = Arc::clone(&self.player);
        let (sender, answer) = mpsc::channel();
        thread::Builder::new().name("bftx-musik-lompat".to_owned()).spawn(move || {
            let _ = sender.send(player.try_seek(position));
        })?;
        Ok(PendingSeek { player: Arc::clone(&self.player), position, answer })
    }

    /// Galat yang menghentikan lagu sebelum selesai, kalau ada: data tidak
    /// datang, atau audionya tidak bisa didekode.
    pub fn failure(&self) -> Option<String> {
        self.track.failure.get()
    }

    /// Benar kalau tidak ada lagi yang diputar.
    pub fn is_finished(&self) -> bool {
        self.player.empty()
    }

    /// Menghentikan lagu yang sedang berjalan.
    pub fn stop(&self) {
        self.player.stop();
    }
}

/// Lompatan yang sedang dijalankan utas suara.
pub struct PendingSeek {
    player: Arc<Player>,
    position: Duration,
    answer: Receiver<std::result::Result<(), SeekError>>,
}

impl PendingSeek {
    /// Posisi yang dituju.
    pub fn position(&self) -> Duration {
        self.position
    }

    /// Menunggu hasil lompatan paling lama `wait`. `None` berarti belum
    /// selesai. Setelah hasilnya keluar, jangan dipanggil lagi.
    pub fn poll(&mut self, wait: Duration) -> Option<Result<()>> {
        match self.answer.recv_timeout(wait) {
            Ok(Ok(())) => Some(Ok(())),
            Ok(Err(err)) => Some(Err(Error::Decode(format!("lompat gagal: {err}")))),
            // Lagu berakhir sebelum utas suara mengambil perintahnya, jadi
            // jawaban tidak akan pernah datang. Perintah kedua menggantikan
            // yang pertama. Itu menutup saluran jawabannya, sehingga utas
            // pembantu terbebas.
            Err(RecvTimeoutError::Timeout) if self.player.empty() => {
                let _ = self.player.try_seek(self.position);
                Some(Err(Error::Output("lagu berakhir sebelum lompatan dijalankan".to_owned())))
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Err(Error::Output("lompatan terputus".to_owned()))),
        }
    }
}
