//! Memeriksa nama aplikasi di kontrol media Windows.
//!
//! Program ini memakai pengenal uji `BFTX.Musik.Uji` dan pintasan uji
//! "BFTX Musik Uji" di menu Start, lalu menampilkan lagu contoh di kontrol
//! media Windows selama 30 detik, tanpa suara, dari jendela di luar layar.
//! Setelah itu pintasannya dihapus lagi. Selama 30 detik itu, buka kontrol
//! media Windows: nama di atasnya harus "BFTX Musik Uji", bukan "Unknown app".
//!
//! Jalankan langsung dari terminal biasa. Program yang dijalankan dari dalam
//! aplikasi yang membungkus folder data pengguna menulis pintasannya ke salinan
//! pribadi, yang tidak terlihat oleh menu Start.
//!
//! ```text
//! cargo run -p bftx-musik-app --example nama
//! ```

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("Hanya ada di Windows.");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    windows_check::main()
}

#[cfg(windows)]
mod windows_check {
    use std::process::ExitCode;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use bftx_musik_app::identity;
    use bftx_musik_app::media::MediaControls;
    use bftx_musik_app::{NAME, theme};
    use bftx_musik_core::model::{Named, Song};
    use bftx_musik_core::player::{Snapshot, Status};
    use eframe::egui;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::ApplicationModel::AppInfo;
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
    use windows::core::HSTRING;

    const TEST_ID: &str = "BFTX.Musik.Uji";
    const TEST_SHORTCUT: &str = "BFTX Musik Uji";
    const TITLE: &str = "Uji nama BFTX Musik";
    /// Lama lagu contoh ditampilkan di kontrol media.
    const SHOWN: Duration = Duration::from_secs(30);

    struct Probe {
        media: Option<MediaControls>,
        tried: bool,
        started: Instant,
        player: Snapshot,
        reported: bool,
    }

    impl eframe::App for Probe {
        fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            if !self.tried {
                self.tried = true;
                if let Ok(RawWindowHandle::Win32(handle)) = frame.window_handle().map(|handle| handle.as_raw()) {
                    self.media = MediaControls::attach(handle.hwnd.get(), || ()).ok();
                }
                println!("Kontrol media : {}", if self.media.is_some() { "terdaftar" } else { "gagal" });
            }
            if let Some(media) = &mut self.media {
                media.update(&self.player);
            }
            if !self.reported && self.started.elapsed() > Duration::from_secs(3) {
                self.reported = true;
                report_session();
                println!("Buka kontrol media Windows sekarang. Namanya harus \"{TEST_SHORTCUT}\".");
            }
            if self.started.elapsed() > SHOWN {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint_after(Duration::from_millis(200));
        }

        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            ui.painter().rect_filled(ui.max_rect(), 0, theme::bg());
        }
    }

    /// Pengenal sesi media program ini menurut Windows.
    fn report_session() {
        let sessions = Manager::RequestAsync()
            .and_then(|request| request.join())
            .and_then(|manager| manager.GetSessions())
            .map_err(|err| err.message());
        let Ok(sessions) = sessions else {
            println!("Sesi media  : tidak terbaca");
            return;
        };
        for index in 0..sessions.Size().unwrap_or(0) {
            let Ok(session) = sessions.GetAt(index) else { continue };
            let title = session
                .TryGetMediaPropertiesAsync()
                .and_then(|properties| properties.join())
                .and_then(|properties| properties.Title())
                .map(|title| title.to_string())
                .unwrap_or_default();
            if title == TITLE {
                let id = session.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default();
                println!("Sesi media    : pengenal {id}");
                return;
            }
        }
        println!("Sesi media    : tidak ditemukan");
    }

    /// Nama aplikasi untuk `id` menurut Windows, ditunggu sampai 10 detik
    /// karena menu Start membaca pintasan baru dengan sedikit jeda.
    fn display_name(id: &str) -> Result<String, String> {
        let started = Instant::now();
        loop {
            let found = AppInfo::GetFromAppUserModelId(&HSTRING::from(id))
                .and_then(|info| info.DisplayInfo())
                .and_then(|display| display.DisplayName())
                .map(|name| name.to_string());
            match found {
                Ok(name) if !name.is_empty() => return Ok(name),
                Ok(_) if started.elapsed() > Duration::from_secs(10) => return Err("nama kosong".to_owned()),
                Err(err) if started.elapsed() > Duration::from_secs(10) => return Err(err.message()),
                _ => std::thread::sleep(Duration::from_millis(500)),
            }
        }
    }

    pub fn main() -> ExitCode {
        if let Err(err) = identity::claim_app_id(TEST_ID) {
            eprintln!("Pengenal aplikasi tidak bisa dipasang: {err}");
            return ExitCode::FAILURE;
        }
        let Some(shortcut) = identity::shortcut_path(TEST_SHORTCUT) else {
            eprintln!("Folder menu Start tidak ditemukan.");
            return ExitCode::FAILURE;
        };
        let exe = match std::env::current_exe() {
            Ok(exe) => exe,
            Err(err) => {
                eprintln!("{err}");
                return ExitCode::FAILURE;
            }
        };
        match identity::ensure_shortcut(&shortcut, &exe, TEST_ID) {
            Ok(written) => {
                println!("Pintasan      : {} ({})", shortcut.display(), if written { "dibuat" } else { "sudah ada" })
            }
            Err(err) => {
                eprintln!("Pintasan tidak bisa dibuat: {err}");
                return ExitCode::FAILURE;
            }
        }
        match display_name(TEST_ID) {
            Ok(name) => println!("Nama di Windows: {name}"),
            Err(err) => println!("Nama di Windows: belum terbaca ({err})"),
        }

        let song = Song {
            video_id: "aaaaaaaaaa1".to_owned(),
            title: TITLE.to_owned(),
            artists: vec![Named { name: NAME.to_owned(), browse_id: None }],
            album: None,
            duration_secs: Some(180),
            thumbnail: None,
            explicit: false,
        };
        let player = Snapshot {
            status: Status::Paused,
            song: Some(song.clone()),
            queue_len: 1,
            queue: Arc::new(vec![song]),
            duration: Some(Duration::from_secs(180)),
            ..Snapshot::default()
        };
        let mut options = bftx_musik_app::options_for(&bftx_musik_app::store::Store::nowhere());
        options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
        let run = eframe::run_native(
            NAME,
            options,
            Box::new(move |_| {
                Ok(Box::new(Probe { media: None, tried: false, started: Instant::now(), player, reported: false }))
            }),
        );

        let removed = identity::remove_shortcut(&shortcut);
        println!("Pintasan uji  : {}", if removed.is_ok() { "sudah dihapus" } else { "gagal dihapus" });
        match run {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Jendela tidak bisa dibuka: {err}");
                ExitCode::FAILURE
            }
        }
    }
}
