//! Memeriksa jendela yang sebenarnya tanpa menampilkannya.
//!
//! Uji di `tests/` menggambar lewat pustaka uji, bukan lewat jendela. Program
//! ini membuka jendela aplikasi yang sebenarnya, dengan kartu grafis dan font
//! sistem komputer ini, tetapi di luar layar, tanpa mengambil fokus, dan tanpa
//! tombol di bilah tugas. Berandanya diambil dari YouTube Music, jadi butuh
//! internet. Setelah beranda dan sampul yang terlihat selesai dimuat, ia
//! menyimpan potret jendelanya ke `jendela-nyata.png`, lalu menutup sendiri.
//! Tidak ada lagu yang diputar. Pengaturan dan koleksi pengguna tidak dibaca
//! dan tidak ditulis: jendelanya memakai ukuran awal dan koleksi kosong.
//!
//! ```text
//! cargo run -p bftx-musik-app --example jendela -- <folder tujuan potret>
//! ```
//!
//! Dengan kata `aksara` di belakangnya, di bagian bawah jendela digambar
//! beberapa baris contoh aksara, dengan font yang sama seperti judul dan
//! keterangan lagu, supaya terlihat aksara mana yang bisa ditampilkan komputer
//! ini. Potretnya disimpan ke `jendela-aksara.png`.
//!
//! Dengan kata `mini`, setelah berandanya dimuat jendelanya dikecilkan
//! menjadi mini player dengan Ctrl+M, dipotret ke `jendela-mini.png`, lalu
//! dibesarkan lagi. Ukuran dan letak jendela di tiap tahap dicetak, dan jendela
//! besarnya harus kembali seperti semula.
//!
//! Dengan kata `panel`, mini playernya panel atas. Selain yang di atas, sifat
//! jendela panelnya diperiksa: tembus pandang, selalu di depan, tanpa tombol di
//! bilah tugas, dan tidak mengambil fokus. Potretnya `jendela-panel.png`.
//!
//! Dengan kata `layar`, panel atasnya dibuka di tempat aslinya di layar, dengan
//! lagu karangan yang sedang dijeda, lalu menuruti perintah dari masukan
//! standar, satu per baris: `tunjuk X Y` (titik di jendela panelnya), `pergi`,
//! `klik`, `tukar` (Ctrl+M), dan `keluar`. Tanpa perintah selama satu menit,
//! programnya menutup sendiri. Dengan kata `luar` di belakangnya, panelnya di
//! luar layar, dan tombol tutupnya menyembunyikannya ke baki.
//!
//! Di setiap pemeriksaan, alamat situsnya dibuka lewat egui dan harus sampai ke
//! pembuka peramban. Perambannya sendiri tidak dibuka.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use bftx_musik_app::store::{MiniLook, Session, Settings, Store};
use bftx_musik_app::view::Load;
use bftx_musik_app::window::{self, Frame, Panel, Program};
use bftx_musik_app::{App, browser, theme};
use bftx_musik_core::model::{Named, Song};
use egui::{Align2, Event, Key, Modifiers, OpenUrl, PointerButton, Rect, pos2};

/// Bingkai yang dilewatkan dulu, supaya font sistem sempat dimuat.
const WARM_UP_FRAMES: u32 = 12;
const WARM_UP_TIME: Duration = Duration::from_millis(1500);
/// Bingkai berturut-turut tanpa gambar yang masih ditunggu, sebelum potret
/// diambil.
const CALM_FRAMES: u32 = 10;
/// Kalau beranda atau sampulnya belum selesai setelah selama ini, potret
/// diambil apa adanya.
const PATIENCE: Duration = Duration::from_secs(20);
/// Batas waktu sampai potret harus sudah jadi.
const LIMIT: Duration = Duration::from_secs(40);

const SAMPLES: [&str; 5] = [
    "Latin beraksen: Beyonc\u{e9}, Sigur R\u{f3}s, M\u{f6}tley Cr\u{fc}e, \u{110}en V\u{e2}u, Fran\u{e7}oise, \u{15e}ebnem",
    "Jepang \u{65e5}\u{672c}\u{8a9e} \u{304b}\u{306a} \u{30ab}\u{30bf}\u{30ab}\u{30ca}   Korea \u{d55c}\u{ad6d}\u{c5b4}   Mandarin \u{4e2d}\u{6587}\u{6b4c}\u{66f2}",
    "Thai \u{e44}\u{e17}\u{e22}   Arab \u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}   Hindi \u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}   Rusia \u{420}\u{443}\u{441}\u{441}\u{43a}\u{438}\u{439}   Yunani \u{395}\u{3bb}\u{3bb}\u{3b7}\u{3bd}\u{3b9}\u{3ba}\u{3ac}",
    "Tanda: \u{2019} \u{201c} \u{201d} \u{2026} \u{b7} \u{266a} \u{2665} \u{2605} \u{2122} \u{a9} \u{20ac}",
    "Emoji: Hujan + Perasaan \u{1f327}\u{fe0f}\u{1f3b6}   Favorit selamanya! \u{1faf6}   \u{1f525} \u{2764}\u{fe0f} \u{2728} \u{1f3a7} \u{1f1ee}\u{1f1e9} \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
];

/// Halaman yang dibuka untuk diperiksa.
const PAGE: &str = "https://musik.bftx.site";

/// Lama menunggu jendela selesai berubah ukuran.
const RESIZE_TIME: Duration = Duration::from_millis(900);

/// Yang diperiksa.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Check {
    Window,
    /// Contoh aksara ikut digambar.
    Samples,
    /// Mini player dibuka lalu ditutup lagi.
    Mini,
    /// Seperti [`Check::Mini`], dengan panel atas.
    Panel,
    /// Panel atas di layar, yang menuruti perintah dari masukan standar.
    Screen,
}

impl Check {
    fn folds(self) -> bool {
        matches!(self, Check::Mini | Check::Panel)
    }
}

/// Tahap pemeriksaan mini player, dan sejak kapan.
#[derive(Clone, Copy)]
enum Stage {
    Big,
    Mini(Instant),
    BigAgain(Instant),
}

struct Probe {
    app: App,
    target: PathBuf,
    check: Check,
    stage: Stage,
    /// Tekan Ctrl+M pada bingkai berikutnya.
    press: bool,
    /// Kejadian dari perintah di masukan standar, dan perintahnya sendiri.
    events: Vec<Event>,
    orders: Option<Receiver<String>>,
    last_order: Instant,
    /// Panelnya dibuka di luar layar.
    away: bool,
    /// Ukuran dan letak jendela di tiap tahap, dan bisa tidaknya ditarik.
    sizes: Vec<String>,
    /// Jendela besar sebelum menjadi mini player.
    before: Option<(Rect, bool)>,
    started: Instant,
    frames: u32,
    /// Bingkai berturut-turut dengan beranda sudah dimuat dan tanpa gambar
    /// yang masih ditunggu.
    calm: u32,
    asked: bool,
    done: bool,
    adapter: Option<String>,
    shots: Receiver<Arc<egui::ColorImage>>,
    for_shots: Sender<Arc<egui::ColorImage>>,
    outcome: Sender<Result<String, String>>,
}

impl Probe {
    fn new(
        ctx: &egui::Context,
        target: PathBuf,
        check: Check,
        away: bool,
        outcome: Sender<Result<String, String>>,
    ) -> Probe {
        let (for_shots, shots) = mpsc::channel();
        let store = match check {
            Check::Panel => with_panel(&target, &[], false),
            Check::Screen => with_panel(&target, &made_up_songs(), away),
            _ => Store::nowhere(),
        };
        let orders = (check == Check::Screen).then(|| listen(ctx.clone()));
        Probe {
            app: App::with_store(ctx, store),
            target,
            check,
            stage: Stage::Big,
            press: false,
            events: Vec::new(),
            orders,
            last_order: Instant::now(),
            away,
            sizes: Vec::new(),
            before: None,
            started: Instant::now(),
            frames: 0,
            calm: 0,
            asked: false,
            done: false,
            adapter: None,
            shots,
            for_shots,
            outcome,
        }
    }

    fn write_picture(&self, image: &egui::ColorImage, scale: f32) -> Result<String, String> {
        let raw = image.as_raw();
        let (pixels, _) = raw.as_chunks::<4>();
        if pixels.iter().all(|pixel| Some(pixel) == pixels.first()) {
            return Err("potretnya kosong, semua piksel berwarna sama".to_owned());
        }
        let clear = pixels.iter().filter(|pixel| pixel[3] == 0).count();
        if (self.check == Check::Panel) != (clear > 0) {
            return Err(format!("{clear} dari {} piksel tembus pandang", pixels.len()));
        }

        std::fs::create_dir_all(&self.target).map_err(|err| format!("{}: {err}", self.target.display()))?;
        let name = match self.check {
            Check::Window => "jendela-nyata.png",
            Check::Samples => "jendela-aksara.png",
            Check::Mini => "jendela-mini.png",
            Check::Panel | Check::Screen => "jendela-panel.png",
        };
        let file = self.target.join(name);
        let (width, height) = (image.width() as u32, image.height() as u32);
        let picture = image::RgbaImage::from_raw(width, height, raw.to_vec())
            .ok_or_else(|| "ukuran potret tidak cocok dengan isinya".to_owned())?;
        picture.save(&file).map_err(|err| format!("{}: {err}", file.display()))?;

        let home = match self.app.home() {
            Load::Loading => "belum selesai dimuat".to_owned(),
            Load::Ready(shelves) => {
                let cards: usize = shelves.iter().map(|shelf| shelf.cards.len()).sum();
                format!("{} rak, {cards} kartu", shelves.len())
            }
            Load::Failed { detail, .. } => format!("gagal dimuat ({detail})"),
        };
        let (covers, bytes) = self.app.images().usage();
        Ok(format!(
            "Kartu grafis : {}\nBeranda      : {home}\nSampul       : {covers} gambar, {:.1} MB di memori, {} masih ditunggu\nKontrol media: {}\nIkon baki    : {}\nPotret       : {width} x {height} piksel, skala layar {scale}, {} bingkai dalam {} ms\nBerkas       : {}",
            self.adapter.as_deref().unwrap_or("tidak diketahui"),
            bytes as f64 / (1024.0 * 1024.0),
            self.app.images().waiting(),
            if self.app.media_attached() { "terdaftar di Windows" } else { "tidak terdaftar" },
            if self.app.tray().is_some() { "terpasang" } else { "tidak terpasang" },
            self.frames,
            self.started.elapsed().as_millis(),
            file.display(),
        ))
    }

    /// Mencatat ukuran dan letak jendela di tahap `stage`, dan bisa tidaknya
    /// ditarik.
    fn measure(&mut self, ctx: &egui::Context, frame: &Frame, stage: &str) -> Option<(Rect, bool)> {
        let (inner, outer) = ctx.input(|input| (input.viewport().inner_rect, input.viewport().outer_rect));
        let area = Rect::from_min_size(outer?.min, inner?.size());
        let stretches = stretches(frame.handle());
        self.sizes.push(format!(
            "{stage}: {} x {} di {}, {}, bisa ditarik: {stretches}, mini player: {}",
            area.width(),
            area.height(),
            area.left(),
            area.top(),
            self.app.is_mini()
        ));
        Some((area, stretches))
    }

    /// Menjalankan perintah dari masukan standar.
    fn obey(&mut self, ctx: &egui::Context) {
        const QUIET: Duration = Duration::from_secs(60);
        if self.frames == 3 {
            self.press = true;
            ctx.request_repaint();
        }
        let orders: Vec<String> = self.orders.iter().flat_map(Receiver::try_iter).collect();
        for order in orders {
            self.last_order = Instant::now();
            let words: Vec<&str> = order.split_whitespace().collect();
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            match words[..] {
                ["tunjuk", x, y] => {
                    let at = pos2(x.parse().unwrap_or_default(), y.parse().unwrap_or_default());
                    self.events.push(Event::PointerMoved(at));
                }
                ["klik"] => {
                    let at = ctx.input(|input| input.pointer.latest_pos()).unwrap_or_default();
                    self.events.extend([button(at, true), button(at, false)]);
                }
                ["pergi"] => self.events.push(Event::PointerGone),
                ["tukar"] => self.press = true,
                _ => return self.finish(ctx, Ok("Ditutup menurut perintah.".to_owned())),
            }
            println!("{order}: mini player {}", self.app.is_mini());
            ctx.request_repaint();
        }
        if self.last_order.elapsed() > QUIET {
            return self.finish(ctx, Ok("Ditutup karena tidak ada perintah.".to_owned()));
        }
        ctx.request_repaint_after(QUIET);
    }

    fn finish(&mut self, ctx: &egui::Context, outcome: Result<String, String>) {
        self.done = true;
        let _ = self.outcome.send(outcome);
        // Ditutup sungguhan, tidak disembunyikan ke baki.
        self.app.quit(ctx);
    }
}

impl Program for Probe {
    fn logic(&mut self, ctx: &egui::Context, frame: &Frame) {
        // Sama seperti aplikasinya: kontrol media, ikon baki, dan permintaan
        // menutup jendela.
        self.app.logic(ctx, frame);
        if self.done {
            return;
        }
        if self.adapter.is_none() {
            self.adapter = Some(frame.graphics().to_owned());
        }
        if self.check == Check::Screen {
            return self.obey(ctx);
        }

        if let Ok(image) = self.shots.try_recv() {
            let outcome = self.write_picture(&image, ctx.pixels_per_point());
            if self.check.folds() {
                match outcome {
                    Ok(report) => self.sizes.insert(0, report),
                    Err(problem) => return self.finish(ctx, Err(problem)),
                }
                let measured = self.measure(ctx, frame, "Kecil");
                if self.check == Check::Mini && measured.is_none_or(|(_, stretches)| stretches) {
                    return self.finish(ctx, Err("mini player masih bisa ditarik Windows ke tepi layar".to_owned()));
                }
                if self.check == Check::Panel {
                    match panel_window(frame.handle()) {
                        Ok(about) => self.sizes.push(about),
                        Err(problem) => return self.finish(ctx, Err(problem)),
                    }
                }
                self.press = true;
                self.stage = Stage::BigAgain(Instant::now());
                ctx.request_repaint();
            } else {
                self.finish(ctx, outcome);
            }
            return;
        }
        if let Stage::BigAgain(since) = self.stage {
            if since.elapsed() > RESIZE_TIME {
                let after = self.measure(ctx, frame, "Kembali");
                let report = self.sizes.join("\n");
                let gone = self.check == Check::Mini || panel_window(frame.handle()).is_err();
                let same = gone && after.is_some() && after == self.before;
                self.finish(
                    ctx,
                    if same {
                        Ok(report)
                    } else {
                        Err(format!("jendela besarnya tidak kembali seperti semula\n{report}"))
                    },
                );
            }
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        let waited = self.started.elapsed();
        if waited > LIMIT {
            let problem = format!("belum ada potret setelah {} detik dan {} bingkai", LIMIT.as_secs(), self.frames);
            self.finish(ctx, Err(problem));
            return;
        }

        let settled = !self.app.home().is_loading() && self.app.images().waiting() == 0;
        self.calm = if settled { self.calm + 1 } else { 0 };
        let warm = self.frames >= WARM_UP_FRAMES && waited >= WARM_UP_TIME;
        let ready = warm && (self.calm >= CALM_FRAMES || waited >= PATIENCE);
        let ready = match self.stage {
            Stage::Big if ready && self.check.folds() => {
                self.before = self.measure(ctx, frame, "Besar");
                self.press = true;
                self.stage = Stage::Mini(Instant::now());
                false
            }
            Stage::Mini(since) => since.elapsed() > RESIZE_TIME,
            _ => ready,
        };
        if !self.asked && ready {
            self.asked = true;
            let sender = self.for_shots.clone();
            let repaint = ctx.clone();
            ctx.request_screenshot(move |image| {
                let _ = sender.send(image);
                repaint.request_repaint();
            });
        }
        ctx.request_repaint_after(Duration::from_millis(50));
    }

    fn input(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        raw.events.append(&mut self.events);
        if std::mem::take(&mut self.press) {
            let (key, modifiers) = (Key::M, Modifiers::COMMAND);
            raw.events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        }
    }

    fn background(&self) -> egui::Color32 {
        self.app.background()
    }

    fn panel(&self) -> Option<Panel> {
        let panel = self.app.panel()?;
        Some(if self.away { Panel { corner: pos2(-20000.0, -20000.0), ..panel } } else { panel })
    }

    fn without_panel(&mut self, why: String) {
        let _ = self.outcome.send(Err(format!("panelnya tidak bisa dibuka: {why}")));
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        if self.frames == 0 {
            ui.ctx().open_url(OpenUrl::new_tab(PAGE));
        }
        self.frames += 1;
        self.app.ui(ui);
        if self.check != Check::Samples {
            return;
        }

        let window = ui.ctx().content_rect();
        let top = window.bottom() - 24.0 - SAMPLES.len() as f32 * 46.0;
        let painter = ui.painter();
        painter.rect_filled(Rect::from_min_max(pos2(window.left(), top - 16.0), window.max), 0, theme::bg());
        let mut y = top;
        for sample in SAMPLES {
            painter.text(pos2(40.0, y), Align2::LEFT_TOP, sample, theme::semibold(15.0), theme::text());
            painter.text(pos2(40.0, y + 21.0), Align2::LEFT_TOP, sample, theme::regular(13.0), theme::muted());
            y += 46.0;
        }
    }
}

/// Perintah dari masukan standar, sebaris demi sebaris.
fn listen(ctx: egui::Context) -> Receiver<String> {
    let (orders, heard) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if orders.send(line).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    heard
}

fn made_up_songs() -> Vec<Song> {
    let songs = [("Lampu Kota", "Rana"), ("Laut Tenang", "Dua Arah")];
    let made = songs.map(|(title, artist)| Song {
        video_id: format!("karangan-{title}"),
        title: title.to_owned(),
        artists: vec![Named { name: artist.to_owned(), browse_id: None }],
        album: None,
        duration_secs: Some(197),
        thumbnail: None,
        explicit: false,
    });
    made.into()
}

/// Data di `folder` dengan antrean `songs`, dan panel atas sebagai mini player.
fn with_panel(folder: &std::path::Path, songs: &[Song], close_to_tray: bool) -> Store {
    let store = Store::at(folder.join("data"));
    let settings = Settings {
        seen_version: Some("999.0.0".to_owned()),
        mini_look: MiniLook::Top,
        volume: 0.0,
        close_to_tray,
        tray_hint_shown: true,
        start_menu: Some(false),
        ..Settings::default()
    };
    let _ = store.save_settings(&settings);
    if let Some(session) = Session::of(songs, 0, Duration::from_secs(42)) {
        let _ = store.save_session(&session);
    }
    store
}

/// Memeriksa sifat jendela panelnya, dan jendela besar `big` yang harus
/// tersembunyi selama itu.
#[cfg(windows)]
fn panel_window(big: isize) -> Result<String, String> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::GetWindowRgnBox;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongW, GetWindowThreadProcessId,
        IsWindowVisible, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST,
    };
    use windows::core::w;

    // Aman: hanya bertanya soal jendela-jendela proses ini sendiri.
    unsafe {
        let mut window = None;
        while let Ok(found) = FindWindowExW(None, window, w!("BFTX Musik Panel"), None) {
            let mut owner = 0;
            GetWindowThreadProcessId(found, Some(&mut owner));
            window = Some(found);
            if owner != GetCurrentProcessId() || !IsWindowVisible(found).as_bool() {
                continue;
            }
            let style = GetWindowLongW(found, GWL_STYLE) as u32;
            let extra = GetWindowLongW(found, GWL_EXSTYLE) as u32;
            let wanted = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
            if extra & wanted.0 != wanted.0 || extra & WS_EX_APPWINDOW.0 != 0 || style & WS_CAPTION.0 == WS_CAPTION.0 {
                return Err(format!("gaya panelnya {style:08x} dan {extra:08x}"));
            }
            if GetForegroundWindow() == found {
                return Err("panelnya mengambil fokus".to_owned());
            }
            if IsWindowVisible(HWND(big as *mut _)).as_bool() {
                return Err("jendela besarnya masih tampil".to_owned());
            }
            let mut area = RECT::default();
            GetWindowRgnBox(found, &mut area);
            return Ok(format!(
                "Panel: gaya {style:08x} dan {extra:08x}, menerima klik di {}, {} sampai {}, {}",
                area.left, area.top, area.right, area.bottom
            ));
        }
        Err("jendela panelnya tidak ada".to_owned())
    }
}

#[cfg(not(windows))]
fn panel_window(_big: isize) -> Result<String, String> {
    Err("panelnya hanya ada di Windows".to_owned())
}

/// Windows boleh melebarkan jendelanya: tepinya bisa ditarik, atau
/// jendelanya bisa dibesarkan.
#[cfg(windows)]
fn stretches(window: isize) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, WS_MAXIMIZEBOX, WS_SIZEBOX};
    // Aman: hanya membaca sifat jendela ini sendiri.
    let style = unsafe { GetWindowLongW(HWND(window as *mut _), GWL_STYLE) } as u32;
    style & (WS_SIZEBOX | WS_MAXIMIZEBOX).0 != 0
}

#[cfg(not(windows))]
fn stretches(_window: isize) -> bool {
    false
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let Some(target) = arguments.next().map(PathBuf::from) else {
        eprintln!(
            "Pemakaian: cargo run -p bftx-musik-app --example jendela -- <folder tujuan potret> [aksara|mini|panel|layar [luar]]"
        );
        return ExitCode::from(2);
    };
    let check = match arguments.next() {
        Some(word) if word == "aksara" => Check::Samples,
        Some(word) if word == "mini" => Check::Mini,
        Some(word) if word == "panel" => Check::Panel,
        Some(word) if word == "layar" => Check::Screen,
        _ => Check::Window,
    };
    let away = check != Check::Screen || arguments.next().is_some_and(|word| word == "luar");

    let mut options = bftx_musik_app::options_for(&Store::nowhere());
    // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
    options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);

    let pages = target.join("jendela-tautan.txt");
    let _ = std::fs::create_dir_all(&target);
    let _ = std::fs::remove_file(&pages);
    // Aman: belum ada utas lain yang membaca variabel lingkungan.
    unsafe { std::env::set_var(browser::ENV_FILE, &pages) };

    let (outcome, outcomes) = mpsc::channel();
    if let Err(err) = window::run(options, move |ctx, _| Box::new(Probe::new(ctx, target, check, away, outcome))) {
        eprintln!("Jendela tidak bisa dibuka: {err}");
        return ExitCode::FAILURE;
    }
    let opened = std::fs::read_to_string(&pages).unwrap_or_default();
    if opened.trim() != PAGE {
        eprintln!("Gagal: halaman yang dibuka \"{}\", bukan {PAGE}", opened.trim());
        return ExitCode::FAILURE;
    }

    match outcomes.try_recv() {
        Ok(Ok(report)) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Ok(Err(problem)) => {
            eprintln!("Gagal: {problem}");
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!("Jendela tertutup sebelum potretnya diambil.");
            ExitCode::FAILURE
        }
    }
}
