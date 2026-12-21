//! Jendela aplikasi BFTX Musik.
//!
//! [`view`] menggambar jendela dari keadaan yang diberikan. [`App`]
//! menyambungkannya ke mesin: pencarian berjalan di utas sendiri, dan lagu
//! diputar oleh pengendali pemutar di mesin.

pub mod theme;
pub mod view;
mod widgets;

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use bftx_musik_core::model::Song;
use bftx_musik_core::player::Player;
use bftx_musik_core::{Engine, Error};
use eframe::egui;

use crate::view::{Action, Results, ViewState};

/// Nama aplikasi, dipakai untuk judul jendela.
pub const NAME: &str = "BFTX Musik";

/// Pengaturan jendela aplikasi.
pub fn options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(NAME)
            .with_inner_size([1000.0, 680.0])
            .with_min_inner_size([720.0, 480.0]),
        ..Default::default()
    }
}

/// Membuka jendela dan menjalankan aplikasi sampai jendelanya ditutup.
pub fn run() -> eframe::Result {
    eframe::run_native(NAME, options(), Box::new(|creation| Ok(Box::new(App::new(&creation.egui_ctx)))))
}

/// Hasil satu pencarian dari utas pencari.
struct Searched {
    /// Nomor urut pencarian, untuk membuang hasil pencarian yang sudah disusul.
    id: u64,
    query: String,
    outcome: Result<Vec<Song>, Error>,
}

pub struct App {
    engine: Arc<Engine>,
    player: Player,
    view: ViewState,
    results: Results,
    /// Nomor urut pencarian terakhir.
    search_id: u64,
    searched: Receiver<Searched>,
    for_searches: Sender<Searched>,
    ctx: egui::Context,
}

impl App {
    pub fn new(ctx: &egui::Context) -> App {
        theme::install(ctx);
        let engine = Arc::new(Engine::new());
        let repaint = ctx.clone();
        let player = Player::for_engine(Arc::clone(&engine), move || repaint.request_repaint());
        let (for_searches, searched) = mpsc::channel();
        App {
            engine,
            player,
            view: ViewState::default(),
            results: Results::None,
            search_id: 0,
            searched,
            for_searches,
            ctx: ctx.clone(),
        }
    }

    pub fn player(&self) -> &Player {
        &self.player
    }

    pub fn results(&self) -> &Results {
        &self.results
    }

    /// Menggambar satu bingkai dan menjalankan apa yang diminta pengguna.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        self.collect_searches();
        let snapshot = self.player.snapshot();
        for action in view::draw(ui, &mut self.view, &self.results, &snapshot) {
            self.apply(action);
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Search(query) => self.search(query),
            Action::Play(index) => {
                if let Results::Found { songs, .. } = &self.results {
                    self.player.play(songs.clone(), index);
                }
            }
            Action::TogglePause => self.player.toggle_pause(),
            Action::Next => self.player.next(),
            Action::Previous => self.player.previous(),
            Action::Seek(position) => self.player.seek(position),
            Action::SetVolume(volume) => self.player.set_volume(volume),
        }
    }

    /// Mencari di utas sendiri, supaya jendela tidak menunggu jaringan.
    fn search(&mut self, query: String) {
        self.search_id += 1;
        let id = self.search_id;
        self.results = Results::Searching { query: query.clone() };

        let engine = Arc::clone(&self.engine);
        let sender = self.for_searches.clone();
        let ctx = self.ctx.clone();
        let spawned = thread::Builder::new().name("bftx-musik-cari".to_owned()).spawn(move || {
            let outcome = engine.search_songs(&query);
            let _ = sender.send(Searched { id, query, outcome });
            ctx.request_repaint();
        });
        if let Err(err) = spawned {
            self.results = Results::Failed { offline: false, detail: err.to_string() };
        }
    }

    /// Mengambil hasil pencarian yang sudah selesai.
    fn collect_searches(&mut self) {
        for searched in self.searched.try_iter() {
            if searched.id != self.search_id {
                continue;
            }
            self.results = match searched.outcome {
                Ok(songs) => Results::Found { query: searched.query, songs },
                Err(err) => {
                    Results::Failed { offline: matches!(err, Error::Network(_)), detail: err.to_string() }
                }
            };
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}
