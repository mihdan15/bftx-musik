//! Membaca jawaban `next` YouTube Music: daftar putar yang disusun YouTube
//! setelah sebuah lagu, yaitu radio lagu itu.

use serde_json::Value;

use super::search::{
    artists_from, has_explicit_badge, is_album, largest_thumbnail, named, parse_duration, run_text, runs_text,
};
use crate::model::{Song, is_video_id};

/// Letak daftar lagu di jawaban `next`.
const PANEL: &str = "/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs/0/tabRenderer/content/musicQueueRenderer/content/playlistPanelRenderer/contents";

/// Lagu-lagu radio dari jawaban `next`, dalam urutan YouTube. Butir yang
/// bukan lagu atau tanpa ID video dilewati.
pub fn parse_radio(answer: &Value) -> Vec<Song> {
    let Some(items) = answer.pointer(PANEL).and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            // Lagu yang punya video musik kadang dibungkus bersama versi
            // videonya. Yang dipakai versi utamanya.
            item.get("playlistPanelVideoRenderer").or_else(|| {
                item.pointer("/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer")
            })
        })
        .filter_map(panel_song)
        .collect()
}

/// Satu baris daftar putar. Baris keduanya berbentuk "Penyanyi • Album •
/// Tahun" untuk lagu, atau "Penyanyi • 1 jt x ditonton" untuk video.
fn panel_song(video: &Value) -> Option<Song> {
    let video_id = video.get("videoId")?.as_str()?;
    if !is_video_id(video_id) {
        return None;
    }
    let title = runs_text(runs(video, "/title/runs")).trim().to_owned();
    if title.is_empty() {
        return None;
    }
    let byline = runs(video, "/longBylineText/runs");
    let first_part = byline.split(|run| run_text(run).trim() == "\u{2022}").next().unwrap_or(&[]);
    let length = runs_text(runs(video, "/lengthText/runs"));
    Some(Song {
        video_id: video_id.to_owned(),
        title,
        artists: artists_from(first_part),
        album: byline.iter().find(|run| is_album(run)).map(named),
        duration_secs: parse_duration(length.trim()),
        thumbnail: largest_thumbnail(video.pointer("/thumbnail/thumbnails")),
        explicit: has_explicit_badge(video.get("badges")),
    })
}

fn runs<'a>(node: &'a Value, pointer: &str) -> &'a [Value] {
    node.pointer(pointer).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const ANSWER: &str = include_str!("../../tests/data/next_radio.json");

    #[test]
    fn reads_real_answer() {
        let answer: Value = serde_json::from_str(ANSWER).unwrap();
        let songs = parse_radio(&answer);
        assert_eq!(songs.len(), 10);

        // Lagu asal radionya ada di urutan pertama.
        let first = &songs[0];
        assert_eq!(first.video_id, "_BJpBN9ZReQ");
        assert_eq!(first.title, "Evaluasi");
        assert_eq!(first.artist_line(), "Hindia");
        assert!(first.artists[0].browse_id.as_deref().is_some_and(|id| id.starts_with("UC")));
        assert_eq!(first.album.as_ref().map(|album| album.name.as_str()), Some("Evaluasi"));
        assert_eq!(first.duration_secs, Some(197));
        assert!(first.thumbnail.as_deref().is_some_and(|url| url.starts_with("https://")));

        assert_eq!(songs[1].title, "Cincin");
        assert_eq!(songs[1].album.as_ref().map(|album| album.name.as_str()), Some("Lagipula Hidup Akan Berakhir"));
        assert!(songs.iter().all(|song| song.duration_secs.is_some() && !song.artists.is_empty()));
    }

    #[test]
    fn reads_wrapped_videos_and_skips_broken_rows() {
        let row = |id: &str, title: &str| {
            json!({
                "videoId": id,
                "title": { "runs": [{ "text": title }] },
                "longBylineText": { "runs": [
                    { "text": "Penyanyi", "navigationEndpoint": { "browseEndpoint": { "browseId": "UCcontoh" } } },
                    { "text": " • " },
                    { "text": "1 jt x ditonton" },
                ] },
                "lengthText": { "runs": [{ "text": "3:05" }] },
            })
        };
        let answer = json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": { "tabbedRenderer": {
            "watchNextTabbedResultsRenderer": { "tabs": [{ "tabRenderer": { "content": { "musicQueueRenderer": {
                "content": { "playlistPanelRenderer": { "contents": [
                    { "playlistPanelVideoWrapperRenderer": { "primaryRenderer": {
                        "playlistPanelVideoRenderer": row("aaaaaaaaaa1", "Bungkus") } } },
                    { "playlistPanelVideoRenderer": row("pendek", "ID salah") },
                    { "playlistPanelVideoRenderer": row("aaaaaaaaaa2", "  ") },
                    { "automixPreviewVideoRenderer": {} },
                    { "playlistPanelVideoRenderer": row("aaaaaaaaaa3", "Video") },
                ] } }
            } } } }] }
        } } } });
        let songs = parse_radio(&answer);
        let titles: Vec<&str> = songs.iter().map(|song| song.title.as_str()).collect();
        assert_eq!(titles, ["Bungkus", "Video"]);
        assert_eq!(songs[1].artist_line(), "Penyanyi");
        assert_eq!(songs[1].album, None);
        assert_eq!(songs[1].duration_secs, Some(185));
        assert!(parse_radio(&json!({})).is_empty());
    }
}
