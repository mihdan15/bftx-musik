//! Lirik dari LRCLIB (lrclib.net), basis data lirik yang terbuka dan gratis.
//!
//! Lirik dicari dengan judul, penyanyi, album, dan panjang lagu. LRCLIB hanya
//! memberi lirik kalau panjang lagunya cocok sampai selisih dua detik, jadi
//! panjang dari berkas audionya yang dipakai kalau sudah diketahui. Kalau
//! pencarian tepat itu tidak memberi lirik bertimer, lirik dicari dengan judul
//! dan penyanyi saja, lalu dipilih yang bertimer dengan panjang paling dekat.
//!
//! Sebagian catatan LRCLIB juga memuat waktu tiap kata. Catatan seperti itu
//! didahulukan. Untuk yang lain, waktu katanya diperkirakan dari banyaknya suku
//! kata (lihat [`paced`]).
//!
//! LRCLIB diisi pengguna, dan waktunya dibuat untuk satu versi lagu. Versi lain
//! yang intronya berbeda membuat barisnya maju atau mundur. Kalau LRCLIB tidak
//! punya lirik bertimer, mesin memakai lirik YouTube Music sebagai cadangan
//! (lihat [`crate::Engine::lyrics`]).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ureq::Agent;

use crate::error::{Error, Result};
use crate::http;
use crate::lyricsfile::{self, Sung};
use crate::model::Song;
use crate::recording;

const API: &str = "https://lrclib.net/api";
/// LRCLIB meminta tiap aplikasi menyebut nama dan versinya di `User-Agent`.
pub const CLIENT: &str = concat!("BFTX Musik v", env!("CARGO_PKG_VERSION"));
/// Jawaban terbesar yang mau dibaca. Satu pencarian berisi sampai dua puluh
/// lirik lengkap dengan waktu katanya, bisa lebih dari 1,5 MB.
const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Selisih panjang lagu yang masih dianggap lagu yang sama, dalam detik.
const TOLERANCE: f64 = 3.0;
/// Lirik dengan waktu per kata dipilih walaupun panjang lagunya lebih jauh
/// sampai sekian detik daripada lirik yang hanya punya waktu per baris.
const WORDS_WORTH: f64 = 1.5;
/// Waktu mulai sebuah baris di dua bentuk lirik yang sama boleh berbeda sampai
/// sebesar ini.
const SAME_LINE: Duration = Duration::from_millis(300);
/// Baris yang selesai selama ini sebelum baris berikutnya mulai diikuti jeda
/// tanpa vokal, walaupun liriknya tidak menandainya.
const LONG_PAUSE: Duration = Duration::from_secs(4);
/// Lama kata terakhir sebuah baris kalau akhirnya tidak disebut.
const LAST_WORD: Duration = Duration::from_millis(700);

/// Satu baris lirik tersinkron.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    /// Saat baris ini mulai dinyanyikan, dihitung dari awal lagu.
    pub at: Duration,
    /// Isi baris. Kosong untuk jeda tanpa vokal.
    pub text: String,
    /// Kapan tiap katanya mulai dinyanyikan, seurut barisnya.
    pub words: Vec<Word>,
    /// Kapan kata terakhirnya selesai dinyanyikan.
    pub until: Option<Duration>,
    /// Waktu katanya dari LRCLIB. Kalau bukan, waktunya perkiraan.
    pub exact: bool,
}

impl Line {
    pub fn new(at: Duration, text: impl Into<String>) -> Line {
        Line { at, text: text.into(), ..Line::default() }
    }
}

/// Satu kata, atau sepotong kata, di sebuah baris lirik.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    /// Kapan mulai dinyanyikan.
    pub at: Duration,
    /// Huruf pertamanya di [`Line::text`], dihitung dari nol.
    pub from: usize,
}

/// Lirik sebuah lagu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lyrics {
    /// Tiap baris dengan waktu mulainya, urut dari awal lagu.
    Synced(Vec<Line>),
    /// Teks tanpa waktu, baris demi baris.
    Plain(Vec<String>),
    /// Lagu tanpa vokal.
    Instrumental,
}

impl Lyrics {
    /// Isi tiap baris tanpa waktunya, seurut liriknya. Kosong untuk lagu
    /// tanpa vokal.
    pub fn texts(&self) -> Vec<String> {
        match self {
            Lyrics::Synced(lines) => lines.iter().map(|line| line.text.clone()).collect(),
            Lyrics::Plain(lines) => lines.clone(),
            Lyrics::Instrumental => Vec::new(),
        }
    }
}

/// Dari mana sebuah lirik didapat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Lrclib,
    /// Lirik YouTube Music. `credit` keterangan sumbernya dari YouTube,
    /// misalnya "Sumber: Musixmatch".
    YouTube {
        credit: Option<String>,
    },
}

/// Lirik beserta asalnya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub lyrics: Lyrics,
    pub source: Source,
}

/// Baris-baris teks lirik tanpa waktu. Baris kosong tetap ada sebagai jeda
/// antarbait, tetapi tidak di awal dan di akhir.
pub fn plain_lines(text: &str) -> Vec<String> {
    let lines: Vec<String> = text.lines().map(|line| line.trim().to_owned()).collect();
    let first = lines.iter().position(|line| !line.is_empty());
    let last = lines.iter().rposition(|line| !line.is_empty());
    match (first, last) {
        (Some(first), Some(last)) => lines[first..=last].to_vec(),
        _ => Vec::new(),
    }
}

/// Mencari lirik `song`. `length` panjang lagu dari berkas audionya, kalau
/// sudah diketahui. `None` kalau LRCLIB tidak punya liriknya.
pub fn find(agent: &Agent, song: &Song, length: Option<Duration>) -> Result<Option<Lyrics>> {
    let artist = song.artists.first().map(|artist| artist.name.trim()).unwrap_or_default();
    let title = song.title.trim();
    if title.is_empty() || artist.is_empty() {
        return Ok(None);
    }
    let seconds = length.map(|length| length.as_secs_f64()).or(song.duration_secs.map(f64::from));

    // Lirik tanpa waktu atau tanda instrumental dari pencarian tepat dipakai
    // kalau pencarian luas tidak menemukan yang bertimer.
    let mut exact = None;
    if let Some(seconds) = seconds.filter(|seconds| (1.0..=3600.0).contains(seconds)) {
        let rounded = (seconds.round() as u64).to_string();
        let mut query = vec![("track_name", title), ("artist_name", artist), ("duration", rounded.as_str())];
        if let Some(album) = &song.album {
            query.push(("album_name", album.name.as_str()));
        }
        if let Some(record) = get(agent, "get", &query)? {
            match lyrics_of(&record) {
                Some(Lyrics::Synced(lines)) if has_words(&lines) => return Ok(Some(Lyrics::Synced(lines))),
                other => exact = other,
            }
        }
    }

    // Judul video musik sering memuat "(Official Video)", yang tidak ada di
    // LRCLIB.
    let title = recording::plain_title(song);
    let found = match get(agent, "search", &[("track_name", title.as_str()), ("artist_name", artist)]) {
        Err(err) if exact.is_none() => return Err(err),
        found => found.unwrap_or_default(),
    };
    let picked = found.as_ref().and_then(|found| pick(found, seconds)).and_then(lyrics_of);
    Ok(better(picked, exact))
}

/// Yang dipakai di antara hasil cari `picked` dan catatan `exact` yang judul,
/// album, dan panjangnya tepat: waktu per kata dulu, lalu waktu per baris.
fn better(picked: Option<Lyrics>, exact: Option<Lyrics>) -> Option<Lyrics> {
    let rank = |lyrics: &Option<Lyrics>| match lyrics {
        Some(Lyrics::Synced(lines)) if has_words(lines) => 3,
        Some(Lyrics::Synced(_)) => 2,
        Some(_) => 1,
        None => 0,
    };
    if rank(&picked) > rank(&exact) { picked } else { exact }
}

/// Ada baris yang waktu katanya dari LRCLIB.
fn has_words(lines: &[Line]) -> bool {
    lines.iter().any(|line| line.exact)
}

/// Meminta `API/path`. `None` kalau LRCLIB menjawab 404.
fn get(agent: &Agent, path: &str, query: &[(&str, &str)]) -> Result<Option<Value>> {
    let url = format!("{API}/{path}");
    let mut response = agent.get(&url).query_pairs(query.iter().copied()).header("User-Agent", CLIENT).call()?;
    let code = response.status().as_u16();
    if code == 404 {
        return Ok(None);
    }
    if code != 200 {
        return Err(Error::Status { code, what: "lirik" });
    }
    let json = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.contains("json"));
    if !json {
        return Err(Error::Parse("LRCLIB tidak menjawab dengan JSON".to_owned()));
    }
    let bytes = http::read_body(&mut response, MAX_BYTES, "LRCLIB")?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

/// Lirik dari satu catatan LRCLIB. Lirik tersinkron didahulukan.
pub fn lyrics_of(record: &Value) -> Option<Lyrics> {
    if record.get("instrumental").and_then(Value::as_bool) == Some(true) {
        return Some(Lyrics::Instrumental);
    }
    let text = |field: &str| record.get(field).and_then(Value::as_str).filter(|text| !text.trim().is_empty());
    if let Some(synced) = text("syncedLyrics") {
        let lines = parse_lrc(synced);
        if lines.iter().any(|line| !line.text.is_empty()) {
            let sung = text("lyricsfile").map(lyricsfile::read).unwrap_or_default();
            return Some(Lyrics::Synced(paced(with_words(lines, sung))));
        }
    }
    let plain = text("plainLyrics")?;
    Some(Lyrics::Plain(plain.lines().map(|line| line.trim().to_owned()).collect()))
}

/// Baris-baris lirik dengan waktu tiap katanya dari `sung`, dan jeda di antara
/// baitnya dari `lines`, lirik yang sama dengan waktu per baris saja.
///
/// Teks keduanya sering berbeda sedikit, jadi kalau `sung` punya waktu kata,
/// barisnya juga dari sana. Kalau tidak, yang diambil hanya akhir tiap baris.
fn with_words(mut lines: Vec<Line>, mut sung: Vec<Sung>) -> Vec<Line> {
    sung.sort_by_key(|line| line.at);
    let timed = sung.iter().filter(|line| !line.words.is_empty()).count();
    let written = lines.iter().filter(|line| !line.text.is_empty()).count();
    if 2 * timed < written.max(1) {
        for line in lines.iter_mut().filter(|line| !line.text.is_empty()) {
            let same = sung.iter().find(|other| other.at.abs_diff(line.at) <= SAME_LINE);
            line.until = same.and_then(|same| same.until).filter(|until| *until > line.at);
        }
        return lines;
    }

    let mut list = Vec::with_capacity(sung.len() + lines.len() - written);
    for (index, line) in sung.iter().enumerate() {
        let text = line.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            continue;
        }
        let words = placed(&text, &line.words);
        let last = line.words.last().map_or(line.at, |word| word.until.unwrap_or(word.at));
        let until = line.until.filter(|until| *until > line.at).map(|until| until.max(last));
        let (exact, words) = (words.is_some(), words.unwrap_or_default());
        list.push(Line { at: line.at, text, words, until, exact });

        // Jeda sesudahnya: yang ditandai di liriknya, atau yang memang lama.
        let end = until.unwrap_or(last + LAST_WORD);
        let next = sung.get(index + 1).map(|next| next.at);
        let marked = lines
            .iter()
            .find(|pause| pause.text.is_empty() && pause.at > line.at && next.is_none_or(|next| pause.at < next));
        let long = next.is_some_and(|next| next.saturating_sub(end) >= LONG_PAUSE);
        if marked.is_some() || long {
            let at = marked.map_or(end, |pause| pause.at.max(end));
            list.push(Line::new(next.map_or(at, |next| at.min(next)), ""));
        }
    }
    list
}

/// Huruf-hurufnya saja, tanpa spasi.
fn letters(text: &str) -> impl Iterator<Item = char> {
    text.chars().filter(|letter| !letter.is_whitespace())
}

/// Letak tiap kata `words` di baris `text`. `None` kalau kata-katanya tidak
/// menyusun baris itu.
fn placed(text: &str, words: &[Sung]) -> Option<Vec<Word>> {
    let line: Vec<char> = text.chars().collect();
    let mut list: Vec<Word> = Vec::with_capacity(words.len());
    let mut at = 0;
    for word in words {
        let mut from = None;
        for letter in letters(&word.text) {
            while line.get(at).is_some_and(|other| other.is_whitespace()) {
                at += 1;
            }
            if line.get(at) != Some(&letter) {
                return None;
            }
            from = from.or(Some(at));
            at += 1;
        }
        if let Some(from) = from {
            // Waktu yang mundur diluruskan.
            let after = list.last().map_or(Duration::ZERO, |last| last.at);
            list.push(Word { at: word.at.max(after), from });
        }
    }
    let whole = line[at.min(line.len())..].iter().all(|letter| letter.is_whitespace());
    (whole && !list.is_empty()).then_some(list)
}

/// Melengkapi waktu kata yang tidak diketahui.
///
/// Lama tiap baris diperkirakan dari banyaknya suku kata dan kecepatan nyanyi
/// lagu itu, dan selesai sedikit sebelum baris berikutnya. Kecepatannya dari
/// baris yang langsung disambung baris lain. Angkanya dipilih dengan
/// membandingkan perkiraannya dengan waktu kata yang sebenarnya di sembilan
/// lagu: delapan dari sepuluh katanya meleset kurang dari setengah detik.
pub fn paced(mut lines: Vec<Line>) -> Vec<Line> {
    const FILLED: f32 = 0.85;
    let weights: Vec<f32> =
        lines.iter().map(|line| pieces(&line.text).iter().map(|(_, weight)| weight).sum()).collect();
    let starts: Vec<Duration> = lines.iter().map(|line| line.at).collect();
    let next: Vec<Option<Duration>> =
        (0..starts.len()).map(|index| starts[index..].iter().copied().find(|start| *start > starts[index])).collect();
    let gap = |index: usize| next[index].map(|next| (next - starts[index]).as_secs_f32());
    let mut speeds: Vec<f32> = (0..lines.len())
        .filter(|&index| weights[index] >= 2.0 && lines.get(index + 1).is_some_and(|next| !next.text.is_empty()))
        .filter_map(|index| gap(index).filter(|gap| *gap <= 10.0).map(|gap| gap / weights[index]))
        .collect();
    speeds.sort_by(f32::total_cmp);
    let speed = speeds.get(speeds.len() / 2).copied().unwrap_or(0.36).clamp(0.12, 0.9);

    for (index, line) in lines.iter_mut().enumerate().filter(|(_, line)| !line.text.is_empty()) {
        if line.exact {
            // Kata terakhirnya selesai paling lambat saat baris berikutnya
            // mulai.
            let last = line.words.last().map_or(line.at, |word| word.at);
            let until = line.until.unwrap_or(last + Duration::from_secs_f32(speed * 2.0));
            line.until = Some(next[index].map_or(until, |next| until.min(next)).max(last));
            continue;
        }
        let ends = line.until.map(|until| (until - line.at).as_secs_f32());
        let room = [gap(index).map(|gap| gap * FILLED), ends].into_iter().flatten().fold(f32::INFINITY, f32::min);
        let length = (weights[index] * speed).min(room).max(0.1);
        let mut passed = 0.0;
        line.words = pieces(&line.text)
            .into_iter()
            .map(|(from, weight)| {
                let at = line.at + Duration::from_secs_f32(length * passed / weights[index]);
                passed += weight;
                Word { at, from }
            })
            .collect();
        line.until = Some(line.at + Duration::from_secs_f32(length));
    }
    lines
}

/// Potongan-potongan sebuah baris: huruf pertamanya dan bobotnya, kira-kira
/// sebanyak suku katanya. Aksara yang tidak memakai spasi dipotong per huruf.
fn pieces(text: &str) -> Vec<(usize, f32)> {
    let mut list: Vec<(usize, f32)> = Vec::new();
    let (mut fresh, mut vowel) = (true, false);
    for (index, letter) in text.chars().enumerate() {
        if letter.is_whitespace() {
            (fresh, vowel) = (true, false);
            continue;
        }
        let whole = match letter {
            // Kana kecil dan tanda panjang menyatu dengan huruf sebelumnya.
            '\u{3041}' | '\u{3043}' | '\u{3045}' | '\u{3047}' | '\u{3049}' | '\u{3063}' | '\u{3083}' | '\u{3085}'
            | '\u{3087}' | '\u{30A1}' | '\u{30A3}' | '\u{30A5}' | '\u{30A7}' | '\u{30A9}' | '\u{30C3}' | '\u{30E3}'
            | '\u{30E5}' | '\u{30E7}' | '\u{30FC}' => Some(0.6),
            '\u{3040}'..='\u{30FF}' => Some(1.0),
            // Aksara Tionghoa. Di lirik Jepang satu huruf rata-rata dua suku.
            '\u{3400}'..='\u{9FFF}' => Some(1.5),
            _ => None,
        };
        if let Some(weight) = whole {
            list.push((index, weight));
            (fresh, vowel) = (true, false);
            continue;
        }
        if fresh {
            list.push((index, 0.3));
            fresh = false;
        }
        let Some((_, weight)) = list.last_mut() else { continue };
        let hangul = ('\u{AC00}'..='\u{D7A3}').contains(&letter);
        let sounds = is_vowel(letter);
        if hangul || (sounds && !vowel) {
            *weight += 1.0;
        } else if matches!(letter, ',' | '.' | ';' | ':' | '!' | '?' | '\u{2026}') {
            // Berhenti sebentar di tanda baca.
            *weight += 0.5;
        } else if letter.is_alphabetic() && !letter.is_ascii() && !sounds {
            // Aksara lain tidak dikenali vokalnya.
            *weight += 0.4;
        }
        vowel = sounds;
    }
    list
}

/// Huruf vokal Latin, dengan atau tanpa aksen.
fn is_vowel(letter: char) -> bool {
    const PLAIN: &str = "aeiouy";
    const ACCENTED: &str = "\u{E0}\u{E1}\u{E2}\u{E3}\u{E4}\u{E5}\u{E8}\u{E9}\u{EA}\u{EB}\u{EC}\u{ED}\u{EE}\u{EF}\u{F2}\u{F3}\u{F4}\u{F5}\u{F6}\u{F8}\u{F9}\u{FA}\u{FB}\u{FC}\u{FD}";
    letter.to_lowercase().any(|letter| PLAIN.contains(letter) || ACCENTED.contains(letter))
}

/// Catatan dari hasil cari LRCLIB yang paling cocok: panjangnya sesuai
/// `seconds` kalau diketahui, lirik tersinkron didahulukan, lalu yang
/// panjangnya paling dekat. Yang punya waktu per kata boleh sedikit lebih jauh.
fn pick(found: &Value, seconds: Option<f64>) -> Option<&Value> {
    let records = found.as_array()?;
    let gap = |record: &Value| match (seconds, record.get("duration").and_then(Value::as_f64)) {
        (Some(wanted), Some(length)) => Some((wanted - length).abs()).filter(|gap| *gap <= TOLERANCE),
        (Some(_), None) => None,
        (None, _) => Some(0.0),
    };
    let synced =
        |record: &Value| record.get("syncedLyrics").and_then(Value::as_str).is_some_and(|text| !text.trim().is_empty());
    let worth = |record: &Value| {
        let words = synced(record) && record.get("hasWordSync").and_then(Value::as_bool) == Some(true);
        if words { WORDS_WORTH } else { 0.0 }
    };
    records
        .iter()
        .filter(|record| lyrics_of(record).is_some())
        .filter_map(|record| gap(record).map(|gap| (record, gap - worth(record))))
        .min_by(|(first, first_gap), (second, second_gap)| {
            synced(second).cmp(&synced(first)).then(first_gap.total_cmp(second_gap))
        })
        .map(|(record, _)| record)
}

/// Membaca lirik berformat LRC: baris seperti `[01:02.50] isi baris`. Satu
/// baris boleh punya beberapa waktu. Tanda lain seperti `[ar: ...]` dilewati,
/// `[offset: ...]` menggeser semua waktu, dan waktu per kata `<01:02.50>`
/// dibuang.
pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut offset_ms: i64 = 0;
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(tag) = rest.strip_prefix('[') {
            let Some(end) = tag.find(']') else { break };
            let inside = &tag[..end];
            if let Some(at) = timestamp(inside) {
                times.push(at);
            } else if let Some(value) = inside.strip_prefix("offset:") {
                offset_ms = value.trim().parse().unwrap_or(0);
            }
            rest = tag[end + 1..].trim_start();
        }
        if times.is_empty() {
            continue;
        }
        let words = strip_word_times(rest);
        for at in times {
            lines.push(Line::new(at, words.as_str()));
        }
    }
    // Offset positif berarti lirik tampil lebih awal.
    for line in &mut lines {
        let shifted = line.at.as_millis() as i64 - offset_ms;
        line.at = Duration::from_millis(shifted.max(0) as u64);
    }
    lines.sort_by_key(|line| line.at);
    lines
}

/// `mm:ss`, `mm:ss.xx`, `mm:ss.xxx`, atau `mm:ss:xx` menjadi waktu.
fn timestamp(text: &str) -> Option<Duration> {
    let (minutes, rest) = text.trim().split_once(':')?;
    let minutes: u64 = minutes.parse().ok()?;
    let (seconds, fraction) = match rest.split_once(['.', ':']) {
        Some((seconds, fraction)) => (seconds, Some(fraction)),
        None => (rest, None),
    };
    let seconds: u64 = seconds.parse().ok()?;
    if seconds >= 60 {
        return None;
    }
    let millis = match fraction {
        None => 0,
        Some(fraction) if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) => return None,
        Some(fraction) => {
            // Sepersepuluh, seperseratus, atau seperseribu detik.
            let digits = &fraction[..fraction.len().min(3)];
            let value: u64 = digits.parse().ok()?;
            value * 10u64.pow(3 - digits.len() as u32)
        }
    };
    Some(Duration::from_millis((minutes * 60 + seconds) * 1000 + millis))
}

/// Membuang waktu per kata `<mm:ss.xx>` dari isi baris.
fn strip_word_times(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        let Some(length) = rest[start..].find('>') else { break };
        let inside = &rest[start + 1..start + length];
        out.push_str(&rest[..start]);
        if timestamp(inside).is_none() {
            out.push_str(&rest[start..=start + length]);
        }
        rest = &rest[start + length + 1..];
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn at(text: &str) -> Duration {
        timestamp(text).expect("waktu terbaca")
    }

    #[test]
    fn timestamps() {
        assert_eq!(at("01:02.50"), Duration::from_millis(62_500));
        assert_eq!(at("00:00.05"), Duration::from_millis(50));
        assert_eq!(at("03:10.123"), Duration::from_millis(190_123));
        assert_eq!(at("12:04:5"), Duration::from_millis(724_500));
        assert_eq!(at("00:07"), Duration::from_secs(7));
        for wrong in ["ar: Penyanyi", "00:60.00", "1:2:3:4", "", "aa:bb", "00:07.", "00:07.x"] {
            assert_eq!(timestamp(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn reads_lrc() {
        // Lirik karangan untuk uji, bukan lirik lagu sungguhan.
        let text = "[ar: Senja Kala]\n[ti: Jalan Pulang]\n[00:12.00]Lampu kota mulai menyala\n\
                    [00:18.50][01:30.00]Kita pulang lewat jalan biasa\n[00:25.00]\n\
                    [00:31.20]Langkah <00:31.20>pelan <00:31.80>saja\nbaris tanpa waktu\n";
        let lines = parse_lrc(text);
        let shown: Vec<(u64, &str)> =
            lines.iter().map(|line| (line.at.as_millis() as u64, line.text.as_str())).collect();
        assert_eq!(
            shown,
            [
                (12_000, "Lampu kota mulai menyala"),
                (18_500, "Kita pulang lewat jalan biasa"),
                (25_000, ""),
                (31_200, "Langkah pelan saja"),
                (90_000, "Kita pulang lewat jalan biasa"),
            ]
        );

        // Offset positif memajukan semua baris, dan tidak ada yang sebelum nol.
        let lines = parse_lrc("[offset:+500]\n[00:00.20]Awal\n[00:02.00]Kedua");
        assert_eq!(lines[0].at, Duration::ZERO);
        assert_eq!(lines[1].at, Duration::from_millis(1500));
        assert!(parse_lrc("tanpa waktu sama sekali").is_empty());
    }

    /// Catatan karangan dengan waktu per kata, seperti dari LRCLIB. Teks di
    /// berkas katanya sedikit berbeda dari lirik biasanya.
    fn record_with_words(duration: f64) -> Value {
        let file = [
            "lines:",
            "- text: 'Lampu kota, menyala'",
            "  start_ms: 10000",
            "  end_ms: 13000",
            "  words:",
            "  - text: 'Lampu '",
            "    start_ms: 10100",
            "  - text: 'kota, '",
            "    start_ms: 10900",
            "  - text: menyala",
            "    start_ms: 11800",
            "- text: Kita  pulang",
            "  start_ms: 20010",
            "  words:",
            "  - text: 'Kita '",
            "    start_ms: 20010",
            "  - text: pu",
            "    start_ms: 20600",
            "  - text: lang",
            "    start_ms: 21000",
            "- text: Pagi",
            "  start_ms: 30000",
            "  end_ms: 31000",
            "  words: []",
        ];
        json!({
            "duration": duration,
            "instrumental": false,
            "hasWordSync": true,
            "syncedLyrics": "[00:10.00] Lampu kota menyala\n[00:12.50] \n[00:20.00] Kita pulang!\n[00:30.00] Pagi",
            "lyricsfile": file.join("\n"),
        })
    }

    #[test]
    fn words_get_their_times_from_lrclib() {
        let Some(Lyrics::Synced(lines)) = lyrics_of(&record_with_words(200.0)) else { panic!("lirik tersinkron") };
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["Lampu kota, menyala", "", "Kita pulang", "", "Pagi"]);
        let words =
            |line: &Line| line.words.iter().map(|word| (word.at.as_millis() as u64, word.from)).collect::<Vec<_>>();
        assert_eq!(words(&lines[0]), [(10_100, 0), (10_900, 6), (11_800, 12)]);
        assert_eq!(lines[0].until, Some(Duration::from_secs(13)));
        assert_eq!(lines[1].at, Duration::from_secs(13), "jedanya tidak mulai sebelum barisnya selesai");
        // Suku kata yang dipisah tetap di kata yang sama, dan spasi berlebih
        // tidak menggeser letaknya.
        assert_eq!(words(&lines[2]), [(20_010, 0), (20_600, 5), (21_000, 7)]);
        assert!(lines[2].until > Some(Duration::from_secs(21)) && lines[2].until < Some(Duration::from_secs(24)));
        assert_eq!(lines[3].at, Duration::from_millis(21_700), "jeda delapan detik yang tidak ditandai");
        assert!(lines[0].exact && lines[2].exact && !lines[4].exact);
        assert_eq!(lines[4].words, [Word { at: Duration::from_secs(30), from: 0 }], "diperkirakan");
        assert!(lines[4].until <= Some(Duration::from_secs(31)));
    }

    #[test]
    fn files_without_words_only_tell_where_lines_end() {
        let record = json!({
            "syncedLyrics": "[00:10.00] Lampu kota\n[00:20.00] Kita pulang",
            "lyricsfile": "lines:\n- text: Lampu kota\n  start_ms: 10020\n  end_ms: 11000\n  words: []\n",
        });
        let Some(Lyrics::Synced(lines)) = lyrics_of(&record) else { panic!("lirik tersinkron") };
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|line| !line.exact && line.words.len() == 2));
        assert!(lines[0].until <= Some(Duration::from_secs(11)), "{:?}", lines[0].until);
    }

    #[test]
    fn words_that_do_not_make_up_the_line_are_ignored() {
        let sung =
            |text: &str, at: u64| Sung { text: text.to_owned(), at: Duration::from_millis(at), ..Sung::default() };
        assert_eq!(placed("Kita pulang", &[sung("Kita ", 1), sung("pergi", 2)]), None);
        assert_eq!(placed("Kita pulang", &[sung("Kita", 1)]), None, "kurang satu kata");
        assert_eq!(placed("Kita", &[]), None);
        // Waktu yang mundur diluruskan.
        let words = placed("Kita pulang", &[sung("Kita ", 900), sung("pulang", 400)]).unwrap();
        assert_eq!(words.iter().map(|word| word.at.as_millis()).collect::<Vec<_>>(), [900, 900]);
    }

    #[test]
    fn missing_word_times_are_estimated() {
        let line = |seconds: f32, text: &str| Line::new(Duration::from_secs_f32(seconds), text);
        let lines = paced(vec![
            line(10.0, "Lampu kota menyala"),
            line(13.5, "Aku menunggu di sana"),
            line(17.5, ""),
            line(30.0, "Pulang"),
            line(60.0, "Esok pagi kita mulai lagi"),
        ]);
        for (index, line) in lines.iter().enumerate().filter(|(_, line)| !line.text.is_empty()) {
            let until = line.until.expect("akhirnya diperkirakan");
            assert_eq!(line.words[0], Word { at: line.at, from: 0 });
            assert!(line.words.windows(2).all(|pair| pair[0].at < pair[1].at && pair[0].from < pair[1].from));
            assert!(line.words.last().unwrap().at < until && !line.exact);
            if let Some(next) = lines.get(index + 1) {
                assert!(until <= next.at, "baris {index} selesai sebelum baris berikutnya");
            }
        }
        // Baris yang disambung baris lain memakai hampir seluruh waktunya, dan
        // satu kata sebelum jeda panjang tidak diseret sampai baris berikutnya.
        assert!(lines[0].until.unwrap() > Duration::from_millis(12_500), "{:?}", lines[0].until);
        assert!(lines[3].until.unwrap() < Duration::from_secs(33), "{:?}", lines[3].until);
        assert_eq!(paced(Vec::new()), Vec::new());
    }

    #[test]
    fn longer_words_take_longer() {
        let weights = |text: &str| {
            pieces(text).iter().map(|(from, weight)| (*from, (weight * 10.0).round() as i32)).collect::<Vec<_>>()
        };
        assert_eq!(weights("Di seberang jalan"), [(0, 13), (3, 33), (12, 23)]);
        assert_eq!(weights("ya, begitu"), [(0, 18), (4, 33)], "berhenti sebentar di tanda koma");
        // Hangul dihitung per suku, dan kana per huruf.
        assert_eq!(weights("\u{BC24} \u{D558}\u{B298}"), [(0, 13), (2, 23)]);
        assert_eq!(weights("\u{307E}\u{3061}\u{3063}"), [(0, 10), (1, 10), (2, 6)]);
        assert!(pieces("  ").is_empty());
    }

    #[test]
    fn word_times_are_worth_a_small_difference_in_length() {
        let plain = |duration: f64| json!({ "duration": duration, "syncedLyrics": "[00:01.00]Satu" });
        let chosen = |found: Value| pick(&found, Some(200.0)).expect("ada")["duration"].as_f64();
        assert_eq!(chosen(json!([plain(200.2), record_with_words(201.0)])), Some(201.0));
        assert_eq!(chosen(json!([plain(200.2), record_with_words(202.5)])), Some(200.2), "versi lain lagunya");

        let synced = |words: bool| {
            Some(Lyrics::Synced(vec![Line { exact: words, ..Line::new(Duration::from_secs(1), "Satu") }]))
        };
        assert_eq!(better(synced(true), synced(false)), synced(true));
        assert_eq!(better(synced(false), synced(false)), synced(false));
        assert_eq!(better(None, synced(false)), synced(false));
        assert_eq!(better(synced(false), Some(Lyrics::Instrumental)), synced(false));
        assert_eq!(better(Some(Lyrics::Plain(vec![])), Some(Lyrics::Instrumental)), Some(Lyrics::Instrumental));
    }

    #[test]
    fn synced_lyrics_come_first() {
        let record = json!({
            "instrumental": false,
            "plainLyrics": "Satu\nDua",
            "syncedLyrics": "[00:01.00]Satu\n[00:02.00]Dua",
        });
        let Some(Lyrics::Synced(lines)) = lyrics_of(&record) else { panic!("lirik tersinkron") };
        assert_eq!(lines.len(), 2);

        let plain = json!({ "instrumental": false, "plainLyrics": "Satu\n\nDua", "syncedLyrics": null });
        assert_eq!(lyrics_of(&plain), Some(Lyrics::Plain(vec!["Satu".into(), String::new(), "Dua".into()])));

        let instrumental = json!({ "instrumental": true, "plainLyrics": null, "syncedLyrics": null });
        assert_eq!(lyrics_of(&instrumental), Some(Lyrics::Instrumental));
        assert_eq!(lyrics_of(&json!({ "plainLyrics": "  ", "syncedLyrics": "" })), None);
    }

    #[test]
    fn picks_the_record_with_the_right_length() {
        let found = json!([
            { "duration": 250.0, "syncedLyrics": "[00:01.00]Salah panjang", "plainLyrics": "Salah panjang" },
            { "duration": 201.0, "syncedLyrics": null, "plainLyrics": "Hanya teks" },
            { "duration": 199.5, "syncedLyrics": "[00:01.00]Cocok", "plainLyrics": "Cocok" },
        ]);
        let chosen = pick(&found, Some(200.0)).expect("ada yang cocok");
        assert_eq!(chosen["duration"], 199.5);
        // Di antara yang tersinkron, panjang yang paling dekat menang.
        let close = json!([
            { "duration": 202.5, "syncedLyrics": "[00:01.00]Agak jauh" },
            { "duration": 200.4, "syncedLyrics": "[00:01.00]Paling dekat" },
        ]);
        assert_eq!(pick(&close, Some(200.0)).expect("ada")["duration"], 200.4);
        // Panjangnya tidak diketahui: yang tersinkron pertama.
        assert_eq!(pick(&found, None).expect("ada")["duration"], 250.0);
        assert!(pick(&found, Some(100.0)).is_none());
        assert!(pick(&json!({}), Some(100.0)).is_none());
    }

    #[test]
    fn plain_lines_keep_stanza_breaks() {
        // Teks karangan untuk uji.
        let lines = plain_lines(
            "
  Baris satu 
Baris dua

Baris tiga

",
        );
        assert_eq!(lines, ["Baris satu", "Baris dua", "", "Baris tiga"]);
        assert!(
            plain_lines(
                " 

 "
            )
            .is_empty()
        );
    }
}
