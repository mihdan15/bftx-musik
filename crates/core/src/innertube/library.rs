//! Membaca isi pustaka akun dari jawaban YouTube Music: playlist, album,
//! penyanyi yang diikuti, riwayat putar, dan nama akun.
//!
//! Bentuk halaman pustaka sering berganti (kisi, rak, daftar), jadi isinya
//! dicari di seluruh jawaban, tidak di satu jalur tetap. Urutannya tetap
//! seperti di jawaban.

use std::collections::HashSet;

use serde_json::Value;

use crate::model::{Account, Link, Song};

use super::browse::tile_link;
use super::search::{largest_thumbnail, parse_link, parse_song, run_text};

/// Lagu riwayat yang diambil paling banyak.
const MAX_HISTORY: usize = 200;
/// Batas kedalaman penelusuran, untuk jawaban yang aneh.
const MAX_DEPTH: usize = 96;

/// Album, playlist, dan penyanyi dari sebuah halaman pustaka, tanpa kembar.
/// Kartu yang tidak membuka halaman, seperti tombol "Playlist baru", dilewati.
pub fn parse_library_links(answer: &Value) -> Vec<Link> {
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    visit(answer, 0, &mut |key, node| {
        let link = match key {
            "musicTwoRowItemRenderer" => tile_link(node),
            "musicResponsiveListItemRenderer" => parse_link(node),
            _ => return false,
        };
        if let Some(link) = link
            && seen.insert(link.target.clone())
        {
            links.push(link);
        }
        true
    });
    links
}

/// Lagu-lagu dari halaman riwayat, tanpa kembar, paling banyak 200.
pub fn parse_library_songs(answer: &Value) -> Vec<Song> {
    let mut songs = Vec::new();
    let mut seen = HashSet::new();
    visit(answer, 0, &mut |key, node| {
        if key != "musicResponsiveListItemRenderer" {
            return false;
        }
        if songs.len() < MAX_HISTORY
            && let Some(song) = parse_song(node)
            && seen.insert(song.video_id.clone())
        {
            songs.push(song);
        }
        true
    });
    songs
}

/// Token untuk meminta halaman berikutnya dari daftar pustaka, kalau ada.
/// Dikenali dua bentuknya: `nextContinuationData` dan butir lanjutan di
/// ujung daftar.
pub fn library_continuation(answer: &Value) -> Option<String> {
    let mut token = None;
    visit(answer, 0, &mut |key, node| {
        if token.is_some() {
            return true;
        }
        let found = match key {
            "nextContinuationData" => node.get("continuation"),
            "continuationCommand" => node.get("token"),
            _ => return false,
        };
        token = found.and_then(Value::as_str).filter(|token| !token.is_empty()).map(str::to_owned);
        true
    });
    token
}

/// Nama, nama kanal, dan foto akun dari jawaban `account/account_menu`.
/// `None` kalau jawabannya tidak memuat akun, artinya YouTube tidak mengenali
/// sesinya.
pub fn parse_account(answer: &Value) -> Option<Account> {
    let mut header = None;
    visit(answer, 0, &mut |key, node| {
        if header.is_some() {
            return true;
        }
        if key == "activeAccountHeaderRenderer" {
            header = Some(node);
            return true;
        }
        false
    });
    let header = header?;
    let name = text(header.get("accountName")?);
    if name.is_empty() {
        return None;
    }
    let handle = header.get("channelHandle").map(text).filter(|handle| !handle.is_empty());
    let photo = largest_thumbnail(header.pointer("/accountPhoto/thumbnails"));
    Some(Account { name, handle, photo })
}

/// Teks dari `{"runs": [...]}` atau `{"simpleText": "..."}`.
fn text(node: &Value) -> String {
    if let Some(simple) = node.get("simpleText").and_then(Value::as_str) {
        return simple.trim().to_owned();
    }
    let runs = node.get("runs").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    runs.iter().map(run_text).collect::<String>().trim().to_owned()
}

/// Menelusuri `node` dari atas ke bawah. `found` dipanggil untuk tiap isian
/// objek, dengan nama dan isinya. Isian yang ditangani (`found` menjawab
/// benar) tidak ditelusuri lebih dalam.
pub(super) fn visit<'a>(node: &'a Value, depth: usize, found: &mut impl FnMut(&str, &'a Value) -> bool) {
    if depth > MAX_DEPTH {
        return;
    }
    match node {
        Value::Object(map) => {
            for (key, value) in map {
                if !found(key, value) {
                    visit(value, depth + 1, found);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                visit(item, depth + 1, found);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Target;

    fn tile(id: &str, title: &str, page_type: &str) -> Value {
        json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [{ "text": title }] },
            "subtitle": { "runs": [{ "text": "Playlist" }, { "text": " \u{2022} " }, { "text": "12 lagu" }] },
            "thumbnailRenderer": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://lh3.googleusercontent.com/kecil=w120-h120", "width": 120 },
                { "url": "https://lh3.googleusercontent.com/besar=w544-h544", "width": 544 }
            ] } } },
            "navigationEndpoint": { "browseEndpoint": {
                "browseId": id,
                "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": page_type } }
            } }
        } })
    }

    fn row(video_id: &str, title: &str) -> Value {
        json!({ "musicResponsiveListItemRenderer": {
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": title, "navigationEndpoint": { "watchEndpoint": { "videoId": video_id } } }
                ] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "Penyanyi Rekaan", "navigationEndpoint": { "browseEndpoint": { "browseId": "UCrekaan" } } }
                ] } } }
            ],
            "fixedColumns": [{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "3:21" }] } } }],
            "playlistItemData": { "videoId": video_id }
        } })
    }

    #[test]
    fn links_from_a_library_grid() {
        let new_playlist = json!({ "musicTwoRowItemRenderer": {
            "title": { "runs": [{ "text": "Playlist baru" }] },
            "navigationEndpoint": { "createPlaylistEndpoint": {} }
        } });
        let answer = json!({ "contents": { "singleColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": {
            "content": { "sectionListRenderer": { "contents": [{ "gridRenderer": { "items": [
                new_playlist,
                tile("VLLM", "Lagu yang disukai", "MUSIC_PAGE_TYPE_PLAYLIST"),
                tile("VLPLrekaan1", "Teman Perjalanan", "MUSIC_PAGE_TYPE_PLAYLIST"),
                tile("VLPLrekaan1", "Teman Perjalanan", "MUSIC_PAGE_TYPE_PLAYLIST"),
                tile("MPREb_rekaan", "Album Rekaan", "MUSIC_PAGE_TYPE_ALBUM")
            ] } }] } }
        } }] } } });
        let links = parse_library_links(&answer);
        let targets: Vec<&Target> = links.iter().map(|link| &link.target).collect();
        assert_eq!(
            targets,
            [
                &Target::Playlist("VLLM".to_owned()),
                &Target::Playlist("VLPLrekaan1".to_owned()),
                &Target::Album("MPREb_rekaan".to_owned())
            ],
            "tombol playlist baru dan kembaran dilewati"
        );
        assert_eq!(links[1].title, "Teman Perjalanan");
        assert_eq!(links[1].subtitle, "Playlist \u{2022} 12 lagu");
        assert_eq!(links[1].thumbnail.as_deref(), Some("https://lh3.googleusercontent.com/besar=w544-h544"));
    }

    #[test]
    fn continuation_tokens_in_both_shapes() {
        let grid = json!({ "contents": { "gridRenderer": { "items": [],
            "continuations": [{ "nextContinuationData": { "continuation": "token-rekaan-1" } }] } } });
        assert_eq!(library_continuation(&grid).as_deref(), Some("token-rekaan-1"));
        let shelf = json!({ "continuationContents": { "musicShelfContinuation": { "contents": [
            row("aaaaaaaaaa1", "Lagu Satu"),
            { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "token-rekaan-2" } } } }
        ] } } });
        assert_eq!(library_continuation(&shelf).as_deref(), Some("token-rekaan-2"));
        assert_eq!(library_continuation(&json!({ "contents": {} })), None);
    }

    #[test]
    fn artists_from_a_list() {
        let artist = json!({ "musicResponsiveListItemRenderer": {
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "Penyanyi Rekaan" }] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": "1,2 jt subscriber" }] } } }
            ],
            "navigationEndpoint": { "browseEndpoint": {
                "browseId": "UCrekaan",
                "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": {
                    "pageType": "MUSIC_PAGE_TYPE_ARTIST"
                } }
            } }
        } });
        let answer = json!({ "contents": { "sectionListRenderer": { "contents": [
            { "musicShelfRenderer": { "contents": [artist] } }
        ] } } });
        let links = parse_library_links(&answer);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, Target::Artist("UCrekaan".to_owned()));
        assert_eq!(links[0].subtitle, "1,2 jt subscriber");
    }

    #[test]
    fn history_songs_without_duplicates() {
        let answer = json!({ "contents": { "sectionListRenderer": { "contents": [
            { "musicShelfRenderer": { "title": { "runs": [{ "text": "Hari ini" }] }, "contents": [
                row("aaaaaaaaaa1", "Lagu Satu"), row("aaaaaaaaaa2", "Lagu Dua")
            ] } },
            { "musicShelfRenderer": { "title": { "runs": [{ "text": "Kemarin" }] }, "contents": [
                row("aaaaaaaaaa1", "Lagu Satu"), row("aaaaaaaaaa3", "Lagu Tiga")
            ] } }
        ] } } });
        let songs = parse_library_songs(&answer);
        let ids: Vec<&str> = songs.iter().map(|song| song.video_id.as_str()).collect();
        assert_eq!(ids, ["aaaaaaaaaa1", "aaaaaaaaaa2", "aaaaaaaaaa3"]);
        assert_eq!(songs[1].duration_secs, Some(201));
        assert_eq!(songs[1].artists[0].name, "Penyanyi Rekaan");
    }

    #[test]
    fn account_from_the_menu() {
        let answer = json!({ "actions": [{ "openPopupAction": { "popup": { "multiPageMenuRenderer": {
            "header": { "activeAccountHeaderRenderer": {
                "accountName": { "runs": [{ "text": "Nama Rekaan" }] },
                "channelHandle": { "runs": [{ "text": "@namarekaan" }] },
                "accountPhoto": { "thumbnails": [
                    { "url": "https://yt3.ggpht.com/foto=s48", "width": 48 },
                    { "url": "https://yt3.ggpht.com/foto=s88", "width": 88 }
                ] }
            } }
        } } } }] });
        let account = parse_account(&answer).unwrap();
        assert_eq!(account.name, "Nama Rekaan");
        assert_eq!(account.handle.as_deref(), Some("@namarekaan"));
        assert_eq!(account.photo.as_deref(), Some("https://yt3.ggpht.com/foto=s88"));

        // Tanpa sesi yang dikenali, menu akun hanya berisi tombol masuk.
        let signed_out = json!({ "actions": [{ "openPopupAction": { "popup": { "multiPageMenuRenderer": {
            "sections": [{ "multiPageMenuSectionRenderer": { "items": [] } }]
        } } } }] });
        assert_eq!(parse_account(&signed_out), None);
    }
}
