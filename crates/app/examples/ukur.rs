//! Mengukur seberapa ringan aplikasinya.
//!
//! Program ini membuka jendela aplikasi yang sebenarnya di luar layar, tanpa
//! fokus dan tanpa tombol di bilah tugas, dengan folder data sementara dan
//! volume 0. Yang diukur: lama membuka sampai berandanya tampil, lalu memori,
//! CPU, dan jumlah bingkai yang digambar di lima keadaan, yaitu beranda yang
//! diam, beranda selama lagu berjalan, halaman Sedang diputar, layar lirik,
//! dan jendela yang tersembunyi di baki. Semuanya selesai dalam kira-kira
//! satu menit. Lagunya lagu pertama di beranda, dan untuk dua halaman yang
//! terakhir lagu pertama yang liriknya bertimer. Lirik lain tidak bergerak,
//! jadi tidak menunjukkan seberapa berat gerakannya.
//!
//! ```text
//! cargo run --release -p bftx-musik-app --example ukur
//! ```
//!
//! Dengan kata `panel`, yang diukur sesudah berandanya panel atas: selama lagu
//! berjalan dengan baris liriknya, lalu selama dijeda sampai tinggal garis.
//! Dengan `panel judul`, panelnya menampilkan judul lagunya, tanpa lirik.
//!
//! Layar komputernya harus menyala. Selama layarnya mati, Windows menahan semua
//! program dan jendelanya hanya digambar kira-kira dua kali sedetik.
//!
//! Memori yang dicetak pertama sama dengan kolom Memory di Task Manager.
//! Memori kartu grafis dihitung sendiri oleh Windows dan tidak termasuk di
//! kolom itu.

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("Pengukuran ini hanya ada di Windows.");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    windows_check::main()
}

#[cfg(windows)]
mod windows_check {
    use std::mem::size_of;
    use std::process::ExitCode;
    use std::sync::mpsc::{self, Sender};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use bftx_musik_app::App;
    use bftx_musik_app::store::{MiniLook, Settings, Store};
    use bftx_musik_app::view::{Load, Route};
    use bftx_musik_app::window::{self, Frame, Panel, Program};
    use bftx_musik_core::lyrics::Lyrics;
    use bftx_musik_core::model::{Card, Song};
    use bftx_musik_core::player::{Snapshot, Status};
    use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL,
        DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3, IDXGIFactory1,
    };
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::core::Interface;

    /// Batas waktu seluruh pengukuran.
    const LIMIT: Duration = Duration::from_secs(100);
    /// Lama tiap keadaan diukur, sesudah dibiarkan tenang sebentar.
    const WINDOW: Duration = Duration::from_secs(8);
    const SETTLE: Duration = Duration::from_secs(3);
    /// Bingkai berturut-turut tanpa gambar yang masih ditunggu sebelum
    /// berandanya dianggap tampil.
    const CALM_FRAMES: u32 = 3;
    /// Lagu tanpa lirik bertimer yang dilewati paling banyak.
    const MOST_SKIPPED: usize = 8;

    /// Pemakaian proses ini.
    #[derive(Clone, Copy, Default)]
    struct Usage {
        /// Memori yang hanya milik proses ini dan sedang ada di RAM.
        memory: u64,
        /// Memori yang dipesan proses ini, termasuk yang sudah dipindah ke
        /// disk.
        committed: u64,
        /// Memori kartu grafis yang dipakai proses ini.
        graphics: u64,
        cpu: Duration,
        frames: u32,
    }

    fn ticks(time: FILETIME) -> u64 {
        (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
    }

    /// Waktu CPU proses ini, dan sejak kapan proses ini berjalan.
    fn times() -> (Duration, Duration) {
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        // Aman: pegangan semu proses ini sendiri, dan empat penampung yang ada.
        let read = unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) };
        if read.is_err() {
            return (Duration::ZERO, Duration::ZERO);
        }
        let cpu = Duration::from_nanos((ticks(kernel) + ticks(user)) * 100);
        // FILETIME dihitung dari tahun 1601, waktu sistem dari 1970.
        let created = Duration::from_nanos((ticks(created) - 116_444_736_000_000_000) * 100);
        let age = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().saturating_sub(created);
        (cpu, age)
    }

    fn graphics_memory() -> u64 {
        // Aman: pabrik dan kartu grafis dibuat, dibaca, dan dilepas di sini.
        unsafe {
            let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return 0 };
            let mut total = 0;
            let mut index = 0;
            while let Ok(adapter) = factory.EnumAdapters1(index) {
                index += 1;
                let Ok(adapter) = adapter.cast::<IDXGIAdapter3>() else { continue };
                for group in [DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL] {
                    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                    if adapter.QueryVideoMemoryInfo(0, group, &mut info).is_ok() {
                        total += info.CurrentUsage;
                    }
                }
            }
            total
        }
    }

    fn usage(frames: u32) -> Usage {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        // Aman: ukuran yang diberikan sama dengan ukuran penampungnya.
        let _ = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) };
        Usage {
            memory: counters.PrivateWorkingSetSize as u64,
            committed: counters.PrivateUsage as u64,
            graphics: graphics_memory(),
            cpu: times().0,
            frames,
        }
    }

    fn mebibytes(bytes: u64) -> f64 {
        bytes as f64 / (1024.0 * 1024.0)
    }

    /// Keadaan yang diukur, berurutan.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Stage {
        Opening,
        Idle,
        HomePlaying,
        PagePlaying,
        LyricsPlaying,
        TopPlaying,
        TopPaused,
        Hidden,
        Back,
    }

    struct Probe {
        app: App,
        stage: Stage,
        /// Sejak kapan keadaannya siap diukur, dan catatan awalnya.
        settled: Option<Instant>,
        first: Option<(Instant, Usage)>,
        entered: Instant,
        started: Instant,
        frames: u32,
        calm: u32,
        first_frame: Option<Duration>,
        home_loaded: Option<Duration>,
        clicks: Vec<Event>,
        skipped: Vec<String>,
        lines: Vec<String>,
        done: bool,
        outcome: Sender<Result<Vec<String>, String>>,
    }

    impl Probe {
        fn go(&mut self, stage: Stage) {
            self.stage = stage;
            self.settled = None;
            self.first = None;
            self.entered = Instant::now();
        }

        fn finish(&mut self, ctx: &egui::Context, outcome: Result<(), String>) {
            self.done = true;
            let lines = std::mem::take(&mut self.lines);
            let _ = self.outcome.send(outcome.map(|()| lines));
            self.app.quit(ctx);
        }

        fn click(&mut self, pos: Pos2) {
            let press = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            self.clicks = vec![Event::PointerMoved(pos), press(true), press(false), Event::PointerGone];
        }

        /// Menekan Ctrl dan `key`.
        fn press(&mut self, key: Key) {
            let modifiers = Modifiers::COMMAND;
            self.clicks = vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }];
        }

        /// Lirik lagunya bertimer atau tidak. Kosong selama belum dimuat.
        fn timed(&self, snapshot: &Snapshot) -> Option<bool> {
            match self.app.lyrics(&snapshot.song.as_ref()?.video_id)? {
                Load::Loading => None,
                Load::Ready(Some(found)) => Some(matches!(found.lyrics, Lyrics::Synced(_))),
                Load::Ready(None) | Load::Failed { .. } => Some(false),
            }
        }

        /// Pindah ke lagu berikutnya, sekali untuk tiap lagu.
        fn skip(&mut self, snapshot: &Snapshot) -> Result<(), String> {
            let Some(song) = &snapshot.song else { return Ok(()) };
            if self.skipped.last() == Some(&song.video_id) {
                return Ok(());
            }
            if self.skipped.len() == MOST_SKIPPED {
                return Err("tidak ada lagu dengan lirik bertimer".to_owned());
            }
            self.skipped.push(song.video_id.clone());
            self.app.player().next();
            Ok(())
        }

        /// Mengukur keadaan `name` selama [`WINDOW`]. Benar kalau selesai.
        fn measure(&mut self, name: &str, ready: bool) -> bool {
            if !ready {
                self.settled = None;
                self.first = None;
                return false;
            }
            let settled = *self.settled.get_or_insert_with(Instant::now);
            if settled.elapsed() < SETTLE {
                return false;
            }
            let Some((since, before)) = self.first else {
                self.first = Some((Instant::now(), usage(self.frames)));
                return false;
            };
            let spent = since.elapsed();
            if spent < WINDOW {
                return false;
            }
            let after = usage(self.frames);
            let seconds = spent.as_secs_f64();
            let cpu = (after.cpu - before.cpu).as_secs_f64() / seconds * 100.0;
            let frames = f64::from(after.frames - before.frames) / seconds;
            let (covers, bytes) = self.app.images().usage();
            self.lines.push(format!(
                "{name:<24}{:>7.1} MB  dipesan {:>6.1} MB  grafis {:>6.1} MB  CPU {cpu:>5.1}% satu inti  {frames:>5.1} bingkai/detik  sampul {covers} ({:.1} MB)",
                mebibytes(after.memory),
                mebibytes(after.committed),
                mebibytes(after.graphics),
                mebibytes(bytes as u64),
            ));
            true
        }

        fn step(&mut self, ctx: &egui::Context) -> Result<bool, String> {
            if self.started.elapsed() > LIMIT {
                return Err(format!("belum selesai setelah {} detik", LIMIT.as_secs()));
            }
            let snapshot = self.app.player().snapshot();
            let playing = snapshot.status == Status::Playing && snapshot.position > Duration::ZERO;
            match self.stage {
                Stage::Opening => {
                    if let Load::Failed { detail, .. } = self.app.home() {
                        return Err(format!("beranda gagal dimuat: {detail}"));
                    }
                    let loaded = !self.app.home().is_loading();
                    if loaded && self.home_loaded.is_none() {
                        self.home_loaded = Some(times().1);
                    }
                    let calm = loaded && self.app.images().waiting() == 0;
                    self.calm = if calm { self.calm + 1 } else { 0 };
                    if self.calm >= CALM_FRAMES {
                        let (cpu, age) = times();
                        self.lines.push(format!(
                            "Bingkai pertama {} ms, beranda dimuat {} ms, semua sampul tampil {} ms, CPU sampai di sini {} ms",
                            self.first_frame.unwrap_or_default().as_millis(),
                            self.home_loaded.unwrap_or_default().as_millis(),
                            age.as_millis(),
                            cpu.as_millis(),
                        ));
                        self.go(Stage::Idle);
                    }
                }
                Stage::Idle => {
                    if self.measure("Beranda diam", true) {
                        let shelves = self.app.home().ready().map(Vec::as_slice).unwrap_or_default();
                        let song = |card: &Card| match card {
                            Card::Song(song) => Some(song.clone()),
                            Card::Link(_) => None,
                        };
                        let songs: Vec<Song> =
                            shelves.iter().flat_map(|shelf| &shelf.cards).filter_map(song).take(20).collect();
                        if songs.is_empty() {
                            return Err("tidak ada lagu di beranda".to_owned());
                        }
                        self.app.player().set_volume(0.0);
                        self.app.player().play(songs, 0);
                        self.go(Stage::HomePlaying);
                    }
                }
                Stage::HomePlaying if self.app.settings().mini_look == MiniLook::Top => {
                    if self.measure("Beranda, lagu berjalan", playing) {
                        self.press(Key::M);
                        self.go(Stage::TopPlaying);
                    }
                }
                Stage::TopPlaying => {
                    let timed = !self.app.settings().mini_lyrics || self.timed(&snapshot) == Some(true);
                    if self.app.settings().mini_lyrics && self.timed(&snapshot) == Some(false) {
                        self.skip(&snapshot)?;
                    }
                    if self.measure("Panel atas", playing && timed && self.app.is_mini()) {
                        self.app.player().toggle_pause();
                        self.go(Stage::TopPaused);
                    }
                }
                Stage::TopPaused => {
                    // Panelnya tinggal garis sesudah delapan detik.
                    let thin = self.entered.elapsed() > Duration::from_secs(9);
                    if self.measure("Panel atas, dijeda", thin) {
                        self.press(Key::M);
                        self.go(Stage::Back);
                    }
                }
                Stage::HomePlaying => {
                    if self.measure("Beranda, lagu berjalan", playing) {
                        // Sampul di kiri bilah pemutar membuka Sedang diputar.
                        let window = ctx.content_rect();
                        self.click(pos2(window.left() + 48.0, window.bottom() - 44.0));
                        self.go(Stage::PagePlaying);
                    }
                }
                Stage::PagePlaying => {
                    let there = *self.app.route() == Route::Playing;
                    if !there && self.entered.elapsed() > Duration::from_secs(5) {
                        return Err("halaman Sedang diputar tidak terbuka".to_owned());
                    }
                    let timed = self.timed(&snapshot);
                    if there && timed == Some(false) {
                        self.skip(&snapshot)?;
                    }
                    if self.measure("Sedang diputar", playing && there && timed == Some(true)) {
                        self.press(Key::L);
                        self.go(Stage::LyricsPlaying);
                    }
                }
                Stage::LyricsPlaying => {
                    let there = self.app.shows_lyrics();
                    if !there && self.entered.elapsed() > Duration::from_secs(5) {
                        return Err("layar lirik tidak terbuka".to_owned());
                    }
                    if self.measure("Layar lirik", playing && there) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        self.go(Stage::Hidden);
                    }
                }
                Stage::Hidden => {
                    if self.measure("Di baki, lagu berjalan", playing && self.app.is_hidden()) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        self.go(Stage::Back);
                    }
                }
                Stage::Back => return Ok(true),
            }
            Ok(false)
        }
    }

    impl Program for Probe {
        fn logic(&mut self, ctx: &egui::Context, frame: &Frame) {
            self.app.logic(ctx, frame);
            if self.done {
                return;
            }
            match self.step(ctx) {
                Ok(false) => {}
                Ok(true) => self.finish(ctx, Ok(())),
                Err(problem) => {
                    let lines = std::mem::take(&mut self.lines);
                    for line in lines {
                        println!("{line}");
                    }
                    self.finish(ctx, Err(problem));
                }
            }
            // Selama membuka, tiap bingkai diperiksa. Sesudahnya cukup dua
            // kali sedetik, supaya pengukurnya sendiri tidak ikut terhitung.
            let pause = if self.stage == Stage::Opening { 10 } else { 500 };
            ctx.request_repaint_after(Duration::from_millis(pause));
        }

        fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
            if !self.clicks.is_empty() {
                raw.events.push(self.clicks.remove(0));
                ctx.request_repaint();
            }
        }

        fn background(&self) -> egui::Color32 {
            self.app.background()
        }

        fn panel(&self) -> Option<Panel> {
            // Di luar layar, seperti jendela besarnya.
            self.app.panel().map(|panel| Panel { corner: pos2(-20000.0, -20000.0), ..panel })
        }

        fn without_panel(&mut self, why: String) {
            let _ = self.outcome.send(Err(format!("panelnya tidak bisa dibuka: {why}")));
        }

        fn rest(&mut self) {
            self.app.rest();
        }

        fn ui(&mut self, ui: &mut egui::Ui) {
            self.frames += 1;
            if self.first_frame.is_none() {
                self.first_frame = Some(times().1);
            }
            self.app.ui(ui);
        }
    }

    pub fn main() -> ExitCode {
        // Folder data sementara dengan volume 0, supaya pengaturan dan koleksi
        // pengguna tidak tersentuh dan tidak ada suara.
        let folder = std::env::temp_dir().join(format!("bftx-musik-ukur-{}", std::process::id()));
        let store = Store::at(folder.clone());
        let words: Vec<String> = std::env::args().skip(1).collect();
        let said = |word: &str| words.iter().any(|said| said == word);
        let settings = Settings {
            seen_version: Some("999.0.0".to_owned()),
            volume: 0.0,
            tray_hint_shown: true,
            check_updates: false,
            mini_look: if said("panel") { MiniLook::Top } else { MiniLook::Card },
            mini_lyrics: !said("judul"),
            ..Settings::default()
        };
        if let Err(err) = store.save_settings(&settings) {
            eprintln!("Folder data sementara tidak bisa ditulis: {err}");
            return ExitCode::FAILURE;
        }
        let outcome = check(store);
        let _ = std::fs::remove_dir_all(&folder);
        match outcome {
            Ok(lines) => {
                for line in lines {
                    println!("{line}");
                }
                ExitCode::SUCCESS
            }
            Err(problem) => {
                eprintln!("Gagal: {problem}");
                ExitCode::FAILURE
            }
        }
    }

    fn check(store: Store) -> Result<Vec<String>, String> {
        let mut options = bftx_musik_app::options_for(&store);
        // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
        options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
        let (outcome, outcomes) = mpsc::channel();
        window::run(options, move |ctx, _| {
            let app = App::with_store(ctx, store);
            app.player().set_volume(0.0);
            Box::new(Probe {
                app,
                stage: Stage::Opening,
                settled: None,
                first: None,
                entered: Instant::now(),
                started: Instant::now(),
                frames: 0,
                calm: 0,
                first_frame: None,
                home_loaded: None,
                clicks: Vec::new(),
                skipped: Vec::new(),
                lines: Vec::new(),
                done: false,
                outcome,
            })
        })
        .map_err(|err| format!("jendela tidak bisa dibuka: {err}"))?;
        outcomes.try_recv().unwrap_or_else(|_| Err("jendela tertutup sebelum pengukuran selesai".to_owned()))
    }
}
