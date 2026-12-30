//! Uji alur nyata lewat aplikasi yang sebenarnya: beranda, cari, putar, jeda,
//! lompat, lagu berikutnya, lalu halaman album (disimpan ke Koleksi), halaman
//! penyanyi, halaman Sedang diputar dengan lirik dari LRCLIB, menyukai lagu,
//! halaman Koleksi, putar otomatis lagu serupa, playlist buatan sendiri, lagu
//! dari tab Terkait, dan lagu yang disimpan offline lalu diputar tanpa
//! internet.
//! Semuanya memakai YouTube Music dan LRCLIB yang sebenarnya. Dari liriknya
//! hanya jumlah baris yang dicetak.
//!
//! Pengaturan dan koleksinya disimpan di folder sementara yang dihapus di akhir
//! uji. Koleksi pengguna tidak tersentuh.
//!
//! Butuh internet dan perangkat suara, jadi tidak ikut `cargo test` biasa:
//!
//! ```text
//! cargo test -p bftx-musik-app --test alur -- --ignored --nocapture
//! ```
//!
//! Volumenya nol sejak sebelum lagu pertama. Tidak ada suara yang keluar.
//! Kalau `BFTX_MUSIK_POTRET` diisi nama folder, tiap halaman digambar ke PNG
//! di sana.

mod alat;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_app::App;
use bftx_musik_app::offline::Kept;
use bftx_musik_app::store::{Settings, Store};
use bftx_musik_app::view::{self, Load, Route, SearchResults, UpdateState};
use bftx_musik_core::lyrics::{Found, Lyrics, Source};
use bftx_musik_core::model::{Link, Page, Song, Target};
use bftx_musik_core::player::{Snapshot, Status};
use egui::{Event, Key, Modifiers, Role, Vec2, vec2};
use egui_kittest::HarnessBuilder;
use egui_kittest::kittest::{NodeT as _, Queryable as _};

use alat::Held;

/// Ukuran jendela aplikasi saat baru dibuka. Potret diambil pada ukuran ini.
const WINDOW: Vec2 = vec2(1180.0, 760.0);
/// Jendela uji lebih tinggi dari itu. Klik di uji ini klik tetikus sungguhan,
/// jadi kartu album dan penyanyi di bawah daftar lagu harus ikut terlihat.
const TALL: Vec2 = vec2(1180.0, 1100.0);
/// Jendela yang sangat tinggi, untuk memotret seluruh isi sebuah halaman.
const WHOLE_PAGE: Vec2 = vec2(1180.0, 2600.0);

/// Jendela uji yang menjalankan aplikasinya.
type Harness = egui_kittest::Harness<'static, Held<App>>;

/// Membuka aplikasi dengan simpanan `store`.
fn open(builder: HarnessBuilder<Held<App>>, store: Store) -> Harness {
    let create = move |ctx: &egui::Context| App::with_store(ctx, store);
    alat::build(builder, create, |app, ui| {
        app.tick(&ui.ctx().clone());
        app.frame(ui);
    })
}

/// Menjalankan bingkai demi bingkai sampai `done` terpenuhi, lalu satu bingkai
/// lagi supaya yang tergambar sudah memakai keadaan terbaru. Mengembalikan
/// lama menunggunya.
fn pump(harness: &mut Harness, what: &str, limit: Duration, done: impl Fn(&App) -> bool) -> Duration {
    let started = Instant::now();
    loop {
        harness.step();
        if done(harness.state()) {
            let took = started.elapsed();
            harness.step();
            return took;
        }
        assert!(started.elapsed() < limit, "tidak kunjung {what}: {}", describe(harness.state()));
        thread::sleep(Duration::from_millis(30));
    }
}

/// Menjalankan bingkai selama `time`, seperti jendela yang dibiarkan terbuka.
fn idle(harness: &mut Harness, time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        harness.step();
        thread::sleep(Duration::from_millis(30));
    }
}

/// Menjalankan bingkai sampai sampul yang terlihat selesai dimuat.
/// Mengembalikan jumlah gambar yang tersimpan dan memorinya.
fn settle_covers(harness: &mut Harness) -> (usize, usize) {
    let started = Instant::now();
    let mut calm = 0;
    while calm < 8 && started.elapsed() < Duration::from_secs(30) {
        harness.step();
        calm = if harness.state().images().waiting() == 0 { calm + 1 } else { 0 };
        thread::sleep(Duration::from_millis(30));
    }
    harness.state().images().usage()
}

fn describe(app: &App) -> String {
    let search = app.search().map_or("belum ada".to_owned(), parts_of);
    format!("halaman {:?}, cari: {search}, pemutar {:?}", app.route(), app.player().snapshot())
}

fn parts_of(search: &SearchResults) -> String {
    format!(
        "lagu {}, album {}, penyanyi {}, playlist {}",
        count(&search.songs),
        count(&search.albums),
        count(&search.artists),
        count(&search.playlists)
    )
}

fn count<T>(load: &Load<Vec<T>>) -> String {
    match load {
        Load::Loading => "masih dimuat".to_owned(),
        Load::Ready(items) => items.len().to_string(),
        Load::Failed { detail, .. } => format!("gagal ({detail})"),
    }
}

fn megabytes(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn snapshot(harness: &Harness) -> Snapshot {
    harness.state().player().snapshot()
}

/// Nama baris sebuah lagu, seperti yang dibacakan pembaca layar.
fn row_label(song: &Song) -> String {
    format!("{}, {}", song.title, song.artist_line())
}

/// Nama sebuah kartu, seperti yang dibacakan pembaca layar.
fn card_label(link: &Link) -> String {
    if link.subtitle.is_empty() { link.title.clone() } else { format!("{}, {}", link.title, link.subtitle) }
}

fn press(harness: &mut Harness, button: &str) {
    harness.get_by_role_and_label(Role::Button, button).click();
}

/// Mengeklik kendali pertama yang bernama `label` di isi halaman. Kendalinya
/// harus terlihat: di dalam jendela dan tidak tertutup bilah pemutar.
fn click(harness: &mut Harness, label: &str) {
    // Bidang kiri bilah pemutar setinggi bilahnya.
    let floor = ["Buka Sedang diputar", "Kembali ke Beranda"]
        .iter()
        .find_map(|label| harness.query_by_role_and_label(Role::Button, label))
        .map_or(TALL.y, |bar| bar.rect().top() - 8.0);
    let node = harness.query_all_by_label(label).next().unwrap_or_else(|| panic!("tidak ada kendali bernama {label}"));
    let center = node.rect().center();
    assert!(center.x < TALL.x && center.y < floor, "{label} tidak terlihat: tengahnya di {center:?}");
    node.click();
}

/// Lagu terpotong karena YouTube menolak sisa berkasnya. Itu batasan yang
/// sudah dicatat di README, bukan salah aplikasi.
fn refused_by_youtube(snapshot: &Snapshot) -> bool {
    snapshot.trouble.as_ref().is_some_and(|trouble| trouble.detail.contains("403"))
}

/// Menggambar jendela ke `<folder>/<name>.png` pada ukuran `size`.
fn portrait(harness: &mut Harness, folder: Option<&Path>, name: &str, size: Vec2) {
    let Some(folder) = folder else { return };
    harness.set_size(size);
    settle_covers(harness);
    let image = harness.render().expect("bingkai bisa digambar");
    image.save(folder.join(format!("{name}.png"))).expect("PNG bisa disimpan");
    harness.set_size(TALL);
    harness.step();
}

/// Pengaturan yang dipakai semua uji ini: senyap, tanpa ikon baki, dan tanpa
/// pemberitahuan tentang versi baru atau yang baru saja dipasang.
fn quiet() -> Settings {
    let seen_version = Some("999.0.0".to_owned());
    Settings { volume: 0.0, close_to_tray: false, check_updates: false, seen_version, ..Settings::default() }
}

/// Folder data sementara. Dihapus saat uji selesai, juga kalau ujinya gagal.
struct DataFolder(PathBuf);

impl DataFolder {
    /// Folder baru untuk satu uji. `name` membedakan uji yang berjalan
    /// bersamaan.
    fn new(name: &str) -> DataFolder {
        let path = std::env::temp_dir().join(format!("bftx-musik-alur-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        DataFolder(path)
    }

    fn store(&self) -> Store {
        Store::at(self.0.clone())
    }
}

impl Drop for DataFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Ringkasan lirik tanpa isinya.
fn lyrics_summary(lyrics: &Load<Option<Found>>) -> String {
    let source = |source: &Source| match source {
        Source::Lrclib => "LRCLIB".to_owned(),
        Source::YouTube { credit } => format!("YouTube Music, {}", credit.as_deref().unwrap_or("tanpa keterangan")),
    };
    match lyrics {
        Load::Loading => "masih dimuat".to_owned(),
        Load::Ready(None) => "LRCLIB dan YouTube Music belum punya lirik lagu ini".to_owned(),
        Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, source: from })) => {
            format!("instrumental menurut {}", source(from))
        }
        Load::Ready(Some(Found { lyrics: Lyrics::Plain(lines), source: from })) => {
            format!("tanpa waktu, {} baris, dari {}", lines.len(), source(from))
        }
        Load::Ready(Some(Found { lyrics: Lyrics::Synced(lines), source: from })) => {
            format!("tersinkron, {} baris, dari {}", lines.len(), source(from))
        }
        Load::Failed { offline, .. } => {
            if *offline {
                "gagal, LRCLIB tidak terjangkau".to_owned()
            } else {
                "gagal dimuat".to_owned()
            }
        }
    }
}

/// Membuka halaman `link` dengan mengeklik kartunya, dan menunggu isinya.
fn open_page(harness: &mut Harness, link: &Link) -> (Page, Duration) {
    click(harness, &card_label(link));
    let target: Target = link.target.clone();
    let took = pump(harness, "memuat halaman", Duration::from_secs(40), |app| {
        matches!(app.page(&target), Some(Load::Ready(_) | Load::Failed { .. }))
    });
    assert_eq!(harness.state().route(), &Route::Page(target.clone()));
    match harness.state().page(&target) {
        Some(Load::Ready(page)) => (page.clone(), took),
        other => panic!("halaman {} tidak termuat: {other:?}", link.title),
    }
}

#[test]
#[ignore = "butuh internet dan perangkat suara, lihat keterangan di atas berkas ini"]
fn browse_search_play_and_open_pages() {
    let folder = std::env::var("BFTX_MUSIK_POTRET").ok().map(PathBuf::from);
    if let Some(folder) = &folder {
        std::fs::create_dir_all(folder).expect("folder tujuan bisa dibuat");
    }
    let folder = folder.as_deref();
    // Judul lagu sungguhan bisa memakai aksara di luar font bawaan uji ini.
    let mut builder = Harness::builder().with_size(TALL).allow_missing_glyphs();
    if folder.is_some() {
        builder = alat::painted(builder);
    }
    // Volume 0 sudah tercatat di pengaturan sebelum aplikasinya dibuat. Ikon
    // baki dimatikan, supaya tidak muncul di baki sistem selama uji. Putar
    // otomatis tetap menyala seperti bawaannya.
    let data = DataFolder::new("jelajah");
    data.store().save_settings(&quiet()).expect("folder data sementara bisa ditulis");
    let mut harness = open(builder, data.store());

    // Senyap dulu, sebelum ada lagu.
    harness.state().player().set_volume(0.0);
    pump(&mut harness, "senyap", Duration::from_secs(5), |app| app.player().snapshot().volume == 0.0);

    // Beranda dimuat sendiri saat aplikasi dibuka.
    let took = pump(&mut harness, "memuat beranda", Duration::from_secs(40), |app| !app.home().is_loading());
    let shelves = match harness.state().home() {
        Load::Ready(shelves) => shelves.clone(),
        other => panic!("beranda tidak termuat: {other:?}"),
    };
    let cards: usize = shelves.iter().map(|shelf| shelf.cards.len()).sum();
    println!("Beranda     : {} rak, {cards} kartu dalam {} ms", shelves.len(), took.as_millis());
    for shelf in &shelves {
        println!("              {} ({} kartu)", shelf.title, shelf.cards.len());
    }
    assert!(!shelves.is_empty() && cards > 0, "beranda kosong");
    let started = Instant::now();
    let (covers, bytes) = settle_covers(&mut harness);
    println!(
        "Sampul      : {covers} gambar di layar dalam {} ms, {:.1} MB di memori",
        started.elapsed().as_millis(),
        megabytes(bytes)
    );
    assert!(covers > 0, "tidak ada sampul yang termuat");
    portrait(&mut harness, folder, "alur-1-beranda", WINDOW);
    portrait(&mut harness, folder, "alur-1-beranda-seluruhnya", WHOLE_PAGE);

    // Cari.
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text("hindia evaluasi");
    harness.step();
    harness.key_press(Key::Enter);
    let took = pump(&mut harness, "mendapat hasil cari", Duration::from_secs(40), |app| {
        app.search().is_some_and(|search| {
            !(search.songs.is_loading()
                || search.albums.is_loading()
                || search.artists.is_loading()
                || search.playlists.is_loading())
        })
    });
    assert_eq!(harness.state().route(), &Route::Search);
    let search = harness.state().search().expect("pencarian ada").clone();
    println!("Cari        : {} dalam {} ms", parts_of(&search), took.as_millis());
    let (Load::Ready(songs), Load::Ready(albums), Load::Ready(artists), Load::Ready(_)) =
        (&search.songs, &search.albums, &search.artists, &search.playlists)
    else {
        panic!("ada bagian pencarian yang gagal: {}", parts_of(&search));
    };
    assert!(songs.len() >= 2, "butuh paling sedikit dua lagu untuk menguji lagu berikutnya");
    let first = &songs[0];
    println!("Lagu pertama: {} ({})", row_label(first), first.video_id);
    settle_covers(&mut harness);
    portrait(&mut harness, folder, "alur-2-cari", WINDOW);

    // Putar lagu pertama dengan mengeklik barisnya.
    click(&mut harness, &row_label(first));
    let took = pump(&mut harness, "memutar lagu pertama", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.status == Status::Playing || snapshot.trouble.is_some()
    });
    let started = snapshot(&harness);
    assert_eq!(started.trouble, None, "lagu pertama gagal dimuat");
    assert_eq!(started.song.as_ref().map(|song| song.video_id.as_str()), Some(first.video_id.as_str()));
    assert_eq!((started.index, started.queue_len, started.volume), (0, songs.len(), 0.0));
    assert_eq!(harness.state().queue().len(), songs.len());
    let total = started.duration.expect("panjang lagu terbaca");
    if let Some(stated) = first.duration_secs {
        assert!(total.abs_diff(Duration::from_secs(u64::from(stated))) < Duration::from_secs(2), "panjang {total:?}");
    }
    println!(
        "Putar       : suara siap {} ms setelah baris diklik, panjang {:.1} detik",
        took.as_millis(),
        total.as_secs_f64()
    );
    harness.get_by_role_and_label(Role::Button, "Jeda");

    // Posisi berjalan mengikuti waktu.
    let before = snapshot(&harness).position;
    idle(&mut harness, Duration::from_millis(1500));
    let moved = snapshot(&harness).position.saturating_sub(before);
    assert!(
        moved > Duration::from_millis(900) && moved < Duration::from_millis(2300),
        "maju {moved:?} dalam 1,5 detik"
    );
    println!("Posisi      : maju {} ms dalam 1500 ms", moved.as_millis());

    // Jeda dan lanjut lewat tombolnya.
    press(&mut harness, "Jeda");
    pump(&mut harness, "terjeda", Duration::from_secs(5), |app| app.player().snapshot().status == Status::Paused);
    idle(&mut harness, Duration::from_millis(200));
    let held = snapshot(&harness).position;
    idle(&mut harness, Duration::from_millis(700));
    assert!(snapshot(&harness).position.abs_diff(held) < Duration::from_millis(50), "posisi bergerak saat jeda");
    press(&mut harness, "Putar");
    pump(&mut harness, "lanjut", Duration::from_secs(5), |app| app.player().snapshot().status == Status::Playing);
    println!("Jeda        : posisi tertahan di {:.1} detik, lalu lanjut", held.as_secs_f64());

    // Lompat ke tengah lagu dengan mengeklik batang posisi. Selama lompatan
    // belum dijalankan, posisi yang dilaporkan diam di tujuan. Lompatan baru
    // dianggap selesai kalau posisinya sudah berjalan lagi dari sana.
    harness.get_by_role_and_label(Role::Slider, "Posisi lagu").click();
    let half = total / 2;
    let clicked = Instant::now();
    let mut earlier: Option<Duration> = None;
    let after_seek = loop {
        idle(&mut harness, Duration::from_millis(400));
        let now = snapshot(&harness);
        if now.trouble.is_some() {
            break now;
        }
        let near = now.position.abs_diff(half) < Duration::from_secs(10);
        let moving = earlier.is_some_and(|earlier| now.position > earlier + Duration::from_millis(200));
        if near && moving && now.status == Status::Playing {
            break now;
        }
        earlier = near.then_some(now.position);
        assert!(clicked.elapsed() < Duration::from_secs(60), "tidak kunjung melompat ke tengah lagu: {now:?}");
    };
    if refused_by_youtube(&after_seek) {
        println!(
            "Lompat      : YouTube menolak sisa berkas (403) setelah {} ms. Sesi ini terkena pembatasan, lompatan jauh tidak bisa diuji.",
            clicked.elapsed().as_millis()
        );
    } else {
        assert_eq!(after_seek.trouble, None, "lompat gagal");
        println!(
            "Lompat      : ke tengah lagu, posisi {:.1} dari {:.1} detik, berjalan lagi dalam {} ms, terunduh {:.0}%",
            after_seek.position.as_secs_f64(),
            total.as_secs_f64(),
            clicked.elapsed().as_millis(),
            after_seek.downloaded * 100.0
        );
    }

    // Lagu berikutnya lewat tombolnya.
    harness.step();
    press(&mut harness, "Lagu berikutnya");
    let took = pump(&mut harness, "memutar lagu kedua", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.index == 1 && (snapshot.status == Status::Playing || snapshot.trouble.is_some())
    });
    let second = snapshot(&harness);
    assert_eq!(second.trouble, None, "lagu kedua gagal dimuat");
    assert_eq!(second.song.as_ref().map(|song| song.video_id.as_str()), Some(songs[1].video_id.as_str()));
    assert_eq!(second.volume, 0.0);
    println!("Berikutnya  : {} siap dalam {} ms", row_label(&songs[1]), took.as_millis());
    idle(&mut harness, Duration::from_millis(800));
    assert!(snapshot(&harness).position > Duration::from_millis(300), "lagu kedua tidak berjalan");

    // Halaman album: buka dari hasil cari, lalu putar seluruh albumnya.
    let album = albums.first().expect("pencarian menemukan album");
    let (page, took) = open_page(&mut harness, album);
    let with_cover = page.songs.iter().filter(|song| song.thumbnail.is_some()).count();
    let with_length = page.songs.iter().filter(|song| song.duration_secs.is_some()).count();
    println!("Album       : {} ({}) dalam {} ms", page.title, page.subtitle, took.as_millis());
    println!(
        "              {} lagu, {with_cover} bersampul, {with_length} dengan panjang lagu, sampul halaman {}",
        page.songs.len(),
        if page.thumbnail.is_some() { "ada" } else { "tidak ada" }
    );
    assert!(!page.songs.is_empty(), "album tanpa lagu");
    portrait(&mut harness, folder, "alur-3-album", WINDOW);
    press(&mut harness, &format!("Simpan {} ke Koleksi", page.title));
    harness.step();
    harness.step();
    assert!(harness.state().library().is_saved(&page.target), "album tersimpan ke Koleksi");
    harness.get_by_role_and_label(Role::Button, &format!("Keluarkan {} dari Koleksi", page.title));
    let saved_album = page.title.clone();
    press(&mut harness, &format!("Putar {}", page.title));
    let opener = page.songs[0].video_id.clone();
    let took = pump(&mut harness, "memutar album", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.song.as_ref().is_some_and(|song| song.video_id == opener)
            && (snapshot.status == Status::Playing || snapshot.trouble.is_some())
    });
    let from_album = snapshot(&harness);
    assert_eq!(from_album.trouble, None, "lagu pertama album gagal dimuat");
    assert_eq!((from_album.index, from_album.volume), (0, 0.0));
    // Di belakang album berisi satu lagu, lagu serupa bisa sudah ditambahkan.
    let ids = |songs: &[Song]| songs.iter().map(|song| song.video_id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&harness.state().queue()[..page.songs.len()]), ids(&page.songs));
    println!("Putar album : {} siap dalam {} ms", row_label(&page.songs[0]), took.as_millis());
    let album_opener = page.songs[0].clone();

    // Tombol kembali membawa ke hasil cari lagi.
    press(&mut harness, "Kembali");
    harness.step();
    harness.step();
    assert_eq!(harness.state().route(), &Route::Search);

    // Halaman penyanyi.
    let artist = artists.first().expect("pencarian menemukan penyanyi");
    let (page, took) = open_page(&mut harness, artist);
    println!("Penyanyi    : {} ({}) dalam {} ms", page.title, page.subtitle, took.as_millis());
    println!("              {} lagu teratas", page.songs.len());
    for shelf in &page.shelves {
        println!("              {} ({} kartu)", shelf.title, shelf.cards.len());
    }
    assert!(!page.songs.is_empty() || !page.shelves.is_empty(), "halaman penyanyi kosong");
    portrait(&mut harness, folder, "alur-4-penyanyi", WINDOW);
    portrait(&mut harness, folder, "alur-4-penyanyi-seluruhnya", WHOLE_PAGE);

    // Halaman Sedang diputar dibuka dari bilah pemutar. Lirik lagunya dicari
    // di LRCLIB. Potretnya diambil di tab Antrean, tanpa lirik.
    press(&mut harness, "Buka Sedang diputar");
    harness.step();
    harness.step();
    assert_eq!(harness.state().route(), &Route::Playing);
    let playing_id = snapshot(&harness).song.expect("ada lagu yang diputar").video_id;
    let took = pump(&mut harness, "mencari lirik", Duration::from_secs(30), |app| {
        app.lyrics(&playing_id).is_some_and(|lyrics| !lyrics.is_loading())
    });
    let lyrics = harness.state().lyrics(&playing_id).expect("lirik diminta");
    println!("Lirik       : {} dalam {} ms", lyrics_summary(lyrics), took.as_millis());
    if let Load::Failed { detail, .. } = lyrics {
        println!("              {detail}");
    }
    press(&mut harness, "Antrean");
    harness.step();
    harness.step();
    harness.get_all_by_label(&row_label(&album_opener)).next().expect("lagu pertama album ada di antrean");
    portrait(&mut harness, folder, "alur-5-sedang-diputar", WINDOW);

    // Menyukai lagu yang sedang diputar dari bilah pemutar.
    press(&mut harness, "Sukai lagu yang sedang diputar");
    harness.step();
    harness.step();
    let liked = snapshot(&harness).song.expect("ada lagu yang diputar");
    assert!(harness.state().library().is_liked(&liked.video_id), "lagu yang sedang diputar disukai");
    harness.get_by_role_and_label(Role::Button, "Batal menyukai lagu yang sedang diputar");

    // Halaman yang tadi dibuka tercatat di sisi kiri, yang terbaru dulu.
    let recent: Vec<String> = harness.state().recent().iter().map(|link| link.title.clone()).collect();
    println!("Baru dibuka : {}", recent.join(", "));
    assert_eq!(recent.len(), 2, "album dan penyanyi tercatat");

    // Halaman Koleksi: lagu yang disukai, album yang disimpan, riwayat putar.
    press(&mut harness, "Koleksi");
    harness.step();
    harness.step();
    assert_eq!(harness.state().route(), &Route::Library);
    let library = harness.state().library().clone();
    println!(
        "Koleksi     : {} lagu disukai, {} tersimpan ({saved_album}), {} lagu di riwayat putar",
        library.liked.len(),
        library.saved.len(),
        library.history.len()
    );
    assert_eq!(library.liked.first().map(|song| song.video_id.as_str()), Some(liked.video_id.as_str()));
    assert_eq!(library.saved.len(), 1, "satu album tersimpan");
    assert!(library.history.len() >= 3, "lagu pertama, kedua, dan lagu album tercatat");
    assert_eq!(library.history.first().map(|song| song.video_id.as_str()), Some(album_opener.video_id.as_str()));
    harness.get_all_by_label(&row_label(&liked)).next().expect("lagu yang disukai tampil di Koleksi");
    settle_covers(&mut harness);
    portrait(&mut harness, folder, "alur-6-koleksi", WINDOW);

    // Putar otomatis: antrean berisi satu lagu bertambah dengan lagu serupa
    // dari radio YouTube Music, tanpa lagu yang sama.
    harness.state().player().play(vec![first.clone()], 0);
    let took = pump(&mut harness, "menambah lagu serupa", Duration::from_secs(30), |app| {
        let snapshot = app.player().snapshot();
        snapshot.queue_len > 1 || snapshot.trouble.is_some()
    });
    let extended = snapshot(&harness);
    assert_eq!(extended.queue[0].video_id, first.video_id);
    assert!(extended.queue_len > 1, "lagu serupa tidak ditambahkan: {extended:?}");
    assert!(extended.queue.iter().skip(1).all(|song| song.video_id != first.video_id), "lagu asal terulang");
    println!("Lagu serupa : {} lagu ditambahkan ke antrean dalam {} ms", extended.queue_len - 1, took.as_millis());

    // Yang tersimpan di folder data sama dengan yang ada di aplikasi.
    assert_eq!(&data.store().load_library(), harness.state().library(), "koleksi.json sama dengan isi aplikasi");
    println!("Simpanan    : koleksi.json di folder data sementara sama dengan isi aplikasi");

    let (covers, bytes) = harness.state().images().usage();
    println!("Gambar      : {covers} tersimpan di akhir uji, {:.1} MB di memori", megabytes(bytes));
}

/// Membuka aplikasi dengan folder data `data`, tanpa suara sejak awal.
fn silent_app(data: &DataFolder) -> Harness {
    let builder = Harness::builder().with_size(TALL).allow_missing_glyphs();
    let mut harness = open(builder, data.store());
    harness.state().player().set_volume(0.0);
    pump(&mut harness, "senyap", Duration::from_secs(5), |app| app.player().snapshot().volume == 0.0);
    harness
}

/// Membuka menu lagu dari klik kanan pada barisnya, lalu memilih `item`.
fn from_menu(harness: &mut Harness, row: &str, item: &str) {
    harness.get_by_role_and_label(Role::Button, row).click_secondary();
    harness.step();
    harness.step();
    harness.get_by_role_and_label(Role::MenuItem, item).click();
    harness.step();
    harness.step();
}

fn ids(snapshot: &Snapshot) -> Vec<String> {
    snapshot.queue.iter().map(|song| song.video_id.clone()).collect()
}

#[test]
#[ignore = "butuh internet dan perangkat suara, lihat keterangan di atas berkas ini"]
fn queue_menu_sleep_timer_radio_and_last_session() {
    let data = DataFolder::new("antrean");
    data.store().save_settings(&quiet()).expect("folder data sementara bisa ditulis");
    let mut harness = silent_app(&data);
    pump(&mut harness, "memuat beranda", Duration::from_secs(40), |app| !app.home().is_loading());

    // Mengetik di kolom cari meminta saran YouTube Music.
    harness.get_by_role(Role::TextInput).click();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text("hindia evaluasi");
    let took = pump(&mut harness, "mendapat saran cari", Duration::from_secs(20), |app| {
        app.suggestions().is_some_and(|(text, _)| text == "hindia evaluasi")
    });
    let found = harness.state().suggestions().map_or(0, |(_, found)| found.len());
    println!("Saran cari  : {found} saran dalam {} ms", took.as_millis());
    assert!(found > 0, "tidak ada saran untuk teks yang diketik");
    harness.key_press(Key::Enter);
    pump(&mut harness, "mendapat hasil cari", Duration::from_secs(40), |app| {
        app.search().is_some_and(|search| !search.songs.is_loading())
    });
    assert_eq!(harness.state().library().searches, ["hindia evaluasi"], "pencarian tercatat di riwayat cari");
    let songs = match &harness.state().search().expect("pencarian ada").songs {
        Load::Ready(songs) => songs.clone(),
        other => panic!("lagu tidak termuat: {other:?}"),
    };
    assert!(songs.len() >= 4, "butuh paling sedikit empat lagu");

    // Putar lagu pertama, lalu lagu keempat diputar sesudahnya.
    click(&mut harness, &row_label(&songs[0]));
    pump(&mut harness, "memutar lagu pertama", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.status == Status::Playing || snapshot.trouble.is_some()
    });
    assert_eq!(snapshot(&harness).trouble, None, "lagu pertama gagal dimuat");
    from_menu(&mut harness, &row_label(&songs[3]), "Putar berikutnya");
    pump(&mut harness, "memindah lagu keempat", Duration::from_secs(5), |app| {
        app.player().snapshot().queue.get(1).is_some_and(|song| song.video_id == songs[3].video_id)
    });
    assert_eq!(harness.state().notice(), Some("Lagu ini diputar sesudah lagu yang sekarang."));
    assert_eq!(snapshot(&harness).queue_len, songs.len(), "lagu dipindah, bukan digandakan");
    println!("Berikutnya  : lagu keempat pindah ke urutan kedua");

    // Di halaman Sedang diputar, lagu ketiga dihapus dari antrean, lalu semua
    // lagu sesudah lagu yang diputar.
    press(&mut harness, "Sedang diputar");
    idle(&mut harness, Duration::from_millis(300));
    press(&mut harness, "Antrean");
    idle(&mut harness, Duration::from_millis(300));
    let third = snapshot(&harness).queue[2].clone();
    from_menu(&mut harness, &row_label(&third), "Hapus dari antrean");
    pump(&mut harness, "menghapus lagu ketiga", Duration::from_secs(5), |app| {
        app.player().snapshot().queue_len == songs.len() - 1
    });
    assert!(!ids(&snapshot(&harness)).contains(&third.video_id), "lagu ketiga masih ada");
    press(&mut harness, "Hapus lagu berikutnya dari antrean");
    pump(&mut harness, "mengosongkan lagu berikutnya", Duration::from_secs(5), |app| {
        app.player().snapshot().queue_len == 1
    });
    // Putar otomatis tidak langsung mengisinya lagi.
    idle(&mut harness, Duration::from_millis(1500));
    assert_eq!(snapshot(&harness).queue_len, 1, "antrean terisi lagi sendiri");
    println!("Antrean     : satu lagu dihapus, lalu semua lagu berikutnya");

    // Kembali ke hasil cari dan tambahkan lagu kedua di akhir antrean.
    press(&mut harness, "Kembali");
    idle(&mut harness, Duration::from_millis(300));
    from_menu(&mut harness, &row_label(&songs[1]), "Tambah ke antrean");
    pump(&mut harness, "menambah lagu kedua", Duration::from_secs(5), |app| app.player().snapshot().queue_len == 2);
    assert_eq!(ids(&snapshot(&harness)), [songs[0].video_id.clone(), songs[1].video_id.clone()]);
    assert_eq!(harness.state().notice(), Some("Lagu ditambahkan di akhir antrean."));

    // Timer tidur di akhir lagu: lagu habis, antrean pindah ke lagu kedua
    // tanpa memutarnya.
    press(&mut harness, "Timer tidur");
    idle(&mut harness, Duration::from_millis(200));
    harness.get_by_role_and_label(Role::MenuItem, "Akhir lagu ini").click();
    pump(&mut harness, "memasang timer akhir lagu", Duration::from_secs(5), |app| {
        app.player().snapshot().stop_after_current
    });
    harness.get_by_role_and_label(Role::Button, "Timer tidur: musik berhenti di akhir lagu ini");
    let total = snapshot(&harness).duration.expect("panjang lagu terbaca");
    harness.state().player().seek(total.saturating_sub(Duration::from_secs(2)));
    let ended = Instant::now();
    let stopped = loop {
        idle(&mut harness, Duration::from_millis(300));
        let now = snapshot(&harness);
        if now.trouble.is_some() || (now.status == Status::Idle && now.index == 1) {
            break now;
        }
        assert!(ended.elapsed() < Duration::from_secs(60), "tidak kunjung berhenti di akhir lagu: {now:?}");
    };
    if refused_by_youtube(&stopped) {
        println!("Timer tidur : YouTube menolak sisa berkas (403), akhir lagu tidak bisa diuji di sesi ini");
    } else {
        assert_eq!(stopped.trouble, None);
        idle(&mut harness, Duration::from_millis(1500));
        let still = snapshot(&harness);
        assert_eq!((still.status, still.index, still.stop_after_current), (Status::Idle, 1, false));
        assert!(harness.state().sleep().is_none(), "timer selesai");
        println!("Timer tidur : berhenti di akhir lagu, lagu berikutnya menunggu tombol putar");
    }

    // Timer menit: terpasang lalu dimatikan.
    press(&mut harness, "Timer tidur");
    idle(&mut harness, Duration::from_millis(200));
    harness.get_by_role_and_label(Role::MenuItem, "15 menit").click();
    idle(&mut harness, Duration::from_millis(200));
    match harness.state().sleep() {
        Some(view::SleepShown::Remaining(left)) => {
            assert!(left > Duration::from_secs(14 * 60) && left <= Duration::from_secs(15 * 60), "sisa {left:?}");
        }
        other => panic!("timer 15 menit tidak terpasang: {other:?}"),
    }
    // Nama tombolnya memuat sisa waktu, yang terus berkurang.
    let timer = harness
        .get_all_by_role(Role::Button)
        .find(|node| {
            node.accesskit_node()
                .label()
                .is_some_and(|label| label.starts_with("Timer tidur: musik berhenti dalam 14:"))
        })
        .expect("tombol timer menyebut sisa waktunya");
    timer.click();
    idle(&mut harness, Duration::from_millis(200));
    harness.get_by_role_and_label(Role::MenuItem, "Matikan timer").click();
    idle(&mut harness, Duration::from_millis(200));
    assert!(harness.state().sleep().is_none(), "timer dimatikan");
    println!("Timer menit : 15 menit terpasang, lalu dimatikan");

    // Radio lagu ketiga: lagu itu lebih dulu, lalu lagu serupa.
    from_menu(&mut harness, &row_label(&songs[2]), "Putar radio lagu ini");
    let took = pump(&mut harness, "memutar radio", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.queue.first().is_some_and(|song| song.video_id == songs[2].video_id)
            && snapshot.queue_len > 1
            && (snapshot.status == Status::Playing || snapshot.trouble.is_some())
    });
    let radio = snapshot(&harness);
    assert_eq!(radio.trouble, None, "radio gagal diputar");
    assert!(radio.queue.iter().skip(1).all(|song| song.video_id != songs[2].video_id), "lagu asal terulang");
    println!("Radio       : {} lagu dalam {} ms", radio.queue_len, took.as_millis());

    // Jeda di tengah lagu menyimpan sesi.
    idle(&mut harness, Duration::from_millis(1500));
    press(&mut harness, "Jeda");
    pump(&mut harness, "terjeda", Duration::from_secs(5), |app| app.player().snapshot().status == Status::Paused);
    idle(&mut harness, Duration::from_millis(300));
    let paused = snapshot(&harness);
    let saved = data.store().load_session().expect("sesi tersimpan");
    assert_eq!(saved.queue.len(), paused.queue_len);
    assert_eq!(saved.queue[saved.index].video_id, songs[2].video_id);
    assert!((saved.position - paused.position.as_secs_f64()).abs() < 0.5, "posisi sesi {}", saved.position);
    drop(harness);

    // Aplikasi yang dibuka lagi memegang antrean dan posisi itu tanpa memutar.
    let mut harness = silent_app(&data);
    pump(&mut harness, "memulihkan sesi", Duration::from_secs(5), |app| app.player().snapshot().queue_len > 0);
    let restored = snapshot(&harness);
    assert_eq!(restored.status, Status::Idle);
    assert_eq!(restored.song.as_ref().map(|song| song.video_id.as_str()), Some(songs[2].video_id.as_str()));
    assert_eq!(restored.queue_len, paused.queue_len);
    assert!(restored.position.abs_diff(paused.position) < Duration::from_millis(500), "posisi {restored:?}");
    // Tombol putar melanjutkan dari posisi itu.
    press(&mut harness, "Putar");
    let took = pump(&mut harness, "melanjutkan sesi", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.trouble.is_some()
            || (snapshot.status == Status::Playing && snapshot.position + Duration::from_secs(1) >= paused.position)
    });
    let resumed = snapshot(&harness);
    assert_eq!(resumed.trouble, None, "sesi tidak bisa dilanjutkan");
    println!("Sesi        : dilanjutkan dari {:.1} detik dalam {} ms", paused.position.as_secs_f64(), took.as_millis());
    // Riwayat cari ikut kembali dan tampil di kolom cari yang kosong.
    harness.get_by_role(Role::TextInput).click();
    harness.step();
    harness.step();
    harness.get_by_role_and_label(Role::Button, "Cari hindia evaluasi");
}

/// Mengeklik tombol `button`, lalu menggambar dua bingkai supaya akibatnya
/// terlihat.
fn press_and_wait(harness: &mut Harness, button: &str) {
    press(harness, button);
    harness.step();
    harness.step();
}

fn write(harness: &mut Harness, text: &str) {
    harness.event(Event::Text(text.to_owned()));
    harness.step();
    harness.step();
}

#[test]
#[ignore = "butuh internet dan perangkat suara, lihat keterangan di atas berkas ini"]
fn own_playlist_is_built_played_and_kept() {
    let data = DataFolder::new("playlist");
    data.store().save_settings(&quiet()).expect("folder data sementara bisa ditulis");
    let mut harness = silent_app(&data);
    harness.get_by_role(Role::TextInput).click();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text("menari dengan bayangan hindia");
    harness.step();
    harness.key_press(Key::Enter);
    pump(&mut harness, "mendapat hasil cari", Duration::from_secs(40), |app| {
        app.search().is_some_and(|search| !search.songs.is_loading() && !search.albums.is_loading())
    });
    let search = harness.state().search().expect("pencarian ada");
    let (Load::Ready(songs), Load::Ready(albums)) = (&search.songs, &search.albums) else {
        panic!("hasil cari tidak termuat: {}", describe(harness.state()));
    };
    // Album yang utuh, bukan single yang isinya satu lagu. Empat kartu pertama
    // pasti terlihat.
    let shown = &albums[..albums.len().min(4)];
    let album = shown.iter().find(|link| link.subtitle.starts_with("Album")).unwrap_or(&albums[0]).clone();
    let songs = songs[..3].to_vec();
    let held = |harness: &Harness| -> Vec<String> {
        harness.state().playlists().list[0].songs.iter().map(|song| song.video_id.clone()).collect()
    };
    let card = |harness: &Harness| {
        let playlist = &harness.state().playlists().list[0];
        format!("{}, {}", playlist.name, playlist.summary())
    };
    let id = |index: usize| songs[index].video_id.clone();

    // Playlist pertama dibuat dari menu lagu, lalu dua lagu lain menyusul.
    from_menu(&mut harness, &row_label(&songs[0]), "Tambah ke playlist");
    harness.get_by_role_and_label(Role::Dialog, "Playlist baru");
    write(&mut harness, "Uji sore");
    press_and_wait(&mut harness, "Buat");
    assert_eq!(harness.state().notice(), Some("Lagu ditambahkan ke Uji sore."));
    for song in &songs[1..] {
        from_menu(&mut harness, &row_label(song), "Tambah ke playlist");
        let label = card(&harness);
        press_and_wait(&mut harness, &label);
    }
    assert_eq!(held(&harness), [id(0), id(1), id(2)]);
    println!("Playlist    : dibuat dari menu lagu, berisi 3 lagu");

    // Halamannya: baris pertama digeser ke paling bawah, baris tengah dihapus.
    press_and_wait(&mut harness, "Koleksi");
    let label = card(&harness);
    click(&mut harness, &label);
    idle(&mut harness, Duration::from_millis(400));
    assert!(matches!(harness.state().route(), Route::Own(_)));
    let row = |harness: &Harness, index: usize| {
        harness.get_by_role_and_label(Role::Button, &row_label(&songs[index])).rect().center()
    };
    let (from, to) = (row(&harness, 0), row(&harness, 2) + vec2(0.0, 20.0));
    harness.hover_at(from);
    harness.drag_at(from);
    harness.step();
    for part in 1..=4 {
        harness.hover_at(from + (to - from) * (part as f32 / 4.0));
        harness.step();
    }
    harness.drop_at(to);
    harness.step();
    harness.step();
    assert_eq!(held(&harness), [id(1), id(2), id(0)], "baris pertama pindah ke bawah");
    assert_eq!(snapshot(&harness).queue_len, 0, "menggeser baris tidak memutarnya");
    from_menu(&mut harness, &row_label(&songs[2]), "Hapus dari playlist");
    assert_eq!(held(&harness), [id(1), id(0)]);
    println!("Halamannya  : satu lagu digeser ke bawah, satu lagu dihapus");

    press(&mut harness, "Putar Uji sore");
    let took = pump(&mut harness, "memutar playlist", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.status == Status::Playing || snapshot.trouble.is_some()
    });
    let playing = snapshot(&harness);
    assert_eq!(playing.trouble, None, "lagu pertama playlist gagal dimuat");
    assert_eq!(ids(&playing)[..2], [id(1), id(0)], "antrean urut seperti playlistnya");
    println!("Diputar     : lagu pertama berbunyi dalam {} ms", took.as_millis());

    // Seluruh lagu sebuah album masuk sekaligus, tanpa lagu kembar.
    press_and_wait(&mut harness, "Kembali");
    press_and_wait(&mut harness, "Kembali");
    let (page, _) = open_page(&mut harness, &album);
    idle(&mut harness, Duration::from_millis(400));
    press_and_wait(&mut harness, "Tambah semua lagu ke playlist");
    let label = card(&harness);
    press_and_wait(&mut harness, &label);
    let all = held(&harness);
    assert_eq!(all[..2], [id(1), id(0)]);
    assert!(page.songs.iter().all(|song| all.contains(&song.video_id)), "ada lagu album yang tertinggal");
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len(), "ada lagu kembar");
    println!("Dari album  : {} lagu, playlist jadi {} lagu", page.songs.len(), all.len());

    // Yang tersimpan sama, dan tetap ada setelah aplikasinya dibuka lagi.
    let kept = harness.state().playlists().clone();
    assert_eq!(data.store().load_playlists(), kept, "playlist.json sama dengan isi aplikasi");
    drop(harness);
    let mut harness = silent_app(&data);
    assert_eq!(harness.state().playlists(), &kept);
    press_and_wait(&mut harness, "Koleksi");
    let label = card(&harness);
    click(&mut harness, &label);
    idle(&mut harness, Duration::from_millis(400));
    let menu = |harness: &mut Harness, item: &str| {
        press_and_wait(harness, "Ganti nama atau hapus playlist");
        harness.get_by_role_and_label(Role::MenuItem, item).click();
        harness.step();
        harness.step();
    };
    menu(&mut harness, "Ganti nama");
    write(&mut harness, "Uji malam");
    press_and_wait(&mut harness, "Simpan");
    assert_eq!(data.store().load_playlists().list[0].name, "Uji malam");
    menu(&mut harness, "Hapus playlist");
    press_and_wait(&mut harness, "Hapus");
    assert_eq!(harness.state().notice(), Some("Playlist Uji malam dihapus."));
    assert_eq!(harness.state().route(), &Route::Library);
    assert!(harness.state().playlists().list.is_empty() && data.store().load_playlists().list.is_empty());
    // Tombol kembali melewati halaman yang sudah dihapus.
    press_and_wait(&mut harness, "Kembali");
    assert_eq!(harness.state().route(), &Route::Home);
    println!("Simpanan    : playlist masih ada setelah dibuka lagi, lalu diganti nama dan dihapus");
}

/// Jumlah baris yang punya bacaan Latin, tanpa isinya.
fn latin_summary(latin: Option<&Load<Vec<Option<String>>>>) -> String {
    match latin {
        None | Some(Load::Loading) => "belum ada".to_owned(),
        Some(Load::Ready(lines)) => format!("{} dari {} baris", lines.iter().flatten().count(), lines.len()),
        Some(Load::Failed { detail, .. }) => format!("gagal: {detail}"),
    }
}

/// Membuka dialog Pengaturan di bagian `section`.
fn open_settings(harness: &mut Harness, section: &str) {
    if harness.query_by_role_and_label(Role::Dialog, "Pengaturan").is_none() {
        press(harness, "Pengaturan");
        idle(harness, Duration::from_millis(300));
    }
    harness.get_by_role_and_label(Role::Tab, section).click();
    idle(harness, Duration::from_millis(300));
}

#[test]
#[ignore = "butuh internet dan perangkat suara, lihat keterangan di atas berkas ini"]
fn explore_themes_equalizer_and_translation() {
    let data = DataFolder::new("jelajahi");
    data.store().save_settings(&quiet()).expect("folder data sementara bisa ditulis");
    let mut harness = silent_app(&data);

    // Halaman Jelajahi, lalu satu suasana.
    press(&mut harness, "Jelajahi");
    let took = pump(&mut harness, "memuat Jelajahi", Duration::from_secs(40), |app| {
        app.explore().is_some_and(|explore| !explore.is_loading())
    });
    let explore = match harness.state().explore() {
        Some(Load::Ready(explore)) => explore.clone(),
        other => panic!("Jelajahi tidak termuat: {other:?}"),
    };
    println!(
        "Jelajahi    : {} suasana, {} rak dalam {} ms",
        explore.moods.len(),
        explore.shelves.len(),
        took.as_millis()
    );
    for shelf in &explore.shelves {
        println!("              {} ({} kartu)", shelf.title, shelf.cards.len());
    }
    assert!(explore.moods.len() > 5 && !explore.shelves.is_empty(), "halaman Jelajahi kosong");
    let mood = explore.moods[0].clone();
    press(&mut harness, &mood.title);
    let took = pump(&mut harness, "memuat suasana", Duration::from_secs(40), |app| {
        app.mood(&mood).is_some_and(|shelves| !shelves.is_loading())
    });
    match harness.state().mood(&mood) {
        Some(Load::Ready(shelves)) => {
            let cards: usize = shelves.iter().map(|shelf| shelf.cards.len()).sum();
            println!(
                "Suasana     : {}, {} rak, {cards} kartu dalam {} ms",
                mood.title,
                shelves.len(),
                took.as_millis()
            );
            assert!(cards > 0, "suasana tanpa playlist");
        }
        other => panic!("suasana tidak termuat: {other:?}"),
    }

    // Tema dan aksen berlaku langsung dan tersimpan.
    open_settings(&mut harness, "Tema");
    harness.get_by_role_and_label(Role::RadioButton, "Tema Hutan").click();
    idle(&mut harness, Duration::from_millis(300));
    harness.get_by_role_and_label(Role::RadioButton, "Aksen Kuning").click();
    idle(&mut harness, Duration::from_millis(300));
    let saved = data.store().load_settings();
    assert_eq!((saved.theme.as_str(), saved.accent.as_deref()), ("hutan", Some("kuning")));
    println!("Tema        : Hutan dengan aksen Kuning tersimpan");

    // Versi terbaru dilihat di GitHub.
    open_settings(&mut harness, "Tentang");
    press(&mut harness, "Cek versi baru");
    let took = pump(&mut harness, "mengecek versi", Duration::from_secs(20), |app| {
        !matches!(app.update(), UpdateState::Unknown | UpdateState::Checking)
    });
    println!("Versi       : {:?} dalam {} ms", harness.state().update(), took.as_millis());
    assert_ne!(harness.state().update(), &UpdateState::Failed);
    harness.key_press(Key::Escape);
    idle(&mut harness, Duration::from_millis(300));

    // Lagu berbahasa Jepang, supaya bacaan Latin dan terjemahannya sama-sama ada.
    harness.get_by_role(Role::TextInput).click();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text("yoasobi yoru ni kakeru");
    harness.step();
    harness.key_press(Key::Enter);
    pump(&mut harness, "mendapat hasil cari", Duration::from_secs(40), |app| {
        app.search().is_some_and(|search| !search.songs.is_loading())
    });
    let song = match &harness.state().search().expect("pencarian ada").songs {
        Load::Ready(songs) => songs.first().expect("lagunya ditemukan").clone(),
        other => panic!("lagu tidak termuat: {other:?}"),
    };
    click(&mut harness, &row_label(&song));
    pump(&mut harness, "memutar lagu", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.status == Status::Playing || snapshot.trouble.is_some()
    });
    assert_eq!(snapshot(&harness).trouble, None, "lagu gagal dimuat");

    // Equalizer menyala di tengah lagu tanpa memutusnya.
    open_settings(&mut harness, "Equalizer");
    harness.get_by_role_and_label(Role::Switch, "Bas tebal").click();
    idle(&mut harness, Duration::from_millis(300));
    let gains = harness.state().settings().gains;
    assert!(harness.state().settings().equalizer && gains[0] > 0.0, "equalizer menyala: {gains:?}");
    let before = snapshot(&harness).position;
    idle(&mut harness, Duration::from_millis(1500));
    let now = snapshot(&harness);
    assert_eq!((now.trouble, now.status), (None, Status::Playing));
    let moved = now.position.saturating_sub(before);
    assert!(moved > Duration::from_millis(900) && moved < Duration::from_millis(2300), "maju {moved:?}");
    // Pitanya disimpan setelah dua detik tidak digeser lagi.
    idle(&mut harness, Duration::from_millis(700));
    let saved = data.store().load_settings();
    assert!(saved.equalizer && saved.gains == gains, "equalizer tersimpan: {:?}", saved.gains);
    println!("Equalizer   : Bas tebal tersimpan, lagu maju {} ms dalam 1500 ms", moved.as_millis());
    harness.key_press(Key::Escape);
    idle(&mut harness, Duration::from_millis(300));

    // Lirik, terjemahannya, dan bacaan Latinnya.
    press(&mut harness, "Buka Sedang diputar");
    let id = song.video_id.clone();
    pump(&mut harness, "mencari lirik", Duration::from_secs(30), |app| {
        app.lyrics(&id).is_some_and(|lyrics| !lyrics.is_loading())
    });
    println!("Lirik       : {}", lyrics_summary(harness.state().lyrics(&id).expect("lirik diminta")));
    let has_words = matches!(
        harness.state().lyrics(&id),
        Some(Load::Ready(Some(found))) if found.lyrics != Lyrics::Instrumental
    );
    if !has_words {
        println!("Terjemahan  : lagu ini belum punya lirik, terjemahannya tidak bisa diuji di sesi ini");
        return;
    }
    harness.get_by_role_and_label(Role::Switch, "Terjemahan").click();
    let took = pump(&mut harness, "menerjemahkan", Duration::from_secs(40), |app| {
        app.translation(&id).is_some_and(|translation| !translation.is_loading())
    });
    match harness.state().translation(&id) {
        Some(Load::Ready(translation)) => {
            let filled = translation.lines.iter().flatten().count();
            let (all, from) = (translation.lines.len(), &translation.from);
            println!("Terjemahan  : {filled} dari {all} baris, dari bahasa {from}, dalam {} ms", took.as_millis());
        }
        other => println!("Terjemahan  : {}", other.and_then(Load::failure).map_or("gagal", |(_, detail)| detail)),
    }
    if harness.query_by_role_and_label(Role::Switch, "Latin").is_some() {
        harness.get_by_role_and_label(Role::Switch, "Latin").click();
        let took = pump(&mut harness, "membuat bacaan Latin", Duration::from_secs(40), |app| {
            app.latin(&id).is_some_and(|latin| !latin.is_loading())
        });
        println!("Latin       : {} dalam {} ms", latin_summary(harness.state().latin(&id)), took.as_millis());
    }
    let saved = data.store().load_settings();
    assert!(saved.translate, "pilihan terjemahan tersimpan");

    // Mini player dan kembali lagi.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    idle(&mut harness, Duration::from_millis(300));
    assert!(harness.state().is_mini());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::M);
    idle(&mut harness, Duration::from_millis(300));
    assert!(!harness.state().is_mini());
}

/// Mengetik `text` di kolom cari, dan mengembalikan lagu-lagu yang ketemu.
fn search_songs(harness: &mut Harness, text: &str) -> Vec<Song> {
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text(text);
    harness.step();
    harness.key_press(Key::Enter);
    pump(harness, "mendapat hasil cari", Duration::from_secs(40), |app| {
        app.search().is_some_and(|search| !search.songs.is_loading())
    });
    match &harness.state().search().expect("pencarian ada").songs {
        Load::Ready(songs) => songs.clone(),
        other => panic!("lagunya tidak termuat: {other:?}"),
    }
}

/// Mengeklik baris `song`, dan menunggu sampai lagunya berjalan.
fn play_row(harness: &mut Harness, song: &Song) -> Duration {
    click(harness, &row_label(song));
    let took = pump(harness, "memutar lagu", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        let ours = snapshot.song.is_some_and(|playing| playing.video_id == song.video_id);
        ours && (snapshot.status == Status::Playing || snapshot.trouble.is_some())
    });
    assert_eq!(snapshot(harness).trouble, None);
    took
}

#[test]
#[ignore = "butuh internet dan perangkat suara, lihat keterangan di atas berkas ini"]
fn a_related_song_is_played_and_the_bar_leads_home() {
    let folder = std::env::var_os("BFTX_MUSIK_POTRET").map(PathBuf::from);
    let mut builder = Harness::builder().with_size(TALL).allow_missing_glyphs();
    if folder.is_some() {
        builder = alat::painted(builder);
    }
    let data = DataFolder::new("terkait");
    data.store().save_settings(&quiet()).expect("folder data sementara bisa ditulis");
    let mut harness = open(builder, data.store());
    harness.state().player().set_volume(0.0);
    let song = search_songs(&mut harness, "hindia evaluasi").remove(0);
    play_row(&mut harness, &song);

    press(&mut harness, "Buka Sedang diputar");
    idle(&mut harness, Duration::from_millis(300));
    press(&mut harness, "Terkait");
    let took = pump(&mut harness, "memuat lagu terkait", Duration::from_secs(40), |app| {
        app.related(&song.video_id).is_some_and(|related| !related.is_loading())
    });
    let shelves = match harness.state().related(&song.video_id) {
        Some(Load::Ready(shelves)) => shelves.clone(),
        other => panic!("yang terkait tidak termuat: {other:?}"),
    };
    println!("Terkait     : {} rak dalam {} ms", shelves.len(), took.as_millis());
    for shelf in &shelves {
        println!("  {:<34}: {} kartu, lagu semua: {}", shelf.title, shelf.cards.len(), shelf.songs().is_some());
    }
    idle(&mut harness, Duration::from_millis(600));
    portrait(&mut harness, folder.as_deref(), "terkait", WINDOW);

    let similar = shelves.first().and_then(|shelf| shelf.songs()).expect("rak pertamanya berisi lagu");
    assert!(similar.iter().all(|found| found.video_id != song.video_id), "lagunya sendiri tidak ikut");
    let took = play_row(&mut harness, similar[1]);
    let now = snapshot(&harness);
    assert_eq!((now.index, now.queue_len >= similar.len()), (1, true), "antreannya seisi raknya");
    println!("Putar       : lagu kedua dari sana berjalan dalam {} ms", took.as_millis());

    press(&mut harness, "Kembali ke Beranda");
    idle(&mut harness, Duration::from_millis(400));
    assert_eq!(harness.state().route(), &Route::Home);
    assert_eq!(snapshot(&harness).status, Status::Playing, "lagunya tetap berjalan");
    portrait(&mut harness, folder.as_deref(), "terkait-beranda", WINDOW);
    press(&mut harness, "Buka Sedang diputar");
    idle(&mut harness, Duration::from_millis(300));
    assert_eq!(harness.state().route(), &Route::Playing);
    println!("Beranda     : terbuka dari bilah pemutar, dan kembali lagi ke Sedang diputar");
}

/// Folder data untuk bagian kedua [`saved_songs_play_without_internet`].
const WITHOUT_INTERNET: &str = "BFTX_MUSIK_UJI_TANPA_INTERNET";

#[test]
#[ignore = "butuh internet dan perangkat suara, lihat keterangan di atas berkas ini"]
fn saved_songs_play_without_internet() {
    if let Some(folder) = std::env::var_os(WITHOUT_INTERNET) {
        return play_without_internet(Store::at(folder.into()));
    }
    let data = DataFolder::new("offline");
    data.store().save_settings(&quiet()).expect("folder data sementara bisa ditulis");
    let mut harness = open(Harness::builder().with_size(TALL).allow_missing_glyphs(), data.store());
    harness.state().player().set_volume(0.0);
    let mut songs = search_songs(&mut harness, "hindia evaluasi");
    songs.truncate(2);

    // Lagu pertama disimpan dari bilah pemutar, lagu kedua dari menunya.
    play_row(&mut harness, &songs[0]);
    press(&mut harness, "Simpan offline");
    harness.get_by_role_and_label(Role::Button, &row_label(&songs[1])).hover();
    idle(&mut harness, Duration::from_millis(200));
    press(&mut harness, &format!("Menu {}", songs[1].title));
    idle(&mut harness, Duration::from_millis(200));
    harness.get_by_role_and_label(Role::MenuItem, "Simpan offline").click();
    for (number, song) in songs.iter().enumerate() {
        let took = pump(&mut harness, "menyimpan lagu", Duration::from_secs(90), |app| {
            app.offline().of(&song.video_id) == Kept::Yes
        });
        println!("Simpan      : lagu ke-{} dalam {} ms", number + 1, took.as_millis());
    }
    let playing = snapshot(&harness);
    assert_eq!((playing.trouble, playing.status), (None, Status::Playing), "lagunya tetap berjalan");
    let folder = data.0.join("offline");
    let sizes = |kind: &str| -> Vec<u64> {
        let entries = std::fs::read_dir(&folder).expect("foldernya ada").flatten();
        let ours = entries.filter(|entry| entry.path().extension().is_some_and(|found| found == kind));
        ours.map(|entry| entry.metadata().expect("ukurannya terbaca").len()).collect()
    };
    println!(
        "Berkas      : {:?} KB lagu, {} sampul, {} lirik",
        sizes("lagu").iter().map(|size| size / 1024).collect::<Vec<_>>(),
        sizes("gambar").len(),
        sizes("lirik").len()
    );
    assert_eq!(sizes("lagu").len(), 2);
    drop(harness);

    // Dibuka lagi di proses lain yang semua sambungannya ditolak.
    let again = Command::new(std::env::current_exe().expect("letak ujinya diketahui"))
        .args(["--ignored", "--exact", "saved_songs_play_without_internet", "--nocapture"])
        .env(WITHOUT_INTERNET, &data.0)
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .status();
    assert!(again.expect("ujinya bisa dijalankan lagi").success());
}

fn play_without_internet(store: Store) {
    let mut harness = open(Harness::builder().with_size(TALL).allow_missing_glyphs(), store);
    harness.state().player().set_volume(0.0);
    pump(&mut harness, "gagal memuat beranda", Duration::from_secs(40), |app| {
        matches!(app.home(), Load::Failed { offline: true, .. })
    });
    press(&mut harness, "Lagu offline");
    idle(&mut harness, Duration::from_millis(400));
    assert_eq!(harness.state().route(), &Route::Library);
    let songs = harness.state().offline().songs.clone();
    assert_eq!(songs.len(), 2);

    // Yang terakhir diminta paling atas.
    click(&mut harness, &row_label(&songs[0]));
    for (number, song) in songs.iter().enumerate() {
        let took = pump(&mut harness, "memutar lagu", Duration::from_secs(20), |app| {
            let snapshot = app.player().snapshot();
            snapshot.song.is_some_and(|playing| playing.video_id == song.video_id)
                && (snapshot.status == Status::Playing || snapshot.trouble.is_some())
        });
        let started = snapshot(&harness);
        assert_eq!((started.trouble, started.downloaded), (None, 1.0));
        let total = started.duration.expect("panjangnya diketahui");
        harness.state().player().seek(total / 2);
        pump(&mut harness, "melompat", Duration::from_secs(5), |app| app.player().snapshot().position > total / 2);
        idle(&mut harness, Duration::from_millis(600));
        let moved = snapshot(&harness).position;
        assert!(moved > total / 2 + Duration::from_millis(400), "jalan terus dari {total:?}: {moved:?}");
        println!("Offline     : lagu ke-{} mulai dalam {} ms, lompatannya berhasil", number + 1, took.as_millis());
        if number == 0 {
            press(&mut harness, "Lagu berikutnya");
        }
    }

    press(&mut harness, "Buka Sedang diputar");
    let id = songs[1].video_id.clone();
    pump(&mut harness, "mencari lirik", Duration::from_secs(30), |app| {
        app.lyrics(&id).is_some_and(|lyrics| !lyrics.is_loading())
    });
    println!("Lirik       : {}", lyrics_summary(harness.state().lyrics(&id).expect("lirik diminta")));
    let (covers, _) = settle_covers(&mut harness);
    println!("Sampul      : {covers} gambar tampil");
    assert!(covers > 0, "sampulnya ikut tersimpan");
}
