//! Keluaran suara lewat rodio.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::decode::{AudioSource, FailureSlot};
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

/// Perangkat suara bawaan sistem beserta satu antrean putar.
pub struct Output {
    // `player` ditaruh di atas supaya dilepas lebih dulu daripada perangkatnya.
    player: Arc<Player>,
    track: Mutex<Track>,
    _device: MixerDeviceSink,
}

impl Output {
    /// Membuka perangkat suara bawaan sistem.
    pub fn open() -> Result<Output> {
        let mut device =
            DeviceSinkBuilder::open_default_sink().map_err(|err| Error::Output(err.to_string()))?;
        // Tanpa ini rodio menulis pesan ke stderr setiap perangkat dilepas.
        device.log_on_drop(false);
        let player = Arc::new(Player::connect_new(device.mixer()));
        Ok(Output { player, track: Mutex::default(), _device: device })
    }

    /// Menambah lagu ke antrean. Lagu langsung diputar kalau antrean kosong
    /// dan pemutar tidak sedang dijeda.
    pub fn play(&self, source: AudioSource) {
        *self.track() = Track { total: source.duration(), failure: source.failure_slot() };
        self.player.append(source);
    }

    /// Mengatur volume, dari 0.0 (senyap) sampai 1.0 (penuh).
    pub fn set_volume(&self, volume: f32) {
        self.player.set_volume(volume.clamp(0.0, 1.0));
    }

    pub fn volume(&self) -> f32 {
        self.player.volume()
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

    /// Melompat ke `position` pada lagu yang sedang berjalan. Posisi di luar
    /// lagu dibatasi ke akhir lagu.
    ///
    /// Pemanggil menunggu sampai lompatan selesai. Lompatan ke bagian yang
    /// belum terunduh menunggu unduhannya.
    pub fn seek(&self, position: Duration) -> Result<()> {
        if self.player.empty() {
            return Err(Error::Output("tidak ada lagu yang sedang diputar".to_owned()));
        }
        let limit = self.track().total.unwrap_or(FARTHEST_SEEK);
        let position = position.min(limit);

        // rodio menjalankan lompatan di utas suara dan menunggu jawabannya
        // tanpa batas waktu. Kalau lagu berakhir sebelum perintahnya diambil,
        // jawaban itu tidak pernah datang. Karena itu yang menunggu utas
        // pembantu, dan di sini keadaan pemutar ikut diperiksa.
        let player = Arc::clone(&self.player);
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new().name("bftx-musik-lompat".to_owned()).spawn(move || {
            let _ = sender.send(player.try_seek(position));
        })?;

        loop {
            match receiver.recv_timeout(Duration::from_millis(20)) {
                Ok(Ok(())) => return Ok(()),
                Ok(Err(err)) => return Err(Error::Decode(format!("lompat gagal: {err}"))),
                Err(RecvTimeoutError::Timeout) if self.player.empty() => {
                    // Perintah kedua menggantikan yang pertama. Itu menutup
                    // saluran jawabannya, sehingga utas pembantu terbebas.
                    let _ = self.player.try_seek(position);
                    return Err(Error::Output("lagu berakhir sebelum lompatan dijalankan".to_owned()));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Error::Output("lompatan terputus".to_owned()));
                }
            }
        }
    }

    /// Galat yang menghentikan lagu sebelum selesai, kalau ada: data tidak
    /// datang, atau audionya tidak bisa didekode.
    pub fn failure(&self) -> Option<String> {
        self.track().failure.get()
    }

    /// Benar kalau tidak ada lagi yang diputar.
    pub fn is_finished(&self) -> bool {
        self.player.empty()
    }

    /// Menghentikan pemutaran dan mengosongkan antrean.
    pub fn stop(&self) {
        self.player.stop();
    }

    fn track(&self) -> MutexGuard<'_, Track> {
        self.track.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
