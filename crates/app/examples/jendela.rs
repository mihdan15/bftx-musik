//! Memeriksa jendela yang sebenarnya tanpa menampilkannya.
//!
//! Uji di `tests/` menggambar lewat pustaka uji, bukan lewat jendela. Program
//! ini membuka jendela aplikasi yang sebenarnya, dengan kartu grafis dan font
//! sistem komputer ini, tetapi di luar layar, tanpa mengambil fokus, dan tanpa
//! tombol di bilah tugas. Setelah beberapa bingkai ia menyimpan potret
//! jendelanya ke `jendela-nyata.png`, lalu menutup sendiri. Tidak ada lagu
//! yang dicari atau diputar.
//!
//! ```text
//! cargo run -p bftx-musik-app --example jendela -- <folder tujuan potret>
//! ```
//!
//! Di bawah tampilan aplikasi digambar beberapa baris contoh aksara, dengan
//! font yang sama seperti judul dan keterangan lagu, supaya terlihat aksara
//! mana yang bisa ditampilkan komputer ini.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use bftx_musik_app::{App, NAME, theme};
use eframe::egui::{self, Align2, pos2};

/// Bingkai yang dilewatkan dulu, supaya font sistem sempat dimuat.
const WARM_UP_FRAMES: u32 = 12;
const WARM_UP_TIME: Duration = Duration::from_millis(1500);
/// Batas waktu sampai potret harus sudah jadi.
const LIMIT: Duration = Duration::from_secs(30);

const SAMPLES: [&str; 4] = [
    "Latin beraksen: Beyonc\u{e9}, Sigur R\u{f3}s, M\u{f6}tley Cr\u{fc}e, \u{110}en V\u{e2}u, Fran\u{e7}oise, \u{15e}ebnem",
    "Jepang \u{65e5}\u{672c}\u{8a9e} \u{304b}\u{306a} \u{30ab}\u{30bf}\u{30ab}\u{30ca}   Korea \u{d55c}\u{ad6d}\u{c5b4}   Mandarin \u{4e2d}\u{6587}\u{6b4c}\u{66f2}",
    "Thai \u{e44}\u{e17}\u{e22}   Arab \u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}   Hindi \u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}   Rusia \u{420}\u{443}\u{441}\u{441}\u{43a}\u{438}\u{439}   Yunani \u{395}\u{3bb}\u{3bb}\u{3b7}\u{3bd}\u{3b9}\u{3ba}\u{3ac}",
    "Tanda: \u{2019} \u{201c} \u{201d} \u{2026} \u{b7} \u{266a} \u{2665} \u{2605} \u{2122} \u{a9} \u{20ac}",
];

struct Probe {
    app: App,
    target: PathBuf,
    started: Instant,
    frames: u32,
    asked: bool,
    done: bool,
    adapter: Option<String>,
    shots: Receiver<Arc<egui::ColorImage>>,
    for_shots: Sender<Arc<egui::ColorImage>>,
    outcome: Sender<Result<String, String>>,
}

impl Probe {
    fn new(ctx: &egui::Context, target: PathBuf, outcome: Sender<Result<String, String>>) -> Probe {
        let (for_shots, shots) = mpsc::channel();
        Probe {
            app: App::new(ctx),
            target,
            started: Instant::now(),
            frames: 0,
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
        let file = self.target.join("jendela-nyata.png");
        let (width, height) = (image.width() as u32, image.height() as u32);
        let picture = image::RgbaImage::from_raw(width, height, raw.to_vec())
            .ok_or_else(|| "ukuran potret tidak cocok dengan isinya".to_owned())?;
        picture.save(&file).map_err(|err| format!("{}: {err}", file.display()))?;

        Ok(format!(
            "Kartu grafis : {}\nPotret       : {width} x {height} piksel, skala layar {scale}, {} bingkai dalam {} ms\nBerkas       : {}",
            self.adapter.as_deref().unwrap_or("tidak diketahui"),
            self.frames,
            self.started.elapsed().as_millis(),
            file.display(),
        ))
    }

    fn finish(&mut self, ctx: &egui::Context, outcome: Result<String, String>) {
        self.done = true;
        let _ = self.outcome.send(outcome);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

impl eframe::App for Probe {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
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
            self.finish(ctx, outcome);
            return;
        }
        if self.started.elapsed() > LIMIT {
            let problem = format!("belum ada potret setelah {} detik dan {} bingkai", LIMIT.as_secs(), self.frames);
            self.finish(ctx, Err(problem));
            return;
        }

        if !self.asked && self.frames >= WARM_UP_FRAMES && self.started.elapsed() >= WARM_UP_TIME {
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

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frames += 1;
        self.app.frame(ui);

        let painter = ui.painter();
        let bottom = ui.ctx().content_rect().bottom();
        let mut y = bottom - 24.0 - SAMPLES.len() as f32 * 46.0;
        for sample in SAMPLES {
            painter.text(pos2(40.0, y), Align2::LEFT_TOP, sample, theme::semibold(15.0), theme::NAVY);
            painter.text(pos2(40.0, y + 21.0), Align2::LEFT_TOP, sample, theme::regular(13.0), theme::MUTED);
            y += 46.0;
        }
    }
}

fn main() -> ExitCode {
    let Some(target) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Pemakaian: cargo run -p bftx-musik-app --example jendela -- <folder tujuan potret>");
        return ExitCode::from(2);
    };

    let mut options = bftx_musik_app::options();
    // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
    options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);

    let (outcome, outcomes) = mpsc::channel();
    let run = eframe::run_native(
        NAME,
        options,
        Box::new(move |creation| Ok(Box::new(Probe::new(&creation.egui_ctx, target, outcome)))),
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
