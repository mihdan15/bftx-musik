//! Uji alur nyata lewat aplikasi yang sebenarnya: cari di YouTube Music,
//! putar, jeda, lompat, lagu berikutnya.
//!
//! Butuh internet dan perangkat suara, jadi tidak ikut `cargo test` biasa:
//!
//! ```text
//! cargo test -p bftx-musik-app --test alur -- --ignored --nocapture
//! ```
//!
//! Volumenya nol sejak sebelum lagu pertama. Tidak ada suara yang keluar.
//! Kalau `BFTX_MUSIK_POTRET` diisi nama folder, jendelanya digambar ke PNG di
//! sana pada akhir uji.

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_app::App;
use bftx_musik_app::view::Results;
use bftx_musik_core::model::Song;
use bftx_musik_core::player::{Snapshot, Status};
use eframe::egui::{Key, Role, Theme, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

/// Menjalankan bingkai demi bingkai sampai `done` terpenuhi, lalu satu bingkai
/// lagi supaya yang tergambar sudah memakai keadaan terbaru. Mengembalikan
/// lama menunggunya.
fn pump(harness: &mut Harness<'_, App>, what: &str, limit: Duration, done: impl Fn(&App) -> bool) -> Duration {
    let started = Instant::now();
    loop {
        harness.step();
        if done(harness.state()) {
            let took = started.elapsed();
            harness.step();
            return took;
        }
        assert!(
            started.elapsed() < limit,
            "tidak kunjung {what}: {:?}, hasil cari {}",
            harness.state().player().snapshot(),
            describe(harness.state().results()),
        );
        thread::sleep(Duration::from_millis(30));
    }
}

/// Menjalankan bingkai selama `time`, seperti jendela yang dibiarkan terbuka.
fn idle(harness: &mut Harness<'_, App>, time: Duration) {
    let started = Instant::now();
    while started.elapsed() < time {
        harness.step();
        thread::sleep(Duration::from_millis(30));
    }
}

fn describe(results: &Results) -> String {
    match results {
        Results::None => "belum ada".to_owned(),
        Results::Searching { query } => format!("sedang mencari {query}"),
        Results::Found { songs, .. } => format!("{} lagu", songs.len()),
        Results::Failed { detail, .. } => format!("gagal: {detail}"),
    }
}

fn snapshot(harness: &Harness<'_, App>) -> Snapshot {
    harness.state().player().snapshot()
}

fn row_label(song: &Song) -> String {
    format!("{}, {}", song.title, song.artist_line())
}

fn press(harness: &mut Harness<'_, App>, button: &str) {
    harness.get_by_role_and_label(Role::Button, button).click();
}

/// Lagu terpotong karena YouTube menolak sisa berkasnya. Itu batasan yang
/// sudah dicatat di README, bukan salah aplikasi.
fn refused_by_youtube(snapshot: &Snapshot) -> bool {
    snapshot.trouble.as_ref().is_some_and(|trouble| trouble.detail.contains("403"))
}

#[test]
#[ignore = "butuh internet dan perangkat suara, lihat keterangan di atas berkas ini"]
fn search_play_pause_seek_next() {
    let folder = std::env::var("BFTX_MUSIK_POTRET").ok().map(PathBuf::from);
    // Judul lagu sungguhan bisa memakai aksara di luar font bawaan uji ini.
    let mut builder =
        Harness::builder().with_size(vec2(1000.0, 680.0)).with_theme(Theme::Light).allow_missing_glyphs();
    if folder.is_some() {
        builder = builder.wgpu();
    }
    let mut harness = builder.build_eframe(|creation| App::new(&creation.egui_ctx));

    // Senyap dulu, sebelum ada lagu.
    harness.state().player().set_volume(0.0);
    pump(&mut harness, "senyap", Duration::from_secs(5), |app| app.player().snapshot().volume == 0.0);

    // Cari.
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text("hindia evaluasi");
    harness.step();
    harness.key_press(Key::Enter);
    let took = pump(&mut harness, "mendapat hasil cari", Duration::from_secs(30), |app| {
        !matches!(app.results(), Results::None | Results::Searching { .. })
    });
    let songs = match harness.state().results() {
        Results::Found { songs, .. } => songs.clone(),
        other => panic!("pencarian tidak berhasil: {}", describe(other)),
    };
    println!("Cari        : {} lagu dalam {} ms", songs.len(), took.as_millis());
    assert!(songs.len() >= 2, "butuh paling sedikit dua lagu untuk menguji lagu berikutnya");
    let first = &songs[0];
    println!("Lagu pertama: {} ({})", row_label(first), first.video_id);

    // Putar lagu pertama dengan mengklik barisnya.
    harness.get_all_by_label(&row_label(first)).next().expect("baris lagu pertama ada").click();
    let took = pump(&mut harness, "memutar lagu pertama", Duration::from_secs(40), |app| {
        let snapshot = app.player().snapshot();
        snapshot.status == Status::Playing || snapshot.trouble.is_some()
    });
    let started = snapshot(&harness);
    assert_eq!(started.trouble, None, "lagu pertama gagal dimuat");
    assert_eq!(started.song.as_ref().map(|song| song.video_id.as_str()), Some(first.video_id.as_str()));
    assert_eq!((started.index, started.queue_len, started.volume), (0, songs.len(), 0.0));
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
    assert!(moved > Duration::from_millis(900) && moved < Duration::from_millis(2300), "maju {moved:?} dalam 1,5 detik");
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

    // Lompat ke tengah lagu dengan mengklik batang posisi. Selama lompatan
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

    if let Some(folder) = folder {
        std::fs::create_dir_all(&folder).expect("folder tujuan bisa dibuat");
        let image = harness.render().expect("bingkai bisa digambar");
        image.save(folder.join("alur-nyata.png")).expect("PNG bisa disimpan");
    }
}
