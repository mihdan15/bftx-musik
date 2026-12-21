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
//! - Lirik: `{"kind": "synced" | "plain" | "instrumental", "lines": [{"ms", "text"}],
//!   "source": "lrclib" | "youtube", "credit"}`

use bftx_musik_core::lyrics::{Found, Lyrics, Source};
use bftx_musik_core::model::{
    Account, AccountLibrary, Card, Link, Named, Page, Resolved, Shelf, Song, Target, is_video_id,
};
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

pub fn page(page: &Page) -> Value {
    let (kind, id) = target(&page.target);
    json!({
        "kind": kind,
        "id": id,
        "title": page.title,
        "subtitle": page.subtitle,
        "thumb": page.thumbnail,
        "songs": songs(&page.songs),
        "shelves": page.shelves.iter().map(shelf).collect::<Vec<_>>(),
    })
}

pub fn lyrics(found: &Found) -> Value {
    let (kind, lines) = match &found.lyrics {
        Lyrics::Synced(lines) => (
            "synced",
            lines.iter().map(|line| json!({ "ms": line.at.as_millis() as u64, "text": line.text })).collect(),
        ),
        Lyrics::Plain(lines) => {
            ("plain", lines.iter().map(|text| json!({ "ms": Value::Null, "text": text })).collect())
        }
        Lyrics::Instrumental => ("instrumental", Vec::new()),
    };
    let (source, credit) = match &found.source {
        Source::Lrclib => ("lrclib", None),
        Source::YouTube { credit } => ("youtube", credit.as_deref()),
    };
    json!({ "kind": kind, "lines": lines, "source": source, "credit": credit })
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bftx_musik_core::lyrics::Line;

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
            lyrics: Lyrics::Synced(vec![Line { at: Duration::from_millis(10_500), text: "Baris rekaan".to_owned() }]),
            source: Source::YouTube { credit: Some("Sumber: Contoh".to_owned()) },
        };
        let value = lyrics(&found);
        assert_eq!(value["kind"], "synced");
        assert_eq!(value["lines"][0]["ms"], 10_500);
        assert_eq!(value["source"], "youtube");
        assert_eq!(value["credit"], "Sumber: Contoh");
        let plain = lyrics(&Found { lyrics: Lyrics::Plain(vec!["a".to_owned()]), source: Source::Lrclib });
        assert!(plain["lines"][0]["ms"].is_null());
        assert!(plain["credit"].is_null());
    }

    #[test]
    fn cookie_pairs() {
        assert_eq!(pairs(&json!([["SAPISID", "a/b"]])), Some(vec![("SAPISID".to_owned(), "a/b".to_owned())]));
        assert_eq!(pairs(&json!([["SAPISID"]])), None);
        assert_eq!(pairs(&json!("SAPISID=a")), None);
    }
}
