//! Uji pengendali pemutar dengan audio di komputer ini, tanpa jaringan.
//!
//! Butuh perangkat suara, jadi tidak ikut `cargo test` biasa. Uji antreannya
//! juga butuh sebuah berkas M4A berisi AAC yang panjangnya lebih dari dua
//! menit. Uji lainnya memakai audio hening yang dibuat di sini.
//!
//! ```text
//! BFTX_MUSIK_UJI_AUDIO=/letak/lagu.m4a cargo test -p bftx-musik-core --test pemutar -- --ignored
//! ```
//!
//! Volumenya nol sejak sebelum lagu pertama. Tidak ada suara yang keluar.

use std::fs::File;
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::Error;
use bftx_musik_core::decode::AudioSource;
use bftx_musik_core::model::Song;
use bftx_musik_core::player::{Loaded, Loader, Player, Snapshot, Status, TroubleKind};
use bftx_musik_core::queue::Repeat;

const ENV_AUDIO: &str = "BFTX_MUSIK_UJI_AUDIO";
/// ID lagu yang sengaja gagal dimuat.
const BROKEN: &str = "rusak";

fn song(id: &str) -> Song {
    Song {
        video_id: id.to_owned(),
        title: format!("Lagu {id}"),
        artists: Vec::new(),
        album: None,
        duration_secs: None,
        thumbnail: None,
        explicit: false,
    }
}

fn loader(path: PathBuf) -> Loader {
    Arc::new(move |song: &Song| {
        if song.video_id == BROKEN {
            return Err(Error::NoAudioFormat);
        }
        let source = AudioSource::open(Box::new(File::open(&path)?))?;
        Ok(Loaded { source, progress: None, loudness_db: None })
    })
}

/// Menunggu sampai keadaan pemutar memenuhi `wanted`.
fn wait_for(player: &Player, what: &str, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let started = Instant::now();
    loop {
        let snapshot = player.snapshot();
        if wanted(&snapshot) {
            return snapshot;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "tidak kunjung {what}: {snapshot:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn playing(index: usize) -> impl Fn(&Snapshot) -> bool {
    move |snapshot| snapshot.status == Status::Playing && snapshot.index == index
}

#[test]
#[ignore = "butuh perangkat suara dan berkas audio, lihat keterangan di atas berkas ini"]
fn plays_a_queue_from_local_files() {
    let path = PathBuf::from(std::env::var(ENV_AUDIO).expect("isi BFTX_MUSIK_UJI_AUDIO dengan letak berkas M4A"));
    let changes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&changes);
    let player = Player::start(loader(path), move |_| {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    let queue = vec![song("satu"), song("dua")];

    // Senyap dulu, baru putar.
    player.set_volume(0.0);
    wait_for(&player, "senyap", |snapshot| snapshot.volume == 0.0);
    player.play(queue.clone(), 0);
    let started = wait_for(&player, "memutar lagu pertama", playing(0));
    let total = started.duration.expect("panjang lagu terbaca dari berkas");
    assert!(total > Duration::from_secs(120), "berkas uji terlalu pendek: {total:?}");
    assert_eq!(started.song.as_ref().map(|song| song.video_id.as_str()), Some("satu"));
    assert_eq!((started.queue_len, started.downloaded, started.trouble.clone()), (2, 1.0, None));
    assert!(started.has_next() && !started.has_previous());

    // Posisi berjalan mengikuti waktu.
    thread::sleep(Duration::from_millis(600));
    let position = player.snapshot().position;
    assert!(position > Duration::from_millis(300) && position < Duration::from_millis(1500), "posisi {position:?}");

    // Jeda menahan posisi, lanjut menjalankannya lagi.
    player.toggle_pause();
    let paused = wait_for(&player, "terjeda", |snapshot| snapshot.status == Status::Paused);
    thread::sleep(Duration::from_millis(400));
    let still = player.snapshot().position;
    assert!(still.abs_diff(paused.position) < Duration::from_millis(60), "bergerak saat jeda: {still:?}");
    player.seek(Duration::from_secs(60));
    wait_for(&player, "lompat saat jeda", |snapshot| snapshot.position.as_secs() == 60);
    assert_eq!(player.snapshot().status, Status::Paused);
    player.toggle_pause();
    wait_for(&player, "lanjut", |snapshot| snapshot.status == Status::Playing && snapshot.position.as_secs() >= 60);

    // Lompat maju, lalu beberapa lompatan beruntun: yang terakhir yang berlaku.
    player.seek(Duration::from_secs(100));
    wait_for(&player, "lompat ke 1:40", |snapshot| snapshot.position.as_secs() == 100);
    for seconds in [10, 20, 30, 40, 90] {
        player.seek(Duration::from_secs(seconds));
    }
    wait_for(&player, "lompat beruntun", |snapshot| snapshot.position.as_secs() == 90);
    thread::sleep(Duration::from_millis(500));
    assert_eq!(player.snapshot().position.as_secs(), 90, "lompatan lama tidak boleh menimpa yang terakhir");

    // Sebelumnya, saat lagu sudah berjalan lama, mengulang lagu itu.
    player.previous();
    let restarted = wait_for(&player, "mengulang dari awal", |snapshot| snapshot.position < Duration::from_secs(2));
    assert_eq!((restarted.index, restarted.status), (0, Status::Playing));

    // Berikutnya dan sebelumnya berpindah lagu.
    player.next();
    let second = wait_for(&player, "memutar lagu kedua", playing(1));
    assert_eq!(second.song.as_ref().map(|song| song.video_id.as_str()), Some("dua"));
    assert!(!second.has_next() && second.has_previous());
    player.next();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(player.snapshot().index, 1, "tidak ada lagu sesudah yang terakhir");
    player.previous();
    wait_for(&player, "kembali ke lagu pertama", playing(0));

    // Lagu yang habis disusul lagu berikutnya.
    player.seek(total - Duration::from_millis(700));
    let followed = wait_for(&player, "pindah sendiri ke lagu kedua", playing(1));
    assert!(followed.position < Duration::from_secs(2));

    // Lagu terakhir yang habis membuat pemutar diam di akhir lagu, tanpa galat.
    player.seek(total - Duration::from_millis(700));
    let ended = wait_for(&player, "diam setelah lagu terakhir", |snapshot| snapshot.status == Status::Idle);
    assert_eq!((ended.index, ended.trouble.clone()), (1, None));
    assert!(ended.position.abs_diff(total) < Duration::from_millis(50), "posisi akhir {:?}", ended.position);
    assert!(ended.song.is_some(), "lagu terakhir tetap ditampilkan");

    // Tombol putar saat diam mengulang lagu terakhir.
    player.toggle_pause();
    let replayed = wait_for(&player, "mengulang lagu terakhir", playing(1));
    assert!(replayed.position < Duration::from_secs(2));

    // Lompat melewati akhir lagu mengakhiri lagunya.
    player.seek(total + Duration::from_secs(500));
    wait_for(&player, "diam setelah lompat melewati akhir", |snapshot| snapshot.status == Status::Idle);

    // Memilih lagu berkali-kali dengan cepat: yang terakhir yang diputar.
    for index in [0, 1, 0, 1, 0] {
        player.play(queue.clone(), index);
    }
    wait_for(&player, "memutar pilihan terakhir", playing(0));
    thread::sleep(Duration::from_millis(500));
    let settled = player.snapshot();
    assert_eq!((settled.index, settled.status), (0, Status::Playing));
    assert!(settled.position < Duration::from_secs(2));

    // Lagu yang gagal dimuat menghentikan pemutar dan sebabnya tercatat.
    player.play(vec![song(BROKEN), song("satu")], 0);
    let failed = wait_for(&player, "melaporkan gagal muat", |snapshot| snapshot.trouble.is_some());
    assert_eq!(failed.status, Status::Idle);
    assert_eq!(failed.trouble.as_ref().map(|trouble| trouble.kind), Some(TroubleKind::Load));
    assert_eq!(failed.position, Duration::ZERO);

    // Lagu sesudahnya tetap bisa diputar, dan galatnya hilang.
    player.next();
    let recovered = wait_for(&player, "memutar setelah gagal", playing(1));
    assert_eq!(recovered.trouble, None);

    // Volume tercatat dan tetap nol untuk lagu baru.
    assert_eq!(recovered.volume, 0.0);
    assert!(changes.load(Ordering::Relaxed) > 20, "perubahan keadaan harus dikabarkan");

    // Menutup pemutar menghentikan utasnya.
    let token = Arc::new(());
    let held = Arc::clone(&token);
    let short_lived = Player::start(loader(PathBuf::new()), move |_| {
        let _ = &held;
    });
    drop(short_lived);
    let started = Instant::now();
    while Arc::strong_count(&token) > 1 {
        assert!(started.elapsed() < Duration::from_secs(5), "utas pengendali tidak berhenti");
        thread::sleep(Duration::from_millis(10));
    }
    drop(player);
}

/// Audio hening sepanjang `seconds`, berupa aliran ADTS.
fn silence(seconds: f64) -> AudioSource {
    // Satu bingkai AAC-LC stereo 44,1 kHz: 1024 sampel tanpa suara.
    const FRAME: [u8; 9] = [0x21, 0x00, 0x49, 0x90, 0x02, 0x19, 0x00, 0x23, 0x80];
    const LENGTH: usize = 7 + FRAME.len();
    const HEADER: [u8; 7] = [0xff, 0xf1, 0x50, 0x80, (LENGTH >> 3) as u8, ((LENGTH & 7) << 5) as u8 | 0x1f, 0xfc];
    let frames = (seconds * 44_100.0 / 1024.0).ceil() as usize;
    let stream = [&HEADER[..], &FRAME[..]].concat().repeat(frames);
    AudioSource::open_as(Box::new(Cursor::new(stream)), "aac").unwrap()
}

/// Lama pemuat tiruan memuat satu lagu.
const SLOW: Duration = Duration::from_millis(500);

/// Lagu-lagu yang pernah diminta ke pemuat tiruan, berurutan.
type Log = Arc<Mutex<Vec<String>>>;

/// Pemutar senyap dengan pemuat tiruan. Tiap lagu makan waktu [`SLOW`] lalu
/// dijawab `answer`, yang menerima ID lagu dan sudah berapa kali lagu itu
/// diminta sebelumnya.
fn slow_player(answer: impl Fn(&str, usize) -> Result<(), Error> + Send + Sync + 'static) -> (Player, Log) {
    let log = Log::default();
    let seen = Arc::clone(&log);
    let loader: Loader = Arc::new(move |song: &Song| {
        let before = {
            let mut seen = seen.lock().unwrap();
            let before = seen.iter().filter(|id| **id == song.video_id).count();
            seen.push(song.video_id.clone());
            before
        };
        thread::sleep(SLOW);
        answer(&song.video_id, before)?;
        Ok(Loaded { source: silence(60.0), progress: None, loudness_db: None })
    });
    let player = Player::start(loader, |_| {});
    player.set_volume(0.0);
    (player, log)
}

fn asked(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

/// Menunggu sampai pemuat sudah diminta memuat `wanted`, berurutan.
fn wait_asked(log: &Log, wanted: &[&str]) {
    let started = Instant::now();
    while asked(log) != wanted {
        assert!(started.elapsed() < Duration::from_secs(5), "yang diminta {:?}, bukan {wanted:?}", asked(log));
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "butuh perangkat suara"]
fn the_next_song_starts_without_waiting() {
    let (player, log) = slow_player(|_, _| Ok(()));
    player.play(vec![song("satu"), song("dua"), song("tiga")], 0);
    wait_for(&player, "memutar lagu pertama", playing(0));
    wait_asked(&log, &["satu", "dua"]);
    thread::sleep(SLOW + Duration::from_millis(100));

    let started = Instant::now();
    player.next();
    wait_for(&player, "memutar lagu kedua", playing(1));
    assert!(started.elapsed() < SLOW / 2, "makan {:?}", started.elapsed());

    // Lagu ketiga dipilih selagi masih disiapkan: ditunggu, tidak dimuat dua
    // kali.
    wait_asked(&log, &["satu", "dua", "tiga"]);
    player.next();
    wait_for(&player, "memutar lagu ketiga", playing(2));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(asked(&log), ["satu", "dua", "tiga"], "tidak ada lagu sesudah yang terakhir");

    // Kalau diulang semua, sesudah yang terakhir kembali ke yang pertama.
    player.set_repeat(Repeat::All);
    wait_asked(&log, &["satu", "dua", "tiga", "satu"]);
    // Kalau diulang satu lagu, lagu itu sendiri yang disiapkan.
    player.set_repeat(Repeat::One);
    wait_asked(&log, &["satu", "dua", "tiga", "satu", "tiga"]);
}

#[test]
#[ignore = "butuh perangkat suara"]
fn a_song_moved_up_the_queue_plays_next() {
    let (player, log) = slow_player(|_, _| Ok(()));
    player.play(vec![song("satu"), song("dua"), song("tiga")], 0);
    wait_for(&player, "memutar lagu pertama", playing(0));
    wait_asked(&log, &["satu", "dua"]);

    // Lagu ketiga dipindah ke urutan kedua: sekarang dia yang disiapkan, dan
    // lagu yang sedang diputar tidak terganggu.
    let before = player.snapshot().position;
    player.move_song(2, 1);
    wait_asked(&log, &["satu", "dua", "tiga"]);
    let moved = player.snapshot();
    assert_eq!((moved.status, moved.index), (Status::Playing, 0));
    assert!(moved.position >= before);
    thread::sleep(SLOW + Duration::from_millis(100));
    let started = Instant::now();
    player.next();
    let wanted = |id: &'static str| move |now: &Snapshot| now.song.as_ref().is_some_and(|song| song.video_id == id);
    wait_for(&player, "memutar lagu yang dipindah", |now| playing(1)(now) && wanted("tiga")(now));
    assert!(started.elapsed() < SLOW / 2, "makan {:?}", started.elapsed());

    // Lagu yang sedang diputar sendiri juga bisa dipindah.
    player.move_song(1, 0);
    let now = wait_for(&player, "memindah lagu yang diputar", |now| now.index == 0);
    assert!(wanted("tiga")(&now) && now.status == Status::Playing);
    assert_eq!(now.queue.iter().map(|song| song.video_id.as_str()).collect::<Vec<_>>(), ["tiga", "satu", "dua"]);
}

#[test]
#[ignore = "butuh perangkat suara"]
fn a_pressed_song_is_loaded_once() {
    let (player, log) = slow_player(|_, _| Ok(()));
    player.play(vec![song("satu")], 0);
    wait_for(&player, "memutar lagu pertama", playing(0));

    player.prepare(song("ditekan"));
    player.prepare(song("ditekan"));
    // Lagu yang sedang diputar tidak disiapkan lagi.
    player.prepare(song("satu"));
    thread::sleep(SLOW + Duration::from_millis(100));
    let started = Instant::now();
    player.play(vec![song("ditekan")], 0);
    let wanted = |snapshot: &Snapshot| {
        snapshot.status == Status::Playing && snapshot.song.as_ref().is_some_and(|song| song.video_id == "ditekan")
    };
    wait_for(&player, "memutar lagu yang ditekan", wanted);
    assert!(started.elapsed() < SLOW / 2, "makan {:?}", started.elapsed());
    assert_eq!(asked(&log), ["satu", "ditekan"]);
}

#[test]
#[ignore = "butuh perangkat suara"]
fn a_song_that_cannot_be_prepared_waits_for_its_turn() {
    // Lagu kedua gagal saat disiapkan, dan bisa dimuat saat diputar.
    let (player, log) =
        slow_player(|id, before| if id == "dua" && before == 0 { Err(Error::NoAudioFormat) } else { Ok(()) });
    player.play(vec![song("satu"), song("dua")], 0);
    wait_for(&player, "memutar lagu pertama", playing(0));
    thread::sleep(SLOW + Duration::from_millis(700));
    assert_eq!(asked(&log), ["satu", "dua"], "tidak dicoba terus-menerus");
    assert_eq!(player.snapshot().trouble, None);
    player.next();
    wait_for(&player, "memutar lagu kedua", playing(1));
    assert_eq!(asked(&log), ["satu", "dua", "dua"]);
}

#[test]
#[ignore = "butuh perangkat suara"]
fn network_trouble_is_retried_without_a_click() {
    let lost = || Err(Error::Network("putus".to_owned()));
    let (player, log) = slow_player(move |id, before| if id == "putus" || before < 2 { lost() } else { Ok(()) });
    player.play(vec![song("satu")], 0);
    let playing_now = wait_for(&player, "memutar setelah dua kali gagal", playing(0));
    assert_eq!(playing_now.trouble, None);
    assert_eq!(asked(&log), ["satu", "satu", "satu"]);

    // Yang tetap gagal dilaporkan setelah tiga kali.
    player.play(vec![song("putus")], 0);
    let failed = wait_for(&player, "melaporkan gagal muat", |snapshot| snapshot.trouble.is_some());
    assert_eq!(failed.trouble.map(|trouble| trouble.kind), Some(TroubleKind::Load));
    assert_eq!(asked(&log)[3..], ["putus", "putus", "putus"]);

    // Lagu yang ditinggalkan tidak dicoba lagi.
    player.play(vec![song("putus")], 0);
    thread::sleep(SLOW / 2);
    player.play(vec![song("satu")], 0);
    wait_for(&player, "memutar lagu lain", playing(0));
    thread::sleep(SLOW * 2);
    assert_eq!(asked(&log).iter().filter(|id| *id == "putus").count(), 4);
}
