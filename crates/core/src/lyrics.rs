//! Lirik dari LRCLIB (lrclib.net), basis data lirik yang terbuka dan gratis.
//!
//! Lirik dicari dengan judul, penyanyi, album, dan panjang lagu. LRCLIB hanya
//! memberi lirik kalau panjang lagunya cocok sampai selisih dua detik, jadi
//! panjang dari berkas audionya yang dipakai kalau sudah diketahui. Kalau
//! pencarian tepat itu tidak memberi lirik bertimer, lirik dicari dengan judul
//! dan penyanyi saja, lalu dipilih yang bertimer dengan panjang paling dekat.
//!
//! LRCLIB diisi pengguna, dan waktunya dibuat untuk satu versi lagu. Versi lain
//! yang intronya berbeda membuat barisnya maju atau mundur. Kalau LRCLIB tidak
//! punya lirik bertimer, mesin memakai lirik YouTube Music sebagai cadangan
//! (lihat [`crate::Engine::lyrics`]).

use std::time::Duration;

use serde_json::Value;
use ureq::Agent;

use crate::error::{Error, Result};
use crate::http;
use crate::model::Song;
use crate::recording;

const API: &str = "https://lrclib.net/api";
/// LRCLIB meminta tiap aplikasi menyebut nama dan versinya di `User-Agent`.
pub const CLIENT: &str = concat!("BFTX Musik v", env!("CARGO_PKG_VERSION"));
/// Jawaban terbesar yang mau dibaca.
const MAX_BYTES: u64 = 512 * 1024;
/// Selisih panjang lagu yang masih dianggap lagu yang sama, dalam detik.
const TOLERANCE: f64 = 3.0;

/// Satu baris lirik tersinkron.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Saat baris ini mulai dinyanyikan, dihitung dari awal lagu.
    pub at: Duration,
    /// Isi baris. Kosong untuk jeda tanpa vokal.
    pub text: String,
}

/// Lirik sebuah lagu.
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Lrclib,
    /// Lirik YouTube Music. `credit` keterangan sumbernya dari YouTube,
    /// misalnya "Sumber: Musixmatch".
    YouTube {
        credit: Option<String>,
    },
}

/// Lirik beserta asalnya.
#[derive(Debug, Clone, PartialEq, Eq)]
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
                Some(Lyrics::Synced(lines)) => return Ok(Some(Lyrics::Synced(lines))),
                other => exact = other,
            }
        }
    }

    // Judul video musik sering memuat "(Official Video)", yang tidak ada di
    // LRCLIB.
    let title = recording::plain_title(song);
    let found = get(agent, "search", &[("track_name", title.as_str()), ("artist_name", artist)])?;
    let picked = found.as_ref().and_then(|found| pick(found, seconds)).and_then(lyrics_of);
    Ok(match (picked, exact) {
        (Some(Lyrics::Synced(lines)), _) => Some(Lyrics::Synced(lines)),
        (_, Some(exact)) => Some(exact),
        (picked, None) => picked,
    })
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
            return Some(Lyrics::Synced(lines));
        }
    }
    let plain = text("plainLyrics")?;
    Some(Lyrics::Plain(plain.lines().map(|line| line.trim().to_owned()).collect()))
}

/// Catatan dari hasil cari LRCLIB yang paling cocok: panjangnya sesuai
/// `seconds` kalau diketahui, lirik tersinkron didahulukan, lalu yang
/// panjangnya paling dekat.
fn pick(found: &Value, seconds: Option<f64>) -> Option<&Value> {
    let records = found.as_array()?;
    let gap = |record: &Value| match (seconds, record.get("duration").and_then(Value::as_f64)) {
        (Some(wanted), Some(length)) => Some((wanted - length).abs()).filter(|gap| *gap <= TOLERANCE),
        (Some(_), None) => None,
        (None, _) => Some(0.0),
    };
    let synced =
        |record: &Value| record.get("syncedLyrics").and_then(Value::as_str).is_some_and(|text| !text.trim().is_empty());
    records
        .iter()
        .filter(|record| lyrics_of(record).is_some())
        .filter_map(|record| gap(record).map(|gap| (record, gap)))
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
            lines.push(Line { at, text: words.clone() });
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
