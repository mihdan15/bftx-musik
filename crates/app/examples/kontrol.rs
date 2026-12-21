//! Memeriksa kontrol media Windows dan ikon baki dengan jendela aplikasi yang
//! sebenarnya.
//!
//! Program ini membuka jendela aplikasi di luar layar, tanpa fokus dan tanpa
//! tombol di bilah tugas, dengan folder data sementara dan volume 0. Ia
//! mencari lagu di YouTube Music dan memutar hasilnya tanpa suara. Dari utas
//! lain ia lalu bertindak seperti menu suara Windows: mencari sesi media milik
//! program ini sendiri, membaca judul dan keadaannya, lalu menekan jeda,
//! putar, lagu berikutnya, menggeser posisi, dan lagu sebelumnya. Tiap tombol
//! ditunggu sampai pemutarnya ikut berubah. Sesi media aplikasi lain tidak
//! disentuh.
//!
//! Sesudah itu ikon baki diperiksa: jendela ditutup dan harus tersembunyi ke
//! baki dengan lagu tetap berjalan, tombol media harus tetap bekerja selama
//! jendelanya tersembunyi, pilihan Jeda di menu ikon harus menjeda, dan
//! pilihan Keluar harus menutup aplikasinya.
//!
//! Selama pemeriksaan, kurang dari satu menit, lagunya terlihat di menu suara
//! Windows dan ikonnya ada di baki sistem.
//!
//! ```text
//! cargo run -p bftx-musik-app --example kontrol -- <kata kunci lagu>
//! ```

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("Kontrol media hanya ada di Windows.");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    windows_check::main()
}

#[cfg(windows)]
mod windows_check {
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use bftx_musik_app::store::{Settings, Store};
    use bftx_musik_app::tray::{TrayCommand, menu_id};
    use bftx_musik_app::{App, NAME};
    use bftx_musik_core::Engine;
    use bftx_musik_core::player::{Snapshot, Status};
    use eframe::egui;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Shown,
    };
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
    use windows::Win32::UI::WindowsAndMessaging::{IsWindowVisible, PostMessageW, WM_COMMAND};

    /// Batas waktu seluruh pemeriksaan.
    const LIMIT: Duration = Duration::from_secs(150);
    /// Posisi tujuan saat menggeser posisi dari Windows.
    const SEEK_TO: Duration = Duration::from_secs(60);
    /// Waktu yang diberikan untuk menutup aplikasi lewat menu ikon baki.
    const QUIT_GRACE: Duration = Duration::from_secs(10);

    /// Yang terlihat di jendela pada bingkai terakhir.
    #[derive(Clone)]
    struct Seen {
        player: Snapshot,
        attached: bool,
        hidden: bool,
        /// Jendela aplikasi dan jendela ikon baki (HWND), atau 0.
        window: isize,
        tray: isize,
    }

    type Shared = Arc<Mutex<Option<Seen>>>;
    type Outcome = Result<Vec<String>, (Vec<String>, String)>;

    /// Permintaan utas pemeriksa ke jendela.
    enum Ask {
        /// Tekan tombol tutup jendela.
        Close,
    }

    struct Probe {
        app: App,
        shared: Shared,
        started: Instant,
        asks: Receiver<Ask>,
        results: Receiver<Outcome>,
        report: Sender<Outcome>,
        /// Saat hasil pemeriksaan datang. Sesudahnya aplikasi harus menutup
        /// sendiri lewat menu ikon baki.
        finished: Option<Instant>,
        /// Aplikasi terpaksa ditutup pemeriksa, bukan lewat menu ikon baki.
        forced: Arc<Mutex<bool>>,
    }

    impl Probe {
        fn force_quit(&mut self, ctx: &egui::Context, problem: Option<String>) {
            *self.forced.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
            if let Some(problem) = problem {
                let _ = self.report.send(Err((Vec::new(), problem)));
            }
            self.app.quit(ctx);
        }
    }

    impl eframe::App for Probe {
        fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            // Sama seperti aplikasinya: kontrol media, ikon baki, dan
            // permintaan menutup jendela, juga selama jendelanya tersembunyi.
            eframe::App::logic(&mut self.app, ctx, frame);
            let window = match frame.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
                _ => 0,
            };
            let seen = Seen {
                player: self.app.player().snapshot(),
                attached: self.app.media_attached(),
                hidden: self.app.is_hidden(),
                window,
                tray: self.app.tray().map_or(0, |tray| tray.window()),
            };
            *self.shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(seen);

            while let Ok(ask) = self.asks.try_recv() {
                match ask {
                    Ask::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                }
            }
            match self.finished {
                None => {
                    if let Ok(outcome) = self.results.try_recv() {
                        let failed = outcome.is_err();
                        let _ = self.report.send(outcome);
                        self.finished = Some(Instant::now());
                        if failed {
                            self.force_quit(ctx, None);
                        }
                    } else if self.started.elapsed() > LIMIT {
                        let problem = format!("belum selesai setelah {} detik", LIMIT.as_secs());
                        self.finished = Some(Instant::now());
                        self.force_quit(ctx, Some(problem));
                    }
                }
                Some(finished) if finished.elapsed() > QUIT_GRACE => {
                    self.finished = Some(Instant::now());
                    self.force_quit(ctx, None);
                }
                Some(_) => {}
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
            eframe::App::ui(&mut self.app, ui, frame);
        }
    }

    pub fn main() -> ExitCode {
        let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
        if query.trim().is_empty() {
            eprintln!("Pemakaian: cargo run -p bftx-musik-app --example kontrol -- <kata kunci lagu>");
            return ExitCode::from(2);
        }

        // Folder data sementara dengan volume 0, supaya pengaturan dan koleksi
        // pengguna tidak tersentuh dan tidak ada suara. Pemberitahuan pertama
        // ikon baki dianggap sudah pernah tampil, supaya tidak muncul di layar.
        let folder = std::env::temp_dir().join(format!("bftx-musik-kontrol-{}", std::process::id()));
        let store = Store::at(folder.clone());
        let settings = Settings { volume: 0.0, tray_hint_shown: true, ..Settings::default() };
        if let Err(err) = store.save_settings(&settings) {
            eprintln!("Folder data sementara tidak bisa ditulis: {err}");
            return ExitCode::FAILURE;
        }
        let outcome = check(&query, store);
        let _ = std::fs::remove_dir_all(&folder);

        match outcome {
            Ok(lines) => {
                for line in lines {
                    println!("{line}");
                }
                ExitCode::SUCCESS
            }
            Err((lines, problem)) => {
                for line in lines {
                    println!("{line}");
                }
                eprintln!("Gagal: {problem}");
                ExitCode::FAILURE
            }
        }
    }

    fn check(query: &str, store: Store) -> Outcome {
        let songs = Engine::new().search_songs(query).map_err(|err| (Vec::new(), format!("pencarian gagal: {err}")))?;
        if songs.len() < 2 {
            return Err((Vec::new(), "pencarian perlu paling sedikit dua lagu".to_owned()));
        }

        let mut options = bftx_musik_app::options_for(&store);
        // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
        options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);

        let (report, reports) = mpsc::channel();
        let forced = Arc::new(Mutex::new(false));
        let forced_by_probe = Arc::clone(&forced);
        let run = eframe::run_native(
            NAME,
            options,
            Box::new(move |creation| {
                let app = App::with_store(&creation.egui_ctx, store);
                // Pengaman kedua: volume 0 sebelum lagu pertama.
                app.player().set_volume(0.0);
                app.player().play(songs, 0);

                let shared: Shared = Arc::new(Mutex::new(None));
                let (for_results, results) = mpsc::channel();
                let (for_asks, asks) = mpsc::channel();
                let watched = Arc::clone(&shared);
                let wake = creation.egui_ctx.clone();
                thread::Builder::new()
                    .name("periksa-kontrol-media".to_owned())
                    .spawn(move || {
                        let mut lines = Vec::new();
                        let outcome = press_buttons(&watched, &for_asks, &wake, &mut lines);
                        let tray = watched
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .as_ref()
                            .map_or(0, |seen| seen.tray);
                        let passed = outcome.is_ok();
                        let _ = for_results.send(match outcome {
                            Ok(()) => Ok(lines),
                            Err(problem) => Err((lines, problem)),
                        });
                        wake.request_repaint();
                        // Terakhir: Keluar dari menu ikon baki.
                        if passed && tray != 0 {
                            let id = WPARAM(menu_id(TrayCommand::Quit));
                            // Aman: pesan biasa ke jendela ikon baki yang masih ada.
                            let _ = unsafe { PostMessageW(Some(HWND(tray as *mut _)), WM_COMMAND, id, LPARAM(0)) };
                        }
                    })
                    .map_err(|err| err.to_string())?;

                Ok(Box::new(Probe {
                    app,
                    shared,
                    started: Instant::now(),
                    asks,
                    results,
                    report,
                    finished: None,
                    forced: forced_by_probe,
                }))
            }),
        );
        if let Err(err) = run {
            return Err((Vec::new(), format!("jendela tidak bisa dibuka: {err}")));
        }
        let outcome = reports
            .try_recv()
            .unwrap_or_else(|_| Err((Vec::new(), "jendela tertutup sebelum pemeriksaan selesai".to_owned())));
        let forced = *forced.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match outcome {
            Ok(mut lines) if !forced => {
                lines.push("Keluar      : aplikasi tertutup dari menu ikon baki".to_owned());
                Ok(lines)
            }
            Ok(lines) => Err((lines, "pilihan Keluar di menu ikon baki tidak menutup aplikasi".to_owned())),
            Err(failure) => Err(failure),
        }
    }

    /// Menunggu sampai yang terlihat di jendela memenuhi `test`.
    fn wait_for(
        shared: &Shared,
        limit: Duration,
        what: &str,
        test: impl Fn(&Seen) -> bool,
    ) -> Result<(Seen, Duration), String> {
        let started = Instant::now();
        loop {
            let seen = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
            if let Some(seen) = seen.filter(|seen| test(seen)) {
                return Ok((seen, started.elapsed()));
            }
            if started.elapsed() > limit {
                return Err(format!("{what}: tidak terjadi dalam {} detik", limit.as_secs()));
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Menunggu sampai Windows menampilkan keadaan `expected` untuk sesi ini.
    fn windows_shows(session: &Session, expected: Shown, limit: Duration) -> Result<Duration, String> {
        let started = Instant::now();
        loop {
            let status =
                session.GetPlaybackInfo().and_then(|info| info.PlaybackStatus()).map_err(|err| err.message())?;
            if status == expected {
                return Ok(started.elapsed());
            }
            if started.elapsed() > limit {
                return Err(format!(
                    "Windows masih menampilkan {}, bukan {}",
                    status_name(status),
                    status_name(expected)
                ));
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn status_name(status: Shown) -> &'static str {
        match status {
            Shown::Closed => "Closed",
            Shown::Opened => "Opened",
            Shown::Changing => "Changing",
            Shown::Stopped => "Stopped",
            Shown::Playing => "Playing",
            Shown::Paused => "Paused",
            _ => "tidak dikenal",
        }
    }

    fn song_id(seen: &Seen) -> Option<&str> {
        seen.player.song.as_ref().map(|song| song.video_id.as_str())
    }

    fn title_of(seen: &Seen) -> String {
        seen.player.song.as_ref().map(|song| song.title.clone()).unwrap_or_default()
    }

    /// Nama berkas program ini, yang dipakai Windows sebagai nama sesi media
    /// untuk program tanpa paket.
    fn own_name() -> Result<String, String> {
        let exe: PathBuf = std::env::current_exe().map_err(|err| err.to_string())?;
        exe.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .ok_or_else(|| "nama program tidak diketahui".to_owned())
    }

    /// Mencari sesi media program ini yang menampilkan judul `title`.
    fn find_session(manager: &Manager, title: &str, limit: Duration) -> Result<Session, String> {
        let own = own_name()?;
        let started = Instant::now();
        loop {
            let sessions = manager.GetSessions().map_err(|err| err.message())?;
            let count = sessions.Size().map_err(|err| err.message())?;
            let mut same_title = Vec::new();
            for index in 0..count {
                let Ok(session) = sessions.GetAt(index) else { continue };
                let name =
                    session.SourceAppUserModelId().map(|name| name.to_string().to_lowercase()).unwrap_or_default();
                let shown_title = session
                    .TryGetMediaPropertiesAsync()
                    .and_then(|properties| properties.join())
                    .and_then(|properties| properties.Title())
                    .map(|title| title.to_string())
                    .unwrap_or_default();
                if shown_title != title {
                    continue;
                }
                if name == own {
                    return Ok(session);
                }
                same_title.push(name);
            }
            if started.elapsed() > limit {
                return Err(if same_title.is_empty() {
                    format!("tidak ada sesi media berjudul lagu ini di antara {count} sesi")
                } else {
                    format!("sesi berjudul lagu ini bernama {same_title:?}, bukan {own:?}; tombol tidak dikirim")
                });
            }
            thread::sleep(Duration::from_millis(200));
        }
    }

    fn press_buttons(
        shared: &Shared,
        asks: &Sender<Ask>,
        wake: &egui::Context,
        lines: &mut Vec<String>,
    ) -> Result<(), String> {
        let (seen, waited) =
            wait_for(shared, Duration::from_secs(10), "jendela terdaftar di kontrol media", |seen| seen.attached)?;
        lines.push(format!(
            "Daftar      : jendela terdaftar di kontrol media Windows setelah {} ms",
            waited.as_millis()
        ));
        if seen.player.volume > 0.0 {
            return Err("volume pemutar bukan 0, pemeriksaan dihentikan".to_owned());
        }

        let (first, waited) = wait_for(shared, Duration::from_secs(45), "lagu pertama mulai diputar", |seen| {
            seen.player.status == Status::Playing
        })
        .map_err(|problem| {
            let trouble = shared.lock().ok().and_then(|seen| {
                seen.as_ref().and_then(|seen| seen.player.trouble.as_ref().map(|trouble| trouble.kind))
            });
            match trouble {
                Some(kind) => format!("{problem} (pemutar melaporkan {kind:?})"),
                None => problem,
            }
        })?;
        let first_id = song_id(&first).unwrap_or_default().to_owned();
        lines.push(format!("Putar       : lagu pertama berjalan tanpa suara setelah {} ms", waited.as_millis()));

        let manager = Manager::RequestAsync().and_then(|request| request.join()).map_err(|err| err.message())?;
        let session = find_session(&manager, &title_of(&first), Duration::from_secs(10))?;
        let name = session.SourceAppUserModelId().map(|name| name.to_string()).unwrap_or_default();
        let properties = session
            .TryGetMediaPropertiesAsync()
            .and_then(|properties| properties.join())
            .map_err(|err| err.message())?;
        let artist = properties.Artist().map(|artist| artist.to_string()).unwrap_or_default();
        let album = properties.AlbumTitle().map(|album| album.to_string()).unwrap_or_default();
        let cover = match properties.Thumbnail() {
            Ok(thumbnail) => {
                match thumbnail.OpenReadAsync().and_then(|stream| stream.join()).and_then(|stream| stream.Size()) {
                    Ok(bytes) => format!("ada, {} KB", bytes / 1024),
                    Err(err) => format!("ada, tetapi tidak terbaca ({})", err.message()),
                }
            }
            Err(_) => "tidak ada".to_owned(),
        };
        lines.push(format!(
            "Sesi        : {name}, judul \"{}\", penyanyi \"{artist}\", album \"{album}\"",
            title_of(&first)
        ));
        lines.push(format!("Sampul      : {cover}"));
        let info = session.GetPlaybackInfo().map_err(|err| err.message())?;
        let controls = info.Controls().map_err(|err| err.message())?;
        let enabled = |value: windows::core::Result<bool>| if value.unwrap_or(false) { "ya" } else { "tidak" };
        lines.push(format!(
            "Tombol      : putar {}, jeda {}, berikutnya {}, sebelumnya {}, geser posisi {}",
            enabled(controls.IsPlayEnabled()),
            enabled(controls.IsPauseEnabled()),
            enabled(controls.IsNextEnabled()),
            enabled(controls.IsPreviousEnabled()),
            enabled(controls.IsPlaybackPositionEnabled()),
        ));
        let timeline = session.GetTimelineProperties().map_err(|err| err.message())?;
        let end = timeline.EndTime().map(|time| time.Duration / 10_000_000).unwrap_or_default();
        lines.push(format!("Panjang     : Windows mencatat {}:{:02}", end / 60, end % 60));
        windows_shows(&session, Shown::Playing, Duration::from_secs(3))?;

        // Jeda.
        let accepted = session.TryPauseAsync().and_then(|operation| operation.join()).map_err(|err| err.message())?;
        let (_, waited) =
            wait_for(shared, Duration::from_secs(5), "jeda dari Windows", |seen| seen.player.status == Status::Paused)?;
        let shown = windows_shows(&session, Shown::Paused, Duration::from_secs(3))?;
        lines.push(format!(
            "Jeda        : diterima {accepted}, pemutar berhenti setelah {} ms, Windows menampilkan Paused setelah {} ms",
            waited.as_millis(),
            shown.as_millis()
        ));

        // Putar lagi.
        let accepted = session.TryPlayAsync().and_then(|operation| operation.join()).map_err(|err| err.message())?;
        let (_, waited) = wait_for(shared, Duration::from_secs(5), "putar dari Windows", |seen| {
            seen.player.status == Status::Playing
        })?;
        let shown = windows_shows(&session, Shown::Playing, Duration::from_secs(3))?;
        lines.push(format!(
            "Putar lagi  : diterima {accepted}, pemutar berjalan setelah {} ms, Windows menampilkan Playing setelah {} ms",
            waited.as_millis(),
            shown.as_millis()
        ));

        // Lagu berikutnya.
        let accepted =
            session.TrySkipNextAsync().and_then(|operation| operation.join()).map_err(|err| err.message())?;
        let (_, waited) = wait_for(shared, Duration::from_secs(5), "lagu berikutnya dari Windows", |seen| {
            song_id(seen).is_some_and(|id| id != first_id)
        })?;
        let (second, playing) = wait_for(shared, Duration::from_secs(45), "lagu kedua mulai diputar", |seen| {
            seen.player.status == Status::Playing && song_id(seen).is_some_and(|id| id != first_id)
        })?;
        let second_title = title_of(&second);
        let started = Instant::now();
        let renamed = loop {
            let title = session
                .TryGetMediaPropertiesAsync()
                .and_then(|properties| properties.join())
                .and_then(|properties| properties.Title())
                .map(|title| title.to_string())
                .unwrap_or_default();
            if title == second_title {
                break Some(started.elapsed());
            }
            if started.elapsed() > Duration::from_secs(5) {
                break None;
            }
            thread::sleep(Duration::from_millis(100));
        };
        let renamed = renamed.ok_or_else(|| "Windows tidak menampilkan judul lagu kedua".to_owned())?;
        lines.push(format!(
            "Berikutnya  : diterima {accepted}, pemutar pindah lagu setelah {} ms, berjalan setelah {} ms lagi, judul di Windows ikut berganti setelah {} ms",
            waited.as_millis(),
            playing.as_millis(),
            renamed.as_millis()
        ));

        // Geser posisi.
        let ticks = (SEEK_TO.as_nanos() / 100) as i64;
        let accepted = session
            .TryChangePlaybackPositionAsync(ticks)
            .and_then(|operation| operation.join())
            .map_err(|err| err.message())?;
        let (moved, waited) = wait_for(shared, Duration::from_secs(10), "geser posisi dari Windows", |seen| {
            seen.player.position >= SEEK_TO - Duration::from_secs(2)
        })?;
        // Selagi lompatan berjalan, pemutar menampilkan posisi tujuannya.
        // Sebentar kemudian posisinya harus masih di sana dan terus berjalan,
        // kecuali YouTube menolak sisa berkasnya.
        thread::sleep(Duration::from_millis(1500));
        let after = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let after = after.ok_or_else(|| "jendela berhenti menggambar".to_owned())?.player;
        let refused = after.trouble.as_ref().is_some_and(|trouble| trouble.detail.contains("403"));
        if refused {
            let shown = windows_shows(&session, Shown::Stopped, Duration::from_secs(3))?;
            lines.push(format!(
                "Geser       : diterima {accepted}, pemutar menuju {} detik setelah {} ms, lalu YouTube menolak sisa berkas (403) dan lagunya berhenti; Windows menampilkan Stopped setelah {} ms. Sesi ini terkena pembatasan YouTube, lompatan jauh tidak bisa diuji.",
                moved.player.position.as_secs(),
                waited.as_millis(),
                shown.as_millis(),
            ));
        } else if after.trouble.is_some() || after.position < SEEK_TO - Duration::from_secs(2) {
            return Err(format!(
                "lompatan tidak bertahan: {:?}, lagu ke-{}, posisi {} detik, masalah {:?}",
                after.status,
                after.index + 1,
                after.position.as_secs(),
                after.trouble.as_ref().map(|trouble| trouble.kind),
            ));
        } else {
            let on_windows = session
                .GetTimelineProperties()
                .and_then(|timeline| timeline.Position())
                .map(|time| time.Duration / 10_000_000)
                .unwrap_or_default();
            lines.push(format!(
                "Geser       : diterima {accepted}, pemutar menuju {} detik setelah {} ms, 1,5 detik kemudian di {} detik, Windows mencatat {on_windows} detik",
                moved.player.position.as_secs(),
                waited.as_millis(),
                after.position.as_secs(),
            ));
        }

        // Lagu sebelumnya. Dari tengah lagu yang berjalan, pemutar kembali ke
        // awal lagu itu. Dari lagu yang sudah berhenti, ke lagu sebelumnya.
        let second_id = song_id(&second).unwrap_or_default().to_owned();
        let accepted =
            session.TrySkipPreviousAsync().and_then(|operation| operation.join()).map_err(|err| err.message())?;
        let (back, waited) = if refused {
            wait_for(shared, Duration::from_secs(45), "lagu sebelumnya dari Windows", |seen| {
                song_id(seen) == Some(first_id.as_str()) && seen.player.status == Status::Playing
            })?
        } else {
            wait_for(shared, Duration::from_secs(10), "lagu sebelumnya dari Windows", |seen| {
                song_id(seen).is_some_and(|id| id != second_id) || seen.player.position < Duration::from_secs(10)
            })?
        };
        let what = if song_id(&back) == Some(first_id.as_str()) {
            "kembali ke lagu pertama"
        } else if song_id(&back) == Some(second_id.as_str()) {
            "kembali ke awal lagu kedua"
        } else {
            "pindah ke lagu lain"
        };
        lines.push(format!("Sebelumnya  : diterima {accepted}, pemutar {what} setelah {} ms", waited.as_millis()));

        // Ikon baki.
        let (seen, _) = wait_for(shared, Duration::from_secs(5), "ikon baki terpasang", |seen| seen.tray != 0)?;
        let identifier = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: HWND(seen.tray as *mut _),
            uID: 1,
            ..Default::default()
        };
        // Aman: hanya membaca letak ikon milik program ini.
        let place = match unsafe { Shell_NotifyIconGetRect(&identifier) } {
            Ok(rect) => format!("terlihat, {} x {} piksel", rect.right - rect.left, rect.bottom - rect.top),
            Err(_) => "terpasang, di bagian baki yang tersembunyi".to_owned(),
        };
        lines.push(format!("Baki        : ikon {place}"));

        // Tombol tutup menyembunyikan jendela ke baki, dan lagunya tetap
        // berjalan.
        let _ = asks.send(Ask::Close);
        wake.request_repaint();
        let (hidden, waited) =
            wait_for(shared, Duration::from_secs(5), "jendela tersembunyi ke baki", |seen| seen.hidden)?;
        let started = Instant::now();
        // Aman: hanya membaca keadaan jendela program ini.
        while unsafe { IsWindowVisible(HWND(hidden.window as *mut _)) }.as_bool() {
            if started.elapsed() > Duration::from_secs(3) {
                return Err("jendela masih terlihat setelah ditutup ke baki".to_owned());
            }
            thread::sleep(Duration::from_millis(50));
        }
        let before = hidden.player.position;
        thread::sleep(Duration::from_millis(1500));
        let later = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let later = later.ok_or_else(|| "jendela berhenti bekerja".to_owned())?.player;
        if later.status != Status::Playing || later.position <= before {
            return Err(format!("lagu tidak berjalan selama jendela tersembunyi: {:?}", later.status));
        }
        lines.push(format!(
            "Tutup       : jendela tersembunyi ke baki setelah {} ms, lagu tetap berjalan ({} detik menjadi {} detik)",
            waited.as_millis(),
            before.as_secs(),
            later.position.as_secs()
        ));

        // Tombol media tetap bekerja selama jendelanya tersembunyi.
        let accepted = session.TryPauseAsync().and_then(|operation| operation.join()).map_err(|err| err.message())?;
        let (_, waited) = wait_for(shared, Duration::from_secs(5), "jeda selama tersembunyi", |seen| {
            seen.player.status == Status::Paused
        })?;
        lines.push(format!(
            "Tersembunyi : jeda dari Windows diterima {accepted}, pemutar berhenti setelah {} ms",
            waited.as_millis()
        ));
        session.TryPlayAsync().and_then(|operation| operation.join()).map_err(|err| err.message())?;
        wait_for(shared, Duration::from_secs(5), "putar selama tersembunyi", |seen| {
            seen.player.status == Status::Playing
        })?;

        // Pilihan Jeda di menu ikon baki.
        let id = WPARAM(menu_id(TrayCommand::TogglePause));
        // Aman: pesan biasa ke jendela ikon baki program ini.
        unsafe { PostMessageW(Some(HWND(hidden.tray as *mut _)), WM_COMMAND, id, LPARAM(0)) }
            .map_err(|err| err.message())?;
        let (_, waited) = wait_for(shared, Duration::from_secs(5), "jeda dari menu ikon baki", |seen| {
            seen.player.status == Status::Paused
        })?;
        lines.push(format!("Menu baki   : Jeda menjeda lagu setelah {} ms", waited.as_millis()));
        Ok(())
    }
}
