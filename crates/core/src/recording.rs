//! Mengenali rekaman album dari lagu yang berupa video musik.
//!
//! Untuk lagu yang punya video musik resmi, playlist YouTube Music memuat
//! videonya. Gambarnya cuplikan video, dan isinya bisa jauh lebih panjang
//! daripada lagunya karena ada adegan pembuka. Rekaman albumnya butir lain,
//! dan YouTube tidak menyebut pasangannya kepada pendengar tanpa akun. Jadi
//! rekaman itu dicari dengan judul dan penyanyinya, lalu yang diambil hanya
//! yang judul dan penyanyinya sama.

use crate::images;
use crate::model::Song;

/// Kata yang menandai versi lain sebuah lagu. Keterangan yang memuatnya bagian
/// dari judul: versi konser bukan rekaman yang sama.
const VERSIONS: [&str; 32] = [
    "live",
    "remix",
    "mix",
    "acoustic",
    "akustik",
    "cover",
    "version",
    "versi",
    "session",
    "sessions",
    "performance",
    "dance",
    "practice",
    "karaoke",
    "instrumental",
    "demo",
    "sped",
    "slowed",
    "reverb",
    "edit",
    "unplugged",
    "concert",
    "konser",
    "tour",
    "teaser",
    "trailer",
    "piano",
    "orchestra",
    "medley",
    "mashup",
    "part",
    "pt",
];

/// Kata yang menandai keterangan tentang videonya atau mutunya.
const ABOUT_VIDEO: [&str; 16] = [
    "official",
    "resmi",
    "video",
    "mv",
    "visualizer",
    "visualiser",
    "lyric",
    "lyrics",
    "lirik",
    "audio",
    "clip",
    "hd",
    "hq",
    "4k",
    "remaster",
    "remastered",
];

/// Kata pertama keterangan tentang penyanyi tamu, produser, atau filmnya.
const GUESTS: [&str; 7] = ["feat", "ft", "featuring", "with", "bersama", "prod", "from"];

/// Kata lain di keterangan seperti "Official Music Video".
const LABEL: [&str; 2] = ["music", "musik"];
/// Kata di antara nama-nama penyanyi.
const JOINERS: [&str; 6] = ["dan", "and", "x", "feat", "ft", "with"];

/// Lagu yang gambarnya cuplikan video, jadi rekaman albumnya perlu dicari.
pub fn is_video(song: &Song) -> bool {
    song.thumbnail.as_deref().is_some_and(images::is_video_picture)
}

/// Kata kunci untuk mencari rekaman album `song`. `None` kalau judul atau
/// penyanyinya tidak diketahui.
pub(crate) fn query(song: &Song) -> Option<String> {
    let title = plain_title(song);
    let artist = song.artists.first()?.name.trim();
    (!key(&title).is_empty() && !artist.is_empty()).then(|| format!("{title} {artist}"))
}

/// Rekaman album `song` di antara lagu-lagu hasil pencarian `found`.
pub(crate) fn pick(song: &Song, found: Vec<Song>) -> Option<Song> {
    let title = key(&plain_title(song));
    if title.is_empty() {
        return None;
    }
    let same = |other: &Song| {
        other.thumbnail.is_some()
            && !is_video(other)
            && key(&plain_title(other)) == title
            && other.artists.iter().any(|artist| is_by(song, &artist.name))
    };
    found.into_iter().find(same)
}

fn is_by(song: &Song, artist: &str) -> bool {
    let name = key(artist);
    !name.is_empty() && song.artists.iter().any(|other| key(&other.name) == name)
}

/// Judul tanpa keterangan videonya, penyanyi tamu, dan nama penyanyinya di
/// depan, misalnya "Tulus - Hati-Hati di Jalan (Official Lyric Video)" menjadi
/// "Hati-Hati di Jalan". Keterangan versi, misalnya "(Live)", tetap ada.
pub fn plain_title(song: &Song) -> String {
    let title = without_asides(&song.title);
    let names: Vec<String> = song.artists.iter().flat_map(|artist| words(&artist.name)).collect();
    let is_artist = |part: &str| {
        let words = words(part);
        !words.is_empty() && words.iter().all(|word| names.contains(word) || JOINERS.contains(&word.as_str()))
    };
    let parts: Vec<&str> = title.split(" | ").flat_map(|part| part.split(" - ")).map(str::trim).collect();
    let parts = keep_some(keep_some(parts, |part| !is_artist(part)), |part| !is_label(part));
    let title = without_trailing(&parts.join(" - "));
    if key(&title).is_empty() { song.title.trim().to_owned() } else { title }
}

/// Bagian-bagian judul yang memenuhi syarat, atau semuanya kalau tidak ada
/// satu pun: lagu bisa berjudul nama penyanyinya.
fn keep_some(parts: Vec<&str>, keep: impl Fn(&str) -> bool) -> Vec<&str> {
    let kept: Vec<&str> = parts.iter().copied().filter(|part| keep(part)).collect();
    if kept.is_empty() { parts } else { kept }
}

/// Membuang keterangan di dalam kurung yang bukan bagian dari judul.
fn without_asides(title: &str) -> String {
    let mut kept = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[', '\u{3010}', '\u{FF08}']) {
        let bracket = rest[open..].chars().next().unwrap_or('(');
        let close = match bracket {
            '[' => ']',
            '\u{3010}' => '\u{3011}',
            '\u{FF08}' => '\u{FF09}',
            _ => ')',
        };
        let Some(length) = rest[open..].find(close) else { break };
        let end = open + length + close.len_utf8();
        let inside = &rest[open + bracket.len_utf8()..open + length];
        kept.push_str(&rest[..open]);
        if !is_aside(inside) {
            kept.push_str(&rest[open..end]);
        }
        rest = &rest[end..];
    }
    kept.push_str(rest);
    tidy(&kept)
}

/// Membuang penyanyi tamu dan "Official Video" di akhir judul yang ditulis
/// tanpa kurung.
fn without_trailing(title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    let start_of = |list: &[&str]| {
        let found = words.iter().skip(1).position(|word| list.contains(&key(word).as_str()));
        found.map_or(words.len(), |index| index + 1)
    };
    let guest = start_of(&GUESTS[..3]);
    let label = start_of(&["official"]);
    let label = if label + 1 < guest && is_label(&words[label..guest].join(" ")) { label } else { guest };
    words[..label].join(" ").trim_end_matches([' ', '-', '|']).to_owned()
}

/// Tulisan yang seluruhnya keterangan video, misalnya "Official Music Video".
fn is_label(text: &str) -> bool {
    let words = words(text);
    let known = |word: &String| ABOUT_VIDEO.contains(&word.as_str()) || LABEL.contains(&word.as_str());
    !words.is_empty() && words.iter().all(known)
}

/// Isi kurung yang tidak mengubah lagunya: keterangan videonya, penyanyi
/// tamunya, atau film asalnya.
fn is_aside(inside: &str) -> bool {
    let words = words(inside);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let Some(first) = words.first() else { return true };
    !has(&VERSIONS) && (GUESTS.contains(&first.as_str()) || has(&ABOUT_VIDEO) || words == ["m", "v"])
}

/// Kata-kata di `text`, dengan huruf kecil dan tanpa tanda baca.
fn words(text: &str) -> Vec<String> {
    text.split(|letter: char| !letter.is_alphanumeric()).map(key).filter(|word| !word.is_empty()).collect()
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Huruf dan angkanya saja, untuk membandingkan dua tulisan yang beda tanda
/// baca dan besar kecil hurufnya.
fn key(text: &str) -> String {
    text.chars().filter(|letter| letter.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Named;

    const STILL: &str = "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?sqp=x";
    const COVER: &str = "https://lh3.googleusercontent.com/sampul=w120-h120-l90-rj";

    fn song(title: &str, artists: &[&str], picture: &str) -> Song {
        let named = |name: &&str| Named { name: (*name).to_owned(), browse_id: None };
        Song {
            video_id: title.to_owned(),
            title: title.to_owned(),
            artists: artists.iter().map(named).collect(),
            album: None,
            duration_secs: None,
            thumbnail: Some(picture.to_owned()),
            explicit: false,
        }
    }

    fn plain(title: &str) -> String {
        plain_title(&song(title, &["Rara Samudra", "Bagas"], STILL))
    }

    #[test]
    fn titles_lose_what_is_not_the_title() {
        for title in [
            "Kota Hujan",
            "Kota Hujan (Official Video)",
            "Kota Hujan (official music video)",
            "Kota Hujan [Official MV]",
            "Kota Hujan [M/V]",
            "Kota Hujan (Lyric Video) [HD]",
            "Kota Hujan (feat. Bagas)",
            "Kota Hujan (From \u{201C}Film Rekaan\u{201D})",
            "Kota Hujan (Official Video) (Remastered 2011)",
            "Kota Hujan feat. Bagas",
            "Kota Hujan ft. Bagas (Official Audio)",
            "Kota Hujan Official Music Video",
            "Kota Hujan - Official Music Video",
            "Kota Hujan | Official Lyric Video",
            "Rara Samudra - Kota Hujan (Official Video)",
            "RARA SAMUDRA - Kota Hujan | Official Video",
            "Kota Hujan \u{3010}Official Video\u{3011}",
            "Rara Samudra, Bagas - Kota Hujan (Official Video)",
            "Bagas x Rara Samudra | Kota Hujan | MV",
        ] {
            assert_eq!(plain(title), "Kota Hujan", "{title}");
        }
    }

    #[test]
    fn other_versions_keep_their_name() {
        for title in [
            "Kota Hujan (Live at Jakarta)",
            "Kota Hujan (Official Live Video)",
            "Kota Hujan (Acoustic Version)",
            "Kota Hujan (Sped Up)",
            "Kota Hujan (Performance Video)",
            "Kota Hujan (2016)",
            "Kota Hujan (Bagian Dua)",
        ] {
            assert_eq!(plain(title), title);
        }
        // Judul yang kebetulan memuat kata-kata itu tidak ikut terpotong.
        assert_eq!(plain("Official"), "Official");
        assert_eq!(plain("Video Games"), "Video Games");
        assert_eq!(plain("With You"), "With You");
        assert_eq!(plain("Lyrics"), "Lyrics");
        assert_eq!(plain("Tanya - Jawab"), "Tanya - Jawab");
        assert_eq!(plain("Rara Samudra - Video Games"), "Video Games");
        assert_eq!(plain("With You - Official Video"), "With You");
        // Lagu berjudul nama penyanyinya, dan kurung yang tidak ditutup.
        assert_eq!(plain("Bagas"), "Bagas");
        assert_eq!(plain("Kota Hujan (Official"), "Kota Hujan (Official");
        assert_eq!(plain("(Official Video)"), "(Official Video)");
    }

    #[test]
    fn the_album_recording_has_the_same_title_and_artist() {
        let video = song("Kota Hujan (Official Video)", &["Rara Samudra", "Bagas"], STILL);
        assert_eq!(query(&video).unwrap(), "Kota Hujan Rara Samudra");
        let found = vec![
            song("Kota Hujan (Workout Mix)", &["Rara Samudra"], COVER),
            song("Kota Hujan", &["Penyanyi Lain"], COVER),
            song("Kota Hujan", &["Rara Samudra"], STILL),
            song("KOTA HUJAN! (feat. Bagas)", &["rara samudra"], COVER),
            song("Kota Hujan", &["Rara Samudra"], COVER),
        ];
        assert_eq!(pick(&video, found).unwrap().title, "KOTA HUJAN! (feat. Bagas)");

        let live = song("Kota Hujan (Live)", &["Rara Samudra"], STILL);
        assert_eq!(pick(&live, vec![song("Kota Hujan", &["Rara Samudra"], COVER)]), None);
        assert_eq!(pick(&video, Vec::new()), None);
        assert_eq!(query(&song("Kota Hujan", &[], STILL)), None);
        assert_eq!(query(&song("\u{2026}!", &["Rara Samudra"], STILL)), None);
    }

    #[test]
    fn videos_are_known_by_their_picture() {
        assert!(is_video(&song("a", &[], STILL)));
        assert!(!is_video(&song("a", &[], COVER)));
        assert!(!is_video(&Song { thumbnail: None, ..song("a", &[], COVER) }));
    }
}
