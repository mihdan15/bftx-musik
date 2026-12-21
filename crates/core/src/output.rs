//! Keluaran suara lewat rodio.

use std::time::Duration;

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::decode::AudioSource;
use crate::error::{Error, Result};

/// Perangkat suara bawaan sistem beserta satu antrean putar.
pub struct Output {
    // `player` ditaruh di atas supaya dilepas lebih dulu daripada perangkatnya.
    player: Player,
    _device: MixerDeviceSink,
}

impl Output {
    /// Membuka perangkat suara bawaan sistem.
    pub fn open() -> Result<Output> {
        let mut device =
            DeviceSinkBuilder::open_default_sink().map_err(|err| Error::Output(err.to_string()))?;
        // Tanpa ini rodio menulis pesan ke stderr setiap perangkat dilepas.
        device.log_on_drop(false);
        let player = Player::connect_new(device.mixer());
        Ok(Output { player, _device: device })
    }

    /// Menambah lagu ke antrean. Lagu langsung diputar kalau antrean kosong
    /// dan pemutar tidak sedang dijeda.
    pub fn play(&self, source: AudioSource) {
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

    /// Melompat ke `position` pada lagu yang sedang berjalan.
    pub fn seek(&self, position: Duration) -> Result<()> {
        self.player.try_seek(position).map_err(|err| Error::Decode(format!("lompat gagal: {err}")))
    }

    /// Benar kalau tidak ada lagi yang diputar.
    pub fn is_finished(&self) -> bool {
        self.player.empty()
    }

    /// Menghentikan pemutaran dan mengosongkan antrean.
    pub fn stop(&self) {
        self.player.stop();
    }
}
