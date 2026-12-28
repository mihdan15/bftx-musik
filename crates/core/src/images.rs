//! Sampul album dan foto dari server gambar YouTube.

use std::io::Read;

use ureq::Agent;

use crate::error::{Error, Result};
use crate::http::UA_WEB;
use crate::model::is_video_id;

/// Batas ukuran satu gambar. Sampul 544 piksel sekitar 60 KB, jadi batas ini
/// hanya menahan jawaban yang salah.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Server gambar yang boleh dihubungi. Alamat gambar datang dari jawaban
/// YouTube, dan program ini tidak mengambil alamat lain atas dasar jawaban itu.
const HOSTS: [&str; 3] = ["googleusercontent.com", "ggpht.com", "ytimg.com"];

/// Sisi gambar paling besar yang diminta dari server.
const MAX_SIDE: u32 = 2048;

/// Gambar video yang disebut YouTube selebar 400x225. Untuk permintaan sampai
/// sebesar ini gambar itu masih cukup, di atasnya dipakai yang 1280x720.
const SMALL_VIDEO_PICTURE: u32 = 384;

/// Alamat gambar yang sama, dengan lebar dan tinggi paling besar `pixels`.
///
/// Server gambar Google menerima ukuran di ujung alamat, misalnya
/// `=w120-h120-l90-rj`. Alamat yang bentuknya lain dikembalikan apa adanya,
/// termasuk gambar video dari `i.ytimg.com`, yang ukurannya sudah tetap.
pub fn sized(url: &str, pixels: u32) -> String {
    let pixels = pixels.clamp(1, MAX_SIDE);
    rewrite(url, |_, _| pixels)
}

/// Alamat gambar yang sama, dengan sisi terpendek `pixels`. Dipakai untuk
/// gambar yang akan dipotong menjadi persegi: foto penyanyi yang melebar tetap
/// tajam di sisi pendeknya.
pub fn covering(url: &str, pixels: u32) -> String {
    let pixels = pixels.clamp(1, MAX_SIDE);
    let (mut width, mut height) = (0, 0);
    rewrite(url, |side, value| {
        match side {
            "w" => width = value,
            "h" => height = value,
            _ => {}
        }
        value
    });
    let shorter = width.min(height);
    if shorter == 0 || width == height {
        return sized(url, pixels);
    }
    let scale =
        |value: u32| (u64::from(value) * u64::from(pixels) / u64::from(shorter)).clamp(1, u64::from(MAX_SIDE)) as u32;
    rewrite(url, |side, value| if side == "s" { pixels } else { scale(value) })
}

/// Alamat-alamat untuk mengambil gambar `url` dengan sisi terpendek `pixels`,
/// dicoba berurutan.
///
/// Gambar video punya versi 1280x720 di alamat lain. Video lama tidak selalu
/// memilikinya, jadi alamat aslinya tetap yang terakhir.
pub fn addresses(url: &str, pixels: u32) -> Vec<String> {
    let large = (pixels > SMALL_VIDEO_PICTURE)
        .then(|| video_of(url))
        .flatten()
        .map(|id| format!("https://i.ytimg.com/vi/{id}/hq720.jpg"));
    large.into_iter().chain([covering(url, pixels)]).collect()
}

/// Sebutan gambar di `url`, sama untuk semua ukurannya.
pub fn name_of(url: &str) -> String {
    match video_of(url) {
        Some(id) => format!("https://i.ytimg.com/vi/{id}"),
        None => rewrite(url, |_, _| 0),
    }
}

/// Sisi terpanjang gambar yang diminta alamat `url`, dalam piksel. Kosong
/// kalau alamatnya tidak menyebut ukuran.
pub fn side_of(url: &str) -> Option<u32> {
    let mut longest = None;
    rewrite(url, |_, value| {
        longest = longest.max(Some(value));
        value
    });
    longest
}

/// Gambar cuplikan video dari YouTube: melebar, bukan sampul persegi.
pub fn is_video_picture(url: &str) -> bool {
    url.starts_with("https://i.ytimg.com/")
}

/// ID video pada alamat gambar `https://i.ytimg.com/vi/<id>/...`.
fn video_of(url: &str) -> Option<&str> {
    let path = url.strip_prefix("https://i.ytimg.com/")?;
    let id = path.strip_prefix("vi/").or_else(|| path.strip_prefix("vi_webp/"))?.split('/').next()?;
    is_video_id(id).then_some(id)
}

/// Mengganti angka ukuran (`w`, `h`, `s`) di ujung alamat gambar Google.
/// `size_for` menerima huruf sisinya dan angka lama, lalu mengembalikan angka
/// baru.
fn rewrite(url: &str, mut size_for: impl FnMut(&str, u32) -> u32) -> String {
    let resizable = host_of(url).is_some_and(|host| is_under(host, HOSTS[0]) || is_under(host, HOSTS[1]));
    let Some((base, options)) = url.rsplit_once('=') else {
        return url.to_owned();
    };
    if !resizable || options.contains(['/', '?', '&', '#']) {
        return url.to_owned();
    }

    let mut changed = false;
    let options: Vec<String> = options
        .split('-')
        .map(|option| {
            let side = option.get(..1).filter(|side| matches!(*side, "w" | "h" | "s"));
            let value =
                option.get(1..).filter(|digits| digits.len() <= 5).and_then(|digits| digits.parse::<u32>().ok());
            match (side, value) {
                (Some(side), Some(value)) => {
                    changed = true;
                    format!("{side}{}", size_for(side, value))
                }
                _ => option.to_owned(),
            }
        })
        .collect();
    if changed { format!("{base}={}", options.join("-")) } else { url.to_owned() }
}

/// Mengunduh satu gambar. Hanya server gambar YouTube yang dilayani.
pub(crate) fn fetch(agent: &Agent, url: &str) -> Result<Vec<u8>> {
    if !is_image_host(url) {
        return Err(Error::Parse("alamat gambar bukan dari server gambar YouTube".to_owned()));
    }
    let mut response = agent.get(url).header("User-Agent", UA_WEB).call()?;
    let code = response.status().as_u16();
    if code != 200 {
        return Err(Error::Status { code, what: "gambar" });
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| Error::Network(err.to_string()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Error::Parse("gambar lebih besar dari 4 MiB".to_owned()));
    }
    Ok(bytes)
}

fn is_image_host(url: &str) -> bool {
    host_of(url).is_some_and(|host| HOSTS.iter().any(|suffix| is_under(host, suffix)))
}

/// Nama server pada alamat `https://`. Alamat yang memuat nama pengguna atau
/// nomor port ditolak, supaya pemeriksaan nama server tidak bisa dikelabui.
fn host_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let plain =
        !host.is_empty() && host.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'));
    plain.then_some(host)
}

fn is_under(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizes_google_image_addresses() {
        assert_eq!(
            sized("https://lh3.googleusercontent.com/abc_DEF-123=w120-h120-l90-rj", 544),
            "https://lh3.googleusercontent.com/abc_DEF-123=w544-h544-l90-rj"
        );
        assert_eq!(
            sized("https://lh3.googleusercontent.com/abc=w1440-h600-p-l90-rj", 800),
            "https://lh3.googleusercontent.com/abc=w800-h800-p-l90-rj"
        );
        assert_eq!(
            sized("https://yt3.ggpht.com/abc=s88-c-k-c0x00ffffff-no-rj", 176),
            "https://yt3.ggpht.com/abc=s176-c-k-c0x00ffffff-no-rj"
        );
    }

    #[test]
    fn keeps_the_short_side_sharp() {
        // Persegi: sama dengan `sized`.
        assert_eq!(
            covering("https://lh3.googleusercontent.com/abc=w120-h120-l90-rj", 256),
            "https://lh3.googleusercontent.com/abc=w256-h256-l90-rj"
        );
        // Melebar: sisi pendeknya yang menjadi 256.
        assert_eq!(
            covering("https://lh3.googleusercontent.com/abc=w1440-h600-p-l90-rj", 256),
            "https://lh3.googleusercontent.com/abc=w614-h256-p-l90-rj"
        );
        // Meninggi.
        assert_eq!(
            covering("https://lh3.googleusercontent.com/abc=w300-h600-l90-rj", 100),
            "https://lh3.googleusercontent.com/abc=w100-h200-l90-rj"
        );
        // Permintaan raksasa dibatasi.
        assert_eq!(
            covering("https://lh3.googleusercontent.com/abc=w4000-h10-l90-rj", 2000),
            "https://lh3.googleusercontent.com/abc=w2048-h2000-l90-rj"
        );
        assert_eq!(
            sized("https://lh3.googleusercontent.com/abc=w10-h10", 999_999),
            "https://lh3.googleusercontent.com/abc=w2048-h2048"
        );
        assert_eq!(covering("https://yt3.ggpht.com/abc=s88-c-k", 176), "https://yt3.ggpht.com/abc=s176-c-k");
        assert_eq!(
            covering("https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg", 176),
            "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg"
        );
    }

    #[test]
    fn large_video_pictures_come_from_another_address() {
        let small = "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?sqp=-oaymwEWCJADEOEB&rs=AMzJL3k";
        assert_eq!(addresses(small, 384), [small]);
        assert_eq!(addresses(small, 385), ["https://i.ytimg.com/vi/abcdefghijk/hq720.jpg", small]);
        // Alamat yang bukan gambar video YouTube tidak punya versi lain.
        for url in [
            "https://i.ytimg.com/vi/bukan-id/hqdefault.jpg",
            "https://i.ytimg.com/an/abcdefghijk/x.jpg",
            "https://yt3.ggpht.com/vi/abcdefghijk/hqdefault.jpg",
        ] {
            assert_eq!(addresses(url, 1024), [url]);
        }
        assert_eq!(
            addresses("https://lh3.googleusercontent.com/abc=w120-h120-l90-rj", 1024),
            ["https://lh3.googleusercontent.com/abc=w1024-h1024-l90-rj"]
        );
        assert!(is_video_picture(small) && !is_video_picture("https://lh3.googleusercontent.com/abc=w120-h120"));
    }

    #[test]
    fn sizes_of_one_picture_share_a_name() {
        let cover = "https://lh3.googleusercontent.com/abc=w120-h120-l90-rj";
        for pixels in [60, 544, 1024] {
            assert_eq!(name_of(&sized(cover, pixels)), name_of(cover));
        }
        assert_ne!(name_of("https://lh3.googleusercontent.com/abd=w120-h120-l90-rj"), name_of(cover));
        let video = "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?sqp=-oaymwEWCJADEOEB&rs=AMzJL3k";
        for address in addresses(video, 1024) {
            assert_eq!(name_of(&address), name_of(video));
        }
        assert_ne!(name_of("https://i.ytimg.com/vi/abcdefghijl/hqdefault.jpg"), name_of(video));

        assert_eq!(side_of(cover), Some(120));
        assert_eq!(side_of("https://lh3.googleusercontent.com/abc=w1440-h600-p-l90-rj"), Some(1440));
        assert_eq!(side_of("https://yt3.ggpht.com/abc=s88-c-k"), Some(88));
        assert_eq!((side_of(video), side_of("bukan alamat")), (None, None));
    }

    #[test]
    fn leaves_other_addresses_alone() {
        for url in [
            "https://i.ytimg.com/vi/abcdefghijk/sddefault.jpg?sqp=-oaymwEWCJADEOEB&rs=AMzJL3k",
            "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg",
            "https://lh3.googleusercontent.com/abc",
            "https://lh3.googleusercontent.com/abc=l90-rj",
            "https://lh3.googleusercontent.com/abc=w99999999999",
            "https://example.com/abc=w120-h120",
            "bukan alamat",
            "",
        ] {
            assert_eq!(sized(url, 300), url);
        }
    }

    #[test]
    fn only_youtube_image_hosts_are_fetched() {
        assert!(is_image_host("https://lh3.googleusercontent.com/abc=w60-h60"));
        assert!(is_image_host("https://yt3.ggpht.com/abc"));
        assert!(is_image_host("https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg"));
        assert!(is_image_host("https://ytimg.com/x"));

        assert!(!is_image_host("http://lh3.googleusercontent.com/abc"));
        assert!(!is_image_host("https://example.com/lh3.googleusercontent.com/abc"));
        assert!(!is_image_host("https://googleusercontent.com.example.com/abc"));
        assert!(!is_image_host("https://notgoogleusercontent.com/abc"));
        assert!(!is_image_host("https://lh3.googleusercontent.com@example.com/abc"));
        assert!(!is_image_host("https://lh3.googleusercontent.com:8443/abc"));
        assert!(!is_image_host("https:///abc"));
        assert!(!is_image_host("file:///C:/gambar.jpg"));
    }

    #[test]
    fn refuses_other_hosts_without_network() {
        let agent = crate::http::new_agent();
        assert!(matches!(fetch(&agent, "https://example.com/gambar.jpg"), Err(Error::Parse(_))));
    }
}
