//! Kontrol media Windows: tombol putar, jeda, dan lagu berikutnya di papan
//! ketik, dan kontrol media di layar kunci dan di menu suara Windows.
//!
//! Windows mengirim tombol yang ditekan dari utasnya sendiri. Tombolnya
//! diteruskan lewat saluran dan dibaca aplikasi di bingkai berikutnya.
//! Keadaan pemutar dikirim ke Windows hanya kalau berubah.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use bftx_musik_core::player::{Snapshot, Status};

/// Tombol yang ditekan di kontrol media Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Play,
    Pause,
    Next,
    Previous,
    /// Lompat ke posisi ini, dari batang posisi di kontrol media Windows.
    Seek(Duration),
}

/// Yang terakhir dikirim ke Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Shown {
    song: Option<String>,
    cover: Option<String>,
    status: Option<Status>,
    next: bool,
    previous: bool,
    /// Posisi dan panjang lagu, dibulatkan ke detik.
    position: u64,
    length: u64,
}

impl Shown {
    fn of(player: &Snapshot, cover: Option<&str>) -> Shown {
        let active = matches!(player.status, Status::Playing | Status::Paused);
        Shown {
            song: player.song.as_ref().map(|song| song.video_id.clone()),
            cover: cover.map(str::to_owned),
            status: player.song.as_ref().map(|_| player.status),
            next: player.has_next(),
            previous: player.has_previous() || active,
            position: player.position.as_secs(),
            length: player.duration.map_or(0, |length| length.as_secs()),
        }
    }

    /// Posisi perlu dikirim lagi: lagunya berganti, panjangnya baru
    /// diketahui, atau posisinya melompat. Selama lagu berjalan biasa, posisi
    /// dikirim tiap lima detik saja.
    fn timeline_moved(&self, before: &Shown) -> bool {
        let jumped = self.position < before.position || self.position > before.position + 5;
        self.song != before.song || self.length != before.length || jumped
    }
}

pub struct MediaControls {
    commands: Receiver<Command>,
    shown: Shown,
    #[cfg(windows)]
    controls: windows::Media::SystemMediaTransportControls,
}

impl MediaControls {
    /// Tombol yang ditekan sejak bingkai lalu.
    pub fn commands(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }
}

#[cfg(not(windows))]
impl MediaControls {
    pub fn attach(_window: isize, _wake: impl Fn() + Send + Sync + 'static) -> Result<MediaControls, String> {
        Err("kontrol media hanya ada di Windows".to_owned())
    }

    pub fn update(&mut self, _player: &Snapshot, _cover: Option<&str>) {}
}

#[cfg(windows)]
impl MediaControls {
    /// Mendaftarkan jendela `window` (HWND) ke kontrol media Windows. `wake`
    /// dipanggil tiap ada tombol yang ditekan, supaya bingkai berikutnya
    /// segera digambar.
    pub fn attach(window: isize, wake: impl Fn() + Send + Sync + 'static) -> Result<MediaControls, String> {
        attach(window, Arc::new(wake)).map_err(|err| err.message())
    }

    /// Mengirim keadaan pemutar ke Windows: lagu dan sampulnya, jeda atau
    /// berjalan, tombol yang bisa dipakai, dan posisi. Kalau Windows menolak,
    /// kontrolnya hanya tidak diperbarui.
    pub fn update(&mut self, player: &Snapshot, cover: Option<&str>) {
        let now = Shown::of(player, cover);
        if now == self.shown {
            return;
        }
        let _ = show(&self.controls, player, &now, &self.shown);
        self.shown = now;
    }
}

#[cfg(windows)]
fn attach(window: isize, wake: Arc<dyn Fn() + Send + Sync>) -> windows::core::Result<MediaControls> {
    use windows::Foundation::TypedEventHandler;
    use windows::Media::{
        PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls, SystemMediaTransportControlsButton,
        SystemMediaTransportControlsButtonPressedEventArgs,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
    use windows::core::Ref;

    let interop = windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    // Aman: `window` HWND jendela aplikasi yang masih terbuka.
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(window as *mut _))? };
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(false)?;
    controls.SetIsPreviousEnabled(false)?;

    let (sender, commands) = mpsc::channel();
    let pressed: TypedEventHandler<SystemMediaTransportControls, SystemMediaTransportControlsButtonPressedEventArgs> = {
        let (sender, wake) = (sender.clone(), Arc::clone(&wake));
        TypedEventHandler::new(move |_, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let button = args.ok()?.Button()?;
            let command = match button {
                SystemMediaTransportControlsButton::Play => Some(Command::Play),
                SystemMediaTransportControlsButton::Pause => Some(Command::Pause),
                SystemMediaTransportControlsButton::Next => Some(Command::Next),
                SystemMediaTransportControlsButton::Previous => Some(Command::Previous),
                _ => None,
            };
            if let Some(command) = command {
                let _ = sender.send(command);
                wake();
            }
            Ok(())
        })
    };
    controls.ButtonPressed(&pressed)?;
    let seek: TypedEventHandler<SystemMediaTransportControls, PlaybackPositionChangeRequestedEventArgs> =
        TypedEventHandler::new(move |_, args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
            // Satuan waktu Windows seratus nanodetik.
            let ticks = args.ok()?.RequestedPlaybackPosition()?.Duration.max(0) as u64;
            let _ = sender.send(Command::Seek(Duration::from_nanos(ticks.saturating_mul(100))));
            wake();
            Ok(())
        });
    controls.PlaybackPositionChangeRequested(&seek)?;
    Ok(MediaControls { commands, shown: Shown::default(), controls })
}

#[cfg(windows)]
fn show(
    controls: &windows::Media::SystemMediaTransportControls,
    player: &Snapshot,
    now: &Shown,
    before: &Shown,
) -> windows::core::Result<()> {
    use windows::Foundation::{TimeSpan, Uri};
    use windows::Media::{MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControlsTimelineProperties};
    use windows::Storage::Streams::RandomAccessStreamReference;
    use windows::core::HSTRING;

    if now.song != before.song || now.cover != before.cover {
        let updater = controls.DisplayUpdater()?;
        updater.ClearAll()?;
        if let Some(song) = &player.song {
            updater.SetType(MediaPlaybackType::Music)?;
            let music = updater.MusicProperties()?;
            music.SetTitle(&HSTRING::from(song.title.as_str()))?;
            music.SetArtist(&HSTRING::from(song.artist_line()))?;
            if let Some(album) = &song.album {
                music.SetAlbumTitle(&HSTRING::from(album.name.as_str()))?;
            }
            // Windows mengambil sampulnya sendiri dari alamat ini.
            if let Some(url) = now.cover.as_deref().filter(|url| url.starts_with("https://")) {
                let uri = Uri::CreateUri(&HSTRING::from(bftx_musik_core::images::sized(url, 544)))?;
                updater.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&uri)?)?;
            }
        }
        updater.Update()?;
    }

    if now.status != before.status {
        let status = match now.status {
            None => MediaPlaybackStatus::Closed,
            Some(Status::Loading) => MediaPlaybackStatus::Changing,
            Some(Status::Playing) => MediaPlaybackStatus::Playing,
            Some(Status::Paused) => MediaPlaybackStatus::Paused,
            Some(Status::Idle) => MediaPlaybackStatus::Stopped,
        };
        controls.SetPlaybackStatus(status)?;
    }
    if now.next != before.next {
        controls.SetIsNextEnabled(now.next)?;
    }
    if now.previous != before.previous {
        controls.SetIsPreviousEnabled(now.previous)?;
    }

    if now.timeline_moved(before) && player.song.is_some() {
        let span = |duration: Duration| TimeSpan { Duration: (duration.as_nanos() / 100).min(i64::MAX as u128) as i64 };
        let length = player.duration.unwrap_or_default();
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetStartTime(span(Duration::ZERO))?;
        timeline.SetEndTime(span(length))?;
        timeline.SetMinSeekTime(span(Duration::ZERO))?;
        timeline.SetMaxSeekTime(span(length))?;
        timeline.SetPosition(span(player.position.min(length)))?;
        controls.UpdateTimelineProperties(&timeline)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::model::Song;

    use super::*;

    fn snapshot(id: &str, status: Status, position: u64) -> Snapshot {
        let song = Song {
            video_id: id.to_owned(),
            title: "Judul".to_owned(),
            artists: Vec::new(),
            album: None,
            duration_secs: Some(200),
            thumbnail: None,
            explicit: false,
        };
        Snapshot {
            status,
            song: Some(song),
            index: 1,
            queue_len: 3,
            position: Duration::from_secs(position),
            duration: Some(Duration::from_secs(200)),
            ..Snapshot::default()
        }
    }

    #[test]
    fn only_changes_are_sent() {
        let of = |id: &str, position: u64| Shown::of(&snapshot(id, Status::Playing, position), None);
        let first = of("aaaaaaaaaa1", 10);
        assert_eq!(first.status, Some(Status::Playing));
        assert!(first.next && first.previous);

        // Berjalan biasa: posisi tidak dikirim tiap detik.
        let later = of("aaaaaaaaaa1", 13);
        assert!(!later.timeline_moved(&first));
        // Melompat maju jauh, mundur, atau ganti lagu: dikirim.
        assert!(of("aaaaaaaaaa1", 60).timeline_moved(&first));
        assert!(of("aaaaaaaaaa1", 2).timeline_moved(&first));
        assert!(of("aaaaaaaaaa2", 10).timeline_moved(&first));
        // Sampul albumnya baru ketemu: dikirim, tanpa mengubah posisinya.
        let covered = Shown::of(&snapshot("aaaaaaaaaa1", Status::Playing, 10), Some("https://contoh/sampul"));
        assert!(covered != first && !covered.timeline_moved(&first));

        // Tanpa lagu: tidak ada keadaan pemutar untuk Windows.
        let empty = Shown::of(&Snapshot::default(), None);
        assert_eq!((empty.song, empty.status), (None, None));
    }
}
