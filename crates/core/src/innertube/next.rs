//! Membaca jawaban `next` YouTube Music: daftar putar yang disusun YouTube
//! setelah sebuah lagu, yaitu radio lagu itu, dan letak halaman lirik dan
//! halaman terkaitnya. Juga membaca halaman lirik itu.

use serde_json::Value;

use super::search::{
    artists_from, has_explicit_badge, is_album, largest_thumbnail, named, parse_duration, run_text, runs_text,
};
use crate::model::{Song, is_video_id};

/// Letak daftar lagu di jawaban `next`.
const PANEL: &str = "/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs/0/tabRenderer/content/musicQueueRenderer/content/playlistPanelRenderer/contents";
/// Letak tab-tab di jawaban `next`: Berikutnya, Lirik, dan Terkait.
const TABS: &str =
    "/contents/singleColumnMusicWatchNextResultsRenderer/tabbedRenderer/watchNextTabbedResultsRenderer/tabs";

/// ID halaman lirik dari jawaban `next`, kalau lagu itu punya lirik di
/// YouTube Music. Lagu tanpa lirik punya tab Lirik yang tidak bisa dipilih dan
/// tidak membawa ID.
pub fn parse_lyrics_id(answer: &Value) -> Option<String> {
    tab_page(answer, "MUSIC_PAGE_TYPE_TRACK_LYRICS", "MPLY")
}

/// ID halaman Terkait dari jawaban `next`, kalau lagu itu punya.
pub fn parse_related_id(answer: &Value) -> Option<String> {
    tab_page(answer, "MUSIC_PAGE_TYPE_TRACK_RELATED", "MPTR")
}

/// ID halaman yang dibuka tab berjenis `kind`, atau yang ID-nya berawalan
/// `prefix`.
fn tab_page(answer: &Value, kind: &str, prefix: &str) -> Option<String> {
    let tabs = answer.pointer(TABS)?.as_array()?;
    tabs.iter().find_map(|tab| {
        let endpoint = tab.pointer("/tabRenderer/endpoint/browseEndpoint")?;
        let id = endpoint.get("browseId")?.as_str()?;
        let page = endpoint
            .pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")
            .and_then(Value::as_str);
        (page == Some(kind) || id.starts_with(prefix)).then(|| id.to_owned())
    })
}

/// Teks lirik dan keterangan sumbernya, misalnya "Sumber: Musixmatch", dari
/// halaman lirik YouTube Music.
pub fn parse_lyrics_page(answer: &Value) -> Option<(String, Option<String>)> {
    let shelves = answer.pointer("/contents/sectionListRenderer/contents")?.as_array()?;
    shelves.iter().find_map(|item| {
        let shelf = item.get("musicDescriptionShelfRenderer")?;
        let text = runs_text(runs(shelf, "/description/runs"));
        if text.trim().is_empty() {
            return None;
        }
        let credit = runs_text(runs(shelf, "/footer/runs")).trim().to_owned();
        Some((text, Some(credit).filter(|credit| !credit.is_empty())))
    })
}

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

    #[test]
    fn finds_the_pages_behind_the_tabs() {
        let tab = |id: Option<&str>, page: &str| match id {
            Some(id) => json!({ "tabRenderer": { "endpoint": { "browseEndpoint": {
                "browseId": id,
                "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": page } },
            } } } }),
            None => json!({ "tabRenderer": { "unselectable": true } }),
        };
        let answer = |tabs: Vec<Value>| {
            json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": { "tabbedRenderer": {
                "watchNextTabbedResultsRenderer": { "tabs": tabs }
            } } } })
        };
        let with_lyrics = answer(vec![
            tab(None, ""),
            tab(Some("MPLYt_contoh"), "MUSIC_PAGE_TYPE_TRACK_LYRICS"),
            tab(Some("MPTRt_contoh"), "MUSIC_PAGE_TYPE_TRACK_RELATED"),
        ]);
        assert_eq!(parse_lyrics_id(&with_lyrics).as_deref(), Some("MPLYt_contoh"));
        assert_eq!(parse_related_id(&with_lyrics).as_deref(), Some("MPTRt_contoh"));
        let without =
            answer(vec![tab(None, ""), tab(None, ""), tab(Some("MPTRt_contoh"), "MUSIC_PAGE_TYPE_TRACK_RELATED")]);
        assert_eq!(parse_lyrics_id(&without), None);
        assert_eq!(parse_related_id(&without).as_deref(), Some("MPTRt_contoh"));
        assert_eq!(parse_lyrics_id(&json!({})), None);
        assert_eq!(parse_related_id(&answer(vec![tab(None, "")])), None);
    }

    #[test]
    fn reads_the_lyrics_page() {
        // Lirik karangan untuk uji, bukan lirik lagu sungguhan.
        let page = json!({ "contents": { "sectionListRenderer": { "contents": [{ "musicDescriptionShelfRenderer": {
            "description": { "runs": [{ "text": "Baris satu\nBaris dua\n\nBaris tiga" }] },
            "footer": { "runs": [{ "text": "Sumber: Contoh" }] },
        } }] } } });
        let (text, credit) = parse_lyrics_page(&page).expect("ada lirik");
        assert_eq!(text.lines().count(), 4);
        assert_eq!(credit.as_deref(), Some("Sumber: Contoh"));

        let empty = json!({ "contents": { "sectionListRenderer": { "contents": [{ "musicDescriptionShelfRenderer": {
            "description": { "runs": [{ "text": "  " }] },
        } }] } } });
        assert_eq!(parse_lyrics_page(&empty), None);
        assert_eq!(parse_lyrics_page(&json!({ "contents": {} })), None);
    }
}
