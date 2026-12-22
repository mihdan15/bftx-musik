//! Terjemahan dan bacaan Latin lirik lewat Google Terjemahan.
//!
//! Alamat yang dipakai di sini tidak butuh kunci dan tidak resmi untuk
//! aplikasi lain, jadi bisa berubah atau menolak sewaktu-waktu. Pemanggil
//! harus siap menampilkan lirik aslinya saja. Google juga menolak pengirim
//! yang terlalu sering bertanya, jadi satu lirik cukup satu permintaan untuk
//! tiap hal, dan baris yang berulang hanya dikirim sekali.
//!
//! Yang dikirim hanya baris liriknya. Judul, penyanyi, dan akun tidak ikut.

use std::collections::{HashMap, HashSet};

use serde_json::Value;
use ureq::Agent;

use crate::error::{Error, Result};
use crate::http;
use crate::lyrics::CLIENT;

const API: &str = "https://translate.googleapis.com/translate_a";
/// Jawaban terbesar yang mau dibaca.
const MAX_BYTES: u64 = 1024 * 1024;
/// Isi satu permintaan: paling banyak sekian baris dan sekian huruf.
const BATCH_LINES: usize = 120;
const BATCH_CHARS: usize = 6000;
/// Paling banyak permintaan untuk satu lirik.
const MAX_REQUESTS: usize = 6;
/// Pemisah antarbaris pada permintaan bacaan Latin. Untuk bahasa Jepang,
/// ganti baris hilang di jawabannya, sedangkan tanda ini tetap ada.
const MARK: char = '|';

/// Bahasa tujuan yang bisa dipilih: kode di Google Terjemahan dan namanya.
pub const LANGUAGES: [(&str, &str); 22] = [
    ("id", "Indonesia"),
    ("en", "Inggris"),
    ("ar", "Arab"),
    ("nl", "Belanda"),
    ("tl", "Filipino"),
    ("hi", "Hindi"),
    ("it", "Italia"),
    ("jw", "Jawa"),
    ("ja", "Jepang"),
    ("de", "Jerman"),
    ("ko", "Korea"),
    ("ms", "Melayu"),
    ("pt", "Portugis"),
    ("fr", "Prancis"),
    ("ru", "Rusia"),
    ("es", "Spanyol"),
    ("su", "Sunda"),
    ("th", "Thai"),
    ("zh-CN", "Tionghoa (sederhana)"),
    ("zh-TW", "Tionghoa (tradisional)"),
    ("tr", "Turki"),
    ("vi", "Vietnam"),
];

/// Nama bahasa untuk kode `code`, kalau ada di [`LANGUAGES`].
pub fn language_name(code: &str) -> Option<&'static str> {
    LANGUAGES.iter().find(|(known, _)| *known == code).map(|(_, name)| *name)
}

/// Terjemahan sebuah lirik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    /// Kode bahasa sebagian besar liriknya, misalnya "ja". Kosong kalau
    /// liriknya tidak punya satu huruf pun.
    pub from: String,
    /// Terjemahan tiap baris, sebanyak dan seurut baris aslinya. `None` untuk
    /// baris yang tidak perlu diterjemahkan: kosong, sudah dalam bahasa
    /// tujuan, atau hasilnya sama saja.
    pub lines: Vec<Option<String>>,
}

impl Translation {
    /// Tidak ada baris yang perlu diterjemahkan.
    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(Option::is_none)
    }
}

/// Menerjemahkan `lines` ke bahasa `to`, salah satu kode di [`LANGUAGES`].
pub fn translate(agent: &Agent, lines: &[String], to: &str) -> Result<Translation> {
    let distinct = distinct(lines, |line| line.chars().any(char::is_alphabetic));
    let mut found = HashMap::new();
    for batch in batches(&distinct).into_iter().take(MAX_REQUESTS) {
        let form: Vec<(&str, &str)> = batch.iter().map(|line| ("q", *line)).collect();
        let answer = post(agent, "t", &[("sl", "auto"), ("tl", to)], form)?;
        let translated = parse_translations(&answer, batch.len())?;
        found.extend(batch.iter().copied().zip(translated));
    }
    Ok(assemble(lines, &found, to))
}

/// Bacaan `lines` dalam huruf Latin, sebanyak dan seurut baris aslinya.
/// `None` untuk baris yang sudah berhuruf Latin.
pub fn romanize(agent: &Agent, lines: &[String]) -> Result<Vec<Option<String>>> {
    let distinct = distinct(lines, needs_latin);
    let mut found = HashMap::new();
    let mut waiting = batches(&distinct);
    waiting.reverse();
    let mut requests = 0;
    while let Some(batch) = waiting.pop() {
        if requests == MAX_REQUESTS {
            break;
        }
        requests += 1;
        let joined = join_marked(batch);
        let answer = post(agent, "single", &[("sl", "auto"), ("tl", "en"), ("dt", "rm")], vec![("q", &joined)])?;
        match parse_readings(&answer, batch.len()) {
            Some(readings) => found.extend(batch.iter().copied().zip(readings)),
            // Jumlah potongannya tidak cocok, jadi tidak jelas bacaan mana
            // milik baris mana. Dicoba lagi dalam dua bagian.
            None if batch.len() > 1 => {
                let (first, second) = batch.split_at(batch.len() / 2);
                waiting.push(second);
                waiting.push(first);
            }
            None => {}
        }
    }
    if found.is_empty() && !distinct.is_empty() {
        return Err(Error::Parse("bacaan Latin tidak ada di jawaban Google Terjemahan".to_owned()));
    }
    let reading = |line: &String| found.get(line.trim()).filter(|text| !same_words(text, line)).cloned();
    Ok(lines.iter().map(reading).collect())
}

/// Benar kalau `text` memuat huruf di luar aksara Latin, misalnya kana,
/// hangul, atau huruf Arab.
pub fn needs_latin(text: &str) -> bool {
    text.chars().any(|c| c.is_alphabetic() && !is_latin(c))
}

fn is_latin(c: char) -> bool {
    matches!(
        c,
        '\u{0000}'..='\u{02FF}'
            | '\u{1D00}'..='\u{1DBF}'
            | '\u{1E00}'..='\u{1EFF}'
            | '\u{2071}'..='\u{209C}'
            | '\u{2C60}'..='\u{2C7F}'
            | '\u{A720}'..='\u{A7FF}'
            | '\u{AB30}'..='\u{AB6F}'
            | '\u{FB00}'..='\u{FB06}'
            | '\u{FF21}'..='\u{FF5A}'
    )
}

/// Baris yang memenuhi `wanted`, tanpa spasi di tepinya dan tanpa kembar.
fn distinct(lines: &[String], wanted: impl Fn(&str) -> bool) -> Vec<&str> {
    let mut seen = HashSet::new();
    lines.iter().map(|line| line.trim()).filter(|line| wanted(line) && seen.insert(*line)).collect()
}

/// Membagi baris ke beberapa permintaan yang tidak terlalu besar.
fn batches<'a, 'b>(lines: &'b [&'a str]) -> Vec<&'b [&'a str]> {
    let mut parts = Vec::new();
    let (mut start, mut chars) = (0, 0);
    for (index, line) in lines.iter().enumerate() {
        let length = line.chars().count();
        if index > start && (index - start == BATCH_LINES || chars + length > BATCH_CHARS) {
            parts.push(&lines[start..index]);
            (start, chars) = (index, 0);
        }
        chars += length;
    }
    if start < lines.len() {
        parts.push(&lines[start..]);
    }
    parts
}

fn post(agent: &Agent, path: &str, query: &[(&str, &str)], form: Vec<(&str, &str)>) -> Result<Value> {
    let mut response = agent
        .post(format!("{API}/{path}"))
        .query_pairs([("client", "gtx"), ("ie", "UTF-8"), ("oe", "UTF-8")])
        .query_pairs(query.iter().copied())
        .header("User-Agent", CLIENT)
        .send_form(form)?;
    let code = response.status().as_u16();
    if code != 200 {
        return Err(Error::Status { code, what: "terjemahan" });
    }
    let bytes = http::read_body(&mut response, MAX_BYTES, "Google Terjemahan")?;
    // Penolakan kadang datang sebagai halaman web.
    serde_json::from_slice(&bytes)
        .map_err(|_| Error::Parse("Google Terjemahan menjawab dengan halaman web, bukan terjemahan".to_owned()))
}

/// Terjemahan dan bahasa asal tiap baris, dari jawaban berbentuk
/// `[["teks", "ja"], ...]`.
fn parse_translations(answer: &Value, count: usize) -> Result<Vec<(String, String)>> {
    let unknown = || Error::Parse("bentuk jawaban Google Terjemahan tidak dikenal".to_owned());
    let rows = answer.as_array().ok_or_else(unknown)?;
    if rows.len() != count {
        return Err(unknown());
    }
    rows.iter()
        .map(|row| {
            let text = row.get(0).and_then(Value::as_str).ok_or_else(unknown)?;
            let from = row.get(1).and_then(Value::as_str).unwrap_or_default();
            Ok((text.trim().to_owned(), from.to_owned()))
        })
        .collect()
}

/// Memasangkan terjemahan ke baris-baris aslinya.
fn assemble(lines: &[String], found: &HashMap<&str, (String, String)>, to: &str) -> Translation {
    let mut letters: HashMap<&str, usize> = HashMap::new();
    for (line, (_, from)) in found {
        *letters.entry(from.as_str()).or_default() += line.chars().filter(|c| c.is_alphabetic()).count();
    }
    // Kalau jumlah hurufnya sama, kode bahasanya yang memutuskan, supaya
    // hasilnya tidak berubah-ubah.
    let from = letters.iter().max_by_key(|(code, count)| (**count, **code)).map_or("", |(code, _)| *code);

    let translated = |line: &String| {
        let (text, line_from) = found.get(line.trim())?;
        // Bahasa tiap baris ditebak dari baris itu saja, jadi bahasa serumpun
        // sering tertukar. Di lagu yang memang berbahasa tujuan, baris
        // seperti itu tidak perlu diterjemahkan.
        let there = line_from == to || (from == to && akin(line_from, to));
        // Aksara tanpa huruf besar menghasilkan terjemahan berhuruf kecil di
        // awal baris. Baris asli yang memang berhuruf kecil dibiarkan.
        let small = line.chars().find(|c| c.is_alphabetic()).is_some_and(char::is_lowercase);
        let shown = || if small { text.clone() } else { capitalized(text) };
        (!there && !text.is_empty() && !same_words(text, line)).then(shown)
    };
    let translated = lines.iter().map(translated).collect();
    Translation { from: from.to_owned(), lines: translated }
}

/// Bahasa yang sering tertukar dengan bahasa tujuan pada baris pendek.
fn akin(from: &str, to: &str) -> bool {
    const FAMILY: [&str; 11] = ["id", "ms", "jw", "jv", "su", "min", "ban", "bjn", "bug", "ace", "mad"];
    matches!(to, "id" | "ms") && FAMILY.contains(&from)
}

/// Benar kalau huruf dan angka kedua teks sama, tanpa melihat tanda baca dan
/// besar kecilnya huruf.
fn same_words(first: &str, second: &str) -> bool {
    let words =
        |text: &str| -> String { text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() };
    words(first) == words(second)
}

fn join_marked(lines: &[&str]) -> String {
    let clean: Vec<String> = lines.iter().map(|line| line.replace(MARK, "/")).collect();
    clean.join(&format!(" {MARK} \n"))
}

/// Bacaan Latin tiap baris dari jawaban `dt=rm`. `None` kalau jumlahnya
/// bukan `count`.
fn parse_readings(answer: &Value, count: usize) -> Option<Vec<String>> {
    let text: String =
        answer.get(0)?.as_array()?.iter().filter_map(|part| part.get(3).and_then(Value::as_str)).collect();
    let readings: Vec<String> = text.split(MARK).map(capitalized).collect();
    (readings.len() == count && readings.iter().all(|reading| !reading.is_empty())).then_some(readings)
}

/// Tanpa spasi di tepinya dan diawali huruf besar. Google hanya membesarkan
/// huruf pertama baris pertama.
fn capitalized(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    // Semua baris di sini dikarang sendiri, bukan lirik lagu.
    use serde_json::json;

    use super::*;

    fn lines(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| (*text).to_owned()).collect()
    }

    fn translated(texts: &[&str], answer: Value, to: &str) -> Translation {
        let lines = lines(texts);
        let distinct = distinct(&lines, |line| line.chars().any(char::is_alphabetic));
        let pairs = parse_translations(&answer, distinct.len()).unwrap();
        assemble(&lines, &distinct.into_iter().zip(pairs).collect(), to)
    }

    #[test]
    fn language_codes_are_known_and_unique() {
        assert_eq!(language_name("id"), Some("Indonesia"));
        assert_eq!(language_name("zz"), None);
        let codes: HashSet<_> = LANGUAGES.iter().map(|(code, _)| code).collect();
        assert_eq!(codes.len(), LANGUAGES.len());
    }

    #[test]
    fn translations_land_on_their_lines() {
        let song = ["今日は天気がいいです", "", "猫が寝ています", "♪", " 今日は天気がいいです "];
        let answer = json!([["Cuacanya bagus hari ini", "ja"], ["kucing sedang tidur", "ja"]]);
        let found = translated(&song, answer, "id");
        assert_eq!(found.from, "ja");
        assert_eq!(
            found.lines,
            [
                Some("Cuacanya bagus hari ini".to_owned()),
                None,
                Some("Kucing sedang tidur".to_owned()),
                None,
                Some("Cuacanya bagus hari ini".to_owned()),
            ]
        );
        assert!(!found.is_empty());
    }

    #[test]
    fn lines_already_in_the_target_language_stay_alone() {
        let song = ["Hujan turun lagi di halte", "Kopi ini sudah dingin", "Good morning my friend"];
        let answer = json!([
            ["Hujan turun lagi di halte", "id"],
            // Satu baris Indonesia ditebak sebagai Melayu.
            ["Kopi ini telah dingin", "ms"],
            ["Selamat pagi temanku", "en"],
        ]);
        let found = translated(&song, answer, "id");
        assert_eq!(found.from, "id");
        assert_eq!(found.lines, [None, None, Some("Selamat pagi temanku".to_owned())]);
    }

    #[test]
    fn a_song_in_a_neighbouring_language_is_translated() {
        let song = ["Udan maneh neng halte", "Kopine wis adem", "La la la"];
        let answer = json!([["Hujan lagi di halte", "jw"], ["Kopinya sudah dingin", "jw"], ["La la la", "id"]]);
        let found = translated(&song, answer, "id");
        assert_eq!(found.from, "jw");
        assert_eq!(
            found.lines,
            [Some("Hujan lagi di halte".to_owned()), Some("Kopinya sudah dingin".to_owned()), None]
        );
    }

    #[test]
    fn same_words_with_other_punctuation_are_not_shown() {
        let found = translated(&["Taksi, taksi!"], json!([["taksi taksi", "en"]]), "id");
        assert!(found.is_empty());
    }

    #[test]
    fn a_line_that_starts_small_stays_small() {
        let found = translated(
            &["and the kettle sings", "The rain is late"],
            json!([["dan ketel bernyanyi", "en"], ["hujan terlambat", "en"]]),
            "id",
        );
        assert_eq!(found.lines, [Some("dan ketel bernyanyi".to_owned()), Some("Hujan terlambat".to_owned())]);
    }

    #[test]
    fn unknown_answers_are_errors() {
        assert!(parse_translations(&json!({"galat": 1}), 1).is_err());
        assert!(parse_translations(&json!([["satu", "id"]]), 2).is_err());
        assert!(parse_translations(&json!([[1, "id"]]), 1).is_err());
    }

    #[test]
    fn readings_are_split_at_the_marks() {
        let answer = json!([[[null, null, null, "Kyō wa tenki ga īdesu | neko ga  nete imasu"]], null, "ja"]);
        let readings = parse_readings(&answer, 2).unwrap();
        assert_eq!(readings, ["Kyō wa tenki ga īdesu", "Neko ga nete imasu"]);
        assert_eq!(parse_readings(&answer, 3), None);
        assert_eq!(parse_readings(&json!([[]]), 1), None);
        assert_eq!(parse_readings(&json!({}), 1), None);
    }

    #[test]
    fn only_other_scripts_need_a_reading() {
        for text in ["猫", "カフェ latte", "안녕", "Привет", "مرحبا", "สวัสดี", "नमस्ते"]
        {
            assert!(needs_latin(text), "{text}");
        }
        for text in ["Selamat pagi", "Café à la crème", "Đường về", "123 !?", "♪", "ＡＢＣ"] {
            assert!(!needs_latin(text), "{text}");
        }
    }

    #[test]
    fn marks_inside_a_line_do_not_split_it() {
        assert_eq!(join_marked(&["satu | dua", "tiga"]), "satu / dua | \ntiga");
    }

    #[test]
    fn long_lyrics_are_sent_in_parts() {
        let many: Vec<String> = (0..260).map(|index| format!("baris {index}")).collect();
        let refs: Vec<&str> = many.iter().map(String::as_str).collect();
        let sizes: Vec<usize> = batches(&refs).iter().map(|part| part.len()).collect();
        assert_eq!(sizes, [120, 120, 20]);

        let long = "a".repeat(4000);
        let refs = [long.as_str(), long.as_str(), "pendek"];
        let sizes: Vec<usize> = batches(&refs).iter().map(|part| part.len()).collect();
        assert_eq!(sizes, [1, 2]);
        assert!(batches(&[]).is_empty());
    }
}
