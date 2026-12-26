//! Audio HLS dari YouTube: lagu dikirim sebagai daftar segmen pendek.
//!
//! Jawaban `player` untuk klien visionOS membawa alamat daftar HLS selain
//! alamat berkas utuh. Pada sebagian sesi, server menolak berkas utuh setelah
//! sekitar 1 MiB, tetapi segmen HLS-nya tetap dilayani. Audio HLS YouTube
//! berbentuk "packed audio" Apple: tiap segmen diawali tanda ID3 berisi waktu,
//! lalu bingkai AAC berformat ADTS.
//!
//! Modul ini membaca daftarnya. Di desktop, `reader` mengunduh segmennya dan
//! menyambungnya menjadi satu aliran untuk symphonia. Di Android, pemutar
//! Android memutar daftar audionya sendiri.

#[cfg(feature = "playback")]
mod reader;

use std::io::Read;
use std::time::Duration;

use ureq::Agent;

use crate::error::{Error, Result};

#[cfg(feature = "playback")]
pub use reader::{HlsReader, Opened, open};

/// Batas menunggu jawaban dan isinya untuk satu permintaan HLS.
pub(crate) const RESPONSE_TIMEOUT: Duration = Duration::from_secs(8);
pub(crate) const BODY_TIMEOUT: Duration = Duration::from_secs(15);
/// Daftar yang lebih besar dari ini ditolak.
pub(crate) const MAX_PLAYLIST: u64 = 2 * 1024 * 1024;

/// itag audio AAC-LC dalam daftar HLS, kembaran itag 140 berkas utuh. itag 233
/// (HE-AAC) tidak bisa didekode symphonia.
const AUDIO_ITAG: &str = "234";

/// Satu segmen dari daftar HLS.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub url: String,
    /// Panjangnya menurut daftar, dalam detik.
    pub seconds: f64,
}

/// Alamat daftar audio AAC (itag 234) dari daftar utama HLS di `base`.
pub fn audio_playlist(master: &str, base: &str) -> Option<String> {
    master.lines().map(str::trim).find_map(|line| {
        let uri = match line.strip_prefix("#EXT-X-MEDIA:") {
            Some(attributes) => attribute(attributes, "URI")?,
            None if !line.is_empty() && !line.starts_with('#') => line.to_owned(),
            None => return None,
        };
        has_itag(&uri, AUDIO_ITAG).then(|| resolve(base, &uri))
    })
}

/// Segmen-segmen daftar media HLS di `base`, berurutan. Daftar berbentuk lain
/// (dengan segmen awal `#EXT-X-MAP` atau potongan byte) tidak dikenali dan
/// menghasilkan daftar kosong.
pub fn segments(media: &str, base: &str) -> Vec<Segment> {
    if media.contains("#EXT-X-MAP") || media.contains("#EXT-X-BYTERANGE") {
        return Vec::new();
    }
    let mut seconds = None;
    let mut list = Vec::new();
    for line in media.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            seconds = rest.split(',').next().and_then(|value| value.trim().parse::<f64>().ok());
        } else if !line.is_empty() && !line.starts_with('#') {
            list.push(Segment { url: resolve(base, line), seconds: seconds.take().unwrap_or(0.0).max(0.0) });
        }
    }
    list
}

/// Isi segmen tanpa tanda ID3 di depannya. Tanda yang rusak membuat isinya
/// dianggap kosong.
pub fn strip_id3(segment: &[u8]) -> &[u8] {
    let mut rest = segment;
    while rest.len() >= 10 && &rest[..3] == b"ID3" {
        let size = rest[6..10].iter().fold(0usize, |total, byte| (total << 7) | usize::from(byte & 0x7F));
        let footer = if rest[5] & 0x10 != 0 { 10 } else { 0 };
        let Some(rest_after) = rest.get(10 + size + footer..) else { return &[] };
        rest = rest_after;
    }
    rest
}

/// Benar kalau `data` diawali kata penyelaras bingkai ADTS.
#[cfg_attr(not(feature = "playback"), allow(dead_code))]
pub(crate) fn starts_with_adts(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0xFF && data[1] & 0xF0 == 0xF0
}

/// Nilai `name` dari daftar atribut HLS seperti `TYPE=AUDIO,URI="..."`.
fn attribute(list: &str, name: &str) -> Option<String> {
    let mut rest = list;
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let (value, tail) = quoted.split_once('"')?;
                (value, tail.strip_prefix(',').unwrap_or(tail))
            }
            None => after.split_once(',').unwrap_or((after, "")),
        };
        if key.trim() == name {
            return Some(value.to_owned());
        }
        rest = next;
    }
    None
}

/// Benar kalau alamat `uri` meminta itag `itag`, baik di jalurnya
/// (`/itag/234/`) maupun di kuerinya (`itag=234`).
fn has_itag(uri: &str, itag: &str) -> bool {
    let path = format!("/itag/{itag}");
    let query = format!("itag={itag}");
    uri.match_indices(&path).any(|(at, found)| matches!(uri[at + found.len()..].chars().next(), None | Some('/')))
        || uri.match_indices(&query).any(|(at, found)| {
            matches!(uri[..at].chars().last(), Some('?') | Some('&'))
                && matches!(uri[at + found.len()..].chars().next(), None | Some('&'))
        })
}

/// Alamat lengkap untuk `uri` yang tertulis di daftar di alamat `base`.
fn resolve(base: &str, uri: &str) -> String {
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return uri.to_owned();
    }
    let origin_end =
        base.find("://").map(|scheme| scheme + 3).and_then(|from| base[from..].find('/').map(|at| from + at));
    match (uri.strip_prefix('/'), origin_end) {
        (Some(path), Some(end)) => format!("{}/{path}", &base[..end]),
        _ => {
            let folder = base.split('?').next().unwrap_or(base);
            let folder = folder.rsplit_once('/').map_or(folder, |(folder, _)| folder);
            format!("{folder}/{uri}")
        }
    }
}

/// Permintaan tanpa isi ke server daftar HLS YouTube, untuk membuka
/// sambungannya saja.
const CONNECT: &str = "https://manifest.googlevideo.com/generate_204";

/// Menyambung ke server daftar HLS. Sambungannya disimpan `agent` untuk dipakai
/// lagi.
pub fn connect(agent: &Agent) {
    let _ = agent.get(CONNECT).call();
}

/// Alamat daftar audio AAC (itag 234) dari daftar utama HLS di `manifest`.
/// Daftar utama diambil dengan User-Agent `user_agent`, yang juga harus
/// dipakai untuk mengambil daftar audio dan segmennya.
pub fn audio_playlist_url(agent: &Agent, manifest: &str, user_agent: &str) -> Result<String> {
    let master = fetch(agent, manifest, user_agent, MAX_PLAYLIST, "daftar HLS")?;
    let master = String::from_utf8(master).map_err(|_| Error::Parse("daftar HLS bukan teks".to_owned()))?;
    audio_playlist(&master, manifest).ok_or_else(|| Error::Parse("daftar HLS tidak memuat audio AAC".to_owned()))
}

/// Mengambil `url` dengan User-Agent `user_agent`, paling besar `limit` byte.
pub(crate) fn fetch(agent: &Agent, url: &str, user_agent: &str, limit: u64, what: &'static str) -> Result<Vec<u8>> {
    let mut response = agent
        .get(url)
        .config()
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .timeout_recv_body(Some(BODY_TIMEOUT))
        .build()
        .header("User-Agent", user_agent)
        .call()?;
    let code = response.status().as_u16();
    if code != 200 {
        return Err(Error::Status { code, what });
    }
    let mut bytes = Vec::new();
    response.body_mut().as_reader().take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Parse(format!("{what} terlalu besar")));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://manifest.contoh.test/api/manifest/hls_variant/id/abc/file/index.m3u8";

    #[test]
    fn picks_the_aac_audio_playlist() {
        let master = "#EXTM3U\n\
            #EXT-X-MEDIA:URI=\"https://manifest.contoh.test/hls_playlist/itag/233/file/index.m3u8\",TYPE=AUDIO,GROUP-ID=\"233\",NAME=\"Default\"\n\
            #EXT-X-MEDIA:URI=\"https://manifest.contoh.test/hls_playlist/itag/234/file/index.m3u8\",TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"Default, kualitas\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=300000,CODECS=\"mp4a.40.2,avc1.4d400c\",AUDIO=\"234\"\n\
            https://manifest.contoh.test/hls_playlist/itag/160/file/index.m3u8\n";
        assert_eq!(
            audio_playlist(master, BASE).as_deref(),
            Some("https://manifest.contoh.test/hls_playlist/itag/234/file/index.m3u8")
        );
        // itag 2340 bukan itag 234.
        assert_eq!(audio_playlist("#EXTM3U\nhttps://contoh.test/itag/2340/index.m3u8\n", BASE), None);
        // Alamat relatif dan itag di kueri.
        assert_eq!(
            audio_playlist("#EXTM3U\n/hls_playlist/a.m3u8?itag=234&x=1\n", BASE).as_deref(),
            Some("https://manifest.contoh.test/hls_playlist/a.m3u8?itag=234&x=1")
        );
    }

    #[test]
    fn reads_segments_with_their_lengths() {
        let media = "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:5.0,\nhttps://rr.contoh.test/sq/0/file/seg.ts\n\
            #EXTINF:4.5,\nseg-1.ts\n#EXT-X-ENDLIST\n";
        let list = segments(media, "https://rr.contoh.test/dir/index.m3u8?x=1");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], Segment { url: "https://rr.contoh.test/sq/0/file/seg.ts".to_owned(), seconds: 5.0 });
        assert_eq!(list[1].url, "https://rr.contoh.test/dir/seg-1.ts");
        assert!((list[1].seconds - 4.5).abs() < 1e-9);
        // Bentuk lain tidak dikenali.
        assert!(segments("#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:5,\na.m4s\n", BASE).is_empty());
    }

    #[test]
    fn strips_id3_tags() {
        let frame = [0xFF, 0xF1, 0x50, 0x80, 0x01, 0x3F, 0xFC, 0xDE];
        // Tanda ID3 dengan isi 5 byte (ukuran syncsafe), lalu satu bingkai.
        let mut segment = b"ID3\x04\x00\x00\x00\x00\x00\x05".to_vec();
        segment.extend_from_slice(b"isi..");
        segment.extend_from_slice(&frame);
        assert_eq!(strip_id3(&segment), &frame);
        assert!(starts_with_adts(strip_id3(&segment)));
        // Tanpa tanda: apa adanya. Tanda yang ukurannya melewati isi: kosong.
        assert_eq!(strip_id3(&frame), &frame);
        assert!(strip_id3(b"ID3\x04\x00\x00\x00\x00\x7F\x7F").is_empty());
        assert!(!starts_with_adts(b"ID3"));
    }

    #[test]
    fn attributes_with_quotes_and_commas() {
        let list = "TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"Default, kualitas\",URI=\"https://a.test/x,y\"";
        assert_eq!(attribute(list, "NAME").as_deref(), Some("Default, kualitas"));
        assert_eq!(attribute(list, "URI").as_deref(), Some("https://a.test/x,y"));
        assert_eq!(attribute(list, "TYPE").as_deref(), Some("AUDIO"));
        assert_eq!(attribute(list, "BANDWIDTH"), None);
    }
}
