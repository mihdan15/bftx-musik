//! Membaca jawaban pencarian YouTube Music.

use serde_json::Value;

use crate::model::{Named, Song};

const SECTIONS: &str =
    "/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents";
const PAGE_TYPE: &str = "/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType";

/// Mengambil daftar lagu dari jawaban `search` dengan saringan lagu.
///
/// Butir yang bentuknya tidak dikenal dilewati. Satu butir aneh tidak membuat
/// seluruh pencarian gagal.
pub fn parse_search_songs(answer: &Value) -> Vec<Song> {
    let mut songs = Vec::new();
    let Some(sections) = answer.pointer(SECTIONS).and_then(Value::as_array) else {
        return songs;
    };
    for section in sections {
        let items = section.pointer("/musicShelfRenderer/contents").and_then(Value::as_array);
        let Some(items) = items else { continue };
        for item in items {
            if let Some(song) = item.get("musicResponsiveListItemRenderer").and_then(parse_song) {
                songs.push(song);
            }
        }
    }
    songs
}

fn parse_song(item: &Value) -> Option<Song> {
    let title_runs = column_runs(item, 0);
    let video_id = item
        .pointer("/playlistItemData/videoId")
        .and_then(Value::as_str)
        .or_else(|| {
            title_runs
                .first()
                .and_then(|run| run.pointer("/navigationEndpoint/watchEndpoint/videoId"))
                .and_then(Value::as_str)
        })?
        .to_owned();
    let title = runs_text(title_runs);
    if title.is_empty() {
        return None;
    }

    // Kolom kedua berisi "Penyanyi • Album • 3.17". Bagian dipisah oleh titik
    // tengah, dan tiap bagian bisa terdiri dari beberapa potongan teks.
    let mut artists = Vec::new();
    let mut album = None;
    let mut duration_secs = None;
    let parts = column_runs(item, 1).split(|run| run_text(run).trim() == "•");
    for (index, part) in parts.enumerate() {
        if index == 0 {
            for run in part {
                let name = run_text(run).trim();
                let browse_id = browse_id(run);
                // Potongan tanpa tautan di antara dua penyanyi adalah pemisah.
                let is_separator = browse_id.is_none() && matches!(name, "" | "&" | "," | "dan" | "and");
                if !is_separator {
                    artists.push(Named { name: name.to_owned(), browse_id });
                }
            }
            continue;
        }
        // Album diperiksa lebih dulu daripada durasi, karena ada album yang
        // namanya berbentuk durasi, misalnya "4:44".
        let album_run = part
            .iter()
            .find(|run| run.pointer(PAGE_TYPE).and_then(Value::as_str) == Some("MUSIC_PAGE_TYPE_ALBUM"));
        if let Some(run) = album_run {
            if album.is_none() {
                album = Some(Named { name: run_text(run).trim().to_owned(), browse_id: browse_id(run) });
            }
        } else if let Some(seconds) = parse_duration(runs_text(part).trim()) {
            duration_secs = Some(seconds);
        }
    }

    let thumbnail = item
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|list| list.last())
        .and_then(|entry| entry.get("url"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let explicit = item.get("badges").and_then(Value::as_array).is_some_and(|badges| {
        badges.iter().any(|badge| {
            badge.pointer("/musicInlineBadgeRenderer/icon/iconType").and_then(Value::as_str)
                == Some("MUSIC_EXPLICIT_BADGE")
        })
    });

    Some(Song { video_id, title, artists, album, duration_secs, thumbnail, explicit })
}

/// Potongan teks pada kolom ke-`column` sebuah butir hasil.
fn column_runs(item: &Value, column: usize) -> &[Value] {
    let path = format!("/flexColumns/{column}/musicResponsiveListItemFlexColumnRenderer/text/runs");
    item.pointer(&path).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn run_text(run: &Value) -> &str {
    run.get("text").and_then(Value::as_str).unwrap_or("")
}

fn runs_text(runs: &[Value]) -> String {
    runs.iter().map(run_text).collect()
}

fn browse_id(run: &Value) -> Option<String> {
    run.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str).map(str::to_owned)
}

/// Membaca durasi seperti `3.17`, `3:17`, atau `1:02:03` menjadi detik.
/// YouTube memakai titik untuk bahasa Indonesia dan titik dua untuk bahasa
/// Inggris.
pub(crate) fn parse_duration(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.split(['.', ':']).collect();
    if parts.len() != 2 && parts.len() != 3 {
        return None;
    }
    let mut total: u32 = 0;
    for (index, part) in parts.iter().enumerate() {
        let is_first = index == 0;
        let length_ok = if is_first { (1..=3).contains(&part.len()) } else { part.len() == 2 };
        if !length_ok || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let number: u32 = part.parse().ok()?;
        if !is_first && number >= 60 {
            return None;
        }
        total = total * 60 + number;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ANSWER: &str = include_str!("../../tests/data/search_songs.json");

    #[test]
    fn reads_real_answer() {
        let answer: Value = serde_json::from_str(ANSWER).unwrap();
        let songs = parse_search_songs(&answer);
        assert_eq!(songs.len(), 3);

        let first = &songs[0];
        assert_eq!(first.video_id, "_BJpBN9ZReQ");
        assert_eq!(first.title, "Evaluasi");
        assert_eq!(first.artist_line(), "Hindia");
        assert_eq!(first.artists[0].browse_id.as_deref(), Some("UCzhVLh7xVyH3MpqO_KY6SYg"));
        let album = first.album.as_ref().unwrap();
        assert_eq!(album.name, "Evaluasi");
        assert_eq!(album.browse_id.as_deref(), Some("MPREb_HqjvbBKX781"));
        assert_eq!(first.duration_secs, Some(3 * 60 + 17));
        assert!(first.thumbnail.as_deref().unwrap().starts_with("https://"));
        assert!(!first.explicit);

        assert_eq!(songs[1].video_id, "9t00D7BGTps");
        assert_eq!(songs[1].album.as_ref().unwrap().name, "Menari Dengan Bayangan");
        assert_eq!(songs[2].duration_secs, Some(3 * 60 + 57));
    }

    fn item(details: Value) -> Value {
        json!({
            "playlistItemData": { "videoId": "abcdefghijk" },
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Judul" }] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": details } } },
            ],
        })
    }

    fn linked(text: &str, page: &str, id: &str) -> Value {
        json!({
            "text": text,
            "navigationEndpoint": { "browseEndpoint": {
                "browseId": id,
                "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": page } },
            } },
        })
    }

    #[test]
    fn several_artists_and_album_named_like_a_duration() {
        let song = parse_song(&item(json!([
            linked("Satu", "MUSIC_PAGE_TYPE_ARTIST", "UC1"),
            { "text": " & " },
            linked("Dua", "MUSIC_PAGE_TYPE_ARTIST", "UC2"),
            { "text": ", " },
            { "text": "Tiga" },
            { "text": " • " },
            linked("4:44", "MUSIC_PAGE_TYPE_ALBUM", "MPREb_x"),
            { "text": " • " },
            { "text": "1:02:03" },
        ])))
        .unwrap();
        assert_eq!(song.artist_line(), "Satu, Dua, Tiga");
        assert_eq!(song.artists[2].browse_id, None);
        assert_eq!(song.album.unwrap().name, "4:44");
        assert_eq!(song.duration_secs, Some(3723));
    }

    #[test]
    fn item_without_video_id_is_skipped() {
        let mut broken = item(json!([{ "text": "Seseorang" }]));
        broken.as_object_mut().unwrap().remove("playlistItemData");
        assert_eq!(parse_song(&broken), None);
    }

    #[test]
    fn unknown_answer_gives_no_songs() {
        assert!(parse_search_songs(&json!({ "contents": {} })).is_empty());
        assert!(parse_search_songs(&json!(null)).is_empty());
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("3.17"), Some(197));
        assert_eq!(parse_duration("3:17"), Some(197));
        assert_eq!(parse_duration("0.05"), Some(5));
        assert_eq!(parse_duration("1:02:03"), Some(3723));
        assert_eq!(parse_duration("12.00"), Some(720));
        assert_eq!(parse_duration("3.7"), None);
        assert_eq!(parse_duration("3.75"), None);
        assert_eq!(parse_duration("2019"), None);
        assert_eq!(parse_duration("104 jt pemutaran"), None);
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("1.2.3.4"), None);
    }
}
