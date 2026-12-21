//! Sampul album dan foto dari server gambar YouTube.

use std::io::Read;

use ureq::Agent;

use crate::error::{Error, Result};
use crate::http::UA_WEB;

/// Batas ukuran satu gambar. Sampul 544 piksel sekitar 60 KB, jadi batas ini
/// hanya menahan jawaban yang salah.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// Server gambar yang boleh dihubungi. Alamat gambar datang dari jawaban
/// YouTube, dan program ini tidak mengambil alamat lain atas dasar jawaban itu.
const HOSTS: [&str; 3] = ["googleusercontent.com", "ggpht.com", "ytimg.com"];

/// Alamat gambar yang sama, dengan lebar dan tinggi paling besar `pixels`.
///
/// Server gambar Google menerima ukuran di ujung alamat, misalnya
/// `=w120-h120-l90-rj`. Alamat yang bentuknya lain dikembalikan apa adanya,
/// termasuk gambar video dari `i.ytimg.com`, yang ukurannya sudah tetap.
pub fn sized(url: &str, pixels: u32) -> String {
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
        .map(|option| match (option.get(..1), option.get(1..)) {
            (Some(side @ ("w" | "h" | "s")), Some(digits))
                if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) =>
            {
                changed = true;
                format!("{side}{pixels}")
            }
            _ => option.to_owned(),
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
    let plain = !host.is_empty() && host.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'));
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
    fn leaves_other_addresses_alone() {
        for url in [
            "https://i.ytimg.com/vi/abcdefghijk/sddefault.jpg?sqp=-oaymwEWCJADEOEB&rs=AMzJL3k",
            "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg",
            "https://lh3.googleusercontent.com/abc",
            "https://lh3.googleusercontent.com/abc=l90-rj",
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
