//! Mengukur berapa lama sebuah lagu mulai diputar sejak dipilih. Volumenya nol
//! sejak sebelum lagu pertama, jadi tidak ada suara yang keluar.
//!
//! ```text
//! cargo run --release -p bftx-musik-core --example mulai -- <kata kunci> [jumlah lagu]
//! ```

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::Engine;
use bftx_musik_core::player::{Player, Snapshot, Status};

fn main() {
    let mut args = std::env::args().skip(1);
    let query = args.next().unwrap_or_else(|| "hindia".to_owned());
    let count = args.next().and_then(|text| text.parse().ok()).unwrap_or(4);

    // Kata kunci dicari dengan mesin lain, supaya sambungan mesin yang diukur
    // masih kosong seperti di aplikasi yang baru dibuka.
    let mut songs = match Engine::new().search_songs(&query) {
        Ok(songs) => songs,
        Err(err) => return eprintln!("Pencarian gagal: {err}"),
    };
    songs.truncate(count);

    println!("Mesin saja, tanpa persiapan apa pun:");
    let engine = Engine::new();
    for (index, song) in songs.iter().enumerate() {
        let start = Instant::now();
        let resolved = match engine.resolve(&song.video_id) {
            Ok(resolved) => resolved,
            Err(err) => {
                println!("  lagu {}: gagal setelah {} ms: {err}", index + 1, start.elapsed().as_millis());
                continue;
            }
        };
        let addressed = start.elapsed();
        let opened = engine.open_audio(&resolved);
        let total = start.elapsed();
        match opened {
            Ok(_) => println!(
                "  lagu {}: {} ms (alamat {}, audio {})",
                index + 1,
                total.as_millis(),
                addressed.as_millis(),
                (total - addressed).as_millis(),
            ),
            Err(err) => println!("  lagu {}: audio gagal setelah {} ms: {err}", index + 1, total.as_millis()),
        }
    }

    println!("Lewat pemutar, seperti di aplikasi:");
    let engine = Arc::new(Engine::new());
    let player = Player::for_engine(Arc::clone(&engine), |_| {});
    player.set_volume(0.0);
    let start = Instant::now();
    engine.warm_up();
    println!("  menyambung saat aplikasi dibuka: {} ms", start.elapsed().as_millis());
    for (index, song) in songs.iter().enumerate() {
        player.play(vec![song.clone()], 0);
        report(&player, &format!("lagu {} diklik", index + 1), |now| {
            now.song.as_ref().is_some_and(|now| now.video_id == song.video_id)
        });
    }
    for index in 1..songs.len() {
        if index == 1 {
            player.play(songs.clone(), 0);
            wait(&player, |now| now.queue_len > 1);
        }
        thread::sleep(Duration::from_secs(4));
        player.next();
        report(&player, &format!("lagu {} lewat tombol berikutnya", index + 1), |now| now.index == index);
    }
}

fn report(player: &Player, what: &str, wanted: impl Fn(&Snapshot) -> bool) {
    let start = Instant::now();
    match wait(player, wanted) {
        Some(trouble) => println!("  {what}: gagal setelah {} ms: {trouble}", start.elapsed().as_millis()),
        None => println!("  {what}: {} ms", start.elapsed().as_millis()),
    }
}

/// Menunggu sampai lagu yang memenuhi `wanted` diputar. Berisi sebabnya kalau
/// gagal.
fn wait(player: &Player, wanted: impl Fn(&Snapshot) -> bool) -> Option<String> {
    loop {
        let now = player.snapshot();
        if wanted(&now) {
            match (now.status, now.trouble) {
                (Status::Playing, _) => return None,
                (_, Some(trouble)) => return Some(trouble.detail),
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(2));
    }
}
