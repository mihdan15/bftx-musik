//! Bentuk JSON yang dikirim ke Kotlin dan dibaca darinya. Sengaja datar dan
//! tidak mengikuti bentuk serde model mesin, supaya perubahan di mesin tidak
//! diam-diam merusak aplikasi Android.
//!
//! - Lagu: `{"id", "title", "artists": [{"name", "id"}], "album": {"name", "id"} | null,
//!   "duration": detik | null, "thumb": alamat | null, "explicit"}`
//! - Tautan: `{"kind": "album" | "playlist" | "artist", "id", "title", "subtitle", "thumb"}`
//! - Kartu rak: `{"song": lagu}` atau `{"link": tautan}`
//! - Rak: `{"title", "cards"}`
//! - Halaman: `{"kind", "id", "title", "subtitle", "thumb", "songs", "shelves"}`
//! - Lirik: `{"kind": "synced" | "plain" | "instrumental", "lines": [baris],
//!   "source": "lrclib" | "youtube", "credit", "foreign"}`. `foreign` benar
//!   kalau ada baris yang bisa diberi bacaan Latin.
//! - Baris lirik: `{"ms", "text"}`. Yang bertimer juga punya `words`, yaitu
//!   waktu dan huruf pertama tiap katanya bergantian dalam satu daftar, dan
//!   `until`, kapan kata terakhirnya selesai. Hurufnya dihitung dalam satuan
//!   UTF-16 seperti di Kotlin.
//! - Terjemahan: `{"from": bahasa asalnya | null, "lines": [teks | null]}`.
//!   Bacaan Latin hanya daftar barisnya.
//! - Suasana: `{"title", "params", "color"}`
//! - Jelajahi: `{"moods": [suasana], "shelves": [rak]}`
//! - Yang baru: `[{"version", "changes": [{"mark", "title", "text"}]}]`
//! - Warna: satu bilangan `0xAARRGGBB`.
//! - Tema: semua warna [`Palette`], ditambah `picture` untuk isi di atas
//!   gambar, atau null kalau warnanya sama saja.

use std::time::Duration;

use bftx_musik_core::equalizer::{BANDS, MAX_GAIN, PRESETS};
use bftx_musik_core::lyrics::{Found, Line, Lyrics, Source};
use bftx_musik_core::model::{
    Account, AccountLibrary, Card, Explore, Link, Mood, Named, Page, Resolved, Shelf, Song, Target, is_video_id,
};
use bftx_musik_core::news::News;
use bftx_musik_core::offline::Key;
use bftx_musik_core::palette::{self, ACCENTS, Palette, Rgb, THEMES};
use bftx_musik_core::translate::{self, LANGUAGES, Translation};
use bftx_musik_core::update;
use serde_json::{Value, json};

pub fn song(song: &Song) -> Value {
    json!({
        "id": song.video_id,
        "title": song.title,
        "artists": song.artists.iter().map(named).collect::<Vec<_>>(),
        "album": song.album.as_ref().map(named),
        "duration": song.duration_secs,
        "thumb": song.thumbnail,
        "explicit": song.explicit,
    })
}

pub fn songs(list: &[Song]) -> Value {
    json!(list.iter().map(song).collect::<Vec<_>>())
}

fn named(named: &Named) -> Value {
    json!({ "name": named.name, "id": named.browse_id })
}

/// Jenis dan ID halaman.
fn target(target: &Target) -> (&'static str, &str) {
    match target {
        Target::Album(id) => ("album", id),
        Target::Playlist(id) => ("playlist", id),
        Target::Artist(id) => ("artist", id),
    }
}

pub fn link(link: &Link) -> Value {
    let (kind, id) = target(&link.target);
    json!({ "kind": kind, "id": id, "title": link.title, "subtitle": link.subtitle, "thumb": link.thumbnail })
}

pub fn links(list: &[Link]) -> Value {
    json!(list.iter().map(link).collect::<Vec<_>>())
}

pub fn shelf(shelf: &Shelf) -> Value {
    let cards: Vec<Value> = shelf
        .cards
        .iter()
        .map(|card| match card {
            Card::Song(found) => json!({ "song": song(found) }),
            Card::Link(found) => json!({ "link": link(found) }),
        })
        .collect();
    json!({ "title": shelf.title, "cards": cards })
}

pub fn shelves(list: &[Shelf]) -> Value {
    json!(list.iter().map(shelf).collect::<Vec<_>>())
}

pub fn explore(explore: &Explore) -> Value {
    let moods: Vec<Value> = explore
        .moods
        .iter()
        .map(|mood| json!({ "title": mood.title, "params": mood.params, "color": color(mood.color) }))
        .collect();
    json!({ "moods": moods, "shelves": shelves(&explore.shelves) })
}

/// Suasana dari JSON Kotlin.
pub fn mood_from(value: &Value) -> Option<Mood> {
    let text = |name: &str| value.get(name)?.as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    Some(Mood { title: text("title")?, params: text("params")?, color: value.get("color").and_then(rgb_from)? })
}

pub fn page(page: &Page) -> Value {
    let (kind, id) = target(&page.target);
    json!({
        "kind": kind,
        "id": id,
        "title": page.title,
        "subtitle": page.subtitle,
        "thumb": page.thumbnail,
        "songs": songs(&page.songs),
        "shelves": shelves(&page.shelves),
    })
}

pub fn lyrics(found: &Found) -> Value {
    let (kind, lines) = match &found.lyrics {
        Lyrics::Synced(lines) => ("synced", lines.iter().map(timed_line).collect()),
        Lyrics::Plain(lines) => {
            ("plain", lines.iter().map(|text| json!({ "ms": Value::Null, "text": text })).collect())
        }
        Lyrics::Instrumental => ("instrumental", Vec::new()),
    };
    let (source, credit) = match &found.source {
        Source::Lrclib => ("lrclib", None),
        Source::YouTube { credit } => ("youtube", credit.as_deref()),
    };
    let foreign = found.lyrics.texts().iter().any(|line| translate::needs_latin(line));
    json!({ "kind": kind, "lines": lines, "source": source, "credit": credit, "foreign": foreign })
}

fn milliseconds(time: Duration) -> u64 {
    time.as_millis() as u64
}

/// Sebaris lirik bertimer dengan waktu tiap katanya.
fn timed_line(line: &Line) -> Value {
    let mut letters = line.text.chars();
    let (mut counted, mut place) = (0, 0);
    let words: Vec<u64> = line
        .words
        .iter()
        .flat_map(|word| {
            let passed = letters.by_ref().take(word.from.saturating_sub(counted));
            place += passed.map(|letter| letter.len_utf16() as u64).sum::<u64>();
            counted = word.from;
            [milliseconds(word.at), place]
        })
        .collect();
    json!({
        "ms": milliseconds(line.at),
        "text": line.text,
        "words": words,
        "until": line.until.map(milliseconds),
    })
}

/// Bahasa asalnya dikirim sebagai nama yang bisa ditampilkan. Kosong kalau
/// bahasanya tidak ada di daftar.
pub fn translation(found: &Translation) -> Value {
    json!({ "from": translate::language_name(&found.from), "lines": found.lines })
}

/// Pilihan yang tetap selama aplikasi berjalan.
pub fn catalog() -> Value {
    json!({
        "languages": LANGUAGES.map(|(code, name)| json!({ "code": code, "name": name })),
        "bands": BANDS,
        "presets": PRESETS.map(|(name, gains)| json!({ "name": name, "gains": gains })),
        "maxGain": MAX_GAIN,
        "version": update::RUNNING,
        "website": update::WEBSITE,
    })
}

/// Warna sebagai satu bilangan `0xAARRGGBB`, tanpa tembus pandang.
pub fn color([red, green, blue]: Rgb) -> u32 {
    u32::from_be_bytes([0xFF, red, green, blue])
}

fn rgb_from(value: &Value) -> Option<Rgb> {
    let [_, red, green, blue] = u32::try_from(value.as_u64()?).ok()?.to_be_bytes();
    Some([red, green, blue])
}

/// Piksel gambar dari daftar bilangan `0xAARRGGBB`, jadi RGBA.
pub fn pixels_from(value: &Value) -> Option<Vec<[u8; 4]>> {
    let pixel = |value: &Value| {
        let [alpha, red, green, blue] = u32::try_from(value.as_u64()?).ok()?.to_be_bytes();
        Some([red, green, blue, alpha])
    };
    value.get("pixels")?.as_array()?.iter().map(pixel).collect()
}

/// Tema, aksen, dan warna sampul yang sedang dipakai.
pub struct Look {
    pub theme: String,
    pub accent: Option<String>,
    pub cover: Option<Rgb>,
}

/// Isian yang tidak ada atau tidak dikenal memberi pilihan bawaan.
pub fn look_from(value: &Value) -> Look {
    let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    Look {
        theme: text("theme").unwrap_or_else(|| palette::DEFAULT.to_owned()),
        accent: text("accent"),
        cover: value.get("cover").and_then(rgb_from),
    }
}

pub fn palette(palette: &Palette) -> Value {
    let mut value = colors(palette);
    let over = palette.over_picture();
    value["picture"] = if over == *palette { Value::Null } else { colors(&over) };
    value
}

fn colors(palette: &Palette) -> Value {
    json!({
        "dark": palette.dark,
        "accent": color(palette.accent),
        "onAccent": color(palette.on_accent),
        "accentText": color(palette.accent_text),
        "bg": color(palette.bg),
        "panel": color(palette.panel),
        "surface": color(palette.surface),
        "surfaceHigh": color(palette.surface_high),
        "line": color(palette.line),
        "strong": color(palette.strong),
        "text": color(palette.text),
        "muted": color(palette.muted),
        "faint": color(palette.faint),
        "warn": color(palette.warn),
        "danger": color(palette.danger),
        "shade": color(palette.shade),
    })
}

/// Semua tema dengan warnanya untuk aksen dan sampul sekarang, dan pilihan
/// aksen untuk tema yang dipakai. Aksen pertama bawaan temanya, tanpa `id`.
pub fn themes(look: &Look) -> Value {
    let accent = look.accent.as_deref();
    let themes = THEMES.map(|theme| {
        let colors = palette::resolve(theme.id, accent, look.cover);
        json!({ "id": theme.id, "name": theme.name, "palette": palette(&colors) })
    });
    let own = palette::resolve(&look.theme, None, look.cover);
    let mut accents = vec![json!({ "id": null, "name": "Bawaan tema", "color": color(own.accent) })];
    accents.extend(ACCENTS.map(
        |accent| json!({ "id": accent.id, "name": accent.name, "color": color(own.with_accent(accent.color).accent) }),
    ));
    json!({ "themes": themes, "accents": accents })
}

pub fn account(account: &Account) -> Value {
    json!({ "name": account.name, "handle": account.handle, "photo": account.photo })
}

pub fn library(library: &AccountLibrary) -> Value {
    json!({
        "playlists": links(&library.playlists),
        "albums": links(&library.albums),
        "artists": links(&library.artists),
        "history": songs(&library.history),
    })
}

/// Alamat audio sebuah lagu. `hls` alamat daftar audio HLS, kalau ada.
/// Isinya alamat yang terikat ke IP pengguna: jangan ditulis ke log.
pub fn resolved(resolved: &Resolved, hls: Option<&str>) -> Value {
    json!({
        "id": resolved.video_id,
        "hls": hls,
        "url": resolved.format.url,
        "length": resolved.format.content_length,
        "ua": resolved.user_agent,
        "loudness": resolved.format.loudness_db,
        "duration": resolved.duration_secs,
    })
}

/// Lagu dari JSON Kotlin. `None` kalau ID atau judulnya tidak sah.
pub fn song_from(value: &Value) -> Option<Song> {
    let id = value.get("id")?.as_str()?;
    if !is_video_id(id) {
        return None;
    }
    let title = value.get("title")?.as_str()?.to_owned();
    let artists = value
        .get("artists")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(named_from).collect())
        .unwrap_or_default();
    Some(Song {
        video_id: id.to_owned(),
        title,
        artists,
        album: value.get("album").and_then(named_from),
        duration_secs: value.get("duration").and_then(Value::as_u64).and_then(|secs| u32::try_from(secs).ok()),
        thumbnail: value.get("thumb").and_then(Value::as_str).map(str::to_owned),
        explicit: value.get("explicit").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn named_from(value: &Value) -> Option<Named> {
    let name = value.get("name")?.as_str()?.to_owned();
    Some(Named { name, browse_id: value.get("id").and_then(Value::as_str).map(str::to_owned) })
}

/// Halaman dari `{"kind", "id"}`. Jenisnya harus cocok dengan awalan ID.
pub fn target_from(value: &Value) -> Option<Target> {
    let found = Target::from_browse_id(value.get("id")?.as_str()?)?;
    let kind = value.get("kind")?.as_str()?;
    (target(&found).0 == kind).then_some(found)
}

/// Pasangan nama dan nilai kuki dari `[["nama", "nilai"], ...]`.
pub fn pairs(value: &Value) -> Option<Vec<(String, String)>> {
    value
        .as_array()?
        .iter()
        .map(|pair| match pair.as_array()?.as_slice() {
            [name, value] => Some((name.as_str()?.to_owned(), value.as_str()?.to_owned())),
            _ => None,
        })
        .collect()
}

/// Yang baru di tiap versi.
pub fn news(list: &[News]) -> Value {
    let versions = list.iter().map(|news| {
        let changes = news.changes.iter();
        let changes =
            changes.map(|change| json!({ "mark": change.mark.key(), "title": change.title, "text": change.text }));
        json!({ "version": news.version, "changes": changes.collect::<Vec<_>>() })
    });
    json!(versions.collect::<Vec<_>>())
}

/// Kunci lagu offline di isian `key`, ditulis sebagai 64 angka heksadesimal.
pub fn key_from(value: &Value) -> Option<Key> {
    let text = value.get("key")?.as_str()?;
    let byte = |at: usize| u8::from_str_radix(text.get(at..at + 2)?, 16).ok();
    let bytes: Option<Vec<u8>> = (0..text.len()).step_by(2).map(byte).collect();
    bytes?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::lyrics::Word;

    use super::*;

    fn made_up_song() -> Song {
        Song {
            video_id: "aaaaaaaaaa1".to_owned(),
            title: "Jalan Pulang".to_owned(),
            artists: vec![Named { name: "Senja Kala".to_owned(), browse_id: Some("UCsenja".to_owned()) }],
            album: Some(Named { name: "Rumah Kayu".to_owned(), browse_id: None }),
            duration_secs: Some(243),
            thumbnail: Some("https://lh3.googleusercontent.com/a=w120-h120".to_owned()),
            explicit: false,
        }
    }

    #[test]
    fn songs_round_trip() {
        let song = made_up_song();
        let value = super::song(&song);
        assert_eq!(value["id"], "aaaaaaaaaa1");
        assert_eq!(value["artists"][0]["id"], "UCsenja");
        assert!(value["album"]["id"].is_null());
        assert_eq!(song_from(&value), Some(song));
        assert_eq!(song_from(&json!({ "id": "pendek", "title": "x" })), None);
    }

    #[test]
    fn links_cards_and_targets() {
        let link = Link {
            target: Target::Playlist("VLPLrekaan".to_owned()),
            title: "Teman Perjalanan".to_owned(),
            subtitle: "Playlist".to_owned(),
            thumbnail: None,
        };
        let shelf = shelf(&Shelf {
            title: "Rak".to_owned(),
            cards: vec![Card::Link(link.clone()), Card::Song(made_up_song())],
        });
        assert_eq!(shelf["cards"][0]["link"]["kind"], "playlist");
        assert_eq!(shelf["cards"][1]["song"]["title"], "Jalan Pulang");
        assert_eq!(target_from(&json!({ "kind": "playlist", "id": "VLPLrekaan" })), Some(link.target));
        assert_eq!(target_from(&json!({ "kind": "album", "id": "VLPLrekaan" })), None, "jenis tidak cocok");
        assert_eq!(target_from(&json!({ "kind": "album", "id": "../rahasia" })), None);
    }

    #[test]
    fn lyrics_in_milliseconds() {
        let found = Found {
            lyrics: Lyrics::Synced(vec![Line::new(Duration::from_millis(10_500), "Baris rekaan")]),
            source: Source::YouTube { credit: Some("Sumber: Contoh".to_owned()) },
        };
        let value = lyrics(&found);
        assert_eq!(value["kind"], "synced");
        let bare = json!({ "ms": 10_500, "text": "Baris rekaan", "words": [], "until": null });
        assert_eq!(value["lines"][0], bare, "belum ada waktu katanya");
        assert_eq!(value["source"], "youtube");
        assert_eq!(value["credit"], "Sumber: Contoh");
        let plain = lyrics(&Found { lyrics: Lyrics::Plain(vec!["a".to_owned()]), source: Source::Lrclib });
        assert!(plain["lines"][0]["ms"].is_null());
        assert!(plain["credit"].is_null());
        assert_eq!(plain["foreign"], false);
        let kana = lyrics(&Found { lyrics: Lyrics::Plain(vec!["あ".to_owned()]), source: Source::Lrclib });
        assert_eq!(kana["foreign"], true);
    }

    #[test]
    fn words_are_placed_like_kotlin_counts_letters() {
        // Tanda musik ini dua satuan UTF-16, tetapi satu huruf di Rust.
        let word = |ms: u64, from: usize| Word { at: Duration::from_millis(ms), from };
        let line = Line {
            words: vec![word(1_000, 0), word(1_400, 2), word(2_000, 8)],
            until: Some(Duration::from_millis(2_600)),
            ..Line::new(Duration::from_secs(1), "\u{1D11E} lampu kota")
        };
        let found = Found { lyrics: Lyrics::Synced(vec![line]), source: Source::Lrclib };
        let value = lyrics(&found)["lines"][0].clone();
        assert_eq!(value["words"], json!([1_000, 0, 1_400, 3, 2_000, 9]));
        assert_eq!(value["until"], 2_600);
    }

    #[test]
    fn translations_name_their_language() {
        let found = Translation { from: "ja".to_owned(), lines: vec![None, Some("satu".to_owned())] };
        assert_eq!(translation(&found), json!({ "from": "Jepang", "lines": [null, "satu"] }));
        let odd = Translation { from: "tlh".to_owned(), lines: Vec::new() };
        assert!(translation(&odd)["from"].is_null());
    }

    #[test]
    fn moods_round_trip() {
        let mood = Mood { title: "Santai".to_owned(), params: "abc%3D".to_owned(), color: [18, 52, 86] };
        let value = explore(&Explore { moods: vec![mood.clone()], shelves: Vec::new() });
        assert_eq!(value["moods"][0]["color"], 0xFF12_3456_u32);
        assert_eq!(mood_from(&value["moods"][0]), Some(mood));
        assert_eq!(mood_from(&json!({ "title": "Santai", "params": "", "color": 0 })), None);
    }

    #[test]
    fn colours_are_single_numbers() {
        assert_eq!(rgb_from(&json!(color([1, 2, 3]))), Some([1, 2, 3]));
        assert_eq!(rgb_from(&json!(-1)), None);
        let pixels = pixels_from(&json!({ "pixels": [0xFF01_0203_u32, 0x0004_0506_u32] }));
        assert_eq!(pixels, Some(vec![[1, 2, 3, 0xFF], [4, 5, 6, 0]]));
        assert_eq!(pixels_from(&json!({ "pixels": [1, "x"] })), None);
    }

    #[test]
    fn news_keeps_its_marks() {
        use bftx_musik_core::news::{Platform, since};
        let told = news(&since(None, "0.8.0", Platform::Android));
        assert_eq!(told[0]["version"], "0.8.0");
        assert_eq!(told[0]["changes"][0]["mark"], "offline");
        assert_eq!(told[0]["changes"][0]["title"], "Simpan offline");
        assert_eq!(told[0]["changes"][1]["mark"], "queue");
    }

    #[test]
    fn song_keys_are_sixty_four_digits() {
        let key = |text: &str| key_from(&json!({ "key": text }));
        let bytes = key(&"00ff10".repeat(11)[..64]).unwrap();
        assert_eq!((bytes[0], bytes[1], bytes[2], bytes[31]), (0, 0xFF, 0x10, 0xFF));
        assert_eq!(
            (key(""), key(&"0".repeat(63)), key(&"0".repeat(66)), key(&"é".repeat(32))),
            (None, None, None, None)
        );
    }

    #[test]
    fn cookie_pairs() {
        assert_eq!(pairs(&json!([["SAPISID", "a/b"]])), Some(vec![("SAPISID".to_owned(), "a/b".to_owned())]));
        assert_eq!(pairs(&json!([["SAPISID"]])), None);
        assert_eq!(pairs(&json!("SAPISID=a")), None);
    }
}
