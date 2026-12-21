//! Uji tampilan tanpa membuka jendela. Keadaannya dibuat di sini, jadi tidak
//! ada jaringan dan tidak ada suara.
//!
//! Uji `potret` menggambar tiap keadaan ke berkas PNG untuk dilihat mata. Ia
//! butuh penggambar wgpu, jadi tidak ikut `cargo test` biasa:
//!
//! ```text
//! BFTX_MUSIK_POTRET=/folder/tujuan cargo test -p bftx-musik-app --test tampilan -- --ignored
//! ```

use std::path::PathBuf;
use std::time::Duration;

use bftx_musik_app::theme;
use bftx_musik_app::view::{self, Action, Results, ViewState};
use bftx_musik_core::model::{Named, Song};
use bftx_musik_core::player::{Snapshot, Status, Trouble, TroubleKind};
use eframe::egui::{self, Key, Pos2, Rect, Role, Theme, Vec2, vec2};
use egui_kittest::{Harness, HarnessBuilder};
use egui_kittest::kittest::Queryable as _;

const WINDOW: Vec2 = vec2(1000.0, 680.0);
const SMALLEST: Vec2 = vec2(720.0, 480.0);

struct Scene {
    state: ViewState,
    results: Results,
    player: Snapshot,
    /// Semua yang diminta pengguna sejak adegan dibuat.
    actions: Vec<Action>,
}

fn scene(results: Results, player: Snapshot) -> Scene {
    Scene { state: ViewState::default(), results, player, actions: Vec::new() }
}

fn named(name: &str) -> Named {
    Named { name: name.to_owned(), browse_id: None }
}

fn song(id: &str, title: &str, artist: &str, album: Option<&str>, seconds: u32) -> Song {
    Song {
        video_id: id.to_owned(),
        title: title.to_owned(),
        artists: vec![named(artist)],
        album: album.map(named),
        duration_secs: Some(seconds),
        thumbnail: None,
        explicit: false,
    }
}

/// Judul dan nama karangan, supaya uji tidak bergantung pada lagu sungguhan.
fn songs() -> Vec<Song> {
    vec![
        song("aaaaaaaaaa1", "Pagi di Teras", "Senja Kala", Some("Rumah Kayu"), 201),
        song("aaaaaaaaaa2", "Jalan Pulang", "Senja Kala", Some("Jalan Pulang"), 243),
        song(
            "aaaaaaaaaa3",
            "Catatan Panjang Tentang Hujan yang Turun Sepanjang Sore di Kota Kecil Tepi Laut Itu",
            "Orkes Lampu Jalan, Biduan Stasiun, Paduan Suara Kampung Seberang",
            Some("Rekaman Langsung dari Gedung Kesenian, Malam Kedua"),
            4521,
        ),
        song("aaaaaaaaaa4", "Sebentar", "Rana", None, 61),
        song("aaaaaaaaaa5", "Lampu Kota", "Rana", Some("Lampu Kota"), 188),
        song("aaaaaaaaaa6", "Titik Temu", "Dua Arah", Some("Persimpangan"), 214),
        song("aaaaaaaaaa7", "Laut Tenang", "Dua Arah", Some("Persimpangan"), 305),
        song("aaaaaaaaaa8", "Surat Kecil", "Mira Santika", Some("Surat-Surat"), 176),
        song("aaaaaaaaaa9", "Menunggu Kereta", "Mira Santika", Some("Surat-Surat"), 229),
        song("aaaaaaaaa10", "Halaman Belakang", "Kebun Bunyi", Some("Musim Kemarau"), 251),
        song("aaaaaaaaa11", "Hari Ketujuh", "Kebun Bunyi", Some("Musim Kemarau"), 199),
    ]
}

fn found() -> Results {
    Results::Found { query: "senja".to_owned(), songs: songs() }
}

/// Pemutar yang sedang menjalankan lagu ke-`index` dari [`songs`].
fn playing(index: usize) -> Snapshot {
    let queue = songs();
    Snapshot {
        status: Status::Playing,
        song: Some(queue[index].clone()),
        index,
        queue_len: queue.len(),
        position: Duration::from_secs(42),
        duration: Some(Duration::from_millis(196_560)),
        downloaded: 0.8,
        volume: 0.7,
        trouble: None,
    }
}

/// Adegan dijalankan sebagai aplikasi eframe, supaya isi jendelanya sama persis
/// dengan jendela sungguhan: tanpa tepi tambahan dari alat uji.
impl eframe::App for Scene {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let actions = view::draw(ui, &mut self.state, &self.results, &self.player);
        self.actions.extend(actions);
    }
}

fn builder(size: Vec2) -> HarnessBuilder<Scene> {
    Harness::builder().with_size(size).with_theme(Theme::Light)
}

fn harness_sized(scene: Scene, size: Vec2) -> Harness<'static, Scene> {
    builder(size).build_eframe(|creation| {
        theme::install(&creation.egui_ctx);
        scene
    })
}

fn harness(scene: Scene) -> Harness<'static, Scene> {
    harness_sized(scene, WINDOW)
}

/// Mengambil semua permintaan yang terkumpul dan mengosongkannya.
fn taken(harness: &mut Harness<'_, Scene>) -> Vec<Action> {
    std::mem::take(&mut harness.state_mut().actions)
}

#[test]
fn empty_window_says_how_to_search() {
    let mut harness = harness(scene(Results::None, Snapshot::default()));
    harness.run();
    harness.get_by_label("Ketik judul lagu atau nama penyanyi, lalu tekan Enter.");
    harness.get_by_label("BFTX Musik");
    assert!(harness.query_by_label("Putar").is_none(), "panel pemutar belum ada sebelum ada lagu");
    assert!(harness.get_by_role(Role::TextInput).is_focused(), "kolom pencarian langsung siap diketik");
}

#[test]
fn enter_and_button_ask_for_a_search() {
    let mut harness = harness(scene(Results::None, Snapshot::default()));
    harness.run();

    // Kolom kosong atau berisi spasi tidak mencari apa-apa.
    harness.get_by_label("Cari").click();
    harness.run();
    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text("   ");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(taken(&mut harness), []);

    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness.get_by_role(Role::TextInput).type_text("senja kala ");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Search("senja kala".to_owned())]);

    harness.get_by_label("Cari").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Search("senja kala".to_owned())]);
}

#[test]
fn search_states_are_explained() {
    let mut searching = harness(scene(Results::Searching { query: "senja".to_owned() }, Snapshot::default()));
    searching.step();
    searching.get_by_label("Mencari \"senja\"");

    let none = Results::Found { query: "qqqq".to_owned(), songs: Vec::new() };
    let mut none = harness(scene(none, Snapshot::default()));
    none.run();
    none.get_by_label("Tidak ada lagu untuk \"qqqq\".");

    let offline = Results::Failed { offline: true, detail: "jaringan gagal: tidak ada sambungan".to_owned() };
    let mut offline = harness(scene(offline, Snapshot::default()));
    offline.run();
    offline.get_by_label("Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu cari lagi.");
    offline.get_by_label("jaringan gagal: tidak ada sambungan");

    let broken = Results::Failed { offline: false, detail: "server menjawab 500 untuk pencarian".to_owned() };
    let mut broken = harness(scene(broken, Snapshot::default()));
    broken.run();
    broken.get_by_label("Pencarian gagal.");
    broken.get_by_label("server menjawab 500 untuk pencarian");
}

#[test]
fn clicking_a_row_plays_that_song() {
    let mut harness = harness(scene(found(), Snapshot::default()));
    harness.run();

    // Klik pada barisnya.
    harness.get_by_label("Jalan Pulang, Senja Kala").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Play(1)]);

    // Klik tepat pada teks judul dan teks panjang lagu juga sampai ke barisnya.
    harness.get_by_label("Sebentar").click();
    harness.run();
    harness.get_by_label("1:01").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Play(3), Action::Play(3)]);

    // Lewat papan ketik.
    harness.get_by_label("Pagi di Teras, Senja Kala").focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Play(0)]);

    // Baris yang panjang tetap satu baris dan menampilkan penyanyi, album, dan panjangnya.
    harness.get_by_label("Senja Kala \u{00B7} Rumah Kayu");
    harness.get_by_label("1:15:21");
    harness.get_by_label("Rana");
}

#[test]
fn player_buttons_send_their_commands() {
    let mut harness = harness(scene(found(), playing(1)));
    harness.run();
    harness.get_by_label("Jeda").click();
    harness.run();
    harness.get_by_label("Lagu berikutnya").click();
    harness.run();
    harness.get_by_label("Lagu sebelumnya").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::TogglePause, Action::Next, Action::Previous]);

    // Lagu yang sedang dipilih ditandai, jadi nomornya tidak ditampilkan.
    assert!(harness.query_by_label("2").is_none());
    harness.get_by_label("1");
    // Waktu berjalan dan panjang lagu.
    harness.get_by_label("0:42");
    harness.get_by_label("3:17");

    // Dijeda atau diam: tombolnya menjadi Putar.
    for status in [Status::Paused, Status::Idle] {
        harness.state_mut().player.status = status;
        harness.run();
        harness.get_by_label("Putar").click();
        harness.run();
        assert_eq!(taken(&mut harness), [Action::TogglePause]);
    }

    // Lagu terakhir tidak punya lagu berikutnya.
    harness.state_mut().player = playing(songs().len() - 1);
    harness.run();
    harness.get_by_label("Lagu berikutnya").click();
    harness.run();
    assert_eq!(taken(&mut harness), []);

    // Lagu pertama yang sedang berjalan tetap bisa diulang dari awal.
    harness.state_mut().player = playing(0);
    harness.run();
    harness.get_by_label("Lagu sebelumnya").click();
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Previous]);
}

#[test]
fn loading_song_cannot_be_paused_or_sought() {
    let mut player = playing(0);
    player.status = Status::Loading;
    player.position = Duration::ZERO;
    player.duration = Some(Duration::from_secs(197));
    player.downloaded = 0.0;
    let mut harness = harness(scene(found(), player));
    harness.step();
    harness.get_by_role_and_label(Role::Button, "Memuat lagu").click();
    harness.step();
    harness.get_by_label("Posisi lagu").click();
    harness.step();
    harness.step();
    assert_eq!(taken(&mut harness), []);
}

#[test]
fn position_bar_seeks() {
    let mut harness = harness(scene(found(), playing(0)));
    harness.run();
    let total = Duration::from_millis(196_560);

    // Klik di tengah batang melompat ke tengah lagu.
    harness.get_by_label("Posisi lagu").click();
    harness.step();
    let actions = taken(&mut harness);
    let [Action::Seek(target)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!(target.abs_diff(total / 2) < Duration::from_secs(1), "lompat ke {target:?}");
    // Waktu yang ditampilkan langsung mengikuti, sebelum pemutar melapor.
    harness.get_by_label("1:38");

    // Panah kanan dan kiri melangkah lima detik dari posisi yang dilaporkan.
    harness.state_mut().player.position = Duration::from_secs(100);
    harness.run();
    harness.get_by_label("Posisi lagu").focus();
    harness.run();
    harness.key_press(Key::ArrowRight);
    harness.run();
    let actions = taken(&mut harness);
    let [Action::Seek(target)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!(target.abs_diff(Duration::from_secs(105)) < Duration::from_millis(50), "lompat ke {target:?}");

    harness.state_mut().player.position = Duration::from_secs(2);
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    assert_eq!(taken(&mut harness), [Action::Seek(Duration::ZERO)]);
    assert!(harness.get_by_label("Posisi lagu").is_focused(), "panah tidak memindahkan fokus");
}

#[test]
fn volume_bar_sets_volume() {
    let mut harness = harness(scene(found(), playing(0)));
    harness.run();
    harness.get_by_label("Volume").click();
    harness.run();
    let actions = taken(&mut harness);
    let [Action::SetVolume(volume)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!((volume - 0.5).abs() < 0.02, "volume {volume}");

    harness.get_by_label("Volume").focus();
    harness.run();
    harness.key_press(Key::ArrowLeft);
    harness.run();
    let actions = taken(&mut harness);
    let [Action::SetVolume(volume)] = actions[..] else { panic!("yang diminta: {actions:?}") };
    assert!((volume - 0.65).abs() < 0.001, "volume {volume}");
}

#[test]
fn trouble_replaces_the_artist_line() {
    let cases = [
        (TroubleKind::Load, "Lagu ini tidak bisa diputar."),
        (TroubleKind::Cut, "Lagu berhenti sebelum selesai."),
        (TroubleKind::Device, "Perangkat suara tidak bisa dibuka."),
    ];
    for (kind, headline) in cases {
        let mut player = playing(3);
        player.status = Status::Idle;
        player.trouble = Some(Trouble { kind, detail: "server menjawab 403 untuk berkas audio".to_owned() });
        let mut harness = harness(scene(Results::None, player));
        harness.run();
        harness.get_by_label(headline);
        harness.get_by_label("Sebentar");
        harness.get_by_label("Putar");
    }
}

#[test]
fn smallest_window_keeps_every_control() {
    let mut harness = harness_sized(scene(found(), playing(2)), SMALLEST);
    harness.run();
    let window = Rect::from_min_size(Pos2::ZERO, SMALLEST);
    for label in ["Cari", "Lagu sebelumnya", "Jeda", "Lagu berikutnya", "Posisi lagu", "Volume", "0:42", "3:17"] {
        let rect = harness.get_by_label(label).rect();
        assert!(window.contains_rect(rect), "{label} keluar dari jendela: {rect:?}");
        assert!(rect.width() >= 20.0, "{label} terlalu sempit: {rect:?}");
    }
}

/// Menggambar tiap keadaan ke PNG.
#[test]
#[ignore = "butuh penggambar wgpu dan folder tujuan di BFTX_MUSIK_POTRET"]
fn potret() {
    let folder = PathBuf::from(std::env::var("BFTX_MUSIK_POTRET").expect("isi BFTX_MUSIK_POTRET dengan folder tujuan"));
    std::fs::create_dir_all(&folder).expect("folder tujuan bisa dibuat");

    let mut loading = playing(4);
    loading.status = Status::Loading;
    loading.position = Duration::ZERO;
    loading.downloaded = 0.0;
    let mut cut = playing(3);
    cut.status = Status::Idle;
    cut.position = Duration::from_secs(40);
    cut.downloaded = 0.2;
    cut.trouble =
        Some(Trouble { kind: TroubleKind::Cut, detail: "server menjawab 403 untuk berkas audio".to_owned() });
    let mut paused_long = playing(2);
    paused_long.status = Status::Paused;
    paused_long.position = Duration::from_secs(3723);
    paused_long.duration = Some(Duration::from_secs(4521));
    paused_long.volume = 0.0;
    let offline = Results::Failed { offline: true, detail: "jaringan gagal: tidak ada sambungan".to_owned() };

    let scenes: [(&str, Vec2, Results, Snapshot); 7] = [
        ("01-kosong", WINDOW, Results::None, Snapshot::default()),
        ("02-mencari", WINDOW, Results::Searching { query: "senja".to_owned() }, Snapshot::default()),
        ("03-hasil-memutar", WINDOW, found(), playing(1)),
        ("04-memuat", WINDOW, found(), loading),
        ("05-terputus", WINDOW, found(), cut),
        ("06-jendela-terkecil", SMALLEST, found(), paused_long),
        ("07-gagal-cari", WINDOW, offline, playing(0)),
    ];
    for (name, size, results, player) in scenes {
        let mut scene = scene(results, player);
        scene.state.query = "senja".to_owned();
        let mut harness = builder(size).wgpu().build_eframe(|creation| {
            theme::install(&creation.egui_ctx);
            scene
        });
        harness.run_steps(3);
        if name == "03-hasil-memutar" {
            harness.get_by_label("Titik Temu, Dua Arah").hover();
            harness.run_steps(2);
        }
        let image = harness.render().expect("bingkai bisa digambar");
        image.save(folder.join(format!("{name}.png"))).expect("PNG bisa disimpan");
    }
}
