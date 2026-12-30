//! Alat baris perintah untuk mencoba mesin BFTX Musik.

use std::fs::File;
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::decode::{AudioSource, DecodeReport};
use bftx_musik_core::lyrics::{Found, Lyrics, Source};
use bftx_musik_core::model::{
    Card, HomeMusic, Link, Page, ResolveSource, Resolved, SearchKind, Shelf, Song, Target, is_video_id,
};
use bftx_musik_core::offline;
use bftx_musik_core::output::Output;
use bftx_musik_core::translate::{self, language_name};
use bftx_musik_core::update;
use bftx_musik_core::{Engine, Error};

const HELP: &str = "\
Pemakaian: bftx-musik-cli <perintah> [pilihan] <lagu>

Perintah:
  cari <kata kunci>           Cari lagu, album, penyanyi, atau playlist di YouTube Music
  beranda [lokal]             Tampilkan rak-rak beranda, internasional atau lokal
  jelajah [suasana]           Tampilkan halaman jelajah, atau satu suasana atau jenis musiknya
  buka <ID halaman>           Buka halaman album, playlist, atau penyanyi
  alamat <lagu>               Tampilkan format audio yang dipilih untuk sebuah lagu
  periksa <lagu atau berkas>  Dekode seluruh lagu tanpa suara dan tampilkan hasil ukurnya
  putar <lagu>                Putar lagu
  lirik <kata kunci>          Cari lirik lagu di LRCLIB, lalu di YouTube Music
  serupa <lagu>               Tampilkan lagu-lagu serupa dari radio lagu itu
  terkait <lagu>              Tampilkan lagu, playlist, dan penyanyi yang terkait dengan lagu itu
  saran <teks>                Tampilkan saran kata kunci YouTube Music untuk teks itu
  terjemah <teks>             Terjemahkan teks seperti lirik. Baris dipisah tanda /
  hls <lagu>                  Periksa potongan berkas utuh dan dekode versi HLS tanpa suara
  simpan <lagu>               Simpan lagu offline, buka lagi, dan dekode tanpa suara
  versi                       Tampilkan versi ini dan versi terbaru di GitHub

<lagu> adalah ID video 11 karakter atau kata kunci. Kata kunci memakai hasil
pencarian pertama.

<ID halaman> tampil di hasil cari dan beranda. ID album berawalan MPREb_,
playlist berawalan VL, dan penyanyi berawalan UC.

Pilihan:
  --json            Keluaran JSON (cari, beranda, buka, alamat, periksa, serupa, terkait)
  --jenis <jenis>   Yang dicari oleh cari: lagu, album, penyanyi, atau playlist. Bawaan lagu
  --ytdlp           Cari alamat audio lewat yt-dlp, bukan langsung ke YouTube
  --volume <0-100>  Volume awal untuk putar. Bawaan 60
  --mulai <detik>   Mulai memutar dari detik ini
  --teks            Tampilkan isi lirik (lirik). Tanpa ini hanya ringkasannya
  --ytm             Lirik dari YouTube Music saja, tanpa LRCLIB (lirik)
  --ke <kode>       Bahasa tujuan (terjemah), misalnya id, en, atau ja. Bawaan id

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

/// Berapa kartu pertama tiap rak dan lagu pertama tiap halaman yang
/// ditampilkan. Keluaran JSON memuat semuanya.
const SHOWN: usize = 5;

/// Yang dicari oleh perintah `cari`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Songs,
    Links(SearchKind),
}

struct Options {
    json: bool,
    ytdlp: bool,
    wanted: Wanted,
    /// Volume awal, 0 sampai 100.
    volume: u8,
    start: Option<Duration>,
    /// Isi lirik ikut ditampilkan, bukan hanya ringkasannya.
    text: bool,
    /// `lirik` hanya bertanya ke YouTube Music.
    youtube_only: bool,
    /// Kode bahasa tujuan `terjemah`.
    language: String,
    /// Kata-kata setelah perintah: kata kunci, ID lagu, ID halaman, atau
    /// letak berkas.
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
        "beranda" => home(&options),
        "jelajah" => explore(&options),
        "buka" => open_page(&options),
        "alamat" => address(&options),
        "periksa" => check(&options),
        "putar" => play(&options),
        "lirik" => lyrics(&options),
        "serupa" => similar(&options),
        "terkait" => related(&options),
        "saran" => suggestions(&options),
        "terjemah" => translation(&options),
        "versi" => version(),
        "hls" => hls_check(&options),
        "simpan" => offline_check(&options),
        "bantuan" => {
            print!("{HELP}");
            Ok(())
        }
        other => Err(format!("perintah tidak dikenal: {other}. Jalankan tanpa perintah untuk melihat bantuan").into()),
    }
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Outcome<(String, Options)> {
    let mut command = None;
    let mut options = Options {
        json: false,
        ytdlp: false,
        wanted: Wanted::Songs,
        volume: 60,
        start: None,
        text: false,
        youtube_only: false,
        language: "id".to_owned(),
        words: Vec::new(),
    };

    while let Some(arg) = args.next() {
        if let Some(flag) = arg.strip_prefix("--") {
            match flag {
                "json" => options.json = true,
                "ytdlp" => options.ytdlp = true,
                "teks" => options.text = true,
                "ytm" => options.youtube_only = true,
                "ke" => {
                    let value = args.next().unwrap_or_default();
                    if language_name(&value).is_none() {
                        let known: Vec<&str> = translate::LANGUAGES.iter().map(|(code, _)| *code).collect();
                        return Err(format!("--ke butuh salah satu dari: {}", known.join(", ")).into());
                    }
                    options.language = value;
                }
                "help" => command = Some("bantuan".to_owned()),
                "jenis" => {
                    let value = args.next().unwrap_or_default();
                    options.wanted =
                        parse_wanted(&value).ok_or("--jenis butuh salah satu dari: lagu, album, penyanyi, playlist")?;
                }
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

fn parse_wanted(text: &str) -> Option<Wanted> {
    match text {
        "lagu" => Some(Wanted::Songs),
        "album" => Some(Wanted::Links(SearchKind::Albums)),
        "penyanyi" => Some(Wanted::Links(SearchKind::Artists)),
        "playlist" => Some(Wanted::Links(SearchKind::Playlists)),
        _ => None,
    }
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
    let song =
        engine.search_songs(query)?.into_iter().next().ok_or_else(|| format!("tidak ada lagu untuk \"{query}\""))?;
    Ok((song.video_id.clone(), Some(song)))
}

fn resolve(engine: &Engine, video_id: &str, options: &Options) -> Outcome<(Resolved, Duration)> {
    let started = Instant::now();
    let resolved = if options.ytdlp { engine.resolve_with_ytdlp(video_id)? } else { engine.resolve(video_id)? };
    Ok((resolved, started.elapsed()))
}

fn search(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let kind = match options.wanted {
        Wanted::Songs => return search_songs(&engine, &query, options),
        Wanted::Links(kind) => kind,
    };
    let noun = match kind {
        SearchKind::Albums => "album",
        SearchKind::Artists => "penyanyi",
        SearchKind::Playlists => "playlist",
    };
    let started = Instant::now();
    let links = engine.search_links(&query, kind)?;
    let took = started.elapsed();

    if options.json {
        println!("{}", serde_json::to_string_pretty(&links)?);
        return Ok(());
    }
    if links.is_empty() {
        println!("Tidak ada {noun} untuk \"{query}\".");
        return Ok(());
    }
    for (index, link) in links.iter().enumerate() {
        println!("{:>2}. {}", index + 1, link.title);
        println!("    {}", link_details(link));
    }
    println!(
        "\n{} {noun} dalam {} ms. {}.",
        links.len(),
        took.as_millis(),
        image_summary(links.iter().map(|link| link.thumbnail.as_deref()))
    );
    Ok(())
}

fn search_songs(engine: &Engine, query: &str, options: &Options) -> Outcome {
    let started = Instant::now();
    let songs = engine.search_songs(query)?;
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

fn home(options: &Options) -> Outcome {
    let music = match options.words.join(" ").as_str() {
        "" => HomeMusic::World,
        "lokal" => HomeMusic::Local,
        _ => return Err("beranda hanya bisa ditambah kata \"lokal\"".into()),
    };
    let engine = Engine::new();
    let started = Instant::now();
    let shelves = engine.home(music)?;
    let took = started.elapsed();

    if options.json {
        println!("{}", serde_json::to_string_pretty(&shelves)?);
        return Ok(());
    }
    for shelf in &shelves {
        print_shelf(shelf);
    }
    println!("\n{} rak dalam {} ms.", shelves.len(), took.as_millis());
    Ok(())
}

fn explore(options: &Options) -> Outcome {
    let engine = Engine::new();
    let started = Instant::now();
    let page = engine.explore()?;
    let wanted = options.words.join(" ").to_lowercase();
    let shelves = if wanted.is_empty() {
        let moods: Vec<&str> = page.moods.iter().map(|mood| mood.title.as_str()).collect();
        println!("{} suasana dan jenis musik: {}\n", moods.len(), moods.join(", "));
        page.shelves
    } else {
        let mood = page.moods.iter().find(|mood| mood.title.to_lowercase() == wanted).ok_or_else(|| {
            format!("tidak ada suasana bernama \"{wanted}\". Jalankan jelajah untuk melihat daftarnya")
        })?;
        engine.mood(mood)?
    };
    for shelf in &shelves {
        print_shelf(shelf);
    }
    println!("\n{} rak dalam {} ms.", shelves.len(), started.elapsed().as_millis());
    Ok(())
}

fn translation(options: &Options) -> Outcome {
    let lines: Vec<String> = query(options)?.split('/').map(|line| line.trim().to_owned()).collect();
    let engine = Engine::new();
    let started = Instant::now();
    let found = engine.translate_lyrics(&lines, &options.language)?;
    let took = started.elapsed();
    let readings = if lines.iter().any(|line| translate::needs_latin(line)) {
        engine.romanize_lyrics(&lines)?
    } else {
        Vec::new()
    };
    let from = language_name(&found.from).unwrap_or(&found.from);
    println!("Bahasa asal: {from}. Diterjemahkan dalam {} ms.", took.as_millis());
    for (index, line) in lines.iter().enumerate() {
        println!("\n{line}");
        if let Some(Some(reading)) = readings.get(index) {
            println!("  latin  {reading}");
        }
        if let Some(text) = &found.lines[index] {
            println!("  arti   {text}");
        }
    }
    Ok(())
}

fn version() -> Outcome {
    let latest = Engine::new().latest_version()?;
    let state = if update::is_newer(&latest, update::RUNNING) { "ada yang baru" } else { "sudah terbaru" };
    println!("Versi ini {}, di GitHub {latest}: {state}.", update::RUNNING);
    Ok(())
}

fn open_page(options: &Options) -> Outcome {
    let target = page_target(&options.words)?;
    let engine = Engine::new();
    let started = Instant::now();
    let page = engine.open(&target)?;
    let took = started.elapsed();

    if options.json {
        println!("{}", serde_json::to_string_pretty(&page)?);
        return Ok(());
    }
    print_page(&page);
    println!("\nDibuka dalam {} ms.", took.as_millis());
    Ok(())
}

/// Halaman yang dimaksud perintah `buka`. Jenisnya dikenali dari awalan ID.
fn page_target(words: &[String]) -> Outcome<Target> {
    let [id] = words else {
        return Err("tulis satu ID halaman setelah buka, misalnya: buka MPREb_HqjvbBKX781".into());
    };
    Target::from_browse_id(id).ok_or_else(|| {
        format!("ID halaman tidak dikenal: {id}. ID album berawalan MPREb_, playlist VL, penyanyi UC").into()
    })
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

/// Lirik lagu dari LRCLIB. Tanpa --teks hanya ringkasannya yang ditampilkan.
/// Melompat ke tengah lagu sepanjang `stated` detik, lalu mundur ke detik 10,
/// dan mendekode dua detik sesudahnya.
fn jumps(probe: &mut AudioSource, stated: f64) -> String {
    let rate = f64::from(rodio::Source::sample_rate(probe).get()) * f64::from(rodio::Source::channels(probe).get());
    let mut jump = |target: Duration| {
        let started = Instant::now();
        let landed = rodio::Source::try_seek(probe, target);
        let heard = probe.by_ref().take((rate * 2.0) as usize).count();
        match landed {
            Ok(()) if heard as f64 >= rate * 1.9 => {
                format!("{} berhasil ({} ms)", clock(target.as_secs()), started.elapsed().as_millis())
            }
            Ok(()) => format!("{} hanya {:.1} detik terdengar", clock(target.as_secs()), heard as f64 / rate),
            Err(err) => format!("{} gagal: {err}", clock(target.as_secs())),
        }
    };
    format!("maju ke {}, mundur ke {}", jump(Duration::from_secs_f64(stated / 2.0)), jump(Duration::from_secs(10)))
}

/// Menyimpan lagu seperti tombol Simpan offline, membukanya lagi, dan
/// mendekodenya tanpa suara. Berkasnya dihapus sesudahnya.
fn offline_check(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let (video_id, _) = find_song(&engine, &query)?;
    let started = Instant::now();
    let audio = engine.download(&video_id, &offline::Saving::default())?;
    println!(
        "Diambil: {} potongan, {:.1} MB, kenyaringan {} dalam {} ms",
        audio.contents.segments.len(),
        audio.data.len() as f64 / 1_048_576.0,
        audio.contents.loudness_db().map_or("tidak diketahui".to_owned(), |db| format!("{db:+.1} dB")),
        started.elapsed().as_millis()
    );
    let path = std::env::temp_dir().join(format!("bftx-musik-simpan-{}.lagu", std::process::id()));
    let key = offline::new_key()?;
    offline::save(&path, &key, &audio)?;
    let started = Instant::now();
    let opened = offline::load(&path, &key);
    std::fs::remove_file(&path)?;
    let opened = opened?;
    let same = opened == audio;
    let mut source = offline::source(opened)?;
    let stated = source.duration().map_or(0.0, |duration| duration.as_secs_f64());
    println!(
        "Dibuka : {} dari berkas terkunci dalam {} ms, isinya {}",
        clock(stated.round() as u64),
        started.elapsed().as_millis(),
        if same { "sama" } else { "berbeda" }
    );
    println!("Lompat : {}", jumps(&mut source, stated));
    let started = Instant::now();
    let report = offline::source(audio)?.measure();
    print_report(&report, started.elapsed());
    if same && report.passed() { Ok(()) } else { Err("lagu yang disimpan tidak utuh".into()) }
}

/// Memeriksa jalur HLS sebuah lagu tanpa suara: apakah server memotong berkas
/// utuhnya di sesi ini, apakah jawaban YouTube membawa versi HLS, dan apakah
/// versi itu bisa didekode sampai habis. Tidak ada alamat yang dicetak.
fn hls_check(options: &Options) -> Outcome {
    const AT: u64 = 1_200_000;
    let query = query(options)?;
    let engine = Engine::new();
    let (video_id, song) = find_song(&engine, &query)?;
    let resolved = engine.resolve(&video_id)?;
    match &song {
        Some(song) => println!("Lagu   : {} | {}", song.title, song_details(song)),
        None => println!("Lagu   : {video_id}"),
    }

    let length = resolved.format.content_length.unwrap_or(0);
    let whole = if length <= AT {
        "lebih pendek dari 1,2 MB, jadi tidak terkena potongan".to_owned()
    } else {
        let agent = bftx_musik_core::http::new_agent();
        match bftx_musik_core::stream::probe_refused(&agent, &resolved.format.url, &resolved.user_agent, AT) {
            Some(true) => "ditolak (403) setelah 1,2 MB: sesi ini terpotong".to_owned(),
            Some(false) => "dilayani setelah 1,2 MB: sesi ini tidak terpotong".to_owned(),
            None => "tidak bisa diperiksa".to_owned(),
        }
    };
    println!("Berkas : itag {}, {:.1} MB, {whole}", resolved.format.itag, length as f64 / 1_048_576.0);

    let Some(manifest) = resolved.hls_manifest.as_deref() else {
        println!("HLS    : tidak ada di jawaban YouTube");
        return Ok(());
    };
    let started = Instant::now();
    let (source, progress) = engine.open_hls(manifest, &resolved.user_agent)?;
    progress.take_all();
    let stated = source.duration().map_or(0.0, |duration| duration.as_secs_f64());
    println!(
        "HLS    : {} segmen, {} menurut daftar, siap dalam {} ms",
        progress.total_bytes(),
        clock(stated.round() as u64),
        started.elapsed().as_millis()
    );
    // Lompat maju ke tengah lagu lalu mundur ke detik 10, dengan sumber kedua
    // supaya dekode seluruh lagu di bawah tetap dari awal.
    let (mut probe, whole) = engine.open_hls(manifest, &resolved.user_agent)?;
    whole.take_all();
    println!("Lompat : {}", jumps(&mut probe, stated));
    drop(probe);

    let started = Instant::now();
    let report = source.measure();
    println!(
        "Dekode : {:.1} dari {:.1} detik, {} Hz, {} kanal, puncak {:.2}, {} dari {} segmen dalam {} ms",
        report.seconds,
        stated,
        report.sample_rate,
        report.channels,
        report.peak,
        progress.downloaded_bytes(),
        progress.total_bytes(),
        started.elapsed().as_millis()
    );
    if let Some(failure) = report.failure.or_else(|| progress.error()) {
        println!("Galat  : {failure}");
    }
    Ok(())
}

/// Lagu-lagu dari radio YouTube Music sebuah lagu, yang dipakai putar
/// otomatis setelah antrean habis.
fn similar(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let (video_id, _) = find_song(&engine, &query)?;
    let started = Instant::now();
    let songs = engine.radio(&video_id)?;
    let took = started.elapsed().as_millis();
    if options.json {
        println!("{}", serde_json::to_string_pretty(&songs)?);
        return Ok(());
    }
    println!("{} lagu serupa dalam {took} ms:", songs.len());
    for (number, song) in songs.iter().enumerate() {
        println!("{:>3}. {} | {}", number + 1, song.title, song_details(song));
    }
    Ok(())
}

fn related(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let (video_id, _) = find_song(&engine, &query)?;
    let started = Instant::now();
    let shelves = engine.related(&video_id)?;
    let took = started.elapsed().as_millis();
    if options.json {
        println!("{}", serde_json::to_string_pretty(&shelves)?);
        return Ok(());
    }
    for shelf in &shelves {
        print_shelf(shelf);
    }
    println!("\n{} rak terkait dalam {took} ms.", shelves.len());
    Ok(())
}

fn suggestions(options: &Options) -> Outcome {
    let text = query(options)?;
    let started = Instant::now();
    let found = Engine::new().search_suggestions(&text)?;
    let took = started.elapsed().as_millis();
    if options.json {
        println!("{}", serde_json::to_string_pretty(&found)?);
        return Ok(());
    }
    println!("{} saran dalam {took} ms:", found.len());
    for (number, suggestion) in found.iter().enumerate() {
        println!("{:>3}. {suggestion}", number + 1);
    }
    Ok(())
}

fn lyrics(options: &Options) -> Outcome {
    let query = query(options)?;
    let engine = Engine::new();
    let (_, song) = find_song(&engine, &query)?;
    let song = song.ok_or("lirik butuh kata kunci, bukan ID video, supaya judul dan penyanyinya diketahui")?;
    let started = Instant::now();
    if options.youtube_only {
        let found = engine.youtube_lyrics(&song.video_id)?;
        let took = started.elapsed().as_millis();
        println!("Lagu  : {} | {}", song.title, song_details(&song));
        match found {
            None => println!("Lirik : YouTube Music tidak punya liriknya ({took} ms)."),
            Some((text, credit)) => {
                let lines = bftx_musik_core::lyrics::plain_lines(&text);
                let credit = credit.unwrap_or_else(|| "tanpa keterangan sumber".to_owned());
                println!("Lirik : YouTube Music, tanpa waktu, {} baris, {credit} ({took} ms).", lines.len());
                if options.text {
                    for line in &lines {
                        println!("{line}");
                    }
                }
            }
        }
        return Ok(());
    }
    let found = engine.lyrics(&song, None)?;
    let took = started.elapsed().as_millis();

    println!("Lagu  : {} | {}", song.title, song_details(&song));
    if let Some(Found { source, .. }) = &found {
        let source = match source {
            Source::Lrclib => "LRCLIB".to_owned(),
            Source::YouTube { credit: Some(credit) } => format!("YouTube Music ({credit})"),
            Source::YouTube { credit: None } => "YouTube Music".to_owned(),
        };
        println!("Sumber: {source}");
    }
    match found.map(|found| found.lyrics) {
        None => println!("Lirik : LRCLIB dan YouTube Music tidak punya liriknya ({took} ms)."),
        Some(Lyrics::Instrumental) => println!("Lirik : instrumental menurut LRCLIB ({took} ms)."),
        Some(Lyrics::Synced(lines)) => {
            let sung = lines.iter().filter(|line| !line.text.is_empty()).count();
            let timed = lines.iter().filter(|line| line.exact).count();
            let first = lines.first().map_or(0, |line| line.at.as_secs());
            let last = lines.last().map_or(0, |line| line.at.as_secs());
            println!(
                "Lirik : tersinkron, {} baris ({sung} berisi, {timed} dengan waktu per kata), dari {} sampai {} ({took} ms).",
                lines.len(),
                clock(first),
                clock(last)
            );
            if options.text {
                for line in &lines {
                    println!("[{}] {}", clock(line.at.as_secs()), line.text);
                }
            }
        }
        Some(Lyrics::Plain(lines)) => {
            println!("Lirik : tanpa waktu, {} baris ({took} ms).", lines.len());
            if options.text {
                for line in &lines {
                    println!("{line}");
                }
            }
        }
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
        progress.take_all();
        let report = source.measure();
        let took = opened.elapsed();
        if !options.json {
            print_resolved(&resolved, resolve_took);
            println!("Suara siap  : {} ms setelah alamat didapat", ready.as_millis());
            if engine.progressive_is_cut(&resolved) {
                println!("Jalur       : HLS, karena berkas utuh terpotong di sesi ini");
                println!("Terunduh    : {} dari {} segmen", progress.downloaded_bytes(), progress.total_bytes());
            } else {
                println!("Jalur       : berkas utuh");
                println!("Terunduh    : {} dari {} byte", progress.downloaded_bytes(), progress.total_bytes());
            }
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
    progress.take_all();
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

fn link_details(link: &Link) -> String {
    let mut parts = vec![link.subtitle.clone(), link.target.browse_id().to_owned()];
    parts.retain(|part| !part.is_empty());
    parts.join(" | ")
}

fn target_noun(target: &Target) -> &'static str {
    match target {
        Target::Album(_) => "album",
        Target::Playlist(_) => "playlist",
        Target::Artist(_) => "penyanyi",
    }
}

fn card_noun(card: &Card) -> &'static str {
    match card {
        Card::Song(_) => "lagu",
        Card::Link(link) => target_noun(&link.target),
    }
}

/// Isi rak per jenis kartu, misalnya "12 lagu, 3 album".
fn shelf_counts(shelf: &Shelf) -> String {
    let mut parts = Vec::new();
    for noun in ["lagu", "album", "playlist", "penyanyi"] {
        let count = shelf.cards.iter().filter(|card| card_noun(card) == noun).count();
        if count > 0 {
            parts.push(format!("{count} {noun}"));
        }
    }
    parts.join(", ")
}

/// Server dan akhiran ukuran sebuah alamat gambar. Bagian tengahnya yang
/// panjang tidak ditampilkan.
fn image_note(url: &str) -> String {
    let rest = url.strip_prefix("https://").unwrap_or(url);
    let (path, query) = rest.split_once('?').map_or((rest, None), |(path, query)| (path, Some(query)));
    let host = path.split('/').next().unwrap_or_default();
    match (query, path.rsplit_once('=')) {
        // ytimg menaruh ukuran di nama berkas, diikuti tanda tangan.
        (Some(_), _) => format!("{host} {}", path.rsplit('/').next().unwrap_or_default()),
        // Server gambar Google menaruh ukuran sesudah tanda sama dengan.
        (None, Some((_, size))) => format!("{host} ={size}"),
        (None, None) => host.to_owned(),
    }
}

/// Berapa kartu yang punya gambar, dan seperti apa alamat salah satunya.
fn image_summary<'a>(thumbnails: impl Iterator<Item = Option<&'a str>>) -> String {
    let thumbnails: Vec<Option<&str>> = thumbnails.collect();
    let present = thumbnails.iter().flatten().count();
    match thumbnails.iter().flatten().next() {
        Some(url) => format!("Gambar {present} dari {}, misalnya {}", thumbnails.len(), image_note(url)),
        None => format!("Gambar 0 dari {}", thumbnails.len()),
    }
}

fn print_shelf(shelf: &Shelf) {
    println!("{} ({})", shelf.title, shelf_counts(shelf));
    for card in shelf.cards.iter().take(SHOWN) {
        match card {
            Card::Song(song) => println!("  lagu      {} | {}", song.title, song_details(song)),
            Card::Link(link) => println!("  {:<9} {} | {}", target_noun(&link.target), link.title, link_details(link)),
        }
    }
    if shelf.cards.len() > SHOWN {
        println!("  dan {} lagi", shelf.cards.len() - SHOWN);
    }
    println!("  {}", image_summary(shelf.cards.iter().map(Card::thumbnail)));
}

fn print_page(page: &Page) {
    println!("Jenis       : {}", target_noun(&page.target));
    println!("Judul       : {}", page.title);
    println!("Keterangan  : {}", if page.subtitle.is_empty() { "tidak ada" } else { &page.subtitle });
    println!("Gambar      : {}", page.thumbnail.as_deref().map_or_else(|| "tidak ada".to_owned(), image_note));

    let songs = &page.songs;
    let count = |has: fn(&Song) -> bool| songs.iter().filter(|song| has(song)).count();
    println!(
        "Lagu        : {} ({} berdurasi, {} bersampul, {} berpenyanyi, {} beralbum)",
        songs.len(),
        count(|song| song.duration_secs.is_some()),
        count(|song| song.thumbnail.is_some()),
        count(|song| !song.artists.is_empty()),
        count(|song| song.album.is_some()),
    );
    for (index, song) in songs.iter().take(SHOWN).enumerate() {
        println!("{:>4}. {}", index + 1, song.title);
        println!("      {}", song_details(song));
    }
    if songs.len() > SHOWN {
        println!("      dan {} lagi", songs.len() - SHOWN);
    }
    if !songs.is_empty() {
        println!("      {}", image_summary(songs.iter().map(|song| song.thumbnail.as_deref())));
    }

    println!("Rak         : {}", page.shelves.len());
    for shelf in &page.shelves {
        print_shelf(shelf);
    }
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
    println!("Bentuk      : {} Hz, {} kanal, {} bingkai", report.sample_rate, report.channels, report.frames);
    match report.stated_seconds {
        Some(stated) => {
            println!("Panjang     : {:.2} detik terdekode, {:.2} detik menurut berkas", report.seconds, stated)
        }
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
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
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
        assert!(args("cari --jenis video x").is_err());
        assert!(args("cari hindia --jenis").is_err());
    }

    #[test]
    fn what_to_search_for() {
        assert_eq!(args("cari hindia").ok().unwrap().1.wanted, Wanted::Songs);
        assert_eq!(args("cari --jenis lagu hindia").ok().unwrap().1.wanted, Wanted::Songs);

        let (command, options) = args("cari --jenis album menari dengan bayangan").ok().unwrap();
        assert_eq!(command, "cari");
        assert_eq!(options.wanted, Wanted::Links(SearchKind::Albums));
        assert_eq!(options.words, ["menari", "dengan", "bayangan"]);

        assert_eq!(args("cari hindia --jenis penyanyi").ok().unwrap().1.wanted, Wanted::Links(SearchKind::Artists));
        assert_eq!(args("--jenis playlist cari hindia").ok().unwrap().1.wanted, Wanted::Links(SearchKind::Playlists));
    }

    #[test]
    fn new_commands_keep_their_words() {
        let (command, options) = args("beranda --json").ok().unwrap();
        assert_eq!(command, "beranda");
        assert!(options.json && options.words.is_empty());

        let (command, options) = args("buka MPREb_HqjvbBKX781").ok().unwrap();
        assert_eq!(command, "buka");
        assert_eq!(options.words, ["MPREb_HqjvbBKX781"]);
    }

    #[test]
    fn page_kind_from_the_id() {
        let target = |line: &str| page_target(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(target("MPREb_HqjvbBKX781").ok(), Some(Target::Album("MPREb_HqjvbBKX781".to_owned())));
        assert_eq!(target("VLPL1234-abc_").ok(), Some(Target::Playlist("VLPL1234-abc_".to_owned())));
        assert_eq!(
            target("UCzhVLh7xVyH3MpqO_KY6SYg").ok(),
            Some(Target::Artist("UCzhVLh7xVyH3MpqO_KY6SYg".to_owned()))
        );

        // ID lagu, kata kunci, lebih dari satu ID, dan tanpa ID.
        for line in ["_BJpBN9ZReQ", "hindia", "MPREb_a MPREb_b", ""] {
            assert!(target(line).is_err(), "{line:?}");
        }
    }

    fn link(target: Target, subtitle: &str, thumbnail: Option<&str>) -> Link {
        Link {
            target,
            title: "Judul".to_owned(),
            subtitle: subtitle.to_owned(),
            thumbnail: thumbnail.map(str::to_owned),
        }
    }

    #[test]
    fn link_line() {
        let album = link(Target::Album("MPREb_x".to_owned()), "Album • Hindia • 2019", None);
        assert_eq!(link_details(&album), "Album • Hindia • 2019 | MPREb_x");
        let artist = link(Target::Artist("UCx".to_owned()), "", None);
        assert_eq!(link_details(&artist), "UCx");
    }

    #[test]
    fn image_addresses_are_shortened() {
        let cover = "https://yt3.googleusercontent.com/7v11omfKA2rNdTbuQSe1=w544-h544-l90-rj";
        assert_eq!(image_note(cover), "yt3.googleusercontent.com =w544-h544-l90-rj");
        assert_eq!(image_note("https://yt3.ggpht.com/caXxCVt5zhzO=s576"), "yt3.ggpht.com =s576");
        assert_eq!(
            image_note(
                "https://i.ytimg.com/vi/HtWjEHbl0Q4/hq720.jpg?sqp=-oaymwEXCNUGEOADIAQqCwjVARCqCBh4INgESFo&rs=AMzJL3n"
            ),
            "i.ytimg.com hq720.jpg"
        );
        assert_eq!(image_note("https://lh3.googleusercontent.com/tanpa-ukuran"), "lh3.googleusercontent.com");

        let none: [Option<&str>; 2] = [None, None];
        assert_eq!(image_summary(none.into_iter()), "Gambar 0 dari 2");
        assert_eq!(
            image_summary([None, Some(cover)].into_iter()),
            "Gambar 1 dari 2, misalnya yt3.googleusercontent.com =w544-h544-l90-rj"
        );
    }

    #[test]
    fn shelf_contents_by_kind() {
        let song = Song {
            video_id: "_BJpBN9ZReQ".to_owned(),
            title: "Evaluasi".to_owned(),
            artists: Vec::new(),
            album: None,
            duration_secs: None,
            thumbnail: None,
            explicit: false,
        };
        let shelf = Shelf {
            title: "Campuran".to_owned(),
            cards: vec![
                Card::Link(link(Target::Artist("UCx".to_owned()), "", None)),
                Card::Song(song.clone()),
                Card::Link(link(Target::Album("MPREb_x".to_owned()), "", None)),
                Card::Song(song),
                Card::Link(link(Target::Playlist("VLx".to_owned()), "", None)),
            ],
        };
        assert_eq!(shelf_counts(&shelf), "2 lagu, 1 album, 1 playlist, 1 penyanyi");
        assert_eq!(shelf_counts(&Shelf { title: "Kosong".to_owned(), cards: Vec::new() }), "");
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
