//! Membaca jawaban `browse` YouTube Music: rak beranda, yang terkait dengan
//! sebuah lagu, dan halaman album, playlist, dan penyanyi.

use std::collections::HashSet;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::{Card, Link, Mood, Named, Page, Shelf, Song, Target};

use super::search::{
    artists_from, has_explicit_badge, largest_thumbnail, link_target, parse_link, parse_song, run_text,
};

/// Paling banyak kartu yang diambil dari satu rak.
const MAX_CARDS: usize = 20;

/// Daftar bagian pada halaman satu kolom: beranda, jelajah, tangga lagu, dan
/// halaman penyanyi.
const SINGLE_COLUMN: &str =
    "/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer";
/// Daftar bagian pada jawaban lanjutan sebuah umpan.
const CONTINUATION: &str = "/continuationContents/sectionListContinuation";
/// Halaman album dan playlist berbentuk dua kolom. Kolom pertama memuat
/// kepala halaman, kolom kedua memuat daftar lagu dan rak tambahan.
const TWO_COLUMN_MAIN: &str =
    "/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents";
const TWO_COLUMN_SIDE: &str = "/contents/twoColumnBrowseResultsRenderer/secondaryContents/sectionListRenderer/contents";
const THUMBNAILS: &str = "/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails";

/// Rak-rak dari jawaban `browse` berbentuk satu kolom (beranda, jelajah,
/// tangga lagu) atau dari lanjutannya. Jawaban yang bentuknya tidak dikenal
/// menghasilkan daftar kosong.
pub fn parse_feed(answer: &Value) -> Vec<Shelf> {
    let sections = section_list(answer).map(|list| array_at(list, "/contents")).unwrap_or(&[]);
    sections.iter().filter_map(parse_shelf).collect()
}

/// Rak-rak halaman Terkait lagu `video_id`. Keterangan penyanyinya dilewati.
///
/// Playlist ditaruh paling belakang, karena untuk banyak lagu isinya playlist
/// pribadi yang jarang didengar orang lain.
pub fn parse_related(answer: &Value, video_id: &str) -> Vec<Shelf> {
    let sections = array_at(answer, "/contents/sectionListRenderer/contents");
    let mut shelves: Vec<Shelf> = sections.iter().filter_map(parse_shelf).collect();
    for shelf in &mut shelves {
        shelf.cards.retain(|card| !matches!(card, Card::Song(song) if song.video_id == video_id));
    }
    shelves.retain(|shelf| !shelf.cards.is_empty());
    shelves.sort_by_key(|shelf| is_all(shelf, |target| matches!(target, Target::Playlist(_))));
    shelves
}

/// Semua kartu di rak ini membuka halaman yang `wanted`.
fn is_all(shelf: &Shelf, wanted: fn(&Target) -> bool) -> bool {
    shelf.cards.iter().all(|card| matches!(card, Card::Link(link) if wanted(&link.target)))
}

/// Tombol suasana dan jenis musik dari halaman jelajah, dalam urutan dari
/// YouTube Music dan tanpa kembar.
pub fn parse_moods(answer: &Value) -> Vec<Mood> {
    let sections = section_list(answer).map(|list| array_at(list, "/contents")).unwrap_or(&[]);
    let mut seen = HashSet::new();
    sections
        .iter()
        .flat_map(|section| {
            let carousel = array_at(section, "/musicCarouselShelfRenderer/contents");
            carousel.iter().chain(array_at(section, "/gridRenderer/items"))
        })
        .filter_map(parse_mood)
        .filter(|mood| seen.insert(mood.params.clone()))
        .collect()
}

fn parse_mood(item: &Value) -> Option<Mood> {
    let button = item.get("musicNavigationButtonRenderer")?;
    let page = button.pointer("/clickCommand/browseEndpoint")?;
    if page.get("browseId").and_then(Value::as_str) != Some(super::BROWSE_MOOD) {
        return None;
    }
    let title = text_at(button, "/buttonText/runs");
    let params = page.get("params").and_then(Value::as_str)?.to_owned();
    // Warnanya dikirim sebagai satu angka: alfa, merah, hijau, biru.
    let color = button.pointer("/solid/leftStripeColor").and_then(Value::as_u64).unwrap_or(0xff8c_8c8c);
    let [.., red, green, blue] = color.to_be_bytes();
    (!title.is_empty()).then_some(Mood { title, params, color: [red, green, blue] })
}

/// Token untuk meminta lanjutan sebuah umpan, kalau masih ada.
pub(super) fn next_continuation(answer: &Value) -> Option<&str> {
    section_list(answer)?.pointer("/continuations/0/nextContinuationData/continuation")?.as_str()
}

fn section_list(answer: &Value) -> Option<&Value> {
    answer.pointer(CONTINUATION).or_else(|| answer.pointer(SINGLE_COLUMN))
}

/// Menyusun rak beranda dari beberapa sumber. Rak diambil bergiliran, satu
/// dari tiap sumber, supaya jenis isinya berselang: lagu, album, playlist,
/// penyanyi. Rak yang judulnya sudah ada tidak diambil lagi.
pub(super) fn arrange(sources: Vec<Vec<Shelf>>, limit: usize) -> Vec<Shelf> {
    let mut queues: Vec<_> = sources.into_iter().map(Vec::into_iter).collect();
    let mut titles = HashSet::new();
    let mut shelves = Vec::new();
    while shelves.len() < limit {
        let mut any_left = false;
        for queue in &mut queues {
            for shelf in queue.by_ref() {
                any_left = true;
                if titles.insert(shelf.title.clone()) {
                    shelves.push(shelf);
                    break;
                }
            }
            if shelves.len() == limit {
                break;
            }
        }
        if !any_left {
            break;
        }
    }
    shelves
}

/// Umpan beranda dengan rak musik luar negeri di depan: lagunya, playlist
/// internasional dari umpannya, lalu rak-rak dari tangga lagu luar negeri.
pub(super) fn world_first(feed: Vec<Shelf>, songs: Option<Shelf>, charts: Vec<Shelf>, limit: usize) -> Vec<Shelf> {
    let (world, rest): (Vec<Shelf>, Vec<Shelf>) = feed.into_iter().partition(is_world);
    let all = songs.into_iter().chain(world).chain(charts).chain(rest);
    arrange(vec![all.collect()], limit)
}

/// Rak playlist hits dari luar negeri di umpan beranda, misalnya "Hits
/// Internasional".
pub(super) fn is_world(shelf: &Shelf) -> bool {
    let title = shelf.title.to_lowercase();
    ["internasional", "international"].iter().any(|word| title.contains(word))
}

/// Rak berisi lagu-lagu pertama sebuah playlist.
pub(super) fn songs_shelf(page: Page, title: &str) -> Option<Shelf> {
    let cards: Vec<Card> = page.songs.into_iter().take(MAX_CARDS).map(Card::Song).collect();
    (!cards.is_empty()).then(|| Shelf { title: title.to_owned(), cards })
}

/// Penyanyi teratas dan playlist tangga lagu dari halaman tangga lagu sebuah
/// negara, dengan nama negaranya di judul raknya.
pub(super) fn country_shelves(charts: Vec<Shelf>, country: &str) -> Vec<Shelf> {
    let (mut artists, mut playlists) = (None, None);
    for shelf in charts {
        if is_all(&shelf, |target| matches!(target, Target::Artist(_))) {
            artists.get_or_insert(shelf);
        } else if is_all(&shelf, |target| matches!(target, Target::Playlist(_))) {
            playlists.get_or_insert(shelf);
        }
    }
    let named = |shelf: Shelf| Shelf { title: format!("{} di {country}", shelf.title), ..shelf };
    [artists, playlists].into_iter().flatten().map(named).collect()
}

/// Membaca halaman album, playlist, atau penyanyi dari jawaban `browse`.
///
/// Jawaban yang bentuknya tidak dikenal menjadi galat, begitu juga jawaban
/// kosong yang dikirim untuk ID yang tidak ada. Halaman yang dikenal tetapi
/// tidak punya lagu tetap berhasil, dengan daftar lagu kosong.
pub fn parse_page(answer: &Value, target: &Target) -> Result<Page> {
    // Untuk ID yang tidak ada, YouTube tetap menjawab, tetapi tanpa isi dan
    // tanpa kepala halaman.
    if answer.is_object() && answer.get("contents").is_none() && answer.get("header").is_none() {
        let what = match target {
            Target::Album(_) => "album",
            Target::Playlist(_) => "playlist",
            Target::Artist(_) => "penyanyi",
        };
        return Err(Error::Parse(format!("halaman {what} tidak ditemukan")));
    }

    match target {
        Target::Album(_) | Target::Playlist(_) => parse_listing(answer, target),
        Target::Artist(_) => parse_artist(answer, target),
    }
}

/// Halaman album atau playlist: kepala halaman dan daftar lagunya.
fn parse_listing(answer: &Value, target: &Target) -> Result<Page> {
    let is_album = matches!(target, Target::Album(_));
    let unknown = || {
        let what = if is_album { "album" } else { "playlist" };
        Error::Parse(format!("bentuk halaman {what} tidak dikenal"))
    };

    // Playlist milik akun yang dipakai bisa disunting, dan kepala halamannya
    // dibungkus kepala penyunting.
    let header = array_at(answer, TWO_COLUMN_MAIN)
        .iter()
        .find_map(|section| {
            section.get("musicResponsiveHeaderRenderer").or_else(|| {
                section.pointer("/musicEditablePlaylistDetailHeaderRenderer/header/musicResponsiveHeaderRenderer")
            })
        })
        .ok_or_else(unknown)?;
    let title = text_at(header, "/title/runs");
    if title.is_empty() {
        return Err(unknown());
    }
    let thumbnail = largest_thumbnail(header.pointer(THUMBNAILS));

    // Pemilik halaman: penyanyi untuk album, pembuat untuk playlist.
    let owners = artists_from(array_at(header, "/straplineTextOne/runs"));
    let owner = if is_album {
        text_at(header, "/straplineTextOne/runs")
    } else {
        // Nama pembuat biasanya ada sebagai teks di samping fotonya. Sebagian
        // playlist hanya membawanya sebagai keterangan foto itu.
        const OWNER_NAMES: [&str; 2] = ["/text/content", "/rendererContext/accessibilityContext/label"];
        let stack = header.pointer("/facepile/avatarStackViewModel");
        let name = stack.and_then(|stack| {
            OWNER_NAMES
                .iter()
                .filter_map(|path| stack.pointer(path).and_then(Value::as_str))
                .map(str::trim)
                .find(|name| !name.is_empty())
        });
        name.unwrap_or("").to_owned()
    };

    // YouTube mengirim keterangan dalam dua baris, "Album • 2019" dan
    // "15 lagu • 55 menit", dan pemiliknya terpisah. Di sini semuanya dijadikan
    // satu baris dengan urutan yang sama seperti di hasil pencarian:
    // "Album • Hindia • 2019 • 15 lagu • 55 menit".
    let mut details = details_at(header, "/subtitle/runs");
    if !owner.is_empty() {
        details.insert(details.len().min(1), owner);
    }
    details.extend(details_at(header, "/secondSubtitle/runs"));
    let subtitle = details.join(" \u{2022} ");

    let sections = array_at(answer, TWO_COLUMN_SIDE);
    let track_list = sections.iter().position(|section| track_rows(section).is_some());
    let rows = track_list.and_then(|index| track_rows(&sections[index])).unwrap_or(&[]);

    let this_album = Named { name: title.clone(), browse_id: Some(target.browse_id().to_owned()) };
    let mut songs = Vec::new();
    for row in rows {
        let Some(mut song) = row.get("musicResponsiveListItemRenderer").and_then(parse_song) else { continue };
        if is_album {
            // Baris lagu di halaman album tidak membawa sampul dan nama
            // album, dan penyanyinya kosong kalau sama dengan pemilik album.
            song.album = Some(this_album.clone());
            song.thumbnail = thumbnail.clone();
            if song.artists.is_empty() {
                song.artists = owners.clone();
            }
        }
        songs.push(song);
    }

    let shelves = sections
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != track_list)
        .filter_map(|(_, section)| parse_shelf(section))
        .collect();

    Ok(Page { target: target.clone(), title, subtitle, thumbnail, songs, shelves })
}

/// Baris-baris daftar lagu, kalau bagian ini memang daftar lagu album atau
/// playlist.
fn track_rows(section: &Value) -> Option<&[Value]> {
    section
        .pointer("/musicPlaylistShelfRenderer/contents")
        .or_else(|| section.pointer("/musicShelfRenderer/contents"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
}

/// Halaman penyanyi. Kanal pengguna memakai bentuk yang sama, hanya kepala
/// halamannya berbeda dan tidak punya rak lagu teratas.
fn parse_artist(answer: &Value, target: &Target) -> Result<Page> {
    let unknown = || Error::Parse("bentuk halaman penyanyi tidak dikenal".to_owned());

    let header = answer
        .pointer("/header/musicImmersiveHeaderRenderer")
        .or_else(|| answer.pointer("/header/musicVisualHeaderRenderer"))
        .ok_or_else(unknown)?;
    let title = text_at(header, "/title/runs");
    if title.is_empty() {
        return Err(unknown());
    }

    // Jumlah pendengar bulanan, atau jumlah subscriber untuk halaman yang
    // tidak punya angka itu.
    let mut subtitle = text_at(header, "/monthlyListenerCount/runs");
    if subtitle.is_empty() {
        subtitle = text_at(header, "/subscriptionButton/subscribeButtonRenderer/longSubscriberCountText/runs");
    }
    // Foto lebar di kepala halaman. Kanal tanpa foto lebar memakai fotonya
    // yang persegi.
    let thumbnail = largest_thumbnail(header.pointer(THUMBNAILS)).or_else(|| {
        largest_thumbnail(header.pointer("/foregroundThumbnail/musicThumbnailRenderer/thumbnail/thumbnails"))
    });

    // Lagu teratas adalah satu-satunya bagian berbentuk daftar. Bagian lain
    // berbentuk deretan kartu: album, singel, video, playlist, penyanyi lain.
    let sections = answer.pointer(SINGLE_COLUMN).map(|list| array_at(list, "/contents")).unwrap_or(&[]);
    let top_songs = sections.iter().position(|section| section.get("musicShelfRenderer").is_some());
    let songs = top_songs
        .map(|index| array_at(&sections[index], "/musicShelfRenderer/contents"))
        .unwrap_or(&[])
        .iter()
        .filter_map(|row| row.get("musicResponsiveListItemRenderer").and_then(parse_song))
        .collect();
    let shelves = sections
        .iter()
        .enumerate()
        .filter(|(index, _)| Some(*index) != top_songs)
        .filter_map(|(_, section)| parse_shelf(section))
        .collect();

    Ok(Page { target: target.clone(), title, subtitle, thumbnail, songs, shelves })
}

/// Satu rak. Bagian yang bukan rak (tombol suasana hati, kuis selera,
/// keterangan penyanyi), rak tanpa judul, dan rak yang tidak punya satu pun
/// kartu yang bisa dipakai menghasilkan `None`.
fn parse_shelf(section: &Value) -> Option<Shelf> {
    let (title, items) = if let Some(carousel) = section.get("musicCarouselShelfRenderer") {
        let title = text_at(carousel, "/header/musicCarouselShelfBasicHeaderRenderer/title/runs");
        (title, array_at(carousel, "/contents"))
    } else {
        let shelf = section.get("musicShelfRenderer")?;
        (text_at(shelf, "/title/runs"), array_at(shelf, "/contents"))
    };
    if title.is_empty() {
        return None;
    }
    let cards: Vec<Card> = items.iter().filter_map(parse_card).take(MAX_CARDS).collect();
    if cards.is_empty() {
        return None;
    }
    Some(Shelf { title, cards })
}

/// Satu kartu. Yang punya ID video menjadi lagu; yang membuka halaman album,
/// playlist, atau penyanyi menjadi tautan; jenis lain dilewati.
fn parse_card(item: &Value) -> Option<Card> {
    if let Some(row) = item.get("musicResponsiveListItemRenderer") {
        return parse_song(row).map(Card::Song).or_else(|| parse_link(row).map(Card::Link));
    }
    let tile = item.get("musicTwoRowItemRenderer")?;
    tile_song(tile).map(Card::Song).or_else(|| tile_link(tile).map(Card::Link))
}

/// Kartu dua baris yang langsung memutar video.
fn tile_song(tile: &Value) -> Option<Song> {
    let video_id = tile.pointer("/navigationEndpoint/watchEndpoint/videoId")?.as_str()?.to_owned();
    let title = text_at(tile, "/title/runs");
    if title.is_empty() {
        return None;
    }

    // Baris kedua berbentuk "Penyanyi • 139 jt x ditonton". Penyanyi ada di
    // bagian pertama yang bertaut, atau di bagian pertama kalau tidak ada
    // yang bertaut.
    let subtitle = array_at(tile, "/subtitle/runs");
    let parts: Vec<&[Value]> = subtitle.split(|run| run_text(run).trim() == "\u{2022}").collect();
    let linked = parts.iter().find(|part| part.iter().any(|run| run.get("navigationEndpoint").is_some()));
    let artists = artists_from(linked.or(parts.first()).copied().unwrap_or(&[]));

    Some(Song {
        video_id,
        title,
        artists,
        album: None,
        duration_secs: None,
        thumbnail: tile_thumbnail(tile),
        explicit: has_explicit_badge(tile.get("subtitleBadges")),
    })
}

/// Kartu dua baris yang membuka halaman album, playlist, atau penyanyi.
pub(super) fn tile_link(tile: &Value) -> Option<Link> {
    let target = link_target(tile)?;
    let title = text_at(tile, "/title/runs");
    if title.is_empty() {
        return None;
    }
    Some(Link { target, title, subtitle: text_at(tile, "/subtitle/runs"), thumbnail: tile_thumbnail(tile) })
}

fn tile_thumbnail(tile: &Value) -> Option<String> {
    largest_thumbnail(tile.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"))
}

/// Isi larik di `pointer`, atau larik kosong.
fn array_at<'a>(node: &'a Value, pointer: &str) -> &'a [Value] {
    node.pointer(pointer).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

/// Gabungan potongan teks di `pointer`, tanpa spasi di tepinya.
fn text_at(node: &Value, pointer: &str) -> String {
    array_at(node, pointer).iter().map(run_text).collect::<String>().trim().to_owned()
}

/// Potongan keterangan seperti "Album • 2019" sebagai daftar: `["Album", "2019"]`.
fn details_at(node: &Value, pointer: &str) -> Vec<String> {
    text_at(node, pointer)
        .split('\u{2022}')
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn real(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn song(card: &Card) -> &Song {
        match card {
            Card::Song(song) => song,
            Card::Link(link) => panic!("{} bukan lagu", link.title),
        }
    }

    fn link(card: &Card) -> &Link {
        match card {
            Card::Link(link) => link,
            Card::Song(song) => panic!("{} bukan tautan", song.title),
        }
    }

    fn titles(shelves: &[Shelf]) -> Vec<&str> {
        shelves.iter().map(|shelf| shelf.title.as_str()).collect()
    }

    #[test]
    fn reads_real_home_feed() {
        let answer = real(include_str!("../../tests/data/home.json"));
        let shelves = parse_feed(&answer);
        // Bagian ketiga adalah kuis selera, bukan rak.
        assert_eq!(titles(&shelves), ["Mix lagu", "Kesedihan musim hujan"]);
        assert_eq!(next_continuation(&answer), Some("contoh-token-lanjutan"));

        let songs = &shelves[0].cards;
        assert_eq!(songs.len(), 3);
        let first = song(&songs[0]);
        assert_eq!(first.video_id, "BLQPNaBklGA");
        assert_eq!(first.title, "Negoro Angin");
        assert_eq!(first.artist_line(), "Denny Caknan");
        assert_eq!(first.artists[0].browse_id.as_deref(), Some("UCrXRY_7SVVmc6TykwhRGUNQ"));
        let album = first.album.as_ref().unwrap();
        assert_eq!((album.name.as_str(), album.browse_id.as_deref()), ("Negoro Angin", Some("MPREb_Td7gsVHlRUa")));
        // Baris di rak tidak membawa durasi. "180 jt pemutaran" bukan durasi dan bukan penyanyi.
        assert_eq!(first.duration_secs, None);
        assert!(first.thumbnail.as_deref().unwrap().ends_with("=w120-h120-l90-rj"));
        assert_eq!(song(&songs[1]).title, "See You Again (feat. Charlie Puth)");
        assert_eq!(song(&songs[1]).album.as_ref().unwrap().name, "Nine Track Mind");

        let playlists = &shelves[1].cards;
        assert_eq!(playlists.len(), 2);
        let first = link(&playlists[0]);
        assert_eq!(first.target, Target::Playlist("VLRDCLAK5uy_nQ7zJT5SkLuI4COHNLXeDYvjY8XQpz--U".to_owned()));
        assert_eq!(first.title, "Jam Galau");
        assert_eq!(first.subtitle, "Tiara Andini, Mahalini, Fabio Asher, Raisa");
        assert!(first.thumbnail.as_deref().unwrap().ends_with("=w544-h544-l90-rj"));
    }

    #[test]
    fn reads_real_related_page() {
        let answer = real(include_str!("../../tests/data/related.json"));
        let shelves = parse_related(&answer, "aaaaaaaaaa1");
        // Keterangan penyanyinya bukan rak, dan playlistnya paling belakang.
        let expected = [
            "Kamu mungkin juga suka",
            "Penampilan lainnya",
            "Artis serupa",
            "Tate McRae",
            "Playlist yang direkomendasikan",
        ];
        assert_eq!(titles(&shelves), expected);
        assert!(shelves.iter().all(|shelf| shelf.cards.len() == 3));

        let first = song(&shelves[0].cards[0]);
        assert_eq!((first.video_id.as_str(), first.title.as_str()), ("YMyx3tfgeks", "i don't need ur love"));
        assert_eq!(first.artist_line(), "Rumelis, Minzie, Hotel Red");
        assert_eq!(first.album.as_ref().map(|album| album.name.as_str()), Some("i don't need ur love"));
        assert!(first.thumbnail.is_some());
        // Penampilan lain berupa video, jadi keterangannya jumlah ditonton.
        let live = song(&shelves[1].cards[0]);
        assert_eq!((live.artist_line(), live.album.as_ref()), ("Tate McRae".to_owned(), None));

        let artist = link(&shelves[2].cards[0]);
        assert!(matches!(artist.target, Target::Artist(_)));
        assert_eq!((artist.title.as_str(), artist.subtitle.as_str()), ("Madison Beer", "4,16\u{a0}jt subscriber"));
        assert!(matches!(link(&shelves[3].cards[0]).target, Target::Album(_)));
        assert!(matches!(link(&shelves[4].cards[0]).target, Target::Playlist(_)));

        // Lagunya sendiri tidak ikut.
        let without_first = parse_related(&answer, "YMyx3tfgeks");
        assert_eq!((without_first.len(), without_first[0].cards.len()), (5, 2));
        assert!(parse_related(&json!({}), "aaaaaaaaaa1").is_empty());
    }

    #[test]
    fn reads_real_home_continuation() {
        let answer = real(include_str!("../../tests/data/home_continuation.json"));
        let shelves = parse_feed(&answer);
        assert_eq!(titles(&shelves), ["Playlist trending komunitas", "Cover dan remix", "Lagu trending untuk kamu"]);
        assert_eq!(next_continuation(&answer), Some("contoh-token-lanjutan"));

        let playlist = link(&shelves[0].cards[0]);
        assert_eq!(playlist.target, Target::Playlist("VLPL-3zGTN3zNztvhU2Xb1vm6_KmlSXPq42s".to_owned()));
        assert_eq!(playlist.title, "22 Lagu Dangdut Asik");
        assert_eq!(playlist.subtitle, "Karya Dangdut Nusantara • 8,8\u{a0}jt x ditonton");
        assert!(playlist.thumbnail.as_deref().unwrap().ends_with("=s576"));
        assert_eq!(shelves[0].cards.len(), 3);

        // Penyanyi ketiga tidak punya halaman, jadi tidak bertaut.
        let remix = song(&shelves[1].cards[0]);
        assert_eq!(remix.artist_line(), "DJ DYLANFK, WXCHSXN, MC SILLVEER");
        assert_eq!(remix.artists[2].browse_id, None);
        assert_eq!(remix.album.as_ref().unwrap().name, "Montagem Lunar Diamante");
        assert_eq!(song(&shelves[2].cards[1]).artist_line(), "Mala Agatha, Seto Rawon, Desy Afrika, Alinda");
    }

    #[test]
    fn reads_real_explore_page() {
        let answer = real(include_str!("../../tests/data/explore.json"));
        let shelves = parse_feed(&answer);
        // Dua bagian berisi tombol suasana hati dan jenis musik. Keduanya dilewati.
        assert_eq!(titles(&shelves), ["Album & single terbaru", "Trending", "Video musik terbaru"]);
        assert_eq!(next_continuation(&answer), None);

        let album = link(&shelves[0].cards[1]);
        assert_eq!(album.target, Target::Album("MPREb_6FC0Vl8EIQs".to_owned()));
        assert_eq!(album.title, "Ibu Aku Ingin Bersandar (Live Ngamen)");
        assert_eq!(album.subtitle, "Single • Tri Suaka & PUTRI GISELLA");

        // Video di rak lagu: gambar melebar dari ytimg, tanpa album.
        let video = song(&shelves[1].cards[0]);
        assert_eq!((video.video_id.as_str(), video.title.as_str()), ("HtWjEHbl0Q4", "Stuck"));
        assert_eq!(video.artist_line(), "LANY");
        assert_eq!(video.album, None);
        assert!(video.thumbnail.as_deref().unwrap().starts_with("https://i.ytimg.com/vi/HtWjEHbl0Q4/"));
        assert_eq!(song(&shelves[1].cards[1]).album.as_ref().unwrap().name, "iqro'");

        // Kartu video menjadi lagu.
        let clip = song(&shelves[2].cards[0]);
        assert_eq!((clip.video_id.as_str(), clip.title.as_str()), ("3nl2UN2iuLY", "Meriah Selamanya"));
        assert_eq!(clip.artist_line(), "Nuca");
        assert_eq!(clip.artists[0].browse_id.as_deref(), Some("UCJ-F8qaH1d5TXJP9E-UHhWw"));
        assert_eq!((clip.album.as_ref(), clip.duration_secs), (None, None));
        assert!(clip.thumbnail.as_deref().unwrap().starts_with("https://i.ytimg.com/vi/3nl2UN2iuLY/"));
        assert_eq!(song(&shelves[2].cards[1]).artist_line(), "MC Jacaré, Mc Lele JP, DJ Japa NK, Mc Negão Original");
    }

    #[test]
    fn mood_buttons_keep_their_color_and_page() {
        let button = |title: &str, page: &str, params: Value, color: Value| {
            json!({"musicNavigationButtonRenderer": {
                "buttonText": runs(title),
                "solid": {"leftStripeColor": color},
                "clickCommand": {"browseEndpoint": {"browseId": page, "params": params}},
            }})
        };
        let mood = "FEmusic_moods_and_genres_category";
        let answer = feed(vec![
            json!({"gridRenderer": {"items": [button("Rilis baru", "FEmusic_new_releases", json!(null), json!(null))]}}),
            carousel(
                "Jenis musik & suasana",
                vec![
                    button("Santai", mood, json!("satu"), json!(4_288_988_671u32)),
                    button("Santai", mood, json!("satu"), json!(4_288_988_671u32)),
                    button("Tanpa penanda", mood, json!(null), json!(4_288_988_671u32)),
                    button("Dangdut", mood, json!("dua"), json!(null)),
                ],
            ),
        ]);
        assert_eq!(
            parse_moods(&answer),
            [
                Mood { title: "Santai".to_owned(), params: "satu".to_owned(), color: [0xa4, 0xc5, 0xff] },
                Mood { title: "Dangdut".to_owned(), params: "dua".to_owned(), color: [0x8c, 0x8c, 0x8c] },
            ]
        );
        assert_eq!(parse_moods(&json!({})), []);
    }

    #[test]
    fn reads_real_charts_page() {
        let answer = real(include_str!("../../tests/data/charts.json"));
        let shelves = parse_feed(&answer);
        // Bagian pertama adalah rak kosong berisi pemilih negara.
        assert_eq!(titles(&shelves), ["Tangga lagu video", "Artis teratas"]);

        let chart = link(&shelves[0].cards[0]);
        assert_eq!(chart.target, Target::Playlist("VLOLAK5uy_n7Ig_LAUbKE6_ZeQ1pwHmJcEhwX7BekBo".to_owned()));
        assert_eq!(chart.title, "Trending 20 Indonesia");
        assert_eq!(chart.subtitle, "Tangga lagu • Tangga Lagu YouTube");
        assert_eq!(shelves[0].cards.len(), 3);

        let artist = link(&shelves[1].cards[0]);
        assert_eq!(artist.target, Target::Artist("UCrXRY_7SVVmc6TykwhRGUNQ".to_owned()));
        assert_eq!((artist.title.as_str(), artist.subtitle.as_str()), ("Denny Caknan", "7,16\u{a0}jt subscriber"));
        assert!(artist.thumbnail.as_deref().unwrap().ends_with("=w120-h120-p-l90-rj"));
        assert_eq!(link(&shelves[1].cards[2]).title, "NOAH");
    }

    #[test]
    fn reads_real_album_page() {
        let answer = real(include_str!("../../tests/data/album.json"));
        let target = Target::Album("MPREb_TwQKomxWcNC".to_owned());
        let page = parse_page(&answer, &target).unwrap();
        assert_eq!(page.target, target);
        assert_eq!(page.title, "Menari Dengan Bayangan");
        assert_eq!(page.subtitle, "Album • Hindia • 2019 • 15 lagu • 55 menit");
        let cover = page.thumbnail.as_deref().unwrap();
        assert!(cover.ends_with("=w544-h544-l90-rj"));

        // Contoh ini dipangkas menjadi tiga dari lima belas lagu.
        assert_eq!(page.songs.len(), 3);
        let first = &page.songs[0];
        assert_eq!((first.video_id.as_str(), first.title.as_str()), ("-9qV_tSpS9c", "Evakuasi"));
        assert_eq!(first.artist_line(), "Hindia");
        assert_eq!(first.artists[0].browse_id.as_deref(), Some("UCzhVLh7xVyH3MpqO_KY6SYg"));
        assert_eq!(first.duration_secs, Some(3 * 60 + 28));
        assert_eq!(page.songs[1].artist_line(), "Hindia, Natasha Udu, Kamga");
        assert_eq!(page.songs[2].duration_secs, Some(3 * 60 + 15));
        for song in &page.songs {
            let album = song.album.as_ref().unwrap();
            assert_eq!(
                (album.name.as_str(), album.browse_id.as_deref()),
                ("Menari Dengan Bayangan", Some("MPREb_TwQKomxWcNC"))
            );
            assert_eq!(song.thumbnail.as_deref(), Some(cover));
        }

        assert_eq!(titles(&page.shelves), ["Rilis untuk Anda"]);
        let other = link(&page.shelves[0].cards[0]);
        assert_eq!(other.target, Target::Album("MPREb_d42OCNs6ARd".to_owned()));
        assert_eq!((other.title.as_str(), other.subtitle.as_str()), ("Dosa, Kota, Dan Kenangan", "Album • Silampukau"));
    }

    #[test]
    fn album_rows_without_artist_take_the_album_artist() {
        let answer = real(include_str!("../../tests/data/album_single.json"));
        let page = parse_page(&answer, &Target::Album("MPREb_HqjvbBKX781".to_owned())).unwrap();
        assert_eq!(page.title, "Evaluasi");
        assert_eq!(page.subtitle, "Single • Hindia • 2019 • 1 lagu • 3 menit, 17 detik");
        assert_eq!(page.songs.len(), 1);

        let only = &page.songs[0];
        assert_eq!(only.video_id, "cWrSjCZ5AeE");
        assert_eq!(
            only.artists,
            [Named { name: "Hindia".to_owned(), browse_id: Some("UCzhVLh7xVyH3MpqO_KY6SYg".to_owned()) }]
        );
        assert_eq!(only.duration_secs, Some(3 * 60 + 17));
        assert_eq!(only.album.as_ref().unwrap().browse_id.as_deref(), Some("MPREb_HqjvbBKX781"));
        assert_eq!(only.thumbnail, page.thumbnail);
    }

    #[test]
    fn reads_real_playlist_page() {
        let answer = real(include_str!("../../tests/data/playlist.json"));
        let target = Target::Playlist("VLPLjAJbu6nTfeK_-QV-aSKmF0pCiUDAKavq".to_owned());
        let page = parse_page(&answer, &target).unwrap();
        assert_eq!(page.title, "hindia full album");
        assert_eq!(page.subtitle, "Playlist • Loud Ed • 2026 • 2,8\u{a0}jt x ditonton • 21 lagu • 1 jam, 28 menit");
        assert!(page.thumbnail.as_deref().unwrap().ends_with("=s1200"));
        assert!(page.shelves.is_empty());

        // Contoh ini dipangkas menjadi tiga dari dua puluh satu lagu.
        assert_eq!(page.songs.len(), 3);
        let first = &page.songs[0];
        assert_eq!((first.video_id.as_str(), first.title.as_str()), ("xTQvdE1oOaw", "Rumah Ke Rumah"));
        assert_eq!(first.artist_line(), "Hindia");
        let album = first.album.as_ref().unwrap();
        assert_eq!(
            (album.name.as_str(), album.browse_id.as_deref()),
            ("Menari Dengan Bayangan", Some("MPREb_TwQKomxWcNC"))
        );
        assert_eq!(first.duration_secs, Some(4 * 60 + 38));
        // Tiap lagu membawa sampulnya sendiri, bukan sampul playlist.
        assert!(first.thumbnail.as_deref().unwrap().ends_with("=w120-h120-l90-rj"));
        assert_ne!(first.thumbnail, page.songs[2].thumbnail);
        assert!(!first.explicit);
        assert_eq!(page.songs[1].artist_line(), "Hindia, Natasha Udu, Kamga");
        assert_eq!(page.songs[2].title, "Janji Palsu");
        assert!(page.songs[2].explicit);
    }

    #[test]
    fn reads_an_editable_playlist_page() {
        // Playlist milik akun sendiri: kepala halaman yang sama, dibungkus
        // kepala penyunting.
        let mut answer = real(include_str!("../../tests/data/playlist.json"));
        let sections = answer.pointer_mut(TWO_COLUMN_MAIN).and_then(Value::as_array_mut).unwrap();
        let header =
            sections.iter_mut().find(|section| section.get("musicResponsiveHeaderRenderer").is_some()).unwrap();
        let inner = header["musicResponsiveHeaderRenderer"].take();
        *header = json!({ "musicEditablePlaylistDetailHeaderRenderer": {
            "header": { "musicResponsiveHeaderRenderer": inner },
            "editHeader": { "musicPlaylistEditHeaderRenderer": {} }
        } });
        let target = Target::Playlist("VLPLjAJbu6nTfeK_-QV-aSKmF0pCiUDAKavq".to_owned());
        let page = parse_page(&answer, &target).unwrap();
        assert_eq!(page.title, "hindia full album");
        assert_eq!(page.songs.len(), 3);
    }

    #[test]
    fn reads_real_playlist_page_with_another_layout() {
        // Sebagian playlist dikirim dengan susunan lain: durasi di kolom ketiga
        // tanpa kolom tetap, dan nama pembuat hanya sebagai keterangan foto.
        // Di contoh ini nama pembuatnya diganti dengan "Pembuat Contoh".
        let answer = real(include_str!("../../tests/data/playlist_other_layout.json"));
        let target = Target::Playlist("VLPLU4GTyMETaQ5EYx3uv_4Rba5UWKjF0mNK".to_owned());
        let page = parse_page(&answer, &target).unwrap();
        assert_eq!(page.title, "Lagu Pop Indonesia 90an");
        assert_eq!(page.subtitle, "Playlist • Pembuat Contoh • 2026 • 26\u{a0}jt x ditonton • 529 lagu • 40 jam");
        assert!(page.thumbnail.as_deref().unwrap().ends_with("=s1200"));
        assert!(page.shelves.is_empty());

        // Contoh ini berisi dua lagu, satu baris abu-abu yang tidak bisa
        // diputar, dan butir lanjutan di ujung daftar. Dua yang terakhir dilewati.
        assert_eq!(page.songs.len(), 2);
        let first = &page.songs[0];
        assert_eq!((first.video_id.as_str(), first.title.as_str()), ("j6t2xk_Qemg", "Salah (Remastered 2023)"));
        assert_eq!(
            first.artists,
            [Named { name: "POTRET".to_owned(), browse_id: Some("UCc9PLpKyALZlsRe86DrLAEA".to_owned()) }]
        );
        assert_eq!(first.duration_secs, Some(3 * 60 + 41));
        assert_eq!(first.album, None);
        assert!(first.thumbnail.as_deref().unwrap().starts_with("https://i.ytimg.com/vi/j6t2xk_Qemg/hqdefault.jpg"));
        let second = &page.songs[1];
        assert_eq!((second.title.as_str(), second.artist_line()), ("Bukan Pujangga", "Base Jam".to_owned()));
        assert_eq!(second.duration_secs, Some(4 * 60 + 20));
    }

    #[test]
    fn reads_real_artist_page() {
        let answer = real(include_str!("../../tests/data/artist.json"));
        let target = Target::Artist("UCzhVLh7xVyH3MpqO_KY6SYg".to_owned());
        let page = parse_page(&answer, &target).unwrap();
        assert_eq!(page.title, "Hindia");
        assert_eq!(page.subtitle, "11,7\u{a0}jt audiens bulanan");
        assert!(page.thumbnail.as_deref().unwrap().ends_with("=w2880-h1200-p-l90-rj"));

        // Contoh ini dipangkas menjadi dua dari lima lagu teratas.
        assert_eq!(page.songs.len(), 2);
        let first = &page.songs[0];
        assert_eq!((first.video_id.as_str(), first.title.as_str()), ("Zq1Jg0H5fzc", "everything u are"));
        assert_eq!(first.artist_line(), "Hindia");
        let album = first.album.as_ref().unwrap();
        assert_eq!(
            (album.name.as_str(), album.browse_id.as_deref()),
            ("Doves, '25 on Blank Canvas", Some("MPREb_jqcy01HQhw5"))
        );
        assert_eq!(first.duration_secs, None);
        assert!(first.thumbnail.as_deref().unwrap().ends_with("=w120-h120-l90-rj"));

        // Rak lagu teratas masuk ke `songs`, dan keterangan penyanyi bukan rak.
        assert_eq!(
            titles(&page.shelves),
            ["Album", "Single & EP", "Video", "Termasuk di", "Playlist dari Hindia", "Penggemar mungkin juga suka"]
        );
        let album = link(&page.shelves[0].cards[0]);
        assert_eq!(album.target, Target::Album("MPREb_jqcy01HQhw5".to_owned()));
        assert_eq!((album.title.as_str(), album.subtitle.as_str()), ("Doves, '25 on Blank Canvas", "2025"));
        assert_eq!(link(&page.shelves[1].cards[0]).subtitle, "Single • 2026");

        let video = song(&page.shelves[2].cards[0]);
        assert_eq!((video.video_id.as_str(), video.title.as_str()), ("lB8ASupNtlw", "everything u are"));
        assert_eq!(video.artist_line(), "Hindia");

        assert_eq!(link(&page.shelves[3].cards[0]).subtitle, "Playlist • YouTube Music");
        let own = link(&page.shelves[4].cards[0]);
        assert_eq!(own.target, Target::Playlist("VLPLPwkHp6oYXKhQwMe2nZNw7xkko9KKoo2m".to_owned()));
        let similar = link(&page.shelves[5].cards[0]);
        assert_eq!(similar.target, Target::Artist("UCzP_EyHbxIc77ENSRrNNAyg".to_owned()));
        assert_eq!((similar.title.as_str(), similar.subtitle.as_str()), ("Perunggu", "7,74\u{a0}jt audiens bulanan"));
        assert!(similar.thumbnail.as_deref().unwrap().ends_with("=w544-h544-p-l90-rj"));
    }

    #[test]
    fn reads_real_channel_page() {
        // Kanal pengguna: ID-nya berawalan sama dengan penyanyi, tetapi
        // halamannya tidak punya lagu teratas dan jumlah pendengar.
        let answer = real(include_str!("../../tests/data/channel.json"));
        let page = parse_page(&answer, &Target::Artist("UCOm7KflPvUOitwUQptv-hgQ".to_owned())).unwrap();
        assert_eq!(page.title, "AMBYAR EVERYWHERE");
        assert_eq!(page.subtitle, "191\u{a0}rb subscriber");
        assert!(page.thumbnail.as_deref().unwrap().ends_with("=w2560-h1066-p-l90-rj"));
        assert!(page.songs.is_empty());

        assert_eq!(titles(&page.shelves), ["Video", "Playlist"]);
        assert_eq!(song(&page.shelves[0].cards[0]).artist_line(), "Ajeng Febria");
        // Pengunggahnya kanal ini sendiri, yang bertaut sebagai kanal pengguna.
        assert_eq!(song(&page.shelves[0].cards[1]).artist_line(), "AMBYAR EVERYWHERE");
        let playlist = link(&page.shelves[1].cards[0]);
        assert_eq!(playlist.subtitle, "Playlist • AMBYAR EVERYWHERE • 19\u{a0}rb x ditonton");
    }

    fn runs(text: &str) -> Value {
        json!({ "runs": [{ "text": text }] })
    }

    fn browse(page: &str, id: &str) -> Value {
        json!({ "browseEndpoint": {
            "browseId": id,
            "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": page } },
        } })
    }

    /// Kartu dua baris yang membuka halaman album.
    fn album_tile(id: &str, title: &str) -> Value {
        json!({ "musicTwoRowItemRenderer": {
            "title": runs(title),
            "subtitle": runs("Album"),
            "navigationEndpoint": browse("MUSIC_PAGE_TYPE_ALBUM", id),
        } })
    }

    fn carousel(title: &str, items: Vec<Value>) -> Value {
        json!({ "musicCarouselShelfRenderer": {
            "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": runs(title) } },
            "contents": items,
        } })
    }

    fn feed(sections: Vec<Value>) -> Value {
        json!({ "contents": { "singleColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": { "content": {
            "sectionListRenderer": { "contents": sections },
        } } }] } } })
    }

    #[test]
    fn shelves_that_cannot_be_shown_are_dropped() {
        let unknown_items = vec![
            // Tombol suasana hati, kartu tanpa tujuan, radio, kanal pengguna, podcast.
            json!({ "musicNavigationButtonRenderer": { "buttonText": runs("Santai") } }),
            json!({ "musicTwoRowItemRenderer": { "title": runs("Tanpa tujuan"), "subtitle": runs("x") } }),
            json!({ "musicTwoRowItemRenderer": {
                "title": runs("Radio"),
                "navigationEndpoint": { "watchPlaylistEndpoint": { "playlistId": "RDabc" } },
            } }),
            json!({ "musicTwoRowItemRenderer": {
                "title": runs("Kanal"),
                "navigationEndpoint": browse("MUSIC_PAGE_TYPE_USER_CHANNEL", "UCabc"),
            } }),
            json!({ "musicTwoRowItemRenderer": {
                "title": runs("Podcast"),
                "navigationEndpoint": browse("MUSIC_PAGE_TYPE_PODCAST_SHOW_DETAIL_PAGE", "MPSPPLabc"),
            } }),
            // Baris tanpa ID video dan tanpa halaman, dan kartu tanpa judul.
            json!({ "musicResponsiveListItemRenderer": { "flexColumns": [] } }),
            json!({ "musicTwoRowItemRenderer": { "navigationEndpoint": browse("MUSIC_PAGE_TYPE_ALBUM", "MPREb_x") } }),
            json!({ "jenisBaru": {} }),
        ];
        let mut mixed = unknown_items.clone();
        mixed.insert(3, album_tile("MPREb_a", "Satu-satunya"));

        let answer = feed(vec![
            carousel("Semua tak dikenal", unknown_items),
            carousel("Kosong", Vec::new()),
            carousel("", vec![album_tile("MPREb_b", "Rak tanpa judul")]),
            json!({ "musicTastebuilderShelfRenderer": { "primaryText": runs("Pilih artis") } }),
            json!({ "musicShelfRenderer": { "title": runs("Daftar kosong"), "contents": [] } }),
            json!({ "gridRenderer": { "items": [album_tile("MPREb_c", "Di dalam kisi")] } }),
            json!("bukan objek"),
            carousel("Campuran", mixed),
        ]);
        let shelves = parse_feed(&answer);
        assert_eq!(titles(&shelves), ["Campuran"]);
        assert_eq!(shelves[0].cards.len(), 1);
        assert_eq!(link(&shelves[0].cards[0]).title, "Satu-satunya");
    }

    #[test]
    fn shelves_are_cut_at_twenty_cards() {
        let tiles = (0..25).map(|index| album_tile(&format!("MPREb_{index}"), &format!("Album {index}"))).collect();
        let shelves = parse_feed(&feed(vec![carousel("Panjang", tiles)]));
        assert_eq!(shelves[0].cards.len(), MAX_CARDS);
        assert_eq!(link(&shelves[0].cards[19]).title, "Album 19");
    }

    #[test]
    fn unknown_feed_gives_no_shelves() {
        for answer in [json!({}), json!(null), json!({ "contents": { "singleColumnBrowseResultsRenderer": {} } })] {
            assert!(parse_feed(&answer).is_empty());
            assert_eq!(next_continuation(&answer), None);
        }
    }

    fn video_tile(subtitle: Value) -> Value {
        json!({
            "title": runs("Judul"),
            "subtitle": { "runs": subtitle },
            "navigationEndpoint": { "watchEndpoint": { "videoId": "abcdefghijk" } },
        })
    }

    #[test]
    fn artist_of_a_video_card() {
        let artist =
            |name: &str, id: &str| json!({ "text": name, "navigationEndpoint": browse("MUSIC_PAGE_TYPE_ARTIST", id) });

        // Bagian pertama yang bertaut, walaupun didahului keterangan jenis.
        let labelled = video_tile(json!([
            { "text": "Lagu" }, { "text": " • " }, artist("Satu", "UC1"), { "text": " & " }, artist("Dua", "UC2"),
        ]));
        assert_eq!(tile_song(&labelled).unwrap().artist_line(), "Satu, Dua");

        // Tidak ada yang bertaut: bagian pertama.
        let plain = video_tile(json!([{ "text": "Seseorang" }, { "text": " • " }, { "text": "1 jt x ditonton" }]));
        let song = tile_song(&plain).unwrap();
        assert_eq!(song.artist_line(), "Seseorang");
        assert_eq!(song.artists[0].browse_id, None);
        assert_eq!((song.thumbnail.as_ref(), song.explicit), (None, false));

        // Tanpa baris kedua, tanpa judul, tanpa ID video.
        assert!(tile_song(&video_tile(json!([]))).unwrap().artists.is_empty());
        let mut untitled = video_tile(json!([]));
        untitled["title"] = json!({});
        assert_eq!(tile_song(&untitled), None);
        assert_eq!(tile_song(&json!({ "title": runs("Judul") })), None);

        let mut explicit = video_tile(json!([]));
        explicit["subtitleBadges"] =
            json!([{ "musicInlineBadgeRenderer": { "icon": { "iconType": "MUSIC_EXPLICIT_BADGE" } } }]);
        assert!(tile_song(&explicit).unwrap().explicit);
    }

    fn shelf(title: &str) -> Shelf {
        let card = Card::Link(Link {
            target: Target::Album("MPREb_x".to_owned()),
            title: title.to_owned(),
            subtitle: String::new(),
            thumbnail: None,
        });
        Shelf { title: title.to_owned(), cards: vec![card] }
    }

    #[test]
    fn home_shelves_take_turns() {
        let sources = || {
            vec![
                vec![shelf("a1"), shelf("a2"), shelf("a3"), shelf("a4")],
                vec![shelf("b1"), shelf("a2"), shelf("b2")],
                Vec::new(),
                vec![shelf("c1")],
            ]
        };
        // "a2" dari sumber kedua kembar, jadi gilirannya diisi "b2".
        let all = arrange(sources(), 10);
        assert_eq!(titles(&all), ["a1", "b1", "c1", "a2", "b2", "a3", "a4"]);
        assert_eq!(titles(&arrange(sources(), 4)), ["a1", "b1", "c1", "a2"]);
        assert_eq!(titles(&arrange(sources(), 2)), ["a1", "b1"]);
        assert!(arrange(sources(), 0).is_empty());
        assert!(arrange(Vec::new(), 10).is_empty());
        assert!(arrange(vec![Vec::new(), Vec::new()], 10).is_empty());
    }

    fn parse_error(answer: &Value, target: &Target) -> String {
        match parse_page(answer, target) {
            Err(Error::Parse(message)) => message,
            other => panic!("seharusnya galat bentuk, bukan {other:?}"),
        }
    }

    #[test]
    fn unknown_page_shapes_are_errors() {
        let album = Target::Album("MPREb_x".to_owned());
        let playlist = Target::Playlist("VLx".to_owned());
        let artist = Target::Artist("UCx".to_owned());

        for answer in [json!(null), json!([]), json!({ "contents": { "twoColumnBrowseResultsRenderer": {} } })] {
            assert_eq!(parse_error(&answer, &album), "bentuk halaman album tidak dikenal");
            assert_eq!(parse_error(&answer, &playlist), "bentuk halaman playlist tidak dikenal");
            assert_eq!(parse_error(&answer, &artist), "bentuk halaman penyanyi tidak dikenal");
        }

        // Begini jawaban YouTube untuk ID yang tidak ada: tanpa isi dan tanpa kepala halaman.
        for answer in [json!({ "microformat": { "microformatDataRenderer": { "noindex": true } } }), json!({})] {
            assert_eq!(parse_error(&answer, &album), "halaman album tidak ditemukan");
            assert_eq!(parse_error(&answer, &playlist), "halaman playlist tidak ditemukan");
            assert_eq!(parse_error(&answer, &artist), "halaman penyanyi tidak ditemukan");
        }

        // Halaman penyanyi yang dibaca sebagai album, dan sebaliknya.
        let artist_answer = real(include_str!("../../tests/data/artist.json"));
        assert_eq!(parse_error(&artist_answer, &album), "bentuk halaman album tidak dikenal");
        let album_answer = real(include_str!("../../tests/data/album.json"));
        assert_eq!(parse_error(&album_answer, &artist), "bentuk halaman penyanyi tidak dikenal");

        // Kepala halaman tanpa judul.
        let untitled = json!({ "header": { "musicImmersiveHeaderRenderer": { "title": { "runs": [] } } } });
        assert_eq!(parse_error(&untitled, &artist), "bentuk halaman penyanyi tidak dikenal");
    }

    fn listing(header: Value, sections: Value) -> Value {
        json!({ "contents": { "twoColumnBrowseResultsRenderer": {
            "tabs": [{ "tabRenderer": { "content": { "sectionListRenderer": { "contents": [
                { "musicResponsiveHeaderRenderer": header },
            ] } } } }],
            "secondaryContents": { "sectionListRenderer": { "contents": sections } },
        } } })
    }

    #[test]
    fn known_pages_without_songs_are_fine() {
        // Playlist kosong: kepala halaman ada, daftar lagunya tidak ada.
        let playlist = Target::Playlist("VLx".to_owned());
        let page = parse_page(&listing(json!({ "title": runs("Kosong") }), json!([])), &playlist).unwrap();
        assert_eq!((page.title.as_str(), page.subtitle.as_str()), ("Kosong", ""));
        assert_eq!(page.thumbnail, None);
        assert!(page.songs.is_empty() && page.shelves.is_empty());

        // Baris yang tidak bisa diputar (tanpa ID video) dilewati, sisanya tetap terbaca.
        let rows = json!([{ "musicPlaylistShelfRenderer": { "contents": [
            { "musicResponsiveListItemRenderer": { "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": runs("Tidak tersedia") } },
            ] } },
            { "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "abcdefghijk" },
                "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": runs("Ada") } }],
            } },
            { "continuationItemRenderer": {} },
        ] } }]);
        let header = json!({ "title": runs("Campur"), "secondSubtitle": runs("2 lagu") });
        let page = parse_page(&listing(header, rows), &playlist).unwrap();
        assert_eq!(page.subtitle, "2 lagu");
        assert_eq!(page.songs.len(), 1);
        assert_eq!(page.songs[0].title, "Ada");
        // Lagu playlist tidak diberi album dan sampul playlist.
        assert_eq!((page.songs[0].album.as_ref(), page.songs[0].thumbnail.as_ref()), (None, None));

        // Penyanyi tanpa isi, dan kanal yang hanya punya foto persegi.
        let artist = Target::Artist("UCx".to_owned());
        let bare = json!({ "header": { "musicVisualHeaderRenderer": {
            "title": runs("Kanal kecil"),
            "foregroundThumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://yt3.googleusercontent.com/a=w544", "width": 544, "height": 544 },
            ] } } },
        } } });
        let page = parse_page(&bare, &artist).unwrap();
        assert_eq!((page.title.as_str(), page.subtitle.as_str()), ("Kanal kecil", ""));
        assert_eq!(page.thumbnail.as_deref(), Some("https://yt3.googleusercontent.com/a=w544"));
        assert!(page.songs.is_empty() && page.shelves.is_empty());
    }

    #[test]
    fn page_subtitle_is_built_from_what_exists() {
        let album = Target::Album("MPREb_x".to_owned());
        let subtitle = |header: Value| parse_page(&listing(header, json!([])), &album).unwrap().subtitle;

        // Pemilik ditaruh sesudah jenis, seperti di hasil pencarian.
        assert_eq!(
            subtitle(json!({
                "title": runs("Judul"),
                "subtitle": { "runs": [{ "text": "EP" }, { "text": " • " }, { "text": "2020" }] },
                "straplineTextOne": { "runs": [{ "text": "Satu" }, { "text": " & " }, { "text": "Dua" }] },
                "secondSubtitle": runs("4 lagu • 12 menit"),
            })),
            "EP • Satu & Dua • 2020 • 4 lagu • 12 menit"
        );
        assert_eq!(subtitle(json!({ "title": runs("Judul"), "straplineTextOne": runs("Satu") })), "Satu");
        assert_eq!(subtitle(json!({ "title": runs("Judul"), "subtitle": runs("Album") })), "Album");

        // Pemilik playlist ada di tempat lain, dan nama penyanyi di kepala halaman playlist tidak dipakai.
        let playlist = Target::Playlist("VLx".to_owned());
        let header = json!({
            "title": runs("Judul"),
            "subtitle": runs("Playlist • 2026"),
            "straplineTextOne": runs("Bukan pemilik"),
            "facepile": { "avatarStackViewModel": { "text": { "content": "YouTube Music" } } },
            "secondSubtitle": runs("25 lagu"),
        });
        let page = parse_page(&listing(header, json!([])), &playlist).unwrap();
        assert_eq!(page.subtitle, "Playlist • YouTube Music • 2026 • 25 lagu");

        // Tanpa teks di samping foto, nama pembuat dibaca dari keterangan fotonya.
        let owner = |stack: Value| {
            let header = json!({
                "title": runs("Judul"),
                "subtitle": runs("Playlist • 2026"),
                "facepile": { "avatarStackViewModel": stack },
            });
            parse_page(&listing(header, json!([])), &playlist).unwrap().subtitle
        };
        let label = |name: &str| json!({ "accessibilityContext": { "label": name } });
        assert_eq!(
            owner(json!({ "decoratedText": { "content": " " }, "rendererContext": label("Seseorang") })),
            "Playlist • Seseorang • 2026"
        );
        // Teks yang ada didahulukan, dan teks kosong tidak dianggap nama.
        assert_eq!(
            owner(json!({ "text": { "content": "Teksnya" }, "rendererContext": label("Keterangannya") })),
            "Playlist • Teksnya • 2026"
        );
        assert_eq!(
            owner(json!({ "text": { "content": " " }, "rendererContext": label("Keterangannya") })),
            "Playlist • Keterangannya • 2026"
        );
        assert_eq!(owner(json!({ "decoratedText": { "content": " " } })), "Playlist • 2026");
    }
}
