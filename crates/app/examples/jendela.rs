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
//! dibesarkan lagi. Ukuran dan letak jendela di tiap tahap dicetak.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use bftx_musik_app::store::Store;
use bftx_musik_app::view::Load;
use bftx_musik_app::{App, NAME, theme};
use eframe::egui::{self, Align2, Event, Key, Modifiers, Rect, pos2};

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
    /// Ukuran dan letak jendela di tiap tahap.
    sizes: Vec<String>,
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
    fn new(ctx: &egui::Context, target: PathBuf, check: Check, outcome: Sender<Result<String, String>>) -> Probe {
        let (for_shots, shots) = mpsc::channel();
        Probe {
            app: App::with_store(ctx, Store::nowhere()),
            target,
            check,
            stage: Stage::Big,
            press: false,
            sizes: Vec::new(),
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

        std::fs::create_dir_all(&self.target).map_err(|err| format!("{}: {err}", self.target.display()))?;
        let name = match self.check {
            Check::Window => "jendela-nyata.png",
            Check::Samples => "jendela-aksara.png",
            Check::Mini => "jendela-mini.png",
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

    /// Mencatat ukuran dan letak jendela di tahap `stage`.
    fn measure(&mut self, ctx: &egui::Context, stage: &str) {
        let (inner, outer) = ctx.input(|input| (input.viewport().inner_rect, input.viewport().outer_rect));
        let size =
            inner.map_or("tidak diketahui".to_owned(), |inner| format!("{} x {}", inner.width(), inner.height()));
        let place = outer.map_or("tidak diketahui".to_owned(), |outer| format!("{}, {}", outer.left(), outer.top()));
        self.sizes.push(format!("{stage}: {size} di {place}, mini player: {}", self.app.is_mini()));
    }

    fn finish(&mut self, ctx: &egui::Context, outcome: Result<String, String>) {
        self.done = true;
        let _ = self.outcome.send(outcome);
        // Ditutup sungguhan, tidak disembunyikan ke baki.
        self.app.quit(ctx);
    }
}

impl eframe::App for Probe {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Sama seperti aplikasinya: kontrol media, ikon baki, dan permintaan
        // menutup jendela.
        eframe::App::logic(&mut self.app, ctx, frame);
        if self.done {
            return;
        }
        if self.adapter.is_none() {
            self.adapter = frame.wgpu_render_state().map(|state| {
                let info = state.adapter.get_info();
                format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type)
            });
        }

        if let Ok(image) = self.shots.try_recv() {
            let outcome = self.write_picture(&image, ctx.pixels_per_point());
            if self.check == Check::Mini {
                match outcome {
                    Ok(report) => self.sizes.insert(0, report),
                    Err(problem) => return self.finish(ctx, Err(problem)),
                }
                self.measure(ctx, "Kecil");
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
                self.measure(ctx, "Kembali");
                self.finish(ctx, Ok(self.sizes.join("\n")));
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
            Stage::Big if ready && self.check == Check::Mini => {
                self.measure(ctx, "Besar");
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

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if std::mem::take(&mut self.press) {
            let (key, modifiers) = (Key::M, Modifiers::COMMAND);
            raw.events.push(Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers });
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frames += 1;
        eframe::App::ui(&mut self.app, ui, frame);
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

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let Some(target) = arguments.next().map(PathBuf::from) else {
        eprintln!("Pemakaian: cargo run -p bftx-musik-app --example jendela -- <folder tujuan potret> [aksara|mini]");
        return ExitCode::from(2);
    };
    let check = match arguments.next() {
        Some(word) if word == "aksara" => Check::Samples,
        Some(word) if word == "mini" => Check::Mini,
        _ => Check::Window,
    };

    let mut options = bftx_musik_app::options_for(&Store::nowhere());
    // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
    options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);

    let (outcome, outcomes) = mpsc::channel();
    let run = eframe::run_native(
        NAME,
        options,
        Box::new(move |creation| Ok(Box::new(Probe::new(&creation.egui_ctx, target, check, outcome)))),
    );
    if let Err(err) = run {
        eprintln!("Jendela tidak bisa dibuka: {err}");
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
