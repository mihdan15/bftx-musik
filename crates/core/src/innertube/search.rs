//! Membaca jawaban pencarian YouTube Music, dan butir berbentuk baris yang
//! juga dipakai rak dan halaman.

use std::collections::HashSet;

use serde_json::Value;

use crate::model::{Link, Named, SearchKind, Song, Target};

const SECTIONS: &str = "/contents/tabbedSearchResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents";
const PAGE_TYPE: &str = "/navigationEndpoint/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType";
const THUMBNAILS: &str = "/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails";
const GREYED_OUT: &str = "MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT";

/// Mengambil daftar lagu dari jawaban `search` dengan saringan lagu.
///
/// Butir yang bentuknya tidak dikenal dilewati. Satu butir aneh tidak membuat
/// seluruh pencarian gagal.
pub fn parse_search_songs(answer: &Value) -> Vec<Song> {
    search_rows(answer).filter_map(parse_song).collect()
}

/// Mengambil album, penyanyi, atau playlist dari jawaban `search` dengan
/// saringan jenis itu. Butir dari jenis lain dan butir yang bentuknya tidak
/// dikenal dilewati.
pub fn parse_search_links(answer: &Value, kind: SearchKind) -> Vec<Link> {
    search_rows(answer)
        .filter_map(parse_link)
        .filter(|link| {
            matches!(
                (kind, &link.target),
                (SearchKind::Albums, Target::Album(_))
                    | (SearchKind::Artists, Target::Artist(_))
                    | (SearchKind::Playlists, Target::Playlist(_))
            )
        })
        .collect()
}

/// Menyelang-nyeling dua daftar hasil, mulai dari `first`, supaya hasil
/// teratas keduanya sama-sama ada di depan. Halaman yang sama tidak diambil
/// dua kali.
pub(super) fn interleave(first: Vec<Link>, second: Vec<Link>) -> Vec<Link> {
    let mut seen = HashSet::new();
    let mut merged = Vec::with_capacity(first.len() + second.len());
    let (mut first, mut second) = (first.into_iter(), second.into_iter());
    loop {
        let pair = [first.next(), second.next()];
        if pair.iter().all(Option::is_none) {
            return merged;
        }
        for link in pair.into_iter().flatten() {
            if seen.insert(link.target.clone()) {
                merged.push(link);
            }
        }
    }
}

/// Saran yang ditampilkan paling banyak.
const MAX_SUGGESTIONS: usize = 8;

/// Saran kata kunci dari jawaban `music/get_search_suggestions`, urut seperti
/// di YouTube Music dan tanpa kembar. Hasil langsung (penyanyi, lagu) yang ikut
/// dikirim di jawaban itu dilewati.
pub fn parse_suggestions(answer: &Value) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    super::library::visit(answer, 0, &mut |key, node| {
        if key != "searchSuggestionRenderer" && key != "historySuggestionRenderer" {
            return false;
        }
        let query = node
            .pointer("/navigationEndpoint/searchEndpoint/query")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                runs_text(node.pointer("/suggestion/runs").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]))
            });
        let query = query.trim().to_owned();
        if !query.is_empty()
            && found.len() < MAX_SUGGESTIONS
            && !found.iter().any(|kept| kept.eq_ignore_ascii_case(&query))
        {
            found.push(query);
        }
        true
    });
    found
}

/// Baris hasil dari semua rak di jawaban `search`.
fn search_rows(answer: &Value) -> impl Iterator<Item = &Value> {
    answer
        .pointer(SECTIONS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|section| section.pointer("/musicShelfRenderer/contents").and_then(Value::as_array))
        .flatten()
        .filter_map(|item| item.get("musicResponsiveListItemRenderer"))
}

/// Membaca satu baris lagu. Barisnya berbentuk sama di hasil pencarian, rak,
/// halaman album, playlist, dan lagu teratas penyanyi. Yang berbeda hanya
/// letak album dan durasinya.
pub(super) fn parse_song(item: &Value) -> Option<Song> {
    // Baris yang dibuat abu-abu oleh YouTube adalah lagu yang tidak bisa
    // diputar, misalnya video yang sudah ditarik pengunggahnya.
    if item.get("musicItemRendererDisplayPolicy").and_then(Value::as_str) == Some(GREYED_OUT) {
        return None;
    }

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

    // Kolom kedua berisi "Penyanyi • Album • 3.17" di hasil pencarian dan
    // "Penyanyi • 180 jt pemutaran" di rak. Bagian dipisah oleh titik tengah,
    // dan tiap bagian bisa terdiri dari beberapa potongan teks.
    let mut artists = Vec::new();
    let mut album = None;
    let mut duration_secs = None;
    let parts = column_runs(item, 1).split(|run| run_text(run).trim() == "•");
    for (index, part) in parts.enumerate() {
        if index == 0 {
            artists = artists_from(part);
            continue;
        }
        // Album diperiksa lebih dulu daripada durasi, karena ada album yang
        // namanya berbentuk durasi, misalnya "4:44".
        if let Some(run) = part.iter().find(|run| is_album(run)) {
            if album.is_none() {
                album = Some(named(run));
            }
        } else if let Some(seconds) = parse_duration(runs_text(part).trim()) {
            duration_secs = Some(seconds);
        }
    }

    // Rak, playlist, dan lagu teratas penyanyi menaruh album di kolom
    // sesudahnya. Kolom jumlah pemutaran tidak bertaut ke album, jadi
    // terlewati sendiri.
    if album.is_none() {
        album = later_columns(item).flatten().find(|run| is_album(run)).map(named);
    }

    // Halaman album dan playlist menaruh durasi di kolom tetap.
    if duration_secs.is_none() {
        let fixed = item
            .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/runs")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        duration_secs = parse_duration(runs_text(fixed).trim());
    }

    // Sebagian playlist tidak punya kolom tetap. Durasinya ada di kolom sesudah
    // penyanyi, sebagai teks tanpa tautan. Kolom yang bertaut tidak dibaca,
    // karena bisa saja itu album yang namanya berbentuk durasi.
    if duration_secs.is_none() {
        duration_secs = later_columns(item)
            .filter(|runs| runs.iter().all(|run| run.get("navigationEndpoint").is_none()))
            .find_map(|runs| parse_duration(runs_text(runs).trim()));
    }

    let thumbnail = largest_thumbnail(item.pointer(THUMBNAILS));
    let explicit = has_explicit_badge(item.get("badges"));

    Some(Song { video_id, title, artists, album, duration_secs, thumbnail, explicit })
}

/// Membaca satu baris yang membuka halaman album, penyanyi, atau playlist.
pub(super) fn parse_link(item: &Value) -> Option<Link> {
    let target = link_target(item)?;
    let title = runs_text(column_runs(item, 0)).trim().to_owned();
    if title.is_empty() {
        return None;
    }
    let subtitle = runs_text(column_runs(item, 1)).trim().to_owned();
    Some(Link { target, title, subtitle, thumbnail: largest_thumbnail(item.pointer(THUMBNAILS)) })
}

/// Halaman yang dibuka sebuah butir. Kanal pengguna, podcast, dan jenis lain
/// yang tidak kita tampilkan menghasilkan `None`.
pub(super) fn link_target(item: &Value) -> Option<Target> {
    let target = Target::from_browse_id(&browse_id(item)?)?;
    let known = match item.pointer(PAGE_TYPE).and_then(Value::as_str) {
        // Tanpa keterangan jenis, awalan ID yang dipercaya.
        None => true,
        Some(page_type) => matches!(
            (page_type, &target),
            ("MUSIC_PAGE_TYPE_ALBUM", Target::Album(_))
                | ("MUSIC_PAGE_TYPE_PLAYLIST", Target::Playlist(_))
                | ("MUSIC_PAGE_TYPE_ARTIST", Target::Artist(_))
        ),
    };
    known.then_some(target)
}

/// Nama-nama penyanyi dari potongan teks seperti "Satu, Dua & Tiga".
/// Potongan tanpa tautan di antara dua nama adalah pemisah.
pub(super) fn artists_from(runs: &[Value]) -> Vec<Named> {
    let mut artists = Vec::new();
    for run in runs {
        let name = run_text(run).trim();
        let browse_id = browse_id(run);
        let is_separator = browse_id.is_none() && matches!(name, "" | "&" | "," | "dan" | "and");
        if !is_separator {
            artists.push(Named { name: name.to_owned(), browse_id });
        }
    }
    artists
}

/// Alamat gambar terlebar dari daftar `thumbnails`. Kalau ada yang sama lebar,
/// yang terakhir dipakai, karena YouTube mengurutkan dari kecil ke besar.
pub(super) fn largest_thumbnail(list: Option<&Value>) -> Option<String> {
    let mut best: Option<(&str, u64)> = None;
    for entry in list?.as_array()? {
        let Some(url) = entry.get("url").and_then(Value::as_str) else { continue };
        let width = entry.get("width").and_then(Value::as_u64).unwrap_or(0);
        if best.is_none_or(|(_, widest)| width >= widest) {
            best = Some((url, width));
        }
    }
    best.map(|(url, _)| url.to_owned())
}

/// Benar kalau daftar lencana memuat tanda lirik eksplisit.
pub(super) fn has_explicit_badge(badges: Option<&Value>) -> bool {
    badges.and_then(Value::as_array).is_some_and(|badges| {
        badges.iter().any(|badge| {
            badge.pointer("/musicInlineBadgeRenderer/icon/iconType").and_then(Value::as_str)
                == Some("MUSIC_EXPLICIT_BADGE")
        })
    })
}

pub(super) fn is_album(run: &Value) -> bool {
    run.pointer(PAGE_TYPE).and_then(Value::as_str) == Some("MUSIC_PAGE_TYPE_ALBUM")
}

pub(super) fn named(run: &Value) -> Named {
    Named { name: run_text(run).trim().to_owned(), browse_id: browse_id(run) }
}

/// Potongan teks pada kolom ke-`column` sebuah butir hasil.
fn column_runs(item: &Value, column: usize) -> &[Value] {
    let path = format!("/flexColumns/{column}/musicResponsiveListItemFlexColumnRenderer/text/runs");
    item.pointer(&path).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// Potongan teks tiap kolom sesudah kolom judul dan kolom penyanyi. Kolom yang
/// kosong tidak ikut.
fn later_columns(item: &Value) -> impl Iterator<Item = &[Value]> {
    item.get("flexColumns")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .skip(2)
        .filter_map(|column| column.pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")?.as_array())
        .map(Vec::as_slice)
}

pub(super) fn run_text(run: &Value) -> &str {
    run.get("text").and_then(Value::as_str).unwrap_or("")
}

pub(super) fn runs_text(runs: &[Value]) -> String {
    runs.iter().map(run_text).collect()
}

/// ID halaman yang ditaut sebuah butir atau potongan teks.
fn browse_id(node: &Value) -> Option<String> {
    node.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str).map(str::to_owned)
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
        assert!(parse_search_links(&json!({ "contents": {} }), SearchKind::Albums).is_empty());
    }

    fn real(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn reads_real_album_results() {
        let answer = real(include_str!("../../tests/data/search_albums.json"));
        let albums = parse_search_links(&answer, SearchKind::Albums);
        assert_eq!(albums.len(), 3);

        assert_eq!(albums[0].target, Target::Album("MPREb_jS1GSemSjBE".to_owned()));
        assert_eq!(albums[0].title, "Sampaikan Ke Kawan");
        assert_eq!(albums[0].subtitle, "Single • Lafa Pratomo, Hindia & Banda Neira • 2026");
        assert!(albums[0].thumbnail.as_deref().unwrap().ends_with("=w544-h544-l90-rj"));
        assert_eq!(albums[1].subtitle, "Single • Hindia • 2019");
        assert_eq!(albums[2].title, "Dilwale (Original Motion Picture Soundtrack)");
        assert_eq!(albums[2].subtitle, "Album • Pritam • 2015");

        // Jawaban berisi album saja, jadi jenis lain tidak mendapat apa-apa.
        assert!(parse_search_links(&answer, SearchKind::Artists).is_empty());
        assert!(parse_search_links(&answer, SearchKind::Playlists).is_empty());
        assert!(parse_search_songs(&answer).is_empty());
    }

    #[test]
    fn reads_real_artist_results() {
        let answer = real(include_str!("../../tests/data/search_artists.json"));
        let artists = parse_search_links(&answer, SearchKind::Artists);
        assert_eq!(artists.len(), 3);

        assert_eq!(artists[0].target, Target::Artist("UCzhVLh7xVyH3MpqO_KY6SYg".to_owned()));
        assert_eq!(artists[0].title, "Hindia");
        assert_eq!(artists[0].subtitle, "Artis • 11,7\u{a0}jt audiens bulanan");
        assert!(artists[0].thumbnail.as_deref().unwrap().ends_with("=w120-h120-p-l90-rj"));
        assert_eq!(artists[1].target, Target::Artist("UCOaaWFF_QZrzbh-IO85UzNA".to_owned()));
        assert_eq!(artists[1].title, ".Feast");
        assert_eq!(artists[2].title, "Lomba Sihir");
        assert!(parse_search_links(&answer, SearchKind::Albums).is_empty());
    }

    #[test]
    fn reads_real_playlist_results() {
        let featured = real(include_str!("../../tests/data/search_playlists.json"));
        let featured = parse_search_links(&featured, SearchKind::Playlists);
        assert_eq!(featured.len(), 3);
        assert_eq!(featured[0].target, Target::Playlist("VLRDCLAK5uy_nQ8KeyvV6F6uhrEgYcfGBxZfjIc0nipjw".to_owned()));
        assert_eq!(featured[0].title, "Presenting Hindia");
        assert_eq!(featured[0].subtitle, "YouTube Music • 25 lagu");
        assert!(featured[0].thumbnail.as_deref().unwrap().ends_with("=w544-h544-l90-rj"));
        assert_eq!(featured[2].title, "Lagu-lagu Indie Indonesia Terpopuler 2026");

        let community = real(include_str!("../../tests/data/search_playlists_community.json"));
        let community = parse_search_links(&community, SearchKind::Playlists);
        assert_eq!(community.len(), 2);
        assert_eq!(community[0].target, Target::Playlist("VLPLjAJbu6nTfeK_-QV-aSKmF0pCiUDAKavq".to_owned()));
        assert_eq!(community[0].title, "hindia full album");
        assert_eq!(community[0].subtitle, "Loud Ed • 2,8\u{a0}jt x ditonton");
        assert!(community[0].thumbnail.as_deref().unwrap().ends_with("=s1200"));
        // Playlist tanpa sampul sendiri memakai gambar video pertamanya.
        assert!(community[1].thumbnail.as_deref().unwrap().starts_with("https://i.ytimg.com/"));

        let merged = interleave(featured.clone(), community.clone());
        let titles: Vec<&str> = merged.iter().map(|link| link.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Presenting Hindia",
                "hindia full album",
                "Presenting .Feast",
                "Hindia (1 Hour)",
                "Lagu-lagu Indie Indonesia Terpopuler 2026"
            ]
        );
    }

    fn link(target: Target, title: &str) -> Link {
        Link { target, title: title.to_owned(), subtitle: String::new(), thumbnail: None }
    }

    #[test]
    fn interleaving_drops_repeats_and_keeps_leftovers() {
        let playlist = |id: &str| Target::Playlist(id.to_owned());
        let first = vec![link(playlist("VL1"), "satu"), link(playlist("VL2"), "dua")];
        let second =
            vec![link(playlist("VL2"), "dua lagi"), link(playlist("VL3"), "tiga"), link(playlist("VL4"), "empat")];
        let titles: Vec<String> = interleave(first, second).into_iter().map(|link| link.title).collect();
        assert_eq!(titles, ["satu", "dua lagi", "tiga", "empat"]);
        assert!(interleave(Vec::new(), Vec::new()).is_empty());
    }

    /// Baris yang membuka halaman, seperti di hasil pencarian album.
    fn link_row(endpoint: Value) -> Value {
        json!({
            "navigationEndpoint": endpoint,
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": " Judul " }] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "Album" }, { "text": " • " }, { "text": "Seseorang" },
                ] } } },
            ],
        })
    }

    fn browse(page: Option<&str>, id: &str) -> Value {
        let mut endpoint = json!({ "browseEndpoint": { "browseId": id } });
        if let Some(page) = page {
            endpoint["browseEndpoint"]["browseEndpointContextSupportedConfigs"] =
                json!({ "browseEndpointContextMusicConfig": { "pageType": page } });
        }
        endpoint
    }

    #[test]
    fn link_rows() {
        let album = parse_link(&link_row(browse(Some("MUSIC_PAGE_TYPE_ALBUM"), "MPREb_x"))).unwrap();
        assert_eq!(album.target, Target::Album("MPREb_x".to_owned()));
        assert_eq!((album.title.as_str(), album.subtitle.as_str()), ("Judul", "Album • Seseorang"));
        assert_eq!(album.thumbnail, None);

        // Tanpa keterangan jenis, awalan ID yang dipakai.
        let artist = parse_link(&link_row(browse(None, "UCabc"))).unwrap();
        assert_eq!(artist.target, Target::Artist("UCabc".to_owned()));
    }

    #[test]
    fn rows_that_open_nothing_we_show_are_skipped() {
        let skipped = [
            // Kanal pengguna, podcast, dan buku audio.
            browse(Some("MUSIC_PAGE_TYPE_USER_CHANNEL"), "UCabc"),
            browse(Some("MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE"), "MPSPPLabc"),
            browse(Some("MUSIC_PAGE_TYPE_AUDIOBOOK"), "MPREb_x"),
            // ID yang jenisnya tidak dikenal, atau yang tidak cocok dengan jenisnya.
            browse(None, "FEmusic_moods_and_genres_category"),
            browse(Some("MUSIC_PAGE_TYPE_ALBUM"), "VLabc"),
            json!({ "watchPlaylistEndpoint": { "playlistId": "RDabc" } }),
            json!({}),
        ];
        for endpoint in skipped {
            assert_eq!(parse_link(&link_row(endpoint.clone())), None, "{endpoint}");
        }

        // Baris tanpa ID sama sekali, dan baris tanpa judul.
        let mut bare = link_row(json!({}));
        bare.as_object_mut().unwrap().remove("navigationEndpoint");
        assert_eq!(parse_link(&bare), None);
        let mut untitled = link_row(browse(Some("MUSIC_PAGE_TYPE_ALBUM"), "MPREb_x"));
        untitled["flexColumns"][0] = json!({});
        assert_eq!(parse_link(&untitled), None);
    }

    #[test]
    fn album_and_duration_outside_the_second_column() {
        // Bentuk baris di rak beranda, playlist, dan lagu teratas penyanyi.
        let column = |runs: Value| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } });
        let row = json!({
            "playlistItemData": { "videoId": "abcdefghijk" },
            "flexColumns": [
                column(json!([{ "text": "Judul" }])),
                column(json!([
                    linked("Satu", "MUSIC_PAGE_TYPE_ARTIST", "UC1"),
                    { "text": " • " },
                    { "text": "180 jt pemutaran" },
                ])),
                column(json!([{ "text": "228 jt pemutaran" }])),
                column(json!([linked("Albumnya", "MUSIC_PAGE_TYPE_ALBUM", "MPREb_x")])),
            ],
            "fixedColumns": [
                { "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "4.38" }] } } },
            ],
            "badges": [{ "musicInlineBadgeRenderer": { "icon": { "iconType": "MUSIC_EXPLICIT_BADGE" } } }],
        });
        let song = parse_song(&row).unwrap();
        assert_eq!(song.artist_line(), "Satu");
        assert_eq!(song.album, Some(Named { name: "Albumnya".to_owned(), browse_id: Some("MPREb_x".to_owned()) }));
        assert_eq!(song.duration_secs, Some(4 * 60 + 38));
        assert!(song.explicit);

        // Kolom tetap yang bukan durasi, dan lencana lain, tidak mengubah apa-apa.
        let mut plain = row.clone();
        plain["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"]["runs"][0]["text"] =
            Value::from("Baru");
        plain["badges"] = json!([{ "textBadgeRenderer": { "label": { "runs": [{ "text": "Baru" }] } } }]);
        let song = parse_song(&plain).unwrap();
        assert_eq!(song.duration_secs, None);
        assert!(!song.explicit);
    }

    #[test]
    fn duration_in_a_later_column() {
        // Sebagian playlist tidak punya kolom tetap: durasi ada di kolom sesudah penyanyi.
        let column = |runs: Value| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } });
        let row = |third: Value| {
            json!({
                "playlistItemData": { "videoId": "abcdefghijk" },
                "flexColumns": [
                    column(json!([{ "text": "Judul" }])),
                    column(json!([linked("Satu", "MUSIC_PAGE_TYPE_ARTIST", "UC1")])),
                    column(third),
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": {} } },
                ],
            })
        };
        let song = parse_song(&row(json!([{ "text": "3.41" }]))).unwrap();
        assert_eq!(song.duration_secs, Some(3 * 60 + 41));
        assert_eq!(song.album, None);

        // Album yang namanya berbentuk durasi tetap album, bukan durasi.
        let song = parse_song(&row(json!([linked("4:44", "MUSIC_PAGE_TYPE_ALBUM", "MPREb_x")]))).unwrap();
        assert_eq!(song.album.as_ref().map(|album| album.name.as_str()), Some("4:44"));
        assert_eq!(song.duration_secs, None);

        // Jumlah pemutaran bukan durasi.
        assert_eq!(parse_song(&row(json!([{ "text": "1,2 jt pemutaran" }]))).unwrap().duration_secs, None);
        assert_eq!(parse_song(&row(json!([{ "text": "1.234" }]))).unwrap().duration_secs, None);

        // Durasi di kolom tetap menang atas teks di kolom lain.
        let mut both = row(json!([{ "text": "9.59" }]));
        both["fixedColumns"] =
            json!([{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "4.38" }] } } }]);
        assert_eq!(parse_song(&both).unwrap().duration_secs, Some(4 * 60 + 38));
    }

    #[test]
    fn greyed_out_rows_are_skipped() {
        let column = |runs: Value| json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } });
        let mut row = json!({
            "playlistItemData": { "videoId": "abcdefghijk" },
            "flexColumns": [column(json!([{ "text": "Judul" }])), column(json!([{ "text": "Pengunggah" }]))],
        });
        assert!(parse_song(&row).is_some());

        row["musicItemRendererDisplayPolicy"] = Value::from("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT");
        assert!(parse_song(&row).is_none());
        // Kebijakan tampilan lain tidak membuat baris dilewati.
        row["musicItemRendererDisplayPolicy"] = Value::from("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_UNSPECIFIED");
        assert!(parse_song(&row).is_some());
    }

    #[test]
    fn widest_thumbnail_wins() {
        let url = |list: Value| largest_thumbnail(Some(&list));
        assert_eq!(
            url(json!([
                { "url": "https://a/kecil", "width": 60, "height": 60 },
                { "url": "https://a/besar", "width": 544, "height": 544 },
                { "url": "https://a/sedang", "width": 226, "height": 226 },
            ])),
            Some("https://a/besar".to_owned())
        );
        // Tanpa ukuran, yang terakhir dipakai.
        assert_eq!(url(json!([{ "url": "https://a/1" }, { "url": "https://a/2" }])), Some("https://a/2".to_owned()));
        assert_eq!(url(json!([{ "width": 60 }])), None);
        assert_eq!(url(json!([])), None);
        assert_eq!(url(json!("bukan daftar")), None);
        assert_eq!(largest_thumbnail(None), None);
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

    #[test]
    fn suggestions_keep_queries_only() {
        let suggestion = |query: &str, rest: &str| {
            json!({ "searchSuggestionRenderer": {
                "suggestion": { "runs": [{ "text": query.split(' ').next().unwrap(), "bold": true }, { "text": rest }] },
                "navigationEndpoint": { "searchEndpoint": { "query": query } }
            } })
        };
        let answer = json!({ "contents": [{ "sectionListRenderer": { "contents": [{ "musicShelfRenderer": { "contents": [
            suggestion("senja kala", ""),
            suggestion("senja kala jalan pulang", " jalan pulang"),
            suggestion("Senja Kala", ""),
            { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "rumah " }, { "text": "kayu" }] } } },
            { "musicResponsiveListItemRenderer": { "flexColumns": [] } }
        ] } }] } }] });
        assert_eq!(parse_suggestions(&answer), ["senja kala", "senja kala jalan pulang", "rumah kayu"]);
        assert!(parse_suggestions(&json!({})).is_empty());
    }
}
