//! Alat baris perintah untuk mencoba mesin BFTX Musik.

use std::fs::File;
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::decode::{AudioSource, DecodeReport};
use bftx_musik_core::model::{ResolveSource, Resolved, Song, is_video_id};
use bftx_musik_core::output::Output;
use bftx_musik_core::{Engine, Error};

const HELP: &str = "\
Pemakaian: bftx-musik-cli <perintah> [pilihan] <lagu>

Perintah:
  cari <kata kunci>           Cari lagu di YouTube Music
  alamat <lagu>               Tampilkan format audio yang dipilih untuk sebuah lagu
  periksa <lagu atau berkas>  Dekode seluruh lagu tanpa suara dan tampilkan hasil ukurnya
  putar <lagu>                Putar lagu

<lagu> adalah ID video 11 karakter atau kata kunci. Kata kunci memakai hasil
pencarian pertama.

Pilihan:
  --json            Keluaran JSON (cari, alamat, periksa)
  --ytdlp           Cari alamat audio lewat yt-dlp, bukan langsung ke YouTube
  --volume <0-100>  Volume awal untuk putar. Bawaan 60
  --mulai <detik>   Mulai memutar dari detik ini

Saat memutar, ketik lalu tekan Enter:
  j           jeda atau lanjut
  s <detik>   lompat ke detik tertentu
  v <0-100>   ubah volume
  q           berhenti
";

/// Pesan galat yang ditampilkan ke pengguna.
struct Failure(String);

impl From<Error> for Failure {
    fn from(err: Error) -> Failure {
        Failure(err.to_string())
    }
}

impl From<std::io::Error> for Failure {
    fn from(err: std::io::Error) -> Failure {
        Failure(err.to_string())
    }
}

impl From<serde_json::Error> for Failure {
    fn from(err: serde_json::Error) -> Failure {
        Failure(err.to_string())
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Failure {
        Failure(message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Failure {
        Failure(message.to_owned())
    }
}

type Outcome<T = ()> = Result<T, Failure>;

struct Options {
    json: bool,
    ytdlp: bool,
    /// Volume awal, 0 sampai 100.
    volume: u8,
    start: Option<Duration>,
    /// Kata-kata setelah perintah: kata kunci, ID lagu, atau letak berkas.
    words: Vec<String>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure(message)) => {
            eprintln!("Gagal: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Outcome {
    let (command, options) = parse_args(std::env::args().skip(1))?;
    match command.as_str() {
        "cari" => search(&options),
        "alamat" => address(&options),
        "periksa" => check(&options),
        "putar" => play(&options),
        "bantuan" => {
            print!("{HELP}");
            Ok(())
        }
        other => Err(format!("perintah tidak dikenal: {other}. Jalankan tanpa perintah untuk melihat bantuan").into()),
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Outcome<(String, Options)> {
    let mut command = None;
    let mut options = Options { json: false, ytdlp: false, volume: 60, start: None, words: Vec::new() };

    while let Some(arg) = args.next() {
        if let Some(flag) = arg.strip_prefix("--") {
            match flag {
                "json" => options.json = true,
                "ytdlp" => options.ytdlp = true,
                "help" => command = Some("bantuan".to_owned()),
                "volume" => {
                    let value = args.next().unwrap_or_default();
                    options.volume = parse_volume(&value).ok_or("--volume butuh angka 0 sampai 100")?;
                }
                "mulai" => {
                    let value = args.next().unwrap_or_default();
                    options.start = Some(parse_seconds(&value).ok_or("--mulai butuh jumlah detik, misalnya 90")?);
                }
                _ => return Err(format!("pilihan tidak dikenal: {arg}").into()),
            }
        } else if command.is_none() {
            command = Some(arg);
        } else {
            options.words.push(arg);
        }
    }

    Ok((command.unwrap_or_else(|| "bantuan".to_owned()), options))
}

fn parse_volume(text: &str) -> Option<u8> {
    text.parse::<u8>().ok().filter(|volume| *volume <= 100)
}

fn parse_seconds(text: &str) -> Option<Duration> {
    Duration::try_from_secs_f64(text.parse::<f64>().ok()?).ok()
}

/// Kata kunci atau ID lagu dari baris perintah.
fn query(options: &Options) -> Outcome<String> {
    let query = options.words.join(" ");
    if query.trim().is_empty() {
        return Err("tulis kata kunci atau ID lagu setelah perintah".into());
    }
    Ok(query)
}

/// ID 11 karakter dipakai apa adanya. Selain itu dicari, dan hasil pertama
/// yang dipakai.
fn find_song(engine: &Engine, query: &str) -> Outcome<(String, Option<Song>)> {
    if is_video_id(query) {
        return Ok((query.to_owned(), None));
    }
    let song = engine
        .search_songs(query)?
        .into_iter()
        .next()
        .ok_or_else(|| format!("tidak ada lagu untuk \"{query}\""))?;
    Ok((song.video_id.clone(), Some(song)))
}

fn resolve(engine: &Engine, video_id: &str, options: &Options) -> Outcome<(Resolved, Duration)> {
    let started = Instant::now();
    let resolved =
        if options.ytdlp { engine.resolve_with_ytdlp(video_id)? } else { engine.resolve(video_id)? };
    Ok((resolved, started.elapsed()))
}

fn search(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let started = Instant::now();
    let songs = engine.search_songs(&query)?;
    let took = started.elapsed();

    if options.json {
        println!("{}", serde_json::to_string_pretty(&songs)?);
        return Ok(());
    }
    if songs.is_empty() {
        println!("Tidak ada lagu untuk \"{query}\".");
        return Ok(());
    }
    for (index, song) in songs.iter().enumerate() {
        println!("{:>2}. {}", index + 1, song.title);
        println!("    {}", song_details(song));
    }
    println!("\n{} lagu dalam {} ms.", songs.len(), took.as_millis());
    Ok(())
}

fn address(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let (video_id, _) = find_song(&engine, &query)?;
    let (resolved, took) = resolve(&engine, &video_id, options)?;

    if options.json {
        println!("{}", serde_json::to_string_pretty(&resolved)?);
    } else {
        print_resolved(&resolved, took);
    }
    Ok(())
}

fn check(options: &Options) -> Outcome {
    let query = query(options)?;
    let path = Path::new(&query);

    // `took` menghitung dari membuka audio sampai sampel terakhir terdekode.
    let (report, took) = if path.is_file() {
        let opened = Instant::now();
        let source = AudioSource::open(Box::new(File::open(path)?))?;
        let report = source.measure();
        if !options.json {
            println!("Berkas      : {}", path.display());
        }
        (report, opened.elapsed())
    } else {
        let engine = Engine::new();
        let (video_id, _) = find_song(&engine, &query)?;
        let (resolved, resolve_took) = resolve(&engine, &video_id, options)?;
        let opened = Instant::now();
        let (source, progress) = engine.open_audio(&resolved)?;
        let ready = opened.elapsed();
        let report = source.measure();
        let took = opened.elapsed();
        if !options.json {
            print_resolved(&resolved, resolve_took);
            println!("Suara siap  : {} ms setelah alamat didapat", ready.as_millis());
            println!(
                "Terunduh    : {} dari {} byte",
                progress.downloaded_bytes(),
                progress.total_bytes()
            );
        }
        (report, took)
    };

    if options.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report, took);
    }
    if report.passed() { Ok(()) } else { Err("pemeriksaan audio tidak lulus".into()) }
}

fn play(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let (video_id, _) = find_song(&engine, &query)?;
    let (resolved, took) = resolve(&engine, &video_id, options)?;
    print_resolved(&resolved, took);

    let opened = Instant::now();
    let (source, progress) = engine.open_audio(&resolved)?;
    // Dibulatkan, supaya sama dengan durasi yang ditampilkan YouTube.
    let total = source.duration().map(|total| total.as_secs_f64().round() as u64);
    let mut output = Output::open()?;
    output.set_volume(f32::from(options.volume) / 100.0);
    output.play(source);
    println!("Suara siap  : {} ms setelah alamat didapat", opened.elapsed().as_millis());
    if let Some(start) = options.start {
        let sought = Instant::now();
        output.seek(start)?;
        println!("Lompat      : ke {} dalam {} ms", clock(start.as_secs()), sought.elapsed().as_millis());
    }
    println!("Ketik j (jeda atau lanjut), s <detik>, v <0-100>, atau q, lalu tekan Enter.");

    let lines = read_lines();
    let mut stopped = false;
    'playing: while !output.is_finished() {
        loop {
            match lines.try_recv() {
                Ok(line) => {
                    if let Action::Quit = handle_line(&mut output, &line) {
                        stopped = true;
                        break 'playing;
                    }
                }
                Err(TryRecvError::Empty) => break,
                // Masukan sudah tertutup. Lagu yang sedang berjalan diteruskan
                // sampai habis. Lagu yang dijeda tidak akan pernah dilanjutkan,
                // jadi pemutaran berhenti di sini.
                Err(TryRecvError::Disconnected) => {
                    if output.is_paused() {
                        stopped = true;
                        break 'playing;
                    }
                    break;
                }
            }
        }

        let position = clock(output.position().as_secs());
        let length = total.map(clock).unwrap_or_else(|| "?".to_owned());
        let downloaded = progress.downloaded_bytes() * 100 / progress.total_bytes().max(1);
        let volume = (output.volume() * 100.0).round() as u8;
        let state = if output.is_paused() { "jeda " } else { "putar" };
        print!("\r{state} {position} / {length}   terunduh {downloaded}%   volume {volume}   ");
        std::io::stdout().flush()?;
        thread::sleep(Duration::from_millis(250));
    }
    println!();

    // Galat dekode hanya dilaporkan kalau lagu berhenti sendiri. Unduhan
    // dibatalkan sebelum pemutaran dihentikan, supaya utas suara yang sedang
    // menunggu data langsung terbebas.
    let failure = if stopped { None } else { output.failure() };
    progress.cancel();
    output.stop();

    match (progress.error(), failure) {
        (Some(message), _) => Err(format!("unduhan audio berhenti: {message}").into()),
        (None, Some(message)) => Err(format!("lagu berhenti sebelum selesai: {message}").into()),
        (None, None) => Ok(()),
    }
}

enum Action {
    Continue,
    Quit,
}

/// Menjalankan satu baris perintah yang diketik saat lagu diputar.
fn handle_line(output: &mut Output, line: &str) -> Action {
    let mut words = line.split_whitespace();
    match (words.next(), words.next()) {
        (None, _) => {}
        (Some("q"), _) => return Action::Quit,
        (Some("j"), _) => {
            if output.is_paused() {
                output.resume();
            } else {
                output.pause();
            }
        }
        (Some("s"), Some(value)) => match parse_seconds(value) {
            Some(position) => {
                if let Err(err) = output.seek(position) {
                    println!("\n{err}");
                }
            }
            None => println!("\nTulis s diikuti jumlah detik, misalnya: s 90"),
        },
        (Some("v"), Some(value)) => match parse_volume(value) {
            Some(volume) => output.set_volume(f32::from(volume) / 100.0),
            None => println!("\nTulis v diikuti angka 0 sampai 100, misalnya: v 40"),
        },
        _ => println!("\nYang dikenal: j, s <detik>, v <0-100>, q"),
    }
    Action::Continue
}

/// Membaca baris dari papan ketik di utas sendiri, supaya pemutaran tidak
/// berhenti menunggu ketikan.
fn read_lines() -> Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}

fn song_details(song: &Song) -> String {
    let mut parts = vec![song.artist_line()];
    if let Some(album) = &song.album {
        parts.push(album.name.clone());
    }
    if let Some(seconds) = song.duration_secs {
        parts.push(clock(u64::from(seconds)));
    }
    if song.explicit {
        parts.push("eksplisit".to_owned());
    }
    parts.push(song.video_id.clone());
    parts.retain(|part| !part.is_empty());
    parts.join(" | ")
}

fn print_resolved(resolved: &Resolved, took: Duration) {
    let format = &resolved.format;
    let unknown = || "tidak diketahui".to_owned();

    println!("Judul       : {}", resolved.title.clone().unwrap_or_else(unknown));
    println!("Penyanyi    : {}", resolved.author.clone().unwrap_or_else(unknown));
    println!(
        "Durasi      : {}",
        resolved.duration_secs.map(|seconds| clock(u64::from(seconds))).unwrap_or_else(unknown)
    );
    println!(
        "Format      : itag {}, {} {}, {} kbps{}{}",
        format.itag,
        format.mime,
        format.codecs,
        (f64::from(format.bitrate) / 1000.0).round(),
        format.sample_rate.map(|rate| format!(", {rate} Hz")).unwrap_or_default(),
        format.channels.map(|count| format!(", {count} kanal")).unwrap_or_default(),
    );
    if let Some(bytes) = format.content_length {
        println!("Ukuran      : {:.2} MB", bytes as f64 / 1_048_576.0);
    }
    if let Some(loudness) = format.loudness_db {
        println!("Kenyaringan : {loudness:+.1} dB dari acuan YouTube");
    }
    if let Some(seconds) = resolved.expires_in_secs {
        println!("Berlaku     : {} jam {} menit lagi", seconds / 3600, seconds % 3600 / 60);
    }
    let source = match resolved.source {
        ResolveSource::InnerTube => "langsung dari YouTube",
        ResolveSource::YtDlp => "lewat yt-dlp",
    };
    println!("Alamat      : {source}, {} ms", took.as_millis());
}

fn print_report(report: &DecodeReport, took: Duration) {
    println!(
        "Bentuk      : {} Hz, {} kanal, {} bingkai",
        report.sample_rate, report.channels, report.frames
    );
    match report.stated_seconds {
        Some(stated) => println!(
            "Panjang     : {:.2} detik terdekode, {:.2} detik menurut berkas",
            report.seconds, stated
        ),
        None => println!("Panjang     : {:.2} detik terdekode", report.seconds),
    }
    println!("Kekerasan   : puncak {:.3}, rata-rata {:.3}", report.peak, report.rms);
    println!("Waktu       : {:.2} detik untuk unduh dan dekode", took.as_secs_f64());
    if let Some(failure) = &report.failure {
        println!("Galat       : {failure}");
    }
    println!("Hasil       : {}", if report.passed() { "lulus" } else { "tidak lulus" });
}

/// Detik menjadi `m:dd` atau `j:mm:dd`.
fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &str) -> Outcome<(String, Options)> {
        parse_args(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn command_and_words() {
        let (command, options) = args("cari hindia evaluasi").ok().unwrap();
        assert_eq!(command, "cari");
        assert_eq!(options.words, ["hindia", "evaluasi"]);
        assert!(!options.json);
        assert_eq!(options.volume, 60);
    }

    #[test]
    fn flags_anywhere() {
        let (command, options) = args("--json putar --volume 0 tulus --mulai 90.5 --ytdlp").ok().unwrap();
        assert_eq!(command, "putar");
        assert_eq!(options.words, ["tulus"]);
        assert!(options.json && options.ytdlp);
        assert_eq!(options.volume, 0);
        assert_eq!(options.start, Some(Duration::from_millis(90_500)));
    }

    #[test]
    fn no_command_means_help() {
        assert_eq!(args("").ok().unwrap().0, "bantuan");
        assert_eq!(args("--help").ok().unwrap().0, "bantuan");
    }

    #[test]
    fn bad_flags_are_refused() {
        assert!(args("putar --volume 101 x").is_err());
        assert!(args("putar --volume").is_err());
        assert!(args("putar --mulai -3 x").is_err());
        assert!(args("putar --mulai inf x").is_err());
        assert!(args("cari --ngawur x").is_err());
    }

    #[test]
    fn clock_text() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(197), "3:17");
        assert_eq!(clock(3723), "1:02:03");
    }

    #[test]
    fn details_line() {
        let song = Song {
            video_id: "_BJpBN9ZReQ".to_owned(),
            title: "Evaluasi".to_owned(),
            artists: vec![bftx_musik_core::model::Named { name: "Hindia".to_owned(), browse_id: None }],
            album: None,
            duration_secs: Some(197),
            thumbnail: None,
            explicit: false,
        };
        assert_eq!(song_details(&song), "Hindia | 3:17 | _BJpBN9ZReQ");
    }
}
